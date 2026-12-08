//! Generate real guest traffic (ICMP/TCP/UDP/DNS/HTTP) for Simulation Mode PDUs.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::AppResult;
use crate::orchestrator::LabOrchestrator;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimplePduRequest {
    pub src_node_id: String,
    pub dst_node_id: String,
    #[serde(default)]
    pub count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComplexPduKind {
    Icmp,
    Tcp,
    Udp,
    Dns,
    Http,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComplexPduSpec {
    pub src_node_id: String,
    pub dst_node_id: String,
    pub kind: ComplexPduKind,
    /// Destination IP or hostname reachable inside the lab.
    pub target: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub ttl: Option<u8>,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub count: Option<u32>,
}

impl LabOrchestrator {
    /// Send a real ICMP echo from the source container toward the destination.
    pub async fn send_simple_pdu(&self, req: SimplePduRequest) -> AppResult<Value> {
        let target = self.resolve_ping_target(&req.dst_node_id).await?;
        let count = req.count.unwrap_or(4).clamp(1, 20);
        let action = json!({
            "type": "run_diagnostic_command",
            "command": "ping",
            "target": target,
            "count": count
        });
        self.execute_guest_action(&req.src_node_id, action).await
    }

    /// Generate richer traffic from the source container.
    pub async fn send_complex_pdu(&self, spec: ComplexPduSpec) -> AppResult<Value> {
        let target = if spec.target.trim().is_empty() {
            self.resolve_ping_target(&spec.dst_node_id).await?
        } else {
            spec.target.trim().to_string()
        };
        let count = spec.count.unwrap_or(2).clamp(1, 20);
        let port = spec.port.unwrap_or(match spec.kind {
            ComplexPduKind::Dns => 53,
            ComplexPduKind::Http => 80,
            ComplexPduKind::Tcp => 80,
            ComplexPduKind::Udp => 9,
            ComplexPduKind::Icmp => 0,
        });
        let size = spec.size.unwrap_or(64).clamp(16, 1400);
        let ttl = spec.ttl.unwrap_or(64);

        let action = match spec.kind {
            ComplexPduKind::Icmp => json!({
                "type": "run_diagnostic_command",
                "command": "ping",
                "target": target,
                "count": count
            }),
            ComplexPduKind::Dns => json!({
                "type": "run_diagnostic_command",
                "command": "nslookup",
                "target": target,
                "count": 1
            }),
            ComplexPduKind::Http => json!({
                "type": "http_fetch",
                "url": if target.starts_with("http") {
                    target.clone()
                } else {
                    format!("http://{target}:{port}/")
                },
                "method": "GET",
                "preferHttp3": false
            }),
            ComplexPduKind::Tcp | ComplexPduKind::Udp => {
                // Allowlisted raw: use python3 one-liner via run_guest_script for controlled size/ttl.
                let proto = if matches!(spec.kind, ComplexPduKind::Tcp) {
                    "tcp"
                } else {
                    "udp"
                };
                let script = format!(
                    r#"import socket,sys
proto="{proto}"
target="{target}"
port={port}
size={size}
ttl={ttl}
count={count}
data=b"N"*size
for i in range(count):
    if proto=="tcp":
        s=socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            s.setsockopt(socket.IPPROTO_IP, socket.IP_TTL, ttl)
        except Exception:
            pass
        try:
            s.settimeout(2)
            s.connect((target, port))
            s.sendall(data)
            s.close()
            print("tcp ok", i)
        except Exception as e:
            print("tcp", e)
    else:
        s=socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            s.setsockopt(socket.IPPROTO_IP, socket.IP_TTL, ttl)
        except Exception:
            pass
        s.sendto(data, (target, port))
        print("udp ok", i)
        s.close()
"#
                );
                json!({
                    "type": "run_guest_script",
                    "language": "python",
                    "source": script
                })
            }
        };
        self.execute_guest_action(&spec.src_node_id, action).await
    }

    async fn resolve_ping_target(&self, node_id: &str) -> AppResult<String> {
        let rt = self.runtime.read().await;
        if let Some(n) = rt.nodes.get(node_id) {
            for iface in &n.node.interfaces {
                if let Some(ip) = &iface.ipv4 {
                    return Ok(ip.split('/').next().unwrap_or(ip).to_string());
                }
            }
            // Fall back to guest state later; use node name as last resort hostname.
            return Ok(n.node.name.clone());
        }
        Ok(node_id.to_string())
    }
}
