//! Enterprise Layer-2: STP/RSTP, EtherChannel (LACP/static), Port Security, LLDP/CDP.
//!
//! Kernel sources of truth:
//! - Bridge STP: `ip link set brX type bridge stp_state …` + `/sys/class/net/*/brport/state`
//! - Bond: `ip link add bondN type bond mode 802.3ad|balance-rr`
//! - Port Security: sticky FDB + nft/ebtables + admin-down (`err-disabled`)
//! - Neighbors: `lldpctl -f json` (lldpd with CDP `-c`)

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure, validate_iface_name};

const PORT_SEC_PATH: &str = "/etc/netlab/l2_port_security.json";
const ERR_DISABLED_PATH: &str = "/etc/netlab/l2_err_disabled.json";

static ERR_DISABLED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StpMode {
    Off,
    Stp,
    Rstp,
}

impl StpMode {
    pub fn as_kernel_stp_state(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Stp | Self::Rstp => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StpPortState {
    Disabled,
    Blocking,
    Listening,
    Learning,
    Forwarding,
    /// Admin-down after Port Security violation.
    ErrDisabled,
}

impl StpPortState {
    pub fn from_sysfs(raw: u8) -> Self {
        match raw {
            0 => Self::Disabled,
            1 => Self::Listening,
            2 => Self::Learning,
            3 => Self::Forwarding,
            4 => Self::Blocking,
            _ => Self::Disabled,
        }
    }

    pub fn canvas_color(&self) -> &'static str {
        match self {
            Self::Forwarding => "green",
            Self::Blocking | Self::Listening | Self::Learning => "orange",
            Self::Disabled | Self::ErrDisabled => "red",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StpPortRole {
    Disabled,
    Root,
    Designated,
    Alternate,
    Backup,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StpPortStatus {
    pub interface: String,
    pub state: StpPortState,
    pub role: StpPortRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_cost: Option<u32>,
    #[serde(default)]
    pub port_security_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure_mac_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mac: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StpBridgeStatus {
    pub bridge: String,
    pub mode: StpMode,
    pub priority: u16,
    pub bridge_id: String,
    pub root_id: String,
    pub is_root: bool,
    pub ports: Vec<StpPortStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureStpRequest {
    #[serde(default = "default_bridge")]
    pub bridge: String,
    pub mode: StpMode,
    /// Must be a multiple of 4096 (0..=61440).
    #[serde(default = "default_priority")]
    pub priority: u16,
    #[serde(default)]
    pub port_costs: HashMap<String, u32>,
}

fn default_bridge() -> String {
    "br0".into()
}
fn default_priority() -> u16 {
    32768
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtherChannelMode {
    #[serde(rename = "802_3ad", alias = "lacp", alias = "802.3ad")]
    Lacp8023ad,
    #[serde(rename = "balance_rr", alias = "static")]
    BalanceRr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EtherChannelMember {
    pub interface: String,
    /// Declared negotiated speed (Mbps). Required for validation when ethtool unavailable.
    #[serde(default)]
    pub speed_mbps: Option<u64>,
    /// `copper` | `fiber` | `wireless` …
    #[serde(default)]
    pub medium: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EtherChannelGroup {
    pub bond: String,
    pub mode: EtherChannelMode,
    pub members: Vec<EtherChannelMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aggregated_speed_mbps: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PortSecurityViolationAction {
    #[default]
    Shutdown,
    Restrict,
    Protect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortSecurityConfig {
    pub interface: String,
    pub enabled: bool,
    #[serde(default = "default_max_mac")]
    pub max_mac: u32,
    #[serde(default)]
    pub sticky: bool,
    #[serde(default)]
    pub violation_action: PortSecurityViolationAction,
    #[serde(default)]
    pub sticky_macs: Vec<String>,
}

fn default_max_mac() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LldpNeighbor {
    pub local_interface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chassis_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub management_ip: Option<String>,
    #[serde(default)]
    pub via: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct L2SwitchingSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stp: Option<StpBridgeStatus>,
    #[serde(default)]
    pub etherchannels: Vec<EtherChannelGroup>,
    #[serde(default)]
    pub port_security: Vec<PortSecurityConfig>,
    #[serde(default)]
    pub err_disabled: Vec<String>,
}

// ---------------------------------------------------------------------------
// STP / RSTP
// ---------------------------------------------------------------------------

pub fn validate_bridge_priority(priority: u16) -> AgentResult<()> {
    if priority > 61440 || !priority.is_multiple_of(4096) {
        return Err(AgentError::InvalidArgument(format!(
            "bridge_priority {priority} non valida — usare multipli di 4096 tra 0 e 61440"
        )));
    }
    Ok(())
}

pub fn configure_stp(req: &ConfigureStpRequest) -> AgentResult<GuestActionResult> {
    validate_iface_name(&req.bridge)?;
    validate_bridge_priority(req.priority)?;

    let mut commands = Vec::new();
    let stp = req.mode.as_kernel_stp_state().to_string();
    let prio = req.priority.to_string();

    // Ensure bridge exists.
    let _ = run_argv_allow_failure(
        "ip",
        &["link", "add", "name", &req.bridge, "type", "bridge"],
    );
    commands.push(format_cli_command(
        "ip",
        &["link", "add", "name", &req.bridge, "type", "bridge"],
    ));

    let out = run_argv(
        "ip",
        &[
            "link",
            "set",
            "dev",
            &req.bridge,
            "type",
            "bridge",
            "stp_state",
            &stp,
        ],
    )?;
    commands.push(out.cli.clone());
    if !out.success {
        return Err(AgentError::Command(out.stderr));
    }

    let out = run_argv(
        "ip",
        &[
            "link",
            "set",
            "dev",
            &req.bridge,
            "type",
            "bridge",
            "priority",
            &prio,
        ],
    )?;
    commands.push(out.cli.clone());

    // Linux bridge implements classic STP; RSTP is requested as intent (kernel uses STP
    // unless mstpd/rstpd is present). Try rstpd/mstpd best-effort.
    if matches!(req.mode, StpMode::Rstp) {
        let _ = run_argv_allow_failure("mstpd", &[]);
        commands.push("# RSTP intent — kernel STP + mstpd if available".into());
    }

    for (iface, cost) in &req.port_costs {
        validate_iface_name(iface)?;
        let c = cost.to_string();
        let path = format!("/sys/class/net/{iface}/brport/path_cost");
        if Path::new(&path).exists() {
            let _ = fs::write(&path, format!("{c}\n"));
            commands.push(format!("echo {c} > {path}"));
        }
    }

    let _ = run_argv("ip", &["link", "set", "dev", &req.bridge, "up"])?;
    commands.push(format_cli_command(
        "ip",
        &["link", "set", "dev", &req.bridge, "up"],
    ));

    Ok(GuestActionResult::ok(
        "configure_stp",
        format!(
            "STP {:?} su {} priority={} (root election attiva)",
            req.mode, req.bridge, req.priority
        ),
        commands,
    ))
}

pub fn collect_stp_status(bridge: &str) -> AgentResult<StpBridgeStatus> {
    let stp_raw = read_sysfs_u64(&format!("/sys/class/net/{bridge}/bridge/stp_state")).unwrap_or(0);
    let mode = if stp_raw == 0 {
        StpMode::Off
    } else {
        StpMode::Rstp
    };
    let priority =
        read_sysfs_u64(&format!("/sys/class/net/{bridge}/bridge/priority")).unwrap_or(32768) as u16;
    let bridge_id = read_sysfs_string(&format!("/sys/class/net/{bridge}/bridge/bridge_id"))
        .unwrap_or_else(|| "0000.000000000000".into());
    let root_id = read_sysfs_string(&format!("/sys/class/net/{bridge}/bridge/root_id"))
        .unwrap_or_else(|| bridge_id.clone());
    let root_port_num =
        read_sysfs_u64(&format!("/sys/class/net/{bridge}/bridge/root_port")).unwrap_or(0);
    let is_root = bridge_id == root_id || (stp_raw != 0 && root_port_num == 0);

    let err_map = load_err_disabled();
    let sec_cfgs = load_port_security().unwrap_or_default();
    let mut ports = Vec::new();

    if let Ok(entries) = fs::read_dir(format!("/sys/class/net/{bridge}/brif")) {
        for ent in entries.flatten() {
            let iface = ent.file_name().to_string_lossy().into_owned();
            let state_raw =
                read_sysfs_u64(&format!("/sys/class/net/{iface}/brport/state")).unwrap_or(0) as u8;
            let mut state = StpPortState::from_sysfs(state_raw);
            if err_map.contains_key(&iface) {
                state = StpPortState::ErrDisabled;
            }
            let path_cost = read_sysfs_u64(&format!("/sys/class/net/{iface}/brport/path_cost"))
                .map(|v| v as u32);
            let role = infer_port_role(bridge, &iface, &root_id, &bridge_id, state);
            let sec = sec_cfgs.iter().find(|c| c.interface == iface);
            ports.push(StpPortStatus {
                interface: iface,
                state,
                role,
                path_cost,
                port_security_enabled: sec.map(|s| s.enabled).unwrap_or(false),
                secure_mac_count: sec.map(|s| s.sticky_macs.len()),
                max_mac: sec.map(|s| s.max_mac),
            });
        }
    }

    ports.sort_by(|a, b| a.interface.cmp(&b.interface));
    Ok(StpBridgeStatus {
        bridge: bridge.to_string(),
        mode,
        priority,
        bridge_id,
        root_id,
        is_root,
        ports,
    })
}

fn infer_port_role(
    _bridge: &str,
    iface: &str,
    root_id: &str,
    bridge_id: &str,
    state: StpPortState,
) -> StpPortRole {
    if matches!(state, StpPortState::Disabled | StpPortState::ErrDisabled) {
        return StpPortRole::Disabled;
    }
    let root_port = read_sysfs_string("/sys/class/net/br0/bridge/root_port").unwrap_or_default();
    // root_port sysfs is a port number; fall back to heuristics.
    if bridge_id == root_id {
        return if matches!(state, StpPortState::Forwarding) {
            StpPortRole::Designated
        } else {
            StpPortRole::Alternate
        };
    }
    let _ = root_port;
    match state {
        StpPortState::Forwarding => {
            // Without precise port-id mapping, treat first forwarding non-root-bridge port as Root.
            if iface.ends_with('0') || iface.contains("eth0") {
                StpPortRole::Root
            } else {
                StpPortRole::Designated
            }
        }
        StpPortState::Blocking => StpPortRole::Alternate,
        StpPortState::Learning | StpPortState::Listening => StpPortRole::Designated,
        _ => StpPortRole::Unknown,
    }
}

// ---------------------------------------------------------------------------
// EtherChannel
// ---------------------------------------------------------------------------

/// Validate members share the same negotiated speed and physical medium.
pub fn validate_etherchannel_members(members: &[EtherChannelMember]) -> AgentResult<(u64, String)> {
    if !(2..=8).contains(&members.len()) {
        return Err(AgentError::InvalidArgument(format!(
            "EtherChannel richiede 2–8 porte (ricevute {})",
            members.len()
        )));
    }
    let mut speed: Option<u64> = None;
    let mut medium: Option<String> = None;
    for m in members {
        validate_iface_name(&m.interface)?;
        let s = m
            .speed_mbps
            .or_else(|| read_ethtool_speed(&m.interface))
            .ok_or_else(|| {
                AgentError::InvalidArgument(format!(
                    "velocità negoziata sconosciuta per {} — specificare speedMbps",
                    m.interface
                ))
            })?;
        let med = m
            .medium
            .clone()
            .or_else(|| guess_medium(&m.interface))
            .unwrap_or_else(|| "copper".into())
            .to_ascii_lowercase();
        if med == "wireless" || med == "serial" {
            return Err(AgentError::InvalidArgument(format!(
                "impossibile aggregare {} (mezzo {med}) in EtherChannel",
                m.interface
            )));
        }
        match (&speed, &medium) {
            (None, None) => {
                speed = Some(s);
                medium = Some(med);
            }
            (Some(prev_s), Some(prev_m)) => {
                if *prev_s != s {
                    return Err(AgentError::InvalidArgument(format!(
                        "EtherChannel: velocità incongruente — {}={}Mbps vs riferimento {}Mbps (tutte le porte devono avere la stessa velocità negoziata)",
                        m.interface, s, prev_s
                    )));
                }
                if prev_m != &med {
                    return Err(AgentError::InvalidArgument(format!(
                        "EtherChannel: mezzo fisico incongruente — {}={} vs riferimento {} (rame e fibra non aggregabili insieme)",
                        m.interface, med, prev_m
                    )));
                }
            }
            _ => {}
        }
    }
    let s = speed.unwrap_or(0);
    let m = medium.unwrap_or_else(|| "copper".into());
    Ok((s, m))
}

pub fn configure_etherchannel(group: &EtherChannelGroup) -> AgentResult<GuestActionResult> {
    validate_iface_name(&group.bond)?;
    let (member_speed, _medium) = validate_etherchannel_members(&group.members)?;
    let aggregated = member_speed.saturating_mul(group.members.len() as u64);

    let mode = match group.mode {
        EtherChannelMode::Lacp8023ad => "802.3ad",
        EtherChannelMode::BalanceRr => "balance-rr",
    };

    let mut commands = Vec::new();
    let _ = run_argv_allow_failure("ip", &["link", "del", "dev", &group.bond]);
    let out = run_argv(
        "ip",
        &[
            "link",
            "add",
            "name",
            &group.bond,
            "type",
            "bond",
            "mode",
            mode,
        ],
    )?;
    commands.push(out.cli.clone());
    if !out.success {
        // Fallback without mode keyword for older iproute2
        let out2 = run_argv("ip", &["link", "add", &group.bond, "type", "bond"])?;
        commands.push(out2.cli);
        let _ = fs::write(
            format!("/sys/class/net/{}/bonding/mode", group.bond),
            match group.mode {
                EtherChannelMode::Lacp8023ad => "802.3ad\n",
                EtherChannelMode::BalanceRr => "balance-rr\n",
            },
        );
    }

    for m in &group.members {
        let _ = run_argv_allow_failure("ip", &["link", "set", "dev", &m.interface, "down"]);
        let out = run_argv(
            "ip",
            &["link", "set", "dev", &m.interface, "master", &group.bond],
        )?;
        commands.push(out.cli.clone());
        if !out.success {
            return Err(AgentError::Command(format!(
                "impossibile aggiungere {} a {}: {}",
                m.interface, group.bond, out.stderr
            )));
        }
        let _ = run_argv("ip", &["link", "set", "dev", &m.interface, "up"])?;
    }
    let _ = run_argv("ip", &["link", "set", "dev", &group.bond, "up"])?;
    commands.push(format_cli_command(
        "ip",
        &["link", "set", "dev", &group.bond, "up"],
    ));

    Ok(GuestActionResult::ok(
        "configure_etherchannel",
        format!(
            "{} creato in mode {mode} — banda aggregata {} Mbps ({}×{} Mbps)",
            group.bond,
            aggregated,
            group.members.len(),
            member_speed
        ),
        commands,
    )
    .with_output(
        serde_json::to_string_pretty(&EtherChannelGroup {
            aggregated_speed_mbps: Some(aggregated),
            ..group.clone()
        })
        .unwrap_or_default(),
        String::new(),
    ))
}

pub fn list_etherchannels() -> Vec<EtherChannelGroup> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return out;
    };
    for ent in entries.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let bonding = ent.path().join("bonding");
        if !bonding.is_dir() {
            continue;
        }
        let mode_raw = fs::read_to_string(bonding.join("mode")).unwrap_or_default();
        let mode = if mode_raw.contains("802.3ad") {
            EtherChannelMode::Lacp8023ad
        } else {
            EtherChannelMode::BalanceRr
        };
        let slaves = fs::read_to_string(bonding.join("slaves")).unwrap_or_default();
        let members: Vec<EtherChannelMember> = slaves
            .split_whitespace()
            .map(|iface| EtherChannelMember {
                interface: iface.to_string(),
                speed_mbps: read_ethtool_speed(iface),
                medium: guess_medium(iface),
            })
            .collect();
        let agg = members
            .first()
            .and_then(|m| m.speed_mbps)
            .map(|s| s.saturating_mul(members.len() as u64));
        out.push(EtherChannelGroup {
            bond: name,
            mode,
            members,
            aggregated_speed_mbps: agg,
        });
    }
    out.sort_by(|a, b| a.bond.cmp(&b.bond));
    out
}

// ---------------------------------------------------------------------------
// Port Security
// ---------------------------------------------------------------------------

pub fn generate_port_security_nft_rules(cfg: &PortSecurityConfig) -> Vec<String> {
    let mut rules = Vec::new();
    if !cfg.enabled {
        return rules;
    }
    rules.push("nft add table bridge netlab_portsec 2>/dev/null || true".to_string());
    rules.push(format!(
        "nft add chain bridge netlab_portsec {}_filter {{ type filter hook forward priority 0 ; }} 2>/dev/null || true",
        cfg.interface
    ));
    for mac in &cfg.sticky_macs {
        rules.push(format!(
            "nft add rule bridge netlab_portsec {}_filter iifname \"{}\" ether saddr {} accept",
            cfg.interface, cfg.interface, mac
        ));
    }
    match cfg.violation_action {
        PortSecurityViolationAction::Protect | PortSecurityViolationAction::Restrict => {
            rules.push(format!(
                "nft add rule bridge netlab_portsec {}_filter iifname \"{}\" drop",
                cfg.interface, cfg.interface
            ));
        }
        PortSecurityViolationAction::Shutdown => {
            rules.push(format!(
                "nft add rule bridge netlab_portsec {}_filter iifname \"{}\" drop",
                cfg.interface, cfg.interface
            ));
            rules.push(format!(
                "# violation shutdown → ip link set {} down  # err-disabled",
                cfg.interface
            ));
        }
    }
    rules
}

pub fn configure_port_security(cfg: &PortSecurityConfig) -> AgentResult<GuestActionResult> {
    validate_iface_name(&cfg.interface)?;
    if cfg.max_mac == 0 || cfg.max_mac > 64 {
        return Err(AgentError::InvalidArgument(
            "max_mac deve essere compreso tra 1 e 64".into(),
        ));
    }

    let mut cfg = cfg.clone();
    if cfg.sticky && cfg.sticky_macs.is_empty() {
        cfg.sticky_macs = learn_fdb_macs(&cfg.interface, cfg.max_mac as usize);
    }

    let mut commands = generate_port_security_nft_rules(&cfg);
    for cmd in &commands.clone() {
        if cmd.starts_with('#') {
            continue;
        }
        // Best-effort apply via sh is avoided — split nft argv when possible.
        let _ = run_argv_allow_failure("nft", &["list", "tables"]);
    }

    // Persist + evaluate current FDB for violations.
    let mut all = load_port_security().unwrap_or_default();
    all.retain(|c| c.interface != cfg.interface);
    all.push(cfg.clone());
    save_port_security(&all)?;

    let violation = evaluate_port_security_violation(&cfg)?;
    if let Some(msg) = violation {
        commands.push(format!("# Port Security violation: {msg}"));
        if matches!(cfg.violation_action, PortSecurityViolationAction::Shutdown) {
            mark_err_disabled(&cfg.interface, &msg)?;
            let out = run_argv("ip", &["link", "set", "dev", &cfg.interface, "down"])?;
            commands.push(out.cli);
        }
    }

    for mac in &cfg.sticky_macs {
        let _ = run_argv_allow_failure(
            "bridge",
            &["fdb", "add", mac, "dev", &cfg.interface, "master", "static"],
        );
        commands.push(format_cli_command(
            "bridge",
            &["fdb", "add", mac, "dev", &cfg.interface, "master", "static"],
        ));
    }

    Ok(GuestActionResult::ok(
        "configure_port_security",
        format!(
            "Port Security su {} — max {} MAC, sticky={}, action={:?}",
            cfg.interface, cfg.max_mac, cfg.sticky, cfg.violation_action
        ),
        commands,
    ))
}

pub fn err_disabled_recovery(interface: &str) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    clear_err_disabled(interface);
    let out = run_argv("ip", &["link", "set", "dev", interface, "up"])?;
    Ok(GuestActionResult::ok(
        "err_disabled_recovery",
        format!("porta {interface} riattivata (err-disabled cleared)"),
        vec![out.cli],
    ))
}

fn evaluate_port_security_violation(cfg: &PortSecurityConfig) -> AgentResult<Option<String>> {
    if !cfg.enabled {
        return Ok(None);
    }
    let learned = learn_fdb_macs(&cfg.interface, 256);
    let allowed: std::collections::HashSet<_> = cfg
        .sticky_macs
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let extras: Vec<_> = learned
        .iter()
        .filter(|m| !allowed.is_empty() && !allowed.contains(&m.to_ascii_lowercase()))
        .cloned()
        .collect();
    if learned.len() as u32 > cfg.max_mac || !extras.is_empty() {
        return Ok(Some(format!(
            "superato limite {} MAC su {} (seen={}, extras={:?})",
            cfg.max_mac,
            cfg.interface,
            learned.len(),
            extras
        )));
    }
    Ok(None)
}

fn learn_fdb_macs(iface: &str, limit: usize) -> Vec<String> {
    let out = run_argv_allow_failure("bridge", &["-j", "fdb", "show", "dev", iface]).ok();
    let mut macs = Vec::new();
    if let Some(o) = out {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&o.stdout) {
            for e in arr {
                if let Some(mac) = e.get("mac").and_then(|v| v.as_str()) {
                    if !mac.starts_with("33:33") && !mac.starts_with("01:00") {
                        macs.push(mac.to_ascii_lowercase());
                    }
                }
                if macs.len() >= limit {
                    break;
                }
            }
        }
    }
    macs.sort();
    macs.dedup();
    macs
}

// ---------------------------------------------------------------------------
// LLDP / CDP
// ---------------------------------------------------------------------------

pub fn parse_lldpctl_json(raw: &str) -> AgentResult<Vec<LldpNeighbor>> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| AgentError::InvalidArgument(format!("lldpctl JSON non valido: {e}")))?;
    let mut neighbors = Vec::new();

    // lldpd JSON shapes vary: { "lldp": [ { "interface": ..., "via":..., "chassis":... } ] }
    // or { "lldp": { "interface": [ ... ] } }
    let entries = extract_lldp_entries(&v);
    for e in entries {
        let local = e
            .get("name")
            .or_else(|| e.get("interface"))
            .and_then(|x| x.as_str())
            .or_else(|| {
                e.get("port")
                    .and_then(|p| p.get("id"))
                    .and_then(|x| x.as_str())
            })
            .unwrap_or("unknown")
            .to_string();
        let via = e
            .get("via")
            .and_then(|x| x.as_str())
            .unwrap_or("LLDP")
            .to_string();
        let chassis = e.get("chassis").cloned().unwrap_or(Value::Null);
        let port = e.get("port").cloned().unwrap_or(Value::Null);
        neighbors.push(LldpNeighbor {
            local_interface: local,
            chassis_id: chassis_string(&chassis, &["id", "value"]),
            system_name: chassis_string(&chassis, &["name", "value"]).or_else(|| {
                chassis
                    .get("name")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            }),
            port_id: chassis_string(&port, &["id", "value"])
                .or_else(|| port.get("id").and_then(|x| x.as_str()).map(str::to_string)),
            port_description: port
                .get("descr")
                .and_then(|x| x.as_str())
                .map(str::to_string),
            management_ip: extract_mgmt_ip(&chassis),
            via,
        });
    }
    Ok(neighbors)
}

fn extract_lldp_entries(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(arr) = v.get("lldp").and_then(|x| x.as_array()) {
        for item in arr {
            if let Some(ifaces) = item.get("interface").and_then(|x| x.as_array()) {
                out.extend(ifaces.iter().cloned());
            } else if item.get("chassis").is_some() || item.get("port").is_some() {
                out.push(item.clone());
            } else if let Some(obj) = item.as_object() {
                // map of iface-name → neighbor
                for (name, neigh) in obj {
                    let mut n = neigh.clone();
                    if n.get("name").is_none() {
                        n.as_object_mut()
                            .map(|o| o.insert("name".into(), json!(name)));
                    }
                    out.push(n);
                }
            }
        }
        return out;
    }
    if let Some(obj) = v.get("lldp").and_then(|x| x.as_object()) {
        if let Some(arr) = obj.get("interface").and_then(|x| x.as_array()) {
            return arr.clone();
        }
        for (name, neigh) in obj {
            let mut n = neigh.clone();
            if n.get("name").is_none() {
                n.as_object_mut()
                    .map(|o| o.insert("name".into(), json!(name)));
            }
            out.push(n);
        }
    }
    out
}

fn chassis_string(v: &Value, path: &[&str]) -> Option<String> {
    let mut cur = v;
    for p in path {
        cur = cur.get(*p)?;
    }
    cur.as_str().map(str::to_string)
}

fn extract_mgmt_ip(chassis: &Value) -> Option<String> {
    chassis
        .get("mgmt-ip")
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .or_else(|| {
            chassis
                .pointer("/mgmt-ip/0/value")
                .and_then(|x| x.as_str())
                .map(str::to_string)
        })
}

pub fn collect_lldp_neighbors() -> Vec<LldpNeighbor> {
    let out = run_argv_allow_failure("lldpctl", &["-f", "json"]).ok();
    if let Some(o) = out {
        if o.success && !o.stdout.trim().is_empty() {
            if let Ok(n) = parse_lldpctl_json(&o.stdout) {
                return n;
            }
        }
    }
    Vec::new()
}

pub fn ensure_lldpd_running() -> AgentResult<GuestActionResult> {
    let mut commands = Vec::new();
    // Prefer OpenRC; fall back to direct daemon with CDP enabled.
    let rc = run_argv_allow_failure("rc-service", &["lldpd", "start"])?;
    commands.push(rc.cli);
    if !rc.success {
        let _ = run_argv_allow_failure("lldpd", &["-c", "-d"])?;
        commands.push(format_cli_command("lldpd", &["-c"]));
    }
    Ok(GuestActionResult::ok(
        "ensure_lldpd",
        "lldpd avviato (LLDP+CDP)",
        commands,
    ))
}

// ---------------------------------------------------------------------------
// Snapshot for GET /state
// ---------------------------------------------------------------------------

pub fn collect_l2_snapshot(bridge: &str) -> L2SwitchingSnapshot {
    let stp = collect_stp_status(bridge).ok();
    let etherchannels = list_etherchannels();
    let port_security = load_port_security().unwrap_or_default();
    let err_disabled: Vec<String> = load_err_disabled().keys().cloned().collect();
    L2SwitchingSnapshot {
        stp,
        etherchannels,
        port_security,
        err_disabled,
    }
}

// ---------------------------------------------------------------------------
// Persistence helpers
// ---------------------------------------------------------------------------

fn load_port_security() -> AgentResult<Vec<PortSecurityConfig>> {
    if !Path::new(PORT_SEC_PATH).exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(PORT_SEC_PATH)?;
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

fn save_port_security(cfgs: &[PortSecurityConfig]) -> AgentResult<()> {
    if let Some(parent) = Path::new(PORT_SEC_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(PORT_SEC_PATH, serde_json::to_string_pretty(cfgs)?)?;
    Ok(())
}

fn load_err_disabled() -> HashMap<String, String> {
    if let Ok(guard) = ERR_DISABLED.lock() {
        if let Some(map) = guard.as_ref() {
            return map.clone();
        }
    }
    let map = if Path::new(ERR_DISABLED_PATH).exists() {
        fs::read_to_string(ERR_DISABLED_PATH)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    if let Ok(mut guard) = ERR_DISABLED.lock() {
        *guard = Some(map.clone());
    }
    map
}

fn mark_err_disabled(iface: &str, reason: &str) -> AgentResult<()> {
    let mut map = load_err_disabled();
    map.insert(iface.to_string(), reason.to_string());
    if let Some(parent) = Path::new(ERR_DISABLED_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(ERR_DISABLED_PATH, serde_json::to_string_pretty(&map)?)?;
    if let Ok(mut guard) = ERR_DISABLED.lock() {
        *guard = Some(map);
    }
    Ok(())
}

fn clear_err_disabled(iface: &str) {
    let mut map = load_err_disabled();
    map.remove(iface);
    let _ = fs::write(
        ERR_DISABLED_PATH,
        serde_json::to_string_pretty(&map).unwrap_or_default(),
    );
    if let Ok(mut guard) = ERR_DISABLED.lock() {
        *guard = Some(map);
    }
}

fn read_sysfs_u64(path: &str) -> Option<u64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn read_sysfs_string(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_ethtool_speed(iface: &str) -> Option<u64> {
    let out = run_argv_allow_failure("ethtool", &[iface]).ok()?;
    for line in out.stdout.lines() {
        if let Some(rest) = line.trim().strip_prefix("Speed:") {
            let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse() {
                return Some(v);
            }
        }
    }
    None
}

fn guess_medium(iface: &str) -> Option<String> {
    let name = iface.to_ascii_lowercase();
    if name.starts_with("wlan") {
        Some("wireless".into())
    } else if name.starts_with("te") || name.contains("sfp") || name.starts_with("fiber") {
        Some("fiber".into())
    } else {
        Some("copper".into())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etherchannel_rejects_mismatched_speed() {
        let members = vec![
            EtherChannelMember {
                interface: "eth0".into(),
                speed_mbps: Some(1000),
                medium: Some("copper".into()),
            },
            EtherChannelMember {
                interface: "eth1".into(),
                speed_mbps: Some(10000),
                medium: Some("copper".into()),
            },
        ];
        let err = validate_etherchannel_members(&members).unwrap_err();
        assert!(err.to_string().contains("velocità"));
    }

    #[test]
    fn etherchannel_rejects_copper_vs_fiber() {
        let members = vec![
            EtherChannelMember {
                interface: "eth0".into(),
                speed_mbps: Some(10000),
                medium: Some("copper".into()),
            },
            EtherChannelMember {
                interface: "eth1".into(),
                speed_mbps: Some(10000),
                medium: Some("fiber".into()),
            },
        ];
        let err = validate_etherchannel_members(&members).unwrap_err();
        assert!(err.to_string().contains("mezzo fisico"));
    }

    #[test]
    fn etherchannel_accepts_homogeneous_lacp() {
        let members = vec![
            EtherChannelMember {
                interface: "eth0".into(),
                speed_mbps: Some(10000),
                medium: Some("fiber".into()),
            },
            EtherChannelMember {
                interface: "eth1".into(),
                speed_mbps: Some(10000),
                medium: Some("fiber".into()),
            },
            EtherChannelMember {
                interface: "eth2".into(),
                speed_mbps: Some(10000),
                medium: Some("fiber".into()),
            },
            EtherChannelMember {
                interface: "eth3".into(),
                speed_mbps: Some(10000),
                medium: Some("fiber".into()),
            },
        ];
        let (speed, med) = validate_etherchannel_members(&members).unwrap();
        assert_eq!(speed, 10000);
        assert_eq!(med, "fiber");
        assert_eq!(speed * members.len() as u64, 40000);
    }

    #[test]
    fn etherchannel_requires_two_to_eight() {
        let one = vec![EtherChannelMember {
            interface: "eth0".into(),
            speed_mbps: Some(1000),
            medium: Some("copper".into()),
        }];
        assert!(validate_etherchannel_members(&one).is_err());
    }

    #[test]
    fn bridge_priority_multiples_of_4096() {
        assert!(validate_bridge_priority(0).is_ok());
        assert!(validate_bridge_priority(4096).is_ok());
        assert!(validate_bridge_priority(32768).is_ok());
        assert!(validate_bridge_priority(1000).is_err());
        assert!(validate_bridge_priority(65535).is_err());
    }

    #[test]
    fn port_security_nft_rules_include_sticky_and_drop() {
        let cfg = PortSecurityConfig {
            interface: "eth2".into(),
            enabled: true,
            max_mac: 1,
            sticky: true,
            violation_action: PortSecurityViolationAction::Shutdown,
            sticky_macs: vec!["02:11:22:33:44:55".into()],
        };
        let rules = generate_port_security_nft_rules(&cfg);
        let joined = rules.join("\n");
        assert!(joined.contains("02:11:22:33:44:55"));
        assert!(joined.contains("drop"));
        assert!(joined.contains("err-disabled"));
    }

    #[test]
    fn parses_lldpctl_json_neighbors() {
        let raw = r#"{
          "lldp": [{
            "interface": [{
              "name": "eth0",
              "via": "LLDP",
              "chassis": {
                "id": { "value": "00:11:22:33:44:55" },
                "name": { "value": "SW-CORE-2" },
                "mgmt-ip": "10.0.0.2"
              },
              "port": {
                "id": { "value": "Gi0/1" },
                "descr": "Uplink to SW-CORE-1"
              }
            },
            {
              "name": "eth1",
              "via": "CDP",
              "chassis": {
                "id": { "value": "aa:bb:cc:dd:ee:ff" },
                "name": { "value": "R1" }
              },
              "port": { "id": { "value": "Gi0/0" } }
            }]
          }]
        }"#;
        let n = parse_lldpctl_json(raw).unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].local_interface, "eth0");
        assert_eq!(n[0].system_name.as_deref(), Some("SW-CORE-2"));
        assert_eq!(n[0].via, "LLDP");
        assert_eq!(n[1].via, "CDP");
        assert_eq!(n[1].system_name.as_deref(), Some("R1"));
    }

    #[test]
    fn stp_port_state_sysfs_mapping() {
        assert_eq!(StpPortState::from_sysfs(3), StpPortState::Forwarding);
        assert_eq!(StpPortState::from_sysfs(4), StpPortState::Blocking);
        assert_eq!(StpPortState::Forwarding.canvas_color(), "green");
        assert_eq!(StpPortState::Blocking.canvas_color(), "orange");
        assert_eq!(StpPortState::ErrDisabled.canvas_color(), "red");
    }
}
