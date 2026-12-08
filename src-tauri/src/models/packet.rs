use serde::{Deserialize, Serialize};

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
    #[serde(default)]
    pub path: Vec<String>,
}
