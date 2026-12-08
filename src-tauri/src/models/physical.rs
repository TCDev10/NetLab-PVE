//! Physical workspace: site hierarchy, rack placement, modular chassis slots,
//! NIC / transceiver catalog, and media auto-negotiation helpers.

use serde::{Deserialize, Serialize};

use crate::models::NodeType;

/// Physical transmission medium for a NIC / transceiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhysicalMedium {
    Copper,
    Fiber,
    Wireless,
    Serial,
    /// Bridges copper RJ45 ↔ fiber SFP+ at equal line rate.
    MediaConverter,
}

/// Slot form-factor on a chassis (PCIe NIC bay vs optical cage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SlotFormFactor {
    /// PCIe NIC slot on PC / Laptop / Server.
    #[default]
    PcieNic,
    Sfp,
    SfpPlus,
    Sfp28,
    QsfpPlus,
    Qsfp28,
}

impl SlotFormFactor {
    pub fn label(&self) -> &'static str {
        match self {
            Self::PcieNic => "PCIe NIC",
            Self::Sfp => "SFP",
            Self::SfpPlus => "SFP+",
            Self::Sfp28 => "SFP28",
            Self::QsfpPlus => "QSFP+",
            Self::Qsfp28 => "QSFP28",
        }
    }
}

/// Complete NIC / transceiver catalog (`NicModuleSpec`).
///
/// Legacy topology strings (`ethernet1g`, `sfp_plus`, `wifi7_card`, …) remain
/// deserializable via `alias` / `rename` for backward compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareModuleType {
    #[serde(rename = "copper_100_m")]
    Copper100M,
    #[serde(rename = "copper_1_g", alias = "ethernet1g")]
    Copper1G,
    #[serde(rename = "copper_2_5_g", alias = "multi_gigabit")]
    Copper2_5G,
    #[serde(rename = "copper_5_g")]
    Copper5G,
    #[serde(rename = "copper_10_g")]
    Copper10G,
    #[serde(rename = "sfp_1_g_fiber")]
    Sfp1GFiber,
    #[serde(
        rename = "sfp_plus_10_g_fiber",
        alias = "sfp_plus",
        alias = "sfp28_10g"
    )]
    SfpPlus10GFiber,
    #[serde(rename = "sfp28_25_g_fiber")]
    Sfp28_25GFiber,
    #[serde(rename = "qsfp_plus_40_g_fiber")]
    QsfpPlus40GFiber,
    #[serde(rename = "qsfp28_100_g_fiber")]
    Qsfp28_100GFiber,
    #[serde(rename = "wifi7_mlo_card", alias = "wifi7_card")]
    Wifi7MloCard,
    #[serde(rename = "media_converter_10_g_copper_to_sfp_plus")]
    MediaConverter10GCopperToSfpPlus,
    #[serde(rename = "serial")]
    Serial,
}

/// Alias kept for docs / TypeScript naming parity.
pub type NicModuleSpec = HardwareModuleType;

