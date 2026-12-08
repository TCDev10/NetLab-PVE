use crate::error::AgentResult;

use super::types::{AccessPointConfig, WirelessBand, WirelessSecurity, WirelessStandard};
use super::validation::{channel_to_freq_mhz, validate_access_point};

/// Generated hostapd + optional UCI fragments for an AP radio set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostapdBundle {
    pub hostapd_conf: String,
    pub uci_wireless: String,
}

fn hw_mode(band: WirelessBand) -> &'static str {
    match band {
        WirelessBand::Band2_4 => "g",
        WirelessBand::Band5 | WirelessBand::Band6 => "a",
    }
}

fn he_oper_chwidth(width_mhz: u16) -> u8 {
    match width_mhz {
        40 => 1,
        80 => 2,
        160 | 320 => 2, // HE max advertised as 160; EHT extends to 320
        _ => 0,
    }
}

fn eht_oper_chwidth(width_mhz: u16) -> u8 {
    match width_mhz {
        40 => 1,
        80 => 2,
        160 => 3,
        320 => 4,
        _ => 0,
    }
}

/// Operating class hints for 6 GHz (IEEE Annex E). Simplified for lab use.
fn op_class_6ghz(width_mhz: u16) -> u16 {
    match width_mhz {
        20 => 131,
        40 => 132,
        80 => 133,
        160 => 134,
        320 => 137,
        _ => 131,
    }
}

fn key_mgmt_with_ft(base: &str, ft: bool) -> String {
    if ft {
        match base {
            "WPA-PSK" => "WPA-PSK FT-PSK".into(),
            "SAE" => "SAE FT-SAE".into(),
            "WPA-EAP-SHA256" => "WPA-EAP-SHA256 FT-EAP".into(),
            other => other.into(),
        }
    } else {
        base.into()
    }
}

fn append_fast_transition(lines: &mut Vec<String>, config: &AccessPointConfig) {
    if !config.fast_transition {
        return;
    }
    let domain = config.mobility_domain.as_deref().unwrap_or("a1b2");
    lines.push("ieee80211r=1".into());
    lines.push(format!("mobility_domain={domain}"));
    lines.push(format!(
        "ft_over_ds={}",
        if config.ft_over_ds { 1 } else { 0 }
    ));
    let nas = config
        .nas_identifier
        .clone()
        .unwrap_or_else(|| config.interface.clone());
    lines.push(format!("nas_identifier={nas}"));
    lines.push("pmk_r1_push=1".into());
    lines.push("ft_psk_generate_local=1".into());
    // 802.11k neighbor reports + 802.11v BSS Transition Management
    lines.push("ieee80211k=1".into());
    lines.push("rrm_neighbor_report=1".into());
    lines.push("bss_transition=1".into());
}

fn append_security(lines: &mut Vec<String>, config: &AccessPointConfig) {
    match config.security {
        WirelessSecurity::Open => {
            lines.push("wpa=0".into());
        }
        WirelessSecurity::Owe => {
            lines.push("wpa=2".into());
            lines.push("wpa_key_mgmt=OWE".into());
            lines.push("rsn_pairwise=CCMP".into());
            lines.push("ieee80211w=2".into());
        }
        WirelessSecurity::Wpa2Psk => {
            lines.push("wpa=2".into());
            lines.push(format!(
                "wpa_key_mgmt={}",
                key_mgmt_with_ft("WPA-PSK", config.fast_transition)
            ));
            lines.push("rsn_pairwise=CCMP".into());
            if let Some(pass) = &config.passphrase {
                lines.push(format!("wpa_passphrase={pass}"));
            }
        }
        WirelessSecurity::Wpa3Sae => {
            lines.push("wpa=2".into());
            lines.push(format!(
                "wpa_key_mgmt={}",
                key_mgmt_with_ft("SAE", config.fast_transition)
            ));
            lines.push("rsn_pairwise=CCMP".into());
            lines.push("ieee80211w=2".into());
            // sae_pwe=2 (both hunting-and-pecking and hash-to-element) is mandatory on 6 GHz.
            lines.push("sae_pwe=2".into());
            if let Some(pass) = &config.passphrase {
                lines.push(format!("wpa_passphrase={pass}"));
                lines.push(format!("sae_password={pass}"));
            }
        }
        WirelessSecurity::Wpa3Enterprise => {
            lines.push("wpa=2".into());
            lines.push(format!(
                "wpa_key_mgmt={}",
                key_mgmt_with_ft("WPA-EAP-SHA256", config.fast_transition)
            ));
            lines.push("rsn_pairwise=CCMP".into());
            lines.push("ieee80211w=2".into());
            lines.push("ieee8021x=1".into());
            lines.push("sae_pwe=2".into());
            if let Some(radius) = &config.radius {
                lines.push(format!("auth_server_addr={}", radius.server));
                lines.push(format!("auth_server_port={}", radius.port));
                lines.push(format!(
                    "auth_server_shared_secret={}",
                    radius.shared_secret
                ));
            }
        }
    }
    append_fast_transition(lines, config);
}

