use crate::error::{AgentError, AgentResult};

use super::types::{AccessPointConfig, WirelessBand, WirelessSecurity, WirelessStandard};

/// Valid 20 MHz channel numbers for the 5 GHz UNII bands commonly used in labs.
const CHANNELS_5GHZ: &[u16] = &[
    36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144,
    149, 153, 157, 161, 165,
];

pub fn validate_channel(band: WirelessBand, channel: u16) -> AgentResult<()> {
    match band {
        WirelessBand::Band2_4 => {
            if !(1..=14).contains(&channel) {
                return Err(AgentError::InvalidRf(format!(
                    "canale {channel} non valido su 2.4 GHz (attesi 1–14)"
                )));
            }
        }
        WirelessBand::Band5 => {
            if !CHANNELS_5GHZ.contains(&channel) {
                return Err(AgentError::InvalidRf(format!(
                    "canale {channel} non valido su 5 GHz"
                )));
            }
        }
        WirelessBand::Band6 => {
            // IEEE 802.11ax/be 6 GHz: channel numbers 1–233 (20 MHz raster).
            if !(1..=233).contains(&channel) {
                return Err(AgentError::InvalidRf(format!(
                    "canale {channel} non valido su 6 GHz (attesi 1–233)"
                )));
            }
        }
    }
    Ok(())
}

pub fn validate_width(
    band: WirelessBand,
    width_mhz: u16,
    standard: WirelessStandard,
) -> AgentResult<()> {
    let allowed: &[u16] = match band {
        WirelessBand::Band2_4 => &[20, 40],
        WirelessBand::Band5 => &[20, 40, 80, 160],
        WirelessBand::Band6 => match standard {
            WirelessStandard::Wifi7 => &[20, 40, 80, 160, 320],
            _ => &[20, 40, 80, 160],
        },
    };

    if !allowed.contains(&width_mhz) {
        return Err(AgentError::InvalidRf(format!(
            "larghezza {width_mhz} MHz non supportata su {} con {:?}; ammesse: {:?}",
            band.as_label(),
            standard,
            allowed
        )));
    }

    if width_mhz == 320 && standard != WirelessStandard::Wifi7 {
        return Err(AgentError::InvalidRf(
            "320 MHz richiede WirelessStandard::Wifi7 (802.11be EHT)".into(),
        ));
    }

    Ok(())
}

/// IEEE 802.11ax/be forbid legacy ciphers in the 6 GHz band.
pub fn validate_6ghz_security(security: WirelessSecurity) -> AgentResult<()> {
    if security.is_allowed_on_6ghz() {
        Ok(())
    } else {
        Err(AgentError::Forbidden6GhzSecurity(format!(
            "su 6 GHz è vietato '{}'; usare WPA3-SAE, WPA3-Enterprise o OWE",
            security.label()
        )))
    }
}

pub fn validate_access_point(config: &AccessPointConfig) -> AgentResult<()> {
    if config.ssid.trim().is_empty() {
        return Err(AgentError::InvalidRf("SSID vuoto".into()));
    }
    if config.interface.trim().is_empty() {
        return Err(AgentError::InvalidRf("interfaccia wireless vuota".into()));
    }

    validate_channel(config.band, config.channel)?;
    validate_width(config.band, config.width_mhz, config.standard)?;

    if config.band == WirelessBand::Band6 {
        validate_6ghz_security(config.security)?;
        if !matches!(
            config.standard,
            WirelessStandard::Wifi6E | WirelessStandard::Wifi7
        ) {
            return Err(AgentError::InvalidRf(
                "banda 6 GHz richiede Wifi6E o Wifi7".into(),
            ));
        }
    }

    match config.security {
        WirelessSecurity::Wpa3Sae | WirelessSecurity::Wpa2Psk => {
            let pass = config.passphrase.as_deref().unwrap_or("").trim();
            if pass.len() < 8 {
                return Err(AgentError::InvalidRf(
                    "passphrase WPA richiesta (minimo 8 caratteri)".into(),
                ));
            }
        }
        WirelessSecurity::Wpa3Enterprise => {
            if config.radius.is_none() {
                return Err(AgentError::InvalidRf(
                    "WPA3-Enterprise richiede configurazione RADIUS".into(),
                ));
            }
        }
        WirelessSecurity::Open | WirelessSecurity::Owe => {}
    }

    if config.mlo_enabled {
        if config.standard != WirelessStandard::Wifi7 {
            return Err(AgentError::InvalidRf(
                "MLO richiede WirelessStandard::Wifi7".into(),
            ));
        }
        if config.mlo_links.len() < 2 {
            return Err(AgentError::InvalidRf(
                "MLO richiede almeno due link RF (es. 5 GHz + 6 GHz)".into(),
            ));
        }
        for link in &config.mlo_links {
            validate_channel(link.band, link.channel)?;
            validate_width(link.band, link.width_mhz, config.standard)?;
            if link.band == WirelessBand::Band6 {
                validate_6ghz_security(config.security)?;
            }
        }
    }

    Ok(())
}

