//! Background MQTT subscriber (`mosquitto_sub`) for IoT telemetry topics.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::format_cli_command;
use crate::services_manager::process::{ensure_service_dirs, is_dry_run, service_dir};
use crate::services_manager::MqttMessage;
use crate::services_manager::{mqtt_recent_messages, ServiceKind};

const DEFAULT_TOPIC: &str = "netlab/iot/#";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MqttSubscribeRequest {
    #[serde(default = "default_topic")]
    pub topic: String,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_topic() -> String {
    DEFAULT_TOPIC.into()
}
fn default_host() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    1883
}

struct WorkerState {
    child: Option<Child>,
    running: AtomicBool,
}

impl Default for WorkerState {
    fn default() -> Self {
        Self {
            child: None,
            running: AtomicBool::new(false),
        }
    }
}

fn worker_lock() -> &'static Mutex<WorkerState> {
    use std::sync::OnceLock;
    static WORKER: OnceLock<Mutex<WorkerState>> = OnceLock::new();
    WORKER.get_or_init(|| Mutex::new(WorkerState::default()))
}

fn telemetry_log() -> std::path::PathBuf {
    service_dir(ServiceKind::Mqtt).join("iot_telemetry.jsonl")
}

fn append_telemetry(topic: &str, payload: &str) {
    let _ = ensure_service_dirs(ServiceKind::Mqtt);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let msg = MqttMessage {
        topic: topic.into(),
        payload: payload.into(),
        timestamp_unix_ms: ts,
    };
    if let Ok(line) = serde_json::to_string(&msg) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(telemetry_log())
        {
            let _ = writeln!(f, "{line}");
        }
        // Also mirror into the shared Mosquitto message log used by the UI.
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(service_dir(ServiceKind::Mqtt).join("messages.jsonl"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Start `mosquitto_sub -v` on IoT topics (idempotent).
pub fn start_mqtt_worker(req: &MqttSubscribeRequest) -> AgentResult<GuestActionResult> {
    let topic = if req.topic.trim().is_empty() {
        DEFAULT_TOPIC.to_string()
    } else {
        req.topic.trim().to_string()
    };
    let host = req.host.trim();
    let port = req.port.to_string();

    let mut guard = worker_lock()
        .lock()
        .map_err(|_| AgentError::Command("mqtt worker lock".into()))?;
    if guard.running.load(Ordering::SeqCst) {
        return Ok(GuestActionResult::ok(
            "start_mqtt_worker",
            "worker MQTT già attivo",
            vec![],
        ));
    }

    let cli = format_cli_command(
        "mosquitto_sub",
        &["-h", host, "-p", &port, "-t", &topic, "-v"],
    );

    if is_dry_run() {
        guard.running.store(true, Ordering::SeqCst);
        // Seed a sample IoT event for UI dry-run.
        append_telemetry("netlab/iot/demo/temperature", "22.5");
        return Ok(GuestActionResult::ok(
            "start_mqtt_worker",
            format!("dry-run worker su {topic}"),
            vec![cli],
        ));
    }

    let mut child = Command::new("mosquitto_sub")
        .args(["-h", host, "-p", &port, "-t", &topic, "-v"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AgentError::Command(format!("mosquitto_sub: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AgentError::Command("mosquitto_sub stdout".into()))?;

    let running = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&running);
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if !flag.load(Ordering::SeqCst) {
                break;
            }
            // `-v` → "topic payload…"
            let mut parts = line.splitn(2, char::is_whitespace);
            let t = parts.next().unwrap_or("").trim();
            let p = parts.next().unwrap_or("").trim();
            if !t.is_empty() {
                append_telemetry(t, p);
            }
        }
    });

    guard.child = Some(child);
    guard.running.store(true, Ordering::SeqCst);

    Ok(GuestActionResult::ok(
        "start_mqtt_worker",
        format!("sottoscrizione MQTT attiva su {topic}"),
        vec![cli],
    ))
}

pub fn stop_mqtt_worker() -> AgentResult<GuestActionResult> {
    let mut guard = worker_lock()
        .lock()
        .map_err(|_| AgentError::Command("mqtt worker lock".into()))?;
    guard.running.store(false, Ordering::SeqCst);
    if let Some(mut child) = guard.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(GuestActionResult::ok(
        "stop_mqtt_worker",
        "worker MQTT arrestato",
        vec!["# mosquitto_sub terminated".into()],
    ))
}

pub fn recent_telemetry(limit: usize) -> AgentResult<Vec<MqttMessage>> {
    let path = telemetry_log();
    if !path.exists() {
        // Fallback to messages.jsonl
        return mqtt_recent_messages(limit);
    }
    let file = std::fs::File::open(path)?;
    let lines: Vec<String> = BufReader::new(file).lines().map_while(Result::ok).collect();
    let start = lines.len().saturating_sub(limit.max(1));
    Ok(lines[start..]
        .iter()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}

pub fn is_worker_running() -> bool {
    worker_lock()
        .lock()
        .map(|g| g.running.load(Ordering::SeqCst))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_start_stop_worker() {
        crate::services_manager::process::set_dry_run(true);
        let res = start_mqtt_worker(&MqttSubscribeRequest {
            topic: "netlab/iot/#".into(),
            host: "127.0.0.1".into(),
            port: 1883,
        })
        .unwrap();
        assert!(res.success);
        assert!(is_worker_running());
        let stop = stop_mqtt_worker().unwrap();
        assert!(stop.success);
    }
}
