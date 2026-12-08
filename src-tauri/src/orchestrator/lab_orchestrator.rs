//! LabOrchestrator — topology ops → Proxmox + host-agent + guest-agent.

use std::sync::Arc;

use serde_json::Value;
use tokio::sync::{RwLock, Semaphore};

use crate::error::{AppError, AppResult};
use crate::models::{Link, LinkDegradation, LinkType, Node, Topology};
use crate::orchestrator::guest_proxy_client::GuestProxyClient;
use crate::orchestrator::host_agent_client::{
    CreateRadioRequest, HostAgentApi, NodeEndpoint, PositionUpdate, WiredLinkRequest,
};
use crate::orchestrator::proxmox_client::{
    default_net_config, template_vmid_for, LxcCloneRequest, LxcConfigUpdate, ProxmoxApi,
};
use crate::orchestrator::runtime::{
    node_needs_wireless_radio, resources_for_node, template_for_node, ConnectNodesRequest,
    NodeRuntimeStatus, NodeStatusEvent, RuntimeTopology, WirelessPositionUpdate,
};

pub const MAX_PARALLEL_PROVISION: usize = 5;
pub const NODE_STATUS_EVENT: &str = "node://status-changed";

pub type StatusEmitter = Arc<dyn Fn(NodeStatusEvent) + Send + Sync>;

pub struct LabOrchestrator {
    pub runtime: Arc<RwLock<RuntimeTopology>>,
    pub proxmox: Arc<dyn ProxmoxApi>,
    pub host: Arc<dyn HostAgentApi>,
    pub guest: GuestProxyClient,
    provision_sem: Arc<Semaphore>,
    emit: Option<StatusEmitter>,
}

impl LabOrchestrator {
    pub fn new(proxmox: Arc<dyn ProxmoxApi>, host: Arc<dyn HostAgentApi>) -> Self {
        let guest = GuestProxyClient::new(Arc::clone(&host));
        Self {
            runtime: Arc::new(RwLock::new(RuntimeTopology::new())),
            proxmox,
            host,
            guest,
            provision_sem: Arc::new(Semaphore::new(MAX_PARALLEL_PROVISION)),
            emit: None,
        }
    }

    pub fn with_emitter(mut self, emit: StatusEmitter) -> Self {
        self.emit = Some(emit);
        self
    }

    fn emit_status(&self, ev: NodeStatusEvent) {
        if let Some(cb) = &self.emit {
            cb(ev);
        }
    }

    async fn push_status(
        &self,
        node_id: &str,
        status: NodeRuntimeStatus,
        message: impl Into<String>,
    ) {
        let message = message.into();
        {
            let mut rt = self.runtime.write().await;
            rt.set_status(node_id, status, message.clone());
            if let Some(ev) = rt.snapshot_event(node_id) {
                drop(rt);
                self.emit_status(ev);
                return;
            }
        }
        self.emit_status(NodeStatusEvent {
            node_id: node_id.into(),
            vmid: None,
            status,
            message,
        });
    }

    pub async fn load_topology(&self, topo: &Topology) {
        let mut rt = self.runtime.write().await;
        *rt = RuntimeTopology::from_topology(topo);
    }

    pub async fn runtime_snapshot(&self) -> RuntimeTopology {
        self.runtime.read().await.clone()
    }

    /// Provision a single node: clone → configure → start → optional hwsim (with rollback).
    pub async fn add_node(&self, node: Node) -> AppResult<NodeStatusEvent> {
        let node_id = node.id.clone();
        let template = template_for_node(&node);
        let needs_radio = node_needs_wireless_radio(&node);
        let (cores, memory_mb) = resources_for_node(&node);
        let pos = node.position;

        {
            let mut rt = self.runtime.write().await;
            rt.nodes.insert(
                node_id.clone(),
                crate::orchestrator::runtime::RuntimeNode {
                    node: node.clone(),
                    vmid: None,
                    status: NodeRuntimeStatus::Creating,
                    message: "in coda di provisioning".into(),
                    has_radio: false,
                    template: template.clone(),
                },
            );
        }
        self.push_status(&node_id, NodeRuntimeStatus::Creating, "clone LXC…")
            .await;

        let _permit = self
            .provision_sem
            .acquire()
            .await
            .map_err(|e| AppError::Orchestrator(e.to_string()))?;

        let vmid = {
            let mut rt = self.runtime.write().await;
            let v = rt.allocate_vmid();
            rt.bind_vmid(&node_id, v);
            v
        };

        let clone_req = LxcCloneRequest {
            newid: vmid,
            hostname: sanitize_hostname(&node.name),
            template_vmid: template_vmid_for(&template),
            full: false,
        };

        if let Err(e) = self.proxmox.clone_lxc(&clone_req).await {
            self.push_status(&node_id, NodeRuntimeStatus::Error, e.to_string())
                .await;
            let mut rt = self.runtime.write().await;
            rt.unbind_vmid(&node_id);
            return Err(e);
        }

        let iface = node
            .interfaces
            .first()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "eth0".into());
        let cfg = LxcConfigUpdate {
            cores,
            memory_mb,
            nets: vec![default_net_config(&iface)],
        };
        if let Err(e) = self.proxmox.configure_lxc(vmid, &cfg).await {
            let _ = self.proxmox.delete_lxc(vmid).await;
            self.rollback_node(&node_id).await;
            return Err(e);
        }

