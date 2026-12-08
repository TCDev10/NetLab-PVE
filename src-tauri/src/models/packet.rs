use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Direction of an OSI stack view relative to a hop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerDirection {
    Inbound,
    Outbound,
}

/// One ISO/OSI layer with dissected field map from tshark EK JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsiLayer {
    /// 1..=7
    pub number: u8,
    pub name: String,
    pub direction: LayerDirection,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

/// Hop on the correlated path through the lab topology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PacketHop {
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iface: Option<String>,
}

/// Packet tracked during Simulation mode (PDUs on the canvas).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationPacket {
    pub id: String,
    pub source_node_id: String,
    pub destination_node_id: String,
    pub protocol: String,
    pub payload_size: u32,
    pub ttl: u8,
    pub timestamp_ms: u64,
    /// Legacy hop id list (node ids) for UI that expects `path: string[]`.
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst_mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_id: Option<u16>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub hops: Vec<PacketHop>,
    #[serde(default)]
    pub inbound_layers: Vec<OsiLayer>,
    #[serde(default)]
    pub outbound_layers: Vec<OsiLayer>,
    /// Optional raw Elastic JSON line for debugging (trimmed in ring buffer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_ek: Option<Value>,
}
