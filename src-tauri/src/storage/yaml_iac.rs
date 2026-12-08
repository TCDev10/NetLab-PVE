//! Declarative Containerlab-style YAML (`.netlab.yaml` IaC) — human-readable, Git-friendly.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{
    Interface, Link, LinkDegradation, LinkType, MediaType, MloLink, Node, NodeType, Position,
    ServiceConfig, ServiceType, Topology, TopologyMetadata, WirelessBand, WirelessParams,
    WirelessSecurity, WirelessStandard,
};
use crate::storage::atomic_write;

pub const IAC_VERSION: &str = "1.1";

/// Root declarative lab document (sorted maps → deterministic diffs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeLab {
    pub version: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<DeclarativeMetadata>,
    #[serde(default)]
    pub nodes: Vec<DeclarativeNode>,
    #[serde(default)]
    pub links: Vec<DeclarativeLink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wireless_networks: Vec<DeclarativeWireless>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<DeclarativeService>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DeclarativeMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeNode {
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<DeclarativePosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interfaces: Vec<DeclarativeInterface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<DeclarativeRoute>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<DeclarativeService>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireless: Option<DeclarativeWirelessParams>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeInterface {
    pub name: String,
    #[serde(default = "default_media")]
    pub media: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv4: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(default = "default_mtu")]
    pub mtu: u16,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_media() -> String {
    "ethernet".into()
}
fn default_mtu() -> u16 {
    1500
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarativeRoute {
    pub destination: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeService {
    #[serde(rename = "type")]
    pub service_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeWireless {
    pub ssid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ap: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<String>,
    #[serde(flatten)]
    pub params: DeclarativeWirelessParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeWirelessParams {
    #[serde(default = "default_band")]
    pub band: String,
    #[serde(default = "default_channel")]
    pub channel: u16,
    #[serde(default = "default_width")]
    pub width_mhz: u16,
    #[serde(default = "default_standard")]
    pub standard: String,
    #[serde(default)]
    pub mlo_enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mlo_links: Vec<DeclarativeMloLink>,
    #[serde(default = "default_tx")]
    pub tx_power_dbm: f64,
    #[serde(default = "default_security")]
    pub security: String,
}

fn default_band() -> String {
    "band6".into()
}
fn default_channel() -> u16 {
    37
}
fn default_width() -> u16 {
    160
}
fn default_standard() -> String {
    "wifi7".into()
}
fn default_tx() -> f64 {
    20.0
}
fn default_security() -> String {
    "wpa3_sae".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarativeMloLink {
    pub band: String,
    pub channel: u16,
    pub width_mhz: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeLink {
    /// `NodeName:iface` endpoints (exactly two).
    pub endpoints: Vec<String>,
    #[serde(default = "default_link_type", rename = "type")]
    pub link_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degradation: Option<DeclarativeDegradation>,
}

fn default_link_type() -> String {
    "wired".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclarativeDegradation {
    #[serde(default)]
    pub latency_ms: f64,
    #[serde(default)]
    pub jitter_ms: f64,
    #[serde(default)]
    pub packet_loss_percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bandwidth_mbps: Option<f64>,
    #[serde(default)]
    pub corruption_percent: f64,
}

/// Convert runtime Topology → sorted declarative document.
pub fn topology_to_declarative(topo: &Topology) -> DeclarativeLab {
    let mut nodes: Vec<DeclarativeNode> = topo
        .nodes
        .iter()
        .map(|n| {
            let mut ifaces: Vec<DeclarativeInterface> = n
                .interfaces
                .iter()
                .map(|i| DeclarativeInterface {
                    name: i.name.clone(),
                    media: media_str(&i.media).into(),
                    ipv4: i.ipv4.clone(),
                    ipv6: i.ipv6.clone(),
                    mac: i.mac.clone(),
                    mtu: i.mtu,
                    enabled: i.enabled,
                })
                .collect();
            ifaces.sort_by(|a, b| a.name.cmp(&b.name));

            let mut services: Vec<DeclarativeService> = n
                .services
                .iter()
                .map(|s| DeclarativeService {
                    service_type: service_type_str(&s.service_type).into(),
                    name: Some(s.name.clone()),
                    node: Some(n.name.clone()),
                    enabled: s.enabled,
                    config: if s.config.is_null() {
                        None
                    } else {
                        Some(s.config.clone())
                    },
                })
                .collect();
            services.sort_by(|a, b| {
                a.service_type
                    .cmp(&b.service_type)
                    .then_with(|| a.name.cmp(&b.name))
            });

            DeclarativeNode {
                name: n.name.clone(),
                node_type: node_type_str(&n.node_type).into(),
                id: Some(n.id.clone()),
                position: Some(DeclarativePosition {
                    x: n.position.x,
                    y: n.position.y,
                }),
                interfaces: ifaces,
                routes: Vec::new(),
                services,
                wireless: n.wireless.as_ref().map(wireless_to_decl),
            }
        })
        .collect();
    nodes.sort_by(|a, b| a.name.cmp(&b.name));

    let name_by_id: BTreeMap<&str, &str> = topo
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.name.as_str()))
        .collect();
    let iface_by_id: BTreeMap<&str, &str> = topo
        .nodes
        .iter()
        .flat_map(|n| {
            n.interfaces
                .iter()
                .map(|i| (i.id.as_str(), i.name.as_str()))
        })
        .collect();

    let mut links: Vec<DeclarativeLink> = topo
        .links
        .iter()
        .map(|l| {
            let s_name = name_by_id
                .get(l.source_node_id.as_str())
                .copied()
                .unwrap_or(l.source_node_id.as_str());
            let t_name = name_by_id
                .get(l.target_node_id.as_str())
                .copied()
                .unwrap_or(l.target_node_id.as_str());
            let s_if = iface_by_id
                .get(l.source_interface_id.as_str())
                .copied()
                .unwrap_or(l.source_interface_id.as_str());
            let t_if = iface_by_id
                .get(l.target_interface_id.as_str())
                .copied()
                .unwrap_or(l.target_interface_id.as_str());
            let mut endpoints = vec![format!("{s_name}:{s_if}"), format!("{t_name}:{t_if}")];
            endpoints.sort();
            DeclarativeLink {
                endpoints,
                link_type: link_type_str(&l.link_type).into(),
                id: Some(l.id.clone()),
                degradation: l.degradation.as_ref().map(|d| DeclarativeDegradation {
                    latency_ms: d.latency_ms,
                    jitter_ms: d.jitter_ms,
                    packet_loss_percent: d.packet_loss_percent,
                    bandwidth_mbps: d.bandwidth_mbps,
                    corruption_percent: d.corruption_percent,
                }),
            }
        })
        .collect();
    links.sort_by(|a, b| {
        a.endpoints
            .join("|")
            .cmp(&b.endpoints.join("|"))
            .then_with(|| a.link_type.cmp(&b.link_type))
    });

    let mut wireless_networks: Vec<DeclarativeWireless> = topo
        .nodes
        .iter()
        .filter(|n| matches!(n.node_type, NodeType::AccessPoint))
        .filter_map(|ap| {
            let w = ap.wireless.as_ref()?;
            let stations: Vec<String> = topo
                .links
                .iter()
                .filter(|l| matches!(l.link_type, LinkType::Wireless))
                .filter_map(|l| {
                    if l.source_node_id == ap.id {
                        name_by_id
                            .get(l.target_node_id.as_str())
                            .map(|s| (*s).to_string())
                    } else if l.target_node_id == ap.id {
                        name_by_id
                            .get(l.source_node_id.as_str())
                            .map(|s| (*s).to_string())
                    } else {
                        None
                    }
                })
                .collect();
            Some(DeclarativeWireless {
                ssid: w.ssid.clone(),
                ap: Some(ap.name.clone()),
                stations,
                params: wireless_to_decl(w),
            })
        })
        .collect();
    wireless_networks.sort_by(|a, b| a.ssid.cmp(&b.ssid).then_with(|| a.ap.cmp(&b.ap)));

    let mut services: Vec<DeclarativeService> = nodes
        .iter()
        .flat_map(|n| n.services.iter().cloned())
        .collect();
    services.sort_by(|a, b| {
        a.node
            .cmp(&b.node)
            .then_with(|| a.service_type.cmp(&b.service_type))
    });

    DeclarativeLab {
        version: IAC_VERSION.into(),
        name: topo.name.clone(),
        metadata: Some(DeclarativeMetadata {
            author: topo.metadata.author.clone(),
            description: topo.metadata.description.clone(),
            tags: {
                let mut t = topo.metadata.tags.clone();
                t.sort();
                t
            },
        }),
        nodes,
        links,
        wireless_networks,
        services,
    }
}

/// Parse declarative lab → runtime Topology (stable ids when provided).
pub fn declarative_to_topology(lab: &DeclarativeLab) -> AppResult<Topology> {
    let mut topo = Topology::empty(lab.name.clone());
    if let Some(meta) = &lab.metadata {
        topo.metadata = TopologyMetadata {
            author: meta.author.clone(),
            description: meta.description.clone(),
            tags: meta.tags.clone(),
        };
    }

    let mut nodes = Vec::new();
    for (idx, dn) in lab.nodes.iter().enumerate() {
        let id = dn
            .id
            .clone()
            .unwrap_or_else(|| format!("node-{}-{}", slug(&dn.name), idx));
        let node_type = parse_node_type(&dn.node_type)?;
        let position = dn
            .position
            .as_ref()
            .map(|p| Position { x: p.x, y: p.y })
            .unwrap_or(Position {
                x: 80.0 + (idx as f64) * 140.0,
                y: 120.0,
            });
        let interfaces: Vec<Interface> = if dn.interfaces.is_empty() {
            vec![Interface::ethernet(format!("{id}-eth0"), "eth0")]
        } else {
            dn.interfaces
                .iter()
                .enumerate()
                .map(|(i, iface)| Interface {
                    id: format!("{id}-if-{i}"),
                    name: iface.name.clone(),
                    mac: iface.mac.clone(),
                    ipv4: iface.ipv4.clone(),
                    ipv6: iface.ipv6.clone(),
                    media: parse_media(&iface.media),
                    enabled: iface.enabled,
                    mtu: iface.mtu,
                })
                .collect()
        };
        let mut services: Vec<ServiceConfig> = dn
            .services
            .iter()
            .enumerate()
            .map(|(i, s)| ServiceConfig {
                id: format!("{id}-svc-{i}"),
                name: s.name.clone().unwrap_or_else(|| s.service_type.clone()),
                service_type: parse_service_type(&s.service_type),
                enabled: s.enabled,
                config: s.config.clone().unwrap_or(Value::Null),
            })
            .collect();
        // Top-level services targeting this node.
        for (i, s) in lab.services.iter().enumerate() {
            if s.node.as_deref() == Some(dn.name.as_str()) {
                services.push(ServiceConfig {
                    id: format!("{id}-topsvc-{i}"),
                    name: s.name.clone().unwrap_or_else(|| s.service_type.clone()),
                    service_type: parse_service_type(&s.service_type),
                    enabled: s.enabled,
                    config: s.config.clone().unwrap_or(Value::Null),
                });
            }
        }
        let wireless = lab
            .wireless_networks
            .iter()
            .find(|w| w.ap.as_deref() == Some(dn.name.as_str()))
            .map(|w| {
                let mut p = decl_to_wireless(&w.params);
                p.ssid = w.ssid.clone();
                p
            })
            .or_else(|| {
                dn.wireless.as_ref().map(|w| {
                    let mut p = decl_to_wireless(w);
                    if p.ssid.is_empty() {
                        p.ssid = dn.name.clone();
                    }
                    p
                })
            });

        let is_peer = matches!(node_type, NodeType::MultiuserPeer);
        nodes.push(Node {
            id,
            name: dn.name.clone(),
            node_type,
            position,
            interfaces,
            services,
            wireless,
            physical: None,
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: if is_peer {
                Some(crate::models::MultiuserPeerConfig::default())
            } else {
                None
            },
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        });
    }
    // Stable alphabetical order in memory as well.
    nodes.sort_by(|a, b| a.name.cmp(&b.name));
    topo.nodes = nodes;

    let node_by_name: BTreeMap<String, &Node> =
        topo.nodes.iter().map(|n| (n.name.clone(), n)).collect();

    let mut links = Vec::new();
    for (idx, dl) in lab.links.iter().enumerate() {
        if dl.endpoints.len() != 2 {
            return Err(AppError::CorruptTopology(format!(
                "link #{} deve avere 2 endpoints",
                idx
            )));
        }
        let (a_node, a_if) = parse_endpoint(&dl.endpoints[0])?;
        let (b_node, b_if) = parse_endpoint(&dl.endpoints[1])?;
        let na = node_by_name
            .get(a_node)
            .ok_or_else(|| AppError::CorruptTopology(format!("nodo sconosciuto '{a_node}'")))?;
        let nb = node_by_name
            .get(b_node)
            .ok_or_else(|| AppError::CorruptTopology(format!("nodo sconosciuto '{b_node}'")))?;
        let ia = na
            .interfaces
            .iter()
            .find(|i| i.name == a_if)
            .ok_or_else(|| {
                AppError::CorruptTopology(format!("interfaccia {a_node}:{a_if} assente"))
            })?;
        let ib = nb
            .interfaces
            .iter()
            .find(|i| i.name == b_if)
            .ok_or_else(|| {
                AppError::CorruptTopology(format!("interfaccia {b_node}:{b_if} assente"))
            })?;
        links.push(Link {
            id: dl
                .id
                .clone()
                .unwrap_or_else(|| format!("link-{}-{}", slug(a_node), slug(b_node))),
            source_node_id: na.id.clone(),
            source_interface_id: ia.id.clone(),
            target_node_id: nb.id.clone(),
            target_interface_id: ib.id.clone(),
            link_type: parse_link_type(&dl.link_type),
            degradation: dl.degradation.as_ref().map(|d| LinkDegradation {
                latency_ms: d.latency_ms,
                jitter_ms: d.jitter_ms,
                packet_loss_percent: d.packet_loss_percent,
                bandwidth_mbps: d.bandwidth_mbps,
                corruption_percent: d.corruption_percent,
            }),
            negotiated_speed_mbps: dl
                .degradation
                .as_ref()
                .and_then(|d| d.bandwidth_mbps.map(|b| b as u64)),
        });
    }
    // Wireless networks → ensure wireless links exist.
    for wn in &lab.wireless_networks {
        let Some(ap_name) = wn.ap.as_ref() else {
            continue;
        };
        let Some(ap) = node_by_name.get(ap_name) else {
            continue;
        };
        let ap_wlan = ap
            .interfaces
            .iter()
            .find(|i| matches!(i.media, MediaType::Wireless))
            .or_else(|| ap.interfaces.first());
        let Some(ap_wlan) = ap_wlan else {
            continue;
        };
        for st_name in &wn.stations {
            let Some(st) = node_by_name.get(st_name) else {
                continue;
            };
            let st_wlan = st
                .interfaces
                .iter()
                .find(|i| matches!(i.media, MediaType::Wireless))
                .or_else(|| st.interfaces.first());
            let Some(st_wlan) = st_wlan else {
                continue;
            };
            let already = links.iter().any(|l| {
                (l.source_node_id == ap.id && l.target_node_id == st.id)
                    || (l.source_node_id == st.id && l.target_node_id == ap.id)
            });
            if already {
                continue;
            }
            links.push(Link {
                id: format!("wifi-{}-{}", slug(ap_name), slug(st_name)),
                source_node_id: ap.id.clone(),
                source_interface_id: ap_wlan.id.clone(),
                target_node_id: st.id.clone(),
                target_interface_id: st_wlan.id.clone(),
                link_type: LinkType::Wireless,
                degradation: None,
                negotiated_speed_mbps: None,
            });
        }
    }
    links.sort_by(|a, b| a.id.cmp(&b.id));
    topo.links = links;
    topo.id = Uuid::new_v4().to_string();
    topo.touch();
    Ok(topo)
}

pub fn export_yaml_iac(path: &Path, topo: &Topology) -> AppResult<()> {
    let lab = topology_to_declarative(topo);
    let text = serde_yaml::to_string(&lab).map_err(|e| AppError::Serialization(e.to_string()))?;
    atomic_write(path, text.as_bytes())
}

pub fn import_yaml_iac(path: &Path) -> AppResult<Topology> {
    let text = fs::read_to_string(path)?;
    let lab: DeclarativeLab = serde_yaml::from_str(&text).map_err(AppError::from)?;
    declarative_to_topology(&lab)
}

pub fn serialize_yaml_iac(topo: &Topology) -> AppResult<String> {
    let lab = topology_to_declarative(topo);
    serde_yaml::to_string(&lab).map_err(|e| AppError::Serialization(e.to_string()))
}

fn parse_endpoint(ep: &str) -> AppResult<(&str, &str)> {
    let (n, i) = ep.split_once(':').ok_or_else(|| {
        AppError::CorruptTopology(format!(
            "endpoint '{ep}' non valido (atteso NomeNodo:interfaccia)"
        ))
    })?;
    Ok((n.trim(), i.trim()))
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn node_type_str(t: &NodeType) -> &'static str {
    match t {
        NodeType::Router => "router",
        NodeType::Switch => "switch",
        NodeType::Host => "host",
        NodeType::AccessPoint => "access_point",
        NodeType::Server => "server",
        NodeType::Firewall => "firewall",
        NodeType::Cloud => "cloud",
        NodeType::IotMcu => "iot_mcu",
        NodeType::IotSbc => "iot_sbc",
        NodeType::Sensor => "sensor",
        NodeType::Actuator => "actuator",
        NodeType::FtthOlt => "ftth_olt",
        NodeType::FtthOnt => "ftth_ont",
        NodeType::MultiuserPeer => "multiuser_peer",
        NodeType::Wlc => "wlc",
        NodeType::IpPhone => "ip_phone",
        NodeType::CellTower => "cell_tower",
        NodeType::CentralOffice => "central_office",
    }
}

fn parse_node_type(s: &str) -> AppResult<NodeType> {
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "router" => NodeType::Router,
        "switch" | "switch_l2" | "switch_l3" => NodeType::Switch,
        "host" | "pc" | "laptop" => NodeType::Host,
        "access_point" | "ap" | "ap_wifi7" | "lap" => NodeType::AccessPoint,
        "server" => NodeType::Server,
        "firewall" => NodeType::Firewall,
        "cloud" => NodeType::Cloud,
        "iot_mcu" | "mcu" => NodeType::IotMcu,
        "iot_sbc" | "sbc" => NodeType::IotSbc,
        "sensor" => NodeType::Sensor,
        "actuator" => NodeType::Actuator,
        "ftth_olt" | "olt" => NodeType::FtthOlt,
        "ftth_ont" | "ont" => NodeType::FtthOnt,
        "multiuser_peer" | "multiuser" | "peer" => NodeType::MultiuserPeer,
        "wlc" | "wireless_lan_controller" => NodeType::Wlc,
        "ip_phone" | "ipphone" | "phone" => NodeType::IpPhone,
        "cell_tower" | "celltower" | "enodeb" | "gnodeb" => NodeType::CellTower,
        "central_office" | "centraloffice" | "epc" | "5gc" => NodeType::CentralOffice,
        other => {
            return Err(AppError::CorruptTopology(format!(
                "tipo nodo sconosciuto: {other}"
            )))
        }
    })
}

fn media_str(m: &MediaType) -> &'static str {
    match m {
        MediaType::Ethernet => "ethernet",
        MediaType::Wireless => "wireless",
        MediaType::Serial => "serial",
    }
}

fn parse_media(s: &str) -> MediaType {
    match s.trim().to_ascii_lowercase().as_str() {
        "wireless" | "wifi" => MediaType::Wireless,
        "serial" => MediaType::Serial,
        _ => MediaType::Ethernet,
    }
}

fn link_type_str(t: &LinkType) -> &'static str {
    match t {
        LinkType::Wired => "wired",
        LinkType::Wireless => "wireless",
    }
}

fn parse_link_type(s: &str) -> LinkType {
    match s.trim().to_ascii_lowercase().as_str() {
        "wireless" | "wifi" => LinkType::Wireless,
        _ => LinkType::Wired,
    }
}

fn service_type_str(t: &ServiceType) -> &'static str {
    match t {
        ServiceType::Dhcp => "dhcp",
        ServiceType::Dns => "dns",
        ServiceType::Http => "http",
        ServiceType::Https => "https",
        ServiceType::Ssh => "ssh",
        ServiceType::Ftp => "ftp",
        ServiceType::Custom => "custom",
    }
}

fn parse_service_type(s: &str) -> ServiceType {
    match s.trim().to_ascii_lowercase().as_str() {
        "dns" => ServiceType::Dns,
        "http" | "http3" => ServiceType::Http,
        "https" => ServiceType::Https,
        "ssh" => ServiceType::Ssh,
        "ftp" => ServiceType::Ftp,
        "custom" => ServiceType::Custom,
        _ => ServiceType::Dhcp,
    }
}

fn wireless_to_decl(w: &WirelessParams) -> DeclarativeWirelessParams {
    DeclarativeWirelessParams {
        band: band_str(&w.band).into(),
        channel: w.channel,
        width_mhz: w.width_mhz,
        standard: standard_str(&w.standard).into(),
        mlo_enabled: w.mlo_enabled,
        mlo_links: w
            .mlo_links
            .iter()
            .map(|m| DeclarativeMloLink {
                band: band_str(&m.band).into(),
                channel: m.channel,
                width_mhz: m.width_mhz,
            })
            .collect(),
        tx_power_dbm: w.tx_power_dbm,
        security: security_str(&w.security).into(),
    }
}

fn decl_to_wireless(w: &DeclarativeWirelessParams) -> WirelessParams {
    WirelessParams {
        ssid: String::new(),
        band: parse_band(&w.band),
        channel: w.channel,
        width_mhz: w.width_mhz,
        standard: parse_standard(&w.standard),
        mlo_enabled: w.mlo_enabled,
        mlo_links: w
            .mlo_links
            .iter()
            .map(|m| MloLink {
                band: parse_band(&m.band),
                channel: m.channel,
                width_mhz: m.width_mhz,
            })
            .collect(),
        tx_power_dbm: w.tx_power_dbm,
        security: parse_security(&w.security),
    }
}

fn band_str(b: &WirelessBand) -> &'static str {
    match b {
        WirelessBand::Band2_4 => "band2_4",
        WirelessBand::Band5 => "band5",
        WirelessBand::Band6 => "band6",
    }
}
fn parse_band(s: &str) -> WirelessBand {
    match s {
        "band2_4" | "2.4" => WirelessBand::Band2_4,
        "band5" | "5" => WirelessBand::Band5,
        _ => WirelessBand::Band6,
    }
}
fn standard_str(s: &WirelessStandard) -> &'static str {
    match s {
        WirelessStandard::Wifi4 => "wifi4",
        WirelessStandard::Wifi5 => "wifi5",
        WirelessStandard::Wifi6 => "wifi6",
        WirelessStandard::Wifi6E => "wifi6e",
        WirelessStandard::Wifi7 => "wifi7",
    }
}
fn parse_standard(s: &str) -> WirelessStandard {
    match s {
        "wifi4" => WirelessStandard::Wifi4,
        "wifi5" => WirelessStandard::Wifi5,
        "wifi6" => WirelessStandard::Wifi6,
        "wifi6e" => WirelessStandard::Wifi6E,
        _ => WirelessStandard::Wifi7,
    }
}
fn security_str(s: &WirelessSecurity) -> &'static str {
    match s {
        WirelessSecurity::Open => "open",
        WirelessSecurity::Wpa2Psk => "wpa2_psk",
        WirelessSecurity::Wpa3Sae => "wpa3_sae",
        WirelessSecurity::Wpa3Enterprise => "wpa3_enterprise",
    }
}
fn parse_security(s: &str) -> WirelessSecurity {
    match s {
        "open" => WirelessSecurity::Open,
        "wpa2_psk" => WirelessSecurity::Wpa2Psk,
        "wpa3_enterprise" => WirelessSecurity::Wpa3Enterprise,
        _ => WirelessSecurity::Wpa3Sae,
    }
}

