//! Passiveive packet capture via `tshark -T ek` (no NFQUEUE).

use std::collections::HashSet;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, Mutex};
use tracing::{info, warn};

use crate::error::{HostError, HostResult};
use crate::exec::is_dry_run;

const DEFAULT_BRIDGE_IFACE: &str = "vmbr_netlab";
const BROADCAST_CAPACITY: usize = 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStartRequest {
    #[serde(default)]
    pub interfaces: Vec<String>,
    /// Optional BPF filter (e.g. exclude management).
    #[serde(default)]
    pub bpf: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    pub running: bool,
    pub interfaces: Vec<String>,
    pub bpf: Option<String>,
    pub pid: Option<u32>,
}

struct CaptureInner {
    child: Option<Child>,
    interfaces: Vec<String>,
    bpf: Option<String>,
}

/// Lifecycle manager for a single tshark capture process + fan-out of EK JSON lines.
pub struct CaptureManager {
    inner: Mutex<CaptureInner>,
    running: AtomicBool,
    tx: broadcast::Sender<String>,
}

impl Default for CaptureManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureManager {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            inner: Mutex::new(CaptureInner {
                child: None,
                interfaces: Vec::new(),
                bpf: None,
            }),
            running: AtomicBool::new(false),
            tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.tx.subscribe()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub async fn status(&self) -> CaptureStatus {
        let guard = self.inner.lock().await;
        CaptureStatus {
            running: self.is_running(),
            interfaces: guard.interfaces.clone(),
            bpf: guard.bpf.clone(),
            pid: guard.child.as_ref().and_then(|c| c.id()),
        }
    }

    pub async fn start(&self, req: CaptureStartRequest) -> HostResult<CaptureStatus> {
        let mut guard = self.inner.lock().await;
        if self.running.load(Ordering::SeqCst) {
            return Err(HostError::InvalidArgument(
                "cattura già attiva — stop prima di riavviare".into(),
            ));
        }

        let mut ifaces: Vec<String> = if req.interfaces.is_empty() {
            vec![DEFAULT_BRIDGE_IFACE.into()]
        } else {
            req.interfaces
        };
        // de-dup
        let mut seen = HashSet::new();
        ifaces.retain(|i| seen.insert(i.clone()));

        for iface in &ifaces {
            validate_iface(iface)?;
        }
        if let Some(bpf) = &req.bpf {
            validate_bpf(bpf)?;
        }

        guard.interfaces = ifaces.clone();
        guard.bpf = req.bpf.clone();

        if is_dry_run() {
            self.running.store(true, Ordering::SeqCst);
            info!(?ifaces, "capture dry-run started (no tshark)");
            // Emit a synthetic line so WS clients see activity in CI.
            let _ = self.tx.send(sample_ek_line());
            return Ok(CaptureStatus {
                running: true,
                interfaces: ifaces,
                bpf: req.bpf,
                pid: None,
            });
        }

        let mut cmd = Command::new("tshark");
        cmd.arg("-l")
            .arg("-n")
            .arg("-T")
            .arg("ek")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        for iface in &ifaces {
            cmd.arg("-i").arg(iface);
        }
        if let Some(bpf) = &req.bpf {
            cmd.arg("-f").arg(bpf);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| HostError::Command(format!("impossibile avviare tshark: {e}")))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| HostError::Command("tshark stdout assente".into()))?;

        let tx = self.tx.clone();
        let running = Arc::new(AtomicBool::new(true));
        let running_flag = Arc::clone(&running);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while running_flag.load(Ordering::SeqCst) {
                match reader.next_line().await {
                    Ok(Some(line)) => {
                        let line = line.trim().to_string();
                        if line.is_empty() {
                            continue;
                        }
                        let _ = tx.send(line);
                    }
                    Ok(None) => break,
                    Err(e) => {
                        warn!(error = %e, "tshark stdout read error");
                        break;
                    }
                }
            }
        });

        // Keep a handle so stop() can flip the flag — store via leak into child wait task.
        // We rely on killing the child; the reader exits on EOF.
        let _ = running;

        guard.child = Some(child);
        self.running.store(true, Ordering::SeqCst);
        info!(?ifaces, "tshark capture started");

        Ok(CaptureStatus {
            running: true,
            interfaces: ifaces,
            bpf: req.bpf,
            pid: guard.child.as_ref().and_then(|c| c.id()),
        })
    }

    pub async fn stop(&self) -> HostResult<CaptureStatus> {
        let mut guard = self.inner.lock().await;
        if let Some(mut child) = guard.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        self.running.store(false, Ordering::SeqCst);
        guard.interfaces.clear();
        let bpf = guard.bpf.take();
        info!("tshark capture stopped");
        Ok(CaptureStatus {
            running: false,
            interfaces: Vec::new(),
            bpf,
            pid: None,
        })
    }

    /// Inject an EK JSON line (tests / dry-run tooling).
    pub fn inject_line(&self, line: impl Into<String>) {
        let _ = self.tx.send(line.into());
    }
}

fn validate_iface(iface: &str) -> HostResult<()> {
    if iface.is_empty() || iface.len() > 64 {
        return Err(HostError::InvalidArgument("interfaccia non valida".into()));
    }
    if !iface
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
    {
        return Err(HostError::InvalidArgument(format!(
            "nome interfaccia non sicuro: {iface}"
        )));
    }
    Ok(())
}

fn validate_bpf(bpf: &str) -> HostResult<()> {
    if bpf.len() > 512 {
        return Err(HostError::InvalidArgument("filtro BPF troppo lungo".into()));
    }
    if bpf
        .chars()
        .any(|c| matches!(c, ';' | '|' | '`' | '\n' | '\r'))
    {
        return Err(HostError::InvalidArgument(
            "filtro BPF contiene metacaratteri non ammessi".into(),
        ));
    }
    Ok(())
}

fn sample_ek_line() -> String {
    serde_json::json!({
        "timestamp": "1000",
        "layers": {
            "frame": {
                "frame_frame_len": "42",
                "frame_frame_protocols": "eth:ethertype:arp"
            },
            "eth": {
                "eth_eth_src": "02:00:00:00:00:01",
                "eth_eth_dst": "02:00:00:00:00:02",
                "eth_eth_type": "0x0806"
            },
            "arp": {
                "arp_arp_src_hw_mac": "02:00:00:00:00:01",
                "arp_arp_dst_hw_mac": "02:00:00:00:00:02",
                "arp_arp_src_proto_ipv4": "192.168.10.1",
                "arp_arp_dst_proto_ipv4": "192.168.10.2"
            }
        }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dry_run_start_stop_and_subscribe() {
        crate::exec::set_dry_run(true);
        let mgr = CaptureManager::new();
        let mut rx = mgr.subscribe();
        let st = mgr
            .start(CaptureStartRequest {
                interfaces: vec!["vmbr_netlab".into()],
                bpf: Some("not port 22".into()),
            })
            .await
            .unwrap();
        assert!(st.running);
        let line = rx.recv().await.unwrap();
        assert!(line.contains("arp") || line.contains("layers"));
        let st = mgr.stop().await.unwrap();
        assert!(!st.running);
        crate::exec::set_dry_run(false);
    }

    #[test]
    fn rejects_bad_iface_and_bpf() {
        assert!(validate_iface("eth0;rm").is_err());
        assert!(validate_bpf("port 80; reboot").is_err());
        assert!(validate_iface("hwsim0").is_ok());
    }
}
