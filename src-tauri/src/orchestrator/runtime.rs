//! Runtime topology state: NodeId ↔ VMID and live node/link status.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::models::{Link, LinkDegradation, Node, Topology};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeRuntimeStatus {
    Creating,
    Booting,
    Ready,
    Stopped,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeStatusEvent {
    pub node_id: String,
    pub vmid: Option<u32>,
    pub status: NodeRuntimeStatus,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeNode {
    pub node: Node,
    pub vmid: Option<u32>,
    pub status: NodeRuntimeStatus,
    pub message: String,
    pub has_radio: bool,
    pub template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLink {
    pub link: Link,
    pub provisioned: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTopology {
    pub nodes: HashMap<String, RuntimeNode>,
    pub links: HashMap<String, RuntimeLink>,
    /// Reverse map VMID → node_id
    pub vmid_index: HashMap<u32, String>,
    pub next_vmid: u32,
}

impl RuntimeTopology {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            links: HashMap::new(),
            vmid_index: HashMap::new(),
            next_vmid: 100,
        }
    }

    pub fn from_topology(topo: &Topology) -> Self {
        let mut rt = Self::new();
        for n in &topo.nodes {
            rt.nodes.insert(
                n.id.clone(),
                RuntimeNode {
                    node: n.clone(),
                    vmid: None,
                    status: NodeRuntimeStatus::Stopped,
                    message: "non provisionato".into(),
                    has_radio: false,
                    template: template_for_node(n),
                },
            );
        }
        for l in &topo.links {
            rt.links.insert(
                l.id.clone(),
                RuntimeLink {
                    link: l.clone(),
                    provisioned: false,
                },
            );
        }
        rt
    }

    pub fn allocate_vmid(&mut self) -> u32 {
        let id = self.next_vmid;
        self.next_vmid += 1;
        id
    }

    pub fn bind_vmid(&mut self, node_id: &str, vmid: u32) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            n.vmid = Some(vmid);
        }
        self.vmid_index.insert(vmid, node_id.to_string());
    }

    pub fn unbind_vmid(&mut self, node_id: &str) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            if let Some(vmid) = n.vmid.take() {
                self.vmid_index.remove(&vmid);
            }
        }
    }

    pub fn set_status(
        &mut self,
        node_id: &str,
        status: NodeRuntimeStatus,
        message: impl Into<String>,
    ) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            n.status = status;
            n.message = message.into();
        }
    }

    pub fn snapshot_event(&self, node_id: &str) -> Option<NodeStatusEvent> {
        let n = self.nodes.get(node_id)?;
        Some(NodeStatusEvent {
            node_id: node_id.to_string(),
            vmid: n.vmid,
            status: n.status,
            message: n.message.clone(),
        })
    }
}

pub fn template_for_node(node: &Node) -> String {
    use crate::models::NodeType;
    match node.node_type {
        NodeType::Router | NodeType::Switch | NodeType::Firewall => {
            "netlab-frr-router-switch".into()
        }
        NodeType::AccessPoint => "netlab-openwrt-wifi7-ap".into(),
        NodeType::Wlc
        | NodeType::IpPhone
        | NodeType::CellTower
        | NodeType::CentralOffice
        | NodeType::Host
        | NodeType::Server
        | NodeType::Cloud
        | NodeType::IotMcu
        | NodeType::IotSbc
        | NodeType::Sensor
        | NodeType::Actuator
        | NodeType::FtthOlt
        | NodeType::FtthOnt
        | NodeType::MultiuserPeer => "netlab-alpine-end-device".into(),
    }
}

pub fn node_needs_wireless_radio(node: &Node) -> bool {
    use crate::models::{MediaType, NodeType};
    if matches!(node.node_type, NodeType::AccessPoint) {
        return true;
    }
    if node.wireless.is_some() {
        return true;
    }
    node.interfaces
        .iter()
        .any(|i| matches!(i.media, MediaType::Wireless))
}

pub fn resources_for_node(node: &Node) -> (u32, u32) {
    use crate::models::NodeType;
    // (cores, memory_mb)
    match node.node_type {
        NodeType::Router | NodeType::Firewall => (2, 512),
        NodeType::Switch => (1, 256),
        NodeType::AccessPoint => (1, 128),
        NodeType::Server | NodeType::FtthOlt | NodeType::Wlc | NodeType::CentralOffice => (2, 512),
        NodeType::Host
        | NodeType::Cloud
        | NodeType::IotMcu
        | NodeType::IotSbc
        | NodeType::Sensor
        | NodeType::Actuator
        | NodeType::FtthOnt
        | NodeType::MultiuserPeer
        | NodeType::IpPhone
        | NodeType::CellTower => (1, 128),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectNodesRequest {
    pub link_id: String,
    pub source_node_id: String,
    pub source_iface: String,
    pub target_node_id: String,
    pub target_iface: String,
    #[serde(default)]
    pub degradation: Option<LinkDegradation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestActionRequest {
    pub node_id: String,
    pub action: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirelessPositionUpdate {
    pub node_id: String,
    pub x: f64,
    pub y: f64,
}
