use crate::error::{AgentError, AgentResult};

use super::types::{
    MloNegotiatedLink, RadioPresence, RadioTelemetry, ScanNetwork, WirelessBand,
};
use super::validation::freq_to_channel;

/// Parse `iw dev <iface> scan dump` / `iw dev <iface> scan` textual output.
pub fn parse_iw_scan(output: &str) -> AgentResult<Vec<ScanNetwork>> {
    let mut networks = Vec::new();
    let mut current_bssid: Option<String> = None;
    let mut ssid = String::new();
    let mut freq_mhz: Option<u32> = None;
    let mut rssi_dbm: Option<f64> = None;
    let mut security: Vec<String> = Vec::new();
    let mut channel_width_mhz: Option<u16> = None;

    let flush = |networks: &mut Vec<ScanNetwork>,
                 bssid: &mut Option<String>,
                 ssid: &mut String,
                 freq_mhz: &mut Option<u32>,
                 rssi_dbm: &mut Option<f64>,
                 security: &mut Vec<String>,
                 channel_width_mhz: &mut Option<u16>| {
        if let (Some(bssid_v), Some(freq), Some(rssi)) =
            (bssid.take(), freq_mhz.take(), rssi_dbm.take())
        {
            let band = WirelessBand::from_freq_mhz(freq).unwrap_or(WirelessBand::Band5);
            networks.push(ScanNetwork {
                ssid: std::mem::take(ssid),
                bssid: bssid_v,
                freq_mhz: freq,
                band,
                channel_width_mhz: channel_width_mhz.take(),
                rssi_dbm: rssi,
                security: std::mem::take(security),
            });
        } else {
            *bssid = None;
            ssid.clear();
            *freq_mhz = None;
            *rssi_dbm = None;
            security.clear();
            *channel_width_mhz = None;
        }
    };

    for raw_line in output.lines() {
        let line = raw_line.trim_end();
        if let Some(rest) = line.strip_prefix("BSS ") {
            flush(
                &mut networks,
                &mut current_bssid,
                &mut ssid,
                &mut freq_mhz,
                &mut rssi_dbm,
                &mut security,
                &mut channel_width_mhz,
            );
            let bssid = rest
                .split(['(', ' '])
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !bssid.is_empty() {
                current_bssid = Some(bssid);
            }
            continue;
        }

        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("freq:") {
            freq_mhz = v.trim().parse().ok();
        } else if let Some(v) = trimmed.strip_prefix("signal:") {
            let num = v
                .replace("dBm", "")
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            rssi_dbm = num.parse().ok();
        } else if let Some(v) = trimmed.strip_prefix("SSID:") {
            ssid = v.trim().to_string();
        } else if trimmed.starts_with("* primary channel:")
            || trimmed.starts_with("* channel width:")
        {
            if let Some(w) = extract_width_mhz(trimmed) {
                channel_width_mhz = Some(w);
            }
        } else if trimmed.contains("Authentication suites:") || trimmed.contains("* Authentication suites:")
        {
            if trimmed.contains("SAE") {
                push_unique(&mut security, "WPA3-SAE");
            }
            if trimmed.contains("PSK") {
                push_unique(&mut security, "WPA2-PSK");
            }
            if trimmed.contains("IEEE 802.1X") || trimmed.contains("EAP") {
                push_unique(&mut security, "WPA3-Enterprise");
            }
            if trimmed.contains("OWE") {
                push_unique(&mut security, "OWE");
            }
        } else if trimmed.starts_with("RSN:") {
            push_unique(&mut security, "RSN");
        } else if trimmed.contains("OWE:") {
            push_unique(&mut security, "OWE");
        }
    }

    flush(
        &mut networks,
        &mut current_bssid,
        &mut ssid,
        &mut freq_mhz,
        &mut rssi_dbm,
        &mut security,
        &mut channel_width_mhz,
    );

    Ok(networks)
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|v| v == value) {
        list.push(value.to_string());
    }
}

fn extract_width_mhz(line: &str) -> Option<u16> {
    if line.contains("320") {
        return Some(320);
    }
    if line.contains("160") {
        return Some(160);
    }
    if line.contains("80") {
        return Some(80);
    }
    if line.contains("40") {
        return Some(40);
    }
    if line.contains("20") {
        return Some(20);
    }
    None
}

