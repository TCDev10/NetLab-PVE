//! Live forwarding / control-plane tables for `GET /tables`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::AgentResult;
use crate::exec::run_argv_allow_failure;
use crate::frr_vtysh::vtysh::vtysh_show;
use crate::l2_switching::collect_lldp_neighbors;
use crate::live_state::unix_ms_public;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardingTables {
    pub arp_table: Value,
    pub mac_table: Value,
    pub routing_table: Value,
    pub nat_table: Value,
    pub ospf_neighbors: Value,
    pub bgp_summary: Value,
    /// LLDP / CDP neighbors from `lldpctl -f json`.
    #[serde(default)]
    pub lldp_neighbors: Value,
    pub collected_at_unix_ms: u128,
    pub source: &'static str,
}

pub fn collect_forwarding_tables() -> AgentResult<ForwardingTables> {
    let arp_table = collect_arp()?;
    let mac_table = collect_mac()?;
    let routing_table = collect_routing()?;
    let nat_table = collect_nat()?;
    let ospf_neighbors = collect_ospf_neighbors();
    let bgp_summary = collect_bgp_summary();
    let lldp_neighbors =
        serde_json::to_value(collect_lldp_neighbors()).unwrap_or(Value::Array(vec![]));

    Ok(ForwardingTables {
        arp_table,
        mac_table,
        routing_table,
        nat_table,
        ospf_neighbors,
        bgp_summary,
        lldp_neighbors,
        collected_at_unix_ms: unix_ms_public(),
        source: "kernel_and_frr_live",
    })
}

fn collect_arp() -> AgentResult<Value> {
    // Prefer JSON neighbour table.
    let out = run_argv_allow_failure("ip", &["-j", "neigh", "show"])?;
    if out.success && !out.stdout.trim().is_empty() {
        if let Ok(v) = serde_json::from_str::<Value>(&out.stdout) {
            return Ok(v);
        }
    }
    let text = run_argv_allow_failure("ip", &["neigh", "show"])?;
    Ok(json!({ "raw": text.stdout }))
}

fn collect_mac() -> AgentResult<Value> {
    let json_out = run_argv_allow_failure("bridge", &["-j", "fdb", "show"])?;
    if json_out.success && !json_out.stdout.trim().is_empty() {
        if let Ok(v) = serde_json::from_str::<Value>(&json_out.stdout) {
            return Ok(v);
        }
    }
    let text = run_argv_allow_failure("bridge", &["fdb", "show"])?;
    Ok(json!({ "raw": text.stdout }))
}

fn collect_routing() -> AgentResult<Value> {
    let v4 = run_argv_allow_failure("ip", &["-j", "route", "show", "table", "all"])?;
    let v6 = run_argv_allow_failure("ip", &["-6", "-j", "route", "show", "table", "all"])?;
    let frr = vtysh_show("show ip route json");
    let mut routing = json!({
        "kernelV4": Value::Array(vec![]),
        "kernelV6": Value::Array(vec![]),
        "frr": Value::Null,
    });
    if v4.success {
        if let Ok(v) = serde_json::from_str::<Value>(&v4.stdout) {
            routing["kernelV4"] = v;
        }
    }
    if v6.success {
        if let Ok(v) = serde_json::from_str::<Value>(&v6.stdout) {
            routing["kernelV6"] = v;
        }
    }
    if !frr.trim().is_empty() {
        if let Ok(v) = serde_json::from_str::<Value>(&frr) {
            routing["frr"] = v;
        } else {
            routing["frr"] = json!({ "raw": frr });
        }
    }
    Ok(routing)
}

fn collect_nat() -> AgentResult<Value> {
    let out = run_argv_allow_failure("nft", &["-j", "list", "table", "ip", "netlab_nat"])?;
    if out.success && !out.stdout.trim().is_empty() {
        if let Ok(v) = serde_json::from_str::<Value>(&out.stdout) {
            return Ok(v);
        }
    }
    let text = run_argv_allow_failure("nft", &["list", "ruleset"])?;
    let filtered: String = text
        .stdout
        .lines()
        .filter(|l| {
            let t = l.to_ascii_lowercase();
            t.contains("masquerade")
                || t.contains("snat")
                || t.contains("dnat")
                || t.contains("nat")
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(json!({ "raw": filtered }))
}

fn collect_ospf_neighbors() -> Value {
    let json = vtysh_show("show ip ospf neighbor json");
    if let Ok(v) = serde_json::from_str::<Value>(&json) {
        return v;
    }
    let text = vtysh_show("show ip ospf neighbor");
    json!({ "raw": text })
}

fn collect_bgp_summary() -> Value {
    let json = vtysh_show("show bgp summary json");
    if let Ok(v) = serde_json::from_str::<Value>(&json) {
        return v;
    }
    let text = vtysh_show("show bgp summary");
    json!({ "raw": text })
}
