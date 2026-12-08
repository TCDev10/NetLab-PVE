use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::desktop_cmd::{
    run_desktop_command, run_guest_script, DesktopCommandRequest, RunScriptRequest,
};
use crate::error::AgentResult;
use crate::exec::format_cli_command;
use crate::firewall_nft::{apply_host_firewall_rules, FirewallRule};
use crate::frr_vtysh::{
    apply_bfd, apply_bgp, apply_nat_rules, apply_ospf, apply_ospf6, apply_rip, apply_static_routes,
    apply_vxlan_evpn, erase_startup_config, export_configs, write_memory, BfdPeer, BgpConfig,
    FrrStaticRoute, NatRule, Ospf6Config, OspfConfig, RipConfig, VxlanEvpnConfig,
};
use crate::http_fetch::{http_fetch, HttpFetchRequest};
use crate::l2_switching::{
    configure_etherchannel, configure_port_security, configure_stp, ensure_lldpd_running,
    err_disabled_recovery, ConfigureStpRequest, EtherChannelGroup, PortSecurityConfig,
};
use crate::netlink_ip::{
    add_static_route, configure_ipv4_dhcp, configure_ipv4_static, configure_ipv6_slaac,
    configure_ipv6_static, delete_static_route, run_diagnostic_command, set_dns_servers,
    set_hostname, set_interface_state, DiagnosticKind, StaticRouteSpec,
};
use crate::perimeter_firewall::{
    assign_zones, configure_ipsec_tunnels, configure_suricata, set_nat_rules, set_zone_rules,
    IpsecTunnelConfig, PerimeterNatRule, SuricataConfig, ZoneInterfaceAssignment, ZonePolicyRule,
};
use crate::services_manager::{
    collector_stats, configure_exporter, configure_service, copy_running_config_tftp,
    delete_web_file, email_fetch, email_send, export_wg_client, ftp_get, ftp_list, ftp_put,
    get_status, issue_certificate, list_statuses, list_tftp_files, list_web_files, mqtt_publish,
    mqtt_recent_messages, read_web_file, start_service, stop_service, syslog_tail, tftp_transfer,
    write_web_file, CaIssueRequest, EmailFetchRequest, EmailSendRequest, FtpTransferRequest,
    MqttPublishRequest, NetflowExporterConfig, ServiceConfig, ServiceKind, TftpTransferRequest,
};
use crate::snmp_agent::{configure_snmp_agent, snmp_query, SnmpAgentConfig, SnmpQueryRequest};
use crate::state::ActionContext;
use crate::switch_vlan::{
    configure_router_on_a_stick, configure_svi, configure_switchport, ensure_vlan_aware_bridge,
    SviConfig, SwitchportConfig,
};
use crate::wifi_80211::{
    configure_access_point, connect_wireless, disconnect_wireless, generate_hostapd_bundle,
    generate_wpa_supplicant_conf, scan_wireless_networks, AccessPointConfig,
    WirelessConnectRequest,
};

