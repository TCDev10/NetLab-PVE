use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;

use crate::actions::{dispatch_action, GuestAction, GuestActionResult};
use crate::error::AgentError;
use crate::live_state::LiveGuestState;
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
        .route("/actions", post(apply_action))
        .route("/wireless/ap", post(configure_ap))
        .route("/wireless/scan/{iface}", get(scan))
        .route("/wireless/connect", post(connect))
        .route("/wireless/disconnect/{iface}", post(disconnect))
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

async fn apply_action(
    State(_state): State<Arc<AppState>>,
    Json(action): Json<GuestAction>,
) -> Result<Json<GuestActionResult>, ApiError> {
    Ok(Json(dispatch_action(action)?))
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
