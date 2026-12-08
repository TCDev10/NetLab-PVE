use std::path::PathBuf;
use std::sync::Mutex;

use crate::models::{EngineMode, EngineState, EngineStatus, Topology};

/// Shared application state managed by the Tauri runtime.
#[derive(Debug, Default)]
pub struct AppState {
    pub inner: Mutex<AppStateInner>,
}

#[derive(Debug, Default)]
pub struct AppStateInner {
    pub topology: Option<Topology>,
    pub project_path: Option<PathBuf>,
    pub engine_state: EngineState,
    pub engine_mode: EngineMode,
    pub engine_message: Option<String>,
}

impl AppStateInner {
    pub fn status(&self) -> EngineStatus {
        match &self.topology {
            Some(topology) => EngineStatus {
                state: self.engine_state,
                node_count: topology.nodes.len(),
                link_count: topology.links.len(),
                mode: self.engine_mode,
                project_open: true,
                project_name: Some(topology.name.clone()),
                project_path: self
                    .project_path
                    .as_ref()
                    .map(|p| p.display().to_string()),
                message: self.engine_message.clone().or_else(|| {
                    Some("Motore non inizializzato — hypervisor non avviato".into())
                }),
            },
            None => EngineStatus {
                state: EngineState::NotInitialized,
                node_count: 0,
                link_count: 0,
                mode: self.engine_mode,
                project_open: false,
                project_name: None,
                project_path: None,
                message: Some("Nessun progetto aperto".into()),
            },
        }
    }
}
