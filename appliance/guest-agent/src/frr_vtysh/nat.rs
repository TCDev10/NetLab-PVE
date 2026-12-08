//! NAT/PAT via nftables (masquerade / SNAT / DNAT) for router templates.

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, validate_iface_name};
use crate::netlink_ip::{parse_ip_address, CidrAddress};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NatKind {
    Masquerade,
    Snat,
    Dnat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NatRule {
    pub kind: NatKind,
    /// Egress interface for MASQUERADE / SNAT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oif: Option<String>,
    /// Ingress interface for DNAT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iif: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saddr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daddr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dport: Option<u16>,
    /// SNAT/DNAT translated address (and optional port for PAT).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_port: Option<u16>,
}

/// Render nftables NAT ruleset fragment (pure; unit-tested).
pub fn render_nat_ruleset(rules: &[NatRule]) -> AgentResult<String> {
    for r in rules {
        validate_nat_rule(r)?;
    }

    let mut out = String::from(
        "table ip netlab_nat {\n  chain postrouting {\n    type nat hook postrouting priority 100; policy accept;\n  }\n  chain prerouting {\n    type nat hook prerouting priority -100; policy accept;\n  }\n}\n",
    );

    for r in rules {
        out.push_str(&render_nat_add_rule(r)?);
        out.push('\n');
    }
    Ok(out)
}

pub fn render_nat_add_rule(rule: &NatRule) -> AgentResult<String> {
    validate_nat_rule(rule)?;
    let mut parts: Vec<String> = vec![
        "add".into(),
        "rule".into(),
        "ip".into(),
        "netlab_nat".into(),
    ];

    match rule.kind {
        NatKind::Masquerade | NatKind::Snat => parts.push("postrouting".into()),
        NatKind::Dnat => parts.push("prerouting".into()),
    }

    if let Some(oif) = &rule.oif {
        parts.push("oifname".into());
        parts.push(oif.clone());
    }
    if let Some(iif) = &rule.iif {
        parts.push("iifname".into());
        parts.push(iif.clone());
    }
    if let Some(saddr) = &rule.saddr {
        parts.push("ip".into());
        parts.push("saddr".into());
        parts.push(normalize_cidr_or_ip(saddr)?);
    }
    if let Some(daddr) = &rule.daddr {
        parts.push("ip".into());
        parts.push("daddr".into());
        parts.push(normalize_cidr_or_ip(daddr)?);
    }
    if let Some(proto) = &rule.protocol {
        parts.push(proto.clone());
    }
    if let Some(dport) = rule.dport {
        parts.push("dport".into());
        parts.push(dport.to_string());
    }

    match rule.kind {
        NatKind::Masquerade => parts.push("masquerade".into()),
        NatKind::Snat => {
            let to = rule
                .to_address
                .as_deref()
                .ok_or_else(|| AgentError::InvalidArgument("SNAT richiede toAddress".into()))?;
            parts.push("snat".into());
            parts.push("to".into());
            parts.push(to.to_string());
        }
        NatKind::Dnat => {
            let to = rule
                .to_address
                .as_deref()
                .ok_or_else(|| AgentError::InvalidArgument("DNAT richiede toAddress".into()))?;
            parts.push("dnat".into());
            parts.push("to".into());
            if let Some(port) = rule.to_port {
                parts.push(format!("{to}:{port}"));
            } else {
                parts.push(to.to_string());
            }
        }
    }

    Ok(parts.join(" "))
}

fn normalize_cidr_or_ip(value: &str) -> AgentResult<String> {
    if value.contains('/') {
        Ok(CidrAddress::parse(value)?.as_canonical())
    } else {
        Ok(parse_ip_address(value)?.to_string())
    }
}

fn validate_nat_rule(rule: &NatRule) -> AgentResult<()> {
    if let Some(oif) = &rule.oif {
        validate_iface_name(oif)?;
    }
    if let Some(iif) = &rule.iif {
        validate_iface_name(iif)?;
    }
    if let Some(proto) = &rule.protocol {
        if !matches!(proto.as_str(), "tcp" | "udp" | "icmp") {
            return Err(AgentError::InvalidArgument(format!(
                "protocollo NAT non supportato: {proto}"
            )));
        }
    }
    match rule.kind {
        NatKind::Masquerade => {
            if rule.oif.is_none() {
                return Err(AgentError::InvalidArgument(
                    "MASQUERADE richiede oif".into(),
                ));
            }
        }
        NatKind::Snat => {
            if rule.to_address.is_none() {
                return Err(AgentError::InvalidArgument(
                    "SNAT richiede toAddress".into(),
                ));
            }
        }
        NatKind::Dnat => {
            if rule.to_address.is_none() {
                return Err(AgentError::InvalidArgument(
                    "DNAT/PAT richiede toAddress".into(),
                ));
            }
        }
    }
    Ok(())
}

pub fn apply_nat_rules(rules: &[NatRule]) -> AgentResult<GuestActionResult> {
    let ruleset = render_nat_ruleset(rules)?;
    let tmp = std::env::temp_dir().join(format!("netlab-nat-{}.nft", std::process::id()));
    std::fs::write(&tmp, &ruleset)?;
    let tmp_s = tmp.display().to_string();

    // Ensure table exists by loading full fragment.
    let apply = run_argv("nft", &["-f", &tmp_s])?;
    let _ = std::fs::remove_file(&tmp);

    let mut commands = vec![format_cli_command("nft", &["-f", &tmp_s])];
    for r in rules {
        commands.push(render_nat_add_rule(r)?);
    }

    if !apply.success {
        return Err(AgentError::Command(format!(
            "nft NAT fallito: {}",
            apply.stderr.trim()
        )));
    }

    Ok(GuestActionResult::ok(
        "apply_nat_rules",
        format!("{} regole NAT/PAT applicate", rules.len()),
        commands,
    )
    .with_output(apply.stdout, apply.stderr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masquerade_and_pat_rules() {
        let rules = vec![
            NatRule {
                kind: NatKind::Masquerade,
                oif: Some("eth0".into()),
                iif: None,
                saddr: Some("10.0.0.0/24".into()),
                daddr: None,
                protocol: None,
                dport: None,
                to_address: None,
                to_port: None,
            },
            NatRule {
                kind: NatKind::Dnat,
                oif: None,
                iif: Some("eth0".into()),
                saddr: None,
                daddr: None,
                protocol: Some("tcp".into()),
                dport: Some(8080),
                to_address: Some("10.0.0.10".into()),
                to_port: Some(80),
            },
            NatRule {
                kind: NatKind::Snat,
                oif: Some("eth0".into()),
                iif: None,
                saddr: Some("10.0.0.0/8".into()),
                daddr: None,
                protocol: None,
                dport: None,
                to_address: Some("203.0.113.5".into()),
                to_port: None,
            },
        ];
        let rs = render_nat_ruleset(&rules).unwrap();
        assert!(rs.contains("table ip netlab_nat"));
        assert!(rs.contains("type nat hook postrouting"));
        assert!(rs.contains("type nat hook prerouting"));

        let m = render_nat_add_rule(&rules[0]).unwrap();
        assert_eq!(
            m,
            "add rule ip netlab_nat postrouting oifname eth0 ip saddr 10.0.0.0/24 masquerade"
        );
        let d = render_nat_add_rule(&rules[1]).unwrap();
        assert!(d.contains("dnat to 10.0.0.10:80"));
        assert!(d.contains("dport 8080"));
        let s = render_nat_add_rule(&rules[2]).unwrap();
        assert!(s.contains("snat to 203.0.113.5"));
    }
}
