//! Atomic topology persistence for `.netlab.json` and `.netlab.yaml` files.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::models::Topology;

/// Detected on-disk format of a NetLab topology file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyFormat {
    Json,
    Yaml,
}

impl TopologyFormat {
    pub fn from_path(path: &Path) -> AppResult<Self> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if name.ends_with(".netlab.json") || name.ends_with(".json") {
            Ok(Self::Json)
        } else if name.ends_with(".netlab.yaml")
            || name.ends_with(".netlab.yml")
            || name.ends_with(".yaml")
            || name.ends_with(".yml")
        {
            Ok(Self::Yaml)
        } else {
            Err(AppError::UnsupportedFormat(path.display().to_string()))
        }
    }

    #[must_use]
    #[allow(dead_code)]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Json => ".netlab.json",
            Self::Yaml => ".netlab.yaml",
        }
    }
}

/// Suggested filename for a topology document (used by UI save dialogs / tests).
#[allow(dead_code)]
pub fn suggested_filename(name: &str, format: TopologyFormat) -> String {
    let stem = name
        .trim()
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let stem = if stem.is_empty() {
        "laboratorio".to_string()
    } else {
        stem
    };
    format!("{stem}{}", format.extension())
}

/// Serialize a topology to bytes for the given format.
pub fn serialize_topology(topology: &Topology, format: TopologyFormat) -> AppResult<Vec<u8>> {
    match format {
        TopologyFormat::Json => {
            serde_json::to_vec_pretty(topology).map_err(|e| AppError::Serialization(e.to_string()))
        }
        TopologyFormat::Yaml => serde_yaml::to_string(topology)
            .map(|s| s.into_bytes())
            .map_err(|e| AppError::Serialization(e.to_string())),
    }
}

/// Deserialize a topology from bytes.
pub fn deserialize_topology(bytes: &[u8], format: TopologyFormat) -> AppResult<Topology> {
    match format {
        TopologyFormat::Json => serde_json::from_slice(bytes).map_err(AppError::from),
        TopologyFormat::Yaml => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| AppError::CorruptTopology(format!("UTF-8 non valido: {e}")))?;
            serde_yaml::from_str(text).map_err(AppError::from)
        }
    }
}

/// Atomically write `data` to `path` via temp file + rename.
///
/// On Windows, the destination is removed first when needed because
/// `rename` cannot overwrite an existing file.
pub fn atomic_write(path: &Path, data: &[u8]) -> AppResult<()> {
    if path.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("percorso vuoto".into()));
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::InvalidPath(path.display().to_string()))?;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let temp_path: PathBuf = parent.join(format!(".{}.{}.tmp", file_name, std::process::id()));

    {
        let mut file = File::create(&temp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
    }

    if path.exists() {
        fs::remove_file(path)?;
    }

    fs::rename(&temp_path, path).map_err(|e| {
        let _ = fs::remove_file(&temp_path);
        AppError::Io(format!(
            "rename atomico fallito da {} a {}: {e}",
            temp_path.display(),
            path.display()
        ))
    })?;

    Ok(())
}

/// Save a topology document to disk using the format inferred from the path.
pub fn save_topology(path: &Path, topology: &Topology) -> AppResult<()> {
    let format = TopologyFormat::from_path(path)?;
    let bytes = serialize_topology(topology, format)?;
    atomic_write(path, &bytes)
}

/// Load a topology document from disk.
pub fn load_topology(path: &Path) -> AppResult<Topology> {
    if !path.exists() {
        return Err(AppError::Io(format!(
            "file non trovato: {}",
            path.display()
        )));
    }
    let format = TopologyFormat::from_path(path)?;
    let bytes = fs::read(path)?;
    deserialize_topology(&bytes, format)
}

pub mod builtin_labs;
pub mod yaml_iac;

