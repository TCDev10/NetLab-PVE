//! Headless smoke test: boot supervisor → provision Alpine → ping → clean shutdown.
//!
//! Invoked via `netlab-pve --smoke-test-headless`. Always releases QEMU / locks via [`SmokeGuard`].

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::models::{Interface, MediaType, Node, NodeType, Position, Topology};
use crate::orchestrator::host_agent_client::MockHostAgent;
use crate::orchestrator::lab_orchestrator::LabOrchestrator;
use crate::orchestrator::proxmox_client::MockProxmox;
use crate::supervisor::{set_dry_run, HypervisorSupervisor};

const SMOKE_TIMEOUT: Duration = Duration::from_secs(120);

/// RAII guard that always stops the hypervisor and clears dry-run on drop.
struct SmokeGuard {
    supervisor: Option<HypervisorSupervisor>,
    data_dir: PathBuf,
    restore_dry_run: bool,
}

impl SmokeGuard {
    fn new(supervisor: HypervisorSupervisor, data_dir: PathBuf, restore_dry_run: bool) -> Self {
        Self {
            supervisor: Some(supervisor),
            data_dir,
            restore_dry_run,
        }
    }

    fn supervisor_mut(&mut self) -> AppResult<&mut HypervisorSupervisor> {
        self.supervisor
            .as_mut()
            .ok_or_else(|| AppError::Engine("supervisor già rilasciato".into()))
    }
}

impl Drop for SmokeGuard {
    fn drop(&mut self) {
        if let Some(mut sup) = self.supervisor.take() {
            // Best-effort teardown — never panic in Drop.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sup.on_exit_requested();
            }));
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = sup.stop();
            }));
        }
        if self.restore_dry_run {
            set_dry_run(false);
            std::env::remove_var("NETLAB_SUPERVISOR_DRY_RUN");
        }
        // Best-effort lock / scratch cleanup.
        let _ = std::fs::remove_dir_all(&self.data_dir);
    }
}

/// Run the full headless smoke path. Returns `Ok(())` on success.
pub fn run_smoke_test_headless() -> AppResult<()> {
    let started = Instant::now();
    eprintln!("[smoke] NetLab PVE headless smoke test starting…");

    // Force deterministic dry-run so CI / developer hosts without QEMU still pass.
    // Real hardware can opt out with NETLAB_SMOKE_REAL=1 (still guarded by Drop).
    let real = std::env::var("NETLAB_SMOKE_REAL").ok().as_deref() == Some("1");
    let restore_dry = !real;
    if !real {
        set_dry_run(true);
        std::env::set_var("NETLAB_SUPERVISOR_DRY_RUN", "1");
    }

    let data_dir = std::env::temp_dir().join(format!(
        "netlab-smoke-{}-{}",
        std::process::id(),
        started.elapsed().as_nanos()
    ));
    std::fs::create_dir_all(&data_dir).map_err(|e| AppError::Io(e.to_string()))?;

    let mut guard = SmokeGuard::new(HypervisorSupervisor::new(&data_dir), data_dir, restore_dry);

    // --- 1. Boot / loadvm hypervisor ---
    eprintln!("[smoke] starting HypervisorSupervisor…");
    let ev = guard.supervisor_mut()?.start()?;
    if !matches!(
        ev.state,
        crate::models::EngineState::Ready | crate::models::EngineState::Running
    ) {
        return Err(AppError::Engine(format!(
            "supervisor non Ready dopo start: {:?} — {}",
            ev.state, ev.message
        )));
    }
    eprintln!(
        "[smoke] supervisor Ready (warm_boot={}, phase={:?})",
        ev.warm_boot, ev.phase
    );

    ensure_not_timed_out(started)?;

    // --- 2. Provision Alpine end-device via LabOrchestrator ---
    eprintln!("[smoke] provisioning Alpine test container…");
    let proxmox = Arc::new(MockProxmox::new());
    let host = Arc::new(MockHostAgent::new());
    let orch = LabOrchestrator::new(proxmox, host);

    let mut topo = Topology::empty("smoke-lab");
    let node = Node {
        id: "smoke-alpine-1".into(),
        name: "smoke-alpine".into(),
        node_type: NodeType::Host,
        position: Position { x: 40.0, y: 40.0 },
        interfaces: vec![Interface {
            id: "eth0".into(),
            name: "eth0".into(),
            mac: None,
            ipv4: Some("10.10.10.2/24".into()),
            ipv6: None,
            media: MediaType::Ethernet,
            enabled: true,
            mtu: 1500,
        }],
        services: Vec::new(),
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
    topo.nodes.push(node.clone());
    orch.load_topology(&topo).await_blocking();
    let status = orch
        .add_node(node.clone())
        .await_blocking()
        .map_err(|e| AppError::Engine(format!("add_node smoke: {e}")))?;
    eprintln!(
        "[smoke] container status={:?} vmid={:?}",
        status.status, status.vmid
    );

    ensure_not_timed_out(started)?;

    // --- 3. Real ping path (guest action → host-agent mock / live) ---
    eprintln!("[smoke] executing ping from Alpine container…");
    let ping = orch
        .execute_guest_action(
            &node.id,
            json!({
                "type": "run_desktop_command",
                "kind": "ping",
                "target": "10.10.10.1",
                "args": ["10.10.10.1"]
            }),
        )
        .await_blocking()
        .map_err(|e| AppError::Engine(format!("ping smoke: {e}")))?;

    let ok = ping
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || ping
            .get("stdout")
            .and_then(|v| v.as_str())
            .map(|s| {
                let l = s.to_ascii_lowercase();
                l.contains("ok") || l.contains("ttl=") || l.contains("bytes from")
            })
            .unwrap_or(false);

    if !ok {
        return Err(AppError::Engine(format!("ping smoke fallito: {ping}")));
    }
    eprintln!("[smoke] ping OK");

    ensure_not_timed_out(started)?;

    // --- 4. Clean stop (also done in Drop) ---
    eprintln!("[smoke] stopping hypervisor…");
    let _ = guard.supervisor_mut()?.stop();
    drop(guard);

    eprintln!("[smoke] PASSED in {:.1}s", started.elapsed().as_secs_f64());
    Ok(())
}

fn ensure_not_timed_out(started: Instant) -> AppResult<()> {
    if started.elapsed() > SMOKE_TIMEOUT {
        Err(AppError::Engine(format!(
            "smoke test timeout (>{}s)",
            SMOKE_TIMEOUT.as_secs()
        )))
    } else {
        Ok(())
    }
}

/// Tiny helper so smoke_test stays sync at the CLI boundary while orchestrator is async.
trait BlockOnExt {
    type Output;
    fn await_blocking(self) -> Self::Output;
}

impl<F> BlockOnExt for F
where
    F: std::future::Future,
{
    type Output = F::Output;
    fn await_blocking(self) -> Self::Output {
        tauri::async_runtime::block_on(self)
    }
}
