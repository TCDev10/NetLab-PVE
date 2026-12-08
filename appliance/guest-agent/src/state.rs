use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::live_state::{collect_live_state, LiveGuestState};
use crate::wifi_80211::{
    collect_all_radios, AccessPointConfig, RealWifiHost, WifiHost, WirelessConnectRequest,
};

/// Metadata that may be retained across requests (not a substitute for GET /state).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestAgentMeta {
    pub node_id: String,
    pub role: String,
    pub runtime_dir: String,
    pub socket_path: String,
    pub wireless_interfaces: Vec<String>,
    pub last_ap_config: Option<AccessPointConfig>,
    pub last_sta_config: Option<WirelessConnectRequest>,
}

pub struct AppState {
    pub inner: RwLock<GuestAgentMeta>,
    pub host: Arc<dyn WifiHost>,
}

impl AppState {
    pub fn new(node_id: String, role: String, runtime_dir: PathBuf, socket_path: PathBuf) -> Self {
        Self {
            inner: RwLock::new(GuestAgentMeta {
                node_id,
                role,
                runtime_dir: runtime_dir.display().to_string(),
                socket_path: socket_path.display().to_string(),
                wireless_interfaces: vec!["wlan0".into()],
                last_ap_config: None,
                last_sta_config: None,
            }),
            host: Arc::new(RealWifiHost),
        }
    }

    /// Always reads addresses/routes/DNS/nft/radio from the kernel — never a cache.
    pub async fn live_state(&self) -> crate::error::AgentResult<LiveGuestState> {
        let (node_id, role, ifaces) = {
            let guard = self.inner.read().await;
            (
                guard.node_id.clone(),
                guard.role.clone(),
                guard.wireless_interfaces.clone(),
            )
        };
        let radios = collect_all_radios(Arc::clone(&self.host), &ifaces);
        collect_live_state(&node_id, &role, radios)
    }

    pub async fn action_context(&self) -> ActionContext {
        let runtime_dir = {
            let guard = self.inner.read().await;
            PathBuf::from(&guard.runtime_dir)
        };
        ActionContext {
            host: Arc::clone(&self.host),
            runtime_dir,
        }
    }

    pub async fn track_iface(&self, iface: &str) {
        let mut guard = self.inner.write().await;
        let mut set: HashSet<String> = guard.wireless_interfaces.iter().cloned().collect();
        set.insert(iface.to_string());
        guard.wireless_interfaces = set.into_iter().collect();
        guard.wireless_interfaces.sort();
    }
}

/// Synchronous context for GuestAction dispatch (Wi-Fi needs host + runtime dir).
#[derive(Clone)]
pub struct ActionContext {
    pub host: Arc<dyn WifiHost>,
    pub runtime_dir: PathBuf,
}

impl ActionContext {
    pub fn default_sync() -> Self {
        Self {
            host: Arc::new(RealWifiHost),
            runtime_dir: PathBuf::from("/run/netlab"),
        }
    }
}
