//! Weighted activity grading rules verified against live guest state.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActivityRuleKind {
    #[serde(rename_all = "camelCase")]
    InterfaceIpCheck {
        node_id: String,
        interface: String,
        /// Expected IPv4 CIDR (e.g. 192.168.10.1/24) or bare IP.
        expected_cidr: String,
    },
    #[serde(rename_all = "camelCase")]
    RoutePresentCheck {
        node_id: String,
        /// Destination prefix to find (e.g. 10.0.0.0/8 or default).
        destination: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    VlanActiveCheck { node_id: String, vlan_id: u16 },
    #[serde(rename_all = "camelCase")]
    WifiSsidSecurityCheck {
        node_id: String,
        ssid: String,
        #[serde(default)]
        require_band6: bool,
        #[serde(default)]
        require_mlo: bool,
        #[serde(default)]
        require_wpa3: bool,
    },
    #[serde(rename_all = "camelCase")]
    ServiceRunningCheck {
        node_id: String,
        /// dhcp | dns | http | mqtt | wireguard | …
        service: String,
    },
    #[serde(rename_all = "camelCase")]
    ConnectivityCheck {
        src_node_id: String,
        /// Destination IP / hostname reachable from src.
        target: String,
        #[serde(default = "default_ping")]
        method: ConnectivityMethod,
    },
}

fn default_ping() -> ConnectivityMethod {
    ConnectivityMethod::Ping
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectivityMethod {
    Ping,
    Curl,
}

impl std::fmt::Display for ConnectivityMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ping => write!(f, "ping"),
            Self::Curl => write!(f, "curl"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub points: u32,
    #[serde(flatten)]
    pub kind: ActivityRuleKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleEvaluation {
    pub rule_id: String,
    pub name: String,
    pub points: u32,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationReport {
    pub total_points: u32,
    pub earned_points: u32,
    /// 0.0 – 100.0
    pub percent: f64,
    pub results: Vec<RuleEvaluation>,
}

impl EvaluationReport {
    pub fn from_results(results: Vec<RuleEvaluation>) -> Self {
        let total_points: u32 = results.iter().map(|r| r.points).sum();
        let earned_points: u32 = results.iter().filter(|r| r.passed).map(|r| r.points).sum();
        let percent = if total_points == 0 {
            0.0
        } else {
            (earned_points as f64 / total_points as f64) * 100.0
        };
        Self {
            total_points,
            earned_points,
            percent,
            results,
        }
    }
}
