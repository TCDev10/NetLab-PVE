//! Named lab checkpoints: topology + optional per-node guest `/state` captures.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::Topology;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabSnapshotMeta {
    pub id: String,
    pub name: String,
    pub created_unix_ms: u64,
    pub node_count: usize,
    pub link_count: usize,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabSnapshot {
    pub meta: LabSnapshotMeta,
    pub topology: Topology,
    /// nodeId → raw guest GET /state JSON (best-effort).
    #[serde(default)]
    pub guest_states: std::collections::BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLabSnapshotRequest {
    pub name: String,
    pub topology: Topology,
    #[serde(default)]
    pub guest_states: std::collections::BTreeMap<String, Value>,
    #[serde(default)]
    pub note: Option<String>,
}

fn snapshots_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("lab_snapshots")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').chars().take(40).collect::<String>();
    if s.is_empty() {
        "checkpoint".into()
    } else {
        s
    }
}

pub fn list_lab_snapshots(data_dir: &Path) -> AppResult<Vec<LabSnapshotMeta>> {
    let dir = snapshots_dir(data_dir);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(snap) = serde_json::from_str::<LabSnapshot>(&raw) {
                out.push(snap.meta);
            }
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_unix_ms));
    Ok(out)
}

pub fn create_lab_snapshot(
    data_dir: &Path,
    req: CreateLabSnapshotRequest,
) -> AppResult<LabSnapshotMeta> {
    let dir = snapshots_dir(data_dir);
    fs::create_dir_all(&dir)?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::Message("nome snapshot obbligatorio".into()));
    }
    let id = format!(
        "{}-{}",
        slug(name),
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let meta = LabSnapshotMeta {
        id: id.clone(),
        name: name.into(),
        created_unix_ms: now_ms(),
        node_count: req.topology.nodes.len(),
        link_count: req.topology.links.len(),
        note: req.note,
    };
    let snap = LabSnapshot {
        meta: meta.clone(),
        topology: req.topology,
        guest_states: req.guest_states,
    };
    let path = dir.join(format!("{id}.json"));
    let json =
        serde_json::to_string_pretty(&snap).map_err(|e| AppError::Serialization(e.to_string()))?;
    fs::write(path, json)?;
    Ok(meta)
}

pub fn load_lab_snapshot(data_dir: &Path, id: &str) -> AppResult<LabSnapshot> {
    let safe = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !safe || id.is_empty() {
        return Err(AppError::InvalidPath("id snapshot non valido".into()));
    }
    let path = snapshots_dir(data_dir).join(format!("{id}.json"));
    if !path.is_file() {
        return Err(AppError::InvalidPath(format!("snapshot non trovato: {id}")));
    }
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::CorruptTopology(format!("snapshot: {e}")))
}

pub fn delete_lab_snapshot(data_dir: &Path, id: &str) -> AppResult<()> {
    let snap = load_lab_snapshot(data_dir, id)?;
    let path = snapshots_dir(data_dir).join(format!("{}.json", snap.meta.id));
    fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Topology;
    use tempfile::tempdir;

    #[test]
    fn create_list_restore() {
        let dir = tempdir().unwrap();
        let topo = Topology::empty("Snap Lab");
        let meta = create_lab_snapshot(
            dir.path(),
            CreateLabSnapshotRequest {
                name: "Prima di OSPF".into(),
                topology: topo.clone(),
                guest_states: Default::default(),
                note: Some("checkpoint".into()),
            },
        )
        .unwrap();
        let list = list_lab_snapshots(dir.path()).unwrap();
        assert_eq!(list.len(), 1);
        let loaded = load_lab_snapshot(dir.path(), &meta.id).unwrap();
        assert_eq!(loaded.topology.name, "Snap Lab");
        delete_lab_snapshot(dir.path(), &meta.id).unwrap();
        assert!(list_lab_snapshots(dir.path()).unwrap().is_empty());
    }
}