fn append_phy_capabilities(lines: &mut Vec<String>, config: &AccessPointConfig) {
    lines.push(format!("hw_mode={}", hw_mode(config.band)));
    lines.push(format!("channel={}", config.channel));
    lines.push(format!("country_code={}", config.country_code));

    match config.standard {
        WirelessStandard::Wifi4 => {
            lines.push("ieee80211n=1".into());
        }
        WirelessStandard::Wifi5 => {
            lines.push("ieee80211n=1".into());
            lines.push("ieee80211ac=1".into());
        }
        WirelessStandard::Wifi6 | WirelessStandard::Wifi6E => {
            lines.push("ieee80211n=1".into());
            lines.push("ieee80211ac=1".into());
            lines.push("ieee80211ax=1".into());
            lines.push(format!(
                "he_oper_chwidth={}",
                he_oper_chwidth(config.width_mhz)
            ));
        }
        WirelessStandard::Wifi7 => {
            lines.push("ieee80211n=1".into());
            lines.push("ieee80211ac=1".into());
            lines.push("ieee80211ax=1".into());
            lines.push("ieee80211be=1".into());
            lines.push(format!(
                "he_oper_chwidth={}",
                he_oper_chwidth(config.width_mhz)
            ));
            lines.push(format!(
                "eht_oper_chwidth={}",
                eht_oper_chwidth(config.width_mhz)
            ));
        }
    }

    if config.band == WirelessBand::Band6 {
        lines.push(format!("op_class={}", op_class_6ghz(config.width_mhz)));
        if let Ok(freq) = channel_to_freq_mhz(config.band, config.channel) {
            lines.push(format!("# center_freq_mhz={freq}"));
        }
    }

    if config.width_mhz >= 40 && config.band == WirelessBand::Band2_4 {
        lines.push("ht_capab=[HT40+]".into());
    }
    if config.width_mhz >= 80 && matches!(config.band, WirelessBand::Band5 | WirelessBand::Band6) {
        lines.push("vht_oper_chwidth=1".into());
    }
    if config.width_mhz >= 160 {
        lines.push("vht_oper_chwidth=2".into());
    }
}

fn render_link_section(
    iface: &str,
    band: WirelessBand,
    channel: u16,
    width_mhz: u16,
    config: &AccessPointConfig,
) -> Vec<String> {
    let mut section = vec![
        format!("# --- MLO member {iface} ({}) ---", band.as_label()),
        format!("interface={iface}"),
        "driver=nl80211".into(),
        format!("ssid={}", config.ssid),
    ];

    let mut link_cfg = config.clone();
    link_cfg.interface = iface.to_string();
    link_cfg.band = band;
    link_cfg.channel = channel;
    link_cfg.width_mhz = width_mhz;
    append_phy_capabilities(&mut section, &link_cfg);
    append_security(&mut section, config);

    if let Some(bridge) = &config.bridge {
        section.push(format!("bridge={bridge}"));
    }
    section.push(String::new());
    section
}

