//! Cellular 4G LTE / 5G NR modem attach via nearest Cell Tower + Central Office.

use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure};
use crate::services_manager::process::{is_dry_run, services_root};

const CELL_DIR: &str = "cellular";
const STATE_FILE: &str = "modem.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellularTech {
    Lte,
    Nr5g,
}

impl CellularTech {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lte => "lte",
            Self::Nr5g => "nr5g",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lte => "4G LTE",
            Self::Nr5g => "5G NR",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellularAttachRequest {
    pub technology: CellularTech,
    pub apn: String,
    #[serde(default)]
    pub imsi: Option<String>,
    #[serde(default)]
    pub tower_node_id: Option<String>,
    #[serde(default)]
    pub tower_mgmt_ip: Option<String>,
    #[serde(default)]
    pub central_office_ip: Option<String>,
    #[serde(default = "default_iface")]
    pub interface: String,
    /// Optional static IP from CO pool (CIDR). If absent, derived from IMSI hash.
    #[serde(default)]
    pub address_cidr: Option<String>,
}

fn default_iface() -> String {
    "wwan0".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellularModemState {
    pub attached: bool,
    pub technology: CellularTech,
    pub apn: String,
    pub imsi: String,
    pub interface: String,
    pub address_cidr: Option<String>,
    pub tower_node_id: Option<String>,
    pub rssi_dbm: Option<i32>,
    pub message: String,
}

fn cell_dir() -> PathBuf {
    services_root().join(CELL_DIR)
}

fn ensure_cell_dir() -> AgentResult<PathBuf> {
    let d = cell_dir();
    fs::create_dir_all(&d)?;
    Ok(d)
}

/// Derive a lab IP in 10.64.0.0/16 from IMSI / node hint.
pub fn derive_cellular_address(imsi: &str) -> String {
    let mut h: u32 = 0;
    for b in imsi.as_bytes() {
        h = h.wrapping_mul(31).wrapping_add(u32::from(*b));
    }
    let host = (h % 250) + 2; // .2–.251
    let third = ((h >> 8) % 254) + 1;
    format!("10.64.{third}.{host}/32")
}

pub fn render_cellular_resolv(apn: &str, dns: &str) -> String {
    format!("# APN={apn}\nnameserver {dns}\n")
}

pub fn attach_cellular(req: CellularAttachRequest) -> AgentResult<GuestActionResult> {
    if req.apn.trim().is_empty() {
        return Err(AgentError::InvalidArgument("APN obbligatorio".into()));
    }
    let imsi = req
        .imsi
        .clone()
        .unwrap_or_else(|| format!("00101{}", now_suffix()));
    let cidr = req
        .address_cidr
        .clone()
        .unwrap_or_else(|| derive_cellular_address(&imsi));
    // Validate CIDR roughly
    let _ = parse_v4_host(&cidr)?;

    let dir = ensure_cell_dir()?;
    let mut cmds = Vec::new();

    // Create / bring up cellular iface (dummy or existing).
    if !is_dry_run() {
        let _ = run_argv_allow_failure("ip", &["link", "add", &req.interface, "type", "dummy"]);
        cmds.push(format_cli_command(
            "ip",
            &["link", "add", &req.interface, "type", "dummy"],
        ));
        let _ = run_argv("ip", &["link", "set", "dev", &req.interface, "up"])?;
        cmds.push(format_cli_command(
            "ip",
            &["link", "set", "dev", &req.interface, "up"],
        ));
        let _ = run_argv_allow_failure("ip", &["addr", "flush", "dev", &req.interface]);
        let add = run_argv("ip", &["addr", "add", &cidr, "dev", &req.interface])?;
        cmds.push(add.cli);
        if let Some(co) = &req.central_office_ip {
            let gw = co.to_string();
            let _ = run_argv_allow_failure(
                "ip",
                &[
                    "route",
                    "replace",
                    "default",
                    "via",
                    &gw,
                    "dev",
                    &req.interface,
                ],
            );
            cmds.push(format_cli_command(
                "ip",
                &[
                    "route",
                    "replace",
                    "default",
                    "via",
                    &gw,
                    "dev",
                    &req.interface,
                ],
            ));
        }
    } else {
        cmds.push(format!(
            "# dry-run cellular attach {} APN={} {}",
            req.technology.label(),
            req.apn,
            cidr
        ));
    }

    let dns = req
        .central_office_ip
        .clone()
        .unwrap_or_else(|| "10.64.0.1".into());
    let resolv = render_cellular_resolv(&req.apn, &dns);
    fs::write(dir.join("resolv.cellular"), &resolv)?;

    let state = CellularModemState {
        attached: true,
        technology: req.technology,
        apn: req.apn.clone(),
        imsi,
        interface: req.interface.clone(),
        address_cidr: Some(cidr.clone()),
        tower_node_id: req.tower_node_id.clone(),
        rssi_dbm: Some(if req.technology == CellularTech::Nr5g {
            -68
        } else {
            -75
        }),
        message: format!(
            "Attached {} via tower {:?} APN={}",
            req.technology.label(),
            req.tower_node_id,
            req.apn
        ),
    };
    fs::write(dir.join(STATE_FILE), serde_json::to_string_pretty(&state)?)?;

    Ok(
        GuestActionResult::ok("cellular_attach", state.message.clone(), cmds).with_output(
            json!({
                "technology": req.technology,
                "apn": req.apn,
                "addressCidr": cidr,
                "interface": req.interface,
            })
            .to_string(),
            String::new(),
        ),
    )
}

pub fn detach_cellular(interface: &str) -> AgentResult<GuestActionResult> {
    let mut cmds = Vec::new();
    if !is_dry_run() {
        let _ = run_argv_allow_failure("ip", &["addr", "flush", "dev", interface]);
        let _ = run_argv_allow_failure("ip", &["link", "set", "dev", interface, "down"]);
        cmds.push(format_cli_command(
            "ip",
            &["link", "set", "dev", interface, "down"],
        ));
    }
    if let Ok(dir) = ensure_cell_dir() {
        let state = CellularModemState {
            attached: false,
            technology: CellularTech::Lte,
            apn: String::new(),
            imsi: String::new(),
            interface: interface.into(),
            address_cidr: None,
            tower_node_id: None,
            rssi_dbm: None,
            message: "Modem detached".into(),
        };
        let _ = fs::write(dir.join(STATE_FILE), serde_json::to_string_pretty(&state)?);
    }
    Ok(GuestActionResult::ok(
        "cellular_detach",
        format!("Dati mobili disattivati su {interface}"),
        cmds,
    ))
}

pub fn load_cellular_state() -> Option<CellularModemState> {
    let path = cell_dir().join(STATE_FILE);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn parse_v4_host(cidr: &str) -> AgentResult<Ipv4Addr> {
    let host = cidr.split('/').next().unwrap_or(cidr);
    host.parse::<Ipv4Addr>()
        .map_err(|_| AgentError::InvalidCidr(format!("IPv4 non valido: {cidr}")))
}

fn now_suffix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 1_000_000_000)
        .unwrap_or(0)
}

/// Coverage check: distance vs tower radius (metres). Used by orchestrator tests.
pub fn in_coverage(distance_m: f64, radius_m: f64) -> bool {
    distance_m >= 0.0 && distance_m <= radius_m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_address_stable() {
        let a = derive_cellular_address("001010123456789");
        let b = derive_cellular_address("001010123456789");
        assert_eq!(a, b);
        assert!(a.starts_with("10.64."));
        assert!(a.ends_with("/32"));
    }

    #[test]
    fn coverage_math() {
        assert!(in_coverage(50.0, 200.0));
        assert!(!in_coverage(250.0, 200.0));
    }

    #[test]
    fn resolv_mentions_apn() {
        let r = render_cellular_resolv("internet.4g", "10.64.0.1");
        assert!(r.contains("APN=internet.4g"));
        assert!(r.contains("nameserver 10.64.0.1"));
    }
}
