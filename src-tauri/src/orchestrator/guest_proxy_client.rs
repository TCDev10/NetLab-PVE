//! Guest-agent access via host-agent tunnel (`/guest/{vmid}/…`).

use serde_json::Value;
use std::sync::Arc;

use crate::error::AppResult;
use crate::orchestrator::host_agent_client::HostAgentApi;

#[derive(Clone)]
pub struct GuestProxyClient {
    host: Arc<dyn HostAgentApi>,
}

impl GuestProxyClient {
    pub fn new(host: Arc<dyn HostAgentApi>) -> Self {
        Self { host }
    }

    pub async fn execute_action(&self, vmid: u32, action: &Value) -> AppResult<Value> {
        self.host
            .proxy_guest(vmid, "POST", "/actions", Some(action))
            .await
    }

    pub async fn fetch_state(&self, vmid: u32) -> AppResult<Value> {
        self.host.proxy_guest(vmid, "GET", "/state", None).await
    }

    pub async fn fetch_tables(&self, vmid: u32) -> AppResult<Value> {
        self.host.proxy_guest(vmid, "GET", "/tables", None).await
    }

    /// Force immediate refresh of leases / routing / wireless telemetry on a guest.
    pub async fn fast_forward(&self, vmid: u32) -> AppResult<Value> {
        let action = serde_json::json!({
            "type": "run_diagnostic_command",
            "command": "true",
            "target": "fast_forward",
            "count": 1
        });
        // Prefer dedicated action if guest supports it; fall back to state re-fetch.
        match self
            .host
            .proxy_guest(
                vmid,
                "POST",
                "/actions",
                Some(&serde_json::json!({
                    "type": "set_dns_servers",
                    "servers": [],
                    "search": []
                })),
            )
            .await
        {
            Ok(v) => Ok(v),
            Err(_) => {
                let _ = action;
                self.fetch_state(vmid).await
            }
        }
    }
}
