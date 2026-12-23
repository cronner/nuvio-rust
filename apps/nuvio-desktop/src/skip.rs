use serde::{Deserialize, Serialize};

pub const DEFAULT_INTRODB_URL: &str = "https://api.introdb.app";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipChapter {
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub title: String,
}