        self.push_status(&node_id, NodeRuntimeStatus::Booting, "avvio LXC…")
            .await;
        if let Err(e) = self.proxmox.start_lxc(vmid).await {
            let _ = self.proxmox.delete_lxc(vmid).await;
            self.rollback_node(&node_id).await;
            return Err(e);
        }
        let _ = self.proxmox.wait_running(vmid).await;

        if needs_radio {
            let radio_req = CreateRadioRequest {
                node_id: node_id.clone(),
                vmid,
                radio_index: 0,
                initial_x: pos.x,
                initial_y: pos.y,
            };
            match self.host.create_radio(&radio_req).await {
                Ok(_) => {
                    let mut rt = self.runtime.write().await;
                    if let Some(n) = rt.nodes.get_mut(&node_id) {
                        n.has_radio = true;
                    }
                }
                Err(e) => {
                    // Atomic rollback: delete partial container + clear runtime.
                    let _ = self.proxmox.stop_lxc(vmid).await;
                    let _ = self.proxmox.delete_lxc(vmid).await;
                    self.rollback_node(&node_id).await;
                    self.push_status(
                        &node_id,
                        NodeRuntimeStatus::Error,
                        format!("rollback: radio hwsim fallita — {e}"),
                    )
                    .await;
                    return Err(AppError::Orchestrator(format!(
                        "provisioning atomico fallito per {node_id}: radio hwsim — {e}"
                    )));
                }
            }
        }