impl HardwareModuleType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Copper100M => "100BASE-TX (RJ45)",
            Self::Copper1G => "1000BASE-T (RJ45)",
            Self::Copper2_5G => "2.5GBASE-T (RJ45)",
            Self::Copper5G => "5GBASE-T (RJ45)",
            Self::Copper10G => "10GBASE-T (RJ45)",
            Self::Sfp1GFiber => "1000BASE-SX/LX (SFP)",
            Self::SfpPlus10GFiber => "10GBASE-SR/LR (SFP+)",
            Self::Sfp28_25GFiber => "25GBASE-SR (SFP28)",
            Self::QsfpPlus40GFiber => "40GBASE-SR4 (QSFP+)",
            Self::Qsfp28_100GFiber => "100GBASE-SR4/LR4 (QSFP28)",
            Self::Wifi7MloCard => "Wi-Fi 7 MLO (802.11be)",
            Self::MediaConverter10GCopperToSfpPlus => "Media Converter 10G Cu↔SFP+",
            Self::Serial => "Serial",
        }
    }

    pub fn speed_badge(&self) -> &'static str {
        match self {
            Self::Copper100M => "100M",
            Self::Copper1G | Self::Sfp1GFiber => "1G",
            Self::Copper2_5G => "2.5G",
            Self::Copper5G => "5G",
            Self::Copper10G | Self::SfpPlus10GFiber | Self::MediaConverter10GCopperToSfpPlus => {
                "10G"
            }
            Self::Sfp28_25GFiber => "25G",
            Self::QsfpPlus40GFiber => "40G",
            Self::Qsfp28_100GFiber => "100G",
            Self::Wifi7MloCard => "Wi-Fi 7",
            Self::Serial => "Serial",
        }
    }

    pub fn connector(&self) -> &'static str {
        match self {
            Self::Copper100M
            | Self::Copper1G
            | Self::Copper2_5G
            | Self::Copper5G
            | Self::Copper10G => "RJ45",
            Self::Sfp1GFiber | Self::SfpPlus10GFiber | Self::Sfp28_25GFiber => "LC Fiber",
            Self::QsfpPlus40GFiber | Self::Qsfp28_100GFiber => "MPO Fiber",
            Self::Wifi7MloCard => "Antenna",
            Self::MediaConverter10GCopperToSfpPlus => "RJ45↔LC",
            Self::Serial => "DB9/RJ45 console",
        }
    }

    pub fn standard(&self) -> &'static str {
        match self {
            Self::Copper100M => "100BASE-TX",
            Self::Copper1G => "1000BASE-T",
            Self::Copper2_5G => "2.5GBASE-T",
            Self::Copper5G => "5GBASE-T",
            Self::Copper10G => "10GBASE-T",
            Self::Sfp1GFiber => "1000BASE-SX/LX",
            Self::SfpPlus10GFiber => "10GBASE-SR/LR",
            Self::Sfp28_25GFiber => "25GBASE-SR",
            Self::QsfpPlus40GFiber => "40GBASE-SR4",
            Self::Qsfp28_100GFiber => "100GBASE-SR4/LR4",
            Self::Wifi7MloCard => "802.11be",
            Self::MediaConverter10GCopperToSfpPlus => "10G Cu↔SFP+",
            Self::Serial => "RS-232",
        }
    }

    pub fn max_speed_mbps(&self) -> u64 {
        match self {
            Self::Copper100M => 100,
            Self::Copper1G | Self::Sfp1GFiber => 1_000,
            Self::Copper2_5G => 2_500,
            Self::Copper5G => 5_000,
            Self::Copper10G | Self::SfpPlus10GFiber | Self::MediaConverter10GCopperToSfpPlus => {
                10_000
            }
            Self::Sfp28_25GFiber => 25_000,
            Self::QsfpPlus40GFiber => 40_000,
            Self::Qsfp28_100GFiber => 100_000,
            Self::Wifi7MloCard => 46_080, // theoretical MLO aggregate
            Self::Serial => 0,
        }
    }

    pub fn medium(&self) -> PhysicalMedium {
        match self {
            Self::Copper100M
            | Self::Copper1G
            | Self::Copper2_5G
            | Self::Copper5G
            | Self::Copper10G => PhysicalMedium::Copper,
            Self::Sfp1GFiber
            | Self::SfpPlus10GFiber
            | Self::Sfp28_25GFiber
            | Self::QsfpPlus40GFiber
            | Self::Qsfp28_100GFiber => PhysicalMedium::Fiber,
            Self::Wifi7MloCard => PhysicalMedium::Wireless,
            Self::MediaConverter10GCopperToSfpPlus => PhysicalMedium::MediaConverter,
            Self::Serial => PhysicalMedium::Serial,
        }
    }

    pub fn creates_wireless(&self) -> bool {
        matches!(self, Self::Wifi7MloCard)
    }

    pub fn creates_serial(&self) -> bool {
        matches!(self, Self::Serial)
    }

    pub fn iface_prefix(&self) -> &'static str {
        match self {
            Self::Wifi7MloCard => "wlan",
            Self::Serial => "serial",
            Self::Sfp1GFiber
            | Self::SfpPlus10GFiber
            | Self::Sfp28_25GFiber
            | Self::QsfpPlus40GFiber
            | Self::Qsfp28_100GFiber
            | Self::MediaConverter10GCopperToSfpPlus => "Te",
            Self::Copper2_5G | Self::Copper5G | Self::Copper10G => "mge",
            Self::Copper100M | Self::Copper1G => "Gi",
        }
    }

    /// Whether this module may be seated in the given chassis slot form-factor.
    pub fn fits_slot(&self, slot: SlotFormFactor) -> bool {
        match slot {
            SlotFormFactor::PcieNic => matches!(
                self,
                Self::Copper100M
                    | Self::Copper1G
                    | Self::Copper2_5G
                    | Self::Copper5G
                    | Self::Copper10G
                    | Self::Sfp1GFiber
                    | Self::SfpPlus10GFiber
                    | Self::Sfp28_25GFiber
                    | Self::QsfpPlus40GFiber
                    | Self::Qsfp28_100GFiber
                    | Self::Wifi7MloCard
                    | Self::MediaConverter10GCopperToSfpPlus
                    | Self::Serial
            ),
            SlotFormFactor::Sfp => matches!(self, Self::Sfp1GFiber),
            SlotFormFactor::SfpPlus => {
                matches!(self, Self::Sfp1GFiber | Self::SfpPlus10GFiber)
            }
            SlotFormFactor::Sfp28 => matches!(
                self,
                Self::Sfp1GFiber | Self::SfpPlus10GFiber | Self::Sfp28_25GFiber
            ),
            SlotFormFactor::QsfpPlus => matches!(self, Self::QsfpPlus40GFiber),
            SlotFormFactor::Qsfp28 => {
                matches!(self, Self::QsfpPlus40GFiber | Self::Qsfp28_100GFiber)
            }
        }
    }
}

