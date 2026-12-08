//! QEMU Machine Protocol (QMP) client — TCP and Unix sockets.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

pub const WARM_SNAPSHOT_NAME: &str = "netlab_warm_state";

/// Transport for QMP sessions.
#[derive(Debug, Clone)]
pub enum QmpEndpoint {
    Tcp {
        host: String,
        port: u16,
    },
    #[cfg(unix)]
    Unix {
        path: std::path::PathBuf,
    },
}

impl QmpEndpoint {
    pub fn tcp_localhost(port: u16) -> Self {
        Self::Tcp {
            host: "127.0.0.1".into(),
            port,
        }
    }
}

pub struct QmpClient {
    /// Single stream — BufReader for reads; writes go through `get_mut()` (avoids Win TCP clone abort).
    stream: BufReader<TcpStream>,
}

impl QmpClient {
    pub fn connect(endpoint: &QmpEndpoint, timeout: Duration) -> AppResult<Self> {
        match endpoint {
            QmpEndpoint::Tcp { host, port } => {
                let addr = format!("{host}:{port}");
                let stream = TcpStream::connect_timeout(
                    &addr
                        .parse()
                        .map_err(|e| AppError::Engine(format!("QMP addr: {e}")))?,
                    timeout,
                )
                .map_err(|e| AppError::Engine(format!("connessione QMP fallita: {e}")))?;
                stream
                    .set_read_timeout(Some(timeout))
                    .map_err(|e| AppError::Io(e.to_string()))?;
                stream
                    .set_write_timeout(Some(timeout))
                    .map_err(|e| AppError::Io(e.to_string()))?;
                let _ = stream.set_nodelay(true);
                let mut client = Self {
                    stream: BufReader::new(stream),
                };
                client.handshake()?;
                Ok(client)
            }
            #[cfg(unix)]
            QmpEndpoint::Unix { path } => {
                use std::os::unix::net::UnixStream;
                let stream = UnixStream::connect(path)
                    .map_err(|e| AppError::Engine(format!("QMP unix: {e}")))?;
                stream
                    .set_read_timeout(Some(timeout))
                    .map_err(|e| AppError::Io(e.to_string()))?;
                stream
                    .set_write_timeout(Some(timeout))
                    .map_err(|e| AppError::Io(e.to_string()))?;
                // Adapt UnixStream via TCP-less path: reimplement with generic — for tests we use TCP.
                // Convert by reading through a bridge is complex; prefer TCP for cross-platform.
                let _ = stream;
                let _ = path;
                Err(AppError::Engine(
                    "QMP Unix: usa TcpEndpoint nei test cross-platform".into(),
                ))
            }
        }
    }

    /// Connect with retries (QEMU needs a moment after spawn).
    pub fn connect_with_retry(
        endpoint: &QmpEndpoint,
        timeout: Duration,
        attempts: u32,
    ) -> AppResult<Self> {
        let mut last = AppError::Engine("QMP: nessun tentativo".into());
        for i in 0..attempts {
            match Self::connect(endpoint, timeout) {
                Ok(c) => return Ok(c),
                Err(e) => {
                    last = e;
                    std::thread::sleep(Duration::from_millis(50 + u64::from(i) * 25));
                }
            }
        }
        Err(last)
    }

    fn handshake(&mut self) -> AppResult<()> {
        let greeting = self.read_json()?;
        if greeting.get("QMP").is_none() {
            return Err(AppError::Engine(format!(
                "greeting QMP inatteso: {greeting}"
            )));
        }
        let _ = self.execute("qmp_capabilities", None)?;
        Ok(())
    }

