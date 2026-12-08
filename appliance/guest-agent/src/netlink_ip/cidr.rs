use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::error::{AgentError, AgentResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CidrAddress {
    pub address: IpAddr,
    pub prefix_len: u8,
}

impl CidrAddress {
    pub fn parse(input: &str) -> AgentResult<Self> {
        let trimmed = input.trim();
        let (addr_part, prefix_part) = trimmed.split_once('/').ok_or_else(|| {
            AgentError::InvalidCidr(format!("'{trimmed}' deve essere in forma address/prefix"))
        })?;

        let address: IpAddr = addr_part.parse().map_err(|_| {
            AgentError::InvalidCidr(format!("indirizzo IP non valido in '{trimmed}'"))
        })?;
        let prefix_len: u8 = prefix_part.parse().map_err(|_| {
            AgentError::InvalidCidr(format!("prefisso non numerico in '{trimmed}'"))
        })?;

        let max = match address {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        if prefix_len > max {
            return Err(AgentError::InvalidCidr(format!(
                "prefisso /{prefix_len} fuori range per {address} (max /{max})"
            )));
        }

        Ok(Self {
            address,
            prefix_len,
        })
    }

    pub fn require_v4(&self) -> AgentResult<Ipv4Addr> {
        match self.address {
            IpAddr::V4(v4) => Ok(v4),
            IpAddr::V6(_) => Err(AgentError::InvalidCidr(
                "atteso IPv4 CIDR, ricevuto IPv6".into(),
            )),
        }
    }

    pub fn require_v6(&self) -> AgentResult<Ipv6Addr> {
        match self.address {
            IpAddr::V6(v6) => Ok(v6),
            IpAddr::V4(_) => Err(AgentError::InvalidCidr(
                "atteso IPv6 CIDR, ricevuto IPv4".into(),
            )),
        }
    }

    pub fn as_canonical(&self) -> String {
        format!("{}/{}", self.address, self.prefix_len)
    }
}

pub fn parse_ip_address(input: &str) -> AgentResult<IpAddr> {
    input
        .trim()
        .parse()
        .map_err(|_| AgentError::InvalidArgument(format!("IP non valido: '{input}'")))
}

pub fn validate_dns_server(input: &str) -> AgentResult<IpAddr> {
    parse_ip_address(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_v4_and_v6_cidrs() {
        let v4 = CidrAddress::parse("192.168.1.10/24").unwrap();
        assert_eq!(v4.prefix_len, 24);
        assert!(v4.require_v4().is_ok());

        let v6 = CidrAddress::parse("2001:db8::1/64").unwrap();
        assert_eq!(v6.prefix_len, 64);
        assert!(v6.require_v6().is_ok());
    }

    #[test]
    fn rejects_bad_cidrs() {
        assert!(CidrAddress::parse("10.0.0.1").is_err());
        assert!(CidrAddress::parse("10.0.0.1/33").is_err());
        assert!(CidrAddress::parse("gggg::1/64").is_err());
        assert!(CidrAddress::parse("2001:db8::1/129").is_err());
        assert_eq!(
            CidrAddress::parse("not-an-ip/24").unwrap_err().code(),
            "invalid_cidr"
        );
    }

    #[test]
    fn family_mismatch_helpers() {
        let v4 = CidrAddress::parse("10.0.0.1/8").unwrap();
        assert!(v4.require_v6().is_err());
        let v6 = CidrAddress::parse("fe80::1/64").unwrap();
        assert!(v6.require_v4().is_err());
    }
}
