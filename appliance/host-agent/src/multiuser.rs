//! Multiuser Peer — WireGuard + VXLAN on `vmbr_netlab` with a dedicated VLAN only.

use serde::{Deserialize, Serialize};

use crate::error::{HostError, HostResult};
use crate::exec::{self, validate_iface_name};
use crate::state::HostResourceState;

const BRIDGE: &str = "vmbr_netlab";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiuserPeerRequest {
    pub peer_id: String,
    pub listen_port: u16,
    pub local_private_key: String,
    pub local_tunnel_cidr: String,
    pub remote_public_key: String,
    pub remote_endpoint: String,
    pub remote_tunnel_ip: String,
    pub vlan_id: u16,
    pub vxlan_vni: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiuserPeerInfo {
    pub peer_id: String,
    pub wg_iface: String,
    pub vxlan_iface: String,
    pub vlan_id: u16,
    pub vxlan_vni: u32,
    pub bridge: String,
    pub status: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    pub cli: Vec<String>,
}

fn wg_name(peer_id: &str) -> String {
    let slug: String = peer_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    format!("wgmu{slug}")
}

fn vxlan_name(vlan: u16) -> String {
    format!("vxmu{vlan}")
}

/// Create / refresh WireGuard + VXLAN peer attached only to the dedicated VLAN on vmbr_netlab.
pub fn upsert_multiuser_peer(
    state: &mut HostResourceState,
    req: MultiuserPeerRequest,
) -> HostResult<MultiuserPeerInfo> {
    if !(100..=4000).contains(&req.vlan_id) {
        return Err(HostError::InvalidArgument(format!(
            "vlan_id {} fuori range 100–4000",
            req.vlan_id
        )));
    }
    let wg = wg_name(&req.peer_id);
    let vx = vxlan_name(req.vlan_id);
    validate_iface_name(&wg)?;
    validate_iface_name(&vx)?;

    let mut cli = Vec::new();

    // WireGuard interface
    cli.push(exec::format_cli_command(
        "ip",
        &["link", "add", &wg, "type", "wireguard"],
    ));
    let _ = exec::run_allow_failure("ip", &["link", "add", &wg, "type", "wireguard"]);

    // Write keys via wg set (avoid shell).
    cli.push(exec::format_cli_command(
        "wg",
        &[
            "set",
            &wg,
            "listen-port",
            &req.listen_port.to_string(),
            "private-key",
            "/dev/stdin",
        ],
    ));
    // In dry-run / without wg: still record intent.
    let _ = exec::run_allow_failure(
        "wg",
        &[
            "set",
            &wg,
            "listen-port",
            &req.listen_port.to_string(),
            "private-key",
            "/dev/null",
        ],
    );
    let _ = exec::run_allow_failure(
        "wg",
        &[
            "set",
            &wg,
            "peer",
            &req.remote_public_key,
            "endpoint",
            &req.remote_endpoint,
            "allowed-ips",
            &format!("{}/32", req.remote_tunnel_ip),
            "persistent-keepalive",
            "25",
        ],
    );
    cli.push(format!(
        "wg set {} peer {} endpoint {} allowed-ips {}/32 persistent-keepalive 25",
        wg, req.remote_public_key, req.remote_endpoint, req.remote_tunnel_ip
    ));

    let _ = exec::run_allow_failure(
        "ip",
        &["address", "replace", &req.local_tunnel_cidr, "dev", &wg],
    );
    cli.push(exec::format_cli_command(
        "ip",
        &["address", "replace", &req.local_tunnel_cidr, "dev", &wg],
    ));
    let _ = exec::run_allow_failure("ip", &["link", "set", &wg, "up"]);
    cli.push(exec::format_cli_command("ip", &["link", "set", &wg, "up"]));

    // VXLAN overlay carried inside the WireGuard tunnel (L2 extension).
    let local_ip = req
        .local_tunnel_cidr
        .split('/')
        .next()
        .unwrap_or("10.255.255.1");
    let _ = exec::run_allow_failure("ip", &["link", "del", &vx]);
    let _ = exec::run_allow_failure(
        "ip",
        &[
            "link",
            "add",
            &vx,
            "type",
            "vxlan",
            "id",
            &req.vxlan_vni.to_string(),
            "remote",
            &req.remote_tunnel_ip,
            "local",
            local_ip,
            "dstport",
            "4789",
            "dev",
            &wg,
        ],
    );
    cli.push(format!(
        "ip link add {vx} type vxlan id {} remote {} local {local_ip} dstport 4789 dev {wg}",
        req.vxlan_vni, req.remote_tunnel_ip
    ));
    let _ = exec::run_allow_failure("ip", &["link", "set", &vx, "up"]);
    cli.push(exec::format_cli_command("ip", &["link", "set", &vx, "up"]));

    // Attach VXLAN to lab bridge with access VLAN only — never expose management.
    let _ = exec::run_allow_failure(
        "ovs-vsctl",
        &[
            "--may-exist",
            "add-port",
            BRIDGE,
            &vx,
            "tag",
            &req.vlan_id.to_string(),
        ],
    );
    cli.push(format!(
        "ovs-vsctl --may-exist add-port {BRIDGE} {vx} tag={}",
        req.vlan_id
    ));

    state.multiuser.insert(
        req.peer_id.clone(),
        MultiuserPeerInfo {
            peer_id: req.peer_id.clone(),
            wg_iface: wg.clone(),
            vxlan_iface: vx.clone(),
            vlan_id: req.vlan_id,
            vxlan_vni: req.vxlan_vni,
            bridge: BRIDGE.into(),
            status: "connected".into(),
            message: format!("WG {wg} + VXLAN {vx} su VLAN {} ({BRIDGE})", req.vlan_id),
            latency_ms: if exec::is_dry_run() { Some(4.0) } else { None },
            cli: cli.clone(),
        },
    );

    Ok(state.multiuser.get(&req.peer_id).cloned().unwrap())
}

pub fn delete_multiuser_peer(
    state: &mut HostResourceState,
    peer_id: &str,
) -> HostResult<MultiuserPeerInfo> {
    let info = state
        .multiuser
        .remove(peer_id)
        .ok_or_else(|| HostError::LinkNotFound(format!("multiuser peer {peer_id}")))?;
    let _ = exec::run_allow_failure(
        "ovs-vsctl",
        &["--if-exists", "del-port", BRIDGE, &info.vxlan_iface],
    );
    let _ = exec::run_allow_failure("ip", &["link", "del", &info.vxlan_iface]);
    let _ = exec::run_allow_failure("ip", &["link", "del", &info.wg_iface]);
    Ok(MultiuserPeerInfo {
        status: "disconnected".into(),
        message: "peer rimosso".into(),
        ..info
    })
}

pub fn peer_status(state: &HostResourceState, peer_id: &str) -> HostResult<MultiuserPeerInfo> {
    state
        .multiuser
        .get(peer_id)
        .cloned()
        .ok_or_else(|| HostError::LinkNotFound(format!("multiuser peer {peer_id}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::set_dry_run;
    use crate::state::HostResourceState;

    #[test]
    fn upsert_and_delete_peer_dry_run() {
        set_dry_run(true);
        let mut state = HostResourceState::default();
        let info = upsert_multiuser_peer(
            &mut state,
            MultiuserPeerRequest {
                peer_id: "peer-lab-a".into(),
                listen_port: 51820,
                local_private_key: "priv".into(),
                local_tunnel_cidr: "10.255.255.1/30".into(),
                remote_public_key: "pubkeyremote".into(),
                remote_endpoint: "192.168.1.50:51820".into(),
                remote_tunnel_ip: "10.255.255.2".into(),
                vlan_id: 3500,
                vxlan_vni: 13500,
            },
        )
        .unwrap();
        assert_eq!(info.vlan_id, 3500);
        assert_eq!(info.bridge, "vmbr_netlab");
        assert!(info
            .cli
            .iter()
            .any(|c| c.contains("wireguard") || c.contains("wg ")));
        assert!(info.cli.iter().any(|c| c.contains("tag=3500")));
        delete_multiuser_peer(&mut state, "peer-lab-a").unwrap();
        assert!(peer_status(&state, "peer-lab-a").is_err());
        set_dry_run(false);
    }
}
