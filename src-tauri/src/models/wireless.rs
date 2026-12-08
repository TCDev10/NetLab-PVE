use serde::{Deserialize, Serialize};

/// RF band used by a wireless radio or MLO member link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessBand {
    Band2_4,
    Band5,
    Band6,
}

/// IEEE 802.11 generation advertised by the radio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessStandard {
    Wifi4,
    Wifi5,
    Wifi6,
    Wifi6E,
    Wifi7,
}

/// Authentication / encryption profile for an SSID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessSecurity {
    Open,
    Wpa2Psk,
    Wpa3Sae,
    Wpa3Enterprise,
}

/// Single Multi-Link Operation (MLO) member for Wi-Fi 7.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MloLink {
    pub band: WirelessBand,
    pub channel: u16,
    pub width_mhz: u16,
}

/// Wireless radio configuration attached to an access point or station.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirelessParams {
    pub ssid: String,
    pub band: WirelessBand,
    pub channel: u16,
    pub width_mhz: u16,
    pub standard: WirelessStandard,
    pub mlo_enabled: bool,
    #[serde(default)]
    pub mlo_links: Vec<MloLink>,
    pub tx_power_dbm: f64,
    pub security: WirelessSecurity,
}
