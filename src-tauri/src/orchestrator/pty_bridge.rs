//! Interactive PTY bridge: LXC shell ↔ Tauri Channel → xterm.js.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tauri::ipc::{Channel, InvokeResponseBody};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::NodeType;
use crate::orchestrator::runtime::{NodeRuntimeStatus, RuntimeTopology};

pub const TERMINAL_CLOSED_EVENT: &str = "terminal://session-closed";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSessionInfo {
    pub session_id: String,
    pub node_id: String,
    pub shell: String,
    pub mock: bool,
}

struct LiveSession {
    node_id: String,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    closed: Arc<AtomicBool>,
}

/// Manages interactive PTY sessions for lab nodes.
pub struct PtyBridge {
    sessions: Mutex<HashMap<String, LiveSession>>,
    /// node_id → session_ids (a node may have multiple tabs).
    by_node: Mutex<HashMap<String, Vec<String>>>,
}

impl Default for PtyBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PtyBridge {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            by_node: Mutex::new(HashMap::new()),
        }
    }

    /// Open a PTY attached to the node's LXC (or a local mock shell).
    pub fn open(
        &self,
        runtime: &RuntimeTopology,
        node_id: &str,
        cols: u16,
        rows: u16,
        on_output: Channel<InvokeResponseBody>,
    ) -> AppResult<TerminalSessionInfo> {
        let rt_node = runtime.nodes.get(node_id).ok_or_else(|| {
            AppError::Message(format!("Nodo '{node_id}' non presente nel runtime"))
        })?;

        match rt_node.status {
            NodeRuntimeStatus::Ready | NodeRuntimeStatus::Booting => {}
            NodeRuntimeStatus::Stopped => {
                return Err(AppError::Message(
                    "Dispositivo spento: accendi il dispositivo per aprire la CLI".into(),
                ));
            }
            NodeRuntimeStatus::Creating => {
                return Err(AppError::Message(
                    "Dispositivo in creazione — attendi lo stato Ready".into(),
                ));
            }
            NodeRuntimeStatus::Error => {
                return Err(AppError::Message(format!(
                    "Dispositivo in errore: {}",
                    rt_node.message
                )));
            }
        }

        let shell = shell_for_node(&rt_node.node.node_type, &rt_node.template);
        let cols = cols.max(20);
        let rows = rows.max(5);

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Orchestrator(format!("openpty: {e}")))?;

        let (cmd, mock) = build_attach_command(rt_node.vmid, shell, &rt_node.node.name);

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::Orchestrator(format!("spawn PTY: {e}")))?;

        let mut killer = child.clone_killer();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| AppError::Orchestrator(format!("clone reader: {e}")))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| AppError::Orchestrator(format!("take writer: {e}")))?;

        let session_id = Uuid::new_v4().to_string();
        let closed = Arc::new(AtomicBool::new(false));
        let closed_flag = Arc::clone(&closed);
        let out_ch = on_output.clone();
        let sid_for_thread = session_id.clone();

        // Reader thread → Channel (low-latency binary chunks).
        thread::Builder::new()
            .name(format!("pty-read-{sid_for_thread}"))
            .spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    if closed_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if out_ch
                                .send(InvokeResponseBody::Raw(buf[..n].to_vec()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(_) => {
                            // brief retry on transient EAGAIN-style errors
                            thread::sleep(Duration::from_millis(5));
                            if closed_flag.load(Ordering::SeqCst) {
                                break;
                            }
                        }
                    }
                }
                closed_flag.store(true, Ordering::SeqCst);
                let _ = killer.kill();
            })
            .map_err(|e| AppError::Orchestrator(format!("spawn reader: {e}")))?;

        // Banner for mock sessions so the UI shows context.
        if mock {
            let banner = format!(
                "\r\n\x1b[33m[NetLab]\x1b[0m Mock PTY — {name} ({shell})\r\n\
                 LXC attach non disponibile su questo host. Shell locale.\r\n\r\n",
                name = rt_node.node.name,
                shell = shell,
            );
            let _ = on_output.send(InvokeResponseBody::Raw(banner.into_bytes()));
        }

        let live = LiveSession {
            node_id: node_id.to_string(),
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            killer: Mutex::new(child.clone_killer()),
            closed: Arc::clone(&closed),
        };

        {
            let mut sessions = self.sessions.lock();
            sessions.insert(session_id.clone(), live);
        }
        {
            let mut by_node = self.by_node.lock();
            by_node
                .entry(node_id.to_string())
                .or_default()
                .push(session_id.clone());
        }

        Ok(TerminalSessionInfo {
            session_id,
            node_id: node_id.to_string(),
            shell: shell.to_string(),
            mock,
        })
    }

    pub fn write(&self, session_id: &str, data: &str) -> AppResult<()> {
        let sessions = self.sessions.lock();
        let session = sessions.get(session_id).ok_or_else(|| {
            AppError::Message(format!("Sessione terminale '{session_id}' non trovata"))
        })?;
        if session.closed.load(Ordering::SeqCst) {
            return Err(AppError::Message("Sessione terminale chiusa".into()));
        }
        let mut writer = session.writer.lock();
        writer
            .write_all(data.as_bytes())
            .map_err(|e| AppError::Io(format!("write PTY: {e}")))?;
        writer
            .flush()
            .map_err(|e| AppError::Io(format!("flush PTY: {e}")))?;
        Ok(())
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let sessions = self.sessions.lock();
        let session = sessions.get(session_id).ok_or_else(|| {
            AppError::Message(format!("Sessione terminale '{session_id}' non trovata"))
        })?;
        if session.closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        let master = session.master.lock();
        master
            .resize(PtySize {
                rows: rows.max(5),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Orchestrator(format!("TIOCSWINSZ: {e}")))?;
        Ok(())
    }

    pub fn close(&self, session_id: &str) -> AppResult<()> {
        let session = {
            let mut sessions = self.sessions.lock();
            sessions.remove(session_id)
        };
        if let Some(session) = session {
            session.closed.store(true, Ordering::SeqCst);
            if let Some(mut killer) = session.killer.try_lock() {
                let _ = killer.kill();
            }
            let mut by_node = self.by_node.lock();
            if let Some(list) = by_node.get_mut(&session.node_id) {
                list.retain(|id| id != session_id);
                if list.is_empty() {
                    by_node.remove(&session.node_id);
                }
            }
        }
        Ok(())
    }

    /// Close every PTY attached to a node (power-off / remove).
    pub fn close_for_node(&self, node_id: &str) {
        let ids: Vec<String> = {
            let by_node = self.by_node.lock();
            by_node.get(node_id).cloned().unwrap_or_default()
        };
        for id in ids {
            let _ = self.close(&id);
        }
    }

    pub fn close_all(&self) {
        let ids: Vec<String> = self.sessions.lock().keys().cloned().collect();
        for id in ids {
            let _ = self.close(&id);
        }
    }
}