/// Build a real hostapd.conf (+ UCI wireless snippet) for Wi-Fi 6E/7 AP mode.
pub fn generate_hostapd_bundle(config: &AccessPointConfig) -> AgentResult<HostapdBundle> {
    validate_access_point(config)?;
    if config.fast_transition {
        if let Some(domain) = &config.mobility_domain {
            crate::wifi_80211::types::validate_mobility_domain(domain)
                .map_err(crate::error::AgentError::InvalidRf)?;
        } else {
            return Err(crate::error::AgentError::InvalidRf(
                "fast_transition richiede mobility_domain (4 hex)".into(),
            ));
        }
    }

    let mut lines: Vec<String> = vec![
        "# Generated by netlab-guest-agent wifi_80211".into(),
        "# Do not edit manually — regenerated on ConfigureAccessPoint".into(),
        "ctrl_interface=/var/run/hostapd".into(),
        "ctrl_interface_group=0".into(),
        "logger_syslog=-1".into(),
        "logger_stdout=-1".into(),
        String::new(),
    ];

    if config.mlo_enabled {
        lines.push("mld_ap=1".into());
        lines.push(format!("# MLO SSID={}", config.ssid));
        lines.push(String::new());

        for (idx, link) in config.mlo_links.iter().enumerate() {
            let iface = link
                .interface
                .clone()
                .unwrap_or_else(|| format!("wlan{idx}"));
            lines.extend(render_link_section(
                &iface,
                link.band,
                link.channel,
                link.width_mhz,
                config,
            ));
        }
    } else {
        lines.push(format!("interface={}", config.interface));
        lines.push("driver=nl80211".into());
        lines.push(format!("ssid={}", config.ssid));
        append_phy_capabilities(&mut lines, config);
        append_security(&mut lines, config);
        if let Some(bridge) = &config.bridge {
            lines.push(format!("bridge={bridge}"));
        }
    }

    let hostapd_conf = {
        let mut s = lines.join("\n");
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s
    };

    let uci_wireless = generate_uci_wireless(config)?;

    Ok(HostapdBundle {
        hostapd_conf,
        uci_wireless,
    })
}

