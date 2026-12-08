//! Correlate tshark EK frames to topology nodes / links via MAC, IP, VLAN.

use std::collections::HashMap;

use serde_json::Value;
use uuid::Uuid;

use crate::models::{Node, PacketHop, SimulationPacket, Topology};
use crate::simulation::osi_mapper::{
    detect_protocol, ips_from_ek, macs_from_ek, map_ek_packet, payload_size, timestamp_ms_from_ek,
    ttl_from_ek, vlan_from_ek,
};

#[derive(Debug, Default, Clone)]
pub struct TopologyIndex {
    mac_to_node: HashMap<String, String>,
    ip_to_node: HashMap<String, String>,
    vlan_to_link: HashMap<u16, String>,
    /// Undirected adjacency: node → [(peer, link_id)]
    adj: HashMap<String, Vec<(String, String)>>,
}

impl TopologyIndex {
    pub fn from_topology(topo: &Topology) -> Self {
        let mut idx = Self::default();
        for node in &topo.nodes {
            index_node(&mut idx, node);
        }
        for link in &topo.links {
            idx.adj
                .entry(link.source_node_id.clone())
                .or_default()
                .push((link.target_node_id.clone(), link.id.clone()));
            idx.adj
                .entry(link.target_node_id.clone())
                .or_default()
                .push((link.source_node_id.clone(), link.id.clone()));
        }
        idx
    }

    pub fn resolve_node_by_mac(&self, mac: &str) -> Option<&str> {
        self.mac_to_node
            .get(&normalize_mac(mac))
            .map(String::as_str)
    }

    pub fn resolve_node_by_ip(&self, ip: &str) -> Option<&str> {
        self.ip_to_node.get(ip.trim()).map(String::as_str)
    }

    pub fn resolve_link_by_vlan(&self, vlan: u16) -> Option<&str> {
        self.vlan_to_link.get(&vlan).map(String::as_str)
    }
}

fn index_node(idx: &mut TopologyIndex, node: &Node) {
    for iface in &node.interfaces {
        if let Some(mac) = &iface.mac {
            idx.mac_to_node.insert(normalize_mac(mac), node.id.clone());
        }
        if let Some(ip) = &iface.ipv4 {
            let host = ip.split('/').next().unwrap_or(ip);
            idx.ip_to_node.insert(host.to_string(), node.id.clone());
        }
        if let Some(ip) = &iface.ipv6 {
            let host = ip.split('/').next().unwrap_or(ip);
            idx.ip_to_node.insert(host.to_string(), node.id.clone());
        }
    }
}

fn normalize_mac(mac: &str) -> String {
    mac.trim().to_ascii_lowercase()
}

/// Build a SimulationPacket from one EK JSON object + topology index.
pub fn correlate_packet(ek: &Value, index: &TopologyIndex) -> SimulationPacket {
    let (src_mac, dst_mac) = macs_from_ek(ek);
    let (src_ip, dst_ip) = ips_from_ek(ek);
    let vlan = vlan_from_ek(ek);
    let protocol = detect_protocol(ek);
    let (inbound, outbound) = map_ek_packet(ek);

    let src_node = src_mac
        .as_deref()
        .and_then(|m| index.resolve_node_by_mac(m))
        .or_else(|| src_ip.as_deref().and_then(|i| index.resolve_node_by_ip(i)))
        .unwrap_or("unknown")
        .to_string();
    let dst_node = dst_mac
        .as_deref()
        .and_then(|m| index.resolve_node_by_mac(m))
        .or_else(|| dst_ip.as_deref().and_then(|i| index.resolve_node_by_ip(i)))
        .unwrap_or("unknown")
        .to_string();

    let link_id = vlan
        .and_then(|v| index.resolve_link_by_vlan(v).map(|s| s.to_string()))
        .or_else(|| {
            index.adj.get(&src_node).and_then(|peers| {
                peers
                    .iter()
                    .find(|(peer, _)| peer == &dst_node)
                    .map(|(_, lid)| lid.clone())
            })
        });

    let hops = build_hops(&src_node, &dst_node, link_id.as_deref(), index);
    let path: Vec<String> = hops.iter().map(|h| h.node_id.clone()).collect();

    let summary = format!(
        "{protocol} {} → {}",
        src_ip.as_deref().or(src_mac.as_deref()).unwrap_or("?"),
        dst_ip.as_deref().or(dst_mac.as_deref()).unwrap_or("?")
    );

    SimulationPacket {
        id: Uuid::new_v4().to_string(),
        source_node_id: src_node,
        destination_node_id: dst_node,
        protocol,
        payload_size: payload_size(ek),
        ttl: ttl_from_ek(ek),
        timestamp_ms: timestamp_ms_from_ek(ek),
        path,
        link_id,
        src_mac,
        dst_mac,
        src_ip,
        dst_ip,
        vlan_id: vlan,
        summary,
        hops,
        inbound_layers: inbound,
        outbound_layers: outbound,
        raw_ek: None,
    }
}

