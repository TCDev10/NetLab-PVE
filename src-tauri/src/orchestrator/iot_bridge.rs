//! Poll Mosquitto IoT telemetry from a broker guest and emit desktop events.

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::watch;

use crate::error::AppResult;
use crate::models::IotTelemetryEvent;
use crate::orchestrator::LabOrchestrator;

pub const IOT_TELEMETRY_EVENT: &str = "iot://telemetry-updated";

#[derive(Debug, Default)]
pub struct IotBridgeState {
    pub broker_node_id: Option<String>,
    pub last_keys: HashSet<String>,
    pub running: bool,
}

impl LabOrchestrator {
    /// Start / refresh MQTT worker on the broker guest and return latest telemetry.
    pub async fn poll_iot_telemetry(
        &self,
        broker_node_id: &str,
        limit: usize,
    ) -> AppResult<Vec<IotTelemetryEvent>> {
        let vmid = self.require_vmid(broker_node_id).await?;
        // Ensure subscriber is running on the broker container.
        let _ = self
            .guest
            .execute_action(
                vmid,
                &serde_json::json!({
                    "type": "start_mqtt_worker",
                    "topic": "netlab/iot/#",
                    "host": "127.0.0.1",
                    "port": 1883
                }),
            )
            .await;

        let raw = self
            .guest
            .execute_action(
                vmid,
                &serde_json::json!({
                    "type": "iot_telemetry",
                    "limit": limit
                }),
            )
            .await?;

        Ok(parse_telemetry_action(raw, broker_node_id))
    }

    pub async fn publish_iot_sensor(
        &self,
        node_id: &str,
        topic: &str,
        payload: &str,
    ) -> AppResult<Value> {
        let action = serde_json::json!({
            "type": "mqtt_publish",
            "topic": topic,
            "payload": payload,
            "qos": 0,
            "retain": false
        });
        self.execute_guest_action(node_id, action).await
    }
}

fn parse_telemetry_action(raw: Value, broker_node_id: &str) -> Vec<IotTelemetryEvent> {
    let stdout = raw.get("stdout").and_then(|v| v.as_str()).unwrap_or("");
    let parsed: Value = serde_json::from_str(stdout).unwrap_or(Value::Null);
    let arr = if let Some(a) = parsed.as_array() {
        a.clone()
    } else if let Some(a) = raw.as_array() {
        a.clone()
    } else {
        vec![]
    };
    arr.iter()
        .filter_map(|m| {
            let topic = m.get("topic")?.as_str()?.to_string();
            let payload = m
                .get("payload")
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string();
            let ts = m
                .get("timestampUnixMs")
                .or_else(|| m.get("timestamp_unix_ms"))
                .and_then(|t| t.as_u64())
                .unwrap_or(0);
            Some(IotTelemetryEvent {
                topic,
                payload,
                timestamp_ms: ts,
                source_node_id: Some(broker_node_id.to_string()),
            })
        })
        .collect()
}

/// Shared handle so the Tauri app can stop the poll loop on exit.
pub type IotBridgeHandle = Arc<Mutex<IotBridgeState>>;

pub fn new_iot_bridge() -> IotBridgeHandle {
    Arc::new(Mutex::new(IotBridgeState::default()))
}

pub type IotStopRx = watch::Receiver<bool>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stdout_json_array() {
        let raw = serde_json::json!({
            "success": true,
            "stdout": "[{\"topic\":\"netlab/iot/s1/temperature\",\"payload\":\"21.5\",\"timestampUnixMs\":1}]"
        });
        let ev = parse_telemetry_action(raw, "broker");
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].topic, "netlab/iot/s1/temperature");
        assert_eq!(ev[0].payload, "21.5");
    }
}
