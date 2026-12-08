//! Host firewall management via `nftables` (structured rules → real `nft` argv).

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, validate_iface_name};
use crate::netlink_ip::{parse_ip_address, CidrAddress};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NftFamily {
    Inet,
    Ip,
    Ip6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NftChain {
    Input,
    Forward,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NftAction {
    Accept,
    Drop,
    Reject,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallRule {
    pub family: NftFamily,
    pub chain: NftChain,
    pub action: NftAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sport: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dport: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saddr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daddr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iif: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oif: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

impl NftFamily {
    fn as_str(self) -> &'static str {
        match self {
            Self::Inet => "inet",
            Self::Ip => "ip",
            Self::Ip6 => "ip6",
        }
    }
}

impl NftChain {
    fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Forward => "forward",
            Self::Output => "output",
        }
    }
}

impl NftAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Drop => "drop",
            Self::Reject => "reject",
        }
    }
}

/// Render a complete nftables ruleset for the NetLab host table.
pub fn render_nft_ruleset(rules: &[FirewallRule], flush_first: bool) -> AgentResult<String> {
    for rule in rules {
        validate_rule(rule)?;
    }

    let mut out = String::new();
    if flush_first {
        out.push_str("flush ruleset\n");
    }

    out.push_str("table inet netlab {\n");
    out.push_str("  chain input {\n");
    out.push_str("    type filter hook input priority 0; policy accept;\n");
    out.push_str("  }\n");
    out.push_str("  chain forward {\n");
    out.push_str("    type filter hook forward priority 0; policy accept;\n");
    out.push_str("  }\n");
    out.push_str("  chain output {\n");
    out.push_str("    type filter hook output priority 0; policy accept;\n");
    out.push_str("  }\n");
    out.push_str("}\n");

    // Also emit family-specific tables when rules request ip/ip6.
    let needs_ip = rules.iter().any(|r| r.family == NftFamily::Ip);
    let needs_ip6 = rules.iter().any(|r| r.family == NftFamily::Ip6);
    if needs_ip {
        out.push_str(&base_table("ip"));
    }
    if needs_ip6 {
        out.push_str(&base_table("ip6"));
    }

    for rule in rules {
        out.push_str(&render_rule_line(rule)?);
        out.push('\n');
    }

    Ok(out)
}

fn base_table(family: &str) -> String {
    format!(
        "table {family} netlab {{\n  chain input {{ type filter hook input priority 0; policy accept; }}\n  chain forward {{ type filter hook forward priority 0; policy accept; }}\n  chain output {{ type filter hook output priority 0; policy accept; }}\n}}\n"
    )
}

pub fn render_rule_line(rule: &FirewallRule) -> AgentResult<String> {
    validate_rule(rule)?;
    let mut parts = vec![
        "add".into(),
        "rule".into(),
        rule.family.as_str().to_string(),
        "netlab".into(),
        rule.chain.as_str().to_string(),
    ];

    if let Some(iif) = &rule.iif {
        parts.push("iifname".into());
        parts.push(iif.clone());
    }
    if let Some(oif) = &rule.oif {
        parts.push("oifname".into());
        parts.push(oif.clone());
    }
    if let Some(proto) = &rule.protocol {
        parts.push(proto.clone());
    }
    if let Some(saddr) = &rule.saddr {
        parts.push("ip".into());
        parts.push("saddr".into());
        parts.push(normalize_addr(saddr, rule.family)?);
    }
    if let Some(daddr) = &rule.daddr {
        parts.push("ip".into());
        parts.push("daddr".into());
        parts.push(normalize_addr(daddr, rule.family)?);
    }
    if let Some(sport) = rule.sport {
        parts.push("sport".into());
        parts.push(sport.to_string());
    }
    if let Some(dport) = rule.dport {
        parts.push("dport".into());
        parts.push(dport.to_string());
    }
    if let Some(comment) = &rule.comment {
        validate_comment(comment)?;
        parts.push("comment".into());
        parts.push(format!("\"{comment}\""));
    }
    parts.push(rule.action.as_str().to_string());

    Ok(parts.join(" "))
}

fn normalize_addr(value: &str, family: NftFamily) -> AgentResult<String> {
    if value.contains('/') {
        let cidr = CidrAddress::parse(value)?;
        match family {
            NftFamily::Ip => {
                cidr.require_v4()?;
            }
            NftFamily::Ip6 => {
                cidr.require_v6()?;
            }
            NftFamily::Inet => {}
        }
        return Ok(cidr.as_canonical());
    }
    let ip = parse_ip_address(value)?;
    match family {
        NftFamily::Ip if !ip.is_ipv4() => {
            return Err(AgentError::InvalidArgument(
                "indirizzo IPv4 richiesto per family=ip".into(),
            ));
        }
        NftFamily::Ip6 if !ip.is_ipv6() => {
            return Err(AgentError::InvalidArgument(
                "indirizzo IPv6 richiesto per family=ip6".into(),
            ));
        }
        _ => {}
    }
    Ok(ip.to_string())
}