/// Result of media compatibility + speed auto-negotiation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkNegotiation {
    pub negotiated_speed_mbps: u64,
    pub medium: PhysicalMedium,
}

/// Verify copper/fiber/wireless compatibility and compute negotiated line rate.
pub fn negotiate_link(
    a: &HardwareModuleType,
    b: &HardwareModuleType,
) -> Result<LinkNegotiation, String> {
    if a.creates_serial() || b.creates_serial() {
        if a.creates_serial() && b.creates_serial() {
            return Ok(LinkNegotiation {
                negotiated_speed_mbps: 0,
                medium: PhysicalMedium::Serial,
            });
        }
        return Err(
            "Incompatibilità fisica: porta seriale collegabile solo a un'altra porta seriale"
                .into(),
        );
    }

    if a.creates_wireless() || b.creates_wireless() {
        if a.creates_wireless() && b.creates_wireless() {
            return Ok(LinkNegotiation {
                negotiated_speed_mbps: a.max_speed_mbps().min(b.max_speed_mbps()),
                medium: PhysicalMedium::Wireless,
            });
        }
        return Err(
            "Incompatibilità fisica: scheda Wi-Fi non collegabile con cavo Ethernet/fibra".into(),
        );
    }

    let ma = a.medium();
    let mb = b.medium();
    let compatible = match (ma, mb) {
        (PhysicalMedium::Copper, PhysicalMedium::Copper)
        | (PhysicalMedium::Fiber, PhysicalMedium::Fiber) => true,
        (PhysicalMedium::MediaConverter, PhysicalMedium::Copper)
        | (PhysicalMedium::Copper, PhysicalMedium::MediaConverter)
        | (PhysicalMedium::MediaConverter, PhysicalMedium::Fiber)
        | (PhysicalMedium::Fiber, PhysicalMedium::MediaConverter)
        | (PhysicalMedium::MediaConverter, PhysicalMedium::MediaConverter) => true,
        (PhysicalMedium::Copper, PhysicalMedium::Fiber)
        | (PhysicalMedium::Fiber, PhysicalMedium::Copper) => false,
        _ => false,
    };

    if !compatible {
        return Err(
            "Incompatibilità fisica: impossibile collegare rame RJ45 a fibra ottica senza Media Converter"
                .into(),
        );
    }

    let medium = if matches!(ma, PhysicalMedium::MediaConverter)
        || matches!(mb, PhysicalMedium::MediaConverter)
    {
        PhysicalMedium::MediaConverter
    } else {
        ma
    };

    Ok(LinkNegotiation {
        negotiated_speed_mbps: a.max_speed_mbps().min(b.max_speed_mbps()),
        medium,
    })
}

