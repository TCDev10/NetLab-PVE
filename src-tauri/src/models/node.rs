use serde::{Deserialize, Serialize};

use super::service::ServiceConfig;
use super::wireless::WirelessParams;

/// Logical device role on the topology canvas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    Router,
    Switch,
    Host,
    AccessPoint,
    Server,
    Firewall,
    Cloud,
}

/// Physical or virtual interface media.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    Ethernet,
    Wireless,
    Serial,
}

/// Canvas coordinates in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

/// Network interface attached to a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv4: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<String>,
    pub media: MediaType,
    pub enabled: bool,
    pub mtu: u16,
}

impl Interface {
    pub fn ethernet(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mac: None,
            ipv4: None,
            ipv6: None,
            media: MediaType::Ethernet,
            enabled: true,
            mtu: 1500,
        }
    }

    pub fn wireless(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mac: None,
            ipv4: None,
            ipv6: None,
            media: MediaType::Wireless,
            enabled: true,
            mtu: 1500,
        }
    }
}

/// Device placed on the lab topology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub name: String,
    pub node_type: NodeType,
    pub position: Position,
    #[serde(default)]
    pub interfaces: Vec<Interface>,
    #[serde(default)]
    pub services: Vec<ServiceConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireless: Option<WirelessParams>,
}