fn build_hops(
    src: &str,
    dst: &str,
    link_id: Option<&str>,
    index: &TopologyIndex,
) -> Vec<PacketHop> {
    let mut hops = vec![PacketHop {
        node_id: src.into(),
        link_id: link_id.map(|s| s.to_string()),
        iface: None,
    }];
    if src != dst && dst != "unknown" {
        // Direct edge or BFS one intermediate.
        if let Some(peers) = index.adj.get(src) {
            if let Some((_, lid)) = peers.iter().find(|(p, _)| p == dst) {
                hops.push(PacketHop {
                    node_id: dst.into(),
                    link_id: Some(lid.clone()),
                    iface: None,
                });
                return hops;
            }
            // one hop via switch/router
            for (mid, lid1) in peers {
                if let Some(mid_peers) = index.adj.get(mid) {
                    if let Some((_, lid2)) = mid_peers.iter().find(|(p, _)| p == dst) {
                        hops.push(PacketHop {
                            node_id: mid.clone(),
                            link_id: Some(lid1.clone()),
                            iface: None,
                        });
                        hops.push(PacketHop {
                            node_id: dst.into(),
                            link_id: Some(lid2.clone()),
                            iface: None,
                        });
                        return hops;
                    }
                }
            }
        }
        hops.push(PacketHop {
            node_id: dst.into(),
            link_id: link_id.map(|s| s.to_string()),
            iface: None,
        });
    }
    hops
}

/// Register VLAN tagging observed on OVS links (called by orchestrator when links provision).
pub fn register_vlan(index: &mut TopologyIndex, vlan: u16, link_id: &str) {
    index.vlan_to_link.insert(vlan, link_id.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Interface, MediaType, Node, NodeType, Position, Topology};
    use serde_json::json;

    fn sample_topo() -> Topology {
        let mut t = Topology::empty("lab");
        t.nodes.push(Node {
            id: "pc1".into(),
            name: "PC-1".into(),
            node_type: NodeType::Host,
            position: Position { x: 0.0, y: 0.0 },
            interfaces: vec![Interface {
                id: "i1".into(),
                name: "eth0".into(),
                mac: Some("02:00:00:00:00:01".into()),
                ipv4: Some("192.168.10.2/24".into()),
                ipv6: None,
                media: MediaType::Ethernet,
                enabled: true,
                mtu: 1500,
            }],
            services: vec![],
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
        });
        t.nodes.push(Node {
            id: "srv".into(),
            name: "SRV".into(),
            node_type: NodeType::Server,
            position: Position { x: 1.0, y: 0.0 },
            interfaces: vec![Interface {
                id: "i1".into(),
                name: "eth0".into(),
                mac: Some("02:00:00:00:00:0a".into()),
                ipv4: Some("192.168.10.10/24".into()),
                ipv6: None,
                media: MediaType::Ethernet,
                enabled: true,
                mtu: 1500,
            }],
            services: vec![],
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
        });
        t
    }

    #[test]
    fn correlates_by_mac_and_ip() {
        let idx = TopologyIndex::from_topology(&sample_topo());
        let ek = json!({
            "layers": {
                "frame": { "frame_frame_len": "64" },
                "eth": {
                    "eth_eth_src": "02:00:00:00:00:01",
                    "eth_eth_dst": "02:00:00:00:00:0a"
                },
                "ip": {
                    "ip_ip_src": "192.168.10.2",
                    "ip_ip_dst": "192.168.10.10",
                    "ip_ip_ttl": "64"
                },
                "icmp": { "icmp_icmp_type": "8" }
            }
        });
        let pkt = correlate_packet(&ek, &idx);
        assert_eq!(pkt.source_node_id, "pc1");
        assert_eq!(pkt.destination_node_id, "srv");
        assert!(!pkt.inbound_layers.is_empty());
    }
}