/// Parse `iw dev <iface> link` output into telemetry fields.
pub fn parse_iw_link(interface: &str, output: &str) -> AgentResult<RadioTelemetry> {
    let trimmed = output.trim();
    if trimmed.is_empty() || trimmed.contains("Not connected") {
        return Ok(RadioTelemetry {
            interface: interface.to_string(),
            presence: RadioPresence::Ready,
            connected_ssid: None,
            bssid: None,
            freq_mhz: None,
            channel: None,
            band: None,
            rssi_dbm: None,
            tx_bitrate_mbps: None,
            rx_bitrate_mbps: None,
            mlo_links: Vec::new(),
            message: Some("Non associato".into()),
        });
    }

    let mut telemetry = RadioTelemetry {
        interface: interface.to_string(),
        presence: RadioPresence::Ready,
        connected_ssid: None,
        bssid: None,
        freq_mhz: None,
        channel: None,
        band: None,
        rssi_dbm: None,
        tx_bitrate_mbps: None,
        rx_bitrate_mbps: None,
        mlo_links: Vec::new(),
        message: None,
    };

    for raw in output.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Connected to ") {
            telemetry.bssid = Some(
                rest.split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string(),
            );
        } else if let Some(v) = line.strip_prefix("SSID:") {
            telemetry.connected_ssid = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("freq:") {
            if let Ok(freq) = v.trim().parse::<u32>() {
                telemetry.freq_mhz = Some(freq);
                if let Some((band, channel)) = freq_to_channel(freq) {
                    telemetry.band = Some(band);
                    telemetry.channel = Some(channel);
                }
            }
        } else if let Some(v) = line.strip_prefix("signal:") {
            let num = v
                .replace("dBm", "")
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            telemetry.rssi_dbm = num.parse().ok();
        } else if let Some(v) = line.strip_prefix("tx bitrate:") {
            telemetry.tx_bitrate_mbps = parse_bitrate_mbps(v);
        } else if let Some(v) = line.strip_prefix("rx bitrate:") {
            telemetry.rx_bitrate_mbps = parse_bitrate_mbps(v);
        } else if line.starts_with("MLO") || line.contains("affiliated link") {
            // Best-effort MLO affiliated link lines from newer iw builds.
            if let Some(freq) = extract_freq_token(line) {
                let band = WirelessBand::from_freq_mhz(freq);
                telemetry.mlo_links.push(MloNegotiatedLink {
                    band: band.unwrap_or(WirelessBand::Band5),
                    freq_mhz: freq,
                    width_mhz: extract_width_mhz(line),
                    rssi_dbm: telemetry.rssi_dbm,
                });
            }
        }
    }

    Ok(telemetry)
}

fn parse_bitrate_mbps(raw: &str) -> Option<f64> {
    let token = raw.split_whitespace().next()?;
    token.parse().ok()
}

fn extract_freq_token(line: &str) -> Option<u32> {
    for part in line.split_whitespace() {
        if let Ok(v) = part.parse::<u32>() {
            if (2400..=7125).contains(&v) {
                return Some(v);
            }
        }
        if let Some(stripped) = part.strip_suffix("MHz") {
            if let Ok(v) = stripped.parse::<u32>() {
                return Some(v);
            }
        }
    }
    None
}

/// Merge station dump RSSI / bitrate into telemetry when link output is sparse.
pub fn enrich_from_station_dump(telemetry: &mut RadioTelemetry, dump: &str) {
    for raw in dump.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("signal:") {
            let num = v
                .replace("dBm", "")
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            if telemetry.rssi_dbm.is_none() {
                telemetry.rssi_dbm = num.parse().ok();
            }
        } else if let Some(v) = line.strip_prefix("tx bitrate:") {
            if telemetry.tx_bitrate_mbps.is_none() {
                telemetry.tx_bitrate_mbps = parse_bitrate_mbps(v);
            }
        } else if let Some(v) = line.strip_prefix("rx bitrate:") {
            if telemetry.rx_bitrate_mbps.is_none() {
                telemetry.rx_bitrate_mbps = parse_bitrate_mbps(v);
            }
        }
    }
}

