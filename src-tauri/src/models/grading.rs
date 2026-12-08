use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Category of automated assessment rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradingRuleType {
    Connectivity,
    Configuration,
    Protocol,
    Custom,
}

/// Rule used to score a lab topology against expected outcomes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradingRule {
    pub id: String,
    pub name: String,
    pub description: String,
    pub rule_type: GradingRuleType,
    pub points: i32,
    #[serde(default)]
    pub criteria: Value,
}
