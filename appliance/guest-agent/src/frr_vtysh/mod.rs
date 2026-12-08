//! FRRouting (`vtysh`) driver: static/dynamic routing, BFD, VXLAN/EVPN, NAT helpers.

mod config;
mod nat;
mod tables;
mod validation;
mod vtysh;

pub use config::*;
pub use nat::{apply_nat_rules, render_nat_add_rule, render_nat_ruleset, NatKind, NatRule};
pub use tables::{collect_forwarding_tables, ForwardingTables};
pub use validation::{
    validate_bgp_asn, validate_ospf_area_id, validate_router_id, validate_vxlan_vni,
};
pub use vtysh::{
    erase_startup_config, run_vtysh_lines, show_running_config, show_startup_config,
    vtysh_equivalent_commands, write_memory,
};

use crate::actions::GuestActionResult;
use crate::error::AgentResult;

pub fn apply_static_routes(routes: &[FrrStaticRoute]) -> AgentResult<GuestActionResult> {
    let lines = generate_static_routes(routes)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_static_routes".into();
    Ok(result)
}

pub fn apply_rip(cfg: &RipConfig) -> AgentResult<GuestActionResult> {
    let lines = generate_rip_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_rip".into();
    Ok(result)
}

pub fn apply_ospf(cfg: &OspfConfig) -> AgentResult<GuestActionResult> {
    let lines = generate_ospf_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_ospf".into();
    result.message = "OSPF configurato via vtysh".into();
    Ok(result)
}

pub fn apply_ospf6(cfg: &Ospf6Config) -> AgentResult<GuestActionResult> {
    let lines = generate_ospf6_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_ospf6".into();
    Ok(result)
}

pub fn apply_bgp(cfg: &BgpConfig) -> AgentResult<GuestActionResult> {
    let lines = generate_bgp_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_bgp".into();
    Ok(result)
}

pub fn apply_bfd(peers: &[BfdPeer]) -> AgentResult<GuestActionResult> {
    let lines = generate_bfd_config(peers)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_bfd".into();
    Ok(result)
}

pub fn apply_vxlan_evpn(cfg: &VxlanEvpnConfig) -> AgentResult<GuestActionResult> {
    let lines = generate_vxlan_evpn_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_vxlan_evpn".into();
    result.message = format!("VXLAN VNI {} + BGP EVPN applicati", cfg.vni);
    Ok(result)
}

pub fn apply_evpn_wizard(cfg: &EvpnWizardConfig) -> AgentResult<GuestActionResult> {
    let lines = generate_evpn_wizard_config(cfg)?;
    let mut result = run_vtysh_lines(&lines)?;
    result.action = "frr_evpn_wizard".into();
    result.message = format!(
        "Wizard EVPN applicato ({} VNI) — verificare con show bgp l2vpn evpn",
        cfg.mappings.len()
    );
    Ok(result)
}

pub fn export_configs() -> AgentResult<GuestActionResult> {
    let running = show_running_config()?;
    let startup = show_startup_config()?;
    Ok(GuestActionResult {
        success: true,
        action: "frr_export_configs".into(),
        message: "startup/running config esportate".into(),
        equivalent_cli_commands: vec![
            "vtysh -c 'show running-config'".into(),
            "vtysh -c 'show startup-config'".into(),
            "cat /etc/frr/frr.conf".into(),
        ],
        stdout: Some(format!(
            "=== running-config ===\n{running}\n=== startup-config ===\n{startup}"
        )),
        stderr: None,
    })
}
