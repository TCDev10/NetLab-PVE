use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};

use crate::auth::{require_token, AuthState};
use crate::capture::{CaptureManager, CaptureStartRequest, CaptureStatus};
use crate::error::HostError;
use crate::hwsim_driver::{CreateRadioRequest, RadioInfo};
use crate::links::{cleanup_all, delete_wired_link, update_degradation, upsert_wired_link};
use crate::multiuser::{
    delete_multiuser_peer, peer_status, upsert_multiuser_peer, MultiuserPeerInfo,
    MultiuserPeerRequest,
};
use crate::state::{SharedState, WiredLinkInfo, WiredLinkRequest};
use crate::tc_netem_driver::LinkDegradation;
use crate::wireless::{self, PositionsResult};
use crate::wmediumd_client::{PositionUpdate, RfBand};

#[derive(Clone)]
pub struct AppState {
    pub resources: SharedState,
    pub auth: AuthState,
    pub capture: Arc<CaptureManager>,
}

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/links/wired", post(create_or_update_wired))
        .route(
            "/links/wired/{link_id}/degradation",
            patch(patch_degradation),
        )
        .route("/links/wired/{link_id}", delete(delete_wired))
        .route("/wireless/radio", post(create_radio))
        .route("/wireless/radio/{node_id}", delete(delete_radio))
        .route("/wireless/positions", post(update_positions))
        .route("/cleanup", post(cleanup))
        .route("/capture/start", post(capture_start))
        .route("/capture/stop", post(capture_stop))
        .route("/capture/status", get(capture_status))
        .route("/capture/stream", get(capture_stream))
        .route("/multiuser/peer", post(upsert_multiuser))
        .route("/multiuser/peer/{peer_id}", delete(delete_multiuser))
        .route("/multiuser/peer/{peer_id}", get(get_multiuser))
        .route_layer(middleware::from_fn_with_state(
            state.auth.clone(),
            require_token,
        ));

    Router::new()
        .route("/health", get(health))
        .merge(protected)
        .with_state(state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    status: &'static str,
    agent: &'static str,
    bridge: String,
    links: usize,
    radios: usize,
}

async fn health(State(state): State<AppState>) -> Result<Json<Health>, HostError> {
    let guard = state.resources.lock().await;
    Ok(Json(Health {
        status: "ok",
        agent: "netlab-host-agent",
        bridge: guard.bridge.clone(),
        links: guard.links.len(),
        radios: guard.radios.len(),
    }))
}

async fn create_or_update_wired(
    State(state): State<AppState>,
    Json(req): Json<WiredLinkRequest>,
) -> Result<Json<WiredLinkInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = upsert_wired_link(&mut guard, req)?;
    Ok(Json(info))
}

async fn patch_degradation(
    State(state): State<AppState>,
    Path(link_id): Path<String>,
    Json(deg): Json<LinkDegradation>,
) -> Result<Json<WiredLinkInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = update_degradation(&mut guard, &link_id, deg)?;
    Ok(Json(info))
}

async fn delete_wired(
    State(state): State<AppState>,
    Path(link_id): Path<String>,
) -> Result<Json<WiredLinkInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = delete_wired_link(&mut guard, &link_id)?;
    Ok(Json(info))
}

async fn create_radio(
    State(state): State<AppState>,
    Json(req): Json<CreateRadioRequest>,
) -> Result<Json<RadioInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = wireless::create_radio(&mut guard, req)?;
    Ok(Json(info))
}

async fn delete_radio(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
) -> Result<Json<RadioInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = wireless::delete_radio(&mut guard, &node_id)?;
    Ok(Json(info))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PositionsRequest {
    #[serde(default)]
    positions: Option<Vec<PositionUpdate>>,
    /// Accept either a wrapped object or a raw array via custom deserializer path.
    #[serde(default)]
    nodes: Option<Vec<PositionUpdate>>,
}