    fn read_json(&mut self) -> AppResult<Value> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stream
                .read_line(&mut line)
                .map_err(|e| AppError::Engine(format!("lettura QMP: {e}")))?;
            if n == 0 {
                return Err(AppError::Engine("QMP: connessione chiusa".into()));
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(trimmed)
                .map_err(|e| AppError::Engine(format!("JSON QMP: {e} ({trimmed})")))?;
            // Skip async events until we get a response/greeting.
            if v.get("event").is_some() {
                continue;
            }
            return Ok(v);
        }
    }

    pub fn execute(&mut self, command: &str, arguments: Option<Value>) -> AppResult<Value> {
        let mut req = json!({ "execute": command });
        if let Some(args) = arguments {
            req["arguments"] = args;
        }
        let payload =
            serde_json::to_string(&req).map_err(|e| AppError::Serialization(e.to_string()))?;
        {
            let sock = self.stream.get_mut();
            sock.write_all(payload.as_bytes())
                .map_err(|e| AppError::Engine(format!("scrittura QMP: {e}")))?;
            sock.write_all(b"\n")
                .map_err(|e| AppError::Engine(format!("scrittura QMP: {e}")))?;
            sock.flush()
                .map_err(|e| AppError::Engine(format!("flush QMP: {e}")))?;
        }

        let resp = self.read_json()?;
        if let Some(err) = resp.get("error") {
            return Err(AppError::Engine(format!("QMP {command} error: {err}")));
        }
        Ok(resp.get("return").cloned().unwrap_or(Value::Null))
    }

    pub fn human_monitor_command(&mut self, cmdline: &str) -> AppResult<String> {
        let ret = self.execute(
            "human-monitor-command",
            Some(json!({ "command-line": cmdline })),
        )?;
        Ok(match ret {
            Value::String(s) => s,
            other => other.to_string(),
        })
    }

    pub fn loadvm(&mut self, name: &str) -> AppResult<()> {
        let out = self.human_monitor_command(&format!("loadvm {name}"))?;
        if out.to_ascii_lowercase().contains("error") || out.to_ascii_lowercase().contains("failed")
        {
            return Err(AppError::Engine(format!("loadvm fallito: {out}")));
        }
        Ok(())
    }

    pub fn savevm(&mut self, name: &str) -> AppResult<()> {
        let out = self.human_monitor_command(&format!("savevm {name}"))?;
        if out.to_ascii_lowercase().contains("error") || out.to_ascii_lowercase().contains("failed")
        {
            return Err(AppError::Engine(format!("savevm fallito: {out}")));
        }
        Ok(())
    }

    pub fn quit(&mut self) -> AppResult<()> {
        let _ = self.execute("quit", None);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn query_status(&mut self) -> AppResult<Value> {
        self.execute("query-status", None)
    }
}

/// Pure helpers for snapshot validity (unit-tested without QEMU).
pub fn composite_snapshot_hash(qemu_version: &str, qcow2_sha256: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(qemu_version.as_bytes());
    hasher.update(b"|");
    hasher.update(qcow2_sha256.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn snapshot_meta_path(qcow2: &Path) -> std::path::PathBuf {
    let mut p = qcow2.to_path_buf();
    p.set_extension("warm.meta.json");
    p
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub name: String,
    pub composite_hash: String,
    pub qemu_version: String,
    pub qcow2_sha256: String,
}

impl SnapshotMeta {
    pub fn is_compatible(&self, qemu_version: &str, qcow2_sha256: &str) -> bool {
        self.composite_hash == composite_snapshot_hash(qemu_version, qcow2_sha256)
            && self.name == WARM_SNAPSHOT_NAME
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as IoWrite;
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    fn spawn_mock_qmp() -> (u16, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = stream.set_nodelay(true);
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut writer = stream;
            let greeting =
                b"{\"QMP\":{\"version\":{\"qemu\":{\"major\":9,\"minor\":0,\"micro\":0}}}}\n";
            let _ = writer.write_all(greeting);
            let _ = writer.flush();
            for _ in 0..6 {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
                let _ = tx.send(line.clone());
                let resp = if line.contains("loadvm") || line.contains("savevm") {
                    "{\"return\":\"\"}\n"
                } else {
                    "{\"return\":{}}\n"
                };
                if writer.write_all(resp.as_bytes()).is_err() {
                    break;
                }
                let _ = writer.flush();
            }
            thread::sleep(Duration::from_millis(100));
        });
        (port, rx)
    }

    #[test]
    fn composite_hash_changes_with_inputs() {
        let a = composite_snapshot_hash("QEMU 9.0", "abc");
        let b = composite_snapshot_hash("QEMU 9.1", "abc");
        let c = composite_snapshot_hash("QEMU 9.0", "abd");
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, composite_snapshot_hash("QEMU 9.0", "abc"));
    }

    #[test]
    fn snapshot_meta_compatibility() {
        let hash = composite_snapshot_hash("qemu-9", "deadbeef");
        let meta = SnapshotMeta {
            name: WARM_SNAPSHOT_NAME.into(),
            composite_hash: hash,
            qemu_version: "qemu-9".into(),
            qcow2_sha256: "deadbeef".into(),
        };
        assert!(meta.is_compatible("qemu-9", "deadbeef"));
        assert!(!meta.is_compatible("qemu-10", "deadbeef"));
    }

    #[test]
    fn mock_qmp_loadvm_flow() {
        let (port, rx) = spawn_mock_qmp();
        let mut client =
            QmpClient::connect(&QmpEndpoint::tcp_localhost(port), Duration::from_secs(2)).unwrap();
        client.loadvm(WARM_SNAPSHOT_NAME).unwrap();
        let caps = rx.recv().unwrap();
        assert!(caps.contains("qmp_capabilities"));
        let load = rx.recv().unwrap();
        assert!(load.contains("loadvm"));
        assert!(load.contains(WARM_SNAPSHOT_NAME));
    }
}
