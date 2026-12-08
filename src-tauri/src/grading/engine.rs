//! GradingEngine — evaluates ActivityRule against real guest `/state` snapshots.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::error::AppResult;
use crate::grading::package::ActivityPackage;
use crate::grading::rules::{
    ActivityRule, ActivityRuleKind, ConnectivityMethod, EvaluationReport, RuleEvaluation,
};
use crate::orchestrator::LabOrchestrator;

/// Snapshot bag keyed by node id (from `fetch_guest_state` / tables / services).
#[derive(Debug, Clone, Default)]
pub struct NodeSnapshots {
    /// LiveGuestState JSON per node.
    pub states: HashMap<String, Value>,
    /// Optional `/tables` JSON per node (VLAN / MAC).
    pub tables: HashMap<String, Value>,
    /// Optional list_services JSON array per node.
    pub services: HashMap<String, Value>,
    /// Optional connectivity probe results: key = `src|target|method` → success.
    pub connectivity: HashMap<String, bool>,
}

impl NodeSnapshots {
    pub fn with_state(mut self, node_id: impl Into<String>, state: Value) -> Self {
        self.states.insert(node_id.into(), state);
        self
    }

    pub fn with_tables(mut self, node_id: impl Into<String>, tables: Value) -> Self {
        self.tables.insert(node_id.into(), tables);
        self
    }

    pub fn with_services(mut self, node_id: impl Into<String>, services: Value) -> Self {
        self.services.insert(node_id.into(), services);
        self
    }

    pub fn with_connectivity(
        mut self,
        src: &str,
        target: &str,
        method: ConnectivityMethod,
        ok: bool,
    ) -> Self {
        self.connectivity
            .insert(connectivity_key(src, target, &method), ok);
        self
    }
}

fn connectivity_key(src: &str, target: &str, method: &ConnectivityMethod) -> String {
    let m = match method {
        ConnectivityMethod::Ping => "ping",
        ConnectivityMethod::Curl => "curl",
    };
    format!("{src}|{target}|{m}")
}

pub struct GradingEngine;

impl GradingEngine {
    /// Evaluate package against pre-collected snapshots (unit tests / offline).
    pub fn evaluate_snapshots(
        package: &ActivityPackage,
        snaps: &NodeSnapshots,
    ) -> EvaluationReport {
        let results: Vec<RuleEvaluation> = package
            .rules
            .iter()
            .map(|rule| evaluate_rule(rule, snaps))
            .collect();
        EvaluationReport::from_results(results)
    }

    /// Fetch live guest state for every rule target and score the activity.
    pub async fn evaluate_live(
        orch: &LabOrchestrator,
        package: &ActivityPackage,
    ) -> AppResult<EvaluationReport> {
        let snaps = collect_live_snapshots(orch, package).await?;
        Ok(Self::evaluate_snapshots(package, &snaps))
    }
}

async fn collect_live_snapshots(
    orch: &LabOrchestrator,
    package: &ActivityPackage,
) -> AppResult<NodeSnapshots> {
    let mut snaps = NodeSnapshots::default();
    let mut need_state: Vec<String> = Vec::new();
    let mut need_tables: Vec<String> = Vec::new();
    let mut need_services: Vec<String> = Vec::new();
    let mut need_conn: Vec<(String, String, ConnectivityMethod)> = Vec::new();

    for rule in &package.rules {
        match &rule.kind {
            ActivityRuleKind::InterfaceIpCheck { node_id, .. }
            | ActivityRuleKind::RoutePresentCheck { node_id, .. }
            | ActivityRuleKind::WifiSsidSecurityCheck { node_id, .. } => {
                need_state.push(node_id.clone());
            }
            ActivityRuleKind::VlanActiveCheck { node_id, .. } => {
                need_state.push(node_id.clone());
                need_tables.push(node_id.clone());
            }
            ActivityRuleKind::ServiceRunningCheck { node_id, .. } => {
                need_services.push(node_id.clone());
            }
            ActivityRuleKind::ConnectivityCheck {
                src_node_id,
                target,
                method,
            } => {
                need_conn.push((src_node_id.clone(), target.clone(), method.clone()));
            }
        }
    }

    need_state.sort();
    need_state.dedup();
    need_tables.sort();
    need_tables.dedup();
    need_services.sort();
    need_services.dedup();

    for id in need_state {
        match orch.fetch_guest_state(&id).await {
            Ok(st) => {
                snaps.states.insert(id, st);
            }
            Err(e) => {
                snaps.states.insert(
                    id.clone(),
                    json!({ "error": e.to_string(), "addresses": [], "routesV4": [], "radios": [] }),
                );
            }
        }
    }
    for id in need_tables {
        if let Ok(t) = orch.fetch_node_tables(&id).await {
            snaps.tables.insert(id, t);
        }
    }
    for id in need_services {
        match orch
            .execute_guest_action(&id, json!({ "type": "list_services" }))
            .await
        {
            Ok(res) => {
                let arr = parse_services_from_action(&res);
                snaps.services.insert(id, arr);
            }
            Err(_) => {
                snaps.services.insert(id, Value::Array(vec![]));
            }
        }
    }
    for (src, target, method) in need_conn {
        let ok = probe_connectivity(orch, &src, &target, &method).await;
        snaps
            .connectivity
            .insert(connectivity_key(&src, &target, &method), ok);
    }
    Ok(snaps)
}

