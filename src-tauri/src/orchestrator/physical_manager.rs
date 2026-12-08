//! Physical workspace orchestration: rack modules + floorplan → wmediumd.
//! NIC / transceiver install rules, media compatibility, cable lockouts.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::{
    default_slots_for_node_type, HardwareModuleType, Interface, MediaType, Node, PhysicalPlacement,
};
use crate::orchestrator::host_agent_client::{CreateRadioRequest, PositionUpdate};
use crate::orchestrator::proxmox_client::{default_net_config, LxcConfigUpdate};
use crate::orchestrator::runtime::{resources_for_node, NodeRuntimeStatus, WirelessPositionUpdate};
use crate::orchestrator::LabOrchestrator;

pub const MODULE_POWER_MSG: &str =
    "Spegni il dispositivo tramite l'interruttore fisico prima di modificare i moduli";

pub const MODULE_CABLE_MSG: &str =
    "Scollega il cavo dalla porta prima di rimuovere o sostituire il modulo";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallModuleRequest {
    pub node_id: String,
    pub slot_id: String,
    pub module_type: HardwareModuleType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveModuleRequest {
    pub node_id: String,
    pub slot_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleMutationResult {
    pub node: Node,
    pub message: String,
}

impl LabOrchestrator {
    /// Forward floorplan coordinates to host-agent `POST /wireless/positions` (wmediumd).
    pub async fn update_wireless_coordinates(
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
        for u in &updates {
            if let Some(n) = rt.nodes.get_mut(&u.node_id) {
                n.node.position.x = u.x;
                n.node.position.y = u.y;
                let phys = n
                    .node
                    .physical
                    .get_or_insert_with(PhysicalPlacement::default);
                phys.floor_x = Some(u.x);
                phys.floor_y = Some(u.y);
            }
        }
        Ok(())
    }

    /// Install a modular NIC/radio/serial card — only when the device is powered OFF.
    pub async fn install_hardware_module(
        &self,
        req: InstallModuleRequest,
    ) -> AppResult<ModuleMutationResult> {
        self.require_powered_off(&req.node_id).await?;

        let (vmid, mut node, cores, memory_mb) = {
            let rt = self.runtime.read().await;
            let rn = rt.nodes.get(&req.node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("nodo sconosciuto: {}", req.node_id))
            })?;
            let (cores, memory_mb) = resources_for_node(&rn.node);
            (rn.vmid, rn.node.clone(), cores, memory_mb)
        };

        ensure_chassis(&mut node);
        let form_factor = {
            let slot = node
                .physical
                .as_ref()
                .and_then(|p| p.chassis_slots.iter().find(|s| s.id == req.slot_id))
                .ok_or_else(|| {
                    AppError::Orchestrator(format!("slot non trovato: {}", req.slot_id))
                })?;
            if slot.module.is_some() {
                return Err(AppError::Orchestrator(format!(
                    "slot {} già occupato — rimuovi il modulo esistente prima di sostituirlo",
                    req.slot_id
                )));
            }
            slot.form_factor
        };

        if !req.module_type.fits_slot(form_factor) {
            return Err(AppError::Orchestrator(format!(
                "Modulo {} non compatibile con slot {} ({})",
                req.module_type.label(),
                req.slot_id,
                form_factor.label()
            )));
        }

        let iface_name = next_iface_name(&node, &req.module_type);
        let iface_id = format!("{}-{}", req.slot_id, iface_name);
        let media = if req.module_type.creates_wireless() {
            MediaType::Wireless
        } else if req.module_type.creates_serial() {
            MediaType::Serial
        } else {
            MediaType::Ethernet
        };

        let new_iface = Interface {
            id: iface_id.clone(),
            name: iface_name.clone(),
            mac: None,
            ipv4: None,
            ipv6: None,
            media,
            enabled: true,
            mtu: 1500,
        };

        {
            let slot = node
                .physical
                .as_mut()
                .and_then(|p| p.chassis_slots.iter_mut().find(|s| s.id == req.slot_id))
                .ok_or_else(|| {
                    AppError::Orchestrator(format!("slot non trovato: {}", req.slot_id))
                })?;
            slot.module = Some(req.module_type.clone());
            slot.interface_id = Some(iface_id.clone());
        }
        node.interfaces.push(new_iface);

        // Persist LXC net config / hwsim radio when provisioned.
        if let Some(vmid) = vmid {
            if req.module_type.creates_wireless() {
                let radio_index = node
                    .interfaces
                    .iter()
                    .filter(|i| i.media == MediaType::Wireless)
                    .count()
                    .saturating_sub(1) as u32;
                let radio_req = CreateRadioRequest {
                    node_id: node.id.clone(),
                    vmid,
                    radio_index,
                    initial_x: node
                        .physical
                        .as_ref()
                        .and_then(|p| p.floor_x)
                        .unwrap_or(node.position.x),
                    initial_y: node
                        .physical
                        .as_ref()
                        .and_then(|p| p.floor_y)
                        .unwrap_or(node.position.y),
                };
                self.host.create_radio(&radio_req).await?;
                let mut rt = self.runtime.write().await;
                if let Some(n) = rt.nodes.get_mut(&req.node_id) {
                    n.has_radio = true;
                }
            } else if !req.module_type.creates_serial() {
                let nets: Vec<String> = node
                    .interfaces
                    .iter()
                    .filter(|i| i.media == MediaType::Ethernet)
                    .map(|i| default_net_config(&i.name))
                    .collect();
                let cfg = LxcConfigUpdate {
                    cores,
                    memory_mb,
                    nets,
                };
                self.proxmox.configure_lxc(vmid, &cfg).await?;
            }
        }

        {
            let mut rt = self.runtime.write().await;
            if let Some(n) = rt.nodes.get_mut(&req.node_id) {
                n.node = node.clone();
            }
        }

        Ok(ModuleMutationResult {
            message: format!(
                "Modulo {} ({}) installato in {} → interfaccia {}",
                req.module_type.label(),
                req.module_type.speed_badge(),
                req.slot_id,
                iface_name
            ),
            node,
        })
    }

    /// Remove a modular card — only when powered OFF and no cable is attached.
    pub async fn remove_hardware_module(
        &self,
        req: RemoveModuleRequest,
    ) -> AppResult<ModuleMutationResult> {
        self.require_powered_off(&req.node_id).await?;

        let (vmid, mut node, cores, memory_mb, had_wireless, iface_id_preview) = {
            let rt = self.runtime.read().await;
            let rn = rt.nodes.get(&req.node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("nodo sconosciuto: {}", req.node_id))
            })?;
            let (cores, memory_mb) = resources_for_node(&rn.node);
            let iface_id = rn
                .node
                .physical
                .as_ref()
                .and_then(|p| p.chassis_slots.iter().find(|s| s.id == req.slot_id))
                .and_then(|s| s.interface_id.clone());
            if let Some(ref iid) = iface_id {
                if interface_has_cable(&rt.links, &rn.node.id, iid) {
                    return Err(AppError::Message(MODULE_CABLE_MSG.into()));
                }
            }
            (
                rn.vmid,
                rn.node.clone(),
                cores,
                memory_mb,
                rn.has_radio,
                iface_id,
            )
        };

        // Re-check after clone (race-safe enough for desktop).
        if let Some(ref iid) = iface_id_preview {
            let rt = self.runtime.read().await;
            if interface_has_cable(&rt.links, &node.id, iid) {
                return Err(AppError::Message(MODULE_CABLE_MSG.into()));
            }
        }

        ensure_chassis(&mut node);
        let slot = node
            .physical
            .as_mut()
            .and_then(|p| p.chassis_slots.iter_mut().find(|s| s.id == req.slot_id))
            .ok_or_else(|| AppError::Orchestrator(format!("slot non trovato: {}", req.slot_id)))?;

        let module = slot
            .module
            .take()
            .ok_or_else(|| AppError::Orchestrator(format!("slot {} già vuoto", req.slot_id)))?;
        let iface_id = slot.interface_id.take();

        if let Some(iid) = &iface_id {
            node.interfaces.retain(|i| &i.id != iid);
        }

        if let Some(vmid) = vmid {
            if module.creates_wireless() {
                let still_wifi = node
                    .interfaces
                    .iter()
                    .any(|i| i.media == MediaType::Wireless);
                if !still_wifi && had_wireless {
                    let _ = self.host.delete_radio(&req.node_id).await;
                    let mut rt = self.runtime.write().await;
                    if let Some(n) = rt.nodes.get_mut(&req.node_id) {
                        n.has_radio = false;
                    }
                }
            } else if !module.creates_serial() {
                let nets: Vec<String> = node
                    .interfaces
                    .iter()
                    .filter(|i| i.media == MediaType::Ethernet)
                    .map(|i| default_net_config(&i.name))
                    .collect();
                let cfg = LxcConfigUpdate {
                    cores,
                    memory_mb,
                    nets,
                };
                self.proxmox.configure_lxc(vmid, &cfg).await?;
            }
        }

        {
            let mut rt = self.runtime.write().await;
            if let Some(n) = rt.nodes.get_mut(&req.node_id) {
                n.node = node.clone();
            }
        }

        Ok(ModuleMutationResult {
            message: format!("Modulo rimosso da {}", req.slot_id),
            node,
        })
    }

    async fn require_powered_off(&self, node_id: &str) -> AppResult<()> {
        let rt = self.runtime.read().await;
        let status = rt
            .nodes
            .get(node_id)
            .map(|n| n.status)
            .unwrap_or(NodeRuntimeStatus::Stopped);
        match status {
            NodeRuntimeStatus::Stopped | NodeRuntimeStatus::Error => Ok(()),
            NodeRuntimeStatus::Ready | NodeRuntimeStatus::Booting | NodeRuntimeStatus::Creating => {
                Err(AppError::Message(MODULE_POWER_MSG.into()))
            }
        }
    }
}