fn shell_for_node(node_type: &NodeType, template: &str) -> &'static str {
    match node_type {
        NodeType::Router | NodeType::Switch | NodeType::Firewall => "vtysh",
        _ if template.contains("frr") => "vtysh",
        _ if template.contains("openwrt") => "ash",
        _ => "bash",
    }
}

fn build_attach_command(vmid: Option<u32>, shell: &str, node_name: &str) -> (CommandBuilder, bool) {
    let force_mock = std::env::var("NETLAB_PTY_MOCK")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if !force_mock {
        if let Some(vmid) = vmid {
            if which_exists("pct") {
                let mut cmd = CommandBuilder::new("pct");
                cmd.arg("enter");
                cmd.arg(vmid.to_string());
                // pct enter drops into root shell; for FRR we chain vtysh via login script when available.
                if shell == "vtysh" {
                    // Prefer direct vtysh when attaching via lxc-attach if present.
                    if which_exists("lxc-attach") {
                        let mut attach = CommandBuilder::new("lxc-attach");
                        attach.arg("-n");
                        attach.arg(vmid.to_string());
                        attach.arg("--");
                        attach.arg("/usr/bin/vtysh");
                        return (attach, false);
                    }
                }
                return (cmd, false);
            }
            if which_exists("lxc-attach") {
                let mut cmd = CommandBuilder::new("lxc-attach");
                cmd.arg("-n");
                cmd.arg(vmid.to_string());
                cmd.arg("--");
                if shell == "vtysh" {
                    cmd.arg("/usr/bin/vtysh");
                } else if shell == "ash" {
                    cmd.arg("/bin/ash");
                    cmd.arg("-l");
                } else {
                    cmd.arg("/bin/bash");
                    cmd.arg("-l");
                }
                return (cmd, false);
            }
        }
    }

    // Local mock shell for Windows / CI / dry-run without Proxmox.
    (mock_shell_command(shell, node_name), true)
}

fn mock_shell_command(shell: &str, node_name: &str) -> CommandBuilder {
    #[cfg(windows)]
    {
        let _ = shell;
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.arg("/K");
        cmd.arg(format!("title NetLab-{node_name} && echo [mock] Ready."));
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = CommandBuilder::new("/bin/bash");
        cmd.arg("-l");
        let prompt = if shell == "vtysh" {
            format!("{node_name}# ")
        } else {
            format!("{node_name}$ ")
        };
        cmd.env("PS1", prompt);
        cmd
    }
}

fn which_exists(bin: &str) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("where")
            .arg(bin)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("which")
            .arg(bin)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Node, NodeType, Position};
    use crate::orchestrator::runtime::{NodeRuntimeStatus, RuntimeNode, RuntimeTopology};

    fn ready_router(id: &str) -> RuntimeTopology {
        let mut rt = RuntimeTopology::new();
        let node = Node {
            id: id.into(),
            name: "R1".into(),
            node_type: NodeType::Router,
            position: Position { x: 0.0, y: 0.0 },
            interfaces: vec![],
            services: vec![],
            wireless: None,
            physical: None,
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        };
        rt.nodes.insert(
            id.into(),
            RuntimeNode {
                node,
                vmid: Some(101),
                status: NodeRuntimeStatus::Ready,
                message: "ok".into(),
                has_radio: false,
                template: "frr-router".into(),
            },
        );
        rt
    }

    #[test]
    fn shell_selection() {
        assert_eq!(shell_for_node(&NodeType::Router, "frr"), "vtysh");
        assert_eq!(shell_for_node(&NodeType::Host, "alpine"), "bash");
        assert_eq!(shell_for_node(&NodeType::Server, "openwrt"), "ash");
    }

    #[test]
    fn open_mock_session_and_close() {
        std::env::set_var("NETLAB_PTY_MOCK", "1");
        let bridge = PtyBridge::new();
        let rt = ready_router("n1");
        let channel = Channel::new(|_| Ok(()));
        let info = bridge.open(&rt, "n1", 80, 24, channel).expect("open");
        assert_eq!(info.shell, "vtysh");
        assert!(info.mock);
        bridge
            .write(&info.session_id, "echo hi\r\n")
            .expect("write");
        bridge.resize(&info.session_id, 120, 40).expect("resize");
        bridge.close(&info.session_id).expect("close");
        std::env::remove_var("NETLAB_PTY_MOCK");
    }
}