async fn probe_connectivity(
    orch: &LabOrchestrator,
    src: &str,
    target: &str,
    method: &ConnectivityMethod,
) -> bool {
    let kind = match method {
        ConnectivityMethod::Ping => "ping",
        ConnectivityMethod::Curl => "curl",
    };
    let action = json!({
        "type": "run_desktop_command",
        "kind": kind,
        "target": target,
        "args": [target]
    });
    match orch.execute_guest_action(src, action).await {
        Ok(res) => {
            let success = res
                .get("success")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let stdout = res
                .get("stdout")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            success
                || stdout.contains("ok")
                || stdout.contains("bytes from")
                || stdout.contains("ttl=")
                || stdout.contains("http/")
                || stdout.contains("200")
        }
        Err(_) => false,
    }
}

fn parse_services_from_action(res: &Value) -> Value {
    if let Some(arr) = res.as_array() {
        return Value::Array(arr.clone());
    }
    if let Some(s) = res.get("stdout").and_then(|v| v.as_str()) {
        if let Ok(v) = serde_json::from_str::<Value>(s) {
            return v;
        }
    }
    if let Some(arr) = res.get("services").cloned() {
        return arr;
    }
    Value::Array(vec![])
}

fn evaluate_rule(rule: &ActivityRule, snaps: &NodeSnapshots) -> RuleEvaluation {
    let (passed, detail) = match &rule.kind {
        ActivityRuleKind::InterfaceIpCheck {
            node_id,
            interface,
            expected_cidr,
        } => check_interface_ip(snaps.states.get(node_id), interface, expected_cidr),
        ActivityRuleKind::RoutePresentCheck {
            node_id,
            destination,
            via,
        } => check_route(snaps.states.get(node_id), destination, via.as_deref()),
        ActivityRuleKind::VlanActiveCheck { node_id, vlan_id } => check_vlan(
            snaps.states.get(node_id),
            snaps.tables.get(node_id),
            *vlan_id,
        ),
        ActivityRuleKind::WifiSsidSecurityCheck {
            node_id,
            ssid,
            require_band6,
            require_mlo,
            require_wpa3,
        } => check_wifi(
            snaps.states.get(node_id),
            ssid,
            *require_band6,
            *require_mlo,
            *require_wpa3,
        ),
        ActivityRuleKind::ServiceRunningCheck { node_id, service } => {
            check_service(snaps.services.get(node_id), service)
        }
        ActivityRuleKind::ConnectivityCheck {
            src_node_id,
            target,
            method,
        } => {
            let key = connectivity_key(src_node_id, target, method);
            match snaps.connectivity.get(&key) {
                Some(true) => (true, format!("{method} {src_node_id} → {target} OK")),
                Some(false) => (false, format!("{method} {src_node_id} → {target} FAIL")),
                None => (false, "probe connettività assente".into()),
            }
        }
    };
    RuleEvaluation {
        rule_id: rule.id.clone(),
        name: rule.name.clone(),
        points: rule.points,
        passed,
        detail,
    }
}

