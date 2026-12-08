//! IPv4/IPv6 configuration via validated `ip` / DHCP / DNS argv (no `sh -c`).

mod cidr;
mod diagnostics;

pub use cidr::{parse_ip_address, validate_dns_server, CidrAddress};
pub use diagnostics::{run_diagnostic_command, DiagnosticKind};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure, validate_iface_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticRouteSpec {
    pub destination_cidr: String,
    pub gateway: Option<String>,
    pub device: Option<String>,
    pub metric: Option<u32>,
}

pub fn set_interface_state(interface: &str, up: bool) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    let state = if up { "up" } else { "down" };
    let args = ["link", "set", "dev", interface, state];
    let out = run_argv("ip", &args)?;
    if !out.success {
        return Err(AgentError::Command(format!(
            "{}: {}",
            out.cli,
            out.stderr.trim()
        )));
    }
    Ok(GuestActionResult::ok(
        "set_interface_state",
        format!("interfaccia {interface} impostata {state}"),
        vec![out.cli],
    ))
}

pub fn configure_ipv4_static(
    interface: &str,
    address_cidr: &str,
    gateway: Option<&str>,
) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    let cidr = CidrAddress::parse(address_cidr)?;
    cidr.require_v4()?;
    let canonical = cidr.as_canonical();

    let mut commands = Vec::new();

    // Flush existing IPv4 addresses on the interface before applying static config.
    let flush = run_argv("ip", &["-4", "addr", "flush", "dev", interface])?;
    commands.push(flush.cli);
    if !flush.success {
        return Err(AgentError::Command(flush.stderr));
    }

    let add = run_argv("ip", &["addr", "add", &canonical, "dev", interface])?;
    commands.push(add.cli.clone());
    if !add.success {
        return Err(AgentError::Command(format!(
            "{}: {}",
            add.cli,
            add.stderr.trim()
        )));
    }

    let up = run_argv("ip", &["link", "set", "dev", interface, "up"])?;
    commands.push(up.cli);
    if !up.success {
        return Err(AgentError::Command(up.stderr));
    }

    if let Some(gw) = gateway {
        let gw_ip = parse_ip_address(gw)?;
        if !gw_ip.is_ipv4() {
            return Err(AgentError::InvalidArgument(
                "gateway IPv4 richiesto per ConfigureIpv4Static".into(),
            ));
        }
        let gw_s = gw_ip.to_string();
        let route = run_argv(
            "ip",
            &[
                "route", "replace", "default", "via", &gw_s, "dev", interface,
            ],
        )?;
        commands.push(route.cli.clone());
        if !route.success {
            return Err(AgentError::Command(format!(
                "{}: {}",
                route.cli,
                route.stderr.trim()
            )));
        }
    }

    Ok(GuestActionResult::ok(
        "configure_ipv4_static",
        format!("IPv4 statico {canonical} su {interface}"),
        commands,
    ))
}

pub fn configure_ipv4_dhcp(interface: &str) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    let mut commands = Vec::new();

    let up = run_argv("ip", &["link", "set", "dev", interface, "up"])?;
    commands.push(up.cli);
    if !up.success {
        return Err(AgentError::Command(up.stderr));
    }

    // Prefer busybox udhcpc (Alpine default), fall back to ISC dhclient.
    let udhcpc = run_argv_allow_failure("udhcpc", &["-i", interface, "-n", "-q", "-t", "3"])?;
    commands.push(udhcpc.cli.clone());
    if udhcpc.success {
        return Ok(GuestActionResult::ok(
            "configure_ipv4_dhcp",
            format!("DHCP IPv4 acquisito su {interface} via udhcpc"),
            commands,
        )
        .with_output(udhcpc.stdout, udhcpc.stderr));
    }

    let dhclient = run_argv("dhclient", &["-v", "-1", interface])?;
    commands.push(dhclient.cli.clone());
    if !dhclient.success {
        return Err(AgentError::Command(format!(
            "DHCP fallito (udhcpc/dhclient): {}",
            dhclient.stderr.trim()
        )));
    }

    Ok(GuestActionResult::ok(
        "configure_ipv4_dhcp",
        format!("DHCP IPv4 acquisito su {interface} via dhclient"),
        commands,
    )
    .with_output(dhclient.stdout, dhclient.stderr))
}