/// One modular slot on a device chassis (front/rear).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSlot {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub form_factor: SlotFormFactor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<HardwareModuleType>,
    /// Interface created when a module is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_id: Option<String>,
}

/// Placement of a device in the physical site / rack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalPlacement {
    #[serde(default = "default_site")]
    pub site_id: String,
    #[serde(default = "default_building")]
    pub building_id: String,
    #[serde(default = "default_room")]
    pub room_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack_id: Option<String>,
    /// Starting rack unit (1 = top in our UI numbering).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack_unit: Option<u16>,
    #[serde(default = "default_height_u")]
    pub rack_height_u: u16,
    #[serde(default)]
    pub chassis_slots: Vec<HardwareSlot>,
    /// Floorplan coordinates in room meters/pixels (may mirror logical position).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_y: Option<f64>,
}

fn default_site() -> String {
    "intercity".into()
}
fn default_building() -> String {
    "sede-centrale".into()
}
fn default_room() -> String {
    "sala-server".into()
}
fn default_height_u() -> u16 {
    1
}

impl Default for PhysicalPlacement {
    fn default() -> Self {
        Self {
            site_id: default_site(),
            building_id: default_building(),
            room_id: default_room(),
            rack_id: Some("rack-01".into()),
            rack_unit: None,
            rack_height_u: 1,
            chassis_slots: default_pcie_nic_slots(),
            floor_x: None,
            floor_y: None,
        }
    }
}

/// Empty generic slots (legacy helper). Prefer typed builders below.
pub fn default_chassis_slots(count: usize) -> Vec<HardwareSlot> {
    (0..count)
        .map(|i| HardwareSlot {
            id: format!("slot-{i}"),
            label: format!("Slot {}", i + 1),
            form_factor: SlotFormFactor::PcieNic,
            module: None,
            interface_id: None,
        })
        .collect()
}

/// PC / Laptop / Server: 1× built-in Copper1G + 2 free PCIe expansion slots.
pub fn default_pcie_nic_slots() -> Vec<HardwareSlot> {
    vec![
        HardwareSlot {
            id: "pcie-0".into(),
            label: "PCIe Slot 0 (onboard)".into(),
            form_factor: SlotFormFactor::PcieNic,
            module: Some(HardwareModuleType::Copper1G),
            interface_id: Some("nic-onboard-gi0".into()),
        },
        HardwareSlot {
            id: "pcie-1".into(),
            label: "PCIe Slot 1".into(),
            form_factor: SlotFormFactor::PcieNic,
            module: None,
            interface_id: None,
        },
        HardwareSlot {
            id: "pcie-2".into(),
            label: "PCIe Slot 2".into(),
            form_factor: SlotFormFactor::PcieNic,
            module: None,
            interface_id: None,
        },
    ]
}

