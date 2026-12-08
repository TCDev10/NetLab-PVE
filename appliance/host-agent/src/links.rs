//! Wired link lifecycle: OVS VLAN isolation + tc netem degradation.

use crate::error::{HostError, HostResult};
use crate::exec::validate_link_id;
use crate::ovs_driver::{self, DEFAULT_BRIDGE};
use crate::state::{HostResourceState, NodeEndpoint, WiredLinkInfo, WiredLinkRequest};
use crate::tc_netem_driver::{self, LinkDegradation};
use crate::wireless;

pub fn upsert_wired_link(
    state: &mut HostResourceState,
    req: WiredLinkRequest,
) -> HostResult<WiredLinkInfo> {
    validate_link_id(&req.link_id)?;
    validate_endpoint(&req.node_a)?;
    validate_endpoint(&req.node_b)?;
    req.degradation.validate()?;

    let bridge = req.bridge.clone().unwrap_or_else(|| state.bridge.clone());
    ovs_driver::ensure_bridge_name(&bridge)?;

    // Idempotent: reuse VLAN if link_id already known.
    let vlan_id = state.vlan_pool.allocate_for_link(&req.link_id)?;

    let veth_a = state
        .veth_resolver
        .resolve(req.node_a.vmid, &req.node_a.iface)?;
    let veth_b = state
        .veth_resolver
        .resolve(req.node_b.vmid, &req.node_b.iface)?;

    let mut cmds = Vec::new();
    cmds.extend(ovs_driver::attach_port_vlan(&bridge, &veth_a, vlan_id)?);
    cmds.extend(ovs_driver::attach_port_vlan(&bridge, &veth_b, vlan_id)?);

    if req.degradation.is_empty() {
        cmds.extend(tc_netem_driver::clear_netem(&veth_a)?);
        cmds.extend(tc_netem_driver::clear_netem(&veth_b)?);
    } else {
        cmds.extend(tc_netem_driver::apply_netem(&veth_a, &req.degradation)?);
        cmds.extend(tc_netem_driver::apply_netem(&veth_b, &req.degradation)?);
    }

    let info = WiredLinkInfo {
        link_id: req.link_id.clone(),
        vlan_id,
        bridge,
        node_a: req.node_a,
        node_b: req.node_b,
        veth_a,
        veth_b,
        degradation: req.degradation,
        equivalent_cli_commands: cmds,
    };
    state.links.insert(req.link_id, info.clone());
    Ok(info)
}

pub fn update_degradation(
    state: &mut HostResourceState,
    link_id: &str,
    degradation: LinkDegradation,
) -> HostResult<WiredLinkInfo> {
    validate_link_id(link_id)?;
    degradation.validate()?;
    let link = state
        .links
        .get_mut(link_id)
        .ok_or_else(|| HostError::LinkNotFound(link_id.to_string()))?;

    let mut cmds = Vec::new();
    if degradation.is_empty() {
        cmds.extend(tc_netem_driver::clear_netem(&link.veth_a)?);
        cmds.extend(tc_netem_driver::clear_netem(&link.veth_b)?);
    } else {
        cmds.extend(tc_netem_driver::apply_netem(&link.veth_a, &degradation)?);
        cmds.extend(tc_netem_driver::apply_netem(&link.veth_b, &degradation)?);
    }
    link.degradation = degradation;
    link.equivalent_cli_commands = cmds;
    Ok(link.clone())
}

pub fn delete_wired_link(
    state: &mut HostResourceState,
    link_id: &str,
) -> HostResult<WiredLinkInfo> {
    validate_link_id(link_id)?;
    let link = state
        .links
        .remove(link_id)
        .ok_or_else(|| HostError::LinkNotFound(link_id.to_string()))?;

    let mut cmds = Vec::new();
    cmds.extend(tc_netem_driver::clear_netem(&link.veth_a)?);
    cmds.extend(tc_netem_driver::clear_netem(&link.veth_b)?);
    cmds.extend(ovs_driver::detach_port(&link.bridge, &link.veth_a)?);
    cmds.extend(ovs_driver::detach_port(&link.bridge, &link.veth_b)?);
    state.vlan_pool.release_link(link_id);

    let mut out = link;
    out.equivalent_cli_commands = cmds;
    Ok(out)
}

pub fn cleanup_all(state: &mut HostResourceState) -> HostResult<Vec<String>> {
    let ids: Vec<String> = state.links.keys().cloned().collect();
    let mut cmds = Vec::new();
    for id in ids {
        match delete_wired_link(state, &id) {
            Ok(info) => cmds.extend(info.equivalent_cli_commands),
            Err(e) => tracing::warn!("cleanup link {id}: {e}"),
        }
    }
    // Sweep any leftover NetLab-annotated ports on the default bridge.
    let bridge = if state.bridge.is_empty() {
        DEFAULT_BRIDGE.to_string()
    } else {
        state.bridge.clone()
    };
    cmds.extend(ovs_driver::cleanup_netlab_bridge(&bridge)?);
    cmds.extend(wireless::cleanup_radios(state)?);
    state.vlan_pool.clear();
    state.links.clear();
    Ok(cmds)
}

fn validate_endpoint(ep: &NodeEndpoint) -> HostResult<()> {
    if ep.vmid == 0 {
        return Err(HostError::InvalidArgument("vmid non valido".into()));
    }
    crate::exec::validate_iface_name(&ep.iface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::set_dry_run;
    use crate::state::HostResourceState;
    use crate::veth_resolve::{MapVethResolver, VethResolver};
    use std::sync::Arc;

    fn state_with_map() -> HostResourceState {
        let resolver = Arc::new(MapVethResolver::default());
        resolver.register(100, "eth0", "veth100a").unwrap();
        resolver.register(101, "eth0", "veth101a").unwrap();
        HostResourceState::new(resolver)
    }

    #[test]
    fn idempotent_upsert_reuses_vlan() {
        set_dry_run(true);
        let mut state = state_with_map();
        let req = WiredLinkRequest {
            link_id: "wire-1".into(),
            node_a: NodeEndpoint {
                vmid: 100,
                iface: "eth0".into(),
            },
            node_b: NodeEndpoint {
                vmid: 101,
                iface: "eth0".into(),
            },
            degradation: LinkDegradation {
                latency_ms: Some(10.0),
                jitter_ms: Some(2.0),
                packet_loss_percent: Some(0.5),
                bandwidth_mbps: Some(100.0),
            },
            bridge: None,
        };
        let a = upsert_wired_link(&mut state, req.clone()).unwrap();
        let b = upsert_wired_link(&mut state, req).unwrap();
        assert_eq!(a.vlan_id, b.vlan_id);
        assert_eq!(a.vlan_id, 100);
        assert_eq!(state.links.len(), 1);
        assert!(a
            .equivalent_cli_commands
            .iter()
            .any(|c| c.contains("ovs-vsctl")));
        assert!(a
            .equivalent_cli_commands
            .iter()
            .any(|c| c.contains("tc qdisc replace")));
        set_dry_run(false);
    }
}
