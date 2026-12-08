//! Typed Proxmox VE API client (LXC lifecycle + console).

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct ProxmoxConfig {
    pub endpoint: String,
    pub node_name: String,
    pub api_token_id: String,
    pub api_token_secret: String,
    pub verify_tls: bool,
}

impl Default for ProxmoxConfig {
    fn default() -> Self {
        Self {
            endpoint: "https://127.0.0.1:8006".into(),
            node_name: "pve".into(),
            api_token_id: String::new(),
            api_token_secret: String::new(),
            verify_tls: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LxcCloneRequest {
    pub newid: u32,
    pub hostname: String,
    pub template_vmid: u32,
    pub full: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LxcConfigUpdate {
    pub cores: u32,
    pub memory_mb: u32,
    /// net0: name=eth0,bridge=vmbr0,firewall=0,...
    pub nets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleSession {
    pub port: u16,
    pub ticket: String,
    pub upid: Option<String>,
}

#[async_trait]
pub trait ProxmoxApi: Send + Sync {
    async fn clone_lxc(&self, req: &LxcCloneRequest) -> AppResult<()>;
    async fn configure_lxc(&self, vmid: u32, cfg: &LxcConfigUpdate) -> AppResult<()>;
    async fn start_lxc(&self, vmid: u32) -> AppResult<()>;
    async fn stop_lxc(&self, vmid: u32) -> AppResult<()>;
    async fn delete_lxc(&self, vmid: u32) -> AppResult<()>;
    async fn open_console(&self, vmid: u32) -> AppResult<ConsoleSession>;
    async fn wait_running(&self, vmid: u32) -> AppResult<()>;
}

/// HTTP Proxmox client using API tokens.
#[derive(Clone)]
pub struct ProxmoxClient {
    pub config: ProxmoxConfig,
    client: reqwest::Client,
}

impl ProxmoxClient {
    pub fn new(config: ProxmoxConfig) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(!config.verify_tls)
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;
        Ok(Self { config, client })
    }

    fn auth_header(&self) -> String {
        format!(
            "PVEAPIToken={}={}",
            self.config.api_token_id, self.config.api_token_secret
        )
    }

    fn url(&self, path: &str) -> String {
        format!(
            "{}/api2/json{}",
            self.config.endpoint.trim_end_matches('/'),
            path
        )
    }

    async fn post_form(&self, path: &str, form: &[(&str, String)]) -> AppResult<Value> {
        let resp = self
            .client
            .post(self.url(path))
            .header("Authorization", self.auth_header())
            .form(
                &form
                    .iter()
                    .map(|(k, v)| (*k, v.as_str()))
                    .collect::<Vec<_>>(),
            )
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("Proxmox POST {path}: {e}")))?;
        parse_pve_response(resp).await
    }

    async fn put_form(&self, path: &str, form: &[(&str, String)]) -> AppResult<Value> {
        let resp = self
            .client
            .put(self.url(path))
            .header("Authorization", self.auth_header())
            .form(
                &form
                    .iter()
                    .map(|(k, v)| (*k, v.as_str()))
                    .collect::<Vec<_>>(),
            )
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("Proxmox PUT {path}: {e}")))?;
        parse_pve_response(resp).await
    }

    async fn delete(&self, path: &str) -> AppResult<Value> {
        let resp = self
            .client
            .delete(self.url(path))
            .header("Authorization", self.auth_header())
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("Proxmox DELETE {path}: {e}")))?;
        parse_pve_response(resp).await
    }

    async fn get(&self, path: &str) -> AppResult<Value> {
        let resp = self
            .client
            .get(self.url(path))
            .header("Authorization", self.auth_header())
            .send()
            .await
            .map_err(|e| AppError::Orchestrator(format!("Proxmox GET {path}: {e}")))?;
        parse_pve_response(resp).await
    }
}

async fn parse_pve_response(resp: reqwest::Response) -> AppResult<Value> {
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| AppError::Orchestrator(e.to_string()))?;
    if !status.is_success() {
        return Err(AppError::Orchestrator(format!(
            "Proxmox HTTP {status}: {text}"
        )));
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| AppError::Orchestrator(format!("JSON PVE: {e}")))
}