fn check_interface_ip(state: Option<&Value>, iface: &str, expected: &str) -> (bool, String) {
    let Some(st) = state else {
        return (
            false,
            format!("stato guest assente per interfaccia {iface}"),
        );
    };
    if let Some(err) = st.get("error").and_then(|e| e.as_str()) {
        return (false, format!("fetch state fallito: {err}"));
    }
    let addrs = st.get("addresses").cloned().unwrap_or(Value::Null);
    let found = find_iface_cidrs(&addrs, iface);
    if found.is_empty() {
        return (false, format!("interfaccia {iface} non trovata o senza IP"));
    }
    let expect_norm = normalize_cidr(expected);
    let ok = found.iter().any(|c| cidr_matches(c, &expect_norm));
    if ok {
        (true, format!("{iface} ha {expected}"))
    } else {
        (
            false,
            format!("{iface} ha [{}], atteso {expected}", found.join(", ")),
        )
    }
}

fn check_route(state: Option<&Value>, destination: &str, via: Option<&str>) -> (bool, String) {
    let Some(st) = state else {
        return (false, "stato guest assente".into());
    };
    let routes = st.get("routesV4").cloned().unwrap_or(Value::Null);
    let want_dst = normalize_route_dst(destination);
    let entries = parse_routes(&routes);
    for r in &entries {
        if normalize_route_dst(&r.dst) != want_dst {
            continue;
        }
        if let Some(v) = via {
            if r.gateway.as_deref() != Some(v) {
                continue;
            }
        }
        return (
            true,
            format!(
                "rotta {}{}",
                r.dst,
                via.map(|g| format!(" via {g}")).unwrap_or_default()
            ),
        );
    }
    (
        false,
        format!(
            "rotta {destination}{} non presente",
            via.map(|g| format!(" via {g}")).unwrap_or_default()
        ),
    )
}

fn check_vlan(state: Option<&Value>, tables: Option<&Value>, vlan_id: u16) -> (bool, String) {
    if let Some(st) = state {
        let addrs = st.get("addresses").cloned().unwrap_or(Value::Null);
        if iface_has_vlan(&addrs, vlan_id) {
            return (true, format!("VLAN {vlan_id} attiva su interfaccia/bridge"));
        }
        if let Some(vlans) = st.get("vlans").and_then(|v| v.as_array()) {
            if vlans.iter().any(|v| {
                v.as_u64() == Some(vlan_id as u64)
                    || v.get("id").and_then(|x| x.as_u64()) == Some(vlan_id as u64)
                    || v.get("vlan").and_then(|x| x.as_u64()) == Some(vlan_id as u64)
            }) {
                return (true, format!("VLAN {vlan_id} presente in stato guest"));
            }
        }
    }
    if let Some(t) = tables {
        if let Some(mac) = t.get("macTable").and_then(|v| v.as_array()) {
            if mac
                .iter()
                .any(|e| e.get("vlan").and_then(|v| v.as_u64()) == Some(vlan_id as u64))
            {
                return (true, format!("VLAN {vlan_id} osservata in MAC table"));
            }
        }
        if let Some(vlans) = t.get("vlans").and_then(|v| v.as_array()) {
            if vlans.iter().any(|v| {
                v.as_u64() == Some(vlan_id as u64)
                    || v.get("id").and_then(|x| x.as_u64()) == Some(vlan_id as u64)
            }) {
                return (true, format!("VLAN {vlan_id} in tables"));
            }
        }
    }
    (false, format!("VLAN {vlan_id} non attiva"))
}

