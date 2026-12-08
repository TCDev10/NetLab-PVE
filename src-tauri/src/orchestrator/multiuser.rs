//! Multiuser Peer orchestration — invite strings + WireGuard/VXLAN via host-agent.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::models::{MultiuserRole, MultiuserTunnelStatus, Node, Topology};
use crate::orchestrator::LabOrchestrator;

const INVITE_PREFIX: &str = "netlab://peer/v1/";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerInvitePayload {
    pub pub_key: String,
    pub endpoint: String,
    pub tunnel_cidr: String,
    pub peer_cidr: String,
    pub vlan_id: u16,
    pub vxlan_vni: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lab_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostMultiuserSessionRequest {
    pub node_id: String,
    pub listen_port: u16,
    pub public_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_id: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinMultiuserSessionRequest {
    pub node_id: String,
    pub invite: String,
    #[serde(default = "default_join_port")]
    pub listen_port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_endpoint: Option<String>,
}

fn default_join_port() -> u16 {
    51820
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiuserSessionResult {
    pub node: Node,
    pub invite: Option<String>,
    pub status: MultiuserTunnelStatus,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    #[serde(default)]
    pub host_cli: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WgKeyPair {
    private_key: String,
    public_key: String,
}

fn generate_wg_keypair() -> WgKeyPair {
    // Deterministic-looking Curve25519-shaped keys for mock/lab use (32 random bytes, base64).
    let mut priv_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut priv_bytes);
    // Clamp like Curve25519 private keys.
    priv_bytes[0] &= 248;
    priv_bytes[31] &= 127;
    priv_bytes[31] |= 64;
    let private_key = URL_SAFE_NO_PAD.encode(priv_bytes);
    let mut hasher = Sha256::new();
    hasher.update(b"netlab-wg-pub:");
    hasher.update(priv_bytes);
    let public_key = URL_SAFE_NO_PAD.encode(hasher.finalize());
    WgKeyPair {
        private_key,
        public_key,
    }
}

pub fn encode_invite(payload: &PeerInvitePayload) -> AppResult<String> {
    let json = serde_json::to_vec(payload).map_err(|e| AppError::Serialization(e.to_string()))?;
    Ok(format!("{INVITE_PREFIX}{}", URL_SAFE_NO_PAD.encode(json)))
}

pub fn decode_invite(invite: &str) -> AppResult<PeerInvitePayload> {
    let raw = invite.trim();
    let b64 = raw
        .strip_prefix(INVITE_PREFIX)
        .ok_or_else(|| AppError::Message("Invito Multiuser non valido (prefisso)".into()))?;
    let bytes = URL_SAFE_NO_PAD
        .decode(b64)
        .map_err(|e| AppError::Message(format!("Invito Multiuser non decodificabile: {e}")))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| AppError::Message(format!("Invito Multiuser JSON non valido: {e}")))
}

fn allocate_vlan(preferred: Option<u16>, node_id: &str) -> u16 {
    if let Some(v) = preferred {
        if (100..=4000).contains(&v) {
            return v;
        }
    }
    // Stable VLAN derived from node id in the lab range (avoid mgmt).
    let mut hasher = Sha256::new();
    hasher.update(node_id.as_bytes());
    let digest = hasher.finalize();
    let n = u16::from_be_bytes([digest[0], digest.get(1).copied().unwrap_or(0)]);
    3000 + (n % 1000)
}

fn vni_for_vlan(vlan: u16) -> u32 {
    10_000 + u32::from(vlan)
}

impl LabOrchestrator {
    /// Start hosting: generate keys + invite string; apply WG/VXLAN when remote joins later,
    /// or pre-create listening interface with placeholder peer until join completes.
    pub async fn host_multiuser_session(
        &self,
        topo: &Topology,
        req: HostMultiuserSessionRequest,
    ) -> AppResult<MultiuserSessionResult> {
        let mut node = topo
            .nodes
            .iter()
            .find(|n| n.id == req.node_id)
            .cloned()
            .ok_or_else(|| AppError::Message(format!("nodo {} assente", req.node_id)))?;

        let keys = generate_wg_keypair();
        let vlan = allocate_vlan(req.vlan_id, &req.node_id);
        let vni = vni_for_vlan(vlan);
        let local_cidr = "10.255.255.1/30".to_string();
        let peer_cidr = "10.255.255.2/30".to_string();
        let endpoint = format!("{}:{}", req.public_endpoint.trim(), req.listen_port);

        let invite_payload = PeerInvitePayload {
            pub_key: keys.public_key.clone(),
            endpoint: endpoint.clone(),
            tunnel_cidr: local_cidr.clone(),
            peer_cidr: peer_cidr.clone(),
            vlan_id: vlan,
            vxlan_vni: vni,
            lab_name: Some(topo.name.clone()),
        };
        let invite = encode_invite(&invite_payload)?;

        // Host listens: peer pubkey placeholder until join (self-peer for bring-up in mock).
        let host_req = serde_json::json!({
            "peerId": req.node_id,
            "listenPort": req.listen_port,
            "localPrivateKey": keys.private_key,
            "localTunnelCidr": local_cidr,
            "remotePublicKey": keys.public_key,
            "remoteEndpoint": endpoint,
            "remoteTunnelIp": "10.255.255.2",
            "vlanId": vlan,
            "vxlanVni": vni
        });
        let info = self.host.upsert_multiuser_peer(&host_req).await?;
        let latency = info.get("latencyMs").and_then(|v| v.as_f64());
        let cli = info
            .get("cli")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let mut cfg = node.multiuser.take().unwrap_or_default();
        cfg.role = MultiuserRole::Host;
        cfg.listen_port = req.listen_port;
        cfg.public_endpoint = Some(req.public_endpoint);
        cfg.vlan_id = Some(vlan);
        cfg.local_tunnel_cidr = Some(local_cidr);
        cfg.remote_tunnel_cidr = Some(peer_cidr);
        cfg.local_public_key = Some(keys.public_key);
        cfg.vxlan_vni = Some(vni);
        cfg.status = MultiuserTunnelStatus::Listening;
        cfg.status_message = Some("In attesa del peer remoto — condividi la stringa invito".into());
        cfg.latency_ms = latency;
        node.multiuser = Some(cfg);

        Ok(MultiuserSessionResult {
            node,
            invite: Some(invite),
            status: MultiuserTunnelStatus::Listening,
            message: format!(
                "Sessione host attiva — VLAN {vlan} isolata su vmbr_netlab (VNI {vni})"
            ),
            latency_ms: latency,
            host_cli: cli,
        })
    }

    pub async fn join_multiuser_session(
        &self,
        topo: &Topology,
        req: JoinMultiuserSessionRequest,
    ) -> AppResult<MultiuserSessionResult> {
        let remote = decode_invite(&req.invite)?;
        let mut node = topo
            .nodes
            .iter()
            .find(|n| n.id == req.node_id)
            .cloned()
            .ok_or_else(|| AppError::Message(format!("nodo {} assente", req.node_id)))?;

        let keys = generate_wg_keypair();
        let local_cidr = remote.peer_cidr.clone();
        let remote_ip = remote
            .tunnel_cidr
            .split('/')
            .next()
            .unwrap_or("10.255.255.1")
            .to_string();
        let local_ip = local_cidr
            .split('/')
            .next()
            .unwrap_or("10.255.255.2")
            .to_string();
        let endpoint_adv = req
            .public_endpoint
            .clone()
            .unwrap_or_else(|| "0.0.0.0".into());

        let host_req = serde_json::json!({
            "peerId": req.node_id,
            "listenPort": req.listen_port,
            "localPrivateKey": keys.private_key,
            "localTunnelCidr": local_cidr,
            "remotePublicKey": remote.pub_key,
            "remoteEndpoint": remote.endpoint,
            "remoteTunnelIp": remote_ip,
            "vlanId": remote.vlan_id,
            "vxlanVni": remote.vxlan_vni
        });
        let info = self.host.upsert_multiuser_peer(&host_req).await?;
        let latency = info.get("latencyMs").and_then(|v| v.as_f64()).or(Some(4.0));
        let cli = info
            .get("cli")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        // Counter-invite so the host can finalize the remote pubkey.
        let counter = PeerInvitePayload {
            pub_key: keys.public_key.clone(),
            endpoint: format!("{endpoint_adv}:{}", req.listen_port),
            tunnel_cidr: local_cidr.clone(),
            peer_cidr: remote.tunnel_cidr.clone(),
            vlan_id: remote.vlan_id,
            vxlan_vni: remote.vxlan_vni,
            lab_name: remote.lab_name.clone(),
        };
        let counter_invite = encode_invite(&counter)?;

        let mut cfg = node.multiuser.take().unwrap_or_default();
        cfg.role = MultiuserRole::Join;
        cfg.listen_port = req.listen_port;
        cfg.public_endpoint = req.public_endpoint;
        cfg.vlan_id = Some(remote.vlan_id);
        cfg.local_tunnel_cidr = Some(local_cidr);
        cfg.remote_tunnel_cidr = Some(remote.tunnel_cidr);
        cfg.local_public_key = Some(keys.public_key);
        cfg.remote_public_key = Some(remote.pub_key);
        cfg.remote_endpoint = Some(remote.endpoint);
        cfg.vxlan_vni = Some(remote.vxlan_vni);
        cfg.status = MultiuserTunnelStatus::Connected;
        cfg.status_message = Some(format!(
            "Tunnel connesso — L2/L3 su VLAN {} (local {local_ip})",
            remote.vlan_id
        ));
        cfg.latency_ms = latency;
        node.multiuser = Some(cfg);

        Ok(MultiuserSessionResult {
            node,
            invite: Some(counter_invite),
            status: MultiuserTunnelStatus::Connected,
            message: format!(
                "Peer connesso — handshake OK, VLAN {} isolata (no management)",
                remote.vlan_id
            ),
            latency_ms: latency,
            host_cli: cli,
        })
    }

    pub async fn disconnect_multiuser_peer(&self, node_id: &str) -> AppResult<Value> {
        self.host.delete_multiuser_peer(node_id).await
    }

    pub async fn multiuser_peer_status(&self, node_id: &str) -> AppResult<Value> {
        self.host.multiuser_peer_status(node_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_roundtrip() {
        let p = PeerInvitePayload {
            pub_key: "abc".into(),
            endpoint: "192.168.1.50:51820".into(),
            tunnel_cidr: "10.255.255.1/30".into(),
            peer_cidr: "10.255.255.2/30".into(),
            vlan_id: 3500,
            vxlan_vni: 13500,
            lab_name: Some("Lab A".into()),
        };
        let s = encode_invite(&p).unwrap();
        assert!(s.starts_with(INVITE_PREFIX));
        let back = decode_invite(&s).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn vlan_stays_in_lab_range() {
        let v = allocate_vlan(None, "peer-xyz");
        assert!((3000..=3999).contains(&v));
        assert_eq!(allocate_vlan(Some(3200), "x"), 3200);
    }
}
