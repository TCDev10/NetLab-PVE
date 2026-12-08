//! Proxy HTTP fetches into a guest container network namespace via guest-agent.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::orchestrator::lab_orchestrator::LabOrchestrator;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerHttpFetchRequest {
    pub node_id: String,
    pub url: String,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default)]
    pub prefer_http3: bool,
}

fn default_method() -> String {
    "GET".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerHttpFetchResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub final_url: String,
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_version: Option<String>,
    pub used_http3: bool,
}

impl LabOrchestrator {
    /// Fetch a URL from inside the target container's network namespace.
    pub async fn container_http_fetch(
        &self,
        req: ContainerHttpFetchRequest,
    ) -> AppResult<ContainerHttpFetchResponse> {
        let vmid = self.require_vmid(&req.node_id).await?;

        // Prefer dedicated /http/fetch endpoint; fall back to GuestAction.
        let payload = json!({
            "url": req.url,
            "method": req.method,
            "headers": req.headers,
            "body": req.body,
            "preferHttp3": req.prefer_http3,
        });

        let value = match self
            .host
            .proxy_guest(vmid, "POST", "/http/fetch", Some(&payload))
            .await
        {
            Ok(v) => v,
            Err(_) => {
                let action = json!({
                    "type": "http_fetch",
                    "url": req.url,
                    "method": req.method,
                    "headers": req.headers,
                    "body": req.body,
                    "preferHttp3": req.prefer_http3,
                });
                let result = self.guest.execute_action(vmid, &action).await?;
                parse_action_stdout_as_fetch(&result)?
            }
        };

        serde_json::from_value(value)
            .map_err(|e| AppError::Orchestrator(format!("risposta http_fetch non valida: {e}")))
    }
}

fn parse_action_stdout_as_fetch(result: &Value) -> AppResult<Value> {
    if let Some(stdout) = result.get("stdout").and_then(|s| s.as_str()) {
        if let Ok(v) = serde_json::from_str::<Value>(stdout) {
            return Ok(v);
        }
    }
    // Already a fetch response object?
    if result.get("status").is_some() && result.get("body").is_some() {
        return Ok(result.clone());
    }
    Err(AppError::Orchestrator(
        "guest-agent non ha restituito HttpFetchResponse".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stdout_json() {
        let result = json!({
            "success": true,
            "stdout": "{\"status\":200,\"headers\":{},\"body\":\"<html/>\",\"finalUrl\":\"http://x\",\"protocol\":\"HTTP/1.1\",\"usedHttp3\":false}"
        });
        let v = parse_action_stdout_as_fetch(&result).unwrap();
        assert_eq!(v["status"], 200);
    }
}