/// Router / Switch optical cages: mix of SFP+ and QSFP28.
pub fn default_cage_slots() -> Vec<HardwareSlot> {
    vec![
        HardwareSlot {
            id: "cage-0".into(),
            label: "Cage 0 (SFP+)".into(),
            form_factor: SlotFormFactor::SfpPlus,
            module: None,
            interface_id: None,
        },
        HardwareSlot {
            id: "cage-1".into(),
            label: "Cage 1 (SFP+)".into(),
            form_factor: SlotFormFactor::SfpPlus,
            module: None,
            interface_id: None,
        },
        HardwareSlot {
            id: "cage-2".into(),
            label: "Cage 2 (SFP28)".into(),
            form_factor: SlotFormFactor::Sfp28,
            module: None,
            interface_id: None,
        },
        HardwareSlot {
            id: "cage-3".into(),
            label: "Cage 3 (QSFP28)".into(),
            form_factor: SlotFormFactor::Qsfp28,
            module: None,
            interface_id: None,
        },
    ]
}

pub fn default_slots_for_node_type(node_type: &NodeType) -> Vec<HardwareSlot> {
    match node_type {
        NodeType::Host | NodeType::Server | NodeType::Cloud | NodeType::Wlc => {
            default_pcie_nic_slots()
        }
        NodeType::Router
        | NodeType::Switch
        | NodeType::Firewall
        | NodeType::FtthOlt
        | NodeType::FtthOnt => default_cage_slots(),
        _ => default_chassis_slots(2),
    }
}

impl PhysicalPlacement {
    pub fn for_rackable(rack_unit: u16, height_u: u16, _slots: usize) -> Self {
        Self {
            rack_id: Some("rack-01".into()),
            rack_unit: Some(rack_unit),
            rack_height_u: height_u.max(1),
            chassis_slots: default_cage_slots(),
            ..Self::default()
        }
    }

    pub fn for_rackable_typed(rack_unit: u16, height_u: u16, node_type: &NodeType) -> Self {
        Self {
            rack_id: Some("rack-01".into()),
            rack_unit: Some(rack_unit),
            rack_height_u: height_u.max(1),
            chassis_slots: default_slots_for_node_type(node_type),
            ..Self::default()
        }
    }

    pub fn for_floor_client(x: f64, y: f64) -> Self {
        Self {
            room_id: "lab-wifi".into(),
            rack_id: None,
            rack_unit: None,
            rack_height_u: 0,
            chassis_slots: default_pcie_nic_slots(),
            floor_x: Some(x),
            floor_y: Some(y),
            ..Self::default()
        }
    }
}

/// Resolve the NIC/transceiver backing an interface (slot module or Copper1G fallback).
pub fn module_for_interface(
    node: &crate::models::Node,
    iface_id_or_name: &str,
) -> HardwareModuleType {
    if let Some(phys) = node.physical.as_ref() {
        for slot in &phys.chassis_slots {
            if let Some(iid) = &slot.interface_id {
                if iid == iface_id_or_name {
                    if let Some(m) = &slot.module {
                        return m.clone();
                    }
                }
            }
        }
        // Match by interface name linked via slot after install.
        if let Some(iface) = node
            .interfaces
            .iter()
            .find(|i| i.id == iface_id_or_name || i.name == iface_id_or_name)
        {
            for slot in &phys.chassis_slots {
                if slot.interface_id.as_deref() == Some(iface.id.as_str()) {
                    if let Some(m) = &slot.module {
                        return m.clone();
                    }
                }
            }
        }
    }
    // Built-in / unslotted ethernet → assume 1G copper.
    if let Some(iface) = node
        .interfaces
        .iter()
        .find(|i| i.id == iface_id_or_name || i.name == iface_id_or_name)
    {
        return match iface.media {
            crate::models::MediaType::Wireless => HardwareModuleType::Wifi7MloCard,
            crate::models::MediaType::Serial => HardwareModuleType::Serial,
            crate::models::MediaType::Ethernet => HardwareModuleType::Copper1G,
        };
    }
    HardwareModuleType::Copper1G
}

#[cfg(test)]
mod nic_negotiation_tests {
    use super::*;