fn generate_uci_wireless(config: &AccessPointConfig) -> AgentResult<String> {
    let mut out = String::from("# OpenWrt UCI wireless fragment generated by netlab-guest-agent\n");

    let radios: Vec<(String, WirelessBand, u16, u16)> = if config.mlo_enabled {
        config
            .mlo_links
            .iter()
            .enumerate()
            .map(|(idx, link)| {
                (
                    link.interface
                        .clone()
                        .unwrap_or_else(|| format!("wlan{idx}")),
                    link.band,
                    link.channel,
                    link.width_mhz,
                )
            })
            .collect()
    } else {
        vec![(
            config.interface.clone(),
            config.band,
            config.channel,
            config.width_mhz,
        )]
    };

    for (idx, (iface, band, channel, width)) in radios.iter().enumerate() {
        let htmode = match width {
            20 => "HT20",
            40 => "HT40",
            80 => "VHT80",
            160 if config.standard == WirelessStandard::Wifi7 => "EHT160",
            160 => "HE160",
            320 => "EHT320",
            _ => "HT20",
        };
        let band_uci = match band {
            WirelessBand::Band2_4 => "2g",
            WirelessBand::Band5 => "5g",
            WirelessBand::Band6 => "6g",
        };
        let encryption = match config.security {
            WirelessSecurity::Open => "none",
            WirelessSecurity::Owe => "owe",
            WirelessSecurity::Wpa2Psk => "psk2",
            WirelessSecurity::Wpa3Sae => "sae",
            WirelessSecurity::Wpa3Enterprise => "wpa3",
        };

        out.push_str(&format!(
            "\nconfig wifi-device 'radio{idx}'\n\toption type 'mac80211'\n\toption path 'platform/netlab-radio{idx}'\n\toption channel '{channel}'\n\toption band '{band_uci}'\n\toption htmode '{htmode}'\n\toption country '{country}'\n\toption cell_density '0'\n",
            country = config.country_code
        ));

        if config.standard == WirelessStandard::Wifi7 {
            out.push_str("\toption ieee80211be '1'\n");
        }
        if matches!(
            config.standard,
            WirelessStandard::Wifi6 | WirelessStandard::Wifi6E | WirelessStandard::Wifi7
        ) {
            out.push_str("\toption ieee80211ax '1'\n");
        }
        if config.mlo_enabled {
            out.push_str("\toption mld_ap '1'\n");
        }

        out.push_str(&format!(
            "\nconfig wifi-iface 'default_radio{idx}'\n\toption device 'radio{idx}'\n\toption network 'lan'\n\toption mode 'ap'\n\toption ifname '{iface}'\n\toption ssid '{ssid}'\n\toption encryption '{encryption}'\n",
            ssid = config.ssid
        ));

        if let Some(pass) = &config.passphrase {
            if matches!(
                config.security,
                WirelessSecurity::Wpa2Psk | WirelessSecurity::Wpa3Sae
            ) {
                out.push_str(&format!("\toption key '{pass}'\n"));
            }
        }
        if config.band == WirelessBand::Band6
            && matches!(config.security, WirelessSecurity::Wpa3Sae)
        {
            out.push_str("\toption sae_pwe '2'\n");
        }
        if let Some(bridge) = &config.bridge {
            out.push_str(&format!("\toption bridge '{bridge}'\n"));
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wifi_80211::types::MloLink;

    fn wifi7_mlo_config() -> AccessPointConfig {
        AccessPointConfig {
            interface: "wlan0".into(),
            bridge: Some("br-lan".into()),
            ssid: "NetLab-WiFi7-MLO".into(),
            band: WirelessBand::Band6,
            channel: 37,
            width_mhz: 320,
            standard: WirelessStandard::Wifi7,
            security: WirelessSecurity::Wpa3Sae,
            passphrase: Some("lab-wifi7-pass".into()),
            radius: None,
            mlo_enabled: true,
            mlo_links: vec![
                MloLink {
                    band: WirelessBand::Band5,
                    channel: 36,
                    width_mhz: 80,
                    interface: Some("wlan1".into()),
                },
                MloLink {
                    band: WirelessBand::Band6,
                    channel: 37,
                    width_mhz: 320,
                    interface: Some("wlan0".into()),
                },
            ],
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
    fn generates_80211r_ft_with_shared_mobility_domain() {
        let mut cfg = wifi7_mlo_config();
        cfg.mlo_enabled = false;
        cfg.mlo_links.clear();
        cfg.width_mhz = 80;
        cfg.band = WirelessBand::Band5;
        cfg.channel = 36;
        cfg.fast_transition = true;
        cfg.mobility_domain = Some("a1b2".into());
        cfg.ft_over_ds = true;
        cfg.nas_identifier = Some("lap-01".into());
        let bundle = generate_hostapd_bundle(&cfg).expect("ft");
        let conf = &bundle.hostapd_conf;
        assert!(conf.contains("ieee80211r=1"));
        assert!(conf.contains("mobility_domain=a1b2"));
        assert!(conf.contains("ft_over_ds=1"));
        assert!(conf.contains("wpa_key_mgmt=SAE FT-SAE"));
        assert!(conf.contains("ieee80211k=1"));
        assert!(conf.contains("bss_transition=1"));
        assert!(conf.contains("nas_identifier=lap-01"));
    }

    #[test]
    fn rejects_ft_without_mobility_domain() {
        let mut cfg = wifi7_mlo_config();
        cfg.mlo_enabled = false;
        cfg.mlo_links.clear();
        cfg.fast_transition = true;
        cfg.mobility_domain = None;
        assert!(generate_hostapd_bundle(&cfg).is_err());
    }

    #[test]
    fn generates_wifi7_mlo_hostapd_with_eht_and_6ghz() {
        let bundle = generate_hostapd_bundle(&wifi7_mlo_config()).expect("generate");
        let conf = &bundle.hostapd_conf;

        assert!(conf.contains("mld_ap=1"), "MLO AP flag missing");
        assert!(conf.contains("ieee80211be=1"), "EHT flag missing");
        assert!(conf.contains("ieee80211ax=1"));
        assert!(conf.contains("eht_oper_chwidth=4"), "320 MHz EHT width");
        assert!(conf.contains("sae_pwe=2"), "mandatory SAE PWE on 6 GHz");
        assert!(conf.contains("interface=wlan0"));
        assert!(conf.contains("interface=wlan1"));
        assert!(conf.contains("channel=37"));
        assert!(conf.contains("channel=36"));
        assert!(conf.contains("op_class=137"));
        assert!(conf.contains("bridge=br-lan"));
        assert!(conf.contains("wpa_key_mgmt=SAE"));

        assert!(bundle.uci_wireless.contains("option ieee80211be '1'"));
        assert!(bundle.uci_wireless.contains("option mld_ap '1'"));
        assert!(bundle.uci_wireless.contains("option band '6g'"));
        assert!(bundle.uci_wireless.contains("option band '5g'"));
        assert!(bundle.uci_wireless.contains("option htmode 'EHT320'"));
        assert!(bundle.uci_wireless.contains("option sae_pwe '2'"));
    }

    #[test]
    fn owe_config_on_6ghz() {
        let mut cfg = wifi7_mlo_config();
        cfg.mlo_enabled = false;
        cfg.mlo_links.clear();
        cfg.width_mhz = 160;
        cfg.security = WirelessSecurity::Owe;
        cfg.passphrase = None;
        let bundle = generate_hostapd_bundle(&cfg).expect("owe");
        assert!(bundle.hostapd_conf.contains("wpa_key_mgmt=OWE"));
        assert!(bundle.hostapd_conf.contains("ieee80211be=1"));
    }
}
