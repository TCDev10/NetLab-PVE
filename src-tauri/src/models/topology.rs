use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::grading::GradingRule;
use super::link::Link;
use super::node::Node;

/// Free-form metadata stored alongside a topology document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TopologyMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Root document for a NetLab project file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Topology {
    pub id: String,
    pub name: String,
    /// Schema version of the topology document format.
    pub version: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub grading_rules: Vec<GradingRule>,
    #[serde(default)]
    pub metadata: TopologyMetadata,
}

impl Topology {
    pub const SCHEMA_VERSION: &'static str = "1.0.0";

    /// Create an empty topology ready for canvas editing.
    pub fn empty(name: impl Into<String>) -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            version: Self::SCHEMA_VERSION.to_string(),
            created_at: now.clone(),
            updated_at: now,
            nodes: Vec::new(),
            links: Vec::new(),
            grading_rules: Vec::new(),
            metadata: TopologyMetadata::default(),
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = Utc::now().to_rfc3339();
    }
}