    #[test]
    fn copper10g_plus_copper1g_negotiates_1g() {
        let n = negotiate_link(
            &HardwareModuleType::Copper10G,
            &HardwareModuleType::Copper1G,
        )
        .unwrap();
        assert_eq!(n.negotiated_speed_mbps, 1_000);
        assert_eq!(n.medium, PhysicalMedium::Copper);
    }

    #[test]
    fn copper10g_plus_sfp_plus_blocked() {
        let err = negotiate_link(
            &HardwareModuleType::Copper10G,
            &HardwareModuleType::SfpPlus10GFiber,
        )
        .unwrap_err();
        assert!(err.contains("Incompatibilità fisica"));
        assert!(err.contains("Media Converter"));
    }

    #[test]
    fn sfp_plus_pair_negotiates_10g() {
        let n = negotiate_link(
            &HardwareModuleType::SfpPlus10GFiber,
            &HardwareModuleType::SfpPlus10GFiber,
        )
        .unwrap();
        assert_eq!(n.negotiated_speed_mbps, 10_000);
        assert_eq!(n.medium, PhysicalMedium::Fiber);
    }

    #[test]
    fn media_converter_bridges_copper_and_fiber() {
        let n = negotiate_link(
            &HardwareModuleType::Copper10G,
            &HardwareModuleType::MediaConverter10GCopperToSfpPlus,
        )
        .unwrap();
        assert_eq!(n.negotiated_speed_mbps, 10_000);

        let n2 = negotiate_link(
            &HardwareModuleType::MediaConverter10GCopperToSfpPlus,
            &HardwareModuleType::SfpPlus10GFiber,
        )
        .unwrap();
        assert_eq!(n2.negotiated_speed_mbps, 10_000);
    }

    #[test]
    fn speed_ladder_autoneg() {
        let cases = [
            (
                HardwareModuleType::Copper100M,
                HardwareModuleType::Copper1G,
                100,
            ),
            (
                HardwareModuleType::Copper2_5G,
                HardwareModuleType::Copper5G,
                2_500,
            ),
            (
                HardwareModuleType::Copper5G,
                HardwareModuleType::Copper10G,
                5_000,
            ),
            (
                HardwareModuleType::Sfp1GFiber,
                HardwareModuleType::SfpPlus10GFiber,
                1_000,
            ),
            (
                HardwareModuleType::Sfp28_25GFiber,
                HardwareModuleType::SfpPlus10GFiber,
                10_000,
            ),
            (
                HardwareModuleType::QsfpPlus40GFiber,
                HardwareModuleType::Qsfp28_100GFiber,
                40_000,
            ),
            (
                HardwareModuleType::Qsfp28_100GFiber,
                HardwareModuleType::Qsfp28_100GFiber,
                100_000,
            ),
        ];
        for (a, b, expect) in cases {
            let n = negotiate_link(&a, &b).unwrap();
            assert_eq!(n.negotiated_speed_mbps, expect, "{:?} + {:?}", a, b);
        }
    }

    #[test]
    fn legacy_aliases_deserialize() {
        let m: HardwareModuleType = serde_json::from_str("\"ethernet1g\"").unwrap();
        assert_eq!(m, HardwareModuleType::Copper1G);
        let m: HardwareModuleType = serde_json::from_str("\"sfp_plus\"").unwrap();
        assert_eq!(m, HardwareModuleType::SfpPlus10GFiber);
        let m: HardwareModuleType = serde_json::from_str("\"wifi7_card\"").unwrap();
        assert_eq!(m, HardwareModuleType::Wifi7MloCard);
        let m: HardwareModuleType = serde_json::from_str("\"sfp28_10g\"").unwrap();
        assert_eq!(m, HardwareModuleType::SfpPlus10GFiber);
    }

    #[test]
    fn slot_form_factor_defaults_for_compat() {
        let raw = r#"{"id":"slot-0","label":"Slot 1"}"#;
        let s: HardwareSlot = serde_json::from_str(raw).unwrap();
        assert_eq!(s.form_factor, SlotFormFactor::PcieNic);
        assert!(s.module.is_none());
    }
}
