use serde::{Deserialize, Serialize};

/// RF band for a radio or MLO member link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessBand {
    Band2_4,
    Band5,
    Band6,
}

impl WirelessBand {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Band2_4 => "2.4GHz",
            Self::Band5 => "5GHz",
            Self::Band6 => "6GHz",
        }
    }

    /// Infer band from center frequency in MHz.
    pub fn from_freq_mhz(freq: u32) -> Option<Self> {
        match freq {
            2400..=2500 => Some(Self::Band2_4),
            4900..=5900 => Some(Self::Band5),
            5925..=7125 => Some(Self::Band6),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessStandard {
    Wifi4,
    Wifi5,
    Wifi6,
    Wifi6E,
    Wifi7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessSecurity {
    Open,
    Owe,
    Wpa2Psk,
    Wpa3Sae,
    Wpa3Enterprise,
}

impl WirelessSecurity {
    pub fn is_allowed_on_6ghz(self) -> bool {
        matches!(self, Self::Owe | Self::Wpa3Sae | Self::Wpa3Enterprise)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Owe => "owe",
            Self::Wpa2Psk => "wpa2_psk",
            Self::Wpa3Sae => "wpa3_sae",
            Self::Wpa3Enterprise => "wpa3_enterprise",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MloLink {
    pub band: WirelessBand,
    pub channel: u16,
    pub width_mhz: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadiusConfig {
    pub server: String,
    pub port: u16,
    pub shared_secret: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPointConfig {
    pub interface: String,
    pub bridge: Option<String>,
    pub ssid: String,
    pub band: WirelessBand,
    pub channel: u16,
    pub width_mhz: u16,
    pub standard: WirelessStandard,
    pub security: WirelessSecurity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<RadiusConfig>,
    pub mlo_enabled: bool,
    #[serde(default)]
    pub mlo_links: Vec<MloLink>,
    #[serde(default = "default_country")]
    pub country_code: String,
    #[serde(default = "default_tx_power")]
    pub tx_power_dbm: f64,
    /// 802.11r Fast BSS Transition (enterprise roaming across LAPs).
    #[serde(default)]
    pub fast_transition: bool,
    /// 4-hex mobility domain shared by all APs of the same WLC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobility_domain: Option<String>,
    /// Prefer FT over distribution system (controller-assisted).
    #[serde(default = "default_ft_over_ds")]
    pub ft_over_ds: bool,
    /// Optional 802.1Q VLAN tag for the WLAN SSID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_id: Option<u16>,
    /// NAS identifier for FT (defaults to interface name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_identifier: Option<String>,
}

fn default_country() -> String {
    "IT".into()
}

fn default_tx_power() -> f64 {
    20.0
}

fn default_ft_over_ds() -> bool {
    true
}

/// Validate a 4-hex-digit 802.11r mobility domain.
pub fn validate_mobility_domain(domain: &str) -> Result<(), String> {
    if domain.len() != 4 {
        return Err(format!(
            "mobility_domain deve essere 4 caratteri esadecimali (got '{domain}')"
        ));
    }
    if !domain.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("mobility_domain non esadecimale: '{domain}'"));
    }
    Ok(())
}

/// Stable 4-hex mobility domain derived from a WLC identifier.
pub fn mobility_domain_from_wlc_id(wlc_id: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for b in wlc_id.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{:04x}", hash & 0xffff)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirelessConnectRequest {
    pub interface: String,
    pub ssid: String,
    pub security: WirelessSecurity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bssid: Option<String>,
    #[serde(default)]
    pub mlo_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_hint: Option<WirelessBand>,
    /// Enable 802.11r Fast BSS Transition / roam in wpa_supplicant.
    #[serde(default)]
    pub fast_transition: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobility_domain: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanNetwork {
    pub ssid: String,
    pub bssid: String,
    pub freq_mhz: u32,
    pub band: WirelessBand,
    pub channel_width_mhz: Option<u16>,
    pub rssi_dbm: f64,
    pub security: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadioPresence {
    Ready,
    RadioPending,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MloNegotiatedLink {
    pub band: WirelessBand,
    pub freq_mhz: u32,
    pub width_mhz: Option<u16>,
    pub rssi_dbm: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioTelemetry {
    pub interface: String,
    pub presence: RadioPresence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_ssid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bssid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq_mhz: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<WirelessBand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rssi_dbm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_bitrate_mbps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rx_bitrate_mbps: Option<f64>,
    #[serde(default)]
    pub mlo_links: Vec<MloNegotiatedLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