/// Approximate center frequency (MHz) for a channel number.
pub fn channel_to_freq_mhz(band: WirelessBand, channel: u16) -> AgentResult<u32> {
    validate_channel(band, channel)?;
    let freq = match band {
        WirelessBand::Band2_4 => {
            if channel == 14 {
                2484
            } else {
                2407 + u32::from(channel) * 5
            }
        }
        WirelessBand::Band5 => 5000 + u32::from(channel) * 5,
        WirelessBand::Band6 => 5950 + u32::from(channel) * 5,
    };
    Ok(freq)
}

pub fn freq_to_channel(freq_mhz: u32) -> Option<(WirelessBand, u16)> {
    let band = WirelessBand::from_freq_mhz(freq_mhz)?;
    let channel = match band {
        WirelessBand::Band2_4 => {
            if freq_mhz == 2484 {
                14
            } else if (2412..=2472).contains(&freq_mhz) {
                ((freq_mhz - 2407) / 5) as u16
            } else {
                return None;
            }
        }
        WirelessBand::Band5 => ((freq_mhz - 5000) / 5) as u16,
        WirelessBand::Band6 => {
            if freq_mhz < 5955 {
                return None;
            }
            ((freq_mhz - 5950) / 5) as u16
        }
    };
    Some((band, channel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wifi_80211::types::MloLink;

    fn base_ap() -> AccessPointConfig {
        AccessPointConfig {
            interface: "wlan0".into(),
            bridge: Some("br-lan".into()),
            ssid: "NetLab-WiFi7".into(),
            band: WirelessBand::Band6,
            channel: 37,
            width_mhz: 160,
            standard: WirelessStandard::Wifi7,
            security: WirelessSecurity::Wpa3Sae,
            passphrase: Some("netlab-secret-key".into()),
            radius: None,
            mlo_enabled: false,
            mlo_links: vec![],
            country_code: "IT".into(),
            tx_power_dbm: 20.0,
            fast_transition: false,
            mobility_domain: None,
            ft_over_ds: true,
            vlan_id: None,
            nas_identifier: None,
        }
    }

    #[test]
    fn rejects_wpa2_on_6ghz() {
        let mut cfg = base_ap();
        cfg.security = WirelessSecurity::Wpa2Psk;
        let err = validate_access_point(&cfg).expect_err("must reject");
        assert_eq!(err.code(), "forbidden_6ghz_security");
    }

    #[test]
    fn rejects_open_on_6ghz() {
        let mut cfg = base_ap();
        cfg.security = WirelessSecurity::Open;
        cfg.passphrase = None;
        assert!(validate_access_point(&cfg).is_err());
    }

    #[test]
    fn accepts_owe_and_sae_on_6ghz() {
        let mut cfg = base_ap();
        cfg.security = WirelessSecurity::Owe;
        cfg.passphrase = None;
        validate_access_point(&cfg).expect("OWE ok");

        cfg.security = WirelessSecurity::Wpa3Sae;
        cfg.passphrase = Some("netlab-secret-key".into());
        validate_access_point(&cfg).expect("SAE ok");
    }

    #[test]
    fn validates_mlo_requires_wifi7_and_two_links() {
        let mut cfg = base_ap();
        cfg.mlo_enabled = true;
        cfg.standard = WirelessStandard::Wifi6E;
        assert!(validate_access_point(&cfg).is_err());

        cfg.standard = WirelessStandard::Wifi7;
        cfg.mlo_links = vec![MloLink {
            band: WirelessBand::Band5,
            channel: 36,
            width_mhz: 80,
            interface: Some("wlan1".into()),
        }];
        assert!(validate_access_point(&cfg).is_err());

        cfg.mlo_links.push(MloLink {
            band: WirelessBand::Band6,
            channel: 37,
            width_mhz: 320,
            interface: Some("wlan0".into()),
        });
        cfg.width_mhz = 320;
        validate_access_point(&cfg).expect("valid MLO");
    }
}
