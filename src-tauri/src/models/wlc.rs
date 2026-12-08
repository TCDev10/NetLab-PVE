//! Wireless LAN Controller (WLC) + Lightweight AP (LAP) enterprise wireless model.

use serde::{Deserialize, Serialize};

use super::wireless::{MloLink, WirelessBand, WirelessParams, WirelessSecurity, WirelessStandard};

/// Role of a node in the WLC architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WlcRole {
    Controller,
    LightweightAp,
}

/// Centralized WLAN (SSID) profile pushed from WLC to managed LAPs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlanProfile {
    pub id: String,
    pub name: String,
    pub ssid: String,
    #[serde(default)]
    pub vlan_id: Option<u16>,
    pub band: WirelessBand,
    pub width_mhz: u16,
    pub standard: WirelessStandard,
    pub security: WirelessSecurity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default)]
    pub mlo_enabled: bool,
    #[serde(default)]
    pub mlo_links: Vec<MloLink>,
    /// Fast BSS Transition (802.11r) enabled for this WLAN.
    #[serde(default = "default_true")]
    pub fast_transition: bool,
    #[serde(default = "default_true")]
    pub ft_over_ds: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Registered Lightweight AP entry on the controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedApEntry {
    pub node_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub management_ip: Option<String>,
    pub ap_group: String,
    #[serde(default)]
    pub channel_5: u16,
    #[serde(default)]
    pub channel_6: u16,
    #[serde(default = "default_tx")]
    pub tx_power_dbm: f64,
    #[serde(default)]
    pub client_count: u32,
    #[serde(default = "default_up")]
    pub status: String,
}

fn default_tx() -> f64 {
    20.0
}
fn default_up() -> String {
    "UP".into()
}

/// AP Group (channel plan / power template shared by LAPs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub wlan_ids: Vec<String>,
}

/// Full controller configuration stored on the WLC node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlcControllerConfig {
    /// 4-character hex mobility domain shared by all LAPs (802.11r).
    pub mobility_domain: String,
    #[serde(default)]
    pub wlans: Vec<WlanProfile>,
    #[serde(default)]
    pub managed_aps: Vec<ManagedApEntry>,
    #[serde(default)]
    pub ap_groups: Vec<ApGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_secret: Option<String>,
}

impl Default for WlcControllerConfig {
    fn default() -> Self {
        Self {
            mobility_domain: "a1b2".into(),
            wlans: Vec::new(),
            managed_aps: Vec::new(),
            ap_groups: vec![ApGroup {
                id: "default".into(),
                name: "default".into(),
                wlan_ids: Vec::new(),
            }],
            radius_server: None,
            radius_secret: None,
        }
    }
}

/// Per-node WLC profile: controller state **or** LAP association.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlcProfile {
    pub role: WlcRole,
    /// Present when `role == Controller`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<WlcControllerConfig>,
    /// Present when `role == LightweightAp` — id of the owning WLC node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ap_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub management_ip: Option<String>,
}

impl WlcProfile {
    pub fn controller(cfg: WlcControllerConfig) -> Self {
        Self {
            role: WlcRole::Controller,
            controller: Some(cfg),
            controller_id: None,
            controller_name: None,
            ap_group: None,
            management_ip: None,
        }
    }

    pub fn lightweight_ap(
        controller_id: impl Into<String>,
        controller_name: impl Into<String>,
    ) -> Self {
        Self {
            role: WlcRole::LightweightAp,
            controller: None,
            controller_id: Some(controller_id.into()),
            controller_name: Some(controller_name.into()),
            ap_group: Some("default".into()),
            management_ip: None,
        }
    }

    pub fn is_centrally_managed(&self) -> bool {
        matches!(self.role, WlcRole::LightweightAp) && self.controller_id.is_some()
    }
}

/// Derive a stable 4-hex-digit mobility domain from a WLC node id.
pub fn mobility_domain_from_wlc_id(wlc_id: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5; // FNV-1a 32-bit offset
    for b in wlc_id.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{:04x}", hash & 0xffff)
}

/// Validate mobility domain is exactly 4 hex digits (hostapd requirement).
pub fn validate_mobility_domain(domain: &str) -> Result<(), String> {
    if domain.len() != 4 {
        return Err(format!(
            "mobility_domain deve essere 4 caratteri esadecimali (got '{}')",
            domain
        ));
    }
    if !domain.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("mobility_domain non esadecimale: '{domain}'"));
    }
    Ok(())
}

/// Build WirelessParams that a LAP should apply for a given WLAN + AP radio plan.
pub fn lap_wireless_from_wlan(
    wlan: &WlanProfile,
    ap: &ManagedApEntry,
    mobility_domain: &str,
) -> WirelessParams {
    let _ = mobility_domain; // carried separately into guest AccessPointConfig
    let channel = match wlan.band {
        WirelessBand::Band6 => {
            if ap.channel_6 > 0 {
                ap.channel_6
            } else {
                wlan.mlo_links
                    .iter()
                    .find(|l| l.band == WirelessBand::Band6)
                    .map(|l| l.channel)
                    .unwrap_or(37)
            }
        }
        WirelessBand::Band5 => {
            if ap.channel_5 > 0 {
                ap.channel_5
            } else {
                36
            }
        }
        WirelessBand::Band2_4 => 6,
    };
    WirelessParams {
        ssid: wlan.ssid.clone(),
        band: wlan.band.clone(),
        channel,
        width_mhz: wlan.width_mhz,
        standard: wlan.standard.clone(),
        mlo_enabled: wlan.mlo_enabled,
        mlo_links: wlan.mlo_links.clone(),
        tx_power_dbm: ap.tx_power_dbm,
        security: wlan.security.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobility_domain_is_four_hex() {
        let d = mobility_domain_from_wlc_id("wlc-main-1");
        assert_eq!(d.len(), 4);
        validate_mobility_domain(&d).unwrap();
        // Stable across calls
        assert_eq!(d, mobility_domain_from_wlc_id("wlc-main-1"));
        assert_ne!(d, mobility_domain_from_wlc_id("wlc-other"));
    }

    #[test]
    fn rejects_bad_mobility_domain() {
        assert!(validate_mobility_domain("abc").is_err());
        assert!(validate_mobility_domain("zzzz").is_err());
        assert!(validate_mobility_domain("a1b2").is_ok());
    }
}
