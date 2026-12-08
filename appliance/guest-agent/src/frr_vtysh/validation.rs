use std::net::Ipv4Addr;

use crate::error::{AgentError, AgentResult};
use crate::switch_vlan::validate_vlan_id;

/// BGP ASN: 1–4294967295 (asplain; 0 reserved).
pub fn validate_bgp_asn(asn: u32) -> AgentResult<()> {
    if asn == 0 {
        return Err(AgentError::InvalidArgument(
            "ASN BGP 0 non valido (ammessi 1–4294967295)".into(),
        ));
    }
    Ok(())
}

/// OSPF Area ID as dotted-quad or decimal 0–4294967295.
pub fn validate_ospf_area_id(area: &str) -> AgentResult<String> {
    let trimmed = area.trim();
    if trimmed.is_empty() {
        return Err(AgentError::InvalidArgument(
            "OSPF Area ID vuoto".into(),
        ));
    }
    if let Ok(n) = trimmed.parse::<u32>() {
        // Canonical dotted form for FRR.
        let a = Ipv4Addr::from(n);
        return Ok(a.to_string());
    }
    let ip: Ipv4Addr = trimmed.parse().map_err(|_| {
        AgentError::InvalidArgument(format!(
            "OSPF Area ID non valido '{trimmed}' (atteso N o A.B.C.D)"
        ))
    })?;
    Ok(ip.to_string())
}

/// VXLAN VNI: 1–16777215 (24-bit).
pub fn validate_vxlan_vni(vni: u32) -> AgentResult<()> {
    if !(1..=16_777_215).contains(&vni) {
        return Err(AgentError::InvalidArgument(format!(
            "VNI VXLAN {vni} fuori range (ammessi 1–16777215)"
        )));
    }
    Ok(())
}

pub fn validate_router_id(router_id: &str) -> AgentResult<()> {
    let _: Ipv4Addr = router_id.trim().parse().map_err(|_| {
        AgentError::InvalidArgument(format!(
            "router-id non valido '{router_id}' (atteso IPv4 A.B.C.D)"
        ))
    })?;
    Ok(())
}

pub use validate_vlan_id;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asn_and_vni_bounds() {
        assert!(validate_bgp_asn(65001).is_ok());
        assert!(validate_bgp_asn(0).is_err());
        assert!(validate_vxlan_vni(10000).is_ok());
        assert!(validate_vxlan_vni(0).is_err());
        assert!(validate_vxlan_vni(16_777_216).is_err());
    }

    #[test]
    fn ospf_area_dotted_and_decimal() {
        assert_eq!(validate_ospf_area_id("0").unwrap(), "0.0.0.0");
        assert_eq!(validate_ospf_area_id("0.0.0.1").unwrap(), "0.0.0.1");
        assert!(validate_ospf_area_id("bad").is_err());
    }
}