/// Actions applied by the Host Agent / orchestrator to a guest node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuestAction {
    SetInterfaceState {
        interface: String,
        up: bool,
    },
    ConfigureIpv4Static {
        interface: String,
        address_cidr: String,
        #[serde(default)]
        gateway: Option<String>,
    },
    ConfigureIpv4Dhcp {
        interface: String,
    },
    ConfigureIpv6Static {
        interface: String,
        address_cidr: String,
        #[serde(default)]
        gateway: Option<String>,
    },
    ConfigureIpv6Slaac {
        interface: String,
    },
    AddStaticRoute {
        destination_cidr: String,
        #[serde(default)]
        gateway: Option<String>,
        #[serde(default)]
        device: Option<String>,
        #[serde(default)]
        metric: Option<u32>,
    },
    DeleteStaticRoute {
        destination_cidr: String,
        #[serde(default)]
        gateway: Option<String>,
        #[serde(default)]
        device: Option<String>,
    },
    SetDnsServers {
        servers: Vec<String>,
        #[serde(default)]
        search: Vec<String>,
    },
    SetHostname {
        hostname: String,
    },
    ApplyHostFirewallRules {
        rules: Vec<FirewallRule>,
        #[serde(default)]
        flush_first: bool,
    },
    RunDiagnosticCommand {
        command: DiagnosticKind,
        target: String,
        #[serde(default)]
        count: Option<u32>,
    },
    // --- L2 switching ---
    EnsureVlanBridge {
        bridge: String,
    },
    ConfigureSwitchport {
        #[serde(flatten)]
        config: SwitchportConfig,
    },
    ConfigureSvi {
        #[serde(flatten)]
        config: SviConfig,
    },
    ConfigureRouterOnAStick {
        parent: String,
        vlan_id: u16,
        address_cidr: String,
    },
    /// STP / RSTP on Linux bridge (`stp_state` + priority).
    ConfigureStp {
        #[serde(flatten)]
        config: ConfigureStpRequest,
    },
    /// EtherChannel / Port-Channel (LACP 802.3ad or static balance-rr).
    ConfigureEtherchannel {
        #[serde(flatten)]
        group: EtherChannelGroup,
    },
    /// Port Security (max MAC, sticky, violation action).
    ConfigurePortSecurity {
        #[serde(flatten)]
        config: PortSecurityConfig,
    },
    /// Clear err-disabled and bring the interface back up.
    ErrDisabledRecovery {
        interface: String,
    },
    /// Ensure `lldpd` is running with CDP (`-c`).
    EnsureLldpd {},
    // --- Perimeter firewall appliance ---
    AssignFirewallZones {
        zones: Vec<ZoneInterfaceAssignment>,
    },
    ApplyPerimeterFirewallRules {
        rules: Vec<ZonePolicyRule>,
    },
    ApplyPerimeterNatRules {
        #[serde(alias = "natRules")]
        nat_rules: Vec<PerimeterNatRule>,
    },
    ConfigureIpsecIkev2 {
        tunnels: Vec<IpsecTunnelConfig>,
    },
    ConfigureSuricata {
        #[serde(flatten)]
        config: SuricataConfig,
    },
    // --- NAT/PAT ---
    ApplyNatRules {
        rules: Vec<NatRule>,
    },
    // --- FRRouting ---
    FrrStaticRoutes {
        routes: Vec<FrrStaticRoute>,
    },
    FrrRip {
        #[serde(flatten)]
        config: RipConfig,
    },
    FrrOspf {
        #[serde(flatten)]
        config: OspfConfig,
    },
    FrrOspf6 {
        #[serde(flatten)]
        config: Ospf6Config,
    },
    FrrBgp {
        #[serde(flatten)]
        config: BgpConfig,
    },
    FrrBfd {
        peers: Vec<BfdPeer>,
    },
    FrrVxlanEvpn {
        #[serde(flatten)]
        config: VxlanEvpnConfig,
    },
    FrrWriteMemory {},
    FrrExportConfigs {},
    FrrEraseConfig {},
    // --- Wi-Fi 6E/7 ---
    ConfigureAccessPoint {
        #[serde(flatten)]
        config: AccessPointConfig,
    },
    ScanWirelessNetworks {
        interface: String,
    },
    ConnectWireless {
        #[serde(flatten)]
        request: WirelessConnectRequest,
    },
    DisconnectWireless {
        interface: String,
    },
    // --- VoIP softphone / IP Phone ---
    SoftphoneRegister {
        #[serde(flatten)]
        config: crate::voip_sip::SoftphoneConfig,
    },
    SoftphoneDial {
        #[serde(flatten)]
        request: crate::voip_sip::SoftphoneDialRequest,
    },
    SoftphoneAnswer {
        #[serde(flatten)]
        request: crate::voip_sip::SoftphoneAnswerRequest,
    },
    SoftphoneHangup {
        extension: String,
    },
    ConfigureIpPhoneVoiceVlan {
        #[serde(alias = "voiceVlan")]
        voice_vlan: u16,
        #[serde(default = "default_data_vlan", alias = "dataVlan")]
        data_vlan: u16,
    },
    // --- Cellular 4G/5G ---
    CellularAttach {
        #[serde(flatten)]
        request: crate::cellular_modem::CellularAttachRequest,
    },
    CellularDetach {
        #[serde(default = "default_wwan")]
        interface: String,
    },
    // --- Application services (Packet Tracer Services tab) ---
    ConfigureService {
        #[serde(flatten)]
        config: ServiceConfig,
    },
    StartService {
        service: ServiceKind,
    },
    StopService {
        service: ServiceKind,
    },
    GetServiceStatus {
        service: ServiceKind,
    },
    ListServices {},
    IssueCertificate {
        #[serde(flatten)]
        request: CaIssueRequest,
    },
    MqttPublish {
        #[serde(flatten)]
        request: MqttPublishRequest,
    },
    MqttRecentMessages {
        #[serde(default = "default_mqtt_limit")]
        limit: usize,
    },
    StartMqttWorker {
        #[serde(flatten)]
        request: crate::mqtt_worker::MqttSubscribeRequest,
    },
    StopMqttWorker {},
    IotTelemetry {
        #[serde(default = "default_mqtt_limit")]
        limit: usize,
    },
    FrrEvpnWizard {
        #[serde(flatten)]
        config: crate::frr_vtysh::EvpnWizardConfig,
    },
    SyslogTail {
        #[serde(default = "default_syslog_lines")]
        lines: usize,
    },
    ExportWireguardClient {
        peer_name: String,
    },
    /// Fetch URL from inside the guest network namespace (Web Browser).
    HttpFetch {
        #[serde(flatten)]
        request: HttpFetchRequest,
    },
    /// Allowlisted diagnostic / desktop CLI helpers.
    RunDesktopCommand {
        #[serde(flatten)]
        request: DesktopCommandRequest,
    },
    /// Run a short Python/JS script in the guest (Programming IDE).
    RunGuestScript {
        #[serde(flatten)]
        request: RunScriptRequest,
    },
    /// HTTP webroot file manager (`/var/www/html`).
    ListWebFiles {
        #[serde(default)]
        path: String,
    },
    ReadWebFile {
        path: String,
    },
    WriteWebFile {
        path: String,
        content: String,
    },
    DeleteWebFile {
        path: String,
    },
    // --- Email client ---
    EmailSend {
        #[serde(flatten)]
        request: EmailSendRequest,
    },
    EmailFetch {
        #[serde(flatten)]
        request: EmailFetchRequest,
    },
    // --- FTP / TFTP ---
    FtpList {
        #[serde(flatten)]
        request: FtpTransferRequest,
    },
    FtpGet {
        #[serde(flatten)]
        request: FtpTransferRequest,
    },
    FtpPut {
        #[serde(flatten)]
        request: FtpTransferRequest,
    },
    TftpTransfer {
        #[serde(flatten)]
        request: TftpTransferRequest,
    },
    TftpList {},
    CopyRunningConfigTftp {
        host: String,
        #[serde(default = "default_tftp_file")]
        filename: String,
        #[serde(default)]
        running_config: String,
    },
    // --- SNMP ---
    ConfigureSnmpAgent {
        #[serde(flatten)]
        config: SnmpAgentConfig,
    },
    SnmpQuery {
        #[serde(flatten)]
        request: SnmpQueryRequest,
    },
    MibTree {},
    // --- NetFlow exporter (routers) ---
    ConfigureNetflowExporter {
        #[serde(flatten)]
        config: NetflowExporterConfig,
    },
    NetflowStats {},
}

