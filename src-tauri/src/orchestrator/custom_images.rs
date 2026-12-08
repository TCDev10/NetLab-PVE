//! Custom QEMU disk / OCI container device catalog importer.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::NodeType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomImageKind {
    QemuDisk,
    OciContainer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomDeviceCategory {
    Router,
    Switch,
    Firewall,
    AppHost,
    Other,
}

impl CustomDeviceCategory {
    pub fn as_catalog_category(self) -> &'static str {
        match self {
            Self::Router | Self::Switch | Self::Firewall => "network",
            Self::AppHost | Self::Other => "end",
        }
    }

    pub fn default_node_type(self) -> NodeType {
        match self {
            Self::Router => NodeType::Router,
            Self::Switch => NodeType::Switch,
            Self::Firewall => NodeType::Firewall,
            Self::AppHost | Self::Other => NodeType::Host,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomDeviceSpec {
    pub id: String,
    pub label: String,
    pub kind: CustomImageKind,
    pub category: CustomDeviceCategory,
    pub node_type: NodeType,
    #[serde(default)]
    pub icon: String,
    /// Absolute path to qcow2/vmdk/img (QEMU) or OCI image ref (Docker).
    pub image_ref: String,
    #[serde(default)]
    pub image_sha256: Option<String>,
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    #[serde(default = "default_nics")]
    pub nic_count: u8,
    #[serde(default = "default_true")]
    pub serial_console: bool,
    #[serde(default)]
    pub notes: Option<String>,
}

fn default_ram() -> u32 {
    512
}
fn default_nics() -> u8 {
    4
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportQemuRequest {
    pub label: String,
    pub category: CustomDeviceCategory,
    pub source_path: String,
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    #[serde(default = "default_nics")]
    pub nic_count: u8,
    #[serde(default = "default_true")]
    pub serial_console: bool,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOciRequest {
    pub label: String,
    /// e.g. nginx:alpine, pihole/pihole, grafana/grafana
    pub image_ref: String,
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    #[serde(default = "default_nics")]
    pub nic_count: u8,
    #[serde(default)]
    pub notes: Option<String>,
}

fn catalog_path(data_dir: &Path) -> PathBuf {
    data_dir.join("custom_devices.json")
}

fn images_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("images").join("custom")
}

pub fn list_custom_devices(data_dir: &Path) -> AppResult<Vec<CustomDeviceSpec>> {
    let path = catalog_path(data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(path)?;
    let list: Vec<CustomDeviceSpec> = serde_json::from_str(&raw)
        .map_err(|e| AppError::CorruptTopology(format!("custom_devices: {e}")))?;
    Ok(list)
}

fn save_catalog(data_dir: &Path, list: &[CustomDeviceSpec]) -> AppResult<()> {
    fs::create_dir_all(data_dir)?;
    let json =
        serde_json::to_string_pretty(list).map_err(|e| AppError::Serialization(e.to_string()))?;
    fs::write(catalog_path(data_dir), json)?;
    Ok(())
}

fn allowed_disk_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("qcow2" | "vmdk" | "img" | "raw" | "qcow")
    )
}

fn sha256_file(path: &Path) -> AppResult<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    use std::io::Read;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn slugify(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "custom".into()
    } else {
        s.chars().take(32).collect()
    }
}

/// Import a licensed/external QEMU disk into the custom catalog (copied under data_dir).
pub fn import_qemu_disk(data_dir: &Path, req: ImportQemuRequest) -> AppResult<CustomDeviceSpec> {
    let src = PathBuf::from(req.source_path.trim());
    if !src.is_file() {
        return Err(AppError::InvalidPath(format!(
            "file immagine non trovato: {}",
            src.display()
        )));
    }
    if !allowed_disk_ext(&src) {
        return Err(AppError::InvalidPath(
            "formato non supportato — usa .qcow2, .vmdk o .img".into(),
        ));
    }
    let dest_dir = images_dir(data_dir);
    fs::create_dir_all(&dest_dir)?;
    let id = format!("custom-{}", Uuid::new_v4().simple());
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("qcow2");
    let dest = dest_dir.join(format!("{id}.{ext}"));
    let tmp = dest.with_extension(format!("{ext}.partial"));
    fs::copy(&src, &tmp)?;
    let sha = sha256_file(&tmp)?;
    let _ = fs::remove_file(&dest);
    fs::rename(&tmp, &dest)?;

    let label = req.label.trim();
    if label.is_empty() {
        let _ = fs::remove_file(&dest);
        return Err(AppError::Message("nome dispositivo obbligatorio".into()));
    }

    let spec = CustomDeviceSpec {
        id: id.clone(),
        label: label.into(),
        kind: CustomImageKind::QemuDisk,
        category: req.category,
        node_type: req.category.default_node_type(),
        icon: match req.category {
            CustomDeviceCategory::Router => "RQ",
            CustomDeviceCategory::Switch => "SQ",
            CustomDeviceCategory::Firewall => "FQ",
            CustomDeviceCategory::AppHost => "AH",
            CustomDeviceCategory::Other => "CQ",
        }
        .into(),
        image_ref: dest.display().to_string(),
        image_sha256: Some(sha),
        ram_mb: req.ram_mb.max(64),
        nic_count: req.nic_count.clamp(1, 16),
        serial_console: req.serial_console,
        notes: req.notes,
    };

    let mut list = list_custom_devices(data_dir)?;
    list.push(spec.clone());
    save_catalog(data_dir, &list)?;
    Ok(spec)
}

/// Register an OCI/Docker image as App Host in the custom catalog.
pub fn import_oci_image(data_dir: &Path, req: ImportOciRequest) -> AppResult<CustomDeviceSpec> {
    let image_ref = req.image_ref.trim();
    if image_ref.is_empty() || !image_ref.contains([':', '/']) {
        // allow short names like "nginx" too
        if image_ref.is_empty() {
            return Err(AppError::Message(
                "specifica un riferimento OCI (es. nginx:alpine)".into(),
            ));
        }
    }
    let label = if req.label.trim().is_empty() {
        image_ref.to_string()
    } else {
        req.label.trim().to_string()
    };
    let id = format!(
        "oci-{}-{}",
        slugify(&label),
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let spec = CustomDeviceSpec {
        id,
        label,
        kind: CustomImageKind::OciContainer,
        category: CustomDeviceCategory::AppHost,
        node_type: NodeType::Host,
        icon: "DK".into(),
        image_ref: image_ref.into(),
        image_sha256: None,
        ram_mb: req.ram_mb.max(64),
        nic_count: req.nic_count.clamp(1, 8),
        serial_console: false,
        notes: req.notes,
    };
    let mut list = list_custom_devices(data_dir)?;
    list.push(spec.clone());
    save_catalog(data_dir, &list)?;
    Ok(spec)
}

pub fn remove_custom_device(data_dir: &Path, id: &str) -> AppResult<()> {
    let mut list = list_custom_devices(data_dir)?;
    let before = list.len();
    if let Some(pos) = list.iter().position(|d| d.id == id) {
        let removed = list.remove(pos);
        if removed.kind == CustomImageKind::QemuDisk {
            let p = PathBuf::from(&removed.image_ref);
            if p.exists() && p.starts_with(images_dir(data_dir)) {
                let _ = fs::remove_file(p);
            }
        }
    }
    if list.len() == before {
        return Err(AppError::Message(format!(
            "dispositivo custom non trovato: {id}"
        )));
    }
    save_catalog(data_dir, &list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn import_qemu_and_list() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("iosv.qcow2");
        fs::write(&src, b"fake-iosv").unwrap();
        let spec = import_qemu_disk(
            dir.path(),
            ImportQemuRequest {
                label: "Cisco IOSv".into(),
                category: CustomDeviceCategory::Router,
                source_path: src.display().to_string(),
                ram_mb: 512,
                nic_count: 4,
                serial_console: true,
                notes: Some("lab license".into()),
            },
        )
        .unwrap();
        assert_eq!(spec.node_type, NodeType::Router);
        assert!(spec.image_sha256.is_some());
        let list = list_custom_devices(dir.path()).unwrap();
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn reject_bad_ext() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("bad.txt");
        fs::write(&src, b"x").unwrap();
        let err = import_qemu_disk(
            dir.path(),
            ImportQemuRequest {
                label: "Bad".into(),
                category: CustomDeviceCategory::Other,
                source_path: src.display().to_string(),
                ram_mb: 256,
                nic_count: 2,
                serial_console: false,
                notes: None,
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn import_oci() {
        let dir = tempdir().unwrap();
        let spec = import_oci_image(
            dir.path(),
            ImportOciRequest {
                label: "Pi-hole".into(),
                image_ref: "pihole/pihole:latest".into(),
                ram_mb: 256,
                nic_count: 1,
                notes: None,
            },
        )
        .unwrap();
        assert_eq!(spec.kind, CustomImageKind::OciContainer);
        assert_eq!(spec.category, CustomDeviceCategory::AppHost);
    }
}
