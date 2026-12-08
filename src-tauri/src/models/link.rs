use serde::{Deserialize, Serialize};

/// How two interfaces are connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkType {
    Wired,
    Wireless,
}

/// Optional impairment applied to a link during simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDegradation {
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bandwidth_mbps: Option<f64>,
    pub corruption_percent: f64,
}

impl Default for LinkDegradation {
    fn default() -> Self {
        Self {
            latency_ms: 0.0,
            jitter_ms: 0.0,
            packet_loss_percent: 0.0,
            bandwidth_mbps: None,
            corruption_percent: 0.0,
        }
    }
}

/// Bidirectional association between two node interfaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub source_node_id: String,
    pub source_interface_id: String,
    pub target_node_id: String,
    pub target_interface_id: String,
    pub link_type: LinkType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degradation: Option<LinkDegradation>,
    /// Effective line rate after NIC auto-negotiation (Mbps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negotiated_speed_mbps: Option<u64>,
}
