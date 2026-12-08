//! Built-in guided lab library shipped under `resources/builtin-labs/`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::Topology;
use crate::storage::yaml_iac::{declarative_to_topology, DeclarativeLab};

/// Catalog entry shown in the gallery modal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinLabInfo {
    pub id: String,
    pub filename: String,
    pub name: String,
    pub description: String,
    pub level: String,
    pub node_count: usize,
    pub tags: Vec<String>,
}

const EXPECTED_FILES: &[&str] = &[
    "01-vlan-intervlan.netlab.yaml",
    "02-wifi7-wlc-roaming.netlab.yaml",
    "03-ospf-rstp-lacp.netlab.yaml",
    "04-firewall-ipsec-suricata.netlab.yaml",
    "05-vxlan-bgp-evpn.netlab.yaml",
    "06-voip-5g-iot.netlab.yaml",
];

fn level_for_id(id: &str) -> &'static str {
    match id {
        "01" => "Base",
        "02" | "03" => "Intermedio",
        "04" => "Avanzato",
        "05" => "Expert",
        "06" => "Completo",
        _ => "Guidato",
    }
}

/// Resolve `resources/builtin-labs` for tests, dev and bundled builds.
pub fn builtin_labs_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("NETLAB_BUILTIN_LABS") {
        return PathBuf::from(override_dir);
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/builtin-labs");
    if manifest.is_dir() {
        return manifest;
    }
    PathBuf::from("resources/builtin-labs")
}

pub fn resolve_builtin_labs_dir(resource_root: Option<&Path>) -> PathBuf {
    if let Some(root) = resource_root {
        let candidate = root.join("resources/builtin-labs");
        if candidate.is_dir() {
            return candidate;
        }
        let nested = root.join("builtin-labs");
        if nested.is_dir() {
            return nested;
        }
    }
    builtin_labs_dir()
}

fn parse_lab_file(path: &Path) -> AppResult<(DeclarativeLab, Topology)> {
    let text = fs::read_to_string(path)?;
    let lab: DeclarativeLab = serde_yaml::from_str(&text).map_err(AppError::from)?;
    let topo = declarative_to_topology(&lab)?;
    Ok((lab, topo))
}

pub fn list_builtin_labs(resource_root: Option<&Path>) -> AppResult<Vec<BuiltinLabInfo>> {
    let dir = resolve_builtin_labs_dir(resource_root);
    if !dir.is_dir() {
        return Err(AppError::InvalidPath(format!(
            "directory laboratori integrati assente: {}",
            dir.display()
        )));
    }
    let mut out = Vec::new();
    for filename in EXPECTED_FILES {
        let path = dir.join(filename);
        if !path.is_file() {
            return Err(AppError::InvalidPath(format!(
                "laboratorio integrato mancante: {filename}"
            )));
        }
        let (lab, topo) = parse_lab_file(&path)?;
        let id = filename.chars().take(2).collect::<String>();
        out.push(BuiltinLabInfo {
            id: id.clone(),
            filename: (*filename).into(),
            name: lab.name,
            description: lab
                .metadata
                .as_ref()
                .and_then(|m| m.description.clone())
                .unwrap_or_default(),
            level: level_for_id(&id).into(),
            node_count: topo.nodes.len(),
            tags: lab.metadata.map(|m| m.tags).unwrap_or_default(),
        });
    }
    Ok(out)
}

pub fn load_builtin_lab(resource_root: Option<&Path>, id_or_filename: &str) -> AppResult<Topology> {
    let dir = resolve_builtin_labs_dir(resource_root);
    let needle = id_or_filename.trim();
    let filename = EXPECTED_FILES
        .iter()
        .find(|f| {
            *f == &needle
                || f.starts_with(needle)
                || f.strip_suffix(".netlab.yaml")
                    .is_some_and(|stem| stem == needle)
        })
        .ok_or_else(|| {
            AppError::InvalidPath(format!("laboratorio integrato sconosciuto: {needle}"))
        })?;
    let path = dir.join(filename);
    let (_lab, topo) = parse_lab_file(&path)?;
    Ok(topo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_builtin_labs_parse_and_validate() {
        let list = list_builtin_labs(None).expect("builtin labs must parse");
        assert_eq!(list.len(), EXPECTED_FILES.len());
        assert_eq!(list[0].id, "01");
        assert_eq!(list[5].id, "06");
        for info in &list {
            let topo = load_builtin_lab(None, &info.filename).unwrap();
            assert_eq!(topo.nodes.len(), info.node_count);
            assert!(!topo.nodes.is_empty());
            assert!(topo.nodes.len() >= 4);
        }
    }
}
