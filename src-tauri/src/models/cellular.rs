//! Cell Tower + Central Office mobile core profiles.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellularTech {
    Lte,
    Nr5g,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellTowerProfile {
    #[serde(default = "default_tech")]
    pub technology: CellularTech,
    /// Coverage radius on the Physical floorplan (metres).
    #[serde(default = "default_radius")]
    pub coverage_radius_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub central_office_id: Option<String>,
    #[serde(default = "default_earfcn")]
    pub earfcn: u32,
    #[serde(default)]
    pub tx_power_dbm: f64,
}

fn default_tech() -> CellularTech {
    CellularTech::Nr5g
}
fn default_radius() -> f64 {
    250.0
}
fn default_earfcn() -> u32 {
    6200
}

impl Default for CellTowerProfile {
    fn default() -> Self {
        Self {
            technology: default_tech(),
            coverage_radius_m: default_radius(),
            central_office_id: None,
            earfcn: default_earfcn(),
            tx_power_dbm: 40.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CentralOfficeProfile {
    #[serde(default = "default_pool")]
    pub ip_pool_cidr: String,
    #[serde(default)]
    pub apn_list: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wan_gateway: Option<String>,
}

fn default_pool() -> String {
    "10.64.0.0/16".into()
}

impl Default for CentralOfficeProfile {
    fn default() -> Self {
        Self {
            ip_pool_cidr: default_pool(),
            apn_list: vec!["internet".into(), "internet.4g".into(), "ims".into()],
            wan_gateway: None,
        }
    }
}