pub fn configure_ipv6_static(
    interface: &str,
    address_cidr: &str,
    gateway: Option<&str>,
) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    let cidr = CidrAddress::parse(address_cidr)?;
    cidr.require_v6()?;
    let canonical = cidr.as_canonical();

    let mut commands = Vec::new();
    let disable_ra = run_argv(
        "sysctl",
        &["-w", &format!("net.ipv6.conf.{interface}.accept_ra=0")],
    )?;
    commands.push(disable_ra.cli);

    let add = run_argv(
        "ip",
        &["-6", "addr", "replace", &canonical, "dev", interface],
    )?;
    commands.push(add.cli.clone());
    if !add.success {
        return Err(AgentError::Command(format!(
            "{}: {}",
            add.cli,
            add.stderr.trim()
        )));
    }

    let up = run_argv("ip", &["link", "set", "dev", interface, "up"])?;
    commands.push(up.cli);

    if let Some(gw) = gateway {
        let gw_ip = parse_ip_address(gw)?;
        if !gw_ip.is_ipv6() {
            return Err(AgentError::InvalidArgument(
                "gateway IPv6 richiesto per ConfigureIpv6Static".into(),
            ));
        }
        let gw_s = gw_ip.to_string();
        let route = run_argv(
            "ip",
            &[
                "-6", "route", "replace", "default", "via", &gw_s, "dev", interface,
            ],
        )?;
        commands.push(route.cli.clone());
        if !route.success {
            return Err(AgentError::Command(route.stderr));
        }
    }

    Ok(GuestActionResult::ok(
        "configure_ipv6_static",
        format!("IPv6 statico {canonical} su {interface}"),
        commands,
    ))
}

pub fn configure_ipv6_slaac(interface: &str) -> AgentResult<GuestActionResult> {
    validate_iface_name(interface)?;
    let mut commands = Vec::new();

    for (key, value) in [
        (format!("net.ipv6.conf.{interface}.accept_ra"), "1"),
        (format!("net.ipv6.conf.{interface}.autoconf"), "1"),
        (format!("net.ipv6.conf.{interface}.disable_ipv6"), "0"),
    ] {
        let out = run_argv("sysctl", &["-w", &format!("{key}={value}")])?;
        commands.push(out.cli.clone());
        if !out.success {
            return Err(AgentError::Command(out.stderr));
        }
    }

    let up = run_argv("ip", &["link", "set", "dev", interface, "up"])?;
    commands.push(up.cli);

    Ok(GuestActionResult::ok(
        "configure_ipv6_slaac",
        format!("SLAAC abilitato su {interface}"),
        commands,
    ))
}

pub fn add_static_route(spec: &StaticRouteSpec) -> AgentResult<GuestActionResult> {
    let cidr = CidrAddress::parse(&spec.destination_cidr)?;
    let dest = cidr.as_canonical();
    let family_flag = match cidr.address {
        std::net::IpAddr::V4(_) => "-4",
        std::net::IpAddr::V6(_) => "-6",
    };

    let mut args: Vec<&str> = vec![family_flag, "route", "replace", &dest];
    let gw_owned;
    if let Some(gw) = &spec.gateway {
        let parsed = parse_ip_address(gw)?;
        gw_owned = parsed.to_string();
        args.push("via");
        args.push(&gw_owned);
    }
    let dev_owned;
    if let Some(dev) = &spec.device {
        validate_iface_name(dev)?;
        dev_owned = dev.clone();
        args.push("dev");
        args.push(&dev_owned);
    }
    let metric_owned;
    if let Some(metric) = spec.metric {
        metric_owned = metric.to_string();
        args.push("metric");
        args.push(&metric_owned);
    }

    if spec.gateway.is_none() && spec.device.is_none() {
        return Err(AgentError::InvalidArgument(
            "AddStaticRoute richiede gateway e/o device".into(),
        ));
    }

    let out = run_argv("ip", &args)?;
    if !out.success {
        return Err(AgentError::Command(format!(
            "{}: {}",
            out.cli,
            out.stderr.trim()
        )));
    }
    Ok(GuestActionResult::ok(
        "add_static_route",
        format!("rotta {dest} aggiunta/sostituita"),
        vec![out.cli],
    ))
}

pub fn delete_static_route(spec: &StaticRouteSpec) -> AgentResult<GuestActionResult> {
    let cidr = CidrAddress::parse(&spec.destination_cidr)?;
    let dest = cidr.as_canonical();
    let family_flag = match cidr.address {
        std::net::IpAddr::V4(_) => "-4",
        std::net::IpAddr::V6(_) => "-6",
    };

    let mut args: Vec<&str> = vec![family_flag, "route", "del", &dest];
    let gw_owned;
    if let Some(gw) = &spec.gateway {
        let parsed = parse_ip_address(gw)?;
        gw_owned = parsed.to_string();
        args.push("via");
        args.push(&gw_owned);
    }
    let dev_owned;
    if let Some(dev) = &spec.device {
        validate_iface_name(dev)?;
        dev_owned = dev.clone();
        args.push("dev");
        args.push(&dev_owned);
    }

    let out = run_argv("ip", &args)?;
    if !out.success {
        return Err(AgentError::Command(format!(
            "{}: {}",
            out.cli,
            out.stderr.trim()
        )));
    }
    Ok(GuestActionResult::ok(
        "delete_static_route",
        format!("rotta {dest} rimossa"),
        vec![out.cli],
    ))
}