fn validate_rule(rule: &FirewallRule) -> AgentResult<()> {
    if let Some(proto) = &rule.protocol {
        let ok = matches!(
            proto.as_str(),
            "tcp" | "udp" | "icmp" | "icmpv6" | "esp" | "ah" | "sctp"
        );
        if !ok {
            return Err(AgentError::InvalidArgument(format!(
                "protocollo nft non supportato: {proto}"
            )));
        }
    }
    if let Some(iif) = &rule.iif {
        validate_iface_name(iif)?;
    }
    if let Some(oif) = &rule.oif {
        validate_iface_name(oif)?;
    }
    Ok(())
}

fn validate_comment(comment: &str) -> AgentResult<()> {
    if comment.len() > 128
        || comment
            .chars()
            .any(|c| matches!(c, '"' | '\n' | '\r' | ';' | '`'))
    {
        return Err(AgentError::InvalidArgument(
            "commento firewall non valido".into(),
        ));
    }
    Ok(())
}

pub fn apply_host_firewall_rules(
    rules: &[FirewallRule],
    flush_first: bool,
) -> AgentResult<GuestActionResult> {
    let ruleset = render_nft_ruleset(rules, flush_first)?;
    let mut commands = Vec::new();

    if flush_first {
        let flush = run_argv("nft", &["flush", "ruleset"])?;
        commands.push(flush.cli.clone());
        if !flush.success {
            return Err(AgentError::Command(format!(
                "{}: {}",
                flush.cli,
                flush.stderr.trim()
            )));
        }
    }

    // Apply via `nft -f -` using a temp file to avoid shell interpolation.
    let tmp = std::env::temp_dir().join(format!("netlab-nft-{}.conf", std::process::id()));
    std::fs::write(&tmp, &ruleset)?;
    let tmp_str = tmp.display().to_string();
    let apply = run_argv("nft", &["-f", &tmp_str])?;
    commands.push(format_cli_command("nft", &["-f", &tmp_str]));
    let _ = std::fs::remove_file(&tmp);

    if !apply.success {
        return Err(AgentError::Command(format!(
            "nft -f fallito: {}",
            apply.stderr.trim()
        )));
    }

    for rule in rules {
        commands.push(render_rule_line(rule)?);
    }

    Ok(GuestActionResult::ok(
        "apply_host_firewall_rules",
        format!("{} regole nftables applicate", rules.len()),
        commands,
    )
    .with_output(apply.stdout, apply.stderr))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rules() -> Vec<FirewallRule> {
        vec![
            FirewallRule {
                family: NftFamily::Inet,
                chain: NftChain::Input,
                action: NftAction::Accept,
                protocol: Some("tcp".into()),
                sport: None,
                dport: Some(22),
                saddr: None,
                daddr: None,
                iif: Some("eth0".into()),
                oif: None,
                comment: Some("ssh".into()),
            },
            FirewallRule {
                family: NftFamily::Ip,
                chain: NftChain::Forward,
                action: NftAction::Drop,
                protocol: None,
                sport: None,
                dport: None,
                saddr: Some("10.0.0.0/8".into()),
                daddr: Some("192.168.0.0/16".into()),
                iif: None,
                oif: Some("eth1".into()),
                comment: None,
            },
        ]
    }

    #[test]
    fn generates_nft_ruleset_with_flush_and_rules() {
        let rendered = render_nft_ruleset(&sample_rules(), true).expect("render");
        assert!(rendered.contains("flush ruleset"));
        assert!(rendered.contains("table inet netlab"));
        assert!(rendered.contains("table ip netlab"));
        assert!(rendered.contains("add rule inet netlab input"));
        assert!(rendered.contains("tcp"));
        assert!(rendered.contains("dport 22"));
        assert!(rendered.contains("accept"));
        assert!(rendered.contains("add rule ip netlab forward"));
        assert!(rendered.contains("ip saddr 10.0.0.0/8"));
        assert!(rendered.contains("drop"));
    }

    #[test]
    fn equivalent_cli_contains_exact_nft_argv() {
        let line = render_rule_line(&sample_rules()[0]).unwrap();
        assert_eq!(
            line,
            "add rule inet netlab input iifname eth0 tcp dport 22 comment \"ssh\" accept"
        );
        let cli = format_cli_command("nft", &["flush", "ruleset"]);
        assert_eq!(cli, "nft flush ruleset");
    }

    #[test]
    fn rejects_bad_protocol_and_iface() {
        let mut rule = sample_rules()[0].clone();
        rule.protocol = Some("ftp".into());
        assert!(validate_rule(&rule).is_err());
        rule.protocol = Some("tcp".into());
        rule.iif = Some("eth0;rm".into());
        assert!(validate_rule(&rule).is_err());
    }
}