pub use builtin_labs::{list_builtin_labs, load_builtin_lab, BuiltinLabInfo};
pub use yaml_iac::{export_yaml_iac, import_yaml_iac, serialize_yaml_iac};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        Interface, Link, LinkDegradation, LinkType, MediaType, MloLink, Node, NodeType, Position,
        ServiceConfig, ServiceType, Topology, WirelessBand, WirelessParams, WirelessSecurity,
        WirelessStandard,
    };
    use serde_json::json;
    use tempfile::tempdir;

    fn sample_topology_with_wifi7_mlo() -> Topology {
        let mut topology = Topology::empty("Lab Wi-Fi 7 MLO");
        topology.metadata.description = Some("Topologia di test cablata + Wi-Fi 7 MLO".into());
        topology.metadata.tags = vec!["wifi7".into(), "mlo".into(), "wired".into()];

        let ap = Node {
            id: "node-ap-1".into(),
            name: "AP-WiFi7".into(),
            node_type: NodeType::AccessPoint,
            position: Position { x: 120.0, y: 80.0 },
            interfaces: vec![
                Interface::ethernet("iface-ap-eth0", "eth0"),
                Interface::wireless("iface-ap-wlan0", "wlan0"),
            ],
            services: vec![ServiceConfig {
                id: "svc-dhcp".into(),
                name: "DHCP AP".into(),
                service_type: ServiceType::Dhcp,
                enabled: true,
                config: json!({ "pool": "192.168.10.0/24" }),
            }],
            wireless: Some(WirelessParams {
                ssid: "NetLab-WiFi7".into(),
                band: WirelessBand::Band6,
                channel: 37,
                width_mhz: 160,
                standard: WirelessStandard::Wifi7,
                mlo_enabled: true,
                mlo_links: vec![
                    MloLink {
                        band: WirelessBand::Band5,
                        channel: 36,
                        width_mhz: 80,
                    },
                    MloLink {
                        band: WirelessBand::Band6,
                        channel: 37,
                        width_mhz: 160,
                    },
                ],
                tx_power_dbm: 20.0,
                security: WirelessSecurity::Wpa3Sae,
            }),
            physical: None,
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        };

        let host = Node {
            id: "node-pc-1".into(),
            name: "PC-Client".into(),
            node_type: NodeType::Host,
            position: Position { x: 320.0, y: 80.0 },
            interfaces: vec![
                Interface {
                    id: "iface-pc-eth0".into(),
                    name: "eth0".into(),
                    mac: Some("52:54:00:12:34:56".into()),
                    ipv4: Some("192.168.1.10/24".into()),
                    ipv6: None,
                    media: MediaType::Ethernet,
                    enabled: true,
                    mtu: 1500,
                },
                Interface::wireless("iface-pc-wlan0", "wlan0"),
            ],
            services: Vec::new(),
            wireless: Some(WirelessParams {
                ssid: "NetLab-WiFi7".into(),
                band: WirelessBand::Band6,
                channel: 37,
                width_mhz: 160,
                standard: WirelessStandard::Wifi7,
                mlo_enabled: true,
                mlo_links: vec![
                    MloLink {
                        band: WirelessBand::Band5,
                        channel: 36,
                        width_mhz: 80,
                    },
                    MloLink {
                        band: WirelessBand::Band6,
                        channel: 37,
                        width_mhz: 160,
                    },
                ],
                tx_power_dbm: 15.0,
                security: WirelessSecurity::Wpa3Sae,
            }),
            physical: None,
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        };

        let switch = Node {
            id: "node-sw-1".into(),
            name: "SW-Core".into(),
            node_type: NodeType::Switch,
            position: Position { x: 120.0, y: 220.0 },
            interfaces: vec![
                Interface::ethernet("iface-sw-eth0", "eth0"),
                Interface::ethernet("iface-sw-eth1", "eth1"),
            ],
            services: Vec::new(),
            wireless: None,
            physical: None,
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        };

        topology.nodes = vec![ap, host, switch];
        topology.links = vec![
            Link {
                id: "link-wired-1".into(),
                source_node_id: "node-ap-1".into(),
                source_interface_id: "iface-ap-eth0".into(),
                target_node_id: "node-sw-1".into(),
                target_interface_id: "iface-sw-eth0".into(),
                link_type: LinkType::Wired,
                degradation: Some(LinkDegradation {
                    latency_ms: 1.5,
                    jitter_ms: 0.2,
                    packet_loss_percent: 0.0,
                    bandwidth_mbps: Some(1000.0),
                    corruption_percent: 0.0,
                }),
                negotiated_speed_mbps: Some(1000),
            },
            Link {
                id: "link-wifi-1".into(),
                source_node_id: "node-ap-1".into(),
                source_interface_id: "iface-ap-wlan0".into(),
                target_node_id: "node-pc-1".into(),
                target_interface_id: "iface-pc-wlan0".into(),
                link_type: LinkType::Wireless,
                degradation: Some(LinkDegradation {
                    latency_ms: 8.0,
                    jitter_ms: 2.0,
                    packet_loss_percent: 0.5,
                    bandwidth_mbps: Some(2400.0),
                    corruption_percent: 0.01,
                }),
                negotiated_speed_mbps: Some(2400),
            },
        ];

        topology
    }

    #[test]
    fn json_roundtrip_preserves_wired_and_wifi7_mlo() {
        let original = sample_topology_with_wifi7_mlo();
        let bytes = serialize_topology(&original, TopologyFormat::Json).expect("serialize json");
        let restored =
            deserialize_topology(&bytes, TopologyFormat::Json).expect("deserialize json");

        assert_eq!(restored.name, original.name);
        assert_eq!(restored.nodes.len(), 3);
        assert_eq!(restored.links.len(), 2);

        let ap = restored
            .nodes
            .iter()
            .find(|n| n.id == "node-ap-1")
            .expect("AP node");
        let wireless = ap.wireless.as_ref().expect("AP wireless params");
        assert_eq!(wireless.standard, WirelessStandard::Wifi7);
        assert!(wireless.mlo_enabled);
        assert_eq!(wireless.mlo_links.len(), 2);
        assert_eq!(wireless.mlo_links[0].band, WirelessBand::Band5);
        assert_eq!(wireless.mlo_links[1].band, WirelessBand::Band6);

        let wired = restored
            .links
            .iter()
            .find(|l| l.id == "link-wired-1")
            .expect("wired link");
        assert_eq!(wired.link_type, LinkType::Wired);
        assert!(wired.degradation.is_some());
    }

    #[test]
    fn yaml_roundtrip_preserves_topology() {
        let original = sample_topology_with_wifi7_mlo();
        let bytes = serialize_topology(&original, TopologyFormat::Yaml).expect("serialize yaml");
        let restored =
            deserialize_topology(&bytes, TopologyFormat::Yaml).expect("deserialize yaml");
        assert_eq!(restored.nodes.len(), original.nodes.len());
        assert_eq!(restored.links.len(), original.links.len());
        assert_eq!(restored.id, original.id);
    }

    #[test]
    fn atomic_save_and_load_json_and_yaml() {
        let dir = tempdir().expect("tempdir");
        let topology = sample_topology_with_wifi7_mlo();

        let json_path = dir.path().join("lab.netlab.json");
        save_topology(&json_path, &topology).expect("save json");
        let loaded_json = load_topology(&json_path).expect("load json");
        assert_eq!(loaded_json.nodes.len(), 3);

        let yaml_path = dir.path().join("lab.netlab.yaml");
        save_topology(&yaml_path, &topology).expect("save yaml");
        let loaded_yaml = load_topology(&yaml_path).expect("load yaml");
        assert_eq!(loaded_yaml.links.len(), 2);

        // Overwrite existing file atomically and verify integrity.
        let mut updated = loaded_json;
        updated.name = "Lab aggiornato".into();
        save_topology(&json_path, &updated).expect("overwrite json");
        let reloaded = load_topology(&json_path).expect("reload json");
        assert_eq!(reloaded.name, "Lab aggiornato");
    }

    #[test]
    fn corrupt_json_returns_structured_error() {
        let err =
            deserialize_topology(b"{ not valid", TopologyFormat::Json).expect_err("must fail");
        assert_eq!(err.code(), "corrupt_topology");
    }

    #[test]
    fn format_extension_and_engine_defaults() {
        assert_eq!(TopologyFormat::Json.extension(), ".netlab.json");
        assert_eq!(TopologyFormat::Yaml.extension(), ".netlab.yaml");
        assert_eq!(
            suggested_filename("Lab Demo", TopologyFormat::Json),
            "Lab Demo.netlab.json"
        );
        let status = crate::models::EngineStatus::not_initialized();
        assert_eq!(status.state, crate::models::EngineState::NotInitialized);
        assert!(!status.project_open);
    }
}
