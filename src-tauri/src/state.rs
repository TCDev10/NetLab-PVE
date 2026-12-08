use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::grading::session::ActivitySession;
use crate::models::{EngineMode, EngineState, EngineStatus, EngineTarget, Topology};
use crate::orchestrator::host_agent_client::{HostAgentConfig, MockHostAgent};
use crate::orchestrator::lab_orchestrator::LabOrchestrator;
use crate::orchestrator::proxmox_client::{MockProxmox, ProxmoxConfig};
use crate::orchestrator::pty_bridge::PtyBridge;
use crate::simulation::SimulationEngine;
use crate::supervisor::HypervisorSupervisor;

/// Shared application state managed by the Tauri runtime.
pub struct AppState {
    pub inner: Mutex<AppStateInner>,
    pub supervisor: Mutex<HypervisorSupervisor>,
    pub orchestrator: Arc<LabOrchestrator>,
    pub pty: Arc<PtyBridge>,
    pub simulation: Arc<SimulationEngine>,
    pub activity: Mutex<ActivitySession>,
}

impl Default for AppState {
    fn default() -> Self {
        let data_dir = default_data_dir();
        // Default to in-process mocks until engine start wires real endpoints.
        let proxmox = Arc::new(MockProxmox::new());
        let host = Arc::new(MockHostAgent::new());
        let orchestrator = Arc::new(LabOrchestrator::new(proxmox, host));
        let _ = (ProxmoxConfig::default(), HostAgentConfig::default());
        Self {
            inner: Mutex::new(AppStateInner::default()),
            supervisor: Mutex::new(HypervisorSupervisor::new(data_dir)),
            orchestrator,
            pty: Arc::new(PtyBridge::new()),
            simulation: Arc::new(SimulationEngine::new()),
            activity: Mutex::new(ActivitySession::default()),
        }
    }
}

fn default_data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("NETLAB_DATA_DIR") {
        return PathBuf::from(p);
    }
    dirs_fallback()
}

fn dirs_fallback() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("NetLabPVE");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("NetLabPVE");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("netlab-pve");
        }
    }
    std::env::temp_dir().join("netlab-pve")
}

#[derive(Debug, Default)]
pub struct AppStateInner {
    pub topology: Option<Topology>,
    pub project_path: Option<PathBuf>,
    pub engine_state: EngineState,
    pub engine_mode: EngineMode,
    pub engine_message: Option<String>,
    pub engine_target: EngineTarget,
}

impl AppStateInner {
    pub fn sync_from_supervisor(&mut self, ev: &crate::supervisor::EngineStateEvent) {
        self.engine_state = ev.state;
        self.engine_message = Some(ev.message.clone());
        self.engine_target = ev.target.clone();
    }

    pub fn status(&self) -> EngineStatus {
        match &self.topology {
            Some(topology) => EngineStatus {
                state: self.engine_state,
                node_count: topology.nodes.len(),
                link_count: topology.links.len(),
                mode: self.engine_mode,
                project_open: true,
                project_name: Some(topology.name.clone()),
                project_path: self.project_path.as_ref().map(|p| p.display().to_string()),
                message: self
                    .engine_message
                    .clone()
                    .or_else(|| Some("Motore non inizializzato — hypervisor non avviato".into())),
                target: self.engine_target.clone(),
                accelerator: None,
                session_token_present: false,
            },
            None => EngineStatus {
                state: self.engine_state,
                node_count: 0,
                link_count: 0,
                mode: self.engine_mode,
                project_open: false,
                project_name: None,
                project_path: None,
                message: self
                    .engine_message
                    .clone()
                    .or_else(|| Some("Nessun progetto aperto".into())),
                target: self.engine_target.clone(),
                accelerator: None,
                session_token_present: false,
            },
        }
    }
}