fn interface_has_cable(
    links: &std::collections::HashMap<String, crate::orchestrator::runtime::RuntimeLink>,
    node_id: &str,
    iface_id: &str,
) -> bool {
    links.values().any(|rl| {
        (rl.link.source_node_id == node_id
            && (rl.link.source_interface_id == iface_id
                || rl.link.source_interface_id.contains(iface_id)))
            || (rl.link.target_node_id == node_id
                && (rl.link.target_interface_id == iface_id
                    || rl.link.target_interface_id.contains(iface_id)))
    })
}

fn ensure_chassis(node: &mut Node) {
    if node.physical.is_none() {
        node.physical = Some(PhysicalPlacement::for_rackable_typed(1, 1, &node.node_type));
    }
    let phys = node.physical.as_mut().unwrap();
    if phys.chassis_slots.is_empty() {
        phys.chassis_slots = default_slots_for_node_type(&node.node_type);
    }
}

fn next_iface_name(node: &Node, module: &HardwareModuleType) -> String {
    let prefix = module.iface_prefix();
    let used: Vec<&str> = node.interfaces.iter().map(|i| i.name.as_str()).collect();
    let optical = matches!(
        module,
        HardwareModuleType::Sfp1GFiber
            | HardwareModuleType::SfpPlus10GFiber
            | HardwareModuleType::Sfp28_25GFiber
            | HardwareModuleType::QsfpPlus40GFiber
            | HardwareModuleType::Qsfp28_100GFiber
            | HardwareModuleType::MediaConverter10GCopperToSfpPlus
    );
    for i in 0..64 {
        let candidate = if optical {
            format!("{prefix}0/{i}")
        } else {
            format!("{prefix}{i}")
        };
        if !used.iter().any(|u| *u == candidate) {
            return candidate;
        }
    }
    format!("{prefix}{}", used.len())
}