fn check_wifi(
    state: Option<&Value>,
    ssid: &str,
    require_band6: bool,
    require_mlo: bool,
    require_wpa3: bool,
) -> (bool, String) {
    let Some(st) = state else {
        return (false, "stato guest assente".into());
    };
    let radios = st.get("radios").and_then(|v| v.as_array());
    let Some(radios) = radios else {
        return (false, "nessuna radio nel guest state".into());
    };
    let mut matched = false;
    let mut has_band6 = false;
    let mut has_mlo = false;
    let mut has_wpa3 = false;
    let mut detail_ssid = String::new();

    for r in radios {
        let connected = r
            .get("connectedSsid")
            .and_then(|v| v.as_str())
            .or_else(|| r.get("ssid").and_then(|v| v.as_str()))
            .unwrap_or("");
        if !connected.is_empty() {
            detail_ssid = connected.to_string();
        }
        if !ssid_eq(connected, ssid)
            && !ssid_eq(r.get("ssid").and_then(|v| v.as_str()).unwrap_or(""), ssid)
        {
            // Also accept AP advertising SSID in wirelessConfig / security blob.
            continue;
        }
        matched = true;
        let band = r.get("band").and_then(|v| v.as_str()).unwrap_or("");
        let freq = r.get("freqMhz").and_then(|v| v.as_u64()).unwrap_or(0);
        if band == "band6" || freq >= 5925 {
            has_band6 = true;
        }
        let mlo = r
            .get("mloLinks")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if mlo >= 2 {
            has_mlo = true;
        }
        let sec = r
            .get("security")
            .map(|v| v.to_string().to_ascii_lowercase())
            .unwrap_or_default();
        if sec.contains("wpa3") || sec.contains("sae") {
            has_wpa3 = true;
        }
    }

    // Top-level security hint (enriched snapshots / AP config mirror).
    if let Some(sec) = st.get("wifiSecurity").and_then(|v| v.as_str()) {
        let s = sec.to_ascii_lowercase();
        if s.contains("wpa3") || s.contains("sae") {
            has_wpa3 = true;
        }
    }
    if let Some(ssid_cfg) = st.get("wifiSsid").and_then(|v| v.as_str()) {
        if ssid_eq(ssid_cfg, ssid) {
            matched = true;
        }
    }

    if !matched && !detail_ssid.is_empty() {
        return (
            false,
            format!("SSID attivo '{detail_ssid}', atteso '{ssid}'"),
        );
    }
    if !matched {
        return (false, format!("SSID '{ssid}' non trovato"));
    }
    let mut missing = Vec::new();
    if require_band6 && !has_band6 {
        missing.push("banda 6 GHz");
    }
    if require_mlo && !has_mlo {
        missing.push("MLO");
    }
    if require_wpa3 && !has_wpa3 {
        missing.push("WPA3");
    }
    if missing.is_empty() {
        (
            true,
            format!("Wi-Fi SSID '{ssid}' OK (6GHz/MLO/WPA3 secondo requisiti)"),
        )
    } else {
        (
            false,
            format!("SSID '{ssid}' ok ma manca: {}", missing.join(", ")),
        )
    }
}

