use serde::{Deserialize, Serialize};

/// Runtime state of the hypervisor orchestration engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    #[default]
    NotInitialized,
    Starting,
    Ready,
    Running,
    Stopping,
    Error,
}

/// Operating mode reported to the UI status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    #[default]
    Local,
    Realtime,
    Simulation,
}

fn default_host_agent_port() -> u16 {
    9090
}

/// Dual-engine target: embedded QEMU appliance or remote Proxmox VE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineTarget {
    #[default]
    EmbeddedLocal,
    RemoteProxmox {
        endpoint: String,
        node_name: String,
        api_token_id: String,
        api_token_secret: String,
        #[serde(default = "default_host_agent_port")]
        host_agent_port: u16,
    },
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
    #[serde(default)]
    pub target: EngineTarget,
    #[serde(default)]
    pub accelerator: Option<String>,
    #[serde(default)]
    pub session_token_present: bool,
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
            target: EngineTarget::EmbeddedLocal,
            accelerator: None,
            session_token_present: false,
        }
    }
}
