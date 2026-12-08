//! Map `tshark -T ek` JSON layers → 7 ISO/OSI layers (Inbound + Outbound).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::models::{LayerDirection, OsiLayer};

/// Extract a flat string map of fields from a tshark EK layer object.
fn flatten_layer(obj: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(map) = obj.as_object() else {
        return out;
    };
    for (k, v) in map {
        let key = simplify_key(k);
        match v {
            Value::String(s) => {
                out.insert(key, s.clone());
            }
            Value::Number(n) => {
                out.insert(key, n.to_string());
            }
            Value::Bool(b) => {
                out.insert(key, b.to_string());
            }
            Value::Array(arr) => {
                let joined = arr
                    .iter()
                    .filter_map(|x| {
                        x.as_str().map(|s| s.to_string()).or_else(|| {
                            if x.is_number() || x.is_boolean() {
                                Some(x.to_string())
                            } else {
                                None
                            }
                        })
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                if !joined.is_empty() {
                    out.insert(key, joined);
                }
            }
            Value::Object(_) => {
                // nested — keep JSON compact
                out.insert(key, v.to_string());
            }
            Value::Null => {}
        }
    }
    out
}

fn simplify_key(raw: &str) -> String {
    // eth_eth_src → src, ip_ip_src → src, frame_frame_len → len
    let parts: Vec<&str> = raw.split('_').collect();
    if parts.len() >= 3 {
        parts[2..].join("_")
    } else if parts.len() == 2 {
        parts[1].to_string()
    } else {
        raw.to_string()
    }
}

fn layer(
    number: u8,
    name: &str,
    direction: LayerDirection,
    fields: BTreeMap<String, String>,
) -> OsiLayer {
    OsiLayer {
        number,
        name: name.into(),
        direction,
        fields,
    }
}

fn clone_dir(layers: &[OsiLayer], direction: LayerDirection) -> Vec<OsiLayer> {
    layers
        .iter()
        .map(|l| OsiLayer {
            number: l.number,
            name: l.name.clone(),
            direction,
            fields: l.fields.clone(),
        })
        .collect()
}

/// Parse one Elastic JSON line from `tshark -T ek` into inbound/outbound OSI stacks.
/// Never panics: unknown / malformed packets yield empty or partial layers.
pub fn map_ek_packet(ek: &Value) -> (Vec<OsiLayer>, Vec<OsiLayer>) {
    let layers_obj = ek
        .get("layers")
        .or_else(|| ek.get("Layers"))
        .cloned()
        .unwrap_or_else(|| ek.clone());

    let mut inbound: Vec<OsiLayer> = Vec::new();

    // L1 Physical — frame / radiotap / wlan_radio
    let mut l1 = BTreeMap::new();
    if let Some(frame) = layers_obj.get("frame") {
        l1.extend(flatten_layer(frame));
    }
    if let Some(rt) = layers_obj.get("radiotap") {
        l1.extend(flatten_layer(rt));
    }
    if let Some(wr) = layers_obj.get("wlan_radio") {
        l1.extend(flatten_layer(wr));
    }
    if !l1.is_empty() {
        inbound.push(layer(1, "Physical", LayerDirection::Inbound, l1));
    }

    // L2 Data Link — eth / wlan / vlan / arp (ARP is L2.5 but shown at L2/L3 boundary)
    let mut l2 = BTreeMap::new();
    if let Some(eth) = layers_obj.get("eth") {
        l2.extend(flatten_layer(eth));
    }
    if let Some(wlan) = layers_obj.get("wlan") {
        l2.extend(flatten_layer(wlan));
    }
    if let Some(vlan) = layers_obj.get("vlan") {
        l2.extend(flatten_layer(vlan));
    }
    if !l2.is_empty() {
        inbound.push(layer(2, "Data Link", LayerDirection::Inbound, l2));
    }

    // L3 Network — ip / ipv6 / arp / icmp as network control
    let mut l3 = BTreeMap::new();
    if let Some(ip) = layers_obj.get("ip") {
        l3.extend(flatten_layer(ip));
    }
    if let Some(ip6) = layers_obj.get("ipv6") {
        l3.extend(flatten_layer(ip6));
    }
    if let Some(arp) = layers_obj.get("arp") {
        l3.extend(flatten_layer(arp));
    }
    if let Some(icmp) = layers_obj.get("icmp") {
        // ICMP is often treated as L3
        l3.insert("_icmp_present".into(), "true".into());
        let _ = icmp;
    }
    if let Some(icmp6) = layers_obj.get("icmpv6") {
        l3.insert("_icmpv6_present".into(), "true".into());
        let _ = icmp6;
    }
    if !l3.is_empty() {
        inbound.push(layer(3, "Network", LayerDirection::Inbound, l3));
    }

    // L4 Transport — tcp / udp / sctp / icmp detail
    let mut l4 = BTreeMap::new();
    if let Some(tcp) = layers_obj.get("tcp") {
        l4.extend(flatten_layer(tcp));
    }
    if let Some(udp) = layers_obj.get("udp") {
        l4.extend(flatten_layer(udp));
    }
    if let Some(icmp) = layers_obj.get("icmp") {
        l4.extend(flatten_layer(icmp));
    }
    if let Some(icmp6) = layers_obj.get("icmpv6") {
        l4.extend(flatten_layer(icmp6));
    }
    if !l4.is_empty() {
        inbound.push(layer(4, "Transport", LayerDirection::Inbound, l4));
    }

    // L5 Session — quic / tls handshake / rpc style
    let mut l5 = BTreeMap::new();
    if let Some(quic) = layers_obj.get("quic") {
        l5.extend(flatten_layer(quic));
    }
    if let Some(tls) = layers_obj.get("tls") {
        // session-ish subset
        let flat = flatten_layer(tls);
        for (k, v) in flat {
            if k.contains("handshake") || k.contains("session") || k.contains("version") {
                l5.insert(k, v);
            }
        }
        if l5.is_empty() {
            if let Some(tls) = layers_obj.get("tls") {
                l5.extend(flatten_layer(tls));
            }
        }
    }
    if !l5.is_empty() {
        inbound.push(layer(5, "Session", LayerDirection::Inbound, l5));
    }

    // L6 Presentation — tls crypto / mime
    let mut l6 = BTreeMap::new();
    if let Some(tls) = layers_obj.get("tls") {
        let flat = flatten_layer(tls);
        for (k, v) in flat {
            if k.contains("cipher")
                || k.contains("cert")
                || k.contains("encrypt")
                || k.contains("app_data")
            {
                l6.insert(k, v);
            }
        }
    }
    if let Some(mime) = layers_obj.get("mime_multipart") {
        l6.extend(flatten_layer(mime));
    }
    if !l6.is_empty() {
        inbound.push(layer(6, "Presentation", LayerDirection::Inbound, l6));
    }

    // L7 Application
    let mut l7 = BTreeMap::new();
    for proto in [
        "http", "http2", "http3", "dns", "dhcp", "dhcpv6", "ospf", "bgp", "mdns", "ssdp", "mqtt",
        "ftp", "smtp",
    ] {
        if let Some(p) = layers_obj.get(proto) {
            let mut flat = flatten_layer(p);
            flat.insert("_protocol".into(), proto.into());
            l7.extend(flat);
        }
    }
    if !l7.is_empty() {
        inbound.push(layer(7, "Application", LayerDirection::Inbound, l7));
    }

    // Outbound: mirror with Outbound direction (visual PDU egress view).
    let outbound = clone_dir(&inbound, LayerDirection::Outbound);
    (inbound, outbound)
}

/// Best-effort protocol label from EK layers.
pub fn detect_protocol(ek: &Value) -> String {
    let layers = ek.get("layers").unwrap_or(ek);
    for name in [
        "http3", "http2", "http", "quic", "tls", "dns", "dhcp", "dhcpv6", "ospf", "bgp", "mqtt",
        "icmp", "icmpv6", "tcp", "udp", "arp", "ipv6", "ip", "wlan", "eth",
    ] {
        if layers.get(name).is_some() {
            return name.to_uppercase();
        }
    }
    let frame = layers.get("frame").and_then(|f| {
        f.get("frame_frame_protocols")
            .or_else(|| f.get("protocols"))
            .and_then(|v| v.as_str())
    });
    frame
        .map(|s| s.split(':').next_back().unwrap_or("UNKNOWN").to_uppercase())
        .unwrap_or_else(|| "UNKNOWN".into())
}

pub fn payload_size(ek: &Value) -> u32 {
    let layers = ek.get("layers").unwrap_or(ek);
    layers
        .get("frame")
        .and_then(|f| {
            f.get("frame_frame_len")
                .or_else(|| f.get("frame_len"))
                .or_else(|| f.get("len"))
        })
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse().ok())
                .or_else(|| v.as_u64().map(|n| n as u32))
        })
        .unwrap_or(0)
}

