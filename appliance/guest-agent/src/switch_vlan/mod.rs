//! Linux VLAN-aware bridge switchport management (Access / Trunk 802.1Q) and SVI.

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, validate_iface_name};
use crate::netlink_ip::CidrAddress;

/// Validate IEEE 802.1Q VLAN ID (1–4094).
pub fn validate_vlan_id(vlan_id: u16) -> AgentResult<()> {
    if !(1..=4094).contains(&vlan_id) {
        return Err(AgentError::InvalidArgument(format!(
            "VLAN ID {vlan_id} fuori range (ammessi 1–4094)"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchportMode {
    Access,
    Trunk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchportConfig {
    pub bridge: String,
    pub interface: String,
    pub mode: SwitchportMode,
    /// Access VLAN, or native VLAN for trunk.
    pub vlan_id: u16,
    /// Allowed VLANs on trunk (ignored for access).
    #[serde(default)]
    pub allowed_vlans: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SviConfig {
    pub bridge: String,
    pub vlan_id: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_cidr: Option<String>,
    #[serde(default)]
    pub up: bool,
}

/// Ensure a VLAN-aware bridge exists.
pub fn ensure_vlan_aware_bridge(bridge: &str) -> AgentResult<GuestActionResult> {
    validate_iface_name(bridge)?;
    let mut commands = Vec::new();

    let exists = std::path::Path::new(&format!("/sys/class/net/{bridge}")).exists();
    if !exists {
        let add = run_argv("ip", &["link", "add", "name", bridge, "type", "bridge"])?;
        commands.push(add.cli.clone());
        if !add.success {
            return Err(AgentError::Command(add.stderr));
        }
    } else {
        commands.push(format_cli_command(
            "ip",
            &["link", "add", "name", bridge, "type", "bridge"],
        ));
    }

    let vlan_filtering = run_argv(
        "ip",
        &[
            "link",
            "set",
            "dev",
            bridge,
            "type",
            "bridge",
            "vlan_filtering",
            "1",
        ],
    )?;
    commands.push(vlan_filtering.cli.clone());
    if !vlan_filtering.success {
        // Some kernels expose via sysfs only.
        let sysfs = format!("/sys/class/net/{bridge}/bridge/vlan_filtering");
        if std::path::Path::new(&sysfs).exists() {
            std::fs::write(&sysfs, b"1")?;
            commands.push(format!("echo 1 > {sysfs}"));
        } else if !exists {
            return Err(AgentError::Command(vlan_filtering.stderr));
        }
    }

    let up = run_argv("ip", &["link", "set", "dev", bridge, "up"])?;
    commands.push(up.cli);

    Ok(GuestActionResult::ok(
        "ensure_vlan_aware_bridge",
        format!("bridge VLAN-aware '{bridge}' pronto"),
        commands,
    ))
}

/// Generate the exact `bridge vlan` argv sequence for Access/Trunk (also used in tests).
pub fn switchport_cli_plan(cfg: &SwitchportConfig) -> AgentResult<Vec<String>> {
    validate_iface_name(&cfg.bridge)?;
    validate_iface_name(&cfg.interface)?;
    validate_vlan_id(cfg.vlan_id)?;

    let mut cmds = vec![
        format_cli_command("ip", &["link", "set", "dev", &cfg.interface, "master", &cfg.bridge]),
        format_cli_command(
            "bridge",
            &["vlan", "del", "dev", &cfg.interface, "vid", "1"],
        ),
    ];

    match cfg.mode {
        SwitchportMode::Access => {
            cmds.push(format_cli_command(
                "bridge",
                &[
                    "vlan",
                    "add",
                    "dev",
                    &cfg.interface,
                    "vid",
                    &cfg.vlan_id.to_string(),
                    "pvid",
                    "untagged",
                ],
            ));
        }
        SwitchportMode::Trunk => {
            let mut vids = cfg.allowed_vlans.clone();
            if vids.is_empty() {
                vids.push(cfg.vlan_id);
            }
            for vid in &vids {
                validate_vlan_id(*vid)?;
            }
            // Native / PVID
            cmds.push(format_cli_command(
                "bridge",
                &[
                    "vlan",
                    "add",
                    "dev",
                    &cfg.interface,
                    "vid",
                    &cfg.vlan_id.to_string(),
                    "pvid",
                    "untagged",
                ],
            ));
            for vid in vids {
                if vid == cfg.vlan_id {
                    continue;
                }
                cmds.push(format_cli_command(
                    "bridge",
                    &[
                        "vlan",
                        "add",
                        "dev",
                        &cfg.interface,
                        "vid",
                        &vid.to_string(),
                        "tagged",
                    ],
                ));
            }
        }
    }
    cmds.push(format_cli_command(
        "ip",
        &["link", "set", "dev", &cfg.interface, "up"],
    ));
    Ok(cmds)
}

pub fn configure_switchport(cfg: &SwitchportConfig) -> AgentResult<GuestActionResult> {
    let _ = ensure_vlan_aware_bridge(&cfg.bridge)?;
    let plan = switchport_cli_plan(cfg)?;
    let mut executed = Vec::new();

    // Enslave
    let master = run_argv(
        "ip",
        &["link", "set", "dev", &cfg.interface, "master", &cfg.bridge],
    )?;
    executed.push(master.cli.clone());
    if !master.success {
        return Err(AgentError::Command(master.stderr));
    }

    let _ = run_argv("bridge", &["vlan", "del", "dev", &cfg.interface, "vid", "1"]);
    executed.push(format_cli_command(
        "bridge",
        &["vlan", "del", "dev", &cfg.interface, "vid", "1"],
    ));

    match cfg.mode {
        SwitchportMode::Access => {
            let vid = cfg.vlan_id.to_string();
            let add = run_argv(
                "bridge",
                &[
                    "vlan",
                    "add",
                    "dev",
                    &cfg.interface,
                    "vid",
                    &vid,
                    "pvid",
                    "untagged",
                ],
            )?;
            executed.push(add.cli.clone());
            if !add.success {
                return Err(AgentError::Command(add.stderr));
            }
        }
        SwitchportMode::Trunk => {
            let mut vids = cfg.allowed_vlans.clone();
            if vids.is_empty() {
                vids.push(cfg.vlan_id);
            }
            for vid in &vids {
                validate_vlan_id(*vid)?;
            }
            let native = cfg.vlan_id.to_string();
            let add_native = run_argv(
                "bridge",
                &[
                    "vlan",
                    "add",
                    "dev",
                    &cfg.interface,
                    "vid",
                    &native,
                    "pvid",
                    "untagged",
                ],
            )?;
            executed.push(add_native.cli.clone());
            if !add_native.success {
                return Err(AgentError::Command(add_native.stderr));
            }
            for vid in vids {
                if vid == cfg.vlan_id {
                    continue;
                }
                let v = vid.to_string();
                let add = run_argv(
                    "bridge",
                    &[
                        "vlan",
                        "add",
                        "dev",
                        &cfg.interface,
                        "vid",
                        &v,
                        "tagged",
                    ],
                )?;
                executed.push(add.cli.clone());
                if !add.success {
                    return Err(AgentError::Command(add.stderr));
                }
            }
        }
    }

    let up = run_argv("ip", &["link", "set", "dev", &cfg.interface, "up"])?;
    executed.push(up.cli);

    // Prefer the validated plan for equivalent_cli_commands (stable Cisco-like mapping).
    let _ = plan;
    Ok(GuestActionResult::ok(
        "configure_switchport",
        format!(
            "switchport {:?} su {} (VLAN {})",
            cfg.mode, cfg.interface, cfg.vlan_id
        ),
        switchport_cli_plan(cfg)?,
    ))
}

/// Create / configure an SVI (`vlan.<id>` on the bridge) for L3.
pub fn configure_svi(cfg: &SviConfig) -> AgentResult<GuestActionResult> {
    validate_iface_name(&cfg.bridge)?;
    validate_vlan_id(cfg.vlan_id)?;
    let _ = ensure_vlan_aware_bridge(&cfg.bridge)?;

    let svi = format!("vlan.{}", cfg.vlan_id);
    let mut commands = Vec::new();

    if !std::path::Path::new(&format!("/sys/class/net/{svi}")).exists() {
        let add = run_argv(
            "ip",
            &[
                "link",
                "add",
                "link",
                &cfg.bridge,
                "name",
                &svi,
                "type",
                "vlan",
                "id",
                &cfg.vlan_id.to_string(),
            ],
        )?;
        commands.push(add.cli.clone());
        if !add.success {
            return Err(AgentError::Command(add.stderr));
        }
    } else {
        commands.push(format_cli_command(
            "ip",
            &[
                "link",
                "add",
                "link",
                &cfg.bridge,
                "name",
                &svi,
                "type",
                "vlan",
                "id",
                &cfg.vlan_id.to_string(),
            ],
        ));
    }

    // Self VID on bridge for SVI.
    let vid = cfg.vlan_id.to_string();
    let br_vlan = run_argv(
        "bridge",
        &[
            "vlan",
            "add",
            "dev",
            &cfg.bridge,
            "vid",
            &vid,
            "self",
        ],
    )?;
    commands.push(br_vlan.cli);

    if let Some(cidr) = &cfg.address_cidr {
        let parsed = CidrAddress::parse(cidr)?;
        let canonical = parsed.as_canonical();
        let addr = run_argv("ip", &["addr", "replace", &canonical, "dev", &svi])?;
        commands.push(addr.cli.clone());
        if !addr.success {
            return Err(AgentError::Command(addr.stderr));
        }
    }

    if cfg.up {
        let up = run_argv("ip", &["link", "set", "dev", &svi, "up"])?;
        commands.push(up.cli);
    }

    Ok(GuestActionResult::ok(
        "configure_svi",
        format!("SVI {svi} configurata"),
        commands,
    ))
}

/// Router-on-a-Stick sub-interface `parent.vlan`.
pub fn configure_router_on_a_stick(
    parent: &str,
    vlan_id: u16,
    address_cidr: &str,
) -> AgentResult<GuestActionResult> {
    validate_iface_name(parent)?;
    validate_vlan_id(vlan_id)?;
    let cidr = CidrAddress::parse(address_cidr)?;
    let canonical = cidr.as_canonical();
    let sub = format!("{parent}.{vlan_id}");
    let mut commands = Vec::new();

    let add = run_argv(
        "ip",
        &[
            "link",
            "add",
            "link",
            parent,
            "name",
            &sub,
            "type",
            "vlan",
            "id",
            &vlan_id.to_string(),
        ],
    )?;
    commands.push(add.cli.clone());
    // Ignore "File exists"
    let addr = run_argv("ip", &["addr", "replace", &canonical, "dev", &sub])?;
    commands.push(addr.cli.clone());
    if !addr.success {
        return Err(AgentError::Command(addr.stderr));
    }
    let up = run_argv("ip", &["link", "set", "dev", &sub, "up"])?;
    commands.push(up.cli);

    Ok(GuestActionResult::ok(
        "configure_router_on_a_stick",
        format!("sub-interfaccia {sub} con {canonical}"),
        commands,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_vlan_range() {
        assert!(validate_vlan_id(1).is_ok());
        assert!(validate_vlan_id(4094).is_ok());
        assert!(validate_vlan_id(0).is_err());
        assert!(validate_vlan_id(4095).is_err());
    }

    #[test]
    fn trunk_plan_emits_tagged_and_native() {
        let cfg = SwitchportConfig {
            bridge: "br0".into(),
            interface: "eth1".into(),
            mode: SwitchportMode::Trunk,
            vlan_id: 10,
            allowed_vlans: vec![10, 20, 30],
        };
        let plan = switchport_cli_plan(&cfg).unwrap();
        let joined = plan.join("\n");
        assert!(joined.contains("ip link set dev eth1 master br0"));
        assert!(joined.contains("bridge vlan add dev eth1 vid 10 pvid untagged"));
        assert!(joined.contains("bridge vlan add dev eth1 vid 20 tagged"));
        assert!(joined.contains("bridge vlan add dev eth1 vid 30 tagged"));
    }

    #[test]
    fn access_plan_single_pvid() {
        let cfg = SwitchportConfig {
            bridge: "br0".into(),
            interface: "eth2".into(),
            mode: SwitchportMode::Access,
            vlan_id: 100,
            allowed_vlans: vec![],
        };
        let plan = switchport_cli_plan(&cfg).unwrap();
        assert!(plan.iter().any(|c| c.contains("vid 100 pvid untagged")));
        assert!(!plan.iter().any(|c| c.contains("tagged")));
    }
}
