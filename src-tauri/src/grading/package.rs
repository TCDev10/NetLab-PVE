//! Activity package (`.nlpka.json` / `.nlpka.yaml`) — Packet Tracer `.pka` equivalent.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::grading::password::{hash_password, verify_password};
use crate::grading::rules::ActivityRule;
use crate::models::Topology;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UiLockFlags {
    #[serde(default)]
    pub hide_config_tab: bool,
    #[serde(default)]
    pub hide_desktop_tab: bool,
    #[serde(default)]
    pub hide_services_tab: bool,
    #[serde(default)]
    pub lock_topology_edit: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityMetadata {
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// HTML or Markdown exercise brief.
    #[serde(default)]
    pub instructions: String,
    /// Optional countdown timer in minutes (student mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_minutes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPackage {
    pub id: String,
    pub version: String,
    pub metadata: ActivityMetadata,
    pub ui_locks: UiLockFlags,
    /// SHA-256 salted teacher password hash (`sha256:salt:hash`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teacher_password_hash: Option<String>,
    pub initial_topology: Topology,
    #[serde(default)]
    pub rules: Vec<ActivityRule>,
}

impl ActivityPackage {
    pub fn new(title: impl Into<String>, initial: Topology) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            version: "1.0".into(),
            metadata: ActivityMetadata {
                title: title.into(),
                author: String::new(),
                description: String::new(),
                instructions: String::new(),
                timer_minutes: None,
            },
            ui_locks: UiLockFlags::default(),
            teacher_password_hash: None,
            initial_topology: initial,
            rules: Vec::new(),
        }
    }

    pub fn set_password(&mut self, plain: &str) {
        if plain.is_empty() {
            self.teacher_password_hash = None;
        } else {
            self.teacher_password_hash = Some(hash_password(plain));
        }
    }

    pub fn unlock(&self, plain: &str) -> AppResult<bool> {
        match &self.teacher_password_hash {
            None => Ok(true),
            Some(h) => verify_password(plain, h),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityFormat {
    Json,
    Yaml,
}

impl ActivityFormat {
    pub fn from_path(path: &Path) -> AppResult<Self> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.ends_with(".nlpka.json") || name.ends_with(".json") {
            Ok(Self::Json)
        } else if name.ends_with(".nlpka.yaml")
            || name.ends_with(".nlpka.yml")
            || name.ends_with(".yaml")
            || name.ends_with(".yml")
        {
            Ok(Self::Yaml)
        } else {
            Err(AppError::UnsupportedFormat(path.display().to_string()))
        }
    }
}

pub fn save_activity_package(path: &Path, pkg: &ActivityPackage) -> AppResult<()> {
    let format = ActivityFormat::from_path(path)?;
    let bytes = match format {
        ActivityFormat::Json => {
            serde_json::to_vec_pretty(pkg).map_err(|e| AppError::Serialization(e.to_string()))?
        }
        ActivityFormat::Yaml => serde_yaml::to_string(pkg)
            .map(|s| s.into_bytes())
            .map_err(|e| AppError::Serialization(e.to_string()))?,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_activity_package(path: &Path) -> AppResult<ActivityPackage> {
    let format = ActivityFormat::from_path(path)?;
    let bytes = fs::read(path)?;
    match format {
        ActivityFormat::Json => serde_json::from_slice(&bytes).map_err(AppError::from),
        ActivityFormat::Yaml => {
            let text = std::str::from_utf8(&bytes)
                .map_err(|e| AppError::CorruptTopology(format!("UTF-8: {e}")))?;
            serde_yaml::from_str(text).map_err(AppError::from)
        }
    }
}
