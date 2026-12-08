//! Open vSwitch helpers for VLAN-isolated ports on `vmbr_netlab`.

use crate::error::{HostError, HostResult};
use crate::exec::{format_cli_command, run_allow_failure, run_checked, validate_iface_name};
use crate::vlan_pool::validate_vlan_in_range;

pub const DEFAULT_BRIDGE: &str = "vmbr_netlab";

/// Attach a host veth to the NetLab OVS bridge with an access VLAN tag.
pub fn attach_port_vlan(bridge: &str, veth: &str, vlan: u16) -> HostResult<Vec<String>> {
    validate_iface_name(bridge)?;
    validate_iface_name(veth)?;
    validate_vlan_in_range(vlan)?;

    let mut cmds = Vec::new();

    // Ensure bridge exists (idempotent).
    let br_exists = run_allow_failure("ovs-vsctl", &["br-exists", bridge])?;
    cmds.push(br_exists.cli.clone());
    if !br_exists.success {
        let add_br = run_checked("ovs-vsctl", &["--may-exist", "add-br", bridge])?;
        cmds.push(add_br.cli);
    }

    let vlan_s = vlan.to_string();
    // Idempotent add-port + set tag. `--may-exist` avoids failure on re-entry.
    let add = run_checked(
        "ovs-vsctl",
        &["--may-exist", "add-port", bridge, veth, "tag", &vlan_s],
    )?;
    cmds.push(add.cli);

    // Force tag update (idempotent reconfigure for existing ports).
    let set_tag = run_checked("ovs-vsctl", &["set", "Port", veth, &format!("tag={vlan}")])?;
    cmds.push(set_tag.cli);

    // Annotate for cleanup / discovery.
    let ext = run_checked(
        "ovs-vsctl",
        &[
            "set",
            "Interface",
            veth,
            "external_ids:netlab=1",
            &format!("external_ids:netlab-vlan={vlan}"),
        ],
    )?;
    cmds.push(ext.cli);

    Ok(cmds)
}

pub fn detach_port(bridge: &str, veth: &str) -> HostResult<Vec<String>> {
    validate_iface_name(bridge)?;
    validate_iface_name(veth)?;
    let mut cmds = Vec::new();

    let clear_ext = run_allow_failure(
        "ovs-vsctl",
        &["remove", "Interface", veth, "external_ids", "netlab"],
    )?;
    cmds.push(clear_ext.cli);

    let del = run_allow_failure("ovs-vsctl", &["--if-exists", "del-port", bridge, veth])?;
    cmds.push(del.cli);
    Ok(cmds)
}

/// List ports on the bridge that carry NetLab external_ids.
pub fn list_netlab_ports(bridge: &str) -> HostResult<Vec<String>> {
    validate_iface_name(bridge)?;
    let out = run_allow_failure(
        "ovs-vsctl",
        &[
            "--format=json",
            "--columns=name,external_ids",
            "list",
            "Interface",
        ],
    )?;
    if !out.success || out.stdout.trim().is_empty() {
        // Fallback: list ports on bridge.
        let ports = run_allow_failure("ovs-vsctl", &["list-ports", bridge])?;
        return Ok(ports
            .stdout
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect());
    }

    // Best-effort parse: keep interfaces that mention netlab in raw JSON.
    let mut names = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&out.stdout) {
        if let Some(data) = v.get("data").and_then(|d| d.as_array()) {
            for row in data {
                let name = row
                    .get(0)
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                let ext = row.get(1).map(|e| e.to_string()).unwrap_or_default();
                if ext.contains("netlab") && !name.is_empty() {
                    names.push(name);
                }
            }
        }
    }
    if names.is_empty() {
        // If JSON schema unexpected, do not wipe unrelated ports — return empty.
        return Ok(vec![]);
    }
    Ok(names)
}

pub fn cleanup_netlab_bridge(bridge: &str) -> HostResult<Vec<String>> {
    validate_iface_name(bridge)?;
    let ports = list_netlab_ports(bridge)?;
    let mut cmds = Vec::new();
    for p in ports {
        cmds.extend(detach_port(bridge, &p)?);
    }
    Ok(cmds)
}

pub fn equivalent_attach_cli(bridge: &str, veth: &str, vlan: u16) -> Vec<String> {
    vec![
        format_cli_command(
            "ovs-vsctl",
            &[
                "--may-exist",
                "add-port",
                bridge,
                veth,
                "tag",
                &vlan.to_string(),
            ],
        ),
        format_cli_command("ovs-vsctl", &["set", "Port", veth, &format!("tag={vlan}")]),
    ]
}

pub fn ensure_bridge_name(bridge: &str) -> HostResult<()> {
    if bridge != DEFAULT_BRIDGE && !bridge.starts_with("vmbr") && !bridge.starts_with("br") {
        return Err(HostError::InvalidArgument(format!(
            "bridge OVS non consentito: {bridge}"
        )));
    }
    validate_iface_name(bridge)
}