fn check_service(services: Option<&Value>, service: &str) -> (bool, String) {
    let Some(arr) = services.and_then(|v| v.as_array()) else {
        return (false, format!("lista servizi assente per '{service}'"));
    };
    let want = service.to_ascii_lowercase();
    for s in arr {
        let name = s
            .get("service")
            .or_else(|| s.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name != want && name != want.replace("http3", "http") {
            continue;
        }
        let running = s.get("running").and_then(|v| v.as_bool()).unwrap_or(false);
        let ports = s
            .get("listenPorts")
            .and_then(|v| v.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if running || ports {
            return (true, format!("servizio {service} in esecuzione/ascolto"));
        }
        return (false, format!("servizio {service} non in esecuzione"));
    }
    (false, format!("servizio {service} non trovato"))
}

fn find_iface_cidrs(addresses: &Value, iface: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(arr) = addresses.as_array() else {
        return out;
    };
    for entry in arr {
        let name = entry
            .get("ifname")
            .or_else(|| entry.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name != iface {
            continue;
        }
        if let Some(info) = entry.get("addr_info").and_then(|v| v.as_array()) {
            for a in info {
                let local = a.get("local").and_then(|v| v.as_str());
                let prefix = a.get("prefixlen").and_then(|v| v.as_u64());
                let family = a.get("family");
                let is_v4 = match family {
                    Some(Value::String(s)) => s == "inet",
                    Some(Value::Number(n)) => n.as_u64() == Some(2),
                    _ => true,
                };
                if let (Some(local), Some(prefix)) = (local, prefix) {
                    if is_v4 && !local.contains(':') {
                        out.push(format!("{local}/{prefix}"));
                    }
                }
            }
        }
        // Simplified snapshot form: { ifname, ipv4: ["x.x.x.x/n"] }
        if let Some(ipv4) = entry.get("ipv4").and_then(|v| v.as_array()) {
            for c in ipv4 {
                if let Some(s) = c.as_str() {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

fn iface_has_vlan(addresses: &Value, vlan_id: u16) -> bool {
    let Some(arr) = addresses.as_array() else {
        return false;
    };
    let suffixes = [
        format!(".{vlan_id}"),
        format!("vlan{vlan_id}"),
        format!("vlan.{vlan_id}"),
    ];
    for entry in arr {
        let name = entry
            .get("ifname")
            .or_else(|| entry.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if suffixes
            .iter()
            .any(|s| name.ends_with(s) || name == s.trim_start_matches('.'))
        {
            return true;
        }
        if entry
            .get("linkinfo")
            .and_then(|l| l.get("info_data"))
            .and_then(|d| d.get("id"))
            .and_then(|v| v.as_u64())
            == Some(vlan_id as u64)
        {
            return true;
        }
    }
    false
}

struct RouteEntry {
    dst: String,
    gateway: Option<String>,
}

fn parse_routes(routes: &Value) -> Vec<RouteEntry> {
    let mut out = Vec::new();
    let Some(arr) = routes.as_array() else {
        return out;
    };
    for e in arr {
        let dst = e
            .get("dst")
            .map(|v| match v {
                Value::String(s) => s.clone(),
                _ => "default".into(),
            })
            .unwrap_or_else(|| "default".into());
        let gateway = e
            .get("gateway")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        out.push(RouteEntry { dst, gateway });
    }
    out
}

fn normalize_cidr(s: &str) -> String {
    let t = s.trim();
    if t.contains('/') {
        t.to_string()
    } else {
        format!("{t}/32")
    }
}

fn cidr_matches(actual: &str, expected: &str) -> bool {
    let a = normalize_cidr(actual);
    let e = normalize_cidr(expected);
    if a == e {
        return true;
    }
    // Bare IP match against CIDR host part.
    let a_host = a.split('/').next().unwrap_or("");
    let e_host = e.split('/').next().unwrap_or("");
    a_host == e_host
}

fn normalize_route_dst(s: &str) -> String {
    let t = s.trim().to_ascii_lowercase();
    if t == "default" || t == "0.0.0.0/0" {
        "default".into()
    } else {
        t
    }
}

fn ssid_eq(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

/// Suggest grading rules by inspecting current topology + optional live states.
pub fn suggest_rules_from_topology(
    topology: &crate::models::Topology,
    snaps: &NodeSnapshots,
) -> Vec<ActivityRule> {
    let mut rules = Vec::new();
    let mut idx = 1u32;

    for node in &topology.nodes {
        if let Some(st) = snaps.states.get(&node.id) {
            let addrs = st.get("addresses").cloned().unwrap_or(Value::Null);
            if let Some(arr) = addrs.as_array() {
                for entry in arr {
                    let ifname = entry.get("ifname").and_then(|v| v.as_str()).unwrap_or("");
                    if ifname.is_empty() || ifname == "lo" {
                        continue;
                    }
                    for cidr in find_iface_cidrs(&addrs, ifname) {
                        rules.push(ActivityRule {
                            id: format!("r-ip-{idx}"),
                            name: format!("{}: IP {cidr} su {ifname}", node.name),
                            description: String::new(),
                            points: 2,
                            kind: ActivityRuleKind::InterfaceIpCheck {
                                node_id: node.id.clone(),
                                interface: ifname.to_string(),
                                expected_cidr: cidr,
                            },
                        });
                        idx += 1;
                    }
                }
            }
            if let Some(radios) = st.get("radios").and_then(|v| v.as_array()) {
                for r in radios {
                    if let Some(ssid) = r
                        .get("connectedSsid")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        let band6 = r.get("band").and_then(|v| v.as_str()) == Some("band6");
                        let mlo = r
                            .get("mloLinks")
                            .and_then(|v| v.as_array())
                            .map(|a| a.len() >= 2)
                            .unwrap_or(false);
                        rules.push(ActivityRule {
                            id: format!("r-wifi-{idx}"),
                            name: format!("{}: Wi-Fi SSID {ssid}", node.name),
                            description: String::new(),
                            points: 3,
                            kind: ActivityRuleKind::WifiSsidSecurityCheck {
                                node_id: node.id.clone(),
                                ssid: ssid.to_string(),
                                require_band6: band6,
                                require_mlo: mlo,
                                require_wpa3: true,
                            },
                        });
                        idx += 1;
                    }
                }
            }
        } else {
            for iface in &node.interfaces {
                if let Some(ip) = &iface.ipv4 {
                    rules.push(ActivityRule {
                        id: format!("r-ip-{idx}"),
                        name: format!("{}: IP {ip} su {}", node.name, iface.name),
                        description: String::new(),
                        points: 2,
                        kind: ActivityRuleKind::InterfaceIpCheck {
                            node_id: node.id.clone(),
                            interface: iface.name.clone(),
                            expected_cidr: ip.clone(),
                        },
                    });
                    idx += 1;
                }
            }
            if let Some(w) = &node.wireless {
                rules.push(ActivityRule {
                    id: format!("r-wifi-{idx}"),
                    name: format!("{}: Wi-Fi {}", node.name, w.ssid),
                    description: String::new(),
                    points: 3,
                    kind: ActivityRuleKind::WifiSsidSecurityCheck {
                        node_id: node.id.clone(),
                        ssid: w.ssid.clone(),
                        require_band6: matches!(w.band, crate::models::WirelessBand::Band6),
                        require_mlo: w.mlo_enabled || w.mlo_links.len() >= 2,
                        require_wpa3: matches!(
                            w.security,
                            crate::models::WirelessSecurity::Wpa3Sae
                                | crate::models::WirelessSecurity::Wpa3Enterprise
                        ),
                    },
                });
                idx += 1;
            }
        }

        if let Some(svcs) = snaps.services.get(&node.id).and_then(|v| v.as_array()) {
            for s in svcs {
                let running = s.get("running").and_then(|v| v.as_bool()).unwrap_or(false);
                let name = s
                    .get("service")
                    .or_else(|| s.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if running && !name.is_empty() {
                    rules.push(ActivityRule {
                        id: format!("r-svc-{idx}"),
                        name: format!("{}: servizio {name}", node.name),
                        description: String::new(),
                        points: 2,
                        kind: ActivityRuleKind::ServiceRunningCheck {
                            node_id: node.id.clone(),
                            service: name.to_string(),
                        },
                    });
                    idx += 1;
                }
            }
        }
    }

    rules
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grading::package::{ActivityMetadata, ActivityPackage, UiLockFlags};
    use crate::models::Topology;

    fn sample_state_with_ip() -> Value {
        json!({
            "nodeId": "srv-web",
            "addresses": [{
                "ifname": "eth0",
                "operstate": "UP",
                "addr_info": [
                    { "family": "inet", "local": "192.168.10.1", "prefixlen": 24 }
                ]
            }],
            "routesV4": [
                { "dst": "default", "gateway": "192.168.10.254", "dev": "eth0" },
                { "dst": "10.0.0.0/8", "gateway": "192.168.10.254", "dev": "eth0" }
            ],
            "radios": [{
                "interface": "wlan0",
                "connectedSsid": "AP-LAB",
                "band": "band6",
                "freqMhz": 5955,
                "security": "WPA3-SAE",
                "mloLinks": [
                    { "band": "band5", "freqMhz": 5180 },
                    { "band": "band6", "freqMhz": 5955 }
                ]
            }],
            "vlans": [{ "id": 10 }]
        })
    }

    fn pkg_with(rules: Vec<ActivityRule>) -> ActivityPackage {
        ActivityPackage {
            id: "act-1".into(),
            version: "1.0".into(),
            metadata: ActivityMetadata {
                title: "Lab test".into(),
                author: "t".into(),
                description: String::new(),
                instructions: "Configura la rete".into(),
                timer_minutes: Some(45),
            },
            ui_locks: UiLockFlags {
                hide_config_tab: true,
                hide_desktop_tab: false,
                hide_services_tab: false,
                lock_topology_edit: true,
            },
            teacher_password_hash: None,
            initial_topology: Topology::empty("initial"),
            rules,
        }
    }

    #[test]
    fn full_score_one_hundred_percent() {
        let rules = vec![
            ActivityRule {
                id: "1".into(),
                name: "IP".into(),
                description: String::new(),
                points: 2,
                kind: ActivityRuleKind::InterfaceIpCheck {
                    node_id: "srv-web".into(),
                    interface: "eth0".into(),
                    expected_cidr: "192.168.10.1/24".into(),
                },
            },
            ActivityRule {
                id: "2".into(),
                name: "WiFi".into(),
                description: String::new(),
                points: 3,
                kind: ActivityRuleKind::WifiSsidSecurityCheck {
                    node_id: "srv-web".into(),
                    ssid: "AP-LAB".into(),
                    require_band6: true,
                    require_mlo: true,
                    require_wpa3: true,
                },
            },
            ActivityRule {
                id: "3".into(),
                name: "Ping".into(),
                description: String::new(),
                points: 5,
                kind: ActivityRuleKind::ConnectivityCheck {
                    src_node_id: "pc-1".into(),
                    target: "192.168.10.1".into(),
                    method: ConnectivityMethod::Ping,
                },
            },
        ];
        let pkg = pkg_with(rules);
        let snaps = NodeSnapshots::default()
            .with_state("srv-web", sample_state_with_ip())
            .with_connectivity("pc-1", "192.168.10.1", ConnectivityMethod::Ping, true);
        let report = GradingEngine::evaluate_snapshots(&pkg, &snaps);
        assert_eq!(report.total_points, 10);
        assert_eq!(report.earned_points, 10);
        assert!((report.percent - 100.0).abs() < f64::EPSILON);
        assert!(report.results.iter().all(|r| r.passed));
    }

    #[test]
    fn partial_score_fifty_percent() {
        let rules = vec![
            ActivityRule {
                id: "1".into(),
                name: "IP".into(),
                description: String::new(),
                points: 5,
                kind: ActivityRuleKind::InterfaceIpCheck {
                    node_id: "srv-web".into(),
                    interface: "eth0".into(),
                    expected_cidr: "192.168.10.1/24".into(),
                },
            },
            ActivityRule {
                id: "2".into(),
                name: "Route".into(),
                description: String::new(),
                points: 5,
                kind: ActivityRuleKind::RoutePresentCheck {
                    node_id: "srv-web".into(),
                    destination: "172.16.0.0/12".into(),
                    via: None,
                },
            },
        ];
        let pkg = pkg_with(rules);
        let snaps = NodeSnapshots::default().with_state("srv-web", sample_state_with_ip());
        let report = GradingEngine::evaluate_snapshots(&pkg, &snaps);
        assert_eq!(report.earned_points, 5);
        assert!((report.percent - 50.0).abs() < f64::EPSILON);
        assert!(report.results[0].passed);
        assert!(!report.results[1].passed);
    }

    #[test]
    fn vlan_route_and_service_checks() {
        let rules = vec![
            ActivityRule {
                id: "v".into(),
                name: "VLAN".into(),
                description: String::new(),
                points: 1,
                kind: ActivityRuleKind::VlanActiveCheck {
                    node_id: "sw1".into(),
                    vlan_id: 10,
                },
            },
            ActivityRule {
                id: "r".into(),
                name: "Default".into(),
                description: String::new(),
                points: 1,
                kind: ActivityRuleKind::RoutePresentCheck {
                    node_id: "sw1".into(),
                    destination: "default".into(),
                    via: Some("192.168.10.254".into()),
                },
            },
            ActivityRule {
                id: "s".into(),
                name: "DHCP".into(),
                description: String::new(),
                points: 1,
                kind: ActivityRuleKind::ServiceRunningCheck {
                    node_id: "sw1".into(),
                    service: "dhcp".into(),
                },
            },
        ];
        let pkg = pkg_with(rules);
        let snaps = NodeSnapshots::default()
            .with_state("sw1", sample_state_with_ip())
            .with_services(
                "sw1",
                json!([{ "service": "dhcp", "running": true, "listenPorts": [67] }]),
            );
        let report = GradingEngine::evaluate_snapshots(&pkg, &snaps);
        assert_eq!(report.earned_points, 3);
        assert!((report.percent - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn zero_points_when_empty_rules() {
        let pkg = pkg_with(vec![]);
        let report = GradingEngine::evaluate_snapshots(&pkg, &NodeSnapshots::default());
        assert_eq!(report.percent, 0.0);
    }
}
