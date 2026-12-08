use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Well-known guest service categories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    Dhcp,
    Dns,
    Http,
    Https,
    Ssh,
    Ftp,
    Custom,
}

/// Service definition provisioned inside a guest node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfig {
    pub id: String,
    pub name: String,
    pub service_type: ServiceType,
    pub enabled: bool,
    #[serde(default)]
    pub config: Value,
}