pub fn radio_pending_telemetry(interface: &str) -> RadioTelemetry {
    RadioTelemetry {
        interface: interface.to_string(),
        presence: RadioPresence::RadioPending,
        connected_ssid: None,
        bssid: None,
        freq_mhz: None,
        channel: None,
        band: None,
        rssi_dbm: None,
        tx_bitrate_mbps: None,
        rx_bitrate_mbps: None,
        mlo_links: Vec::new(),
        message: Some(format!(
            "Interfaccia '{interface}' non ancora presente — in attesa dell'Host Agent"
        )),
    }
}

pub fn ensure_not_pending_error(interface: &str, pending: bool) -> AgentResult<()> {
    if pending {
        Err(AgentError::RadioPending(interface.to_string()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAN_FIXTURE: &str = r#"
BSS aa:bb:cc:dd:ee:01(on wlan0)
	freq: 5180
	signal: -55.00 dBm
	SSID: Lab-5G
	RSN:	 * Version: 1
		 * Pairwise ciphers: CCMP
		 * Authentication suites: PSK
		 * channel width: 80 MHz
BSS aa:bb:cc:dd:ee:02(on wlan0)
	freq: 6115
	signal: -42.50 dBm
	SSID: NetLab-WiFi7
	RSN:	 * Version: 1
		 * Pairwise ciphers: CCMP
		 * Authentication suites: SAE
		 * channel width: 320 MHz
"#;

    const LINK_FIXTURE: &str = r#"
Connected to aa:bb:cc:dd:ee:02 (on wlan0)
	SSID: NetLab-WiFi7
	freq: 6115
	RX: 1280 bytes (10 packets)
	TX: 2560 bytes (12 packets)
	signal: -41 dBm
	rx bitrate: 2401.9 MBit/s EHT-MCS 11
	tx bitrate: 2882.3 MBit/s EHT-MCS 13
	MLO affiliated link freq 5180 width 80
"#;

    #[test]
    fn parses_iw_scan_with_bands_and_security() {
        let nets = parse_iw_scan(SCAN_FIXTURE).expect("scan");
        assert_eq!(nets.len(), 2);

        assert_eq!(nets[0].ssid, "Lab-5G");
        assert_eq!(nets[0].band, WirelessBand::Band5);
        assert_eq!(nets[0].freq_mhz, 5180);
        assert_eq!(nets[0].rssi_dbm, -55.0);
        assert!(nets[0].security.iter().any(|s| s.contains("WPA2")));
        assert_eq!(nets[0].channel_width_mhz, Some(80));

        assert_eq!(nets[1].ssid, "NetLab-WiFi7");
        assert_eq!(nets[1].band, WirelessBand::Band6);
        assert_eq!(nets[1].freq_mhz, 6115);
        assert!(nets[1].security.iter().any(|s| s.contains("SAE")));
        assert_eq!(nets[1].channel_width_mhz, Some(320));
    }

    #[test]
    fn parses_iw_link_telemetry_and_mlo() {
        let tel = parse_iw_link("wlan0", LINK_FIXTURE).expect("link");
        assert_eq!(tel.presence, RadioPresence::Ready);
        assert_eq!(tel.connected_ssid.as_deref(), Some("NetLab-WiFi7"));
        assert_eq!(tel.bssid.as_deref(), Some("aa:bb:cc:dd:ee:02"));
        assert_eq!(tel.freq_mhz, Some(6115));
        assert_eq!(tel.band, Some(WirelessBand::Band6));
        assert_eq!(tel.rssi_dbm, Some(-41.0));
        assert_eq!(tel.rx_bitrate_mbps, Some(2401.9));
        assert_eq!(tel.tx_bitrate_mbps, Some(2882.3));
        assert_eq!(tel.mlo_links.len(), 1);
        assert_eq!(tel.mlo_links[0].freq_mhz, 5180);
        assert_eq!(tel.mlo_links[0].band, WirelessBand::Band5);
        assert_eq!(tel.mlo_links[0].width_mhz, Some(80));
    }

    #[test]
    fn not_connected_link_is_ready_not_pending() {
        let tel = parse_iw_link("wlan0", "Not connected.").expect("link");
        assert_eq!(tel.presence, RadioPresence::Ready);
        assert!(tel.connected_ssid.is_none());
    }
}
