//! FTTH OLT/ONT profiles (GPON / XGS-PON) applied via tc netem bandwidth.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FtthPonStandard {
    /// GPON 2.5 / 1.25 Gbps
    Gpon,
    /// XGS-PON 10 / 10 Gbps
    XgsPon,
}

impl FtthPonStandard {
    pub fn downstream_mbps(self) -> u32 {
        match self {
            Self::Gpon => 2500,
            Self::XgsPon => 10_000,
        }
    }

    pub fn upstream_mbps(self) -> u32 {
        match self {
            Self::Gpon => 1250,
            Self::XgsPon => 10_000,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gpon => "GPON 2.5/1.25G",
            Self::XgsPon => "XGS-PON 10/10G",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FtthProfile {
    pub standard: FtthPonStandard,
    /// OLT serial / ONT serial number for auth.
    #[serde(default)]
    pub serial_number: String,
    #[serde(default)]
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_peer_id: Option<String>,
}

impl Default for FtthProfile {
    fn default() -> Self {
        Self {
            standard: FtthPonStandard::Gpon,
            serial_number: String::new(),
            authenticated: false,
            paired_peer_id: None,
        }
    }
}
