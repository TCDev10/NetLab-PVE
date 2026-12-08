//! IoT device profiles, attributes, and MQTT telemetry payloads.

use serde::{Deserialize, Serialize};

/// Sensor / actuator role for canvas animation + MQTT topics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IotDeviceKind {
    Mcu,
    Sbc,
    TempSensor,
    MotionSensor,
    LightSensor,
    LampActuator,
    DoorActuator,
    FanActuator,
}

impl IotDeviceKind {
    pub fn default_topic(&self, node_id: &str) -> String {
        match self {
            Self::TempSensor => format!("netlab/iot/{node_id}/temperature"),
            Self::MotionSensor => format!("netlab/iot/{node_id}/motion"),
            Self::LightSensor => format!("netlab/iot/{node_id}/light"),
            Self::LampActuator => format!("netlab/iot/{node_id}/lamp"),
            Self::DoorActuator => format!("netlab/iot/{node_id}/door"),
            Self::FanActuator => format!("netlab/iot/{node_id}/fan"),
            Self::Mcu | Self::Sbc => format!("netlab/iot/{node_id}/telemetry"),
        }
    }

    pub fn is_sensor(&self) -> bool {
        matches!(
            self,
            Self::TempSensor | Self::MotionSensor | Self::LightSensor
        )
    }

    pub fn is_actuator(&self) -> bool {
        matches!(
            self,
            Self::LampActuator | Self::DoorActuator | Self::FanActuator
        )
    }
}

/// Packet Tracer–style device attributes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceAttributes {
    /// Nominal power draw (Watt).
    #[serde(default = "default_watts")]
    pub power_watts: f64,
    /// Estimated unit cost (currency-agnostic number).
    #[serde(default = "default_cost")]
    pub estimated_cost: f64,
    /// Mean time between failures (hours).
    #[serde(default = "default_mtbf")]
    pub mtbf_hours: f64,
}

fn default_watts() -> f64 {
    5.0
}
fn default_cost() -> f64 {
    25.0
}
fn default_mtbf() -> f64 {
    50_000.0
}

impl Default for DeviceAttributes {
    fn default() -> Self {
        Self {
            power_watts: default_watts(),
            estimated_cost: default_cost(),
            mtbf_hours: default_mtbf(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IotProfile {
    pub kind: IotDeviceKind,
    /// MQTT topic (published/subscribed via Mosquitto).
    pub mqtt_topic: String,
    /// Broker node id in the lab topology (server running Mosquitto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broker_node_id: Option<String>,
    /// Last known numeric / string value for UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_value: Option<String>,
}

/// Telemetry event forwarded to the desktop UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IotTelemetryEvent {
    pub topic: String,
    pub payload: String,
    pub timestamp_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_node_id: Option<String>,
}
