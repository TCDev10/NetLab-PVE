//! Perimeter firewall appliance: zone-based stateful nftables, NAT/DNAT,
//! strongSwan IKEv2 site-to-site (`swanctl`), and Suricata IDS/IPS (eve.json).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure, validate_iface_name};

const CFG_PATH: &str = "/etc/netlab/perimeter_fw.json";
const NFT_TABLE: &str = "perimeter_fw";
const NAT_TABLE: &str = "perimeter_nat";
const SWANCTL_CONF: &str = "/etc/swanctl/conf.d/netlab-s2s.conf";
const SURICATA_YAML: &str = "/etc/suricata/suricata-netlab.yaml";
const SURICATA_EVE: &str = "/var/log/suricata/eve.json";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityZone {
    Wan,
    Lan,
    Dmz,
    Mgmt,
}

impl SecurityZone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wan => "wan",
            Self::Lan => "lan",
            Self::Dmz => "dmz",
            Self::Mgmt => "mgmt",
        }
    }

    pub fn parse(s: &str) -> AgentResult<Self> {
        match s.to_ascii_lowercase().as_str() {
            "wan" => Ok(Self::Wan),
            "lan" => Ok(Self::Lan),
            "dmz" => Ok(Self::Dmz),
            "mgmt" | "management" => Ok(Self::Mgmt),
            other => Err(AgentError::InvalidArgument(format!(
                "zona sconosciuta: {other} (wan|lan|dmz|mgmt)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FwAction {
    Accept,
    Drop,
    Reject,
}

impl FwAction {
    fn nft(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Drop => "drop",
            Self::Reject => "reject",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneInterfaceAssignment {
    pub interface: String,
    pub zone: SecurityZone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZonePolicyRule {
    pub id: u32,
    pub source_zone: SecurityZone,
    pub dest_zone: SecurityZone,
    /// `any` | `tcp` | `udp` | `icmp`
    #[serde(default = "default_proto")]
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dport: Option<u16>,
    pub action: FwAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Live counters filled by `collect_rule_counters` (not persisted as source of truth).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packets: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

fn default_proto() -> String {
    "any".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerimeterNatRule {
    pub id: u32,
    /// `masquerade` | `dnat`
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wan_interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wan_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpsecTunnelConfig {
    pub name: String,
    pub local_endpoint: String,
    pub remote_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_shared_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_cert: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_cert: Option<String>,
    pub local_subnet: String,
    pub remote_subnet: String,
    #[serde(default = "default_local_id")]
    pub local_id: String,
    #[serde(default = "default_remote_id")]
    pub remote_id: String,
    /// e.g. aes256gcm16-sha256
    #[serde(default = "default_esp")]
    pub esp_proposal: String,
    #[serde(default = "default_ike")]
    pub ike_proposal: String,
}

fn default_local_id() -> String {
    "fw-local".into()
}
fn default_remote_id() -> String {
    "fw-remote".into()
}
fn default_esp() -> String {
    "aes256gcm16-sha256".into()
}
fn default_ike() -> String {
    "aes256gcm16-prfsha256-ecp256".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuricataMode {
    Ids,
    Ips,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuricataConfig {
    pub mode: SuricataMode,
    #[serde(default = "default_suricata_iface")]
    pub interface: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_suricata_iface() -> String {
    "eth0".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PerimeterFirewallConfig {
    #[serde(default)]
    pub zones: Vec<ZoneInterfaceAssignment>,
    #[serde(default)]
    pub rules: Vec<ZonePolicyRule>,
    #[serde(default)]
    pub nat_rules: Vec<PerimeterNatRule>,
    #[serde(default)]
    pub ipsec_tunnels: Vec<IpsecTunnelConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suricata: Option<SuricataConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuricataAlert {
    pub timestamp: String,
    pub severity: u8,
    pub signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PerimeterFirewallSnapshot {
    pub config: PerimeterFirewallConfig,
    #[serde(default)]
    pub rules_with_counters: Vec<ZonePolicyRule>,
    #[serde(default)]
    pub ipsec_sas: Vec<IpsecSaStatus>,
    #[serde(default)]
    pub suricata_alerts: Vec<SuricataAlert>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpsecSaStatus {
    pub name: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_host: Option<String>,
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

pub fn load_config() -> PerimeterFirewallConfig {
    if !Path::new(CFG_PATH).exists() {
        return default_config();
    }
    fs::read_to_string(CFG_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(default_config)
}

fn default_config() -> PerimeterFirewallConfig {
    PerimeterFirewallConfig {
        zones: vec![],
        // Default inter-zone baseline (WAN→LAN/DMZ drop is implicit via policy drop
        // after established/related; LAN→WAN accept as explicit convenience rule).
        rules: vec![ZonePolicyRule {
            id: 1,
            source_zone: SecurityZone::Lan,
            dest_zone: SecurityZone::Wan,
            protocol: "any".into(),
            dport: None,
            action: FwAction::Accept,
            comment: Some("LAN → WAN outbound".into()),
            packets: None,
            bytes: None,
        }],
        nat_rules: vec![],
        ipsec_tunnels: vec![],
        suricata: None,
    }
}

pub fn save_config(cfg: &PerimeterFirewallConfig) -> AgentResult<()> {
    if let Some(parent) = Path::new(CFG_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(CFG_PATH, serde_json::to_string_pretty(cfg)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// nftables generation (pure — unit tested)
// ---------------------------------------------------------------------------

fn ifaces_in_zone(zones: &[ZoneInterfaceAssignment], zone: SecurityZone) -> Vec<&str> {
    zones
        .iter()
        .filter(|z| z.zone == zone)
        .map(|z| z.interface.as_str())
        .collect()
}

/// Render complete inet filter + ip nat ruleset for the perimeter firewall.
/// Always emits `ct state established,related accept` first in forward/input.
pub fn render_perimeter_nftables(cfg: &PerimeterFirewallConfig) -> AgentResult<String> {
    for z in &cfg.zones {
        validate_iface_name(&z.interface)?;
    }
    for r in &cfg.rules {
        validate_zone_rule(r)?;
    }
    for n in &cfg.nat_rules {
        validate_nat(n)?;
    }

    let mut out = String::new();
    out.push_str(&format!("table inet {NFT_TABLE} {{\n"));

    // Named sets per zone (empty sets are valid).
    for zone in [
        SecurityZone::Wan,
        SecurityZone::Lan,
        SecurityZone::Dmz,
        SecurityZone::Mgmt,
    ] {
        let members = ifaces_in_zone(&cfg.zones, zone);
        out.push_str(&format!("  set {}_ifaces {{ type ifname; ", zone.as_str()));
        if !members.is_empty() {
            out.push_str("elements = { ");
            out.push_str(
                &members
                    .iter()
                    .map(|i| format!("\"{i}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            out.push_str(" }; ");
        }
        out.push_str("}\n");
    }

    out.push_str("  chain input {\n");
    out.push_str("    type filter hook input priority 0; policy drop;\n");
    out.push_str("    ct state established,related accept\n");
    out.push_str("    ct state invalid drop\n");
    out.push_str("    iif \"lo\" accept\n");
    out.push_str("    ip protocol icmp accept\n");
    out.push_str("    meta l4proto ipv6-icmp accept\n");
    out.push_str("  }\n");

    out.push_str("  chain forward {\n");
    out.push_str("    type filter hook forward priority 0; policy drop;\n");
    // CRITICAL: return traffic for allowed outbound sessions.
    out.push_str("    ct state established,related accept\n");
    out.push_str("    ct state invalid drop\n");

    for r in &cfg.rules {
        out.push_str("    ");
        out.push_str(&render_forward_match(r));
        out.push_str(&format!(
            " counter {} comment \"rule-{}\"\n",
            r.action.nft(),
            r.id
        ));
    }

    // Implicit default: everything else hits chain policy drop (WAN→LAN/DMZ blocked).
    out.push_str("  }\n");

    out.push_str("  chain output {\n");
    out.push_str("    type filter hook output priority 0; policy accept;\n");
    out.push_str("    ct state established,related accept\n");
    out.push_str("  }\n");
    out.push_str("}\n\n");

    // NAT table
    out.push_str(&format!("table ip {NAT_TABLE} {{\n"));
    out.push_str("  chain postrouting {\n");
    out.push_str("    type nat hook postrouting priority 100; policy accept;\n");
    for n in cfg.nat_rules.iter().filter(|n| n.kind == "masquerade") {
        let wan = n.wan_interface.as_deref().unwrap_or("eth0");
        out.push_str(&format!(
            "    oifname \"{wan}\" counter masquerade comment \"nat-{}\"\n",
            n.id
        ));
    }
    // Also masquerade any WAN zone interface if no explicit masquerade rules.
    if !cfg.nat_rules.iter().any(|n| n.kind == "masquerade") {
        for iface in ifaces_in_zone(&cfg.zones, SecurityZone::Wan) {
            out.push_str(&format!(
                "    oifname \"{iface}\" counter masquerade comment \"wan-masq\"\n"
            ));
        }
    }
    out.push_str("  }\n");
    out.push_str("  chain prerouting {\n");
    out.push_str("    type nat hook prerouting priority -100; policy accept;\n");
    for n in cfg.nat_rules.iter().filter(|n| n.kind == "dnat") {
        let wan = n.wan_interface.as_deref().unwrap_or("eth0");
        let proto = n.protocol.as_deref().unwrap_or("tcp");
        let wan_port = n.wan_port.unwrap_or(443);
        let to_addr = n
            .to_address
            .as_deref()
            .ok_or_else(|| AgentError::InvalidArgument("DNAT richiede toAddress".into()))?;
        let to_port = n.to_port.unwrap_or(wan_port);
        out.push_str(&format!(
            "    iifname \"{wan}\" {proto} dport {wan_port} counter dnat to {to_addr}:{to_port} comment \"nat-{}\"\n",
            n.id
        ));
    }
    out.push_str("  }\n");
    out.push_str("}\n");

    Ok(out)
}

fn render_forward_match(r: &ZonePolicyRule) -> String {
    let mut parts = Vec::new();
    parts.push(format!("iifname @{}_ifaces", r.source_zone.as_str()));
    parts.push(format!("oifname @{}_ifaces", r.dest_zone.as_str()));
    let proto = r.protocol.to_ascii_lowercase();
    if proto != "any" && proto != "*" {
        if proto == "icmp" {
            parts.push("ip protocol icmp".into());
        } else {
            parts.push(proto);
            if let Some(port) = r.dport {
                parts.push(format!("dport {port}"));
            }
        }
    }
    parts.join(" ")
}

fn validate_zone_rule(r: &ZonePolicyRule) -> AgentResult<()> {
    let p = r.protocol.to_ascii_lowercase();
    if !matches!(p.as_str(), "any" | "*" | "tcp" | "udp" | "icmp") {
        return Err(AgentError::InvalidArgument(format!(
            "protocollo non supportato: {}",
            r.protocol
        )));
    }
    if let Some(c) = &r.comment {
        if c.len() > 128 || c.contains('"') {
            return Err(AgentError::InvalidArgument(
                "commento regola non valido".into(),
            ));
        }
    }
    Ok(())
}

fn validate_nat(n: &PerimeterNatRule) -> AgentResult<()> {
    match n.kind.as_str() {
        "masquerade" => {
            if let Some(w) = &n.wan_interface {
                validate_iface_name(w)?;
            }
        }
        "dnat" => {
            if n.to_address.is_none() {
                return Err(AgentError::InvalidArgument(
                    "DNAT richiede toAddress".into(),
                ));
            }
            if let Some(w) = &n.wan_interface {
                validate_iface_name(w)?;
            }
        }
        other => {
            return Err(AgentError::InvalidArgument(format!(
                "kind NAT sconosciuto: {other}"
            )));
        }
    }
    Ok(())
}

/// Check syntax with `nft -c -f` then apply atomically (replace table contents).
/// Validation always runs *before* deleting live tables so a syntax error never
/// leaves the appliance without a policy.
pub fn apply_perimeter_nftables(cfg: &PerimeterFirewallConfig) -> AgentResult<GuestActionResult> {
    let ruleset = render_perimeter_nftables(cfg)?;
    let mut commands = Vec::new();

    let tmp = std::env::temp_dir().join(format!("netlab-perimeter-{}.nft", std::process::id()));
    fs::write(&tmp, &ruleset)?;
    let tmp_str = tmp.display().to_string();

    let check = run_argv("nft", &["-c", "-f", &tmp_str])?;
    commands.push(format_cli_command("nft", &["-c", "-f", &tmp_str]));
    if !check.success {
        let _ = fs::remove_file(&tmp);
        return Err(AgentError::Command(format!(
            "nft -c validazione fallita — policy precedente lasciata intatta: {}",
            check.stderr.trim()
        )));
    }

    // Only after a clean check: replace our tables (never wipe host firewall wholesale).
    let _ = run_argv_allow_failure("nft", &["delete", "table", "inet", NFT_TABLE]);
    let _ = run_argv_allow_failure("nft", &["delete", "table", "ip", NAT_TABLE]);
    commands.push(format_cli_command(
        "nft",
        &["delete", "table", "inet", NFT_TABLE],
    ));

    let apply = run_argv("nft", &["-f", &tmp_str])?;
    commands.push(format_cli_command("nft", &["-f", &tmp_str]));
    let _ = fs::remove_file(&tmp);
    if !apply.success {
        return Err(AgentError::Command(format!(
            "nft -f fallito: {}",
            apply.stderr.trim()
        )));
    }

    save_config(cfg)?;
    commands.push(format!("# saved {CFG_PATH}"));

    Ok(GuestActionResult::ok(
        "apply_perimeter_firewall",
        format!(
            "perimeter firewall applicato ({} zone, {} regole, {} NAT)",
            cfg.zones.len(),
            cfg.rules.len(),
            cfg.nat_rules.len()
        ),
        commands,
    )
    .with_output(ruleset, apply.stderr))
}

pub fn assign_zones(assignments: Vec<ZoneInterfaceAssignment>) -> AgentResult<GuestActionResult> {
    for a in &assignments {
        validate_iface_name(&a.interface)?;
    }
    let mut cfg = load_config();
    cfg.zones = assignments;
    apply_perimeter_nftables(&cfg)
}

pub fn set_zone_rules(rules: Vec<ZonePolicyRule>) -> AgentResult<GuestActionResult> {
    let mut cfg = load_config();
    cfg.rules = rules;
    apply_perimeter_nftables(&cfg)
}

pub fn set_nat_rules(nat_rules: Vec<PerimeterNatRule>) -> AgentResult<GuestActionResult> {
    let mut cfg = load_config();
    cfg.nat_rules = nat_rules;
    apply_perimeter_nftables(&cfg)
}

/// Parse `nft -j list table inet perimeter_fw` counters for rule-N comments.
pub fn collect_rule_counters(rules: &[ZonePolicyRule]) -> Vec<ZonePolicyRule> {
    let out = run_argv_allow_failure("nft", &["-j", "list", "table", "inet", NFT_TABLE]);
    let Ok(o) = out else {
        return rules.to_vec();
    };
    if !o.success {
        return rules.to_vec();
    }
    let Ok(v) = serde_json::from_str::<Value>(&o.stdout) else {
        return rules.to_vec();
    };
    let mut updated = rules.to_vec();
    for r in &mut updated {
        let needle = format!("rule-{}", r.id);
        if let Some((pkts, bytes)) = find_counter_for_comment(&v, &needle) {
            r.packets = Some(pkts);
            r.bytes = Some(bytes);
        }
    }
    updated
}

fn find_counter_for_comment(v: &Value, comment: &str) -> Option<(u64, u64)> {
    let arr = v.get("nftables")?.as_array()?;
    for item in arr {
        let rule = item.get("rule")?;
        let comment_match = rule
            .get("comment")
            .and_then(|c| c.as_str())
            .map(|c| c == comment)
            .unwrap_or(false)
            || rule
                .get("expr")
                .and_then(|e| e.as_array())
                .map(|exprs| {
                    exprs.iter().any(|e| {
                        e.get("comment")
                            .and_then(|c| c.as_str())
                            .map(|c| c == comment)
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
        if !comment_match {
            continue;
        }
        if let Some(counter) = rule.get("counter") {
            let pkts = counter.get("packets")?.as_u64()?;
            let bytes = counter.get("bytes")?.as_u64()?;
            return Some((pkts, bytes));
        }
        if let Some(exprs) = rule.get("expr").and_then(|e| e.as_array()) {
            for e in exprs {
                if let Some(c) = e.get("counter") {
                    let pkts = c.get("packets")?.as_u64()?;
                    let bytes = c.get("bytes")?.as_u64()?;
                    return Some((pkts, bytes));
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// IPSec IKEv2 (swanctl)
// ---------------------------------------------------------------------------

/// Pure swanctl.conf generator (unit-tested).
pub fn render_swanctl_conf(tunnels: &[IpsecTunnelConfig]) -> AgentResult<String> {
    let mut out = String::from("# Generated by netlab-guest-agent perimeter_firewall\n");
    out.push_str("connections {\n");
    for t in tunnels {
        validate_ipsec(t)?;
        let auth = if t.pre_shared_key.is_some() {
            "psk"
        } else {
            "pubkey"
        };
        out.push_str(&format!("  {} {{\n", t.name));
        out.push_str(&format!("    local_addrs = {}\n", t.local_endpoint));
        out.push_str(&format!("    remote_addrs = {}\n", t.remote_endpoint));
        out.push_str("    local {\n");
        out.push_str(&format!("      auth = {auth}\n"));
        out.push_str(&format!("      id = {}\n", t.local_id));
        if let Some(cert) = &t.local_cert {
            out.push_str(&format!("      certs = {cert}\n"));
        }
        out.push_str("    }\n");
        out.push_str("    remote {\n");
        out.push_str(&format!("      auth = {auth}\n"));
        out.push_str(&format!("      id = {}\n", t.remote_id));
        if let Some(cert) = &t.remote_cert {
            out.push_str(&format!("      certs = {cert}\n"));
        }
        out.push_str("    }\n");
        out.push_str("    children {\n");
        out.push_str("      net {\n");
        out.push_str(&format!("        local_ts = {}\n", t.local_subnet));
        out.push_str(&format!("        remote_ts = {}\n", t.remote_subnet));
        out.push_str(&format!("        esp_proposals = {}\n", t.esp_proposal));
        out.push_str("        start_action = start\n");
        out.push_str("      }\n");
        out.push_str("    }\n");
        out.push_str("    version = 2\n");
        out.push_str(&format!("    proposals = {}\n", t.ike_proposal));
        out.push_str("  }\n");
    }
    out.push_str("}\n\n");
    out.push_str("secrets {\n");
    for t in tunnels {
        if let Some(psk) = &t.pre_shared_key {
            out.push_str(&format!("  ike-{} {{\n", t.name));
            out.push_str(&format!("    id-a = {}\n", t.local_id));
            out.push_str(&format!("    id-b = {}\n", t.remote_id));
            out.push_str(&format!("    secret = \"{}\"\n", escape_psk(psk)));
            out.push_str("  }\n");
        }
    }
    out.push_str("}\n");
    Ok(out)
}

fn escape_psk(psk: &str) -> String {
    psk.replace('\\', "\\\\").replace('"', "\\\"")
}

fn validate_ipsec(t: &IpsecTunnelConfig) -> AgentResult<()> {
    if t.name.is_empty()
        || t.name
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    {
        return Err(AgentError::InvalidArgument(
            "nome tunnel IPSec non valido".into(),
        ));
    }
    if t.local_subnet.is_empty() || t.remote_subnet.is_empty() {
        return Err(AgentError::InvalidArgument(
            "localSubnet e remoteSubnet obbligatori".into(),
        ));
    }
    if t.pre_shared_key.is_none() && t.local_cert.is_none() {
        return Err(AgentError::InvalidArgument(
            "specificare preSharedKey oppure certificati Mini-CA".into(),
        ));
    }
    // Prefer AES-GCM / SHA-256 family.
    if !t.esp_proposal.contains("aes256") && !t.esp_proposal.contains("aes128") {
        return Err(AgentError::InvalidArgument(
            "esp_proposal deve includere AES (es. aes256gcm16-sha256)".into(),
        ));
    }
    Ok(())
}

pub fn configure_ipsec_tunnels(tunnels: Vec<IpsecTunnelConfig>) -> AgentResult<GuestActionResult> {
    let conf = render_swanctl_conf(&tunnels)?;
    let mut commands = Vec::new();

    if let Some(parent) = Path::new(SWANCTL_CONF).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(SWANCTL_CONF, &conf)?;
    commands.push(format!("# wrote {SWANCTL_CONF}"));

    let _ = run_argv_allow_failure("rc-service", &["strongswan", "start"]);
    let _ = run_argv_allow_failure("rc-service", &["charon", "start"]);
    commands.push(format_cli_command("rc-service", &["strongswan", "start"]));

    let load = run_argv_allow_failure("swanctl", &["--load-all"])?;
    commands.push(load.cli.clone());
    if !load.success {
        // Fallback older swanctl
        let _ = run_argv_allow_failure("swanctl", &["--load-conns"]);
        let _ = run_argv_allow_failure("swanctl", &["--load-creds"]);
        commands.push(format_cli_command("swanctl", &["--load-conns"]));
    }

    for t in &tunnels {
        let _ = run_argv_allow_failure("swanctl", &["--initiate", "--child", "net"]);
        commands.push(format!(
            "swanctl --initiate --child net  # tunnel {}",
            t.name
        ));
    }

    let mut cfg = load_config();
    cfg.ipsec_tunnels = tunnels;
    save_config(&cfg)?;

    Ok(GuestActionResult::ok(
        "configure_ipsec_ikev2",
        "tunnel IPSec IKEv2 configurato (swanctl)",
        commands,
    )
    .with_output(conf, load.stderr))
}

pub fn collect_ipsec_sa_status() -> Vec<IpsecSaStatus> {
    let out = run_argv_allow_failure("swanctl", &["--list-sas", "--raw"]).ok();
    let Some(o) = out else {
        return Vec::new();
    };
    parse_swanctl_sas(&o.stdout)
}

/// Minimal parser for `swanctl --list-sas` text (also accepts ESTABLISHED markers).
pub fn parse_swanctl_sas(raw: &str) -> Vec<IpsecSaStatus> {
    let mut out = Vec::new();
    let mut current: Option<IpsecSaStatus> = None;
    for line in raw.lines() {
        let t = line.trim();
        // swanctl --list-sas: `site-a-b: #2, ESTABLISHED, IKEv2, …`
        if let Some((name, rest)) = t.split_once(':') {
            let name = name.trim();
            let rest = rest.trim();
            let looks_like_sa = !name.is_empty()
                && !name.contains(' ')
                && (rest.is_empty()
                    || rest.starts_with('#')
                    || rest.contains("ESTABLISHED")
                    || rest.contains("CONNECTING")
                    || rest.contains("IKE"));
            if looks_like_sa && !matches!(name, "local" | "remote" | "child") {
                if let Some(c) = current.take() {
                    out.push(c);
                }
                let mut state = "UNKNOWN".to_string();
                if rest.contains("ESTABLISHED") {
                    state = "ESTABLISHED".into();
                } else if rest.contains("CONNECTING") {
                    state = "CONNECTING".into();
                }
                current = Some(IpsecSaStatus {
                    name: name.to_string(),
                    state,
                    local_host: None,
                    remote_host: None,
                });
                continue;
            }
        }
        if let Some(ref mut c) = current {
            if t.contains("ESTABLISHED") {
                c.state = "ESTABLISHED".into();
            } else if t.contains("CONNECTING") {
                c.state = "CONNECTING".into();
            }
            if let Some(rest) = t.strip_prefix("local:") {
                c.local_host = Some(rest.trim().to_string());
            }
            if let Some(rest) = t.strip_prefix("remote:") {
                c.remote_host = Some(rest.trim().to_string());
            }
        }
    }
    if let Some(c) = current {
        out.push(c);
    }
    // Fallback: single blob containing ESTABLISHED
    if out.is_empty() && raw.contains("ESTABLISHED") {
        out.push(IpsecSaStatus {
            name: "ike".into(),
            state: "ESTABLISHED".into(),
            local_host: None,
            remote_host: None,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Suricata IDS/IPS
// ---------------------------------------------------------------------------

pub fn render_suricata_yaml(cfg: &SuricataConfig) -> AgentResult<String> {
    validate_iface_name(&cfg.interface)?;
    let runmode = match cfg.mode {
        SuricataMode::Ids => "workers",
        SuricataMode::Ips => "workers",
    };
    let af = match cfg.mode {
        SuricataMode::Ids => format!(
            "af-packet:\n  - interface: {}\n    cluster-id: 99\n    cluster-type: cluster_flow\n    defrag: yes\n",
            cfg.interface
        ),
        SuricataMode::Ips => format!(
            "nfq:\n  mode: accept\n  repeat-mark: 1\n  repeat-mask: 1\n# inline IPS via NFQUEUE on {}\n",
            cfg.interface
        ),
    };
    Ok(format!(
        "%YAML 1.1\n---\n# Generated by netlab-guest-agent\nvar-log-dir: /var/log/suricata/\ndefault-log-dir: /var/log/suricata/\n\nrunmode: {runmode}\n\n{af}\noutputs:\n  - eve-log:\n      enabled: yes\n      filetype: regular\n      filename: eve.json\n      types:\n        - alert:\n            payload: no\n            http-body: no\n\napp-layer:\n  protocols:\n    http:\n      enabled: yes\n    tls:\n      enabled: yes\n\ndefault-rule-path: /etc/suricata/rules\nrule-files:\n  - emerging-threats.rules\n  - suricata.rules\n"
    ))
}

pub fn configure_suricata(cfg: SuricataConfig) -> AgentResult<GuestActionResult> {
    let yaml = render_suricata_yaml(&cfg)?;
    let mut commands = Vec::new();

    if let Some(parent) = Path::new(SURICATA_YAML).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::create_dir_all("/var/log/suricata");
    let _ = fs::create_dir_all("/etc/suricata/rules");
    // Ensure a minimal local rule file exists if ET open not yet fetched.
    let local_rules = PathBuf::from("/etc/suricata/rules/suricata.rules");
    if !local_rules.exists() {
        fs::write(
            &local_rules,
            "# NetLab placeholder — replace with Emerging Threats Open\n",
        )?;
    }
    fs::write(SURICATA_YAML, &yaml)?;
    commands.push(format!("# wrote {SURICATA_YAML}"));

    // Validate config when suricata binary present.
    let check = run_argv_allow_failure("suricata", &["-T", "-c", SURICATA_YAML])?;
    commands.push(check.cli.clone());
    if !check.success && check.stderr.contains("error") {
        return Err(AgentError::Command(format!(
            "suricata -T validazione fallita: {}",
            check.stderr.trim()
        )));
    }

    if cfg.enabled {
        let _ = run_argv_allow_failure("rc-service", &["suricata", "stop"]);
        match cfg.mode {
            SuricataMode::Ids => {
                let _ = run_argv_allow_failure(
                    "suricata",
                    &["-c", SURICATA_YAML, "-i", &cfg.interface, "-D"],
                );
                commands.push(format_cli_command(
                    "suricata",
                    &["-c", SURICATA_YAML, "-i", &cfg.interface, "-D"],
                ));
            }
            SuricataMode::Ips => {
                // NFQUEUE inline — also add nft rule to divert traffic.
                let _ = run_argv_allow_failure(
                    "nft",
                    &[
                        "add", "rule", "inet", NFT_TABLE, "forward", "counter", "queue", "num", "0",
                    ],
                );
                let _ = run_argv_allow_failure("suricata", &["-c", SURICATA_YAML, "-q", "0", "-D"]);
                commands.push(format_cli_command(
                    "suricata",
                    &["-c", SURICATA_YAML, "-q", "0", "-D"],
                ));
            }
        }
    }

    let mut fw = load_config();
    fw.suricata = Some(cfg);
    save_config(&fw)?;

    Ok(GuestActionResult::ok(
        "configure_suricata",
        "Suricata configurato (eve.json → alert feed)",
        commands,
    )
    .with_output(yaml, check.stderr))
}

/// Parse Suricata EVE JSONL alerts (unit-tested).
pub fn parse_suricata_eve_alerts(raw: &str, limit: usize) -> Vec<SuricataAlert> {
    let mut alerts = Vec::new();
    for line in raw.lines().rev() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("event_type").and_then(|e| e.as_str()) != Some("alert") {
            continue;
        }
        let alert = v.get("alert").cloned().unwrap_or(Value::Null);
        alerts.push(SuricataAlert {
            timestamp: v
                .get("timestamp")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string(),
            severity: alert.get("severity").and_then(|s| s.as_u64()).unwrap_or(3) as u8,
            signature: alert
                .get("signature")
                .and_then(|s| s.as_str())
                .unwrap_or("alert")
                .to_string(),
            category: alert
                .get("category")
                .and_then(|s| s.as_str())
                .map(str::to_string),
            src_ip: v.get("src_ip").and_then(|s| s.as_str()).map(str::to_string),
            dest_ip: v
                .get("dest_ip")
                .and_then(|s| s.as_str())
                .map(str::to_string),
            proto: v.get("proto").and_then(|s| s.as_str()).map(str::to_string),
            action: alert
                .get("action")
                .and_then(|s| s.as_str())
                .map(str::to_string),
        });
        if alerts.len() >= limit {
            break;
        }
    }
    alerts
}

pub fn collect_suricata_alerts(limit: usize) -> Vec<SuricataAlert> {
    let path = Path::new(SURICATA_EVE);
    if !path.exists() {
        return Vec::new();
    }
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_suricata_eve_alerts(&raw, limit)
}

pub fn collect_perimeter_snapshot() -> PerimeterFirewallSnapshot {
    let config = load_config();
    let rules_with_counters = collect_rule_counters(&config.rules);
    let ipsec_sas = collect_ipsec_sa_status();
    let suricata_alerts = collect_suricata_alerts(50);
    PerimeterFirewallSnapshot {
        config,
        rules_with_counters,
        ipsec_sas,
        suricata_alerts,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cfg() -> PerimeterFirewallConfig {
        PerimeterFirewallConfig {
            zones: vec![
                ZoneInterfaceAssignment {
                    interface: "eth0".into(),
                    zone: SecurityZone::Wan,
                },
                ZoneInterfaceAssignment {
                    interface: "eth1".into(),
                    zone: SecurityZone::Lan,
                },
                ZoneInterfaceAssignment {
                    interface: "eth2".into(),
                    zone: SecurityZone::Dmz,
                },
            ],
            rules: vec![
                ZonePolicyRule {
                    id: 1,
                    source_zone: SecurityZone::Lan,
                    dest_zone: SecurityZone::Wan,
                    protocol: "any".into(),
                    dport: None,
                    action: FwAction::Accept,
                    comment: Some("LAN outbound".into()),
                    packets: None,
                    bytes: None,
                },
                ZonePolicyRule {
                    id: 2,
                    source_zone: SecurityZone::Wan,
                    dest_zone: SecurityZone::Dmz,
                    protocol: "tcp".into(),
                    dport: Some(443),
                    action: FwAction::Accept,
                    comment: Some("HTTPS to DMZ".into()),
                    packets: None,
                    bytes: None,
                },
                ZonePolicyRule {
                    id: 3,
                    source_zone: SecurityZone::Wan,
                    dest_zone: SecurityZone::Lan,
                    protocol: "any".into(),
                    dport: None,
                    action: FwAction::Drop,
                    comment: Some("block WAN to LAN".into()),
                    packets: None,
                    bytes: None,
                },
            ],
            nat_rules: vec![
                PerimeterNatRule {
                    id: 10,
                    kind: "masquerade".into(),
                    wan_interface: Some("eth0".into()),
                    protocol: None,
                    wan_port: None,
                    to_address: None,
                    to_port: None,
                    comment: None,
                },
                PerimeterNatRule {
                    id: 11,
                    kind: "dnat".into(),
                    wan_interface: Some("eth0".into()),
                    protocol: Some("tcp".into()),
                    wan_port: Some(443),
                    to_address: Some("172.16.1.10".into()),
                    to_port: Some(443),
                    comment: Some("WAN:443 -> DMZ".into()),
                },
            ],
            ipsec_tunnels: vec![],
            suricata: None,
        }
    }

    #[test]
    fn nftables_includes_established_related_first() {
        let nft = render_perimeter_nftables(&sample_cfg()).unwrap();
        let fwd = nft.split("chain forward").nth(1).unwrap();
        let est_pos = fwd.find("ct state established,related accept").unwrap();
        let rule_pos = fwd.find("iifname @wan_ifaces").unwrap();
        assert!(
            est_pos < rule_pos,
            "established,related must precede zone rules"
        );
        assert!(nft.contains("policy drop"));
        assert!(nft.contains("tcp dport 443"));
        assert!(nft.contains("dnat to 172.16.1.10:443"));
        assert!(nft.contains("masquerade"));
        assert!(nft.contains("set wan_ifaces"));
        assert!(nft.contains("\"eth0\""));
    }

    #[test]
    fn swanctl_renders_ikev2_aes256gcm() {
        let tunnels = vec![IpsecTunnelConfig {
            name: "site-a-b".into(),
            local_endpoint: "203.0.113.1".into(),
            remote_endpoint: "198.51.100.1".into(),
            pre_shared_key: Some("super-secret-psk".into()),
            local_cert: None,
            remote_cert: None,
            local_subnet: "10.0.0.0/24".into(),
            remote_subnet: "10.1.0.0/24".into(),
            local_id: "fw-a".into(),
            remote_id: "fw-b".into(),
            esp_proposal: "aes256gcm16-sha256".into(),
            ike_proposal: "aes256gcm16-prfsha256-ecp256".into(),
        }];
        let conf = render_swanctl_conf(&tunnels).unwrap();
        assert!(conf.contains("version = 2"));
        assert!(conf.contains("aes256gcm16-sha256"));
        assert!(conf.contains("local_ts = 10.0.0.0/24"));
        assert!(conf.contains("remote_ts = 10.1.0.0/24"));
        assert!(conf.contains("secret = \"super-secret-psk\""));
        assert!(conf.contains("auth = psk"));
    }

    #[test]
    fn swanctl_requires_psk_or_certs() {
        let bad = IpsecTunnelConfig {
            name: "x".into(),
            local_endpoint: "1.1.1.1".into(),
            remote_endpoint: "2.2.2.2".into(),
            pre_shared_key: None,
            local_cert: None,
            remote_cert: None,
            local_subnet: "10.0.0.0/24".into(),
            remote_subnet: "10.1.0.0/24".into(),
            local_id: "a".into(),
            remote_id: "b".into(),
            esp_proposal: "aes256gcm16-sha256".into(),
            ike_proposal: "aes256gcm16-prfsha256-ecp256".into(),
        };
        assert!(render_swanctl_conf(&[bad]).is_err());
    }

    #[test]
    fn parses_suricata_eve_alerts() {
        let raw = r#"
{"timestamp":"2026-01-01T00:00:01.000000+0000","event_type":"stats"}
{"timestamp":"2026-01-01T00:00:02.000000+0000","event_type":"alert","src_ip":"1.2.3.4","dest_ip":"172.16.1.10","proto":"TCP","alert":{"action":"allowed","gid":1,"signature_id":2001219,"rev":1,"signature":"ET SCAN Potential SSH Scan","category":"Attempted Information Leak","severity":2}}
{"timestamp":"2026-01-01T00:00:03.000000+0000","event_type":"alert","src_ip":"8.8.8.8","dest_ip":"10.0.0.5","proto":"UDP","alert":{"action":"blocked","signature":"ET DROP Spamhaus","category":"Misc Attack","severity":1}}
"#;
        let alerts = parse_suricata_eve_alerts(raw, 10);
        assert_eq!(alerts.len(), 2);
        // reversed (newest first)
        assert_eq!(alerts[0].signature, "ET DROP Spamhaus");
        assert_eq!(alerts[0].severity, 1);
        assert_eq!(alerts[1].src_ip.as_deref(), Some("1.2.3.4"));
    }

    #[test]
    fn parse_swanctl_established() {
        let raw = "site-a-b: #2, ESTABLISHED, IKEv2, AES_GCM_16_256\n  local:  203.0.113.1\n  remote: 198.51.100.1\n";
        let sas = parse_swanctl_sas(raw);
        assert_eq!(sas.len(), 1);
        assert_eq!(sas[0].state, "ESTABLISHED");
        assert_eq!(sas[0].name, "site-a-b");
    }
}
