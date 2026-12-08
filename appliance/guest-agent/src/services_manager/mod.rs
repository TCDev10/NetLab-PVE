//! Application services manager — Packet Tracer–style server roles on Alpine LXC.

mod chrony;
mod dnsmasq;
mod email;
mod ftp_tftp;
mod http_caddy;
mod mini_ca;
mod mosquitto;
mod netflow;
pub(crate) mod process;
mod radius;
mod rsyslog;
mod sip_pbx;
mod unbound;
mod webroot;
mod wireguard;

pub use crate::voip_sip::SipPbxConfig;
pub use chrony::ChronyConfig;
pub use dnsmasq::DnsmasqConfig;
pub use email::{EmailConfig, EmailFetchRequest, EmailSendRequest};
pub use ftp_tftp::{FtpConfig, FtpTransferRequest, TftpConfig, TftpTransferRequest};
pub use http_caddy::CaddyConfig;
pub use mini_ca::{CaIssueRequest, MiniCaConfig};
pub use mosquitto::{MosquittoConfig, MqttMessage, MqttPublishRequest};
pub use netflow::{NetflowCollectorConfig, NetflowExporterConfig};
pub use radius::RadiusConfig;
pub use rsyslog::RsyslogConfig;
pub use unbound::UnboundConfig;
pub use webroot::{
    delete_web_file, list_web_files, read_web_file, resolve_webroot_path, write_web_file,
    WebFileEntry,
};
pub use wireguard::{WireGuardConfig, WireGuardPeer};

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};

use self::process::{is_dry_run, service_dir, ServiceRuntime};

/// Server services exposed to the UI Services tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    Dhcp,
    Dns,
    Ca,
    Http,
    Wireguard,
    Mqtt,
    Radius,
    Ntp,
    Syslog,
    SipPbx,
    Email,
    Ftp,
    Tftp,
    Netflow,
}

impl ServiceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dhcp => "dhcp",
            Self::Dns => "dns",
            Self::Ca => "ca",
            Self::Http => "http",
            Self::Wireguard => "wireguard",
            Self::Mqtt => "mqtt",
            Self::Radius => "radius",
            Self::Ntp => "ntp",
            Self::Syslog => "syslog",
            Self::SipPbx => "sip_pbx",
            Self::Email => "email",
            Self::Ftp => "ftp",
            Self::Tftp => "tftp",
            Self::Netflow => "netflow",
        }
    }

    pub fn parse(s: &str) -> AgentResult<Self> {
        match s {
            "dhcp" | "dnsmasq" => Ok(Self::Dhcp),
            "dns" | "unbound" => Ok(Self::Dns),
            "ca" | "openssl" | "mini_ca" => Ok(Self::Ca),
            "http" | "https" | "caddy" => Ok(Self::Http),
            "wireguard" | "wg" => Ok(Self::Wireguard),
            "mqtt" | "mosquitto" => Ok(Self::Mqtt),
            "radius" | "freeradius" => Ok(Self::Radius),
            "ntp" | "chrony" => Ok(Self::Ntp),
            "syslog" | "rsyslog" => Ok(Self::Syslog),
            "sip_pbx" | "sip" | "pbx" | "asterisk" => Ok(Self::SipPbx),
            "email" | "smtp" | "pop3" => Ok(Self::Email),
            "ftp" | "vsftpd" => Ok(Self::Ftp),
            "tftp" | "tftpd" => Ok(Self::Tftp),
            "netflow" | "sflow" | "softflowd" | "ipfix" => Ok(Self::Netflow),
            other => Err(AgentError::InvalidArgument(format!(
                "servizio sconosciuto: {other}"
            ))),
        }
    }

    pub fn all() -> &'static [ServiceKind] {
        &[
            Self::Dhcp,
            Self::Dns,
            Self::Ca,
            Self::Http,
            Self::Wireguard,
            Self::Mqtt,
            Self::Radius,
            Self::Ntp,
            Self::Syslog,
            Self::SipPbx,
            Self::Email,
            Self::Ftp,
            Self::Tftp,
            Self::Netflow,
        ]
    }

    pub fn config_subdir(self) -> &'static str {
        match self {
            Self::Dhcp => "dnsmasq",
            Self::Dns => "unbound",
            Self::Ca => "ca",
            Self::Http => "caddy",
            Self::Wireguard => "wireguard",
            Self::Mqtt => "mosquitto",
            Self::Radius => "freeradius",
            Self::Ntp => "chrony",
            Self::Syslog => "rsyslog",
            Self::SipPbx => "asterisk",
            Self::Email => "email",
            Self::Ftp => "ftp",
            Self::Tftp => "tftp",
            Self::Netflow => "netflow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub service: ServiceKind,
    pub name: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub config_dir: String,
    pub listen_ports: Vec<u16>,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "service", rename_all = "snake_case")]
pub enum ServiceConfig {
    Dhcp(DnsmasqConfig),
    Dns(UnboundConfig),
    Ca(MiniCaConfig),
    Http(CaddyConfig),
    Wireguard(WireGuardConfig),
    Mqtt(MosquittoConfig),
    Radius(RadiusConfig),
    Ntp(ChronyConfig),
    Syslog(RsyslogConfig),
    SipPbx(SipPbxConfig),
    Email(EmailConfig),
    Ftp(FtpConfig),
    Tftp(TftpConfig),
    Netflow(NetflowCollectorConfig),
}