/// Set system hostname (`hostnamectl` preferred, `/etc/hostname` fallback).
pub fn set_hostname(hostname: &str) -> AgentResult<GuestActionResult> {
    let hostname = hostname.trim();
    if hostname.is_empty() || hostname.len() > 63 {
        return Err(AgentError::InvalidArgument(
            "hostname non valido (1–63 caratteri)".into(),
        ));
    }
    if !hostname
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        || hostname.starts_with('-')
        || hostname.ends_with('-')
    {
        return Err(AgentError::InvalidArgument(format!(
            "hostname '{hostname}' contiene caratteri non ammessi"
        )));
    }

    let mut commands = Vec::new();
    let ctl = run_argv_allow_failure("hostnamectl", &["set-hostname", hostname])?;
    commands.push(ctl.cli.clone());
    if !ctl.success {
        std::fs::write("/etc/hostname", format!("{hostname}\n"))?;
        commands.push(format!("printf '%s\\n' '{hostname}' > /etc/hostname"));
        let hn = run_argv("hostname", &[hostname])?;
        commands.push(hn.cli.clone());
        if !hn.success {
            return Err(AgentError::Command(hn.stderr));
        }
    }

    Ok(GuestActionResult::ok(
        "set_hostname",
        format!("hostname impostato a '{hostname}'"),
        commands,
    ))
}

pub fn set_dns_servers(servers: &[String], search: &[String]) -> AgentResult<GuestActionResult> {
    if servers.is_empty() {
        return Err(AgentError::InvalidArgument(
            "SetDnsServers richiede almeno un server".into(),
        ));
    }

    let mut validated = Vec::new();
    for s in servers {
        let ip = validate_dns_server(s)?;
        validated.push(ip.to_string());
    }
    for domain in search {
        validate_search_domain(domain)?;
    }

    let mut content = String::from("# Generated by netlab-guest-agent — do not edit by hand\n");
    for s in &validated {
        content.push_str("nameserver ");
        content.push_str(s);
        content.push('\n');
    }
    if !search.is_empty() {
        content.push_str("search ");
        content.push_str(&search.join(" "));
        content.push('\n');
    }

    std::fs::write("/etc/resolv.conf", &content)?;

    // Equivalent CLI representation (atomic write via install-like semantics).
    let cli = format!(
        "printf '%s' {} > /etc/resolv.conf",
        shell_single_quoted(&content)
    );
    // Also expose the logical ip-like operations for transparency.
    let mut commands = validated
        .iter()
        .map(|s| format!("# nameserver {s}"))
        .collect::<Vec<_>>();
    commands.push(format_cli_command("tee", &["/etc/resolv.conf"]));
    commands.push(cli);

    Ok(GuestActionResult::ok(
        "set_dns_servers",
        format!(
            "{} DNS server configurati in /etc/resolv.conf",
            validated.len()
        ),
        commands,
    ))
}

fn validate_search_domain(domain: &str) -> AgentResult<()> {
    if domain.is_empty() || domain.len() > 253 {
        return Err(AgentError::InvalidArgument(format!(
            "search domain non valido: '{domain}'"
        )));
    }
    if !domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
    {
        return Err(AgentError::InvalidArgument(format!(
            "search domain non valido: '{domain}'"
        )));
    }
    Ok(())
}

fn shell_single_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::format_cli_command;

    #[test]
    fn equivalent_cli_for_static_ipv4_matches_ip_argv() {
        let cli = format_cli_command("ip", &["addr", "add", "10.10.0.5/24", "dev", "eth0"]);
        assert_eq!(cli, "ip addr add 10.10.0.5/24 dev eth0");

        let route = format_cli_command(
            "ip",
            &[
                "route",
                "replace",
                "default",
                "via",
                "10.10.0.1",
                "dev",
                "eth0",
            ],
        );
        assert_eq!(route, "ip route replace default via 10.10.0.1 dev eth0");
    }

    #[test]
    fn cidr_validation_used_by_route_helpers() {
        assert!(CidrAddress::parse("0.0.0.0/0").is_ok());
        assert!(CidrAddress::parse("::/0").is_ok());
        assert!(CidrAddress::parse("10.0.0.0/8")
            .unwrap()
            .require_v4()
            .is_ok());
    }
}
