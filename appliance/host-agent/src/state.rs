use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::hwsim_driver::RadioInfo;
use crate::multiuser::MultiuserPeerInfo;
use crate::ovs_driver::DEFAULT_BRIDGE;
use crate::tc_netem_driver::LinkDegradation;
use crate::veth_resolve::{HostVethResolver, VethResolver};
use crate::vlan_pool::VlanPool;
use crate::wmediumd_client::WmediumdClient;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeEndpoint {
    pub vmid: u32,
    pub iface: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WiredLinkRequest {
    pub link_id: String,
    pub node_a: NodeEndpoint,
    pub node_b: NodeEndpoint,
    #[serde(default)]
    pub degradation: LinkDegradation,
    #[serde(default)]
    pub bridge: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WiredLinkInfo {
    pub link_id: String,
    pub vlan_id: u16,
    pub bridge: String,
    pub node_a: NodeEndpoint,
    pub node_b: NodeEndpoint,
    pub veth_a: String,
    pub veth_b: String,
    pub degradation: LinkDegradation,
    pub equivalent_cli_commands: Vec<String>,
}

pub struct HostResourceState {
    pub vlan_pool: VlanPool,
    pub links: HashMap<String, WiredLinkInfo>,
    pub radios: HashMap<String, RadioInfo>,
    pub multiuser: HashMap<String, MultiuserPeerInfo>,
    pub bridge: String,
    pub veth_resolver: Arc<dyn VethResolver>,
    pub wmediumd: WmediumdClient,
}

impl HostResourceState {
    pub fn new(resolver: Arc<dyn VethResolver>) -> Self {
        Self {
            vlan_pool: VlanPool::new(),
            links: HashMap::new(),
            radios: HashMap::new(),
            multiuser: HashMap::new(),
            bridge: DEFAULT_BRIDGE.to_string(),
            veth_resolver: resolver,
            wmediumd: WmediumdClient::default_client(),
        }
    }
}

impl Default for HostResourceState {
    fn default() -> Self {
        Self::new(Arc::new(HostVethResolver::default()))
    }
}

pub type SharedState = Arc<Mutex<HostResourceState>>;

pub fn new_shared_state() -> SharedState {
    Arc::new(Mutex::new(HostResourceState::default()))
}
