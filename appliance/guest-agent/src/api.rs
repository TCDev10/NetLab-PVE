use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::actions::{dispatch_action, GuestAction, GuestActionResult};
use crate::error::AgentError;
use crate::frr_vtysh::{collect_forwarding_tables, ForwardingTables};
use crate::http_fetch::{http_fetch, HttpFetchRequest, HttpFetchResponse};
use crate::live_state::LiveGuestState;
use crate::mqtt_worker::{
    recent_telemetry, start_mqtt_worker, stop_mqtt_worker, MqttSubscribeRequest,
};
use crate::services_manager::{
    configure_service, delete_web_file, export_wg_client, get_status, issue_certificate,
    list_statuses, list_web_files, mqtt_publish, mqtt_recent_messages, read_web_file,
    start_service, stop_service, syslog_tail, write_web_file, CaIssueRequest, MqttPublishRequest,
    ServiceConfig, ServiceKind, ServiceStatus, WebFileEntry,
};
use crate::state::AppState;
use crate::wifi_80211::{
    configure_access_point, connect_wireless, disconnect_wireless, scan_wireless_networks,
    AccessPointConfig, ConfigureAccessPointResult, ConnectWirelessResult, ScanNetwork,
    WirelessConnectRequest,
};

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/state", get(get_state))
        .route("/tables", get(get_tables))
        .route("/actions", post(apply_action))
        .route("/http/fetch", post(http_fetch_ep))
        .route("/wireless/ap", post(configure_ap))
        .route("/wireless/scan/{iface}", get(scan))
        .route("/wireless/connect", post(connect))
        .route("/wireless/disconnect/{iface}", post(disconnect))
        .route("/services", get(services_list))
        .route("/services/{name}/status", get(service_status))
        .route("/services/{name}/start", post(service_start))
        .route("/services/{name}/stop", post(service_stop))
        .route("/services/configure", post(service_configure))
        .route("/services/ca/issue", post(ca_issue))
        .route("/services/mqtt/publish", post(mqtt_pub))
        .route("/services/mqtt/messages", get(mqtt_msgs))
        .route("/iot/subscribe", post(iot_subscribe))
        .route("/iot/unsubscribe", post(iot_unsubscribe))
        .route("/iot/telemetry", get(iot_telemetry))
        .route("/services/syslog/tail", get(syslog_tail_ep))
        .route("/services/wireguard/client/{peer}", get(wg_client))
        .route("/services/http/files", get(http_list_root))
        .route("/services/http/files/{*path}", get(http_list_or_read))
        .route("/services/http/files/{*path}", put(http_write))
        .route("/services/http/files/{*path}", delete(http_delete))
        .with_state(state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    status: &'static str,
    agent: &'static str,
    transport: &'static str,
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Health> {
    let _ = state;
    Json(Health {
        status: "ok",
        agent: "netlab-guest-agent",
        transport: "unix_domain_socket",
    })
}

/// Live kernel state — re-queried on every request (no cache).
async fn get_state(State(state): State<Arc<AppState>>) -> Result<Json<LiveGuestState>, ApiError> {
    Ok(Json(state.live_state().await?))
}

/// Live ARP / MAC / routing / NAT / OSPF / BGP tables (no cache).
async fn get_tables(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<ForwardingTables>, ApiError> {
    Ok(Json(collect_forwarding_tables()?))
}

async fn http_fetch_ep(
    State(_state): State<Arc<AppState>>,
    Json(req): Json<HttpFetchRequest>,
) -> Result<Json<HttpFetchResponse>, ApiError> {
    let (_result, resp) = http_fetch(&req)?;
    Ok(Json(resp))
}

async fn apply_action(
    State(state): State<Arc<AppState>>,
    Json(action): Json<GuestAction>,
) -> Result<Json<GuestActionResult>, ApiError> {
    // Track wireless ifaces referenced by Wi-Fi actions for GET /state telemetry.
    match &action {
        GuestAction::ConfigureAccessPoint { config } => {
            state.track_iface(&config.interface).await;
            for link in &config.mlo_links {
                if let Some(iface) = &link.interface {
                    state.track_iface(iface).await;
                }
            }
        }
        GuestAction::ScanWirelessNetworks { interface }
        | GuestAction::DisconnectWireless { interface } => {
            state.track_iface(interface).await;
        }
        GuestAction::ConnectWireless { request } => {
            state.track_iface(&request.interface).await;
        }
        _ => {}
    }
    let ctx = state.action_context().await;
    Ok(Json(dispatch_action(action, &ctx)?))
}

async fn configure_ap(
    State(state): State<Arc<AppState>>,
    Json(config): Json<AccessPointConfig>,
) -> Result<Json<ConfigureAccessPointResult>, ApiError> {
    state.track_iface(&config.interface).await;
    for link in &config.mlo_links {
        if let Some(iface) = &link.interface {
            state.track_iface(iface).await;
        }
    }

    let runtime_dir = {
        let guard = state.inner.read().await;
        PathBuf::from(&guard.runtime_dir)
    };

    let result = configure_access_point(Arc::clone(&state.host), &config, &runtime_dir)?;
    {
        let mut guard = state.inner.write().await;
        guard.last_ap_config.replace(config);
    }
    Ok(Json(result))
}

async fn scan(
    State(state): State<Arc<AppState>>,
    Path(iface): Path<String>,
) -> Result<Json<Vec<ScanNetwork>>, ApiError> {
    state.track_iface(&iface).await;
    let nets = scan_wireless_networks(Arc::clone(&state.host), &iface)?;
    Ok(Json(nets))
}

async fn connect(
    State(state): State<Arc<AppState>>,
    Json(req): Json<WirelessConnectRequest>,
) -> Result<Json<ConnectWirelessResult>, ApiError> {
    state.track_iface(&req.interface).await;
    let runtime_dir = {
        let guard = state.inner.read().await;
        PathBuf::from(&guard.runtime_dir)
    };
    let result = connect_wireless(Arc::clone(&state.host), &req, &runtime_dir)?;
    {
        let mut guard = state.inner.write().await;
        guard.last_sta_config.replace(req);
    }
    Ok(Json(result))
}

async fn disconnect(
    State(state): State<Arc<AppState>>,
    Path(iface): Path<String>,
) -> Result<StatusCode, ApiError> {
    disconnect_wireless(Arc::clone(&state.host), &iface)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn services_list(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<Vec<ServiceStatus>>, ApiError> {
    Ok(Json(list_statuses()?))
}

async fn service_status(
    State(_state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<ServiceStatus>, ApiError> {
    let kind = ServiceKind::parse(&name)?;
    Ok(Json(get_status(kind)?))
}

async fn service_start(
    State(_state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<GuestActionResult>, ApiError> {
    let kind = ServiceKind::parse(&name)?;
    Ok(Json(start_service(kind)?))
}

async fn service_stop(
    State(_state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<GuestActionResult>, ApiError> {
    let kind = ServiceKind::parse(&name)?;
    Ok(Json(stop_service(kind)?))
}

async fn service_configure(
    State(_state): State<Arc<AppState>>,
    Json(config): Json<ServiceConfig>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(configure_service(config)?))
}

async fn ca_issue(
    State(_state): State<Arc<AppState>>,
    Json(req): Json<CaIssueRequest>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(issue_certificate(&req)?))
}

async fn mqtt_pub(
    State(_state): State<Arc<AppState>>,
    Json(req): Json<MqttPublishRequest>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(mqtt_publish(&req)?))
}

#[derive(Deserialize)]
struct LimitQuery {
    #[serde(default = "default_limit")]
    limit: usize,
}
fn default_limit() -> usize {
    50
}

async fn mqtt_msgs(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<LimitQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let msgs = mqtt_recent_messages(q.limit)?;
    Ok(Json(serde_json::to_value(msgs).unwrap_or_default()))
}

async fn iot_subscribe(
    State(_state): State<Arc<AppState>>,
    Json(req): Json<MqttSubscribeRequest>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(start_mqtt_worker(&req)?))
}

async fn iot_unsubscribe(
    State(_state): State<Arc<AppState>>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(stop_mqtt_worker()?))
}

async fn iot_telemetry(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<LimitQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let msgs = recent_telemetry(q.limit)?;
    Ok(Json(serde_json::to_value(msgs).unwrap_or_default()))
}

#[derive(Deserialize)]
struct TailQuery {
    #[serde(default = "default_tail")]
    lines: usize,
}
fn default_tail() -> usize {
    500
}

async fn syslog_tail_ep(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<TailQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let text = syslog_tail(q.lines)?;
    Ok(Json(serde_json::json!({ "lines": text })))
}

async fn wg_client(
    State(_state): State<Arc<AppState>>,
    Path(peer): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let conf = export_wg_client(&peer)?;
    Ok(Json(serde_json::json!({ "peer": peer, "config": conf })))
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    path: Option<String>,
}

async fn http_list_root(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<WebFileEntry>>, ApiError> {
    Ok(Json(list_web_files(q.path.as_deref().unwrap_or(""))?))
}

async fn http_list_or_read(
    State(_state): State<Arc<AppState>>,
    Path(path): Path<String>,
) -> Result<Response, ApiError> {
    let resolved = crate::services_manager::resolve_webroot_path(&path)?;
    if resolved.is_dir() {
        let entries = list_web_files(&path)?;
        return Ok(Json(entries).into_response());
    }
    let body = read_web_file(&path)?;
    Ok(Json(serde_json::json!({ "path": path, "content": body })).into_response())
}

#[derive(Deserialize)]
struct WriteBody {
    content: String,
}

async fn http_write(
    State(_state): State<Arc<AppState>>,
    Path(path): Path<String>,
    Json(body): Json<WriteBody>,
) -> Result<StatusCode, ApiError> {
    write_web_file(&path, &body.content)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn http_delete(
    State(_state): State<Arc<AppState>>,
    Path(path): Path<String>,
) -> Result<StatusCode, ApiError> {
    delete_web_file(&path)?;
    Ok(StatusCode::NO_CONTENT)
}

pub struct ApiError(AgentError);

impl From<AgentError> for ApiError {
    fn from(value: AgentError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AgentError::RadioPending(_) => StatusCode::SERVICE_UNAVAILABLE,
            AgentError::InvalidRf(_)
            | AgentError::Forbidden6GhzSecurity(_)
            | AgentError::InvalidCidr(_)
            | AgentError::InvalidInterface(_)
            | AgentError::InvalidArgument(_)
            | AgentError::ForbiddenDiagnostic(_) => StatusCode::BAD_REQUEST,
            AgentError::Command(_) | AgentError::Io(_) | AgentError::Message(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(self.0.body())).into_response()
    }
}
