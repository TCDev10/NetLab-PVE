//! Simulation Mode: passive tshark capture correlation + PDU generators.

pub mod engine;
pub mod osi_mapper;
pub mod packet_correlator;
pub mod pdu_generator;

pub use engine::{SharedSimulation, SimulationEngine, PACKET_CAPTURED_EVENT, PACKET_RING_CAPACITY};
pub use pdu_generator::{ComplexPduKind, ComplexPduSpec, SimplePduRequest};