/// Ensure rack units assigned for rackable nodes missing placement.
pub fn ensure_default_physical(nodes: &mut [Node]) {
    let mut next_u: u16 = 1;
    for n in nodes.iter_mut() {
        if n.physical.is_some() {
            if let Some(p) = n.physical.as_ref() {
                if let Some(u) = p.rack_unit {
                    next_u = next_u.max(u.saturating_add(p.rack_height_u.max(1)));
                }
            }
            // Backfill empty chassis with typed defaults (serde-compat topologies).
            if let Some(p) = n.physical.as_mut() {
                if p.chassis_slots.is_empty() {
                    p.chassis_slots = default_slots_for_node_type(&n.node_type);
                }
            }
            continue;
        }
        match n.node_type {
            crate::models::NodeType::Router
            | crate::models::NodeType::Switch
            | crate::models::NodeType::Firewall
            | crate::models::NodeType::Server
            | crate::models::NodeType::Wlc
            | crate::models::NodeType::FtthOlt => {
                let h = match n.node_type {
                    crate::models::NodeType::Server
                    | crate::models::NodeType::FtthOlt
                    | crate::models::NodeType::Wlc => 2,
                    _ => 1,
                };
                n.physical = Some(PhysicalPlacement::for_rackable_typed(
                    next_u,
                    h,
                    &n.node_type,
                ));
                next_u = next_u.saturating_add(h);
            }
            crate::models::NodeType::AccessPoint
            | crate::models::NodeType::Host
            | crate::models::NodeType::Cloud
            | crate::models::NodeType::IotMcu
            | crate::models::NodeType::IotSbc
            | crate::models::NodeType::Sensor
            | crate::models::NodeType::Actuator
            | crate::models::NodeType::FtthOnt
            | crate::models::NodeType::MultiuserPeer
            | crate::models::NodeType::IpPhone
            | crate::models::NodeType::CellTower => {
                n.physical = Some(PhysicalPlacement::for_floor_client(
                    n.position.x,
                    n.position.y,
                ));
            }
            crate::models::NodeType::CentralOffice => {
                n.physical = Some(PhysicalPlacement::for_rackable_typed(
                    next_u,
                    2,
                    &n.node_type,
                ));
                next_u = next_u.saturating_add(2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{negotiate_link, Link, LinkType, NodeType, Position, SlotFormFactor};
    use crate::orchestrator::host_agent_client::MockHostAgent;
    use crate::orchestrator::proxmox_client::MockProxmox;
    use crate::orchestrator::runtime::{ConnectNodesRequest, RuntimeLink, RuntimeNode};
    use std::sync::Arc;

    fn sample_router() -> Node {
        Node {
            id: "r1".into(),
            name: "R1".into(),
            node_type: NodeType::Router,
            position: Position { x: 10.0, y: 20.0 },
            interfaces: vec![Interface::ethernet("eth0", "eth0")],
            services: vec![],
            wireless: None,
            physical: Some(PhysicalPlacement::for_rackable_typed(
                1,
                1,
                &NodeType::Router,
            )),
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        }
    }

    fn sample_pc() -> Node {
        Node {
            id: "pc1".into(),
            name: "PC-1".into(),
            node_type: NodeType::Host,
            position: Position { x: 40.0, y: 40.0 },
            interfaces: vec![Interface::ethernet("eth0", "eth0")],
            services: vec![],
            wireless: None,
            physical: Some(PhysicalPlacement::for_floor_client(40.0, 40.0)),
            attributes: None,
            iot: None,
            ftth: None,
            multiuser: None,
            wlc: None,
            ip_phone: None,
            cell_tower: None,
            central_office: None,
        }
    }

    #[tokio::test]
    async fn blocks_module_install_when_powered_on() {
        let orch =
            LabOrchestrator::new(Arc::new(MockProxmox::new()), Arc::new(MockHostAgent::new()));
        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.insert(
                "r1".into(),
                RuntimeNode {
                    node: sample_router(),
                    vmid: Some(100),
                    status: NodeRuntimeStatus::Ready,
                    message: "on".into(),
                    has_radio: false,
                    template: "router".into(),
                },
            );
        }
        let err = orch
            .install_hardware_module(InstallModuleRequest {
                node_id: "r1".into(),
                slot_id: "cage-0".into(),
                module_type: HardwareModuleType::SfpPlus10GFiber,
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Spegni il dispositivo"));
    }

    #[tokio::test]
    async fn installs_module_when_powered_off() {
        let orch =
            LabOrchestrator::new(Arc::new(MockProxmox::new()), Arc::new(MockHostAgent::new()));
        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.insert(
                "r1".into(),
                RuntimeNode {
                    node: sample_router(),
                    vmid: Some(100),
                    status: NodeRuntimeStatus::Stopped,
                    message: "off".into(),
                    has_radio: false,
                    template: "router".into(),
                },
            );
        }
        let res = orch
            .install_hardware_module(InstallModuleRequest {
                node_id: "r1".into(),
                slot_id: "cage-0".into(),
                module_type: HardwareModuleType::SfpPlus10GFiber,
            })
            .await
            .unwrap();
        assert_eq!(res.node.interfaces.len(), 2);
        let slot = res
            .node
            .physical
            .as_ref()
            .unwrap()
            .chassis_slots
            .iter()
            .find(|s| s.id == "cage-0")
            .unwrap();
        assert!(slot.module.is_some());

        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.get_mut("r1").unwrap().status = NodeRuntimeStatus::Ready;
            rt.nodes.get_mut("r1").unwrap().node = res.node.clone();
        }
        let err = orch
            .remove_hardware_module(RemoveModuleRequest {
                node_id: "r1".into(),
                slot_id: "cage-0".into(),
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Spegni il dispositivo"));
    }

    #[tokio::test]
    async fn blocks_remove_when_cable_attached() {
        let orch =
            LabOrchestrator::new(Arc::new(MockProxmox::new()), Arc::new(MockHostAgent::new()));
        let mut router = sample_router();
        // Install SFP+ into cage-0 while stopped.
        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.insert(
                "r1".into(),
                RuntimeNode {
                    node: router.clone(),
                    vmid: Some(100),
                    status: NodeRuntimeStatus::Stopped,
                    message: "off".into(),
                    has_radio: false,
                    template: "router".into(),
                },
            );
        }
        let res = orch
            .install_hardware_module(InstallModuleRequest {
                node_id: "r1".into(),
                slot_id: "cage-0".into(),
                module_type: HardwareModuleType::SfpPlus10GFiber,
            })
            .await
            .unwrap();
        router = res.node;
        let iface_id = router
            .physical
            .as_ref()
            .unwrap()
            .chassis_slots
            .iter()
            .find(|s| s.id == "cage-0")
            .unwrap()
            .interface_id
            .clone()
            .unwrap();

        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.get_mut("r1").unwrap().node = router;
            rt.links.insert(
                "L1".into(),
                RuntimeLink {
                    link: Link {
                        id: "L1".into(),
                        source_node_id: "r1".into(),
                        source_interface_id: iface_id,
                        target_node_id: "sw1".into(),
                        target_interface_id: "eth0".into(),
                        link_type: LinkType::Wired,
                        degradation: None,
                        negotiated_speed_mbps: Some(10_000),
                    },
                    provisioned: true,
                },
            );
        }

        let err = orch
            .remove_hardware_module(RemoveModuleRequest {
                node_id: "r1".into(),
                slot_id: "cage-0".into(),
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Scollega il cavo"));
    }

    #[tokio::test]
    async fn connect_nodes_autoneg_and_media_mismatch() {
        let orch =
            LabOrchestrator::new(Arc::new(MockProxmox::new()), Arc::new(MockHostAgent::new()));
        let mut pc = sample_pc();
        // Put Copper10G in free PCIe slot.
        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.insert(
                "pc1".into(),
                RuntimeNode {
                    node: pc.clone(),
                    vmid: Some(101),
                    status: NodeRuntimeStatus::Stopped,
                    message: "off".into(),
                    has_radio: false,
                    template: "host".into(),
                },
            );
        }
        let installed = orch
            .install_hardware_module(InstallModuleRequest {
                node_id: "pc1".into(),
                slot_id: "pcie-1".into(),
                module_type: HardwareModuleType::Copper10G,
            })
            .await
            .unwrap();
        pc = installed.node;
        let pc_iface = pc
            .physical
            .as_ref()
            .unwrap()
            .chassis_slots
            .iter()
            .find(|s| s.id == "pcie-1")
            .unwrap()
            .interface_id
            .clone()
            .unwrap();

        let mut sw = sample_router();
        sw.id = "sw1".into();
        sw.name = "SW1".into();
        sw.node_type = NodeType::Switch;
        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.insert(
                "sw1".into(),
                RuntimeNode {
                    node: sw.clone(),
                    vmid: Some(102),
                    status: NodeRuntimeStatus::Stopped,
                    message: "off".into(),
                    has_radio: false,
                    template: "switch".into(),
                },
            );
        }
        // Switch gets Copper1G in a PCIe-style install? Switches use cages — install nothing,
        // eth0 fallback is Copper1G. For fiber mismatch test install SFP+.
        let fiber = orch
            .install_hardware_module(InstallModuleRequest {
                node_id: "sw1".into(),
                slot_id: "cage-0".into(),
                module_type: HardwareModuleType::SfpPlus10GFiber,
            })
            .await
            .unwrap();
        let sw_fiber_iface = fiber
            .node
            .physical
            .as_ref()
            .unwrap()
            .chassis_slots
            .iter()
            .find(|s| s.id == "cage-0")
            .unwrap()
            .interface_id
            .clone()
            .unwrap();

        {
            let mut rt = orch.runtime.write().await;
            rt.nodes.get_mut("pc1").unwrap().node = pc.clone();
            rt.nodes.get_mut("pc1").unwrap().status = NodeRuntimeStatus::Ready;
            rt.nodes.get_mut("sw1").unwrap().node = fiber.node.clone();
            rt.nodes.get_mut("sw1").unwrap().status = NodeRuntimeStatus::Ready;
        }

        // Copper10G + SFP+ → blocked
        let err = orch
            .connect_nodes(ConnectNodesRequest {
                link_id: "bad".into(),
                source_node_id: "pc1".into(),
                source_iface: pc_iface.clone(),
                target_node_id: "sw1".into(),
                target_iface: sw_fiber_iface,
                degradation: None,
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Incompatibilità fisica"));

        // Copper10G PC + Copper1G switch eth0 → 1000 Mbps
        let link = orch
            .connect_nodes(ConnectNodesRequest {
                link_id: "ok".into(),
                source_node_id: "pc1".into(),
                source_iface: pc_iface,
                target_node_id: "sw1".into(),
                target_iface: "eth0".into(),
                degradation: None,
            })
            .await
            .unwrap();
        assert_eq!(link.negotiated_speed_mbps, Some(1_000));
        assert_eq!(
            link.degradation.as_ref().and_then(|d| d.bandwidth_mbps),
            Some(1_000.0)
        );
    }

    #[tokio::test]
    async fn update_wireless_coordinates_updates_runtime() {
        let orch =
            LabOrchestrator::new(Arc::new(MockProxmox::new()), Arc::new(MockHostAgent::new()));
        {
            let mut rt = orch.runtime.write().await;
            let mut n = sample_router();
            n.id = "pc1".into();
            rt.nodes.insert(
                "pc1".into(),
                RuntimeNode {
                    node: n,
                    vmid: Some(101),
                    status: NodeRuntimeStatus::Ready,
                    message: "on".into(),
                    has_radio: true,
                    template: "host".into(),
                },
            );
        }
        orch.update_wireless_coordinates(vec![WirelessPositionUpdate {
            node_id: "pc1".into(),
            x: 55.0,
            y: 66.0,
        }])
        .await
        .unwrap();
        let rt = orch.runtime.read().await;
        let n = &rt.nodes.get("pc1").unwrap().node;
        assert_eq!(n.position.x, 55.0);
        assert_eq!(n.physical.as_ref().unwrap().floor_x, Some(55.0));
    }

    #[test]
    fn rejects_wrong_cage_form_factor() {
        assert!(!HardwareModuleType::Copper10G.fits_slot(SlotFormFactor::SfpPlus));
        assert!(HardwareModuleType::SfpPlus10GFiber.fits_slot(SlotFormFactor::SfpPlus));
        assert!(HardwareModuleType::Qsfp28_100GFiber.fits_slot(SlotFormFactor::Qsfp28));
        let ok = negotiate_link(
            &HardwareModuleType::SfpPlus10GFiber,
            &HardwareModuleType::SfpPlus10GFiber,
        )
        .unwrap();
        assert_eq!(ok.negotiated_speed_mbps, 10_000);
    }
}
