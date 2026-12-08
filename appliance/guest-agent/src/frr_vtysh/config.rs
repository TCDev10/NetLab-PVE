//! Pure generators of FRR Cisco-like vtysh command blocks (unit-tested).

use serde::{Deserialize, Serialize};

use crate::error::AgentResult;
use crate::netlink_ip::CidrAddress;

use super::validation::{
    validate_bgp_asn, validate_ospf_area_id, validate_router_id, validate_vxlan_vni,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrrStaticRoute {
    pub network: String,
    pub next_hop: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipConfig {
    pub networks: Vec<String>,
    #[serde(default)]
    pub version: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OspfNetwork {
    pub network: String,
    pub area: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OspfConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router_id: Option<String>,
    pub networks: Vec<OspfNetwork>,
    #[serde(default)]
    pub passive_interfaces: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ospf6Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router_id: Option<String>,
    /// Interfaces with OSPFv3 area binding.
    pub interfaces: Vec<OspfNetwork>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BgpNeighbor {
    pub address: String,
    pub remote_as: u32,
    #[serde(default)]
    pub update_source: Option<String>,
    #[serde(default)]
    pub ebgp_multihop: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BgpConfig {
    pub local_as: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router_id: Option<String>,
    pub neighbors: Vec<BgpNeighbor>,
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub redistribute_connected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BfdPeer {
    pub peer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multihop: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VxlanEvpnConfig {
    pub vni: u32,
    pub vxlan_iface: String,
    pub bridge: String,
    pub local_as: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router_id: Option<String>,
    pub neighbors: Vec<BgpNeighbor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advertise_all_vni: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvpnVniKind {
    L2Vni,
    L3Vni,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvpnVlanVniMap {
    pub vlan: u16,
    pub vni: u32,
    #[serde(default = "default_l2")]
    pub kind: EvpnVniKind,
}

fn default_l2() -> EvpnVniKind {
    EvpnVniKind::L2Vni
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvpnUnderlay {
    Ospf,
    Bgp,
}

/// Multi-step Spine-Leaf VXLAN / BGP EVPN wizard payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvpnWizardConfig {
    /// VTEP loopback IP (e.g. 10.255.0.1/32).
    pub vtep_loopback: String,
    pub local_as: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router_id: Option<String>,
    pub spine_neighbor: String,
    #[serde(default)]
    pub spine_remote_as: Option<u32>,
    #[serde(default = "default_underlay")]
    pub underlay: EvpnUnderlay,
    #[serde(default)]
    pub underlay_network: Option<String>,
    pub mappings: Vec<EvpnVlanVniMap>,
    #[serde(default = "default_bridge")]
    pub bridge: String,
}

fn default_underlay() -> EvpnUnderlay {
    EvpnUnderlay::Ospf
}
fn default_bridge() -> String {
    "br-evpn".into()
}

/// Full vtysh script for underlay + VTEP + VLAN↔VNI EVPN mappings.
pub fn generate_evpn_wizard_config(cfg: &EvpnWizardConfig) -> AgentResult<Vec<String>> {
    validate_bgp_asn(cfg.local_as)?;
    let spine_as = cfg.spine_remote_as.unwrap_or(cfg.local_as);
    validate_bgp_asn(spine_as)?;
    for m in &cfg.mappings {
        validate_vxlan_vni(m.vni)?;
    }

    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);

    // Step 1 — Underlay
    match cfg.underlay {
        EvpnUnderlay::Ospf => {
            lines.push("router ospf".into());
            if let Some(rid) = &cfg.router_id {
                validate_router_id(rid)?;
                lines.push(format!(" ospf router-id {rid}"));
            }
            if let Some(net) = &cfg.underlay_network {
                let cidr = CidrAddress::parse(net)?;
                lines.push(format!(" network {} area 0.0.0.0", cidr.as_canonical()));
            }
            lines.push("exit".into());
        }
        EvpnUnderlay::Bgp => {
            lines.push(format!("router bgp {}", cfg.local_as));
            if let Some(rid) = &cfg.router_id {
                validate_router_id(rid)?;
                lines.push(format!(" bgp router-id {rid}"));
            }
            lines.push(format!(
                " neighbor {} remote-as {spine_as}",
                cfg.spine_neighbor
            ));
            lines.push(" address-family ipv4 unicast".into());
            lines.push(format!("  neighbor {} activate", cfg.spine_neighbor));
            if let Some(net) = &cfg.underlay_network {
                lines.push(format!("  network {net}"));
            }
            lines.push(" exit-address-family".into());
            lines.push("exit".into());
        }
    }

    // Step 2 — VTEP loopback
    let lo = cfg.vtep_loopback.trim();
    lines.push("interface lo".into());
    if lo.contains('/') {
        lines.push(format!(" ip address {lo}"));
    } else {
        lines.push(format!(" ip address {lo}/32"));
    }
    lines.push("exit".into());

    // Step 3 — VLAN ↔ VNI + BGP EVPN
    for m in &cfg.mappings {
        let iface = format!("vxlan{}", m.vni);
        lines.push(format!("interface {iface}"));
        lines.push(format!(" vxlan id {}", m.vni));
        lines.push(format!(
            " vxlan local-tunnelip {}",
            lo.split('/').next().unwrap_or(lo)
        ));
        match m.kind {
            EvpnVniKind::L2Vni => {
                lines.push(format!(" ! vlan {} <-> VNI {} (L2VNI)", m.vlan, m.vni));
            }
            EvpnVniKind::L3Vni => {
                lines.push(format!(" ! vlan {} <-> VNI {} (L3VNI)", m.vlan, m.vni));
            }
        }
        lines.push("exit".into());
        lines.push(format!(
            "! bridge vlan add vid {} dev {} / bridge link set {} master {}",
            m.vlan, iface, iface, cfg.bridge
        ));
    }

    lines.push(format!("router bgp {}", cfg.local_as));
    if let Some(rid) = &cfg.router_id {
        lines.push(format!(" bgp router-id {rid}"));
    }
    lines.push(" no bgp ebgp-requires-policy".into());
    lines.push(format!(
        " neighbor {} remote-as {spine_as}",
        cfg.spine_neighbor
    ));
    lines.push(format!(" neighbor {} update-source lo", cfg.spine_neighbor));
    lines.push(" address-family l2vpn evpn".into());
    lines.push("  advertise-all-vni".into());
    lines.push(format!("  neighbor {} activate", cfg.spine_neighbor));
    for m in &cfg.mappings {
        lines.push(format!("  vni {}", m.vni));
    }
    lines.push(" exit-address-family".into());
    lines.push("exit".into());
    end_write(&mut lines);

    // Verification hint (not applied as config).
    lines.push("! verify: show bgp l2vpn evpn".into());
    Ok(lines)
}

fn ensure_configure_terminal(lines: &mut Vec<String>) {
    lines.push("configure terminal".into());
}

fn end_write(lines: &mut Vec<String>) {
    lines.push("end".into());
}

/// Build vtysh `-c` style command list for static routes.
pub fn generate_static_routes(routes: &[FrrStaticRoute]) -> AgentResult<Vec<String>> {
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    for r in routes {
        let net = CidrAddress::parse(&r.network)?;
        let mut cmd = format!("ip route {} {}", net.as_canonical(), r.next_hop.trim());
        if let Some(d) = r.distance {
            cmd.push(' ');
            cmd.push_str(&d.to_string());
        }
        lines.push(cmd);
    }
    end_write(&mut lines);
    Ok(lines)
}

pub fn generate_rip_config(cfg: &RipConfig) -> AgentResult<Vec<String>> {
    let version = if cfg.version == 0 { 2 } else { cfg.version };
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    lines.push("router rip".into());
    lines.push(format!(" version {version}"));
    for net in &cfg.networks {
        let cidr = CidrAddress::parse(net)?;
        lines.push(format!(" network {}", cidr.as_canonical()));
    }
    lines.push("exit".into());
    end_write(&mut lines);
    Ok(lines)
}

pub fn generate_ospf_config(cfg: &OspfConfig) -> AgentResult<Vec<String>> {
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    lines.push("router ospf".into());
    if let Some(rid) = &cfg.router_id {
        validate_router_id(rid)?;
        lines.push(format!(" ospf router-id {rid}"));
    }
    for net in &cfg.networks {
        let cidr = CidrAddress::parse(&net.network)?;
        let area = validate_ospf_area_id(&net.area)?;
        lines.push(format!(" network {} area {area}", cidr.as_canonical()));
    }
    for iface in &cfg.passive_interfaces {
        lines.push(format!(" passive-interface {iface}"));
    }
    lines.push("exit".into());
    end_write(&mut lines);
    Ok(lines)
}

pub fn generate_ospf6_config(cfg: &Ospf6Config) -> AgentResult<Vec<String>> {
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    if let Some(rid) = &cfg.router_id {
        validate_router_id(rid)?;
    }
    lines.push("router ospf6".into());
    if let Some(rid) = &cfg.router_id {
        lines.push(format!(" ospf6 router-id {rid}"));
    }
    for iface in &cfg.interfaces {
        let area = validate_ospf_area_id(&iface.area)?;
        // OSPFv3 binds area on interface in modern FRR.
        lines.push(format!(" interface {} area {area}", iface.network));
    }
    lines.push("exit".into());
    end_write(&mut lines);
    Ok(lines)
}

pub fn generate_bgp_config(cfg: &BgpConfig) -> AgentResult<Vec<String>> {
    validate_bgp_asn(cfg.local_as)?;
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    lines.push(format!("router bgp {}", cfg.local_as));
    if let Some(rid) = &cfg.router_id {
        validate_router_id(rid)?;
        lines.push(format!(" bgp router-id {rid}"));
    }
    lines.push(" no bgp ebgp-requires-policy".into());
    for n in &cfg.neighbors {
        validate_bgp_asn(n.remote_as)?;
        lines.push(format!(" neighbor {} remote-as {}", n.address, n.remote_as));
        if let Some(src) = &n.update_source {
            lines.push(format!(" neighbor {} update-source {src}", n.address));
        }
        if let Some(ttl) = n.ebgp_multihop {
            lines.push(format!(" neighbor {} ebgp-multihop {ttl}", n.address));
        }
    }
    lines.push(" address-family ipv4 unicast".into());
    for net in &cfg.networks {
        let cidr = CidrAddress::parse(net)?;
        lines.push(format!("  network {}", cidr.as_canonical()));
    }
    if cfg.redistribute_connected {
        lines.push("  redistribute connected".into());
    }
    for n in &cfg.neighbors {
        lines.push(format!("  neighbor {} activate", n.address));
    }
    lines.push(" exit-address-family".into());
    lines.push("exit".into());
    end_write(&mut lines);
    Ok(lines)
}

pub fn generate_bfd_config(peers: &[BfdPeer]) -> AgentResult<Vec<String>> {
    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);
    lines.push("bfd".into());
    for p in peers {
        let mut cmd = format!(" peer {}", p.peer);
        if let Some(iface) = &p.interface {
            cmd.push_str(&format!(" interface {iface}"));
        }
        if p.multihop == Some(true) {
            cmd.push_str(" multihop");
        }
        lines.push(cmd);
        lines.push("  no shutdown".into());
        lines.push(" exit".into());
    }
    lines.push("exit".into());
    end_write(&mut lines);
    Ok(lines)
}

/// VXLAN + BGP EVPN L2VPN command block (FRR Cisco-like).
pub fn generate_vxlan_evpn_config(cfg: &VxlanEvpnConfig) -> AgentResult<Vec<String>> {
    validate_vxlan_vni(cfg.vni)?;
    validate_bgp_asn(cfg.local_as)?;
    for n in &cfg.neighbors {
        validate_bgp_asn(n.remote_as)?;
    }

    let mut lines = Vec::new();
    ensure_configure_terminal(&mut lines);

    // Interface / bridge EVPN side (vtysh view).
    lines.push(format!("interface {}", cfg.vxlan_iface));
    lines.push(format!(" vxlan vni {}", cfg.vni));
    lines.push("exit".into());

    lines.push(format!("router bgp {}", cfg.local_as));
    if let Some(rid) = &cfg.router_id {
        validate_router_id(rid)?;
        lines.push(format!(" bgp router-id {rid}"));
    }
    for n in &cfg.neighbors {
        lines.push(format!(" neighbor {} remote-as {}", n.address, n.remote_as));
    }
    lines.push(" address-family l2vpn evpn".into());
    if cfg.advertise_all_vni.unwrap_or(true) {
        lines.push("  advertise-all-vni".into());
    }
    for n in &cfg.neighbors {
        lines.push(format!("  neighbor {} activate", n.address));
    }
    lines.push(format!("  vni {}", cfg.vni));
    lines.push(" exit-address-family".into());
    lines.push("exit".into());
    end_write(&mut lines);

    // Also expose bridge association as comment-equivalent operational cmds.
    lines.push(format!(
        "! bridge link set {} master {}",
        cfg.vxlan_iface, cfg.bridge
    ));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ospf_multi_area_block() {
        let cfg = OspfConfig {
            router_id: Some("1.1.1.1".into()),
            networks: vec![
                OspfNetwork {
                    network: "10.0.0.0/24".into(),
                    area: "0".into(),
                },
                OspfNetwork {
                    network: "10.1.0.0/24".into(),
                    area: "0.0.0.1".into(),
                },
            ],
            passive_interfaces: vec!["eth0".into()],
        };
        let lines = generate_ospf_config(&cfg).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("router ospf"));
        assert!(text.contains("ospf router-id 1.1.1.1"));
        assert!(text.contains("network 10.0.0.0/24 area 0.0.0.0"));
        assert!(text.contains("network 10.1.0.0/24 area 0.0.0.1"));
        assert!(text.contains("passive-interface eth0"));
        assert!(text.contains("configure terminal"));
        assert!(text.contains("end"));
    }

    #[test]
    fn bgp_evpn_vxlan_block() {
        let cfg = VxlanEvpnConfig {
            vni: 10010,
            vxlan_iface: "vxlan10010".into(),
            bridge: "br-evpn".into(),
            local_as: 65001,
            router_id: Some("2.2.2.2".into()),
            neighbors: vec![BgpNeighbor {
                address: "192.0.2.2".into(),
                remote_as: 65001,
                update_source: Some("lo".into()),
                ebgp_multihop: None,
            }],
            advertise_all_vni: Some(true),
        };
        let lines = generate_vxlan_evpn_config(&cfg).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("vxlan vni 10010"));
        assert!(text.contains("router bgp 65001"));
        assert!(text.contains("address-family l2vpn evpn"));
        assert!(text.contains("advertise-all-vni"));
        assert!(text.contains("neighbor 192.0.2.2 activate"));
        assert!(text.contains("vni 10010"));
    }

    #[test]
    fn evpn_wizard_generates_underlay_vtep_and_af() {
        let cfg = EvpnWizardConfig {
            vtep_loopback: "10.255.0.1/32".into(),
            local_as: 65001,
            router_id: Some("10.255.0.1".into()),
            spine_neighbor: "10.255.0.254".into(),
            spine_remote_as: Some(65001),
            underlay: EvpnUnderlay::Ospf,
            underlay_network: Some("10.0.0.0/24".into()),
            mappings: vec![
                EvpnVlanVniMap {
                    vlan: 10,
                    vni: 10010,
                    kind: EvpnVniKind::L2Vni,
                },
                EvpnVlanVniMap {
                    vlan: 20,
                    vni: 10020,
                    kind: EvpnVniKind::L2Vni,
                },
            ],
            bridge: "br-evpn".into(),
        };
        let lines = generate_evpn_wizard_config(&cfg).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("router ospf"));
        assert!(text.contains("interface lo"));
        assert!(text.contains("ip address 10.255.0.1/32"));
        assert!(text.contains("vxlan id 10010"));
        assert!(text.contains("address-family l2vpn evpn"));
        assert!(text.contains("advertise-all-vni"));
        assert!(text.contains("show bgp l2vpn evpn"));
    }

    #[test]
    fn rejects_invalid_vni_in_evpn() {
        let cfg = VxlanEvpnConfig {
            vni: 0,
            vxlan_iface: "vxlan0".into(),
            bridge: "br0".into(),
            local_as: 65000,
            router_id: None,
            neighbors: vec![],
            advertise_all_vni: None,
        };
        assert!(generate_vxlan_evpn_config(&cfg).is_err());
    }
}