pub fn ttl_from_ek(ek: &Value) -> u8 {
    let layers = ek.get("layers").unwrap_or(ek);
    layers
        .get("ip")
        .and_then(|ip| {
            ip.get("ip_ip_ttl")
                .or_else(|| ip.get("ttl"))
                .or_else(|| ip.get("ip_ttl"))
        })
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse().ok())
                .or_else(|| v.as_u64().map(|n| n as u8))
        })
        .unwrap_or(64)
}

pub fn macs_from_ek(ek: &Value) -> (Option<String>, Option<String>) {
    let layers = ek.get("layers").unwrap_or(ek);
    let src = layers
        .get("eth")
        .and_then(|e| {
            e.get("eth_eth_src")
                .or_else(|| e.get("src"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| {
            layers.get("wlan").and_then(|w| {
                w.get("wlan_wlan_sa")
                    .or_else(|| w.get("wlan_wlan_ta"))
                    .and_then(|v| v.as_str())
            })
        })
        .map(|s| s.to_string());
    let dst = layers
        .get("eth")
        .and_then(|e| {
            e.get("eth_eth_dst")
                .or_else(|| e.get("dst"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| {
            layers.get("wlan").and_then(|w| {
                w.get("wlan_wlan_da")
                    .or_else(|| w.get("wlan_wlan_ra"))
                    .and_then(|v| v.as_str())
            })
        })
        .map(|s| s.to_string());
    (src, dst)
}

pub fn ips_from_ek(ek: &Value) -> (Option<String>, Option<String>) {
    let layers = ek.get("layers").unwrap_or(ek);
    let src = layers
        .get("ip")
        .and_then(|ip| {
            ip.get("ip_ip_src")
                .or_else(|| ip.get("src"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| {
            layers.get("ipv6").and_then(|ip| {
                ip.get("ipv6_ipv6_src")
                    .or_else(|| ip.get("src"))
                    .and_then(|v| v.as_str())
            })
        })
        .or_else(|| {
            layers
                .get("arp")
                .and_then(|a| a.get("arp_arp_src_proto_ipv4").and_then(|v| v.as_str()))
        })
        .map(|s| s.to_string());
    let dst = layers
        .get("ip")
        .and_then(|ip| {
            ip.get("ip_ip_dst")
                .or_else(|| ip.get("dst"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| {
            layers.get("ipv6").and_then(|ip| {
                ip.get("ipv6_ipv6_dst")
                    .or_else(|| ip.get("dst"))
                    .and_then(|v| v.as_str())
            })
        })
        .or_else(|| {
            layers
                .get("arp")
                .and_then(|a| a.get("arp_arp_dst_proto_ipv4").and_then(|v| v.as_str()))
        })
        .map(|s| s.to_string());
    (src, dst)
}

pub fn vlan_from_ek(ek: &Value) -> Option<u16> {
    let layers = ek.get("layers").unwrap_or(ek);
    layers.get("vlan").and_then(|v| {
        v.get("vlan_vlan_id").or_else(|| v.get("id")).and_then(|x| {
            x.as_str()
                .and_then(|s| s.parse().ok())
                .or_else(|| x.as_u64().map(|n| n as u16))
        })
    })
}

pub fn timestamp_ms_from_ek(ek: &Value) -> u64 {
    ek.get("timestamp")
        .and_then(|t| {
            t.as_str()
                .and_then(|s| {
                    // epoch seconds or ms
                    if let Ok(f) = s.parse::<f64>() {
                        if f > 1e12 {
                            Some(f as u64)
                        } else if f > 1e9 {
                            Some((f * 1000.0) as u64)
                        } else {
                            Some(f as u64)
                        }
                    } else {
                        None
                    }
                })
                .or_else(|| t.as_u64())
        })
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assert_has_layer(layers: &[OsiLayer], number: u8) {
        assert!(
            layers.iter().any(|l| l.number == number),
            "missing layer {number} in {:?}",
            layers.iter().map(|l| l.number).collect::<Vec<_>>()
        );
    }

    #[test]
    fn maps_arp_sample() {
        let ek = json!({
            "timestamp": "1700000000.1",
            "layers": {
                "frame": { "frame_frame_len": "42", "frame_frame_protocols": "eth:ethertype:arp" },
                "eth": { "eth_eth_src": "02:00:00:00:00:01", "eth_eth_dst": "ff:ff:ff:ff:ff:ff" },
                "arp": {
                    "arp_arp_src_proto_ipv4": "192.168.10.1",
                    "arp_arp_dst_proto_ipv4": "192.168.10.2"
                }
            }
        });
        let (inn, out) = map_ek_packet(&ek);
        assert_has_layer(&inn, 1);
        assert_has_layer(&inn, 2);
        assert_has_layer(&inn, 3);
        assert_eq!(inn.len(), out.len());
        assert!(out.iter().all(|l| l.direction == LayerDirection::Outbound));
        assert_eq!(detect_protocol(&ek), "ARP");
        let (s, d) = ips_from_ek(&ek);
        assert_eq!(s.as_deref(), Some("192.168.10.1"));
        assert_eq!(d.as_deref(), Some("192.168.10.2"));
    }

    #[test]
    fn maps_icmp_sample() {
        let ek = json!({
            "layers": {
                "frame": { "frame_frame_len": "98" },
                "eth": { "eth_eth_src": "02:aa:00:00:00:01", "eth_eth_dst": "02:aa:00:00:00:02" },
                "ip": { "ip_ip_src": "10.0.0.1", "ip_ip_dst": "10.0.0.2", "ip_ip_ttl": "64" },
                "icmp": { "icmp_icmp_type": "8", "icmp_icmp_code": "0" }
            }
        });
        let (inn, _) = map_ek_packet(&ek);
        assert_has_layer(&inn, 3);
        assert_has_layer(&inn, 4);
        assert_eq!(ttl_from_ek(&ek), 64);
        assert_eq!(detect_protocol(&ek), "ICMP");
    }

    #[test]
    fn maps_dhcp_sample() {
        let ek = json!({
            "layers": {
                "frame": { "frame_frame_len": "342" },
                "eth": { "eth_eth_src": "02:11:22:33:44:55", "eth_eth_dst": "ff:ff:ff:ff:ff:ff" },
                "ip": { "ip_ip_src": "0.0.0.0", "ip_ip_dst": "255.255.255.255", "ip_ip_ttl": "64" },
                "udp": { "udp_udp_srcport": "68", "udp_udp_dstport": "67" },
                "dhcp": { "dhcp_dhcp_option_dhcp": "Discover", "dhcp_dhcp_type": "1" }
            }
        });
        let (inn, _) = map_ek_packet(&ek);
        assert_has_layer(&inn, 4);
        assert_has_layer(&inn, 7);
        assert_eq!(detect_protocol(&ek), "DHCP");
        let app = inn.iter().find(|l| l.number == 7).unwrap();
        assert!(app
            .fields
            .values()
            .any(|v| v.contains("Discover") || v == "1" || v == "dhcp"));
    }

    #[test]
    fn maps_wlan_80211_sample() {
        let ek = json!({
            "layers": {
                "frame": { "frame_frame_len": "128" },
                "radiotap": { "radiotap_radiotap_dbm_antsignal": "-48" },
                "wlan_radio": { "wlan_radio_wlan_radio_channel": "36" },
                "wlan": {
                    "wlan_wlan_fc_type": "0",
                    "wlan_wlan_fc_subtype": "8",
                    "wlan_wlan_sa": "02:11:22:33:44:55",
                    "wlan_wlan_da": "ff:ff:ff:ff:ff:ff",
                    "wlan_wlan_ssid": "NetLab-WiFi7"
                }
            }
        });
        let (inn, _) = map_ek_packet(&ek);
        assert_has_layer(&inn, 1);
        assert_has_layer(&inn, 2);
        assert_eq!(detect_protocol(&ek), "WLAN");
        let (src, _) = macs_from_ek(&ek);
        assert_eq!(src.as_deref(), Some("02:11:22:33:44:55"));
    }

    #[test]
    fn maps_http3_quic_sample() {
        let ek = json!({
            "layers": {
                "frame": { "frame_frame_len": "1200" },
                "eth": { "eth_eth_src": "02:00:00:00:00:0a", "eth_eth_dst": "02:00:00:00:00:0b" },
                "ip": { "ip_ip_src": "192.168.10.20", "ip_ip_dst": "192.168.10.10", "ip_ip_ttl": "64" },
                "udp": { "udp_udp_srcport": "54321", "udp_udp_dstport": "443" },
                "quic": { "quic_quic_version": "0x00000001", "quic_quic_long_packet_type": "initial" },
                "tls": { "tls_tls_handshake_version": "0x0304", "tls_tls_handshake_ciphersuite": "TLS_AES_128_GCM_SHA256" },
                "http3": { "http3_http3_frame_type": "HEADERS", ":method": "GET", ":path": "/" }
            }
        });
        let (inn, out) = map_ek_packet(&ek);
        assert_has_layer(&inn, 4);
        assert_has_layer(&inn, 5);
        assert_has_layer(&inn, 6);
        assert_has_layer(&inn, 7);
        assert_eq!(out.len(), inn.len());
        assert_eq!(detect_protocol(&ek), "HTTP3");
    }

    #[test]
    fn malformed_packet_does_not_panic() {
        let ek = json!({ "not": "a packet", "layers": 123 });
        let (inn, out) = map_ek_packet(&ek);
        assert!(inn.is_empty());
        assert!(out.is_empty());
        let _ = detect_protocol(&json!({}));
        let _ = payload_size(&json!(null));
    }
}