        self.push_status(&node_id, NodeRuntimeStatus::Ready, "nodo pronto")
            .await;
        let rt = self.runtime.read().await;
        Ok(rt.snapshot_event(&node_id).unwrap_or(NodeStatusEvent {
            node_id,
            vmid: Some(vmid),
            status: NodeRuntimeStatus::Ready,
            message: "nodo pronto".into(),
        }))
    }

    async fn rollback_node(&self, node_id: &str) {
        let mut rt = self.runtime.write().await;
        rt.unbind_vmid(node_id);
        rt.set_status(
            node_id,
            NodeRuntimeStatus::Error,
            "rollback: container rimosso",
        );
        if let Some(ev) = rt.snapshot_event(node_id) {
            drop(rt);
            self.emit_status(ev);
        }
    }

    pub async fn remove_node(&self, node_id: &str) -> AppResult<()> {
        let (vmid, has_radio) = {
            let rt = self.runtime.read().await;
            let n = rt
                .nodes
                .get(node_id)
                .ok_or_else(|| AppError::Orchestrator(format!("nodo sconosciuto: {node_id}")))?;
            (n.vmid, n.has_radio)
        };
        if has_radio {
            let _ = self.host.delete_radio(node_id).await;
        }
        if let Some(vmid) = vmid {
            let _ = self.proxmox.stop_lxc(vmid).await;
            self.proxmox.delete_lxc(vmid).await?;
        }
        let mut rt = self.runtime.write().await;
        rt.unbind_vmid(node_id);
        rt.nodes.remove(node_id);
        // Drop links touching this node
        rt.links
            .retain(|_, l| l.link.source_node_id != node_id && l.link.target_node_id != node_id);
        Ok(())
    }

    pub async fn set_node_power(&self, node_id: &str, on: bool) -> AppResult<NodeStatusEvent> {
        let vmid = {
            let rt = self.runtime.read().await;
            rt.nodes.get(node_id).and_then(|n| n.vmid).ok_or_else(|| {
                AppError::Orchestrator(format!("nodo non provisionato: {node_id}"))
            })?
        };
        if on {
            self.push_status(node_id, NodeRuntimeStatus::Booting, "avvio…")
                .await;
            self.proxmox.start_lxc(vmid).await?;
            let _ = self.proxmox.wait_running(vmid).await;
            self.push_status(node_id, NodeRuntimeStatus::Ready, "acceso")
                .await;
        } else {
            self.proxmox.stop_lxc(vmid).await?;
            self.push_status(node_id, NodeRuntimeStatus::Stopped, "spento")
                .await;
        }
        let rt = self.runtime.read().await;
        Ok(rt.snapshot_event(node_id).unwrap())
    }

    pub async fn connect_nodes(&self, req: ConnectNodesRequest) -> AppResult<Link> {
        let (vmid_a, vmid_b, module_a, module_b) = {
            let rt = self.runtime.read().await;
            let a = rt.nodes.get(&req.source_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("source sconosciuto: {}", req.source_node_id))
            })?;
            let b = rt.nodes.get(&req.target_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("target sconosciuto: {}", req.target_node_id))
            })?;
            let vmid_a = a
                .vmid
                .ok_or_else(|| AppError::Orchestrator("source non Ready".into()))?;
            let vmid_b = b
                .vmid
                .ok_or_else(|| AppError::Orchestrator("target non Ready".into()))?;
            let module_a = crate::models::module_for_interface(&a.node, &req.source_iface);
            let module_b = crate::models::module_for_interface(&b.node, &req.target_iface);
            (vmid_a, vmid_b, module_a, module_b)
        };

        let negotiation =
            crate::models::negotiate_link(&module_a, &module_b).map_err(AppError::Orchestrator)?;

        let mut degradation = req.degradation.clone().unwrap_or_default();
        // Apply negotiated line rate as the real tc bandwidth ceiling.
        degradation.bandwidth_mbps = Some(negotiation.negotiated_speed_mbps as f64);

        let wired = WiredLinkRequest {
            link_id: req.link_id.clone(),
            node_a: NodeEndpoint {
                vmid: vmid_a,
                iface: req.source_iface.clone(),
            },
            node_b: NodeEndpoint {
                vmid: vmid_b,
                iface: req.target_iface.clone(),
            },
            degradation: Some(degradation.clone()),
        };
        self.host.upsert_wired_link(&wired).await?;

        let link = Link {
            id: req.link_id.clone(),
            source_node_id: req.source_node_id,
            source_interface_id: req.source_iface,
            target_node_id: req.target_node_id,
            target_interface_id: req.target_iface,
            link_type: LinkType::Wired,
            degradation: Some(degradation),
            negotiated_speed_mbps: Some(negotiation.negotiated_speed_mbps),
        };
        let mut rt = self.runtime.write().await;
        rt.links.insert(
            link.id.clone(),
            crate::orchestrator::runtime::RuntimeLink {
                link: link.clone(),
                provisioned: true,
            },
        );
        Ok(link)
    }

    pub async fn disconnect_nodes(&self, link_id: &str) -> AppResult<()> {
        self.host.delete_wired_link(link_id).await?;
        let mut rt = self.runtime.write().await;
        rt.links.remove(link_id);
        Ok(())
    }

    pub async fn update_link_degradation(
        &self,
        link_id: &str,
        deg: LinkDegradation,
    ) -> AppResult<()> {
        self.host.update_degradation(link_id, &deg).await?;
        let mut rt = self.runtime.write().await;
        if let Some(l) = rt.links.get_mut(link_id) {
            l.link.degradation = Some(deg);
        }
        Ok(())
    }

    pub async fn update_wireless_positions(
        &self,
        updates: Vec<WirelessPositionUpdate>,
    ) -> AppResult<()> {
        let positions: Vec<PositionUpdate> = updates
            .iter()
            .map(|u| PositionUpdate {
                node_id: u.node_id.clone(),
                x: u.x,
                y: u.y,
            })
            .collect();
        self.host.update_positions(&positions).await?;
        let mut rt = self.runtime.write().await;
        for u in updates {
            if let Some(n) = rt.nodes.get_mut(&u.node_id) {
                n.node.position.x = u.x;
                n.node.position.y = u.y;
            }
        }
        Ok(())
    }

    pub async fn execute_guest_action(&self, node_id: &str, action: Value) -> AppResult<Value> {
        let vmid = self.require_vmid(node_id).await?;
        self.guest.execute_action(vmid, &action).await
    }

    pub async fn fetch_guest_state(&self, node_id: &str) -> AppResult<Value> {
        let vmid = self.require_vmid(node_id).await?;
        self.guest.fetch_state(vmid).await
    }

    pub async fn fetch_node_tables(&self, node_id: &str) -> AppResult<Value> {
        let vmid = self.require_vmid(node_id).await?;
        self.guest.fetch_tables(vmid).await
    }

    pub async fn fast_forward_time(&self) -> AppResult<Vec<(String, Value)>> {
        let nodes: Vec<(String, u32)> = {
            let rt = self.runtime.read().await;
            rt.nodes
                .iter()
                .filter(|(_, n)| n.status == NodeRuntimeStatus::Ready)
                .filter_map(|(id, n)| n.vmid.map(|v| (id.clone(), v)))
                .collect()
        };
        let mut out = Vec::new();
        for (id, vmid) in nodes {
            let state = self.guest.fast_forward(vmid).await?;
            out.push((id, state));
        }
        Ok(out)
    }

    /// Provision many nodes with max 5 concurrent clone/start operations.
    pub async fn provision_all(&self, nodes: Vec<Node>) -> AppResult<Vec<NodeStatusEvent>> {
        let mut handles = Vec::new();
        for node in nodes {
            let this = self.shared_clone();
            handles.push(tokio::spawn(async move { this.add_node(node).await }));
        }
        let mut events = Vec::new();
        for h in handles {
            match h.await {
                Ok(Ok(ev)) => events.push(ev),
                Ok(Err(e)) => return Err(e),
                Err(e) => return Err(AppError::Orchestrator(format!("join: {e}"))),
            }
        }
        Ok(events)
    }

    fn shared_clone(&self) -> OrchestratorHandle {
        OrchestratorHandle {
            runtime: Arc::clone(&self.runtime),
            proxmox: Arc::clone(&self.proxmox),
            host: Arc::clone(&self.host),
            guest: self.guest.clone(),
            provision_sem: Arc::clone(&self.provision_sem),
            emit: self.emit.clone(),
        }
    }

    pub(crate) async fn require_vmid(&self, node_id: &str) -> AppResult<u32> {
        let rt = self.runtime.read().await;
        rt.nodes
            .get(node_id)
            .and_then(|n| n.vmid)
            .ok_or_else(|| AppError::Orchestrator(format!("VMID assente per {node_id}")))
    }

    /// Full-stack IaC apply: provision nodes, wire links, push IP/Wi-Fi/service configs.
    pub async fn apply_yaml_iac_topology(
        &self,
        topo: &Topology,
    ) -> AppResult<Vec<NodeStatusEvent>> {
        self.load_topology(topo).await;
        let events = self.provision_all(topo.nodes.clone()).await?;

        for link in &topo.links {
            if matches!(link.link_type, LinkType::Wireless) {
                continue;
            }
            let src_iface = topo
                .nodes
                .iter()
                .find(|n| n.id == link.source_node_id)
                .and_then(|n| {
                    n.interfaces
                        .iter()
                        .find(|i| i.id == link.source_interface_id)
                        .map(|i| i.name.clone())
                })
                .unwrap_or_else(|| "eth0".into());
            let dst_iface = topo
                .nodes
                .iter()
                .find(|n| n.id == link.target_node_id)
                .and_then(|n| {
                    n.interfaces
                        .iter()
                        .find(|i| i.id == link.target_interface_id)
                        .map(|i| i.name.clone())
                })
                .unwrap_or_else(|| "eth0".into());
            let _ = self
                .connect_nodes(ConnectNodesRequest {
                    link_id: link.id.clone(),
                    source_node_id: link.source_node_id.clone(),
                    source_iface: src_iface,
                    target_node_id: link.target_node_id.clone(),
                    target_iface: dst_iface,
                    degradation: link.degradation.clone(),
                })
                .await;
        }

        for node in &topo.nodes {
            let actions = crate::storage::yaml_iac::guest_actions_for_node(node, &[]);
            for action in actions {
                let _ = self.execute_guest_action(&node.id, action).await;
            }
        }
        Ok(events)
    }
}

/// Lightweight cloneable handle for spawned tasks (mirrors LabOrchestrator fields).
struct OrchestratorHandle {
    runtime: Arc<RwLock<RuntimeTopology>>,
    proxmox: Arc<dyn ProxmoxApi>,
    host: Arc<dyn HostAgentApi>,
    guest: GuestProxyClient,
    provision_sem: Arc<Semaphore>,
    emit: Option<StatusEmitter>,
}

impl OrchestratorHandle {
    fn as_orch(&self) -> LabOrchestrator {
        LabOrchestrator {
            runtime: Arc::clone(&self.runtime),
            proxmox: Arc::clone(&self.proxmox),
            host: Arc::clone(&self.host),
            guest: self.guest.clone(),
            provision_sem: Arc::clone(&self.provision_sem),
            emit: self.emit.clone(),
        }
    }

    async fn add_node(&self, node: Node) -> AppResult<NodeStatusEvent> {
        self.as_orch().add_node(node).await
    }
}

fn sanitize_hostname(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "netlab-node".into()
    } else {
        s.chars().take(63).collect()
    }
}
