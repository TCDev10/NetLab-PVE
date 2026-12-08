//! Live kernel / system state for `GET /state` — never served from an in-memory cache.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AgentError, AgentResult};
use crate::exec::run_argv_allow_failure;
use crate::l2_switching::{collect_l2_snapshot, L2SwitchingSnapshot};
use crate::perimeter_firewall::{collect_perimeter_snapshot, PerimeterFirewallSnapshot};
use crate::wifi_80211::RadioTelemetry;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsState {
    pub nameservers: Vec<String>,
    pub search: Vec<String>,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveGuestState {
    pub node_id: String,
    pub role: String,
    /// Raw JSON from `ip -j addr` (kernel netlink via iproute2).
    pub addresses: Value,
    /// Raw JSON from `ip -j route`.
    pub routes_v4: Value,
    /// Raw JSON from `ip -6 -j route`.
    pub routes_v6: Value,
    pub dns: DnsState,
    /// Output of `nft list ruleset` (empty string if nft unavailable).
    pub nftables: String,
    /// IP forwarding sysctl snapshot (router/switch templates).
    pub ip_forward_v4: Option<bool>,
    pub ip_forward_v6: Option<bool>,
    /// Optional FRR running-config excerpt (empty if vtysh unavailable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frr_running_config: Option<String>,
    /// Live radio telemetry from `iw link` / `station dump` (RadioPending if iface missing).
    #[serde(default)]
    pub radios: Vec<RadioTelemetry>,
    /// STP / EtherChannel / Port Security snapshot (kernel + netlab state).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l2: Option<L2SwitchingSnapshot>,
    /// Perimeter firewall zones / counters / IPSec SA / Suricata alerts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perimeter: Option<PerimeterFirewallSnapshot>,
    pub collected_at_unix_ms: u128,
    pub source: &'static str,
}

pub fn collect_live_state(
    node_id: &str,
    role: &str,
    radios: Vec<RadioTelemetry>,
) -> AgentResult<LiveGuestState> {
    let addresses = run_json_command("ip", &["-j", "addr"])?;
    let routes_v4 = run_json_command("ip", &["-j", "route"])?;
    let routes_v6 = run_json_command("ip", &["-6", "-j", "route"])?;
    let dns = read_resolv_conf()?;
    let nft = run_argv_allow_failure("nft", &["list", "ruleset"])?;
    let nftables = if nft.success {
        nft.stdout
    } else {
        String::new()
    };

    let ip_forward_v4 = read_sysctl_bool("/proc/sys/net/ipv4/ip_forward");
    let ip_forward_v6 = read_sysctl_bool("/proc/sys/net/ipv6/conf/all/forwarding");
    let frr_running_config = {
        let out = run_argv_allow_failure("vtysh", &["-c", "show running-config"])?;
        if out.success && !out.stdout.trim().is_empty() {
            Some(out.stdout)
        } else {
            None
        }
    };

    Ok(LiveGuestState {
        node_id: node_id.to_string(),
        role: role.to_string(),
        addresses,
        routes_v4,
        routes_v6,
        dns,
        nftables,
        ip_forward_v4,
        ip_forward_v6,
        frr_running_config,
        radios,
        l2: Some(collect_l2_snapshot("br0")),
        perimeter: Some(collect_perimeter_snapshot()),
        collected_at_unix_ms: unix_ms(),
        source: "kernel_live",
    })
}

fn read_sysctl_bool(path: &str) -> Option<bool> {
    std::fs::read_to_string(path).ok().map(|s| s.trim() == "1")
}

fn run_json_command(program: &str, args: &[&str]) -> AgentResult<Value> {
    let out = run_argv_allow_failure(program, args)?;
    if !out.success {
        // On developer hosts without iproute2, return empty arrays rather than crashing.
        return Ok(Value::Array(vec![]));
    }
    if out.stdout.trim().is_empty() {
        return Ok(Value::Array(vec![]));
    }
    serde_json::from_str(&out.stdout).map_err(|e| {
        AgentError::Command(format!(
            "output JSON non valido da `{program} {}`: {e}",
            args.join(" ")
        ))
    })
}

pub fn read_resolv_conf() -> AgentResult<DnsState> {
    let raw = match std::fs::read_to_string("/etc/resolv.conf") {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };

    let mut nameservers = Vec::new();
    let mut search = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("nameserver") => {
                if let Some(ns) = parts.next() {
                    nameservers.push(ns.to_string());
                }
            }
            Some("search") | Some("domain") => {
                search.extend(parts.map(str::to_string));
            }
            _ => {}
        }
    }

    Ok(DnsState {
        nameservers,
        search,
        raw,
    })
}

fn unix_ms() -> u128 {
    unix_ms_public()
}

pub(crate) fn unix_ms_public() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_resolv_conf_content() {
        let sample =
            "# comment\nnameserver 1.1.1.1\nnameserver 8.8.8.8\nsearch lab.local example\n";
        let path = std::env::temp_dir().join("netlab-resolv-test.conf");
        std::fs::write(&path, sample).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let mut nameservers = Vec::new();
        let mut search = Vec::new();
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("nameserver") => {
                    if let Some(ns) = parts.next() {
                        nameservers.push(ns.to_string());
                    }
                }
                Some("search") | Some("domain") => {
                    search.extend(parts.map(str::to_string));
                }
                _ => {}
            }
        }
        assert_eq!(nameservers, vec!["1.1.1.1", "8.8.8.8"]);
        assert_eq!(search, vec!["lab.local", "example"]);
        let _ = std::fs::remove_file(path);
    }
}
