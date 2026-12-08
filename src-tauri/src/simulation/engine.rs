//! Simulation session: capture ingest, ring buffer, mode lifecycle.

use std::collections::VecDeque;
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::broadcast;

use crate::models::{SimulationPacket, Topology};
use crate::simulation::packet_correlator::{correlate_packet, TopologyIndex};

pub const PACKET_RING_CAPACITY: usize = 5_000;
pub const PACKET_CAPTURED_EVENT: &str = "simulation://packet-captured";

#[derive(Debug)]
pub struct SimulationEngine {
    enabled: Mutex<bool>,
    index: Mutex<TopologyIndex>,
    ring: Mutex<VecDeque<SimulationPacket>>,
    packet_tx: broadcast::Sender<SimulationPacket>,
}

impl Default for SimulationEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationEngine {
    pub fn new() -> Self {
        let (packet_tx, _) = broadcast::channel(256);
        Self {
            enabled: Mutex::new(false),
            index: Mutex::new(TopologyIndex::default()),
            ring: Mutex::new(VecDeque::with_capacity(PACKET_RING_CAPACITY)),
            packet_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SimulationPacket> {
        self.packet_tx.subscribe()
    }

    pub fn is_enabled(&self) -> bool {
        *self.enabled.lock()
    }

    pub fn set_topology(&self, topo: &Topology) {
        *self.index.lock() = TopologyIndex::from_topology(topo);
    }

    pub fn register_vlan(&self, vlan: u16, link_id: &str) {
        crate::simulation::packet_correlator::register_vlan(&mut self.index.lock(), vlan, link_id);
    }

    pub fn enable(&self) {
        *self.enabled.lock() = true;
    }

    pub fn disable(&self) {
        *self.enabled.lock() = false;
    }

    pub fn clear(&self) {
        self.ring.lock().clear();
    }

    /// Ingest one `tshark -T ek` JSON line (or object).
    pub fn ingest_ek_line(&self, line: &str) -> Option<SimulationPacket> {
        if !*self.enabled.lock() {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let ek: Value = serde_json::from_str(trimmed).ok()?;
        // Skip non-packet EK control lines (index metadata).
        if ek.get("layers").is_none() && ek.get("Layers").is_none() {
            // Some lines wrap layers at top-level only for frame events.
            if ek.get("eth").is_none() && ek.get("frame").is_none() {
                return None;
            }
        }
        let pkt = correlate_packet(&ek, &self.index.lock());
        self.push(pkt.clone());
        let _ = self.packet_tx.send(pkt.clone());
        Some(pkt)
    }

    fn push(&self, pkt: SimulationPacket) {
        let mut ring = self.ring.lock();
        if ring.len() >= PACKET_RING_CAPACITY {
            ring.pop_front();
        }
        ring.push_back(pkt);
    }

    pub fn snapshot(&self) -> Vec<SimulationPacket> {
        self.ring.lock().iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.ring.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub type SharedSimulation = Arc<SimulationEngine>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Interface, MediaType, Node, NodeType, Position, Topology};

    #[test]
    fn ring_buffer_caps_at_5000() {
        let eng = SimulationEngine::new();
        eng.enable();
        let mut topo = Topology::empty("t");
        topo.nodes.push(Node {
            id: "a".into(),
            name: "A".into(),
            node_type: NodeType::Host,
            position: Position { x: 0.0, y: 0.0 },
            interfaces: vec![Interface {
                id: "i".into(),
                name: "eth0".into(),
                mac: Some("02:00:00:00:00:01".into()),
                ipv4: Some("10.0.0.1/24".into()),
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
        eng.set_topology(&topo);

        let line = r#"{"layers":{"frame":{"frame_frame_len":"64"},"eth":{"eth_eth_src":"02:00:00:00:00:01","eth_eth_dst":"ff:ff:ff:ff:ff:ff"},"arp":{"arp_arp_src_proto_ipv4":"10.0.0.1","arp_arp_dst_proto_ipv4":"10.0.0.2"}}}"#;
        for _ in 0..PACKET_RING_CAPACITY + 25 {
            assert!(eng.ingest_ek_line(line).is_some());
        }
        assert_eq!(eng.len(), PACKET_RING_CAPACITY);
    }
}