#[async_trait]
impl ProxmoxApi for ProxmoxClient {
    async fn clone_lxc(&self, req: &LxcCloneRequest) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{}/clone", req.template_vmid);
        let mut form = vec![
            ("newid", req.newid.to_string()),
            ("hostname", req.hostname.clone()),
            ("target", node.clone()),
        ];
        if !req.full {
            form.push(("full", "0".into()));
        }
        let _ = self.post_form(&path, &form).await?;
        Ok(())
    }

    async fn configure_lxc(&self, vmid: u32, cfg: &LxcConfigUpdate) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}/config");
        let mut map: Vec<(String, String)> = vec![
            ("cores".into(), cfg.cores.to_string()),
            ("memory".into(), cfg.memory_mb.to_string()),
        ];
        for (i, net) in cfg.nets.iter().enumerate() {
            map.push((format!("net{i}"), net.clone()));
        }
        let form_ref: Vec<(&str, String)> =
            map.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let _ = self.put_form(&path, &form_ref).await?;
        Ok(())
    }

    async fn start_lxc(&self, vmid: u32) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}/status/start");
        let _ = self.post_form(&path, &[]).await?;
        Ok(())
    }

    async fn stop_lxc(&self, vmid: u32) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}/status/stop");
        let _ = self.post_form(&path, &[]).await?;
        Ok(())
    }

    async fn delete_lxc(&self, vmid: u32) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}");
        let _ = self.delete(&path).await?;
        Ok(())
    }

    async fn open_console(&self, vmid: u32) -> AppResult<ConsoleSession> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}/termproxy");
        let v = self.post_form(&path, &[]).await?;
        let data = v.get("data").cloned().unwrap_or(v);
        Ok(ConsoleSession {
            port: data.get("port").and_then(|p| p.as_u64()).unwrap_or(0) as u16,
            ticket: data
                .get("ticket")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string(),
            upid: data
                .get("upid")
                .and_then(|u| u.as_str())
                .map(|s| s.to_string()),
        })
    }

    async fn wait_running(&self, vmid: u32) -> AppResult<()> {
        let node = &self.config.node_name;
        let path = format!("/nodes/{node}/lxc/{vmid}/status/current");
        for _ in 0..40 {
            let v = self.get(&path).await?;
            let status = v
                .pointer("/data/status")
                .or_else(|| v.get("status"))
                .and_then(|s| s.as_str())
                .unwrap_or("");
            if status == "running" {
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        Err(AppError::Orchestrator(format!(
            "timeout attesa running vmid={vmid}"
        )))
    }
}

/// In-memory mock used by integration tests / dry-run.
#[derive(Default)]
pub struct MockProxmox {
    pub cloned: std::sync::Mutex<Vec<u32>>,
    pub started: std::sync::Mutex<Vec<u32>>,
    pub deleted: std::sync::Mutex<Vec<u32>>,
    pub configured: std::sync::Mutex<Vec<u32>>,
    pub fail_clone_vmid: std::sync::Mutex<Option<u32>>,
    pub concurrent: std::sync::atomic::AtomicUsize,
    pub max_concurrent: std::sync::atomic::AtomicUsize,
    pub clone_delay_ms: std::sync::atomic::AtomicU64,
}

impl MockProxmox {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ProxmoxApi for MockProxmox {
    async fn clone_lxc(&self, req: &LxcCloneRequest) -> AppResult<()> {
        let cur = self
            .concurrent
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let max = self
            .max_concurrent
            .load(std::sync::atomic::Ordering::SeqCst);
        if cur > max {
            self.max_concurrent
                .store(cur, std::sync::atomic::Ordering::SeqCst);
        }
        let delay = self
            .clone_delay_ms
            .load(std::sync::atomic::Ordering::SeqCst);
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        self.concurrent
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);

        if self.fail_clone_vmid.lock().ok().and_then(|g| *g) == Some(req.newid) {
            return Err(AppError::Orchestrator("mock clone fail".into()));
        }
        self.cloned.lock().unwrap().push(req.newid);
        Ok(())
    }

    async fn configure_lxc(&self, vmid: u32, _cfg: &LxcConfigUpdate) -> AppResult<()> {
        self.configured.lock().unwrap().push(vmid);
        Ok(())
    }

    async fn start_lxc(&self, vmid: u32) -> AppResult<()> {
        let cur = self
            .concurrent
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let max = self
            .max_concurrent
            .load(std::sync::atomic::Ordering::SeqCst);
        if cur > max {
            self.max_concurrent
                .store(cur, std::sync::atomic::Ordering::SeqCst);
        }
        let delay = self
            .clone_delay_ms
            .load(std::sync::atomic::Ordering::SeqCst);
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay / 2)).await;
        }
        self.concurrent
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        self.started.lock().unwrap().push(vmid);
        Ok(())
    }

    async fn stop_lxc(&self, vmid: u32) -> AppResult<()> {
        self.started.lock().unwrap().retain(|v| *v != vmid);
        Ok(())
    }

    async fn delete_lxc(&self, vmid: u32) -> AppResult<()> {
        self.deleted.lock().unwrap().push(vmid);
        self.cloned.lock().unwrap().retain(|v| *v != vmid);
        self.started.lock().unwrap().retain(|v| *v != vmid);
        Ok(())
    }

    async fn open_console(&self, vmid: u32) -> AppResult<ConsoleSession> {
        Ok(ConsoleSession {
            port: 5900 + (vmid as u16 % 100),
            ticket: format!("mock-ticket-{vmid}"),
            upid: Some(format!("UPID:mock:{vmid}")),
        })
    }

    async fn wait_running(&self, _vmid: u32) -> AppResult<()> {
        Ok(())
    }
}

/// Resolve template VMID from name (lab convention).
pub fn template_vmid_for(name: &str) -> u32 {
    match name {
        "netlab-frr-router-switch" => 9001,
        "netlab-openwrt-wifi7-ap" => 9002,
        "netlab-alpine-end-device" => 9003,
        _ => 9003,
    }
}

pub fn default_net_config(iface: &str) -> String {
    format!("name={iface},bridge=vmbr0,firewall=0")
}

#[allow(dead_code)]
pub fn json_ok(data: Value) -> Value {
    json!({ "data": data })
}
