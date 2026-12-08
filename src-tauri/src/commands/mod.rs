//! Tauri IPC command handlers.

use std::path::PathBuf;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::models::{EngineState, EngineStatus, Topology};
use crate::state::AppState;
use crate::storage;

/// Return the current hypervisor / engine status (honest `NotInitialized` in Prompt 1).
#[tauri::command]
pub fn get_engine_status(state: State<'_, AppState>) -> AppResult<EngineStatus> {
    let inner = state
        .inner
        .lock()
        .map_err(|_| AppError::Message("stato applicazione bloccato".into()))?;
    Ok(inner.status())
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

    let mut inner = state
        .inner
        .lock()
        .map_err(|_| AppError::Message("stato applicazione bloccato".into()))?;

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

    let mut inner = state
        .inner
        .lock()
        .map_err(|_| AppError::Message("stato applicazione bloccato".into()))?;

    let mut doc = match topology {
        Some(t) => t,
        None => inner
            .topology
            .clone()
            .ok_or(AppError::NoProjectOpen)?,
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

    let mut inner = state
        .inner
        .lock()
        .map_err(|_| AppError::Message("stato applicazione bloccato".into()))?;

    inner.topology = Some(topology.clone());
    inner.project_path = Some(path_buf);
    inner.engine_state = EngineState::NotInitialized;
    inner.engine_message = Some("Motore non inizializzato — hypervisor non avviato".into());

    Ok(topology)
}
