//! Typed HTTP client for `netlab-host-agent` (OVS links + hwsim radios).

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::LinkDegradation;

#[derive(Debug, Clone)]
pub struct HostAgentConfig {
    pub base_url: String,
    pub token: String,
}

impl Default for HostAgentConfig {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:9090".into(),
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WiredLinkRequest {
    pub link_id: String,
    pub node_a: NodeEndpoint,
    pub node_b: NodeEndpoint,
    #[serde(default)]
    pub degradation: Option<LinkDegradation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeEndpoint {
    pub vmid: u32,
    pub iface: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRadioRequest {
    pub node_id: String,
    pub vmid: u32,
    #[serde(default)]
    pub radio_index: u32,
    pub initial_x: f64,
    pub initial_y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioInfo {
    pub node_id: String,
    pub vmid: u32,
    pub phy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionUpdate {
    pub node_id: String,
    pub x: f64,
    pub y: f64,
}

#[async_trait]
pub trait HostAgentApi: Send + Sync {
    async fn upsert_wired_link(&self, req: &WiredLinkRequest) -> AppResult<Value>;
    async fn delete_wired_link(&self, link_id: &str) -> AppResult<()>;
    async fn update_degradation(&self, link_id: &str, deg: &LinkDegradation) -> AppResult<()>;
    async fn create_radio(&self, req: &CreateRadioRequest) -> AppResult<RadioInfo>;
    async fn delete_radio(&self, node_id: &str) -> AppResult<()>;
    async fn update_positions(&self, positions: &[PositionUpdate]) -> AppResult<()>;
    async fn proxy_guest(
        &self,
        vmid: u32,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> AppResult<Value>;
    async fn start_capture(&self, interfaces: Vec<String>, bpf: Option<String>)
        -> AppResult<Value>;
    async fn stop_capture(&self) -> AppResult<Value>;
    async fn upsert_multiuser_peer(&self, req: &Value) -> AppResult<Value>;
    async fn delete_multiuser_peer(&self, peer_id: &str) -> AppResult<Value>;
    async fn multiuser_peer_status(&self, peer_id: &str) -> AppResult<Value>;
}

#[derive(Clone)]
pub struct HostAgentClient {
    pub config: HostAgentConfig,
    client: reqwest::Client,
}

impl HostAgentClient {
    pub fn new(config: HostAgentConfig) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        Ok(Self { config, client })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }
}

#[async_trait]
impl HostAgentApi for HostAgentClient {
    async fn upsert_wired_link(&self, req: &WiredLinkRequest) -> AppResult<Value> {
        let resp = self
            .client
            .post(self.url("/links/wired"))
            .header("X-Netlab-Token", &self.config.token)
            .json(req)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("host-agent link: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "host-agent link {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn delete_wired_link(&self, link_id: &str) -> AppResult<()> {
        let resp = self
            .client
            .delete(self.url(&format!("/links/wired/{link_id}")))
            .header("X-Netlab-Token", &self.config.token)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AppError::Orchestrator(format!(
                "delete link failed: {}",
                resp.status()
            )));
        }
        Ok(())
    }

    async fn update_degradation(&self, link_id: &str, deg: &LinkDegradation) -> AppResult<()> {
        let resp = self
            .client
            .patch(self.url(&format!("/links/wired/{link_id}/degradation")))
            .header("X-Netlab-Token", &self.config.token)
            .json(deg)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AppError::Orchestrator(format!(
                "degradation failed: {}",
                resp.status()
            )));
        }
        Ok(())
    }

    async fn create_radio(&self, req: &CreateRadioRequest) -> AppResult<RadioInfo> {
        let resp = self
            .client
            .post(self.url("/wireless/radio"))
            .header("X-Netlab-Token", &self.config.token)
            .json(req)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("create radio: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "create radio {status}: {text}"
            )));
        }
        serde_json::from_str(&text).map_err(|e| AppError::Orchestrator(format!("radio json: {e}")))
    }

    async fn delete_radio(&self, node_id: &str) -> AppResult<()> {
        let resp = self
            .client
            .delete(self.url(&format!("/wireless/radio/{node_id}")))
            .header("X-Netlab-Token", &self.config.token)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        if !resp.status().is_success() && resp.status().as_u16() != 404 {
            return Err(AppError::Orchestrator(format!(
                "delete radio: {}",
                resp.status()
            )));
        }
        Ok(())
    }

    async fn update_positions(&self, positions: &[PositionUpdate]) -> AppResult<()> {
        let resp = self
            .client
            .post(self.url("/wireless/positions"))
            .header("X-Netlab-Token", &self.config.token)
            .json(positions)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AppError::Orchestrator(format!(
                "positions: {}",
                resp.status()
            )));
        }
        Ok(())
    }

    async fn proxy_guest(
        &self,
        vmid: u32,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> AppResult<Value> {
        let url = self.url(&format!("/guest/{vmid}{path}"));
        let mut builder = match method.to_ascii_uppercase().as_str() {
            "GET" => self.client.get(url),
            "POST" => self.client.post(url),
            "PUT" => self.client.put(url),
            "DELETE" => self.client.delete(url),
            other => {
                return Err(AppError::Orchestrator(format!(
                    "metodo guest proxy non supportato: {other}"
                )))
            }
        };
        builder = builder.header("X-Netlab-Token", &self.config.token);
        if let Some(b) = body {
            builder = builder.json(b);
        }
        let resp = builder
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("guest proxy: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "guest proxy {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn start_capture(
        &self,
        interfaces: Vec<String>,
        bpf: Option<String>,
    ) -> AppResult<Value> {
        let body = serde_json::json!({
            "interfaces": interfaces,
            "bpf": bpf,
        });
        let resp = self
            .client
            .post(self.url("/capture/start"))
            .header("X-Netlab-Token", &self.config.token)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("capture start: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "capture start {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn stop_capture(&self) -> AppResult<Value> {
        let resp = self
            .client
            .post(self.url("/capture/stop"))
            .header("X-Netlab-Token", &self.config.token)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("capture stop: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "capture stop {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn upsert_multiuser_peer(&self, req: &Value) -> AppResult<Value> {
        let resp = self
            .client
            .post(self.url("/multiuser/peer"))
            .header("X-Netlab-Token", &self.config.token)
            .json(req)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("multiuser upsert: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "multiuser upsert {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn delete_multiuser_peer(&self, peer_id: &str) -> AppResult<Value> {
        let resp = self
            .client
            .delete(self.url(&format!("/multiuser/peer/{peer_id}")))
            .header("X-Netlab-Token", &self.config.token)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("multiuser delete: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "multiuser delete {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn multiuser_peer_status(&self, peer_id: &str) -> AppResult<Value> {
        let resp = self
            .client
            .get(self.url(&format!("/multiuser/peer/{peer_id}")))
            .header("X-Netlab-Token", &self.config.token)
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("multiuser status: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(AppError::Orchestrator(format!(
                "multiuser status {status}: {text}"
            )));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }
}

/// Mock host-agent for tests.
#[derive(Default)]
pub struct MockHostAgent {
    pub links: std::sync::Mutex<Vec<String>>,
    pub radios: std::sync::Mutex<Vec<String>>,
    pub positions: std::sync::Mutex<Vec<PositionUpdate>>,
    pub guest_calls: std::sync::Mutex<Vec<(u32, String)>>,
    pub fail_radio_for: std::sync::Mutex<Option<String>>,
}

impl MockHostAgent {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl HostAgentApi for MockHostAgent {
    async fn upsert_wired_link(&self, req: &WiredLinkRequest) -> AppResult<Value> {
        self.links.lock().unwrap().push(req.link_id.clone());
        Ok(serde_json::json!({ "linkId": req.link_id, "vlanId": 100 }))
    }

    async fn delete_wired_link(&self, link_id: &str) -> AppResult<()> {
        self.links.lock().unwrap().retain(|l| l != link_id);
        Ok(())
    }

    async fn update_degradation(&self, _link_id: &str, _deg: &LinkDegradation) -> AppResult<()> {
        Ok(())
    }

    async fn create_radio(&self, req: &CreateRadioRequest) -> AppResult<RadioInfo> {
        if self
            .fail_radio_for
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .as_deref()
            == Some(req.node_id.as_str())
        {
            return Err(AppError::Orchestrator(
                "mock: assegnazione radio hwsim fallita".into(),
            ));
        }
        self.radios.lock().unwrap().push(req.node_id.clone());
        Ok(RadioInfo {
            node_id: req.node_id.clone(),
            vmid: req.vmid,
            phy: format!("phy{}", req.radio_index),
        })
    }

    async fn delete_radio(&self, node_id: &str) -> AppResult<()> {
        self.radios.lock().unwrap().retain(|r| r != node_id);
        Ok(())
    }

    async fn update_positions(&self, positions: &[PositionUpdate]) -> AppResult<()> {
        self.positions
            .lock()
            .unwrap()
            .extend(positions.iter().cloned());
        Ok(())
    }

    async fn proxy_guest(
        &self,
        vmid: u32,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> AppResult<Value> {
        self.guest_calls
            .lock()
            .unwrap()
            .push((vmid, format!("{method} {path}")));
        if path == "/state" {
            return Ok(serde_json::json!({
                "nodeId": format!("mock-{vmid}"),
                "role": "host",
                "addresses": [],
                "routesV4": [],
                "routesV6": [],
                "dns": { "nameservers": ["1.1.1.1"], "search": [], "raw": "nameserver 1.1.1.1\n" },
                "nftables": "",
                "ipForwardV4": false,
                "ipForwardV6": false,
                "radios": [{
                    "interface": "wlan0",
                    "presence": "ready",
                    "connectedSsid": "NetLab-7",
                    "freqMhz": 5955,
                    "channel": 37,
                    "band": "band6",
                    "rssiDbm": -48,
                    "txBitrateMbps": 2401,
                    "rxBitrateMbps": 2401,
                    "mloLinks": [
                        {"band": "band5", "freqMhz": 5180, "widthMhz": 80, "rssiDbm": -52},
                        {"band": "band6", "freqMhz": 5955, "widthMhz": 160, "rssiDbm": -48}
                    ]
                }],
                "l2": {
                    "stp": {
                        "bridge": "br0",
                        "mode": "rstp",
                        "priority": 32768,
                        "bridgeId": "8000.020000000001",
                        "rootId": "8000.020000000001",
                        "isRoot": true,
                        "ports": [
                            {"interface": "eth0", "state": "forwarding", "role": "designated", "pathCost": 4, "portSecurityEnabled": false},
                            {"interface": "eth1", "state": "blocking", "role": "alternate", "pathCost": 4, "portSecurityEnabled": false},
                            {"interface": "eth2", "state": "err_disabled", "role": "disabled", "portSecurityEnabled": true, "secureMacCount": 1, "maxMac": 1}
                        ]
                    },
                    "etherchannels": [],
                    "portSecurity": [],
                    "errDisabled": ["eth2"]
                },
                "perimeter": {
                    "config": {
                        "zones": [
                            {"interface": "eth0", "zone": "wan"},
                            {"interface": "eth1", "zone": "lan"},
                            {"interface": "eth2", "zone": "dmz"}
                        ],
                        "rules": [
                            {"id": 1, "sourceZone": "lan", "destZone": "wan", "protocol": "any", "action": "accept"},
                            {"id": 2, "sourceZone": "wan", "destZone": "dmz", "protocol": "tcp", "dport": 443, "action": "accept"},
                            {"id": 3, "sourceZone": "wan", "destZone": "lan", "protocol": "any", "action": "drop"}
                        ],
                        "natRules": [],
                        "ipsecTunnels": []
                    },
                    "rulesWithCounters": [
                        {"id": 1, "sourceZone": "lan", "destZone": "wan", "protocol": "any", "action": "accept", "packets": 14230, "bytes": 1800000},
                        {"id": 2, "sourceZone": "wan", "destZone": "dmz", "protocol": "tcp", "dport": 443, "action": "accept", "packets": 842, "bytes": 120000},
                        {"id": 3, "sourceZone": "wan", "destZone": "lan", "protocol": "any", "action": "drop", "packets": 1905, "bytes": 114300}
                    ],
                    "ipsecSas": [{"name": "site-a-b", "state": "ESTABLISHED"}],
                    "suricataAlerts": [
                        {"timestamp": "2026-01-01T00:00:02Z", "severity": 2, "signature": "ET SCAN Potential SSH Scan", "srcIp": "1.2.3.4", "destIp": "172.16.1.10", "proto": "TCP"}
                    ]
                },
                "collectedAtUnixMs": 0u64,
                "source": "kernel_live"
            }));
        }
        if path == "/tables" {
            return Ok(serde_json::json!({
                "arpTable": [
                    {"dst": "192.168.10.1", "lladdr": "02:00:00:00:00:01", "dev": "eth0", "state": "REACHABLE"},
                    {"dst": "192.168.10.2", "lladdr": "02:00:00:00:00:02", "dev": "eth0", "state": "STALE"}
                ],
                "macTable": [
                    {"vlan": 10, "mac": "02:00:00:00:00:0a", "port": "eth1", "type": "dynamic"}
                ],
                "routingTable": [
                    {"dst": "default", "gateway": "192.168.10.1", "dev": "eth0", "proto": "static"},
                    {"dst": "192.168.10.0/24", "gateway": null, "dev": "eth0", "proto": "kernel"}
                ],
                "natTable": [
                    {"type": "masquerade", "oif": "eth0", "src": "10.0.0.0/24"}
                ],
                "ospfNeighbors": [],
                "bgpSummary": {},
                "lldpNeighbors": [
                    {
                        "localInterface": "eth0",
                        "chassisId": "00:11:22:33:44:55",
                        "systemName": "SW-CORE-2",
                        "portId": "Gi0/1",
                        "via": "LLDP"
                    }
                ],
                "source": "mock"
            }));
        }
        if path == "/http/fetch" {
            let url = body
                .and_then(|b| b.get("url"))
                .and_then(|u| u.as_str())
                .unwrap_or("http://lab.local/");
            let prefer_h3 = body
                .and_then(|b| b.get("preferHttp3"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            return Ok(serde_json::json!({
                "status": 200,
                "headers": {
                    "content-type": "text/html; charset=utf-8",
                    "server": "netlab-mock"
                },
                "body": format!(
                    "<!DOCTYPE html><html><body><h1>Lab Mock</h1><p>{}</p></body></html>",
                    url
                ),
                "finalUrl": url,
                "protocol": if prefer_h3 { "HTTP/3" } else { "HTTP/1.1" },
                "tlsVersion": "TLSv1.3",
                "usedHttp3": prefer_h3
            }));
        }
        if path == "/actions" {
            let action_type = body
                .and_then(|b| b.get("type"))
                .and_then(|t| t.as_str())
                .unwrap_or("unknown");
            return Ok(mock_action_result(action_type, body));
        }
        Ok(Value::Null)
    }

    async fn start_capture(
        &self,
        interfaces: Vec<String>,
        bpf: Option<String>,
    ) -> AppResult<Value> {
        Ok(serde_json::json!({
            "running": true,
            "interfaces": interfaces,
            "bpf": bpf,
            "pid": null
        }))
    }

    async fn stop_capture(&self) -> AppResult<Value> {
        Ok(serde_json::json!({
            "running": false,
            "interfaces": [],
            "bpf": null,
            "pid": null
        }))
    }

    async fn upsert_multiuser_peer(&self, req: &Value) -> AppResult<Value> {
        let peer_id = req.get("peerId").and_then(|v| v.as_str()).unwrap_or("peer");
        let vlan = req.get("vlanId").and_then(|v| v.as_u64()).unwrap_or(3500);
        Ok(serde_json::json!({
            "peerId": peer_id,
            "wgIface": format!("wgmu{peer_id}"),
            "vxlanIface": format!("vxmu{vlan}"),
            "vlanId": vlan,
            "vxlanVni": req.get("vxlanVni").and_then(|v| v.as_u64()).unwrap_or(13500),
            "bridge": "vmbr_netlab",
            "status": "connected",
            "message": "mock multiuser peer",
            "latencyMs": 4.0,
            "cli": [
                format!("ip link add wgmu{peer_id} type wireguard"),
                format!("ovs-vsctl --may-exist add-port vmbr_netlab vxmu{vlan} tag={vlan}")
            ]
        }))
    }

    async fn delete_multiuser_peer(&self, peer_id: &str) -> AppResult<Value> {
        Ok(serde_json::json!({
            "peerId": peer_id,
            "status": "disconnected",
            "message": "mock removed",
            "bridge": "vmbr_netlab",
            "wgIface": "",
            "vxlanIface": "",
            "vlanId": 0,
            "vxlanVni": 0,
            "cli": []
        }))
    }

    async fn multiuser_peer_status(&self, peer_id: &str) -> AppResult<Value> {
        Ok(serde_json::json!({
            "peerId": peer_id,
            "status": "connected",
            "message": "Handshake OK",
            "latencyMs": 4.0,
            "bridge": "vmbr_netlab",
            "vlanId": 3500,
            "vxlanVni": 13500,
            "wgIface": "wgmu",
            "vxlanIface": "vxmu3500",
            "cli": []
        }))
    }
}

fn mock_action_result(action_type: &str, body: Option<&Value>) -> Value {
    let b = body.cloned().unwrap_or(Value::Null);
    let cmds = mock_equivalent_commands(action_type, body);
    let mut stdout: Option<String> = None;
    match action_type {
        "scan_wireless_networks" => {
            stdout = Some(
                serde_json::json!([
                    {
                        "ssid": "NetLab-WiFi7",
                        "bssid": "02:11:22:33:44:55",
                        "freqMhz": 5955,
                        "band": "band6",
                        "channelWidthMhz": 320,
                        "rssiDbm": -48.0,
                        "security": ["WPA3-SAE"]
                    },
                    {
                        "ssid": "Guest-Net",
                        "bssid": "02:aa:bb:cc:dd:ee",
                        "freqMhz": 2412,
                        "band": "band2_4",
                        "channelWidthMhz": 20,
                        "rssiDbm": -67.0,
                        "security": ["OWE"]
                    }
                ])
                .to_string(),
            );
        }
        "run_desktop_command" => {
            let kind = b.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            stdout = Some(match kind {
                "ping" => "PING ok (mock)\n".into(),
                "ip_addr" | "ip_config" => "eth0 UP 192.168.10.2/24\n".into(),
                "arp" => "192.168.10.1 dev eth0 lladdr 02:00:00:00:00:01 REACHABLE\n".into(),
                "wg_show" => "interface: wg0\n  latest handshake: 12 seconds ago\n  transfer: 1.2 KiB received, 3.4 KiB sent\n".into(),
                _ => format!("[mock] {kind}\n"),
            });
        }
        "run_guest_script" => {
            stdout = Some("[mock] script output\n".into());
        }
        "list_services" => {
            stdout = Some(
                serde_json::json!([
                    { "service": "dhcp", "name": "dhcp", "running": false, "pid": null, "configDir": "/etc/netlab/services/dnsmasq", "listenPorts": [67], "details": "non configurato" },
                    { "service": "dns", "name": "dns", "running": false, "pid": null, "configDir": "/etc/netlab/services/unbound", "listenPorts": [53], "details": "non configurato" },
                    { "service": "ca", "name": "ca", "running": false, "pid": null, "configDir": "/etc/netlab/services/ca", "listenPorts": [], "details": "non configurato" },
                    { "service": "http", "name": "http", "running": false, "pid": null, "configDir": "/etc/netlab/services/caddy", "listenPorts": [80, 443], "details": "non configurato" },
                    { "service": "wireguard", "name": "wireguard", "running": false, "pid": null, "configDir": "/etc/netlab/services/wireguard", "listenPorts": [51820], "details": "non configurato" },
                    { "service": "mqtt", "name": "mqtt", "running": false, "pid": null, "configDir": "/etc/netlab/services/mosquitto", "listenPorts": [1883], "details": "non configurato" },
                    { "service": "radius", "name": "radius", "running": false, "pid": null, "configDir": "/etc/netlab/services/freeradius", "listenPorts": [1812, 1813], "details": "non configurato" },
                    { "service": "ntp", "name": "ntp", "running": false, "pid": null, "configDir": "/etc/netlab/services/chrony", "listenPorts": [123], "details": "non configurato" },
                    { "service": "syslog", "name": "syslog", "running": false, "pid": null, "configDir": "/etc/netlab/services/rsyslog", "listenPorts": [514], "details": "non configurato" },
                    { "service": "sip_pbx", "name": "sip_pbx", "running": false, "pid": null, "configDir": "/etc/netlab/services/asterisk", "listenPorts": [5060], "details": "non configurato" },
                    { "service": "email", "name": "email", "running": false, "pid": null, "configDir": "/etc/netlab/services/email", "listenPorts": [25, 110], "details": "non configurato" },
                    { "service": "ftp", "name": "ftp", "running": false, "pid": null, "configDir": "/etc/netlab/services/ftp", "listenPorts": [21], "details": "non configurato" },
                    { "service": "tftp", "name": "tftp", "running": false, "pid": null, "configDir": "/etc/netlab/services/tftp", "listenPorts": [69], "details": "non configurato" },
                    { "service": "netflow", "name": "netflow", "running": false, "pid": null, "configDir": "/etc/netlab/services/netflow", "listenPorts": [2055], "details": "non configurato" }
                ])
                .to_string(),
            );
        }
        "list_web_files" => {
            stdout = Some(
                serde_json::json!([
                    { "name": "index.html", "path": "index.html", "isDir": false, "size": 64 }
                ])
                .to_string(),
            );
        }
        "read_web_file" => {
            let path = b
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("index.html");
            stdout = Some(format!(
                "<!DOCTYPE html><html><body><h1>NetLab OK</h1><p>{path}</p></body></html>"
            ));
        }
        "mqtt_recent_messages" => {
            stdout = Some("[]".into());
        }
        "syslog_tail" => {
            stdout = Some("mock syslog line 1\nmock syslog line 2\n".into());
        }
        "get_service_status" => {
            let svc = b.get("service").and_then(|v| v.as_str()).unwrap_or("http");
            stdout = Some(
                serde_json::json!({
                    "service": svc,
                    "name": svc,
                    "running": false,
                    "pid": null,
                    "configDir": format!("/etc/netlab/services/{svc}"),
                    "listenPorts": [],
                    "details": "mock"
                })
                .to_string(),
            );
        }
        "http_fetch" => {
            stdout = Some(
                serde_json::json!({
                    "status": 200,
                    "headers": { "content-type": "text/html" },
                    "body": "<html><body>ok</body></html>",
                    "finalUrl": b.get("url").and_then(|u| u.as_str()).unwrap_or(""),
                    "protocol": "HTTP/1.1",
                    "tlsVersion": "TLSv1.3",
                    "usedHttp3": false
                })
                .to_string(),
            );
        }
        "email_fetch" => {
            stdout = Some(
                "From: alice@netlab.it\r\nTo: bob@netlab.it\r\nSubject: Lab\r\n\r\nCiao Bob\r\n"
                    .into(),
            );
        }
        "ftp_list" | "tftp_list" => {
            stdout = Some(
                serde_json::json!([
                    { "name": "welcome.txt", "path": "welcome.txt", "isDir": false, "size": 16 },
                    { "name": "startup-config", "path": "startup-config", "isDir": false, "size": 48 }
                ])
                .to_string(),
            );
        }
        "ftp_get" | "tftp_transfer" => {
            stdout = Some("! mock file content\nhostname Router\n".into());
        }
        "snmp_query" => {
            let oid = b
                .get("oid")
                .and_then(|v| v.as_str())
                .unwrap_or(".1.3.6.1.2.1.1.1.0");
            stdout = Some(format!("{oid} = STRING: \"NetLab FRR Linux 6.8\""));
        }
        "netflow_stats" => {
            stdout = Some(
                serde_json::json!({
                    "flows": [
                        { "srcIp": "192.168.10.10", "dstIp": "192.168.20.1", "protocol": "TCP", "bytes": 450000, "packets": 7000, "srcPort": 40000, "dstPort": 80, "timestampUnixMs": 0 },
                        { "srcIp": "192.168.10.11", "dstIp": "8.8.8.8", "protocol": "UDP", "bytes": 12000, "packets": 40, "srcPort": 53000, "dstPort": 53, "timestampUnixMs": 0 }
                    ],
                    "byProtocol": [
                        { "protocol": "TCP", "bytes": 450000, "percent": 97.4 },
                        { "protocol": "UDP", "bytes": 12000, "percent": 2.6 }
                    ],
                    "totalBytes": 462000
                })
                .to_string(),
            );
        }
        _ => {}
    }
    serde_json::json!({
        "success": true,
        "action": action_type,
        "message": format!("mock ok: {action_type}"),
        "equivalentCliCommands": cmds,
        "stdout": stdout,
    })
}

fn mock_equivalent_commands(action_type: &str, body: Option<&Value>) -> Vec<String> {
    let b = body.cloned().unwrap_or(Value::Null);
    match action_type {
        "configure_ipv4_static" => {
            let iface = b
                .get("interface")
                .and_then(|v| v.as_str())
                .unwrap_or("eth0");
            let cidr = b
                .get("addressCidr")
                .and_then(|v| v.as_str())
                .unwrap_or("0.0.0.0/32");
            vec![
                format!("ip addr flush dev {iface}"),
                format!("ip addr add {cidr} dev {iface}"),
                format!("ip link set dev {iface} up"),
            ]
        }
        "configure_ipv4_dhcp" => {
            let iface = b
                .get("interface")
                .and_then(|v| v.as_str())
                .unwrap_or("eth0");
            vec![
                format!("ip link set dev {iface} up"),
                format!("udhcpc -i {iface}"),
            ]
        }
        "set_interface_state" => {
            let iface = b
                .get("interface")
                .and_then(|v| v.as_str())
                .unwrap_or("eth0");
            let up = b.get("up").and_then(|v| v.as_bool()).unwrap_or(true);
            vec![format!(
                "ip link set dev {iface} {}",
                if up { "up" } else { "down" }
            )]
        }
        "set_hostname" => {
            let hn = b
                .get("hostname")
                .and_then(|v| v.as_str())
                .unwrap_or("netlab");
            vec![format!("hostnamectl set-hostname {hn}")]
        }
        "set_dns_servers" => vec!["tee /etc/resolv.conf".into()],
        "frr_write_memory" => vec!["vtysh -c 'write memory'".into()],
        "frr_erase_config" => vec!["vtysh -c 'write erase'".into()],
        "frr_export_configs" => vec!["vtysh -c 'show running-config'".into()],
        "configure_access_point" => {
            let ssid = b.get("ssid").and_then(|v| v.as_str()).unwrap_or("NetLab");
            vec![
                format!("# hostapd ssid={ssid}"),
                "hostapd -B /tmp/hostapd.conf".into(),
                "wifi reload".into(),
            ]
        }
        "add_static_route" | "frr_static_routes" => {
            vec!["ip route replace …".into()]
        }
        "assign_firewall_zones"
        | "apply_perimeter_firewall_rules"
        | "apply_perimeter_nat_rules" => {
            vec![
                "nft -c -f /tmp/netlab-perimeter.nft".into(),
                "nft delete table inet perimeter_fw".into(),
                "nft -f /tmp/netlab-perimeter.nft".into(),
            ]
        }
        "configure_ipsec_ikev2" => {
            vec![
                "tee /etc/swanctl/conf.d/netlab-s2s.conf".into(),
                "swanctl --load-all".into(),
                "swanctl --list-sas".into(),
            ]
        }
        "configure_suricata" => {
            let mode = b.get("mode").and_then(|v| v.as_str()).unwrap_or("ids");
            vec![
                "suricata -T -c /etc/suricata/suricata-netlab.yaml".into(),
                format!("# suricata mode={mode}"),
            ]
        }
        "softphone_register" | "softphone_dial" | "softphone_answer" | "softphone_hangup" => {
            vec![
                "# SIP/2.0 over UDP :5060".into(),
                "# RTP G.711 PCMU UDP burst".into(),
            ]
        }
        "cellular_attach" => {
            let apn = b.get("apn").and_then(|v| v.as_str()).unwrap_or("internet");
            vec![
                format!("# cellular attach APN={apn}"),
                "ip link set wwan0 up".into(),
            ]
        }
        "cellular_detach" => vec!["ip link set wwan0 down".into()],
        "email_send" | "email_fetch" => {
            vec!["# SMTP/POP3 over TCP".into()]
        }
        "ftp_list"
        | "ftp_get"
        | "ftp_put"
        | "tftp_transfer"
        | "tftp_list"
        | "copy_running_config_tftp" => {
            vec!["# FTP/TFTP transfer".into()]
        }
        "configure_snmp_agent" | "snmp_query" | "mib_tree" => {
            vec!["snmpget -v2c -c public 127.0.0.1 .1.3.6.1.2.1.1.1.0".into()]
        }
        "configure_netflow_exporter" | "netflow_stats" => {
            vec!["# softflowd / netflow collector".into()]
        }
        _ => vec![format!("# mock action {action_type}")],
    }
}
