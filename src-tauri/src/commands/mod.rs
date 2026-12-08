//! Tauri IPC command handlers.

use std::path::PathBuf;
use std::sync::MutexGuard;

use tauri::{AppHandle, Emitter, State};

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{EngineMode, EngineState, EngineStatus, EngineTarget, Topology};
use crate::state::AppState;
use crate::storage;
use crate::supervisor::{
    progress_event_name, state_event_name, DownloadProgress, EngineStateEvent, HypervisorSupervisor,
};

fn lock_supervisor(state: &AppState) -> AppResult<MutexGuard<'_, HypervisorSupervisor>> {
    state
        .supervisor
        .lock()
        .map_err(|_| AppError::Message("supervisor bloccato".into()))
}

fn lock_inner(state: &AppState) -> AppResult<MutexGuard<'_, crate::state::AppStateInner>> {
    state
        .inner
        .lock()
        .map_err(|_| AppError::Message("stato applicazione bloccato".into()))
}

fn emit_state(app: &AppHandle, ev: &EngineStateEvent) {
    let _ = app.emit(state_event_name(), ev);
}

/// Return the current hypervisor / engine status.
#[tauri::command]
pub fn get_engine_status(state: State<'_, AppState>) -> AppResult<EngineStatus> {
    let inner = lock_inner(&state)?;
    let mut status = inner.status();
    drop(inner);
    if let Ok(sup) = state.supervisor.lock() {
        let ev = sup.event();
        status.state = ev.state;
        status.message = Some(ev.message);
        status.target = ev.target;
        status.accelerator = ev.accelerator;
        status.session_token_present = ev.session_token_present;
    }
    Ok(status)
}

/// Create a new empty topology in memory and return it.
#[tauri::command]
pub fn create_empty_topology(
    state: State<'_, AppState>,
    name: Option<String>,
) -> AppResult<Topology> {
    let topology_name = name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Nuovo laboratorio".to_string());

    let topology = Topology::empty(topology_name);

    let mut inner = lock_inner(&state)?;
    inner.topology = Some(topology.clone());
    inner.project_path = None;
    inner.engine_state = EngineState::NotInitialized;
    inner.engine_message = Some("Motore non inizializzato — hypervisor non avviato".into());

    Ok(topology)
}

/// Persist the current (or provided) topology to disk atomically.
#[tauri::command]
pub fn save_topology_file(
    state: State<'_, AppState>,
    path: String,
    topology: Option<Topology>,
) -> AppResult<Topology> {
    let path_buf = PathBuf::from(path.trim());
    if path_buf.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("percorso vuoto".into()));
    }

    let mut inner = lock_inner(&state)?;

    let mut doc = match topology {
        Some(t) => t,
        None => inner.topology.clone().ok_or(AppError::NoProjectOpen)?,
    };
    doc.touch();

    storage::save_topology(&path_buf, &doc)?;

    inner.topology = Some(doc.clone());
    inner.project_path = Some(path_buf);

    Ok(doc)
}

/// Load a topology file from disk into application state.
#[tauri::command]
pub fn load_topology_file(state: State<'_, AppState>, path: String) -> AppResult<Topology> {
    let path_buf = PathBuf::from(path.trim());
    if path_buf.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("percorso vuoto".into()));
    }

    let topology = storage::load_topology(&path_buf)?;

    let mut inner = lock_inner(&state)?;
    inner.topology = Some(topology.clone());
    inner.project_path = Some(path_buf);
    inner.engine_state = EngineState::NotInitialized;
    inner.engine_message = Some("Motore non inizializzato — hypervisor non avviato".into());

    Ok(topology)
}

/// Start the hypervisor engine (embedded QEMU or remote Proxmox).
#[tauri::command]
pub fn start_engine(app: AppHandle, state: State<'_, AppState>) -> AppResult<EngineStateEvent> {
    let mut sup = lock_supervisor(&state)?;
    let ev = { sup.start()? };
    drop(sup);
    {
        let mut inner = lock_inner(&state)?;
        inner.sync_from_supervisor(&ev);
    }
    emit_state(&app, &ev);
    Ok(ev)
}

/// Stop the hypervisor, savevm, and reap the QEMU child.
#[tauri::command]
pub fn stop_engine(app: AppHandle, state: State<'_, AppState>) -> AppResult<EngineStateEvent> {
    // Tear down passive capture so no tshark remains in background.
    state.simulation.disable();
    let host = std::sync::Arc::clone(&state.orchestrator.host);
    tauri::async_runtime::spawn(async move {
        let _ = host.stop_capture().await;
    });
    let mut sup = lock_supervisor(&state)?;
    let ev = { sup.stop()? };
    drop(sup);
    {
        let mut inner = lock_inner(&state)?;
        inner.sync_from_supervisor(&ev);
        if inner.engine_mode == EngineMode::Simulation {
            inner.engine_mode = EngineMode::Realtime;
        }
    }
    emit_state(&app, &ev);
    Ok(ev)
}