pub fn configure_service(config: ServiceConfig) -> AgentResult<GuestActionResult> {
    match config {
        ServiceConfig::Dhcp(c) => dnsmasq::configure(&c),
        ServiceConfig::Dns(c) => unbound::configure(&c),
        ServiceConfig::Ca(c) => mini_ca::configure(&c),
        ServiceConfig::Http(c) => http_caddy::configure(&c),
        ServiceConfig::Wireguard(c) => wireguard::configure(&c),
        ServiceConfig::Mqtt(c) => mosquitto::configure(&c),
        ServiceConfig::Radius(c) => radius::configure(&c),
        ServiceConfig::Ntp(c) => chrony::configure(&c),
        ServiceConfig::Syslog(c) => rsyslog::configure(&c),
        ServiceConfig::SipPbx(c) => sip_pbx::configure(&c),
        ServiceConfig::Email(c) => email::configure(&c),
        ServiceConfig::Ftp(c) => ftp_tftp::configure_ftp(&c),
        ServiceConfig::Tftp(c) => ftp_tftp::configure_tftp(&c),
        ServiceConfig::Netflow(c) => netflow::configure_collector(&c),
    }
}

pub fn start_service(kind: ServiceKind) -> AgentResult<GuestActionResult> {
    match kind {
        ServiceKind::Dhcp => dnsmasq::start(),
        ServiceKind::Dns => unbound::start(),
        ServiceKind::Ca => mini_ca::start(),
        ServiceKind::Http => http_caddy::start(),
        ServiceKind::Wireguard => wireguard::start(),
        ServiceKind::Mqtt => mosquitto::start(),
        ServiceKind::Radius => radius::start(),
        ServiceKind::Ntp => chrony::start(),
        ServiceKind::Syslog => rsyslog::start(),
        ServiceKind::SipPbx => sip_pbx::start(),
        ServiceKind::Email => email::start(),
        ServiceKind::Ftp => ftp_tftp::start_ftp(),
        ServiceKind::Tftp => ftp_tftp::start_tftp(),
        ServiceKind::Netflow => netflow::start_collector(),
    }
}

pub fn stop_service(kind: ServiceKind) -> AgentResult<GuestActionResult> {
    match kind {
        ServiceKind::Dhcp => dnsmasq::stop(),
        ServiceKind::Dns => unbound::stop(),
        ServiceKind::Ca => mini_ca::stop(),
        ServiceKind::Http => http_caddy::stop(),
        ServiceKind::Wireguard => wireguard::stop(),
        ServiceKind::Mqtt => mosquitto::stop(),
        ServiceKind::Radius => radius::stop(),
        ServiceKind::Ntp => chrony::stop(),
        ServiceKind::Syslog => rsyslog::stop(),
        ServiceKind::SipPbx => sip_pbx::stop(),
        ServiceKind::Email => email::stop(),
        ServiceKind::Ftp => ftp_tftp::stop_ftp(),
        ServiceKind::Tftp => ftp_tftp::stop_tftp(),
        ServiceKind::Netflow => netflow::stop_collector(),
    }
}

pub fn get_status(kind: ServiceKind) -> AgentResult<ServiceStatus> {
    let runtime = ServiceRuntime::for_kind(kind);
    let (running, pid) = runtime.alive()?;
    let listen_ports = runtime.expected_ports();
    let details = if running {
        format!("demone attivo (pid={})", pid.unwrap_or(0))
    } else if service_dir(kind).join("configured").exists() || is_dry_run() {
        "configurato, non in esecuzione".into()
    } else {
        "non configurato".into()
    };
    Ok(ServiceStatus {
        service: kind,
        name: kind.as_str().into(),
        running,
        pid,
        config_dir: service_dir(kind).display().to_string(),
        listen_ports,
        details,
    })
}

pub fn list_statuses() -> AgentResult<Vec<ServiceStatus>> {
    ServiceKind::all().iter().copied().map(get_status).collect()
}

pub fn issue_certificate(req: &CaIssueRequest) -> AgentResult<GuestActionResult> {
    mini_ca::issue(req)
}

pub fn mqtt_publish(req: &MqttPublishRequest) -> AgentResult<GuestActionResult> {
    mosquitto::publish(req)
}

pub fn mqtt_recent_messages(limit: usize) -> AgentResult<Vec<mosquitto::MqttMessage>> {
    mosquitto::recent_messages(limit)
}

pub fn syslog_tail(lines: usize) -> AgentResult<String> {
    rsyslog::tail(lines)
}

pub fn export_wg_client(peer_name: &str) -> AgentResult<String> {
    wireguard::export_client_config(peer_name)
}

pub use email::{email_fetch, email_send};
pub use ftp_tftp::{
    copy_running_config_tftp, ftp_get, ftp_list, ftp_put, list_tftp_files, tftp_transfer,
};
pub use netflow::{collector_stats, configure_exporter};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_manager::process::set_dry_run;

    #[test]
    fn service_kind_aliases() {
        assert_eq!(ServiceKind::parse("dnsmasq").unwrap(), ServiceKind::Dhcp);
        assert_eq!(ServiceKind::parse("caddy").unwrap(), ServiceKind::Http);
        assert_eq!(ServiceKind::parse("smtp").unwrap(), ServiceKind::Email);
        assert_eq!(
            ServiceKind::parse("softflowd").unwrap(),
            ServiceKind::Netflow
        );
        assert!(ServiceKind::parse("foo").is_err());
    }

    #[test]
    fn fourteen_services_enumerated() {
        assert_eq!(ServiceKind::all().len(), 14);
    }

    #[test]
    fn dry_run_status_ok() {
        set_dry_run(true);
        let st = get_status(ServiceKind::Dhcp).unwrap();
        assert_eq!(st.name, "dhcp");
        set_dry_run(false);
    }
}
