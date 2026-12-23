use nuvio_core::plugins::{
    CancelToken, PluginCallArgs, PluginExecOptions, PluginRuntime, PluginStreamResult,
};
use nuvio_core::storage::KvStore;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginScraperItem {
    pub id: String,
    pub repository_url: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub filename: String,
    pub supported_types: Vec<String>,
    pub enabled: bool,
    #[serde(default)]
    pub has_settings: bool,
    pub code: String,
}

fn has_on_settings_hint(code: &str) -> bool {
    code.contains("function onSettings")
        || code.contains(".onSettings")
        || code.contains("onSettings =")
        || code.contains("onSettings=")
        || code.contains("onSettings:")
}

pub fn load_scraper_settings(kv: &KvStore, scraper_id: &str) -> String {
    kv.namespace("plugins")
        .get_string(&format!("settings:{scraper_id}"))
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "{}".to_string())
}

impl PluginScraperItem {
    pub fn supports_type(&self, media_type: &str) -> bool {
        let norm = if media_type == "series" { "tv" } else { media_type };
        self.supported_types.iter().any(|t| {
            let tn = if t == "series" { "tv" } else { t.as_str() };
            tn.eq_ignore_ascii_case(norm)
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginsState {
    pub plugins_enabled: bool,
    pub scrapers: Vec<PluginScraperItem>,
}

impl Default for PluginsState {
    fn default() -> Self {
        Self {
            plugins_enabled: true,
            scrapers: Vec::new(),
        }
    }
}

pub fn load_plugins_state(kv: &KvStore) -> PluginsState {
    let mut state: PluginsState = kv
        .namespace("plugins")
        .get_string("state_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    for s in &mut state.scrapers {
        if !s.has_settings && has_on_settings_hint(&s.code) {
            s.has_settings = true;
        }
    }
    state
}

pub async fn run_scraper_for_stream_cancellable(
    scraper: &PluginScraperItem,
    mut args: PluginCallArgs,
    tmdb_api_key: &str,
    settings_json: &str,
    cancel: Option<Arc<CancelToken>>,
) -> Result<Vec<PluginStreamResult>, String> {
    if args.media_type == "series" {
        args.media_type = "tv".to_string();
    }
    PluginRuntime::execute_plugin_with_options(
        scraper.code.clone(),
        scraper.id.clone(),
        settings_json.to_string(),
        tmdb_api_key.to_string(),
        args,
        PluginExecOptions {
            cancel,
            ..PluginExecOptions::default()
        },
    )
    .await
    .map_err(|e| e.to_string())
}
