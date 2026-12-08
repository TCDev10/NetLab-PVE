use serde::{Deserialize, Serialize};

use super::cellular::{CellTowerProfile, CentralOfficeProfile};
use super::ftth::FtthProfile;
use super::iot::{DeviceAttributes, IotProfile};
use super::multiuser::MultiuserPeerConfig;
use super::physical::PhysicalPlacement;
use super::service::ServiceConfig;
use super::voip::IpPhoneProfile;
use super::wireless::WirelessParams;
use super::wlc::WlcProfile;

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
    IotMcu,
    IotSbc,
    Sensor,
    Actuator,
    FtthOlt,
    FtthOnt,
    /// WireGuard + VXLAN peer bridging two NetLab PVE desktop instances.
    MultiuserPeer,
    /// Wireless LAN Controller (centralized WLAN / LAP management).
    Wlc,
    /// Cisco-style IP Phone (Voice VLAN + PC pass-through).
    IpPhone,
    /// 4G LTE / 5G NR radio cell.
    CellTower,
    /// Mobile core / PGW-like gateway.
    CentralOffice,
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
    /// Physical workspace placement (rack / floorplan / chassis modules).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<PhysicalPlacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attributes: Option<DeviceAttributes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iot: Option<IotProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftth: Option<FtthProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiuser: Option<MultiuserPeerConfig>,
    /// WLC controller config or Lightweight AP association.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wlc: Option<WlcProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_phone: Option<IpPhoneProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_tower: Option<CellTowerProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub central_office: Option<CentralOfficeProfile>,
}