/// Import a local QCOW2 appliance image (offline / school lab).
#[tauri::command]
pub fn import_appliance_image(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> AppResult<String> {
    let path_buf = PathBuf::from(path.trim());
    let mut sup = lock_supervisor(&state)?;
    let dest = sup.import_appliance_image(&path_buf)?;
    let msg = format!("Immagine importata: {}", dest.display());
    let ev = EngineStateEvent {
        state: EngineState::NotInitialized,
        phase: crate::supervisor::SupervisorPhase::AwaitingImage,
        message: msg.clone(),
        target: sup.target.clone(),
        accelerator: None,
        session_token_present: false,
        warm_boot: false,
    };
    drop(sup);
    emit_state(&app, &ev);
    let _ = app.emit(
        progress_event_name(),
        DownloadProgress {
            bytes_downloaded: 0,
            total_bytes: None,
            percent: Some(100.0),
            phase: "imported".into(),
        },
    );
    Ok(dest.display().to_string())
}

/// Switch between embedded local QEMU and remote Proxmox VE.
#[tauri::command]
pub fn set_engine_target(
    app: AppHandle,
    state: State<'_, AppState>,
    target: EngineTarget,
) -> AppResult<EngineStateEvent> {
    let mut sup = lock_supervisor(&state)?;
    let ev = sup.set_target(target)?;
    drop(sup);
    {
        let mut inner = lock_inner(&state)?;
        inner.sync_from_supervisor(&ev);
    }
    emit_state(&app, &ev);
    Ok(ev)
}

/// Probe host virtualization capabilities (diagnostics for UI).
#[tauri::command]
pub fn probe_platform() -> AppResult<crate::supervisor::PlatformProbe> {
    Ok(crate::supervisor::PlatformProbe::run())
}

// ---------------------------------------------------------------------------
// LabOrchestrator IPC
// ---------------------------------------------------------------------------

use crate::models::{Link, LinkDegradation, Node};
use crate::orchestrator::{
    ConnectNodesRequest, GuestActionRequest, NodeStatusEvent, RuntimeTopology,
    WirelessPositionUpdate, NODE_STATUS_EVENT,
};

fn emit_node_status(app: &AppHandle, ev: &NodeStatusEvent) {
    let _ = app.emit(NODE_STATUS_EVENT, ev);
}

#[tauri::command]
pub async fn add_node(
    app: AppHandle,
    state: State<'_, AppState>,
    node: Node,
) -> AppResult<NodeStatusEvent> {
    let node_for_topo = node.clone();
    let orch = state.orchestrator.clone();
    let ev = orch.add_node(node).await?;
    emit_node_status(&app, &ev);
    if let Ok(mut inner) = state.inner.lock() {
        if let Some(topo) = inner.topology.as_mut() {
            if !topo.nodes.iter().any(|n| n.id == node_for_topo.id) {
                topo.nodes.push(node_for_topo);
                topo.touch();
            }
        }
    }
    Ok(ev)
}

#[tauri::command]
pub async fn remove_node(state: State<'_, AppState>, node_id: String) -> AppResult<()> {
    state.pty.close_for_node(&node_id);
    state.orchestrator.remove_node(&node_id).await?;
    if let Ok(mut inner) = state.inner.lock() {
        if let Some(topo) = inner.topology.as_mut() {
            topo.nodes.retain(|n| n.id != node_id);
            topo.links
                .retain(|l| l.source_node_id != node_id && l.target_node_id != node_id);
            topo.touch();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_node_power(
    app: AppHandle,
    state: State<'_, AppState>,
    node_id: String,
    on: bool,
) -> AppResult<NodeStatusEvent> {
    if !on {
        state.pty.close_for_node(&node_id);
    }
    let ev = state.orchestrator.set_node_power(&node_id, on).await?;
    emit_node_status(&app, &ev);
    Ok(ev)
}

#[tauri::command]
pub async fn connect_nodes(
    state: State<'_, AppState>,
    request: ConnectNodesRequest,
) -> AppResult<Link> {
    let link = state.orchestrator.connect_nodes(request).await?;
    if let Ok(mut inner) = state.inner.lock() {
        if let Some(topo) = inner.topology.as_mut() {
            if !topo.links.iter().any(|l| l.id == link.id) {
                topo.links.push(link.clone());
                topo.touch();
            }
        }
    }
    Ok(link)
}

#[tauri::command]
pub async fn disconnect_nodes(state: State<'_, AppState>, link_id: String) -> AppResult<()> {
    state.orchestrator.disconnect_nodes(&link_id).await?;
    if let Ok(mut inner) = state.inner.lock() {
        if let Some(topo) = inner.topology.as_mut() {
            topo.links.retain(|l| l.id != link_id);
            topo.touch();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn update_link_degradation(
    state: State<'_, AppState>,
    link_id: String,
    degradation: LinkDegradation,
) -> AppResult<()> {
    state
        .orchestrator
        .update_link_degradation(&link_id, degradation)
        .await
}

#[tauri::command]
pub async fn update_wireless_positions(
    state: State<'_, AppState>,
    positions: Vec<WirelessPositionUpdate>,
) -> AppResult<()> {
    state
        .orchestrator
        .update_wireless_positions(positions)
        .await
}

#[tauri::command]
pub async fn execute_guest_action(
    state: State<'_, AppState>,
    request: GuestActionRequest,
) -> AppResult<Value> {
    state
        .orchestrator
        .execute_guest_action(&request.node_id, request.action)
        .await
}

#[tauri::command]
pub async fn fetch_guest_state(state: State<'_, AppState>, node_id: String) -> AppResult<Value> {
    state.orchestrator.fetch_guest_state(&node_id).await
}

#[tauri::command]
pub async fn fetch_node_tables(state: State<'_, AppState>, node_id: String) -> AppResult<Value> {
    state.orchestrator.fetch_node_tables(&node_id).await
}

#[tauri::command]
pub async fn fast_forward_time(state: State<'_, AppState>) -> AppResult<Value> {
    let results = state.orchestrator.fast_forward_time().await?;
    Ok(serde_json::json!({
        "updated": results.len(),
        "nodes": results.into_iter().map(|(id, st)| serde_json::json!({
            "nodeId": id,
            "state": st
        })).collect::<Vec<_>>()
    }))
}

#[tauri::command]
pub async fn get_runtime_topology(state: State<'_, AppState>) -> AppResult<RuntimeTopology> {
    Ok(state.orchestrator.runtime_snapshot().await)
}

#[tauri::command]
pub async fn provision_topology(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<NodeStatusEvent>> {
    let nodes = {
        let inner = lock_inner(&state)?;
        inner
            .topology
            .as_ref()
            .map(|t| t.nodes.clone())
            .unwrap_or_default()
    };
    let events = state.orchestrator.provision_all(nodes).await?;
    for ev in &events {
        emit_node_status(&app, ev);
    }
    Ok(events)
}

// --- PTY / CLI terminal ------------------------------------------------------

use tauri::ipc::{Channel, InvokeResponseBody};

use crate::orchestrator::{TerminalSessionInfo, TERMINAL_CLOSED_EVENT};

#[tauri::command]
pub async fn container_http_fetch(
    state: State<'_, AppState>,
    request: crate::orchestrator::ContainerHttpFetchRequest,
) -> AppResult<crate::orchestrator::ContainerHttpFetchResponse> {
    state.orchestrator.container_http_fetch(request).await
}

#[tauri::command]
pub async fn open_node_terminal(
    state: State<'_, AppState>,
    node_id: String,
    cols: u16,
    rows: u16,
    on_output: Channel<InvokeResponseBody>,
) -> AppResult<TerminalSessionInfo> {
    let snapshot = state.orchestrator.runtime_snapshot().await;
    state.pty.open(&snapshot, &node_id, cols, rows, on_output)
}

#[tauri::command]
pub fn write_terminal_input(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    state.pty.write(&session_id, &data)
}

#[tauri::command]
pub fn resize_terminal(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    state.pty.resize(&session_id, cols, rows)
}

#[tauri::command]
pub fn close_terminal(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<()> {
    state.pty.close(&session_id)?;
    let _ = app.emit(
        TERMINAL_CLOSED_EVENT,
        serde_json::json!({ "sessionId": session_id }),
    );
    Ok(())
}

// --- Simulation Mode ---------------------------------------------------------

use crate::models::SimulationPacket;
use crate::simulation::{ComplexPduSpec, SimplePduRequest, PACKET_CAPTURED_EVENT};

#[tauri::command]
pub async fn set_simulation_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<EngineStatus> {
    {
        let inner = lock_inner(&state)?;
        if let Some(topo) = inner.topology.as_ref() {
            state.simulation.set_topology(topo);
        }
    }

    if enabled {
        state.simulation.clear();
        state.simulation.enable();
        {
            let mut inner = lock_inner(&state)?;
            inner.engine_mode = EngineMode::Simulation;
            inner.engine_message = Some("Simulation Mode: cattura passiva tshark".into());
        }
        let _ = state
            .orchestrator
            .host
            .start_capture(
                vec!["vmbr_netlab".into()],
                Some("not port 22 and not port 9090".into()),
            )
            .await;
    } else {
        state.simulation.disable();
        let _ = state.orchestrator.host.stop_capture().await;
        {
            let mut inner = lock_inner(&state)?;
            if inner.engine_mode == EngineMode::Simulation {
                inner.engine_mode = EngineMode::Realtime;
            }
            inner.engine_message = Some("Realtime Mode".into());
        }
    }

    let status = {
        let inner = lock_inner(&state)?;
        inner.status()
    };
    let _ = app.emit("engine://state-changed", &status);
    Ok(status)
}

#[tauri::command]
pub async fn send_simple_pdu(
    state: State<'_, AppState>,
    request: SimplePduRequest,
) -> AppResult<Value> {
    state.orchestrator.send_simple_pdu(request).await
}

#[tauri::command]
pub async fn send_complex_pdu(
    state: State<'_, AppState>,
    request: ComplexPduSpec,
) -> AppResult<Value> {
    state.orchestrator.send_complex_pdu(request).await
}

#[tauri::command]
pub fn get_captured_packets(state: State<'_, AppState>) -> AppResult<Vec<SimulationPacket>> {
    Ok(state.simulation.snapshot())
}

/// Ingest a raw tshark EK JSON line (tests / local dry-run without host WS).
#[tauri::command]
pub fn ingest_capture_line(
    app: AppHandle,
    state: State<'_, AppState>,
    line: String,
) -> AppResult<Option<SimulationPacket>> {
    let pkt = state.simulation.ingest_ek_line(&line);
    if let Some(ref p) = pkt {
        let _ = app.emit(PACKET_CAPTURED_EVENT, p);
    }
    Ok(pkt)
}

// --- Physical Workspace ------------------------------------------------------

use crate::orchestrator::{
    ensure_default_physical, InstallModuleRequest, ModuleMutationResult, RemoveModuleRequest,
};

fn sync_node_into_topology(state: &AppState, node: &crate::models::Node) -> AppResult<()> {
    let mut inner = lock_inner(state)?;
    if let Some(topo) = inner.topology.as_mut() {
        if let Some(existing) = topo.nodes.iter_mut().find(|n| n.id == node.id) {
            *existing = node.clone();
        } else {
            topo.nodes.push(node.clone());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn update_wireless_coordinates(
    state: State<'_, AppState>,
    updates: Vec<WirelessPositionUpdate>,
) -> AppResult<()> {
    state
        .orchestrator
        .update_wireless_coordinates(updates.clone())
        .await?;
    // Mirror floor coords into open topology document.
    let mut inner = lock_inner(&state)?;
    if let Some(topo) = inner.topology.as_mut() {
        for u in &updates {
            if let Some(n) = topo.nodes.iter_mut().find(|n| n.id == u.node_id) {
                n.position.x = u.x;
                n.position.y = u.y;
                if let Some(p) = n.physical.as_mut() {
                    p.floor_x = Some(u.x);
                    p.floor_y = Some(u.y);
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn install_hardware_module(
    state: State<'_, AppState>,
    request: InstallModuleRequest,
) -> AppResult<ModuleMutationResult> {
    let result = state.orchestrator.install_hardware_module(request).await?;
    sync_node_into_topology(&state, &result.node)?;
    Ok(result)
}

#[tauri::command]
pub async fn remove_hardware_module(
    state: State<'_, AppState>,
    request: RemoveModuleRequest,
) -> AppResult<ModuleMutationResult> {
    let result = state.orchestrator.remove_hardware_module(request).await?;
    sync_node_into_topology(&state, &result.node)?;
    Ok(result)
}

/// Assign default rack/floor placement for nodes missing `physical` metadata.
#[tauri::command]
pub fn ensure_physical_placement(state: State<'_, AppState>) -> AppResult<Topology> {
    let mut inner = lock_inner(&state)?;
    let topo = inner.topology.as_mut().ok_or(AppError::NoProjectOpen)?;
    ensure_default_physical(&mut topo.nodes);
    Ok(topo.clone())
}

// --- IoT MQTT + FTTH ---------------------------------------------------------

use crate::models::IotTelemetryEvent;
use crate::orchestrator::ftth_manager::ApplyFtthProfileRequest;
use crate::orchestrator::IOT_TELEMETRY_EVENT;

#[tauri::command]
pub async fn poll_iot_telemetry(
    app: AppHandle,
    state: State<'_, AppState>,
    broker_node_id: String,
    limit: Option<usize>,
) -> AppResult<Vec<IotTelemetryEvent>> {
    let events = state
        .orchestrator
        .poll_iot_telemetry(&broker_node_id, limit.unwrap_or(50))
        .await?;
    for ev in &events {
        let _ = app.emit(IOT_TELEMETRY_EVENT, ev);
    }
    Ok(events)
}

#[tauri::command]
pub async fn publish_iot_sensor(
    state: State<'_, AppState>,
    node_id: String,
    topic: String,
    payload: String,
) -> AppResult<Value> {
    state
        .orchestrator
        .publish_iot_sensor(&node_id, &topic, &payload)
        .await
}

#[tauri::command]
pub async fn apply_ftth_profile(
    state: State<'_, AppState>,
    request: ApplyFtthProfileRequest,
) -> AppResult<crate::orchestrator::ftth_manager::FtthApplyResult> {
    let result = state.orchestrator.apply_ftth_profile(request).await?;
    sync_node_into_topology(&state, &result.olt)?;
    sync_node_into_topology(&state, &result.ont)?;
    Ok(result)
}

// --- Wireless LAN Controller -------------------------------------------------

use crate::orchestrator::wlc_manager::{ApplyWlcConfigRequest, RegisterLapRequest};

#[tauri::command]
pub async fn apply_wlc_config(
    state: State<'_, AppState>,
    request: ApplyWlcConfigRequest,
) -> AppResult<crate::orchestrator::wlc_manager::WlcSyncResult> {
    let result = state.orchestrator.apply_wlc_config(request).await?;
    sync_node_into_topology(&state, &result.wlc)?;
    let laps = {
        let rt = state.orchestrator.runtime.read().await;
        result
            .updated_laps
            .iter()
            .filter_map(|id| rt.nodes.get(id).map(|n| n.node.clone()))
            .collect::<Vec<_>>()
    };
    for lap in laps {
        sync_node_into_topology(&state, &lap)?;
    }
    Ok(result)
}

#[tauri::command]
pub async fn register_lap_to_wlc(
    state: State<'_, AppState>,
    request: RegisterLapRequest,
) -> AppResult<crate::orchestrator::wlc_manager::WlcSyncResult> {
    let result = state.orchestrator.register_lap(request).await?;
    sync_node_into_topology(&state, &result.wlc)?;
    let rt = state.orchestrator.runtime.read().await;
    let laps: Vec<_> = result
        .updated_laps
        .iter()
        .filter_map(|id| rt.nodes.get(id).map(|n| n.node.clone()))
        .collect();
    drop(rt);
    for lap in laps {
        sync_node_into_topology(&state, &lap)?;
    }
    Ok(result)
}

#[tauri::command]
pub async fn wlc_dashboard(state: State<'_, AppState>, wlc_node_id: String) -> AppResult<Value> {
    state.orchestrator.wlc_dashboard(&wlc_node_id).await
}

// --- Activity Wizard / Grading Engine ----------------------------------------

use crate::grading::session::now_unix_ms;
use crate::grading::{
    load_activity_package, save_activity_package, suggest_rules_from_topology, ActivityMode,
    ActivityPackage, ActivityRule, ActivitySessionView, EvaluationReport, GradingEngine,
    NodeSnapshots, UiLockFlags,
};

fn lock_activity(state: &AppState) -> AppResult<MutexGuard<'_, crate::grading::ActivitySession>> {
    state
        .activity
        .lock()
        .map_err(|_| AppError::Message("activity session bloccata".into()))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureAnswerNetworkResult {
    pub suggested_rules: Vec<ActivityRule>,
    pub topology: Topology,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportActivityRequest {
    pub path: String,
    pub package: ActivityPackage,
    /// Plain teacher password (hashed before save). Empty = keep existing hash / none.
    #[serde(default)]
    pub password: Option<String>,
}

/// Capture the current solution network and propose weighted grading rules.
#[tauri::command]
pub async fn capture_answer_network(
    state: State<'_, AppState>,
) -> AppResult<CaptureAnswerNetworkResult> {
    let topology = {
        let inner = lock_inner(&state)?;
        inner.topology.clone().ok_or(AppError::NoProjectOpen)?
    };

    let mut snaps = NodeSnapshots::default();
    for node in &topology.nodes {
        if let Ok(st) = state.orchestrator.fetch_guest_state(&node.id).await {
            snaps.states.insert(node.id.clone(), st);
        }
        if let Ok(res) = state
            .orchestrator
            .execute_guest_action(&node.id, serde_json::json!({ "type": "list_services" }))
            .await
        {
            if let Some(stdout) = res.get("stdout").and_then(|v| v.as_str()) {
                if let Ok(arr) = serde_json::from_str::<Value>(stdout) {
                    snaps.services.insert(node.id.clone(), arr);
                }
            }
        }
    }

    let suggested_rules = suggest_rules_from_topology(&topology, &snaps);
    Ok(CaptureAnswerNetworkResult {
        suggested_rules,
        topology,
    })
}

/// Persist an activity package as `.nlpka.json` / `.nlpka.yaml`.
#[tauri::command]
pub fn export_activity_package(
    state: State<'_, AppState>,
    request: ExportActivityRequest,
) -> AppResult<ActivityPackage> {
    let path = PathBuf::from(request.path.trim());
    if path.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("percorso vuoto".into()));
    }
    let mut pkg = request.package;
    if let Some(pwd) = request.password.as_deref() {
        if !pwd.is_empty() {
            pkg.set_password(pwd);
        }
    }
    save_activity_package(&path, &pkg)?;

    let mut act = lock_activity(&state)?;
    act.package = Some(pkg.clone());
    act.mode = ActivityMode::Teacher;
    act.teacher_unlocked = true;
    Ok(pkg)
}

/// Load a `.nlpka` package into student (or teacher) mode.
#[tauri::command]
pub fn load_activity_package_cmd(
    state: State<'_, AppState>,
    path: String,
    student_mode: Option<bool>,
) -> AppResult<ActivitySessionView> {
    let path = PathBuf::from(path.trim());
    let pkg = load_activity_package(&path)?;
    let student = student_mode.unwrap_or(true);

    {
        let mut inner = lock_inner(&state)?;
        inner.topology = Some(pkg.initial_topology.clone());
        inner.project_path = Some(path.clone());
    }

    let mut act = lock_activity(&state)?;
    act.package = Some(pkg);
    act.mode = if student {
        ActivityMode::Student
    } else {
        ActivityMode::Teacher
    };
    act.teacher_unlocked = !student;
    act.started_at_unix_ms = if student { Some(now_unix_ms()) } else { None };
    act.last_report = None;
    Ok(act.view())
}

/// Evaluate the active activity against live container state.
#[tauri::command]
pub async fn evaluate_current_activity(state: State<'_, AppState>) -> AppResult<EvaluationReport> {
    let package = {
        let act = lock_activity(&state)?;
        act.package
            .clone()
            .ok_or_else(|| AppError::Message("Nessuna attività attiva".into()))?
    };
    let report = GradingEngine::evaluate_live(&state.orchestrator, &package).await?;
    let mut act = lock_activity(&state)?;
    act.last_report = Some(report.clone());
    Ok(report)
}

/// Unlock teacher controls (bypass UI locks) with the activity password.
#[tauri::command]
pub fn unlock_activity_wizard(
    state: State<'_, AppState>,
    password: String,
) -> AppResult<ActivitySessionView> {
    let mut act = lock_activity(&state)?;
    let pkg = act
        .package
        .as_ref()
        .ok_or_else(|| AppError::Message("Nessuna attività attiva".into()))?;
    if !pkg.unlock(&password)? {
        return Err(AppError::Message("Password docente non valida".into()));
    }
    act.teacher_unlocked = true;
    Ok(act.view())
}

#[tauri::command]
pub fn get_activity_session(state: State<'_, AppState>) -> AppResult<ActivitySessionView> {
    Ok(lock_activity(&state)?.view())
}

#[tauri::command]
pub fn set_activity_draft(
    state: State<'_, AppState>,
    package: ActivityPackage,
) -> AppResult<ActivitySessionView> {
    let mut act = lock_activity(&state)?;
    act.package = Some(package);
    act.mode = ActivityMode::Teacher;
    act.teacher_unlocked = true;
    Ok(act.view())
}

#[tauri::command]
pub fn clear_activity_session(state: State<'_, AppState>) -> AppResult<ActivitySessionView> {
    let mut act = lock_activity(&state)?;
    act.clear();
    Ok(act.view())
}

#[tauri::command]
pub fn get_effective_ui_locks(state: State<'_, AppState>) -> AppResult<UiLockFlags> {
    Ok(lock_activity(&state)?.view().ui_locks)
}

// --- YAML IaC + Multiuser Peer ----------------------------------------------

use crate::orchestrator::multiuser::{
    HostMultiuserSessionRequest, JoinMultiuserSessionRequest, MultiuserSessionResult,
};
use crate::storage::{export_yaml_iac, import_yaml_iac, serialize_yaml_iac};

#[tauri::command]
pub fn export_yaml_iac_file(
    state: State<'_, AppState>,
    path: String,
    topology: Option<Topology>,
) -> AppResult<String> {
    let path_buf = PathBuf::from(path.trim());
    let mut inner = lock_inner(&state)?;
    let doc = match topology {
        Some(t) => t,
        None => inner.topology.clone().ok_or(AppError::NoProjectOpen)?,
    };
    export_yaml_iac(&path_buf, &doc)?;
    inner.topology = Some(doc.clone());
    inner.project_path = Some(path_buf);
    serialize_yaml_iac(&doc)
}

#[tauri::command]
pub async fn import_yaml_iac_file(
    state: State<'_, AppState>,
    path: String,
    apply: Option<bool>,
) -> AppResult<Topology> {
    let path_buf = PathBuf::from(path.trim());
    let topo = import_yaml_iac(&path_buf)?;
    {
        let mut inner = lock_inner(&state)?;
        inner.topology = Some(topo.clone());
        inner.project_path = Some(path_buf);
    }
    state.orchestrator.load_topology(&topo).await;
    if apply.unwrap_or(true) {
        let _ = state.orchestrator.apply_yaml_iac_topology(&topo).await?;
    }
    Ok(topo)
}

/// Replace in-memory topology (Undo/Redo + checkpoint restore) and sync orchestrator.
#[tauri::command]
pub async fn replace_lab_topology(
    state: State<'_, AppState>,
    topology: Topology,
) -> AppResult<Topology> {
    {
        let mut inner = lock_inner(&state)?;
        inner.topology = Some(topology.clone());
    }
    state.orchestrator.load_topology(&topology).await;
    Ok(topology)
}

// --- Lab snapshots / builtin gallery ----------------------------------------

#[tauri::command]
pub fn list_lab_snapshots(
    state: State<'_, AppState>,
) -> AppResult<Vec<crate::orchestrator::LabSnapshotMeta>> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::list_lab_snapshots(&data_dir)
}

#[tauri::command]
pub async fn create_lab_snapshot(
    state: State<'_, AppState>,
    name: String,
    note: Option<String>,
    capture_guest_state: Option<bool>,
) -> AppResult<crate::orchestrator::LabSnapshotMeta> {
    let data_dir = supervisor_data_dir(&state)?;
    let topo = {
        let inner = lock_inner(&state)?;
        inner.topology.clone().ok_or(AppError::NoProjectOpen)?
    };
    let mut guest_states = std::collections::BTreeMap::new();
    if capture_guest_state.unwrap_or(true) {
        for node in &topo.nodes {
            if let Ok(st) = state.orchestrator.fetch_guest_state(&node.id).await {
                guest_states.insert(node.id.clone(), st);
            }
        }
    }
    crate::orchestrator::create_lab_snapshot(
        &data_dir,
        crate::orchestrator::CreateLabSnapshotRequest {
            name,
            topology: topo,
            guest_states,
            note,
        },
    )
}

#[tauri::command]
pub async fn restore_lab_snapshot(state: State<'_, AppState>, id: String) -> AppResult<Topology> {
    let data_dir = supervisor_data_dir(&state)?;
    let snap = crate::orchestrator::load_lab_snapshot(&data_dir, &id)?;
    let topo = snap.topology;
    {
        let mut inner = lock_inner(&state)?;
        inner.topology = Some(topo.clone());
        inner.project_path = None;
    }
    state.orchestrator.load_topology(&topo).await;
    Ok(topo)
}

#[tauri::command]
pub fn delete_lab_snapshot(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::delete_lab_snapshot(&data_dir, &id)
}

#[tauri::command]
pub fn list_builtin_labs() -> AppResult<Vec<crate::storage::BuiltinLabInfo>> {
    crate::storage::list_builtin_labs(None)
}

#[tauri::command]
pub async fn load_builtin_lab(state: State<'_, AppState>, id: String) -> AppResult<Topology> {
    let topo = crate::storage::load_builtin_lab(None, &id)?;
    {
        let mut inner = lock_inner(&state)?;
        inner.topology = Some(topo.clone());
        inner.project_path = None;
    }
    state.orchestrator.load_topology(&topo).await;
    Ok(topo)
}

#[tauri::command]
pub async fn host_multiuser_session(
    state: State<'_, AppState>,
    request: HostMultiuserSessionRequest,
) -> AppResult<MultiuserSessionResult> {
    let topo = {
        let inner = lock_inner(&state)?;
        inner.topology.clone().ok_or(AppError::NoProjectOpen)?
    };
    let result = state
        .orchestrator
        .host_multiuser_session(&topo, request)
        .await?;
    sync_node_into_topology(&state, &result.node)?;
    Ok(result)
}

#[tauri::command]
pub async fn join_multiuser_session(
    state: State<'_, AppState>,
    request: JoinMultiuserSessionRequest,
) -> AppResult<MultiuserSessionResult> {
    let topo = {
        let inner = lock_inner(&state)?;
        inner.topology.clone().ok_or(AppError::NoProjectOpen)?
    };
    let result = state
        .orchestrator
        .join_multiuser_session(&topo, request)
        .await?;
    sync_node_into_topology(&state, &result.node)?;
    Ok(result)
}

#[tauri::command]
pub async fn disconnect_multiuser_peer(
    state: State<'_, AppState>,
    node_id: String,
) -> AppResult<Value> {
    state.orchestrator.disconnect_multiuser_peer(&node_id).await
}

#[tauri::command]
pub async fn multiuser_peer_status(
    state: State<'_, AppState>,
    node_id: String,
) -> AppResult<Value> {
    state.orchestrator.multiuser_peer_status(&node_id).await
}

// ---------------------------------------------------------------------------
// First-run onboarding + custom device images
// ---------------------------------------------------------------------------

fn supervisor_data_dir(state: &AppState) -> AppResult<PathBuf> {
    let sup = lock_supervisor(state)?;
    Ok(sup.data_dir.clone())
}

#[tauri::command]
pub fn check_system_readiness(
    state: State<'_, AppState>,
) -> AppResult<crate::supervisor::SystemReadiness> {
    let data_dir = supervisor_data_dir(&state)?;
    Ok(crate::supervisor::check_system_readiness(&data_dir))
}

#[tauri::command]
pub fn complete_onboarding(state: State<'_, AppState>) -> AppResult<Value> {
    let data_dir = supervisor_data_dir(&state)?;
    let prefs = crate::supervisor::mark_completed(&data_dir)?;
    Ok(serde_json::to_value(prefs).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn skip_onboarding(state: State<'_, AppState>) -> AppResult<Value> {
    let data_dir = supervisor_data_dir(&state)?;
    let prefs = crate::supervisor::mark_skipped(&data_dir)?;
    Ok(serde_json::to_value(prefs).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn open_accel_instructions() -> AppResult<String> {
    crate::supervisor::open_accel_instructions()
}

#[tauri::command]
pub fn try_install_qemu() -> AppResult<String> {
    crate::supervisor::try_install_qemu()
}

/// Download QEMU Windows installer with progress, then launch it.
#[tauri::command]
pub fn download_and_install_qemu(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<String> {
    let data_dir = supervisor_data_dir(&state)?;
    let app_for_cb = app.clone();
    let on_progress: crate::supervisor::image_manager::ProgressCallback =
        Box::new(move |p: DownloadProgress| {
            let _ = app_for_cb.emit(progress_event_name(), p);
        });
    crate::supervisor::download_and_install_qemu(&data_dir, Some(&on_progress))
}

#[tauri::command]
pub fn run_onboarding_smoke(
    state: State<'_, AppState>,
) -> AppResult<crate::supervisor::SmokeTestResult> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::supervisor::run_onboarding_smoke(&data_dir)
}

/// Download official appliance with SHA-256 verify; emits `engine://download-progress`.
#[tauri::command]
pub fn download_appliance_image(app: AppHandle, state: State<'_, AppState>) -> AppResult<String> {
    let app_for_cb = app.clone();
    let on_progress: crate::supervisor::image_manager::ProgressCallback =
        Box::new(move |p: DownloadProgress| {
            let _ = app_for_cb.emit(progress_event_name(), p);
        });
    let mut sup = lock_supervisor(&state)?;
    let dest = sup.download_appliance_from_release(None, Some(&on_progress))?;
    let msg = format!("Appliance scaricata: {}", dest.display());
    let ev = EngineStateEvent {
        state: EngineState::NotInitialized,
        phase: crate::supervisor::SupervisorPhase::AwaitingImage,
        message: msg.clone(),
        target: sup.target.clone(),
        accelerator: None,
        session_token_present: false,
        warm_boot: false,
    };
    drop(sup);
    emit_state(&app, &ev);
    Ok(dest.display().to_string())
}

#[tauri::command]
pub fn list_custom_devices(
    state: State<'_, AppState>,
) -> AppResult<Vec<crate::orchestrator::CustomDeviceSpec>> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::list_custom_devices(&data_dir)
}

#[tauri::command]
pub fn import_custom_qemu_device(
    state: State<'_, AppState>,
    request: crate::orchestrator::ImportQemuRequest,
) -> AppResult<crate::orchestrator::CustomDeviceSpec> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::import_qemu_disk(&data_dir, request)
}

#[tauri::command]
pub fn import_custom_oci_device(
    state: State<'_, AppState>,
    request: crate::orchestrator::ImportOciRequest,
) -> AppResult<crate::orchestrator::CustomDeviceSpec> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::import_oci_image(&data_dir, request)
}

#[tauri::command]
pub fn remove_custom_device(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let data_dir = supervisor_data_dir(&state)?;
    crate::orchestrator::remove_custom_device(&data_dir, &id)
}