fn default_tftp_file() -> String {
    "running-config".into()
}

fn default_mqtt_limit() -> usize {
    50
}

fn default_data_vlan() -> u16 {
    10
}

fn default_wwan() -> String {
    "wwan0".into()
}
fn default_syslog_lines() -> usize {
    500
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestActionResult {
    pub success: bool,
    pub action: String,
    pub message: String,
    pub equivalent_cli_commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
}

impl GuestActionResult {
    pub fn ok(
        action: impl Into<String>,
        message: impl Into<String>,
        commands: Vec<String>,
    ) -> Self {
        Self {
            success: true,
            action: action.into(),
            message: message.into(),
            equivalent_cli_commands: commands,
            stdout: None,
            stderr: None,
        }
    }

    pub fn with_output(mut self, stdout: String, stderr: String) -> Self {
        if !stdout.is_empty() {
            self.stdout = Some(stdout);
        }
        if !stderr.is_empty() {
            self.stderr = Some(stderr);
        }
        self
    }
}

pub fn dispatch_action(action: GuestAction, ctx: &ActionContext) -> AgentResult<GuestActionResult> {
    match action {
        GuestAction::SetInterfaceState { interface, up } => set_interface_state(&interface, up),
        GuestAction::ConfigureIpv4Static {
            interface,
            address_cidr,
            gateway,
        } => configure_ipv4_static(&interface, &address_cidr, gateway.as_deref()),
        GuestAction::ConfigureIpv4Dhcp { interface } => configure_ipv4_dhcp(&interface),
        GuestAction::ConfigureIpv6Static {
            interface,
            address_cidr,
            gateway,
        } => configure_ipv6_static(&interface, &address_cidr, gateway.as_deref()),
        GuestAction::ConfigureIpv6Slaac { interface } => configure_ipv6_slaac(&interface),
        GuestAction::AddStaticRoute {
            destination_cidr,
            gateway,
            device,
            metric,
        } => add_static_route(&StaticRouteSpec {
            destination_cidr,
            gateway,
            device,
            metric,
        }),
        GuestAction::DeleteStaticRoute {
            destination_cidr,
            gateway,
            device,
        } => delete_static_route(&StaticRouteSpec {
            destination_cidr,
            gateway,
            device,
            metric: None,
        }),
        GuestAction::SetDnsServers { servers, search } => set_dns_servers(&servers, &search),
        GuestAction::SetHostname { hostname } => set_hostname(&hostname),
        GuestAction::ApplyHostFirewallRules { rules, flush_first } => {
            apply_host_firewall_rules(&rules, flush_first)
        }
        GuestAction::RunDiagnosticCommand {
            command,
            target,
            count,
        } => run_diagnostic_command(command, &target, count),
        GuestAction::EnsureVlanBridge { bridge } => ensure_vlan_aware_bridge(&bridge),
        GuestAction::ConfigureSwitchport { config } => configure_switchport(&config),
        GuestAction::ConfigureSvi { config } => configure_svi(&config),
        GuestAction::ConfigureRouterOnAStick {
            parent,
            vlan_id,
            address_cidr,
        } => configure_router_on_a_stick(&parent, vlan_id, &address_cidr),
        GuestAction::ConfigureStp { config } => configure_stp(&config),
        GuestAction::ConfigureEtherchannel { group } => configure_etherchannel(&group),
        GuestAction::ConfigurePortSecurity { config } => configure_port_security(&config),
        GuestAction::ErrDisabledRecovery { interface } => err_disabled_recovery(&interface),
        GuestAction::EnsureLldpd {} => ensure_lldpd_running(),
        GuestAction::AssignFirewallZones { zones } => assign_zones(zones),
        GuestAction::ApplyPerimeterFirewallRules { rules } => set_zone_rules(rules),
        GuestAction::ApplyPerimeterNatRules { nat_rules } => set_nat_rules(nat_rules),
        GuestAction::ConfigureIpsecIkev2 { tunnels } => configure_ipsec_tunnels(tunnels),
        GuestAction::ConfigureSuricata { config } => configure_suricata(config),
        GuestAction::ApplyNatRules { rules } => apply_nat_rules(&rules),
        GuestAction::FrrStaticRoutes { routes } => apply_static_routes(&routes),
        GuestAction::FrrRip { config } => apply_rip(&config),
        GuestAction::FrrOspf { config } => apply_ospf(&config),
        GuestAction::FrrOspf6 { config } => apply_ospf6(&config),
        GuestAction::FrrBgp { config } => apply_bgp(&config),
        GuestAction::FrrBfd { peers } => apply_bfd(&peers),
        GuestAction::FrrVxlanEvpn { config } => apply_vxlan_evpn(&config),
        GuestAction::FrrWriteMemory {} => write_memory(),
        GuestAction::FrrExportConfigs {} => export_configs(),
        GuestAction::FrrEraseConfig {} => erase_startup_config(),
        GuestAction::ConfigureAccessPoint { config } => {
            let bundle = generate_hostapd_bundle(&config)?;
            let result = configure_access_point(Arc::clone(&ctx.host), &config, &ctx.runtime_dir)?;
            let hostapd_path = result.hostapd_path.clone();
            Ok(GuestActionResult {
                success: !result.radio_pending || result.applied || !result.hostapd_path.is_empty(),
                action: "configure_access_point".into(),
                message: result.message,
                equivalent_cli_commands: vec![
                    format_cli_command("hostapd", &["-B", &hostapd_path]),
                    format!(
                        "# hostapd.conf includes ieee80211be={} mld_ap={}",
                        if bundle.hostapd_conf.contains("ieee80211be=1") {
                            "1"
                        } else {
                            "0"
                        },
                        if bundle.hostapd_conf.contains("mld_ap=1") {
                            "1"
                        } else {
                            "0"
                        }
                    ),
                ],
                stdout: Some(bundle.hostapd_conf),
                stderr: None,
            })
        }
        GuestAction::ScanWirelessNetworks { interface } => {
            let nets = scan_wireless_networks(Arc::clone(&ctx.host), &interface)?;
            let json = serde_json::to_string_pretty(&nets).unwrap_or_else(|_| "[]".into());
            Ok(GuestActionResult::ok(
                "scan_wireless_networks",
                format!("{} reti rilevate su {interface}", nets.len()),
                vec![
                    format_cli_command("iw", &["dev", &interface, "scan", "trigger"]),
                    format_cli_command("iw", &["dev", &interface, "scan", "dump"]),
                ],
            )
            .with_output(json, String::new()))
        }
        GuestAction::ConnectWireless { request } => {
            let conf = generate_wpa_supplicant_conf(&request)?;
            let result = connect_wireless(Arc::clone(&ctx.host), &request, &ctx.runtime_dir)?;
            Ok(GuestActionResult {
                success: result.connected || result.radio_pending,
                action: "connect_wireless".into(),
                message: result.message,
                equivalent_cli_commands: vec![format_cli_command(
                    "wpa_supplicant",
                    &["-B", "-i", &request.interface, "-c", &result.wpa_conf_path],
                )],
                stdout: Some(conf),
                stderr: None,
            })
        }
        GuestAction::DisconnectWireless { interface } => {
            disconnect_wireless(Arc::clone(&ctx.host), &interface)?;
            Ok(GuestActionResult::ok(
                "disconnect_wireless",
                format!("disassociato {interface}"),
                vec![
                    format_cli_command("wpa_cli", &["-i", &interface, "disconnect"]),
                    format_cli_command("iw", &["dev", &interface, "disconnect"]),
                ],
            ))
        }
        GuestAction::SoftphoneRegister { config } => crate::voip_sip::softphone_register(config),
        GuestAction::SoftphoneDial { request } => crate::voip_sip::softphone_dial(request),
        GuestAction::SoftphoneAnswer { request } => crate::voip_sip::softphone_answer(request),
        GuestAction::SoftphoneHangup { extension } => crate::voip_sip::softphone_hangup(&extension),
        GuestAction::ConfigureIpPhoneVoiceVlan {
            voice_vlan,
            data_vlan,
        } => crate::voip_sip::configure_ip_phone_voice_vlan(voice_vlan, data_vlan),
        GuestAction::CellularAttach { request } => crate::cellular_modem::attach_cellular(request),
        GuestAction::CellularDetach { interface } => {
            crate::cellular_modem::detach_cellular(&interface)
        }
        GuestAction::ConfigureService { config } => configure_service(config),
        GuestAction::StartService { service } => start_service(service),
        GuestAction::StopService { service } => stop_service(service),
        GuestAction::GetServiceStatus { service } => {
            let st = get_status(service)?;
            let json = serde_json::to_string_pretty(&st).unwrap_or_default();
            Ok(
                GuestActionResult::ok("get_service_status", st.details.clone(), vec![])
                    .with_output(json, String::new()),
            )
        }
        GuestAction::ListServices {} => {
            let list = list_statuses()?;
            let json = serde_json::to_string_pretty(&list).unwrap_or_default();
            Ok(
                GuestActionResult::ok("list_services", format!("{} servizi", list.len()), vec![])
                    .with_output(json, String::new()),
            )
        }
        GuestAction::IssueCertificate { request } => issue_certificate(&request),
        GuestAction::MqttPublish { request } => mqtt_publish(&request),
        GuestAction::MqttRecentMessages { limit } => {
            let msgs = mqtt_recent_messages(limit)?;
            let json = serde_json::to_string_pretty(&msgs).unwrap_or_default();
            Ok(GuestActionResult::ok(
                "mqtt_recent_messages",
                format!("{} messaggi", msgs.len()),
                vec![],
            )
            .with_output(json, String::new()))
        }
        GuestAction::StartMqttWorker { request } => crate::mqtt_worker::start_mqtt_worker(&request),
        GuestAction::StopMqttWorker {} => crate::mqtt_worker::stop_mqtt_worker(),
        GuestAction::IotTelemetry { limit } => {
            let msgs = crate::mqtt_worker::recent_telemetry(limit)?;
            let json = serde_json::to_string_pretty(&msgs).unwrap_or_default();
            Ok(GuestActionResult::ok(
                "iot_telemetry",
                format!("{} eventi IoT", msgs.len()),
                vec![],
            )
            .with_output(json, String::new()))
        }
        GuestAction::FrrEvpnWizard { config } => crate::frr_vtysh::apply_evpn_wizard(&config),
        GuestAction::SyslogTail { lines } => {
            let text = syslog_tail(lines)?;
            Ok(GuestActionResult::ok(
                "syslog_tail",
                format!("ultime {} righe", lines.min(500)),
                vec![],
            )
            .with_output(text, String::new()))
        }
        GuestAction::HttpFetch { request } => {
            let (result, _resp) = http_fetch(&request)?;
            Ok(result)
        }
        GuestAction::RunDesktopCommand { request } => run_desktop_command(&request),
        GuestAction::RunGuestScript { request } => run_guest_script(&request),
        GuestAction::ExportWireguardClient { peer_name } => {
            let conf = export_wg_client(&peer_name)?;
            Ok(GuestActionResult::ok(
                "export_wireguard_client",
                format!("config client per {peer_name}"),
                vec![],
            )
            .with_output(conf, String::new()))
        }
        GuestAction::ListWebFiles { path } => {
            let entries = list_web_files(&path)?;
            let json = serde_json::to_string_pretty(&entries).unwrap_or_default();
            Ok(
                GuestActionResult::ok("list_web_files", format!("{} voci", entries.len()), vec![])
                    .with_output(json, String::new()),
            )
        }
        GuestAction::ReadWebFile { path } => {
            let content = read_web_file(&path)?;
            Ok(
                GuestActionResult::ok("read_web_file", format!("letto {path}"), vec![])
                    .with_output(content, String::new()),
            )
        }
        GuestAction::WriteWebFile { path, content } => {
            write_web_file(&path, &content)?;
            Ok(GuestActionResult::ok(
                "write_web_file",
                format!("scritto {path}"),
                vec![format!("# write webroot/{path}")],
            ))
        }
        GuestAction::DeleteWebFile { path } => {
            delete_web_file(&path)?;
            Ok(GuestActionResult::ok(
                "delete_web_file",
                format!("eliminato {path}"),
                vec![format!("# delete webroot/{path}")],
            ))
        }
        GuestAction::EmailSend { request } => email_send(&request),
        GuestAction::EmailFetch { request } => email_fetch(&request),
        GuestAction::FtpList { request } => ftp_list(&request),
        GuestAction::FtpGet { request } => ftp_get(&request),
        GuestAction::FtpPut { request } => ftp_put(&request),
        GuestAction::TftpTransfer { request } => tftp_transfer(&request),
        GuestAction::TftpList {} => list_tftp_files(),
        GuestAction::CopyRunningConfigTftp {
            host,
            filename,
            running_config,
        } => {
            let conf = if running_config.is_empty() {
                "! NetLab running-config export\n".into()
            } else {
                running_config
            };
            copy_running_config_tftp(&host, &filename, &conf)
        }
        GuestAction::ConfigureSnmpAgent { config } => configure_snmp_agent(&config),
        GuestAction::SnmpQuery { request } => snmp_query(&request),
        GuestAction::MibTree {} => Ok(GuestActionResult::ok("mib_tree", "MIB-2 tree", vec![])
            .with_output(crate::snmp_agent::mib_tree_json(), String::new())),
        GuestAction::ConfigureNetflowExporter { config } => configure_exporter(&config),
        GuestAction::NetflowStats {} => collector_stats(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_names_are_stable_snake_case() {
        let json = serde_json::to_string(&GuestAction::ConfigureIpv4Dhcp {
            interface: "eth0".into(),
        })
        .unwrap();
        assert!(json.contains("\"type\":\"configure_ipv4_dhcp\""));
        let ospf = serde_json::to_string(&GuestAction::FrrOspf {
            config: OspfConfig {
                router_id: None,
                networks: vec![],
                passive_interfaces: vec![],
            },
        })
        .unwrap();
        assert!(ospf.contains("\"type\":\"frr_ospf\""));
    }
}
