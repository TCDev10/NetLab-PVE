use serde::{Deserialize, Serialize};

/// Runtime state of the hypervisor orchestration engine.
/// Prompt 1 never starts QEMU; the honest initial value is `NotInitialized`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    NotInitialized,
    Starting,
    Ready,
    Running,
    Stopping,
    Error,
}

impl Default for EngineState {
    fn default() -> Self {
        Self::NotInitialized
    }
}

/// Operating mode reported to the UI status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    Local,
    Realtime,
    Simulation,
}

impl Default for EngineMode {
    fn default() -> Self {
        Self::Local
    }
}

/// Snapshot returned by `get_engine_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    pub node_count: usize,
    pub link_count: usize,
    pub mode: EngineMode,
    pub project_open: bool,
    pub project_name: Option<String>,
    pub project_path: Option<String>,
    pub message: Option<String>,
}

impl EngineStatus {
    pub fn not_initialized() -> Self {
        Self {
            state: EngineState::NotInitialized,
            node_count: 0,
            link_count: 0,
            mode: EngineMode::Local,
            project_open: false,
            project_name: None,
            project_path: None,
            message: Some("Motore non inizializzato".to_string()),
        }
    }
}
