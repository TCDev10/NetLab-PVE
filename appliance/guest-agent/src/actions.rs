use serde::{Deserialize, Serialize};

use crate::error::AgentResult;
use crate::firewall_nft::{apply_host_firewall_rules, FirewallRule};
use crate::netlink_ip::{
    add_static_route, configure_ipv4_dhcp, configure_ipv4_static, configure_ipv6_slaac,
    configure_ipv6_static, delete_static_route, run_diagnostic_command, set_dns_servers,
    set_interface_state, DiagnosticKind, StaticRouteSpec,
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

pub fn dispatch_action(action: GuestAction) -> AgentResult<GuestActionResult> {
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
        GuestAction::ApplyHostFirewallRules { rules, flush_first } => {
            apply_host_firewall_rules(&rules, flush_first)
        }
        GuestAction::RunDiagnosticCommand {
            command,
            target,
            count,
        } => run_diagnostic_command(command, &target, count),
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
    }
}
