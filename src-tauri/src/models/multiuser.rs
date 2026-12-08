//! Multiuser Peer — encrypted WireGuard bridge between two NetLab PVE instances.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MultiuserRole {
    #[default]
    Host,
    Join,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MultiuserTunnelStatus {
    #[default]
    Disconnected,
    Listening,
    Connecting,
    Connected,
    Error,
}

/// Per-node Multiuser Peer configuration (canvas device).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiuserPeerConfig {
    pub role: MultiuserRole,
    /// Local WireGuard UDP listen port.
    #[serde(default = "default_wg_port")]
    pub listen_port: u16,
    /// Public / LAN endpoint hostname or IP advertised in the invite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_endpoint: Option<String>,
    /// Dedicated VLAN on `vmbr_netlab` isolating the peer tunnel (no mgmt exposure).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_id: Option<u16>,
    /// Local tunnel address inside the /30 (e.g. 10.255.255.1/30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_tunnel_cidr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_tunnel_cidr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vxlan_vni: Option<u32>,
    #[serde(default)]
    pub status: MultiuserTunnelStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
}

fn default_wg_port() -> u16 {
    51820
}

impl Default for MultiuserPeerConfig {
    fn default() -> Self {
        Self {
            role: MultiuserRole::Host,
            listen_port: default_wg_port(),
            public_endpoint: None,
            vlan_id: None,
            local_tunnel_cidr: None,
            remote_tunnel_cidr: None,
            local_public_key: None,
            remote_public_key: None,
            remote_endpoint: None,
            vxlan_vni: None,
            status: MultiuserTunnelStatus::Disconnected,
            status_message: None,
            latency_ms: None,
        }
    }
}