/// Guest actions derived from declarative interface / route / service fields.
pub fn guest_actions_for_node(node: &Node, decl_routes: &[DeclarativeRoute]) -> Vec<Value> {
    let mut actions = Vec::new();
    for iface in &node.interfaces {
        if let Some(cidr) = &iface.ipv4 {
            let parts: Vec<&str> = cidr.split('/').collect();
            let address = parts.first().copied().unwrap_or(cidr.as_str());
            let prefix: u8 = parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(24);
            actions.push(serde_json::json!({
                "type": "configure_ipv4_static",
                "interface": iface.name,
                "address": address,
                "prefixLen": prefix
            }));
        }
    }
    for r in decl_routes {
        actions.push(serde_json::json!({
            "type": "add_static_route",
            "destination": r.destination,
            "via": r.via,
            "device": r.device
        }));
    }
    if let Some(w) = &node.wireless {
        if matches!(node.node_type, NodeType::AccessPoint) {
            actions.push(serde_json::json!({
                "type": "configure_access_point",
                "config": {
                    "ssid": w.ssid,
                    "band": band_str(&w.band),
                    "channel": w.channel,
                    "widthMhz": w.width_mhz,
                    "standard": standard_str(&w.standard),
                    "mloEnabled": w.mlo_enabled,
                    "security": security_str(&w.security),
                    "txPowerDbm": w.tx_power_dbm
                }
            }));
        }
    }
    for svc in &node.services {
        if svc.enabled {
            actions.push(serde_json::json!({
                "type": "configure_service",
                "config": {
                    "service": service_type_str(&svc.service_type),
                    "enabled": true,
                    "settings": svc.config
                }
            }));
            actions.push(serde_json::json!({
                "type": "start_service",
                "service": service_type_str(&svc.service_type)
            }));
        }
    }
    actions
}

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

    fn sample_topo() -> Topology {
        let mut t = Topology::empty("Lab IaC Demo");
        t.metadata.description = Some("demo".into());
        t.metadata.tags = vec!["b".into(), "a".into()];
        let ap = Node {
            id: "node-ap".into(),
            name: "AP-LAB".into(),
            node_type: NodeType::AccessPoint,
            position: Position { x: 100.0, y: 50.0 },
            interfaces: vec![
                Interface::ethernet("ap-eth0", "eth0"),
                Interface::wireless("ap-wlan0", "wlan0"),
            ],
            services: vec![ServiceConfig {
                id: "s1".into(),
                name: "DHCP".into(),
                service_type: ServiceType::Dhcp,
                enabled: true,
                config: json!({"pool":"192.168.10.0/24"}),
            }],
            wireless: Some(WirelessParams {
                ssid: "AP-LAB".into(),
                band: WirelessBand::Band6,
                channel: 37,
                width_mhz: 160,
                standard: WirelessStandard::Wifi7,
                mlo_enabled: true,
                mlo_links: vec![MloLink {
                    band: WirelessBand::Band5,
                    channel: 36,
                    width_mhz: 80,
                }],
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
        let pc = Node {
            id: "node-pc".into(),
            name: "PC-1".into(),
            node_type: NodeType::Host,
            position: Position { x: 300.0, y: 50.0 },
            interfaces: vec![Interface {
                id: "pc-eth0".into(),
                name: "eth0".into(),
                mac: None,
                ipv4: Some("192.168.10.2/24".into()),
                ipv6: None,
                media: MediaType::Ethernet,
                enabled: true,
                mtu: 1500,
            }],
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
        let srv = Node {
            id: "node-srv".into(),
            name: "SRV-WEB".into(),
            node_type: NodeType::Server,
            position: Position { x: 100.0, y: 200.0 },
            interfaces: vec![Interface {
                id: "srv-eth0".into(),
                name: "eth0".into(),
                mac: None,
                ipv4: Some("192.168.10.1/24".into()),
                ipv6: None,
                media: MediaType::Ethernet,
                enabled: true,
                mtu: 1500,
            }],
            services: vec![ServiceConfig {
                id: "http".into(),
                name: "HTTP".into(),
                service_type: ServiceType::Http,
                enabled: true,
                config: Value::Null,
            }],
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
        // Intentionally unsorted insert order.
        t.nodes = vec![srv, pc, ap];
        t.links = vec![
            Link {
                id: "l2".into(),
                source_node_id: "node-ap".into(),
                source_interface_id: "ap-eth0".into(),
                target_node_id: "node-srv".into(),
                target_interface_id: "srv-eth0".into(),
                link_type: LinkType::Wired,
                degradation: Some(LinkDegradation {
                    latency_ms: 1.0,
                    jitter_ms: 0.0,
                    packet_loss_percent: 0.0,
                    bandwidth_mbps: Some(1000.0),
                    corruption_percent: 0.0,
                }),
                negotiated_speed_mbps: Some(1000),
            },
            Link {
                id: "l1".into(),
                source_node_id: "node-pc".into(),
                source_interface_id: "pc-eth0".into(),
                target_node_id: "node-srv".into(),
                target_interface_id: "srv-eth0".into(),
                link_type: LinkType::Wired,
                degradation: None,
                negotiated_speed_mbps: None,
            },
        ];
        t
    }

    #[test]
    fn export_is_deterministic_alphabetical() {
        let a = serialize_yaml_iac(&sample_topo()).unwrap();
        let b = serialize_yaml_iac(&sample_topo()).unwrap();
        assert_eq!(a, b);
        // Nodes appear in alpha order: AP-LAB, PC-1, SRV-WEB
        let ap = a.find("name: AP-LAB").unwrap();
        let pc = a.find("name: PC-1").unwrap();
        let srv = a.find("name: SRV-WEB").unwrap();
        assert!(ap < pc && pc < srv);
    }

    #[test]
    fn roundtrip_preserves_structure_and_config() {
        let original = sample_topo();
        let yaml = serialize_yaml_iac(&original).unwrap();
        let lab: DeclarativeLab = serde_yaml::from_str(&yaml).unwrap();
        let restored = declarative_to_topology(&lab).unwrap();

        assert_eq!(restored.name, original.name);
        assert_eq!(restored.nodes.len(), 3);
        assert_eq!(restored.links.len(), 2);

        let names: Vec<_> = restored.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["AP-LAB", "PC-1", "SRV-WEB"]);

        let pc = restored.nodes.iter().find(|n| n.name == "PC-1").unwrap();
        assert_eq!(pc.interfaces[0].ipv4.as_deref(), Some("192.168.10.2/24"));

        let srv = restored.nodes.iter().find(|n| n.name == "SRV-WEB").unwrap();
        assert_eq!(srv.interfaces[0].ipv4.as_deref(), Some("192.168.10.1/24"));
        assert!(srv
            .services
            .iter()
            .any(|s| matches!(s.service_type, ServiceType::Http)));

        let ap = restored.nodes.iter().find(|n| n.name == "AP-LAB").unwrap();
        let w = ap.wireless.as_ref().unwrap();
        assert_eq!(w.standard, WirelessStandard::Wifi7);
        assert!(w.mlo_enabled);
    }

    #[test]
    fn file_roundtrip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("lab.netlab.yaml");
        let original = sample_topo();
        export_yaml_iac(&path, &original).unwrap();
        let loaded = import_yaml_iac(&path).unwrap();
        assert_eq!(loaded.nodes.len(), original.nodes.len());
        assert_eq!(
            topology_to_declarative(&loaded).nodes.len(),
            topology_to_declarative(&original).nodes.len()
        );
        // Re-export produces identical declarative YAML.
        let y1 = serialize_yaml_iac(&original).unwrap();
        let y2 = serialize_yaml_iac(&loaded).unwrap();
        // Compare structural equality via declarative docs (ids may differ if regenerated).
        let d1 = topology_to_declarative(&original);
        let d2 = topology_to_declarative(&loaded);
        assert_eq!(d1.name, d2.name);
        assert_eq!(d1.nodes.len(), d2.nodes.len());
        for (a, b) in d1.nodes.iter().zip(d2.nodes.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.node_type, b.node_type);
            assert_eq!(a.interfaces, b.interfaces);
        }
        assert!(!y1.is_empty() && !y2.is_empty());
    }

    #[test]
    fn guest_actions_include_ip_and_services() {
        let topo = sample_topo();
        let srv = topo.nodes.iter().find(|n| n.name == "SRV-WEB").unwrap();
        let actions = guest_actions_for_node(srv, &[]);
        assert!(actions.iter().any(|a| a["type"] == "configure_ipv4_static"));
        assert!(actions.iter().any(|a| a["type"] == "start_service"));
    }
}