async fn update_positions(
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Result<Json<PositionsResult>, HostError> {
    let updates = parse_positions_body(&body)?;
    let band = parse_band_hint(&body).unwrap_or(RfBand::Band6);
    let mut guard = state.resources.lock().await;
    let result = wireless::update_positions(&mut guard, updates, band)?;
    Ok(Json(result))
}

fn parse_positions_body(body: &[u8]) -> Result<Vec<PositionUpdate>, HostError> {
    // Accept raw array `[{nodeId,x,y}]` or `{positions:[...]}` / `{nodes:[...]}`.
    if let Ok(list) = serde_json::from_slice::<Vec<PositionUpdate>>(body) {
        return Ok(list);
    }
    let wrapped: PositionsRequest = serde_json::from_slice(body)
        .map_err(|e| HostError::InvalidArgument(format!("body positions non valido: {e}")))?;
    wrapped
        .positions
        .or(wrapped.nodes)
        .ok_or_else(|| HostError::InvalidArgument("lista positions vuota".into()))
}

fn parse_band_hint(body: &[u8]) -> Option<RfBand> {
    #[derive(Deserialize)]
    struct BandOnly {
        band: Option<RfBand>,
    }
    serde_json::from_slice::<BandOnly>(body)
        .ok()
        .and_then(|b| b.band)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanupResult {
    removed_commands: Vec<String>,
}

async fn cleanup(State(state): State<AppState>) -> Result<Json<CleanupResult>, HostError> {
    // Stop sniffing before tearing down dataplane resources.
    let _ = state.capture.stop().await;
    let mut guard = state.resources.lock().await;
    let removed_commands = cleanup_all(&mut guard)?;
    Ok(Json(CleanupResult { removed_commands }))
}

async fn capture_start(
    State(state): State<AppState>,
    Json(req): Json<CaptureStartRequest>,
) -> Result<Json<CaptureStatus>, HostError> {
    // Attach active hwsim monitor ifaces when caller left interfaces empty.
    let mut req = req;
    if req.interfaces.is_empty() {
        let guard = state.resources.lock().await;
        let mut ifaces = vec!["vmbr_netlab".into()];
        for radio in guard.radios.values() {
            // phyN → often exposed as wlan/hwsim monitor; keep phy name as hint iface.
            if !radio.phy.is_empty() {
                ifaces.push(radio.phy.clone());
            }
        }
        req.interfaces = ifaces;
    }
    let st = state.capture.start(req).await?;
    Ok(Json(st))
}

async fn capture_stop(State(state): State<AppState>) -> Result<Json<CaptureStatus>, HostError> {
    Ok(Json(state.capture.stop().await?))
}

async fn capture_status(State(state): State<AppState>) -> Result<Json<CaptureStatus>, HostError> {
    Ok(Json(state.capture.status().await))
}

async fn capture_stream(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    let capture = Arc::clone(&state.capture);
    ws.on_upgrade(move |socket| handle_capture_socket(socket, capture))
}

async fn handle_capture_socket(socket: WebSocket, capture: Arc<CaptureManager>) {
    let (mut sink, mut stream) = socket.split();
    let mut rx = capture.subscribe();

    let send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(line) => {
                    if sink.send(Message::Text(line.into())).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        match msg {
            Message::Close(_) => break,
            Message::Ping(p) => {
                // ignore — axum handles most pings; keep loop alive
                let _ = p;
            }
            _ => {}
        }
    }
    send_task.abort();
}

async fn upsert_multiuser(
    State(state): State<AppState>,
    Json(req): Json<MultiuserPeerRequest>,
) -> Result<Json<MultiuserPeerInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = upsert_multiuser_peer(&mut guard, req)?;
    Ok(Json(info))
}

async fn delete_multiuser(
    State(state): State<AppState>,
    Path(peer_id): Path<String>,
) -> Result<Json<MultiuserPeerInfo>, HostError> {
    let mut guard = state.resources.lock().await;
    let info = delete_multiuser_peer(&mut guard, &peer_id)?;
    Ok(Json(info))
}

async fn get_multiuser(
    State(state): State<AppState>,
    Path(peer_id): Path<String>,
) -> Result<Json<MultiuserPeerInfo>, HostError> {
    let guard = state.resources.lock().await;
    let info = peer_status(&guard, &peer_id)?;
    Ok(Json(info))
}

pub fn app_state(resources: SharedState, auth: AuthState) -> AppState {
    AppState {
        resources,
        auth,
        capture: Arc::new(CaptureManager::new()),
    }
}
