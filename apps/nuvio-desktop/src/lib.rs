
mod bridge;
mod crash_log;
mod media_controls;
mod ui_native;
mod metrics;
mod party;
mod services;
mod connected;
mod live_tv;
mod player;
mod video_options;
mod player_assets;
#[cfg(target_os = "linux")]
mod player_overlay_linux;
mod plugins_repo;
mod skip;
mod simkl;
mod mdblist_lib;
mod updater;

use nuvio_core::integrations::addons::{
    AddonClient, AddonManifest, AddonStream, AddonSubtitle, MetaPreview,
};
use nuvio_core::p2p::ffi::NativeNuvioEngineLibrary;
use nuvio_core::p2p::{find_bundled_engine_library, platform_library_name};
use nuvio_core::plugins::{
    PluginCallArgs, PluginRuntime, PluginStreamResult, prefetch_tmdb_for_plugins,
    resolve_imdb_to_tmdb,
};
use nuvio_core::storage::{AppPaths, CacheStore, KvStore};
use nuvio_core::supabase::{
    DeviceLinkStart, NuvioProfile, OFFICIAL_NUVIO_SERVER_URL, ServerCapabilities, SupabaseClient,
    SupabaseConfig, SupabaseSession, SyncedAddonRow, SyncedWatchedDeltaEvent, SyncedWatchedItem,
    WatchProgressSyncEntry, discover_custom_nuvio_server, discover_nuvio_server,
};
#[cfg(not(target_os = "android"))]
use player::ViewportRect;
use player::{EmbeddedPlayer, PlayerUiEventPayload, SubtitleStylePayload};
use player_assets::{SubtitleCueItem, parse_subtitle_cues};
use plugins_repo::{PluginsState, load_plugins_state, save_plugins_state};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use skip::{SkipChapter, SkipInterval, resolve_skip_intervals, submit_introdb_segment};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
pub use bridge::{AppHandle, State};
use crate::bridge::app_handle;

const HOME_CATALOG_FRESH_SECS: u64 = 900;
const HOME_CATALOG_CACHE_TTL_SECS: u64 = 24 * 3600;
const DISCOVER_PAGE_CACHE_TTL_SECS: u64 = 1800;
const WATCHED_PULL_PAGE_SIZE: i32 = 900;
const WATCHED_DELTA_PAGE_SIZE: i32 = 900;
const WATCHED_SYNC_MAX_PAGES: usize = 100;
const LIBRARY_PULL_PAGE_SIZE: i32 = 500;
const LIBRARY_PULL_MAX_PAGES: usize = 50;
/// Continue-watching cards kept for Home and the Continue page (official
/// desktop HomeContinueWatchingMaxRecentProgressItems = 300).
const CONTINUE_WATCHING_LIMIT: usize = 300;

pub struct AppState {
    paths: AppPaths,
    kv: KvStore,
    cache: CacheStore,
    addons_http: AddonClient,
    home_catalog_gen: Arc<AtomicU64>,
    addon_search: Mutex<(u64, Option<tokio::task::JoinHandle<()>>)>,
    supabase: Arc<RwLock<Option<SupabaseClient>>>,
    player: EmbeddedPlayer,
    party: Arc<party::PartyRuntime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerConfigState {
    backend_url: String,
    publishable_key: String,
    capabilities: ServerCapabilities,
    is_custom: bool,
    discovery_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuthStatusResponse {
    signed_in: bool,
    is_guest: bool,
    email: Option<String>,
    user_id: Option<String>,
    server: Option<ServerConfigState>,
    profiles: Vec<NuvioProfile>,
    active_profile_index: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WatchedSyncState {
    #[serde(default)]
    cursor: i64,
    #[serde(default)]
    initialized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchedPendingOp {
    delete: bool,
    content_id: String,
    content_type: String,
    #[serde(default)]
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
    #[serde(default)]
    watched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LibraryPendingOp {
    delete: bool,
    content_id: String,
    content_type: String,
    #[serde(default)]
    item: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProgressPendingOp {
    delete: bool,
    progress_key: String,
    #[serde(default)]
    entry: Option<WatchProgressSyncEntry>,
    #[serde(default)]
    at: i64,
}

#[derive(Debug, Serialize)]
struct DiagnosticsResponse {
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    config_dir: String,
    cache_dir: String,
    sqlite_ok: bool,
    redb_ok: bool,
    engine_library_name: &'static str,
    engine_found: bool,
    engine_api_version: Option<u32>,
    engine_backend_version: Option<String>,
    mpv_available: bool,
}

fn default_true_val() -> bool {
    true
}
fn default_nav_style() -> String {
    "sidebar".to_string()
}
fn default_nav_mode() -> String {
    "adaptive".to_string()
}
fn default_cw_style() -> String {
    "card".to_string()
}
fn default_episode_card_style() -> String {
    "horizontal".to_string()
}
fn default_library_style() -> String {
    "mobile".to_string()
}
fn default_app_language() -> String {
    "da".to_string()
}
/// Empty means: follow the UI language until the user picks one.
fn default_description_lang() -> String {
    String::new()
}

/// Language for descriptions: "da" or "en".
pub(crate) fn effective_description_lang(settings: &DesktopSettings) -> &'static str {
    match settings.description_lang.as_str() {
        "en" => "en",
        "da" => "da",
        _ if settings.app_language.eq_ignore_ascii_case("en") => "en",
        _ => "da",
    }
}

/// Junta o idioma preferido e o secundário numa única lista de prioridade do mpv.
fn join_lang_prefs(primary: &str, secondary: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for value in [primary, secondary] {
        let trimmed = value.trim();
        if !trimmed.is_empty() && !parts.contains(&trimmed) {
            parts.push(trimmed);
        }
    }
    parts.join(",")
}

/// Modo noturno do NuvioMobile → filtro de normalização de volume do mpv.
fn night_mode_filter(mode: &str) -> Option<&'static str> {
    match mode.trim().to_lowercase().as_str() {
        "low" => Some("dynaudnorm=f=200:g=9"),
        "medium" => Some("dynaudnorm=f=150:g=15"),
        "high" => Some("dynaudnorm=f=100:g=25"),
        _ => None,
    }
}

/// Opções do mpv a partir dos ajustes salvos, usadas pelo player integrado e pelo externo.
fn video_options_for(
    settings: &DesktopSettings,
    anime: bool,
    cache: &std::path::Path,
) -> Result<video_options::VideoOptions, String> {
    let mut options = settings
        .playback
        .prepare(anime, cache)?
        .with_languages(
            &join_lang_prefs(&settings.preferred_audio_lang, &settings.secondary_preferred_audio_lang),
            &join_lang_prefs(&settings.preferred_sub_lang, &settings.secondary_preferred_sub_lang),
        );
    if !settings.auto_subtitle_select {
        options.options.push(("sub-auto", "no"));
    }
    if settings.subtitle_strip_sdh {
        options.options.push(("sub-filter-sdh", "yes"));
    }
    if let Some(filter) = night_mode_filter(&settings.night_mode) {
        options.options.push(("af", filter));
    }
    Ok(options)
}
fn default_detail_bg_mode() -> String {
    "cinematic".to_string()
}
fn default_streams_bg_mode() -> String {
    "cover".to_string()
}
fn default_last_stream_cache_hours() -> u32 {
    24
}
fn default_stream_select_regex() -> String {
    "(?i)(TorBox)?.*(1080p|FHD|720p|480p).*(BluRay|WEB-DL|WEBRip).*(Dublado|Dual|PT-BR|PTBR).*(Dolby Atmos|Atmos|Dolby Vision|DoVi|HDR10\\+?|HDR)?".to_string()
}
fn default_fallback_source_count() -> u32 {
    2
}
fn default_source_start_timeout_secs() -> u32 {
    20
}
fn default_dns_provider() -> String {
    "cloudflare".to_string()
}
fn default_pref_audio() -> String {
    "por".to_string()
}
fn default_pref_sub() -> String {
    "pt-br".to_string()
}
fn default_hold_speed() -> f64 {
    2.0
}
fn default_introdb_url() -> String {
    skip::DEFAULT_INTRODB_URL.to_string()
}
fn default_library_source() -> String {
    "default".to_string()
}
fn default_custom_colors() -> Vec<String> {
    vec![
        "#FFFFFF".to_string(),
        "#B8BEC5".to_string(),
        "#6E7178".to_string(),
    ]
}
fn default_subtitle_style() -> SubtitleStylePayload {
    SubtitleStylePayload {
        font_size_sp: 20.0,
        outline_enabled: true,
        bold: false,
        bottom_offset: 24,
        text_color: "#FFFFFFFF".to_string(),
        outline_color: "#FF000000".to_string(),
        background_color: "#00000000".to_string(),
        shadow_enabled: true,
        shadow_opacity: 75.0,
        shadow_size: 2.0,
        font_name: None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DesktopSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mobile_backup: Option<serde_json::Value>,
    #[serde(default)]
    playback: video_options::PlaybackOptions,
    #[serde(default)]
    services: services::Services,
    #[serde(default)]
    connected: connected::Preferences,
    #[serde(default)]
    seekr: connected::Preview,
    #[serde(default)]
    tmdb_api_key: String,
    #[serde(default)]
    theme: String,
    #[serde(default = "default_app_language")]
    app_language: String,
    /// Language for the long descriptions: "da" (Danish) or "en" (English).
    #[serde(default = "default_description_lang")]
    description_lang: String,
    #[serde(default)]
    amoled_black: bool,
    #[serde(default)]
    mpv_path: String,
    #[serde(default = "default_custom_colors")]
    custom_theme_colors: Vec<String>,
    #[serde(default = "default_nav_style")]
    nav_style: String,
    #[serde(default = "default_nav_mode")]
    nav_mode: String,
    #[serde(default = "default_true_val")]
    show_hero: bool,
    #[serde(default = "default_true_val")]
    live_tv_enabled: bool,
    /// Catálogos ocultos na Home (chave `addon_id:tipo:id_catalogo`).
    #[serde(default)]
    home_hidden_sections: Vec<String>,
    /// Ordem das linhas da Home (chaves `addon_id:tipo:id_catalogo`).
    /// O que não estiver listado mantém a ordem dos addons, depois destes.
    #[serde(default)]
    home_section_order: Vec<String>,
    /// Catálogo usado no hero (chave `addon_id:tipo:id_catalogo`).
    /// Vazio ou "auto" = primeira linha da Home.
    #[serde(default)]
    home_hero_source: String,
    #[serde(default = "default_cw_style")]
    cw_style: String,
    #[serde(default)]
    blur_unwatched_episodes: bool,
    #[serde(default = "default_true_val")]
    hover_preview_enabled: bool,
    #[serde(default = "default_detail_bg_mode")]
    detail_bg_mode: String,
    #[serde(default = "default_streams_bg_mode")]
    streams_bg_mode: String,
    #[serde(default = "default_dns_provider")]
    dns_provider: String,
    #[serde(default)]
    dns_custom: String,
    #[serde(default = "default_true_val")]
    stream_badges_top: bool,
    #[serde(default = "default_true_val")]
    show_addon_logo: bool,
    #[serde(default = "default_true_val")]
    show_file_size_badge: bool,
    /// Reproduzir automaticamente a última stream funcional deste filme/episódio.
    #[serde(default)]
    reuse_last_stream: bool,
    /// Validade do cache da última stream, em horas.
    #[serde(default = "default_last_stream_cache_hours")]
    last_stream_cache_hours: u32,
    /// Escolher automaticamente a stream que casa com `stream_select_regex`.
    #[serde(default)]
    auto_select_stream: bool,
    #[serde(default = "default_stream_select_regex")]
    stream_select_regex: String,
    /// Tentar a próxima fonte correspondente quando a atual falha ou não inicia.
    #[serde(default = "default_true_val")]
    fallback_next_source: bool,
    #[serde(default = "default_fallback_source_count")]
    fallback_source_count: u32,
    #[serde(default = "default_source_start_timeout_secs")]
    source_start_timeout_secs: u32,
    #[serde(default = "default_pref_audio")]
    preferred_audio_lang: String,
    #[serde(default = "default_pref_sub")]
    preferred_sub_lang: String,
    /// Segunda prioridade de idioma de áudio (NuvioMobile: SecondaryAudioLanguage).
    #[serde(default)]
    secondary_preferred_audio_lang: String,
    /// Segunda prioridade de idioma de legenda (SecondarySubtitleLanguage).
    #[serde(default)]
    secondary_preferred_sub_lang: String,
    /// Selecionar legenda automaticamente ao abrir o vídeo.
    #[serde(default = "default_true_val")]
    auto_subtitle_select: bool,
    /// Remover marcações SDH das legendas (libass `sub-filter-sdh`).
    #[serde(default)]
    subtitle_strip_sdh: bool,
    /// Normalização de volume (modo noturno): off | low | medium | high.
    #[serde(default)]
    night_mode: String,
    #[serde(default = "default_true_val")]
    skip_intro_enabled: bool,
    #[serde(default)]
    auto_skip_intro: bool,
    #[serde(default)]
    auto_skip_outro: bool,
    #[serde(default)]
    auto_skip_recap: bool,
    #[serde(default = "default_true_val")]
    aniskip_enabled: bool,
    #[serde(default = "default_introdb_url")]
    introdb_url: String,
    #[serde(default)]
    introdb_api_key: String,
    #[serde(default = "default_true_val")]
    hold_to_speed_enabled: bool,
    #[serde(default = "default_hold_speed")]
    hold_to_speed_value: f64,
    #[serde(default = "default_true_val")]
    pause_overlay_enabled: bool,
    #[serde(default = "default_true_val")]
    next_episode_enabled: bool,
    #[serde(default)]
    external_player_enabled: bool,
    #[serde(default = "default_library_source")]
    library_source: String,
    #[serde(default = "default_library_source")]
    progress_source: String,
    #[serde(default = "default_subtitle_style")]
    subtitle_style: SubtitleStylePayload,
    /// Ordem das seções da tela de detalhes (MetaScreenSectionKey do NuvioMobile).
    #[serde(default)]
    detail_sections: Vec<String>,
    /// Seções ocultas na tela de detalhes.
    #[serde(default)]
    detail_hidden_sections: Vec<String>,
    /// "horizontal" (cartões) ou "list" (lista) para os episódios.
    #[serde(default = "default_episode_card_style")]
    episode_card_style: String,
    /// "mobile" (igual Android / NuvioMobile) ou "classic" (clássico desktop).
    #[serde(default = "default_library_style")]
    library_style: String,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            mobile_backup: None,
            services: services::Services::default(),
            connected: Default::default(),
            seekr: Default::default(),
            playback: video_options::PlaybackOptions::default(),
            tmdb_api_key: String::new(),
            theme: "white".to_string(),
            app_language: default_app_language(),
            description_lang: default_description_lang(),
            amoled_black: false,
            mpv_path: String::new(),
            custom_theme_colors: default_custom_colors(),
            nav_style: default_nav_style(),
            nav_mode: default_nav_mode(),
            show_hero: true,
            live_tv_enabled: true,
            home_hidden_sections: Vec::new(),
            home_section_order: Vec::new(),
            home_hero_source: String::new(),
            cw_style: default_cw_style(),
            blur_unwatched_episodes: false,
            hover_preview_enabled: true,
            detail_bg_mode: default_detail_bg_mode(),
            streams_bg_mode: default_streams_bg_mode(),
            dns_provider: default_dns_provider(),
            dns_custom: String::new(),
            stream_badges_top: true,
            show_addon_logo: true,
            show_file_size_badge: true,
            reuse_last_stream: false,
            last_stream_cache_hours: default_last_stream_cache_hours(),
            auto_select_stream: false,
            stream_select_regex: default_stream_select_regex(),
            fallback_next_source: true,
            fallback_source_count: default_fallback_source_count(),
            source_start_timeout_secs: default_source_start_timeout_secs(),
            preferred_audio_lang: default_pref_audio(),
            preferred_sub_lang: default_pref_sub(),
            secondary_preferred_audio_lang: String::new(),
            secondary_preferred_sub_lang: String::new(),
            auto_subtitle_select: true,
            subtitle_strip_sdh: false,
            night_mode: String::new(),
            skip_intro_enabled: true,
            auto_skip_intro: false,
            auto_skip_outro: false,
            auto_skip_recap: false,
            aniskip_enabled: true,
            introdb_url: default_introdb_url(),
            introdb_api_key: String::new(),
            hold_to_speed_enabled: true,
            hold_to_speed_value: 2.0,
            pause_overlay_enabled: true,
            next_episode_enabled: true,
            external_player_enabled: false,
            library_source: default_library_source(),
            progress_source: default_library_source(),
            subtitle_style: default_subtitle_style(),
            detail_sections: Vec::new(),
            detail_hidden_sections: Vec::new(),
            episode_card_style: default_episode_card_style(),
            library_style: default_library_style(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAddon {
    manifest_url: String,
    manifest: AddonManifest,
    enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CatalogSection {
    order: usize,
    key: String,
    title: String,
    addon_name: String,
    manifest_url: String,
    media_type: String,
    catalog_id: String,
    items: Vec<MetaPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedHomeCatalogs {
    signature: String,
    updated_at_secs: u64,
    sections: Vec<CatalogSection>,
}

#[derive(Debug, Clone, Serialize)]
struct AddonStreamGroup {
    order: usize,
    search_gen: u64,
    addon_id: String,
    addon_name: String,
    addon_logo: Option<String>,
    streams: Vec<AddonStream>,
}

#[derive(Debug, Serialize)]
struct ProgressiveStartAck {
    total: usize,
}

#[derive(Debug, Serialize)]
struct HomeCatalogStartAck {
    total: usize,
    cached_sections: Vec<CatalogSection>,
    cache_fresh: bool,
}

#[derive(Debug, Clone, Serialize)]
struct SearchSectionEvent {
    seq: u64,
    section: CatalogSection,
}

#[derive(Debug, Clone, Serialize)]
struct SearchDoneEvent {
    seq: u64,
    total: usize,
}

#[derive(Debug, Clone, Serialize)]
struct ContinueWatchingCard {
    content_id: String,
    content_type: String,
    video_id: String,
    season: Option<i32>,
    episode: Option<i32>,
    title: String,
    episode_title: Option<String>,
    artwork: Option<String>,
    poster: Option<String>,
    background: Option<String>,
    logo: Option<String>,
    progress_percent: u8,
    remaining_minutes: Option<i64>,
    position_ms: i64,
    duration_ms: i64,
    last_watched: i64,
}

fn current_supabase(state: &AppState) -> Option<SupabaseClient> {
    state.supabase.read().unwrap_or_else(|e| e.into_inner()).clone()
}

async fn ensure_supabase_client(state: &AppState) -> Result<(SupabaseClient, ServerConfigState), String> {
    let saved_server = load_server_config_inner(&state.kv);
    let server = match saved_server {
        Some(cfg) => cfg,
        None => {
            let doc = discover_nuvio_server(OFFICIAL_NUVIO_SERVER_URL)
                .await
                .map_err(|e| format!("Failed to connect to {OFFICIAL_NUVIO_SERVER_URL}: {e}"))?;
            let cfg = ServerConfigState {
                backend_url: doc.backend_url,
                publishable_key: doc.publishable_key,
                capabilities: doc.capabilities,
                is_custom: false,
                discovery_url: Some(format!("{OFFICIAL_NUVIO_SERVER_URL}/.well-known/nuvio")),
            };
            save_server_config_inner(&state.kv, &cfg)?;
            cfg
        }
    };

    if let Some(existing) = current_supabase(state)
        && existing.config().url == server.backend_url.trim_end_matches('/')
        && existing.config().anon_key == server.publishable_key
    {
        if existing.current_session().is_none()
            && let Some(session) = load_session_inner(&state.kv)
        {
            existing.import_session(session);
        }
        let _ = existing.ensure_fresh_session().await;
        return Ok((existing, server));
    }

    let client = SupabaseClient::new(SupabaseConfig::new(
        &server.backend_url,
        &server.publishable_key,
    ))
    .map_err(|e| e.to_string())?;

    let kv_for_session = state.kv.clone();
    client.set_session_listener(move |sess| {
        if let Ok(json) = serde_json::to_string(sess) {
            let _ = kv_for_session
                .namespace("auth")
                .put_string("session_json", Some(&json));
        }
    });

    if let Some(session) = load_session_inner(&state.kv) {
        client.import_session(session);
        let _ = client.ensure_fresh_session().await;
    }

    *state.supabase.write().unwrap_or_else(|e| e.into_inner()) = Some(client.clone());
    Ok((client, server))
}

async fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatusResponse, String> {
    let is_guest = state
        .kv
        .namespace("auth")
        .get_bool("is_guest")
        .ok()
        .flatten()
        .unwrap_or(false);

    let active_profile_index = state
        .kv
        .namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32;

    let cached_profiles = load_profiles_inner(&state.kv);
    let saved_session = load_session_inner(&state.kv);

    if saved_session.is_none() {
        return Ok(AuthStatusResponse {
            signed_in: false,
            is_guest,
            email: None,
            user_id: None,
            server: load_server_config_inner(&state.kv),
            profiles: if is_guest && cached_profiles.is_empty() {
                vec![default_guest_profile()]
            } else {
                cached_profiles
            },
            active_profile_index,
        });
    }

    let (client, server) = match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        ensure_supabase_client(&state),
    )
    .await
    {
        Ok(Ok((c, s))) => (Some(c), Some(s)),
        _ => (None, load_server_config_inner(&state.kv)),
    };

    if let Some(sess) = saved_session {
        let active_sess = if let Some(c) = client {
            if let Some(cur) = c.current_session() {
                cur
            } else {
                c.import_session(sess.clone());
                sess
            }
        } else {
            sess
        };
        let user = active_sess.user.clone();
        return Ok(AuthStatusResponse {
            signed_in: true,
            is_guest: false,
            email: user.as_ref().and_then(|u| u.email.clone()),
            user_id: user.as_ref().map(|u| u.id.clone()),
            server,
            profiles: cached_profiles,
            active_profile_index,
        });
    }

    Ok(AuthStatusResponse {
        signed_in: false,
        is_guest,
        email: None,
        user_id: None,
        server,
        profiles: if is_guest && cached_profiles.is_empty() {
            vec![default_guest_profile()]
        } else {
            cached_profiles
        },
        active_profile_index,
    })
}

async fn sign_in_email(
    state: State<'_, AppState>,
    email: String,
    password: String,
) -> Result<AuthStatusResponse, String> {
    let (client, _) = ensure_supabase_client(&state).await?;
    let session = client
        .sign_in_email(email.trim(), &password)
        .await
        .map_err(format_supabase_err)?;
    complete_auth_session(&state, &client, session).await
}

async fn sign_up_email(
    state: State<'_, AppState>,
    email: String,
    password: String,
) -> Result<AuthStatusResponse, String> {
    let (client, _) = ensure_supabase_client(&state).await?;
    let session = client
        .sign_up_email(email.trim(), &password)
        .await
        .map_err(format_supabase_err)?;
    complete_auth_session(&state, &client, session).await
}

async fn continue_as_guest(state: State<'_, AppState>) -> Result<AuthStatusResponse, String> {
    let auth_ns = state.kv.namespace("auth");
    auth_ns
        .put_bool("is_guest", true)
        .map_err(|e| e.to_string())?;
    auth_ns.remove("session_json").map_err(|e| e.to_string())?;

    let mut profiles = load_profiles_inner(&state.kv);
    if profiles.is_empty() {
        profiles.push(default_guest_profile());
        save_profiles_inner(&state.kv, &profiles)?;
    }
    state
        .kv
        .namespace("profiles")
        .put_int("active_index", 1)
        .map_err(|e| e.to_string())?;

    get_auth_status(state).await
}

fn clear_local_auth_state(state: &AppState) -> Result<(), String> {
    let auth_ns = state.kv.namespace("auth");
    auth_ns.remove("session_json").map_err(|e| e.to_string())?;
    auth_ns.put_bool("is_guest", false).map_err(|e| e.to_string())?;
    let profiles_ns = state.kv.namespace("profiles");
    profiles_ns
        .remove("list_json")
        .map_err(|e| e.to_string())?;
    profiles_ns
        .remove("active_index")
        .map_err(|e| e.to_string())?;
    Ok(())
}

async fn sign_out(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(client) = current_supabase(&state) {
        let _ = client.sign_out().await;
    }
    clear_local_auth_state(&state)
}

#[derive(Debug, Serialize)]
struct DeviceLinkSessionInfo {
    device_code: String,
    user_code: String,
    verification_uri_complete: String,
    poll_interval_seconds: u64,
    nonce: String,
}

async fn start_device_link(state: State<'_, AppState>) -> Result<DeviceLinkSessionInfo, String> {
    let (client, server) = ensure_supabase_client(&state).await?;
    let mut nonce_bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = nonce_bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();

    let redirect_base = if server.is_custom {
        format!("{}/link", server.backend_url.trim_end_matches('/'))
    } else {
        "https://nuvio.tv/link".to_string()
    };

    let device_name = format!("Nuvio Desktop ({})", std::env::consts::OS);
    let started: DeviceLinkStart = client
        .start_device_login_session(&nonce, &redirect_base, &device_name)
        .await
        .map_err(format_supabase_err)?
        .ok_or_else(|| "Failed to create login code.".to_string())?;

    Ok(DeviceLinkSessionInfo {
        device_code: started.device_code,
        user_code: started.user_code,
        verification_uri_complete: started.verification_uri_complete,
        poll_interval_seconds: started.poll_interval_seconds,
        nonce,
    })
}

#[derive(Debug, Serialize)]
struct DeviceLinkPollResult {
    status: String,
    auth: Option<AuthStatusResponse>,
}

async fn poll_device_link(
    state: State<'_, AppState>,
    device_code: String,
    nonce: String,
) -> Result<DeviceLinkPollResult, String> {
    let (client, _) = ensure_supabase_client(&state).await?;
    let poll = client
        .poll_tv_login_session(&device_code, &nonce)
        .await
        .map_err(format_supabase_err)?;

    let status_str = poll
        .map(|p| p.status.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "pending".to_string());

    if status_str == "approved" {
        let session = client
            .exchange_tv_login(&device_code, &nonce)
            .await
            .map_err(format_supabase_err)?;
        let auth = complete_auth_session(&state, &client, session).await?;
        return Ok(DeviceLinkPollResult {
            status: "approved".to_string(),
            auth: Some(auth),
        });
    }

    Ok(DeviceLinkPollResult {
        status: status_str,
        auth: None,
    })
}

async fn configure_server(
    state: State<'_, AppState>,
    server_url: Option<String>,
) -> Result<ServerConfigState, String> {
    let target = match server_url.as_deref().map(str::trim) {
        Some(s) if s.is_empty() => return Err("Invalid server URL.".to_string()),
        Some(s) => s,
        None => OFFICIAL_NUVIO_SERVER_URL,
    };

    let is_custom = !target.eq_ignore_ascii_case(OFFICIAL_NUVIO_SERVER_URL);
    let doc = if is_custom {
        discover_custom_nuvio_server(target)
            .await
            .map_err(|e| e.to_string())?
    } else {
        discover_nuvio_server(target)
            .await
            .map_err(|e| format!("Server discovery failed ({target}): {e}"))?
    };

    let cfg = ServerConfigState {
        backend_url: doc.backend_url,
        publishable_key: doc.publishable_key,
        capabilities: doc.capabilities,
        is_custom,
        discovery_url: Some(target.to_string()),
    };
    // Switching servers clears the local account session first, as in the official client.
    clear_local_auth_state(&state)?;
    save_server_config_inner(&state.kv, &cfg)?;
    *state.supabase.write().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(cfg)
}

async fn select_profile(
    state: State<'_, AppState>,
    profile_index: i32,
) -> Result<Vec<StoredAddon>, String> {
    state
        .kv
        .namespace("profiles")
        .put_int("active_index", i64::from(profile_index))
        .map_err(|e| e.to_string())?;

    let effective_profile_id = resolve_effective_profile_id(&state.kv, profile_index);

    if let (Some(client), Some(session)) = (
        current_supabase(&state),
        load_session_inner(&state.kv),
    ) {
        client.import_session(session.clone());
        let plugin_pid = resolve_effective_plugins_profile_id(&state.kv, profile_index);
        let plugins_res = plugins_repo::sync_pull_plugins_into_kv(
            &state.kv,
            &client,
            session.clone(),
            plugin_pid,
        );
        let addons_res = client.pull_addons(effective_profile_id);
        let (rows_res, _) = tokio::join!(addons_res, plugins_res);

        if let Ok(rows) = rows_res {
            let (synced, _) = resolve_cloud_addons(&state, rows).await;
            if !synced.is_empty() {
                save_addons_inner(&state.kv, &synced)?;
                return Ok(synced);
            }
        }
    }

    load_addons_inner(&state.kv)
}

async fn pull_account_library(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    let active_profile_index = state
        .kv
        .namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32;

    if let (Some(client), Some(session)) = (
        current_supabase(&state),
        load_session_inner(&state.kv),
    ) {
        let uid = sync_account_id(&session);
        client.import_session(session);
        let pending = flush_library_pending(&client, &state.kv, active_profile_index, &uid).await;
        let mut items = Vec::new();
        let mut ok = true;
        let mut complete = false;
        let mut offset = 0i32;
        for _ in 0..LIBRARY_PULL_MAX_PAGES {
            match client
                .pull_library(active_profile_index, LIBRARY_PULL_PAGE_SIZE, offset)
                .await
            {
                Ok(mut rows) => {
                    let full_page = rows.len() >= LIBRARY_PULL_PAGE_SIZE as usize;
                    items.append(&mut rows);
                    if !full_page {
                        complete = true;
                        break;
                    }
                    offset += LIBRARY_PULL_PAGE_SIZE;
                }
                Err(err) => {
                    tracing::warn!("Library sync failed: {err}");
                    ok = false;
                    break;
                }
            }
        }
        if ok && !complete {
            tracing::warn!("Library sync incomplete: page limit reached");
        }
        if ok && complete {
            let flag = "library_initialized";
            let initialized = sync_flag_get(&state.kv, &uid, active_profile_index, flag);
            if items.is_empty() && !initialized {
                let local = load_local_library_inner(&state.kv);
                if !local.is_empty() {
                    let payloads: Vec<Value> = local
                        .iter()
                        .map(library_sync_payload)
                        .collect();
                    match client
                        .push_library_items(active_profile_index, &payloads)
                        .await
                    {
                        Ok(()) => {
                            sync_flag_set(
                                &state.kv,
                                &uid,
                                active_profile_index,
                                flag,
                                true,
                            );
                            return Ok(local);
                        }
                        Err(err) => {
                            tracing::warn!("Library migration failed: {err}");
                            return Ok(local);
                        }
                    }
                }
            }
            apply_library_pending_overlay(&mut items, &pending);
            let _ = save_local_library_inner(&state.kv, &items);
            sync_flag_set(
                &state.kv,
                &uid,
                active_profile_index,
                flag,
                true,
            );
            return Ok(items);
        }
    }
    Ok(load_local_library_inner(&state.kv))
}

async fn pull_account_collections(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    let Some(session) = load_session_inner(&state.kv) else {
        return Ok(Vec::new());
    };
    let client = current_supabase(&state).ok_or("Account server unavailable.")?;
    client.import_session(session);
    let rows: Vec<Value> = client
        .rpc(
            "sync_pull_collections",
            &serde_json::json!({ "p_profile_id": active_profile_idx(&state.kv) }),
        )
        .await
        .map_err(|e| e.to_string())?;

    match rows.first().and_then(|row| row.get("collections_json")) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(collections)) => Ok(collections.clone()),
        _ => Err("The server returned collections in an invalid format.".into()),
    }
}

async fn push_account_collections(
    state: State<'_, AppState>,
    collections: Vec<Value>,
) -> Result<(), String> {
    let Some(session) = load_session_inner(&state.kv) else {
        return Err("Sign in to your Nuvio account to sync collections.".into());
    };
    let client = current_supabase(&state).ok_or("Account server unavailable.")?;
    client.import_session(session);
    let _: Value = client
        .rpc(
            "sync_push_collections",
            &serde_json::json!({
                "p_profile_id": active_profile_idx(&state.kv),
                "p_collections_json": collections,
            }),
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn home_catalog_cache_key(profile_idx: i32) -> String {
    format!("home_catalogs:p{profile_idx}")
}

fn load_cached_home_catalogs(cache: &CacheStore, key: &str) -> Option<CachedHomeCatalogs> {
    let raw = cache.get(key).ok().flatten()?;
    serde_json::from_slice(&raw).ok()
}

fn save_cached_home_catalogs(cache: &CacheStore, key: &str, entry: &CachedHomeCatalogs) {
    if let Ok(bytes) = serde_json::to_vec(entry) {
        let _ = cache.set(key, &bytes, Some(HOME_CATALOG_CACHE_TTL_SECS));
    }
}

fn catalog_items_changed(prev: Option<&CatalogSection>, next_items: &[MetaPreview]) -> bool {
    let Some(prev) = prev else {
        return true;
    };
    prev.items != next_items
}

/// Progressively fetches catalogs across enabled addons and emits `home:section`
/// as soon as each catalog responds (matching `HomeRepository.kt` incremental publish).
/// Uses stale-while-revalidate disk cache so startup renders instantly.
async fn start_home_catalogs(
    app: AppHandle,
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<HomeCatalogStartAck, String> {
    let setup_started = std::time::Instant::now();
    let force = force.unwrap_or(false);
    let profile_idx = active_profile_idx(&state.kv);
    let addons = load_addons_inner(&state.kv)?;
    let enabled_addons = addons.iter().filter(|a| a.enabled).count();
    let settings = load_settings_inner(&state.kv);
    let hidden_sections = settings.home_hidden_sections;
    let preferred_order = settings.home_section_order;

    // Ajustes → Layout → Home layout: escolhe quais catálogos aparecem e em que
    // ordem. A chave é a mesma usada em `CatalogSection::key` (`addon:tipo:catalogo`).
    let mut candidates: Vec<(String, AddonManifest, String, String, String)> = Vec::new();
    for addon in addons.into_iter().filter(|a| a.enabled) {
        for cat in &addon.manifest.catalogs {
            let search_only = cat.extra.iter().any(|e| e.name == "search" && e.is_required);
            if search_only {
                continue;
            }
            let key = format!("{}:{}:{}", addon.manifest.id, cat.r#type, cat.id);
            if hidden_sections.iter().any(|item| item == &key) {
                continue;
            }
            candidates.push((
                key,
                addon.manifest.clone(),
                cat.r#type.clone(),
                cat.id.clone(),
                cat.name.clone(),
            ));
        }
    }
    // `sort_by_key` é estável: catálogos não listados ficam na ordem dos addons.
    candidates.sort_by_key(|(key, ..)| {
        preferred_order
            .iter()
            .position(|item| item == key)
            .unwrap_or(usize::MAX)
    });
    let requests: Vec<(usize, String, AddonManifest, String, String, String)> = candidates
        .into_iter()
        .take(18)
        .enumerate()
        .map(|(order, (key, manifest, media_type, catalog_id, title))| {
            (order, key, manifest, media_type, catalog_id, title)
        })
        .collect();

    let total = requests.len();
    let batch_gen = state.home_catalog_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let signature = format!(
        "{}#{}#{}",
        requests
            .iter()
            .map(|(_, _, m, t, id, _)| format!("{}|{t}|{id}", m.transport_url))
            .collect::<Vec<_>>()
            .join(";"),
        preferred_order.join(","),
        hidden_sections.join(",")
    );
    let cache_key = home_catalog_cache_key(profile_idx);
    let cached_entry = if total > 0 {
        load_cached_home_catalogs(&state.cache, &cache_key).filter(|c| c.signature == signature && !c.sections.is_empty())
    } else {
        None
    };

    let mut cached_by_order: HashMap<usize, CatalogSection> = HashMap::new();
    let mut initial_cached_sections: Vec<CatalogSection> = Vec::new();
    if let Some(ref cached) = cached_entry {
        for sec in &cached.sections {
            cached_by_order.insert(sec.order, sec.clone());
        }
        initial_cached_sections = cached.sections.clone();
        let age_secs = now_unix_secs().saturating_sub(cached.updated_at_secs);
        crash_log::note(&format!(
            "home: cache hit ({} secoes, idade {}s) em {} ms",
            cached.sections.len(),
            age_secs,
            setup_started.elapsed().as_millis()
        ));
        if !force && age_secs < HOME_CATALOG_FRESH_SECS {
            let _ = app.emit("home:done", total);
            return Ok(HomeCatalogStartAck {
                total,
                cached_sections: initial_cached_sections,
                cache_fresh: true,
            });
        }
    } else {
        crash_log::note(&format!(
            "home: {total} catalogos de {enabled_addons} addons preparados em {} ms",
            setup_started.elapsed().as_millis()
        ));
    }

    if total == 0 {
        let _ = app.emit("home:done", 0usize);
        return Ok(HomeCatalogStartAck {
            total: 0,
            cached_sections: Vec::new(),
            cache_fresh: true,
        });
    }

    let shared_http = state.addons_http.clone();
    let cache_store = state.cache.clone();
    let gen_counter = Arc::clone(&state.home_catalog_gen);
    let cached_by_order = Arc::new(cached_by_order);
    tokio::spawn(async move {
        let batch_started = std::time::Instant::now();
        let mut handles = Vec::with_capacity(total);
        for (order, key, manifest, media_type, catalog_id, title) in requests {
            let app_clone = app.clone();
            let http = shared_http.clone();
            let cache_for_task = cache_store.clone();
            let gen_ref = Arc::clone(&gen_counter);
            let cached_map = Arc::clone(&cached_by_order);
            handles.push(tokio::spawn(async move {
                let started = std::time::Instant::now();
                let fetched = http
                    .fetch_catalog(&manifest, &media_type, &catalog_id, None, None)
                    .await;
                let elapsed = started.elapsed().as_millis();
                if gen_ref.load(Ordering::SeqCst) != batch_gen {
                    return None;
                }
                match fetched {
                    Ok(mut full_items) if !full_items.is_empty() => {
                        // Pre-warm Discover / Full Catalog page 0 cache using the full response
                        // we already downloaded instead of discarding items beyond 20.
                        let page_cache_key = format!(
                            "catalog_page:{}:{media_type}:{catalog_id}:",
                            manifest.transport_url
                        );
                        if let Ok(bytes) = serde_json::to_vec(&full_items) {
                            let _ = cache_for_task.set(
                                &page_cache_key,
                                &bytes,
                                Some(DISCOVER_PAGE_CACHE_TTL_SECS),
                            );
                        }
                        if full_items.len() > 20 {
                            full_items.truncate(20);
                        }
                        let items = full_items;
                        let prev = cached_map.get(&order);
                        let changed = catalog_items_changed(prev, &items);
                        let sec = CatalogSection {
                            order,
                            key,
                            title: title.clone(),
                            addon_name: manifest.name.clone(),
                            manifest_url: manifest.transport_url.clone(),
                            media_type,
                            catalog_id,
                            items,
                        };
                        crash_log::note(&format!(
                            "home: \"{}\" [{}] {} itens em {elapsed} ms{}",
                            title,
                            manifest.name,
                            sec.items.len(),
                            if changed { "" } else { " (sem alteracoes)" }
                        ));
                        if changed {
                            let _ = app_clone.emit("home:section", &sec);
                        }
                        Some(sec)
                    }
                    Ok(_) => {
                        crash_log::note(&format!(
                            "home: \"{}\" [{}] empty in {elapsed} ms",
                            title, manifest.name
                        ));
                        None
                    }
                    Err(err) => {
                        crash_log::note(&format!(
                            "home: \"{}\" [{}] falhou em {elapsed} ms: {err}",
                            title, manifest.name
                        ));
                        cached_map.get(&order).cloned()
                    }
                }
            }));
        }
        let mut collected = Vec::new();
        for h in handles {
            if let Ok(Some(sec)) = h.await {
                collected.push(sec);
            }
        }
        if gen_counter.load(Ordering::SeqCst) != batch_gen {
            return;
        }
        collected.sort_by_key(|s| s.order);
        if !collected.is_empty() {
            save_cached_home_catalogs(
                &cache_store,
                &cache_key,
                &CachedHomeCatalogs {
                    signature,
                    updated_at_secs: now_unix_secs(),
                    sections: collected,
                },
            );
        }
        crash_log::note(&format!(
            "home: lote concluido em {} ms ({total} catalogos)",
            batch_started.elapsed().as_millis()
        ));
        let _ = app.emit("home:done", total);
    });

    Ok(HomeCatalogStartAck {
        total,
        cached_sections: initial_cached_sections,
        cache_fresh: false,
    })
}

/// Numeric id part of a `tmdb:<id>` content id.
fn tmdb_numeric_id(content_id: &str) -> Option<&str> {
    let rest = content_id.strip_prefix("tmdb:")?;
    let id = rest.split(':').next().unwrap_or(rest);
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// User-Agent for the Wikidata lookups. Wikimedia throttles clients without
/// contact information, so the project URL is part of it.
const WIKI_UA: &str =
    "NuvioDesktop-Rust/0.1.0 (+https://github.com/cronner/nuvio-rust)";
/// Cache marker for a failed lookup; keeps retries 15 minutes apart.
const TMDB_LOOKUP_MISS: &str = "-";

/// One lookup at a time keeps the public Wikidata endpoints happy.
fn tmdb_lookup_gate() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(1))
}

/// Reads the IMDb binding out of a SPARQL JSON result.
fn imdb_from_sparql(val: &Value) -> Option<String> {
    let imdb = val
        .get("results")?
        .get("bindings")?
        .as_array()?
        .first()?
        .get("imdb")?
        .get("value")?
        .as_str()?
        .trim()
        .to_string();
    imdb.starts_with("tt").then_some(imdb)
}

/// Looks up the IMDb id for a TMDB id in Wikidata: P4983 is the TMDB series
/// id, P4947 the TMDB movie id and P345 the IMDb id. No API key is needed.
/// WDQS is asked first; the QLever mirror is the fallback when WDQS fails or
/// throttles (HTTP 429).
async fn wikidata_imdb_for_tmdb(tmdb: &str, media_type: &str) -> Option<String> {
    let prop = if media_type == "movie" { "P4947" } else { "P4983" };
    let query = format!(
        "PREFIX wdt: <http://www.wikidata.org/prop/direct/> \
         SELECT ?imdb WHERE {{ ?item wdt:{prop} \"{tmdb}\"; wdt:P345 ?imdb }} LIMIT 1"
    );
    let http = nuvio_core::integrations::shared_http_client().ok()?;
    let endpoints = [
        "https://query.wikidata.org/sparql",
        "https://qlever.cs.uni-freiburg.de/api/wikidata",
    ];
    for url in endpoints {
        let resp = http
            .get(url)
            .query(&[("query", query.as_str())])
            .header(reqwest::header::USER_AGENT, WIKI_UA)
            .header(reqwest::header::ACCEPT, "application/sparql-results+json")
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await;
        let Ok(resp) = resp else { continue };
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(val) = resp.json::<Value>().await
            && let Some(imdb) = imdb_from_sparql(&val)
        {
            return Some(imdb);
        }
    }
    None
}

/// Finds the IMDb id for a TMDB id: the TMDB API first when a key is set,
/// else the Wikidata mapping. Results are cached for a week; failed lookups
/// for 15 minutes so a refresh does not hammer the endpoints.
async fn resolve_tmdb_imdb(
    tmdb: &str,
    media_type: &str,
    api_key: &str,
    cache: &CacheStore,
) -> Option<String> {
    let kind = if media_type == "movie" { "movie" } else { "tv" };
    let key = format!("tmdb_imdb_v2:{kind}:{tmdb}");
    if let Ok(Some(raw)) = cache.get(&key) {
        match String::from_utf8(raw) {
            Ok(id) if id.starts_with("tt") => return Some(id),
            Ok(id) if id == TMDB_LOOKUP_MISS => return None,
            _ => {}
        }
    }
    let _permit = tmdb_lookup_gate().acquire().await.ok()?;
    let mut imdb = None;
    if !api_key.trim().is_empty()
        && let Ok(client) =
            nuvio_core::integrations::tmdb::TmdbClient::new(api_key, "en-US")
        && let Ok(val) = client
            .get(&format!("{kind}/{tmdb}/external_ids"), &[])
            .await
    {
        imdb = val
            .get("imdb_id")
            .and_then(|v| v.as_str())
            .filter(|s| s.starts_with("tt"))
            .map(str::to_string);
    }
    if imdb.is_none() {
        imdb = wikidata_imdb_for_tmdb(tmdb, media_type).await;
    }
    if let Some(imdb) = &imdb {
        let _ = cache.set(&key, imdb.as_bytes(), Some(7 * 24 * 3600));
    } else {
        let _ = cache.set(&key, TMDB_LOOKUP_MISS.as_bytes(), Some(15 * 60));
    }
    imdb
}

/// First enabled addon `/meta` object with a name for this id, or None.
async fn fetch_meta_from_addons(
    http: &AddonClient,
    addons: &[AddonManifest],
    media_type: &str,
    id: &str,
) -> Option<Value> {
    for manifest in addons
        .iter()
        .filter(|m| m.supports_resource("meta", media_type, id))
    {
        if let Ok(meta) = http.fetch_meta(manifest, media_type, id).await
            && let Some(name) = meta.get("name").and_then(|v| v.as_str())
            && !name.trim().is_empty()
        {
            return Some(meta);
        }
    }
    None
}

/// True when the image URL answers with a success status (follows redirects).
async fn image_url_ok(url: &str) -> bool {
    let Ok(http) = nuvio_core::integrations::shared_http_client() else {
        return false;
    };
    let resp = http
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await;
    resp.is_ok_and(|r| r.status().is_success())
}

/// Copies title, artwork, and episode info from an addon `/meta` object to a
/// Continue Watching card. With `verify_still`, an episode still URL that
/// does not load is skipped.
async fn apply_cw_meta(
    card: &mut ContinueWatchingCard,
    meta: &Value,
    verify_still: bool,
) {
    if let Some(name) = meta.get("name").and_then(|v| v.as_str()) {
        card.title = name.to_string();
    }
    card.poster = meta
        .get("poster")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    card.background = meta
        .get("background")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    card.logo = meta
        .get("logo")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let mut ep_thumb = None;
    if let Some(videos) = meta.get("videos").and_then(|v| v.as_array()) {
        let matched = videos.iter().find(|v| {
            let vid_match =
                v.get("id").and_then(|x| x.as_str()) == Some(card.video_id.as_str());
            let se_match = card.season.is_some()
                && card.episode.is_some()
                && v.get("season").and_then(|x| x.as_i64()) == card.season.map(i64::from)
                && (v.get("episode").and_then(|x| x.as_i64())
                    == card.episode.map(i64::from)
                    || v.get("number").and_then(|x| x.as_i64())
                        == card.episode.map(i64::from));
            vid_match || se_match
        });
        if let Some(ep) = matched {
            card.episode_title = ep
                .get("title")
                .or_else(|| ep.get("name"))
                .and_then(|x| x.as_str())
                .map(str::to_string);
            ep_thumb = ep
                .get("thumbnail")
                .and_then(|x| x.as_str())
                .map(str::to_string);
        }
    }
    // Some episode stills from the addon metadata 404. Only keep a still
    // that really loads, else fall back to backdrop or poster.
    if verify_still
        && let Some(thumb) = ep_thumb.as_deref()
        && !image_url_ok(thumb).await
    {
        ep_thumb = None;
    }
    card.artwork = ep_thumb
        .or_else(|| card.background.clone())
        .or_else(|| card.poster.clone());
}

/// Picks the newest unfinished entry per content id, up to `limit` cards.
/// Entries without playback progress and entries >= 95 % complete are skipped.
fn select_continue_watching(
    mut entries: Vec<WatchProgressSyncEntry>,
    limit: usize,
) -> Vec<WatchProgressSyncEntry> {
    entries.sort_by_key(|a| std::cmp::Reverse(a.last_watched));
    let mut deduped = Vec::new();
    let mut seen_content = HashSet::new();
    for e in entries {
        if e.position <= 0 {
            continue;
        }
        if e.duration > 0 && (e.position as f64 / e.duration as f64) >= 0.95 {
            continue;
        }
        if seen_content.insert(e.content_id.clone()) {
            deduped.push(e);
            if deduped.len() >= limit {
                break;
            }
        }
    }
    deduped
}

/// Pulls `sync_pull_watch_progress` from Supabase and emits Continue Watching items
/// progressively as addon `/meta` resolves titles, artwork, and episode thumbnails.
async fn start_continue_watching(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: u64,
) -> Result<ProgressiveStartAck, String> {
    let active_profile_index = state
        .kv
        .namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32;

    let progress_limit = CONTINUE_WATCHING_LIMIT as i32;
    let mut entries: Vec<WatchProgressSyncEntry> = Vec::new();
    let mut fetched_cloud = false;
    if let Some(session) = load_session_inner(&state.kv)
        && let Ok((client, _)) = ensure_supabase_client(&state).await
    {
        let uid = sync_account_id(&session);
        client.import_session(session);
        let _ =
            flush_progress_pending(&client, &state.kv, active_profile_index, &uid).await;
        match client
            .pull_watch_progress(active_profile_index, progress_limit)
            .await
        {
            Ok(cloud) => {
                let pending = load_progress_pending(&state.kv, &uid, active_profile_index);
                let local_changed = if (cloud.len() as i32) < progress_limit {
                    replace_local_progress_with_cloud(&state.kv, &cloud, &pending)
                } else {
                    merge_cloud_progress_into_local(&state.kv, &cloud)
                };
                let deleted: HashSet<String> = pending
                    .iter()
                    .filter(|op| op.delete)
                    .map(|op| op.progress_key.clone())
                    .collect();
                entries = load_local_progress_inner(&state.kv)
                    .into_values()
                    .filter(|e| {
                        !deleted.contains(&e.progress_key)
                            && !deleted.contains(&e.video_id)
                    })
                    .collect();
                fetched_cloud = true;
                if local_changed {
                    let _ = app.emit("progress:synced", serde_json::json!({}));
                }
            }
            Err(err) => tracing::warn!(
                "Continue watching: failed to fetch cloud progress ({err}); using local progress"
            ),
        }
    }

    // Sem sessão, offline ou com a nuvem indisponível, o progresso local mantém
    // "Continuar Assistindo" funcionando em vez de esconder a fileira.
    if !fetched_cloud {
        entries = load_local_progress_inner(&state.kv).into_values().collect();
    }

    // Keep most recent incomplete entry per content_id (matching HomeContinueWatchingSection).
    let deduped = select_continue_watching(entries, CONTINUE_WATCHING_LIMIT);

    let total = deduped.len();
    if total == 0 {
        // Nothing to show: tell the UI this refresh is complete with an empty
        // list so it can clear cards left over from an earlier refresh.
        let _ = app.emit(
            "home:continue-watching-done",
            serde_json::json!({ "gen": run_id }),
        );
        return Ok(ProgressiveStartAck { total: 0 });
    }

    let meta_addons: Vec<AddonManifest> = match load_addons_inner(&state.kv) {
        Ok(addons) => addons
            .into_iter()
            .filter(|a| a.enabled)
            .map(|a| a.manifest)
            .collect(),
        Err(err) => {
            // Finish the refresh on this error path too, so the UI never keeps
            // waiting on a run that will not deliver any card.
            let _ = app.emit(
                "home:continue-watching-done",
                serde_json::json!({ "gen": run_id }),
            );
            return Err(err);
        }
    };

    let tmdb_api_key = load_settings_inner(&state.kv).tmdb_api_key;
    let cache_store = state.cache.clone();
    let shared_http = state.addons_http.clone();
    tokio::spawn(async move {
        let mut handles = Vec::with_capacity(total);
        for (order, e) in deduped.into_iter().enumerate() {
            let app_clone = app.clone();
            let addons_clone = meta_addons.clone();
            let http = shared_http.clone();
            let tmdb_key = tmdb_api_key.clone();
            let cache = cache_store.clone();
            handles.push(tokio::spawn(async move {
                let pct = if e.duration > 0 {
                    ((e.position as f64 / e.duration as f64) * 100.0)
                        .round()
                        .clamp(1.0, 99.0) as u8
                } else {
                    5
                };
                let remaining_minutes = if e.duration > e.position {
                    Some(((e.duration - e.position) / 60_000).max(1))
                } else {
                    None
                };

                let mut card = ContinueWatchingCard {
                    content_id: e.content_id.clone(),
                    content_type: e.content_type.clone(),
                    video_id: e.video_id.clone(),
                    season: e.season,
                    episode: e.episode,
                    title: e.content_id.clone(),
                    episode_title: None,
                    artwork: None,
                    poster: None,
                    background: None,
                    logo: None,
                    progress_percent: pct,
                    remaining_minutes,
                    position_ms: e.position,
                    duration_ms: e.duration,
                    last_watched: e.last_watched,
                };

                let media_type = if e.content_type == "tv" {
                    "series"
                } else {
                    e.content_type.as_str()
                };
                let mut meta = fetch_meta_from_addons(
                    &http,
                    &addons_clone,
                    media_type,
                    &e.content_id,
                )
                .await;
                let mut verify_still = false;
                // Entries synced from other devices can carry a `tmdb:<id>`
                // content id. Cinemeta and other addons only know IMDb ids,
                // so map the TMDB id to an IMDb id first.
                if meta.is_none()
                    && let Some(tmdb) = tmdb_numeric_id(&e.content_id)
                    && let Some(imdb) =
                        resolve_tmdb_imdb(tmdb, media_type, &tmdb_key, &cache).await
                {
                    meta = fetch_meta_from_addons(&http, &addons_clone, media_type, &imdb)
                        .await;
                    verify_still = meta.is_some();
                }
                if let Some(meta) = meta {
                    apply_cw_meta(&mut card, &meta, verify_still).await;
                }

                let _ = app_clone.emit(
                    "home:continue-watching-item",
                    serde_json::json!({ "gen": run_id, "order": order, "card": card }),
                );
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        let _ = app.emit(
            "home:continue-watching-done",
            serde_json::json!({ "gen": run_id }),
        );
    });

    Ok(ProgressiveStartAck { total })
}

async fn load_catalog_page(
    state: State<'_, AppState>,
    manifest_url: String,
    media_type: String,
    catalog_id: String,
    skip: Option<u32>,
    genre: Option<String>,
    search: Option<String>,
) -> Result<Vec<MetaPreview>, String> {
    let addons = load_addons_inner(&state.kv)?;
    let manifest = addons
        .into_iter()
        .find(|a| a.manifest_url == manifest_url)
        .map(|a| a.manifest);
    let manifest = match manifest {
        Some(m) => m,
        None => state
            .addons_http
            .fetch_manifest(&manifest_url)
            .await
            .map_err(|e| e.to_string())?,
    };
    let mut parts = Vec::new();
    if let Some(q) = search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("search={}", url_encode_segment(q)));
    }
    if let Some(g) = genre.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("genre={}", url_encode_segment(g)));
    }
    if let Some(s) = skip.filter(|&s| s > 0) {
        parts.push(format!("skip={s}"));
    }
    let extra = (!parts.is_empty()).then(|| parts.join("&"));
    let can_cache = search.as_deref().map(str::trim).is_none_or(str::is_empty);
    let page_cache_key = format!(
        "catalog_page:{}:{media_type}:{catalog_id}:{}",
        manifest.transport_url,
        extra.as_deref().unwrap_or("")
    );
    if can_cache
        && let Some(raw) = state.cache.get(&page_cache_key).ok().flatten()
        && let Ok(cached_items) = serde_json::from_slice::<Vec<MetaPreview>>(&raw)
    {
        return Ok(cached_items);
    }

    let items = state
        .addons_http
        .fetch_catalog(&manifest, &media_type, &catalog_id, extra.as_deref(), None)
        .await
        .map_err(|e| e.to_string())?;
    if can_cache
        && !items.is_empty()
        && let Ok(bytes) = serde_json::to_vec(&items)
    {
        let _ = state
            .cache
            .set(&page_cache_key, &bytes, Some(DISCOVER_PAGE_CACHE_TTL_SECS));
    }
    Ok(items)
}

async fn start_addon_search(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    seq: u64,
) -> Result<ProgressiveStartAck, String> {
    const MAX_CONCURRENT_CATALOGS: usize = 4;
    let mut active = state.addon_search.lock().map_err(|e| e.to_string())?;
    if seq < active.0 {
        return Ok(ProgressiveStartAck { total: 0 });
    }
    active.0 = seq;
    if let Some(previous) = active.1.take() {
        previous.abort();
    }
    let query = query.trim();
    if query.is_empty() {
        return Ok(ProgressiveStartAck { total: 0 });
    }

    let extra = Arc::new(format!("search={}", url_encode_segment(query)));
    let addons = load_addons_inner(&state.kv)?;
    let mut targets = Vec::new();
    for addon in addons.into_iter().filter(|addon| addon.enabled) {
        let addon = Arc::new(addon);
        for catalog in addon.manifest.catalogs.iter().filter(|cat| cat.supports_search()) {
            targets.push((addon.clone(), catalog.clone()));
        }
    }

    let total = targets.len();
    let http = state.addons_http.clone();
    let cache_store = state.cache.clone();
    active.1 = Some(tokio::spawn(async move {
        let mut pending = tokio::task::JoinSet::new();
        for (order, (addon, cat)) in targets.into_iter().enumerate() {
            if pending.len() >= MAX_CONCURRENT_CATALOGS {
                pending.join_next().await;
            }
            let app = app.clone();
            let http = http.clone();
            let extra = extra.clone();
            let cache_store = cache_store.clone();
            pending.spawn(async move {
                let cache_key = format!(
                    "search_v1:{}:{}:{}:{}",
                    addon.manifest_url,
                    cat.r#type,
                    cat.id,
                    extra.as_str()
                );
                let cached: Option<Vec<MetaPreview>> = cache_store
                    .get(&cache_key)
                    .ok()
                    .flatten()
                    .and_then(|raw| serde_json::from_slice(&raw).ok());
                let items = match cached {
                    Some(items) => items,
                    None => {
                        let Ok(items) = http
                            .fetch_catalog(&addon.manifest, &cat.r#type, &cat.id, Some(&extra), None)
                            .await
                        else {
                            return;
                        };
                        if let Ok(bytes) = serde_json::to_vec(&items) {
                            let _ = cache_store.set(&cache_key, &bytes, Some(300));
                        }
                        items
                    }
                };
                if items.is_empty() {
                    return;
                }
                let type_label = match cat.r#type.as_str() {
                    "movie" => "Movies",
                    "series" => "Series",
                    other => other,
                };
                let section = CatalogSection {
                    order,
                    key: format!("{}:search:{}:{}", addon.manifest.id, cat.r#type, cat.id),
                    title: format!("{} - {}", cat.name, type_label),
                    addon_name: addon.manifest.name.clone(),
                    manifest_url: addon.manifest_url.clone(),
                    media_type: cat.r#type,
                    catalog_id: cat.id,
                    items,
                };
                let _ = app.emit("search:section", SearchSectionEvent { seq, section });
            });
        }
        while pending.join_next().await.is_some() {}
        let _ = app.emit("search:done", SearchDoneEvent { seq, total });
    }));

    Ok(ProgressiveStartAck { total })
}

async fn fetch_meta_details(
    state: State<'_, AppState>,
    media_type: String,
    id: String,
) -> Result<Value, String> {
    let addons = load_addons_inner(&state.kv)?;
    let settings = load_settings_inner(&state.kv);
    let meta_addons_sig: Vec<&str> = addons
        .iter()
        .filter(|a| a.enabled && a.manifest.supports_resource("meta", &media_type, &id))
        .map(|a| a.manifest.id.as_str())
        .collect();
    let desc_lang = effective_description_lang(&settings);
    let cache_key = format!(
        "meta_details_v1:{media_type}:{id}:{}:{}:{}:{}:{}:{}",
        meta_addons_sig.join(","),
        settings.services.tmdb_enabled,
        settings.services.tmdb_collections,
        settings.services.mdblist_enabled,
        !settings.tmdb_api_key.trim().is_empty(),
        desc_lang,
    );
    if let Ok(Some(bytes)) = state.cache.get(&cache_key)
        && let Ok(cached) = serde_json::from_slice::<Value>(&bytes)
        && cached.as_object().is_some_and(|m| !m.is_empty())
    {
        return Ok(cached);
    }

    let mut details = serde_json::json!({});
    for addon in addons.into_iter().filter(|a| a.enabled) {
        if !addon.manifest.supports_resource("meta", &media_type, &id) {
            continue;
        }
        if let Ok(meta) = state.addons_http.fetch_meta(&addon.manifest, &media_type, &id).await
            && meta.is_object()
        {
            details = meta;
            break;
        }
    }
    // Keep the addon's own (English) description so it can be restored when
    // TMDB text or a failed Danish lookup would otherwise replace it.
    let original_description = details
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    settings.services.enrich(&mut details, &media_type, &id, &settings.tmdb_api_key).await;
    if details.as_object().is_none_or(|m| m.is_empty()) {
        return Err("No service returned metadata for this title.".into());
    }
    let mut cache_ttl_secs = 1800;
    match desc_lang {
        "da" => {
            let outcome = localize_description(&state, &mut details, &media_type, &id).await;
            if !matches!(outcome, Lookup::Found(_)) {
                if let Some(orig) = original_description {
                    details["description"] = serde_json::json!(orig);
                }
            }
            if matches!(outcome, Lookup::Failed) {
                // Transient lookup failure: retry sooner than the normal cache time.
                cache_ttl_secs = 120;
            }
        }
        _ => {
            if let Some(orig) = original_description {
                details["description"] = serde_json::json!(orig);
            }
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&details) {
        let _ = state.cache.set(&cache_key, &bytes, Some(cache_ttl_secs));
    }
    Ok(details)
}

/// Outcome of a Danish description lookup.
enum Lookup {
    /// Danish description found.
    Found(String),
    /// No Danish article exists for the title.
    Missing,
    /// Network error, timeout or rate limit: try again later.
    Failed,
}

enum WikiFetch {
    Found(String),
    Missing,
    Failed,
}

/// Replaces a title's description with a Danish one from Danish Wikipedia.
/// Finds the article through the IMDb id, so Danish article titles match too.
async fn localize_description(
    state: &AppState,
    details: &mut Value,
    media_type: &str,
    id: &str,
) -> Lookup {
    if !matches!(media_type, "movie" | "series" | "tv") {
        return Lookup::Missing;
    }
    let imdb = [Some(id), details["imdb_id"].as_str(), details["imdbId"].as_str()]
        .into_iter()
        .flatten()
        .find(|s| {
            s.strip_prefix("tt")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_string);
    let Some(imdb) = imdb else {
        return Lookup::Missing;
    };
    let outcome = match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        danish_wikipedia_description(state, &imdb),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(_) => Lookup::Failed,
    };
    if let Lookup::Found(text) = &outcome {
        details["description"] = serde_json::json!(text);
    }
    outcome
}

fn wiki_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: std::sync::OnceLock<Option<reqwest::Client>> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            nuvio_core::storage::dns::client_builder()
                .user_agent(format!(
                    "Nuvio-rust/{} (Danish description lookup)",
                    env!("CARGO_PKG_VERSION")
                ))
                .connect_timeout(std::time::Duration::from_secs(6))
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .ok()
        })
        .as_ref()
}

async fn wiki_json(url: &str) -> Result<Value, ()> {
    let Some(client) = wiki_http_client() else {
        return Err(());
    };
    for attempt in 0..2 {
        let resp = client.get(url).send().await.map_err(|_| ())?;
        let status = resp.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            continue;
        }
        if !status.is_success() {
            return Err(());
        }
        let value = resp.json::<Value>().await.map_err(|_| ())?;
        if value.get("error").is_some() {
            return Err(());
        }
        return Ok(value);
    }
    Err(())
}

/// Looks up the Danish Wikipedia description for an IMDb id. Successful and
/// empty results are cached, so a title is only looked up once.
async fn danish_wikipedia_description(state: &AppState, imdb_id: &str) -> Lookup {
    let cache_key = format!("wiki_desc_da_v1:{imdb_id}");
    if let Ok(Some(bytes)) = state.cache.get(&cache_key)
        && let Ok(cached) = serde_json::from_slice::<Value>(&bytes)
        && let Some(entry) = cached.as_object().and_then(|o| o.get("text"))
    {
        return match entry.as_str() {
            Some(text) => Lookup::Found(text.to_string()),
            None => Lookup::Missing,
        };
    }
    match fetch_danish_wikipedia_description(imdb_id).await {
        WikiFetch::Found(text) => {
            let payload = serde_json::json!({ "text": text });
            if let Ok(bytes) = serde_json::to_vec(&payload) {
                let _ = state.cache.set(&cache_key, &bytes, Some(30 * 24 * 3600));
            }
            Lookup::Found(text)
        }
        WikiFetch::Missing => {
            let payload = serde_json::json!({ "text": null });
            if let Ok(bytes) = serde_json::to_vec(&payload) {
                let _ = state.cache.set(&cache_key, &bytes, Some(7 * 24 * 3600));
            }
            Lookup::Missing
        }
        WikiFetch::Failed => Lookup::Failed,
    }
}

/// Wikidata gives the Danish article title for the IMDb id, then the plot
/// section ("Handling") or the intro of that article is used.
async fn fetch_danish_wikipedia_description(imdb_id: &str) -> WikiFetch {
    let Ok(search) = wiki_json(&format!(
        "https://www.wikidata.org/w/api.php?action=query&list=search&srsearch=haswbstatement%3AP345%3D{}&srlimit=1&format=json",
        url_encode_segment(imdb_id)
    ))
    .await
    else {
        return WikiFetch::Failed;
    };
    let Some(qid) = search["query"]["search"][0]["title"]
        .as_str()
        .filter(|q| q.starts_with('Q'))
    else {
        return WikiFetch::Missing;
    };
    let Ok(entity) = wiki_json(&format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&format=json&ids={}&props=sitelinks&sitefilter=dawiki",
        url_encode_segment(qid)
    ))
    .await
    else {
        return WikiFetch::Failed;
    };
    let Some(title) = entity["entities"]
        .get(qid)
        .and_then(|e| e.get("sitelinks"))
        .and_then(|s| s.get("dawiki"))
        .and_then(|d| d.get("title"))
        .and_then(|t| t.as_str())
    else {
        return WikiFetch::Missing;
    };
    let Ok(page) = wiki_json(&format!(
        "https://da.wikipedia.org/w/api.php?action=query&format=json&prop=extracts&explaintext=1&redirects=1&exsectionformat=wiki&titles={}",
        url_encode_segment(title)
    ))
    .await
    else {
        return WikiFetch::Failed;
    };
    let Some(extract) = page["query"]["pages"]
        .as_object()
        .and_then(|m| m.values().next())
        .and_then(|p| p.get("extract"))
        .and_then(|e| e.as_str())
    else {
        return WikiFetch::Missing;
    };
    match description_from_wikipedia_extract(extract) {
        Some(text) => WikiFetch::Found(text),
        None => WikiFetch::Missing,
    }
}

/// Picks the plot section (Handling/Plot) from a Danish Wikipedia extract, or
/// the intro when there is no plot section. Returns None if it is too short.
fn description_from_wikipedia_extract(extract: &str) -> Option<String> {
    const PLOT_HEADS: [&str; 5] = [
        "handling",
        "plot",
        "resumé",
        "synopsis",
        "handling og plot",
    ];
    const SKIP_STARTS: [&str; 4] = [
        "For alternative betydninger",
        "Se også",
        "Uddybende artikel",
        "Hovedartikel",
    ];
    let is_heading = |line: &str| line.starts_with("==") && line.ends_with("==");
    let mut intro: Vec<&str> = Vec::new();
    let mut plot: Vec<&str> = Vec::new();
    let mut seen_heading = false;
    let mut in_plot = false;
    for line in extract.lines() {
        let line = line.trim();
        if is_heading(line) {
            seen_heading = true;
            let name = line.trim_matches('=').trim().to_lowercase();
            in_plot = plot.is_empty() && PLOT_HEADS.contains(&name.as_str());
            continue;
        }
        if line.is_empty() || SKIP_STARTS.iter().any(|s| line.starts_with(s)) {
            continue;
        }
        if in_plot {
            plot.push(line);
        } else if !seen_heading {
            intro.push(line);
        }
    }
    let join = |lines: &[&str]| lines.join(" ").trim().to_string();
    let plot_text = join(&plot);
    let intro_text = join(&intro);
    let text = if plot_text.chars().count() >= 40 {
        plot_text
    } else {
        intro_text
    };
    if text.chars().count() < 25 {
        return None;
    }
    Some(truncate_description(&text, 1100))
}

/// Caps a long description at a sentence end, so the page stays readable.
fn truncate_description(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    match cut.rfind(". ") {
        Some(idx) => format!("{} …", &cut[..=idx]),
        None => format!("{}…", cut.trim_end()),
    }
}

async fn runtime_metrics() -> metrics::RuntimeMetrics {
    let player = crate::bridge::state_ref().player.metrics();
    let mut result = tokio::task::spawn_blocking(|| metrics::collect(500))
        .await
        .unwrap_or_else(|_| metrics::collect(0));
    result.player = player;
    result
}

fn get_diagnostics(state: State<'_, AppState>) -> DiagnosticsResponse {
    let sqlite_ok = state
        .kv
        .namespace("diagnostics")
        .put_string("last_ui", Some("slint-native"))
        .is_ok();
    let redb_ok = state.cache.set("ui_probe", b"ok", Some(60)).is_ok();

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let lib_path = find_bundled_engine_library(&cwd);
    let mut engine_api_version = None;
    let mut engine_backend_version = None;
    if let Some(ref p) = lib_path
        && let Ok(lib) = unsafe { NativeNuvioEngineLibrary::load(p) }
    {
        engine_api_version = lib.api_version().ok();
        engine_backend_version = lib.protocol_backend_version().ok();
    }

    #[cfg(target_os = "android")]
    let mpv_available = false;
    #[cfg(not(target_os = "android"))]
    let mpv_available = {
        let mpv_bin = resolve_mpv_binary(&load_settings_inner(&state.kv).mpv_path);
        Command::new(&mpv_bin)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    };

    DiagnosticsResponse {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        config_dir: state.paths.config_dir.display().to_string(),
        cache_dir: state.paths.cache_dir.display().to_string(),
        sqlite_ok,
        redb_ok,
        engine_library_name: platform_library_name(),
        engine_found: lib_path.is_some(),
        engine_api_version,
        engine_backend_version,
        mpv_available,
    }
}

/// Tempos de arranque reportados pela UI, gravados no crash.log.
fn frontend_log(message: String) {
    crash_log::note(&format!("ui: {message}"));
}

async fn save_profile_backup_file(payload: String) -> Result<bool, String> {
    #[cfg(not(target_os = "android"))]
    {
        let Some(file) = rfd::AsyncFileDialog::new()
            .add_filter("JSON", &["json"])
            .set_file_name("nuvio-backup.json")
            .save_file()
            .await
        else {
            return Ok(false);
        };
        file.write(payload.as_bytes()).await.map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(target_os = "android")]
    {
        let _ = payload;
        Err("Use Copy Backup on this platform.".into())
    }
}

fn media_set_metadata(state: State<'_, AppState>, title: String, artist: String) {
    state.player.set_media_metadata(&title, &artist);
}

/// Viser grafikkort fra Windows-registret, saa brugeren kan vaelge GPU til mpv.
fn list_gpu_adapters() -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = match Command::new("reg")
            .args([
                "query",
                r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
                "/s",
                "/v",
                "DriverDesc",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => out,
            Err(_) => return Vec::new(),
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut names: Vec<String> = Vec::new();
        for line in text.lines() {
            if let Some(pos) = line.find("DriverDesc")
                && let Some(idx) = line[pos..].find("REG_SZ")
            {
                let name = line[pos + idx + "REG_SZ".len()..].trim();
                if !name.is_empty() && !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
        }
        names
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

fn load_settings(state: State<'_, AppState>) -> DesktopSettings {
    load_settings_inner(&state.kv)
}

fn save_settings(
    state: State<'_, AppState>,
    settings: DesktopSettings,
    expected_profile: Option<String>,
) -> Result<(), String> {
    let key = profile_settings_key(&state.kv);
    if expected_profile.is_some_and(|expected| expected != key) {
        return Err("The active profile changed.".into());
    }
    nuvio_core::storage::dns::configure(&settings.dns_provider, &settings.dns_custom);
    let ns = state.kv.namespace("desktop_settings");
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    ns.put_string(&key, Some(&json))
        .map_err(|e| e.to_string())
}

fn list_addons(state: State<'_, AppState>) -> Result<Vec<StoredAddon>, String> {
    load_addons_inner(&state.kv)
}

async fn add_addon(state: State<'_, AppState>, manifest_url: String) -> Result<StoredAddon, String> {
    let clean_url = ensure_manifest_suffix(manifest_url.trim());
    if clean_url.is_empty() {
        return Err("Empty manifest URL.".to_string());
    }
    let manifest = state
        .addons_http
        .fetch_manifest(&clean_url)
        .await
        .map_err(|e| e.to_string())?;
    save_cached_manifest(&state.kv, &clean_url, &manifest);

    let mut list = load_addons_inner(&state.kv)?;
    list.retain(|item| item.manifest_url != clean_url);
    let entry = StoredAddon {
        manifest_url: clean_url,
        manifest,
        enabled: true,
    };
    list.push(entry.clone());
    save_addons_inner(&state.kv, &list)?;
    spawn_cloud_addons_sync(&state, &list);
    Ok(entry)
}

fn remove_addon(state: State<'_, AppState>, manifest_url: String) -> Result<Vec<StoredAddon>, String> {
    let mut list = load_addons_inner(&state.kv)?;
    list.retain(|item| item.manifest_url != manifest_url);
    save_addons_inner(&state.kv, &list)?;
    spawn_cloud_addons_sync(&state, &list);
    Ok(list)
}

fn move_addon(
    state: State<'_, AppState>,
    manifest_url: String,
    delta: i32,
) -> Result<Vec<StoredAddon>, String> {
    let mut list = load_addons_inner(&state.kv)?;
    if let Some(pos) = list.iter().position(|item| item.manifest_url == manifest_url) {
        let target = (pos as isize + delta as isize).clamp(0, list.len().saturating_sub(1) as isize)
            as usize;
        if target != pos {
            list.swap(pos, target);
            save_addons_inner(&state.kv, &list)?;
            spawn_cloud_addons_sync(&state, &list);
        }
    }
    Ok(list)
}

fn toggle_addon(
    state: State<'_, AppState>,
    manifest_url: String,
    enabled: bool,
) -> Result<Vec<StoredAddon>, String> {
    let mut list = load_addons_inner(&state.kv)?;
    if let Some(item) = list.iter_mut().find(|item| item.manifest_url == manifest_url) {
        item.enabled = enabled;
        save_addons_inner(&state.kv, &list)?;
        spawn_cloud_addons_sync(&state, &list);
    }
    Ok(list)
}

async fn refresh_addon(
    state: State<'_, AppState>,
    manifest_url: String,
) -> Result<Vec<StoredAddon>, String> {
    let clean_url = ensure_manifest_suffix(manifest_url.trim());
    let manifest = state
        .addons_http
        .fetch_manifest(&clean_url)
        .await
        .map_err(|e| e.to_string())?;
    save_cached_manifest(&state.kv, &clean_url, &manifest);

    let mut list = load_addons_inner(&state.kv)?;
    if let Some(item) = list
        .iter_mut()
        .find(|item| item.manifest_url == manifest_url || item.manifest_url == clean_url)
    {
        item.manifest_url = clean_url;
        item.manifest = manifest;
        save_addons_inner(&state.kv, &list)?;
        spawn_cloud_addons_sync(&state, &list);
    }
    Ok(list)
}

fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Invalid URL.".to_string());
    }
    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(trimmed).spawn();
    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", trimmed]).spawn();
    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(trimmed).spawn();
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    let spawn_res: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Abertura externa tratada pelo navegador nesta plataforma.",
    ));
    spawn_res.map(|_| ()).map_err(|e| e.to_string())
}

async fn check_app_update() -> Result<updater::AppUpdateInfo, String> {
    updater::check_for_updates().await
}

async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_url: String,
    asset_size: Option<u64>,
) -> Result<(), String> {
    if !updater::app_updates_enabled() {
        return Err("Opdatering er slaaet fra.".to_string());
    }
    updater::download_and_install_update(&app, &state.paths.cache_dir, &asset_url, asset_size)
        .await?;
    state.player.stop();
    // No Android quem assume é o instalador do sistema, aberto por cima do app.
    #[cfg(not(target_os = "android"))]
    app.exit(0);
    Ok(())
}

/// Progressively fetches streams from every supporting addon and active JS scraper in parallel,
/// emitting `streams:addon` as each provider responds and `streams:active_scrapers` while scrapers run.
async fn start_stream_search(
    app: AppHandle,
    state: State<'_, AppState>,
    media_type: String,
    id: String,
    tmdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
    search_gen: u64,
) -> Result<ProgressiveStartAck, String> {
    let addons = load_addons_inner(&state.kv)?;
    let matching: Vec<AddonManifest> = addons
        .into_iter()
        .filter(|a| a.enabled && a.manifest.supports_resource("stream", &media_type, &id))
        .map(|a| a.manifest)
        .collect();

    let settings = load_settings_inner(&state.kv);
    let plugins_state = load_plugins_state(&state.kv);
    let active_scrapers: Vec<(plugins_repo::PluginScraperItem, String)> = if plugins_state.plugins_enabled {
        plugins_state
            .scrapers
            .into_iter()
            .filter(|s| s.enabled && s.supports_type(&media_type))
            .map(|s| {
                let cfg = plugins_repo::load_scraper_settings(&state.kv, &s.id);
                (s, cfg)
            })
            .collect()
    } else {
        Vec::new()
    };

    let resolved_tmdb = tmdb_id.or_else(|| {
        id.strip_prefix("tmdb:")
            .map(|rest| rest.split(':').next().unwrap_or(rest).to_string())
    });
    let can_resolve_imdb = resolved_tmdb.is_none()
        && id.starts_with("tt")
        && !settings.tmdb_api_key.trim().is_empty();
    let will_run_scrapers = !active_scrapers.is_empty() && (resolved_tmdb.is_some() || can_resolve_imdb);

    let scraper_names: Vec<String> = if will_run_scrapers {
        active_scrapers.iter().map(|(s, _)| s.name.clone()).collect()
    } else {
        Vec::new()
    };
    let _ = app.emit(
        "streams:active_scrapers",
        serde_json::json!({ "gen": search_gen, "names": scraper_names }),
    );

    let total = matching.len() + if will_run_scrapers { active_scrapers.len() } else { 0 };
    let addon_offset = matching.len();

    let shared_http = state.addons_http.clone();
    tokio::spawn(async move {
        let mut handles = Vec::with_capacity(total);
        for (order, manifest) in matching.into_iter().enumerate() {
            let app_clone = app.clone();
            let mt = media_type.clone();
            let vid = id.clone();
            let http = shared_http.clone();
            handles.push(tokio::spawn(async move {
                if let Ok(streams) = http.fetch_streams(&manifest, &mt, &vid).await
                    && !streams.is_empty()
                {
                    let _ = app_clone.emit(
                        "streams:addon",
                        AddonStreamGroup {
                            order,
                            search_gen,
                            addon_id: manifest.id,
                            addon_name: manifest.name,
                            addon_logo: manifest.logo_url,
                            streams,
                        },
                    );
                }
            }));
        }

        if will_run_scrapers {
            let app_sc = app.clone();
            let mt_sc = media_type.clone();
            let id_sc = id.clone();
            let tmdb_key = settings.tmdb_api_key;
            handles.push(tokio::spawn(async move {
                let tid = match resolved_tmdb {
                    Some(t) => Some(t),
                    None if id_sc.starts_with("tt") => {
                        resolve_imdb_to_tmdb(&id_sc, &mt_sc, &tmdb_key).await
                    }
                    None => None,
                };
                let Some(tid) = tid else {
                    let _ = app_sc.emit(
                        "streams:active_scrapers",
                        serde_json::json!({ "gen": search_gen, "names": Vec::<String>::new() }),
                    );
                    return;
                };

                // Warm TMDB metadata once in the shared single-flight cache so scrapers share 1 lookup.
                prefetch_tmdb_for_plugins(&tid, &mt_sc, season, &tmdb_key).await;

                let remaining = Arc::new(std::sync::Mutex::new(
                    active_scrapers
                        .iter()
                        .map(|(s, _)| s.name.clone())
                        .collect::<Vec<_>>(),
                ));
                let mut scraper_handles = Vec::with_capacity(active_scrapers.len());
                for (s_idx, (scraper, settings_c)) in active_scrapers.into_iter().enumerate() {
                    let app_clone = app_sc.clone();
                    let mt = mt_sc.clone();
                    let tid_c = tid.clone();
                    let key_c = tmdb_key.clone();
                    let rem_c = Arc::clone(&remaining);
                    scraper_handles.push(tokio::spawn(async move {
                        let res = plugins_repo::run_scraper_for_stream(
                            &scraper,
                            &tid_c,
                            &mt,
                            season,
                            episode,
                            &key_c,
                            &settings_c,
                        )
                        .await;
                        if let Ok(list) = res
                            && !list.is_empty()
                        {
                            let mapped: Vec<AddonStream> = list
                                .into_iter()
                                .map(|ps| AddonStream {
                                    name: Some(
                                        ps.name
                                            .filter(|s| !s.trim().is_empty())
                                            .unwrap_or_else(|| scraper.name.clone()),
                                    ),
                                    title: ps.title.filter(|s| !s.trim().is_empty()),
                                    description: None,
                                    url: Some(ps.url),
                                    info_hash: None,
                                    file_idx: None,
                                    sources: Vec::new(),
                                    behavior_hints: (!ps.headers.is_empty()).then(|| {
                                        serde_json::json!({ "proxyHeaders": { "request": ps.headers } })
                                    }),
                                })
                                .collect();
                            let _ = app_clone.emit(
                                "streams:addon",
                                AddonStreamGroup {
                                    order: addon_offset + s_idx,
                                    search_gen,
                                    addon_id: format!("plugin:{}", scraper.id),
                                    addon_name: scraper.name.clone(),
                                    addon_logo: None,
                                    streams: mapped,
                                },
                            );
                        }
                        let next_active = {
                            let mut g = rem_c.lock().unwrap_or_else(|e| e.into_inner());
                            g.retain(|n| n != &scraper.name);
                            g.clone()
                        };
                        let _ = app_clone.emit(
                            "streams:active_scrapers",
                            serde_json::json!({ "gen": search_gen, "names": next_active }),
                        );
                    }));
                }
                for sh in scraper_handles {
                    let _ = sh.await;
                }
            }));
        }

        for h in handles {
            let _ = h.await;
        }
        let _ = app.emit(
            "streams:active_scrapers",
            serde_json::json!({ "gen": search_gen, "names": Vec::<String>::new() }),
        );
        let _ = app.emit(
            "streams:done",
            serde_json::json!({ "gen": search_gen, "total": total }),
        );
        player::trim_process_heap();
    });

    Ok(ProgressiveStartAck { total })
}

// --- PLUGINS REPOSITORY MANAGER ---
fn list_plugins_state(state: State<'_, AppState>) -> PluginsState {
    load_plugins_state(&state.kv)
}

async fn add_plugin_repo(state: State<'_, AppState>, manifest_url: String) -> Result<PluginsState, String> {
    let url = plugins_repo::normalize_manifest_url(&manifest_url)?;
    let mut ps = load_plugins_state(&state.kv);
    if ps.repositories.iter().any(|r| r.manifest_url == url) {
        return Err("Repository already installed.".to_string());
    }
    let (repo, scrapers) = plugins_repo::fetch_plugin_repository(&url, &ps.scrapers).await?;
    ps.repositories.push(repo);
    ps.scrapers.retain(|s| s.repository_url != url);
    ps.scrapers.extend(scrapers);
    save_plugins_state(&state.kv, &ps)?;
    let eff = resolve_effective_plugins_profile_id_active(&state.kv);
    plugins_repo::spawn_push_plugins(current_supabase(&state), load_session_inner(&state.kv), eff, &ps);
    Ok(ps)
}

async fn refresh_plugin_repo(state: State<'_, AppState>, manifest_url: String) -> Result<PluginsState, String> {
    let url = plugins_repo::normalize_manifest_url(&manifest_url)?;
    let mut ps = load_plugins_state(&state.kv);
    let (repo, scrapers) = plugins_repo::fetch_plugin_repository(&url, &ps.scrapers).await?;
    ps.repositories.retain(|r| r.manifest_url != url);
    ps.repositories.push(repo);
    ps.scrapers.retain(|s| s.repository_url != url);
    ps.scrapers.extend(scrapers);
    save_plugins_state(&state.kv, &ps)?;
    Ok(ps)
}

fn remove_plugin_repo(state: State<'_, AppState>, manifest_url: String) -> Result<PluginsState, String> {
    let mut ps = load_plugins_state(&state.kv);
    ps.repositories.retain(|r| r.manifest_url != manifest_url);
    ps.scrapers.retain(|s| s.repository_url != manifest_url);
    save_plugins_state(&state.kv, &ps)?;
    let eff = resolve_effective_plugins_profile_id_active(&state.kv);
    plugins_repo::spawn_push_plugins(current_supabase(&state), load_session_inner(&state.kv), eff, &ps);
    Ok(ps)
}

fn toggle_plugin_scraper(
    state: State<'_, AppState>,
    scraper_id: String,
    enabled: bool,
) -> Result<PluginsState, String> {
    let mut ps = load_plugins_state(&state.kv);
    if let Some(s) = ps.scrapers.iter_mut().find(|s| s.id == scraper_id) {
        s.enabled = enabled;
        save_plugins_state(&state.kv, &ps)?;
    }
    Ok(ps)
}

fn set_plugins_enabled(
    state: State<'_, AppState>,
    enabled: Option<bool>,
    group_by_repo: Option<bool>,
) -> Result<PluginsState, String> {
    let mut ps = load_plugins_state(&state.kv);
    if let Some(e) = enabled {
        ps.plugins_enabled = e;
    }
    if let Some(g) = group_by_repo {
        ps.group_by_repo = g;
    }
    save_plugins_state(&state.kv, &ps)?;
    Ok(ps)
}

async fn test_plugin_scraper(
    state: State<'_, AppState>,
    scraper_id: String,
) -> Result<Vec<PluginStreamResult>, String> {
    let ps = load_plugins_state(&state.kv);
    let scraper = ps
        .scrapers
        .into_iter()
        .find(|s| s.id == scraper_id)
        .ok_or_else(|| "Scraper not found.".to_string())?;
    let settings = load_settings_inner(&state.kv);
    let scraper_settings = plugins_repo::load_scraper_settings(&state.kv, &scraper.id);
    let media_type = if scraper.supports_type("movie") { "movie" } else { "tv" };
    let (s, e) = if media_type == "tv" { (Some(1), Some(1)) } else { (None, None) };
    plugins_repo::run_scraper_for_stream(
        &scraper,
        "603",
        media_type,
        s,
        e,
        &settings.tmdb_api_key,
        &scraper_settings,
    )
    .await
}

async fn get_plugin_settings_layout(
    state: State<'_, AppState>,
    scraper_id: String,
) -> Result<serde_json::Value, String> {
    let ps = load_plugins_state(&state.kv);
    let scraper = ps
        .scrapers
        .into_iter()
        .find(|s| s.id == scraper_id)
        .ok_or_else(|| "Scraper not found.".to_string())?;
    let settings = load_settings_inner(&state.kv);
    let saved_raw = plugins_repo::load_scraper_settings(&state.kv, &scraper.id);
    let layout_raw = PluginRuntime::get_settings_layout(
        scraper.code,
        scraper.id.clone(),
        saved_raw.clone(),
        settings.tmdb_api_key,
    )
    .await
    .map_err(|e| e.to_string())?;
    let layout: serde_json::Value =
        serde_json::from_str(&layout_raw).unwrap_or_else(|_| serde_json::json!([]));
    let values: serde_json::Value =
        serde_json::from_str(&saved_raw).unwrap_or_else(|_| serde_json::json!({}));
    Ok(serde_json::json!({
        "layout": layout,
        "values": values,
    }))
}

fn save_plugin_scraper_settings(
    state: State<'_, AppState>,
    scraper_id: String,
    settings: serde_json::Value,
) -> Result<(), String> {
    plugins_repo::save_scraper_settings(&state.kv, &scraper_id, &settings.to_string())
}

// --- FOLLOWED PEOPLE (LOCAL PER-PROFILE SQLITE) ---
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FollowedPerson {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    photo: String,
    #[serde(default)]
    role: String,
}

#[derive(Debug, Serialize)]
struct ProfileInsightsResponse {
    profile_index: i32,
    library: Vec<Value>,
    watched_items: Vec<SyncedWatchedItem>,
    watch_progress: Vec<WatchProgressSyncEntry>,
    followed_people: Vec<FollowedPerson>,
}

fn followed_people_key(kv: &KvStore) -> String {
    format!("profile_{}", active_profile_idx(kv))
}

fn load_followed_people_inner(kv: &KvStore) -> Vec<FollowedPerson> {
    let key = followed_people_key(kv);
    kv.namespace("followed_people")
        .get_string(&key)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn parse_watched_key_item(raw: &str) -> Option<SyncedWatchedItem> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.rsplitn(3, ':').collect();
    if parts.len() == 3
        && let (Ok(ep), Ok(sea)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>())
    {
        return Some(SyncedWatchedItem {
            content_id: parts[2].to_string(),
            content_type: "series".to_string(),
            title: String::new(),
            season: Some(sea),
            episode: Some(ep),
            watched_at: 0,
        });
    }
    Some(SyncedWatchedItem {
        content_id: trimmed.to_string(),
        content_type: "movie".to_string(),
        title: String::new(),
        season: None,
        episode: None,
        watched_at: 0,
    })
}

async fn profile_insights(state: State<'_, AppState>) -> Result<ProfileInsightsResponse, String> {
    let pid = active_profile_idx(&state.kv);
    let mut library = load_local_library_inner(&state.kv);
    let mut watch_progress: Vec<WatchProgressSyncEntry> =
        load_local_progress_inner(&state.kv).into_values().collect();
    let local_watched = load_watched_keys_inner(&state.kv);
    let mut watched_items: Vec<SyncedWatchedItem> = local_watched
        .iter()
        .filter_map(|k| parse_watched_key_item(k))
        .collect();

    if let (Some(client), Some(session)) =
        (current_supabase(&state), load_session_inner(&state.kv))
    {
        client.import_session(session);
        let (lib_res, wp_res, wk_p1) = tokio::join!(
            client.pull_library(pid, 500, 0),
            client.pull_watch_progress(pid, 500),
            client.pull_watched_items(pid, 1, 500),
        );
        if let Ok(items) = lib_res {
            let _ = save_local_library_inner(&state.kv, &items);
            library = items;
        }
        if let Ok(entries) = wp_res {
            let map: HashMap<String, WatchProgressSyncEntry> = entries
                .iter()
                .map(|e| (e.progress_key.clone(), e.clone()))
                .collect();
            let _ = save_local_progress_inner(&state.kv, &map);
            watch_progress = entries;
        }
        if let Ok(mut items) = wk_p1 {
            let mut page = 2;
            let mut last_len = items.len();
            while last_len == 500 && page <= 10 {
                let Ok(next_page) = client.pull_watched_items(pid, page, 500).await else {
                    break;
                };
                last_len = next_page.len();
                items.extend(next_page);
                page += 1;
            }
            let mut key_set: HashSet<String> = local_watched.into_iter().collect();
            for it in &items {
                key_set.insert(watched_key(&it.content_id, it.season, it.episode));
            }
            let merged_keys: Vec<String> = key_set.into_iter().collect();
            let _ = save_watched_keys_inner(&state.kv, &merged_keys);
            watched_items = items;
        }
    }

    Ok(ProfileInsightsResponse {
        profile_index: pid,
        library,
        watched_items,
        watch_progress,
        followed_people: load_followed_people_inner(&state.kv),
    })
}

fn list_followed_people(state: State<'_, AppState>) -> Vec<FollowedPerson> {
    load_followed_people_inner(&state.kv)
}

fn save_followed_people(
    state: State<'_, AppState>,
    people: Vec<FollowedPerson>,
) -> Result<(), String> {
    let key = followed_people_key(&state.kv);
    let json = serde_json::to_string(&people).map_err(|e| e.to_string())?;
    state
        .kv
        .namespace("followed_people")
        .put_string(&key, Some(&json))
        .map_err(|e| e.to_string())
}

// --- LIBRARY, WATCHED & WATCH PROGRESS SYNC ---
async fn toggle_library_item(state: State<'_, AppState>, item: Value) -> Result<bool, String> {
    let payload = library_sync_payload(&item);
    let id = payload
        .get("content_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if id.is_empty() {
        return Err("Missing content_id".to_string());
    }
    let ctype = payload
        .get("content_type")
        .and_then(Value::as_str)
        .unwrap_or("movie")
        .to_string();

    let mut list = load_local_library_inner(&state.kv);
    let exists = list.iter().any(|x| {
        x.get("content_id").and_then(|v| v.as_str()) == Some(id.as_str())
            && x.get("content_type").and_then(|v| v.as_str()) == Some(ctype.as_str())
    });

    if exists {
        list.retain(|x| {
            !(x.get("content_id").and_then(|v| v.as_str()) == Some(id.as_str())
                && x.get("content_type").and_then(|v| v.as_str()) == Some(ctype.as_str()))
        });
    } else {
        list.insert(0, payload.clone());
    }
    save_local_library_inner(&state.kv, &list)?;

    if let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
        let mut delivered = false;
        if let Some(client) = current_supabase(&state) {
            client.import_session(session);
            let push_item = payload.clone();
            let del_id = id.clone();
            let del_type = ctype.clone();
            let sync_fut = async move {
                if exists {
                    let key = serde_json::json!({
                        "content_id": del_id,
                        "content_type": del_type,
                    });
                    client.delete_library_items(pid, &[key]).await
                } else {
                    client.push_library_items(pid, &[push_item]).await
                }
            };
            delivered = matches!(
                tokio::time::timeout(std::time::Duration::from_secs(6), sync_fut).await,
                Ok(Ok(()))
            );
        }
        let key = library_item_key(&id, &ctype);
        if delivered {
            clear_library_pending(&state.kv, &uid, pid, &key);
        } else {
            record_library_pending(
                &state.kv,
                &uid,
                pid,
                LibraryPendingOp {
                    delete: exists,
                    content_id: id,
                    content_type: ctype,
                    item: if exists { Value::Null } else { payload },
                },
            );
        }
    }
    Ok(!exists)
}

/// Status nativos da biblioteca (planejando/assistindo/concluído/em espera/cancelado).
/// Ficam num único mapa JSON no KV para não depender do schema do servidor da conta.
fn library_status_map(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let key = format!("map_{}", active_profile_idx(&state.kv));
    let raw = state
        .kv
        .namespace("library_status")
        .get_string(&key)
        .ok()
        .flatten()
        .unwrap_or_else(|| "{}".to_string());
    Ok(serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({})))
}

fn set_library_status(
    state: State<'_, AppState>,
    key: String,
    status: Option<String>,
) -> Result<(), String> {
    let namespace = state.kv.namespace("library_status");
    let map_key = format!("map_{}", active_profile_idx(&state.kv));
    let raw = namespace
        .get_string(&map_key)
        .ok()
        .flatten()
        .unwrap_or_else(|| "{}".to_string());
    let mut map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default();
    match status {
        Some(value) if !value.trim().is_empty() => {
            map.insert(key, serde_json::Value::String(value.trim().to_string()));
        }
        _ => {
            map.remove(&key);
        }
    }
    let payload = serde_json::Value::Object(map).to_string();
    namespace
        .put_string(&map_key, Some(payload.as_str()))
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn sync_account_id(session: &SupabaseSession) -> String {
    session
        .user
        .as_ref()
        .map(|u| u.id.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "account".to_string())
}

fn sync_flag_get(kv: &KvStore, uid: &str, pid: i32, name: &str) -> bool {
    kv.namespace("sync_state")
        .get_bool(&format!("{name}_{pid}_{uid}"))
        .ok()
        .flatten()
        .unwrap_or(false)
}

fn sync_flag_set(kv: &KvStore, uid: &str, pid: i32, name: &str, value: bool) {
    let _ = kv
        .namespace("sync_state")
        .put_bool(&format!("{name}_{pid}_{uid}"), value);
}

/// Keeps local sync stores from leaking into another account. A different
/// signed-in user starts from an empty local store; the first account keeps
/// existing guest/pre-update local data so it can be migrated to the cloud.
pub(crate) fn ensure_sync_account(kv: &KvStore, uid: &str) -> bool {
    let uid = uid.trim();
    if uid.is_empty() {
        return false;
    }
    let ns = kv.namespace("sync_state");
    let current = ns.get_string("owner_uid").ok().flatten();
    if current.as_deref() == Some(uid) {
        return false;
    }
    let switched = current.is_some();
    if switched {
        let _ = kv.namespace("watched").remove("keys_json");
        let _ = kv.namespace("library").remove("items_json");
        let _ = kv.namespace("watch_progress").remove("entries_json");
        let _ = kv.namespace("addons").remove("installed_json");
        let _ = ns.clear();
    }
    let _ = ns.put_string("owner_uid", Some(uid));
    switched
}

fn load_watched_sync_state(kv: &KvStore, uid: &str, pid: i32) -> WatchedSyncState {
    kv.namespace("sync_state")
        .get_string(&format!("watched_{pid}_{uid}"))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_watched_sync_state(kv: &KvStore, uid: &str, pid: i32, st: &WatchedSyncState) {
    if let Ok(json) = serde_json::to_string(st) {
        let _ = kv
            .namespace("sync_state")
            .put_string(&format!("watched_{pid}_{uid}"), Some(&json));
    }
}

fn load_watched_pending(kv: &KvStore, uid: &str, pid: i32) -> Vec<WatchedPendingOp> {
    kv.namespace("sync_state")
        .get_string(&format!("watched_pending_{pid}_{uid}"))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_watched_pending(kv: &KvStore, uid: &str, pid: i32, ops: &[WatchedPendingOp]) {
    let key = format!("watched_pending_{pid}_{uid}");
    let ns = kv.namespace("sync_state");
    if ops.is_empty() {
        let _ = ns.remove(&key);
    } else if let Ok(json) = serde_json::to_string(ops) {
        let _ = ns.put_string(&key, Some(&json));
    }
}

fn record_watched_pending(kv: &KvStore, uid: &str, pid: i32, op: WatchedPendingOp) {
    let mut ops = load_watched_pending(kv, uid, pid);
    let key = watched_key(&op.content_id, op.season, op.episode);
    ops.retain(|o| watched_key(&o.content_id, o.season, o.episode) != key);
    ops.push(op);
    save_watched_pending(kv, uid, pid, &ops);
}

fn clear_watched_pending(kv: &KvStore, uid: &str, pid: i32, key: &str) {
    let mut ops = load_watched_pending(kv, uid, pid);
    let before = ops.len();
    ops.retain(|o| watched_key(&o.content_id, o.season, o.episode) != key);
    if ops.len() != before {
        save_watched_pending(kv, uid, pid, &ops);
    }
}

fn library_item_key(content_id: &str, content_type: &str) -> String {
    format!("{content_type}|{content_id}")
}

fn load_library_pending(kv: &KvStore, uid: &str, pid: i32) -> Vec<LibraryPendingOp> {
    kv.namespace("sync_state")
        .get_string(&format!("library_pending_{pid}_{uid}"))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_library_pending(kv: &KvStore, uid: &str, pid: i32, ops: &[LibraryPendingOp]) {
    let key = format!("library_pending_{pid}_{uid}");
    let ns = kv.namespace("sync_state");
    if ops.is_empty() {
        let _ = ns.remove(&key);
    } else if let Ok(json) = serde_json::to_string(ops) {
        let _ = ns.put_string(&key, Some(&json));
    }
}

fn record_library_pending(kv: &KvStore, uid: &str, pid: i32, op: LibraryPendingOp) {
    let mut ops = load_library_pending(kv, uid, pid);
    let key = library_item_key(&op.content_id, &op.content_type);
    ops.retain(|o| library_item_key(&o.content_id, &o.content_type) != key);
    ops.push(op);
    save_library_pending(kv, uid, pid, &ops);
}

fn clear_library_pending(kv: &KvStore, uid: &str, pid: i32, key: &str) {
    let mut ops = load_library_pending(kv, uid, pid);
    let before = ops.len();
    ops.retain(|o| library_item_key(&o.content_id, &o.content_type) != key);
    if ops.len() != before {
        save_library_pending(kv, uid, pid, &ops);
    }
}

fn apply_library_pending_overlay(items: &mut Vec<Value>, pending: &[LibraryPendingOp]) {
    for op in pending {
        let key = library_item_key(&op.content_id, &op.content_type);
        items.retain(|x| {
            let id = x
                .get("content_id")
                .or_else(|| x.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let ct = x
                .get("content_type")
                .or_else(|| x.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("movie");
            library_item_key(id.trim(), ct.trim()) != key
        });
        if !op.delete && op.item.is_object() {
            items.insert(0, op.item.clone());
        }
    }
}

fn apply_watched_delta_events(
    keys: &mut HashSet<String>,
    events: &[SyncedWatchedDeltaEvent],
) -> bool {
    let mut changed = false;
    for ev in events {
        let key = watched_key(&ev.content_id, ev.season, ev.episode);
        match ev.operation.to_ascii_lowercase().as_str() {
            "upsert" => changed |= keys.insert(key),
            "delete" => changed |= keys.remove(&key),
            _ => {}
        }
    }
    changed
}

fn apply_watched_pending_overlay(
    keys: &mut HashSet<String>,
    pending: &[WatchedPendingOp],
) -> bool {
    let mut changed = false;
    for op in pending {
        let key = watched_key(&op.content_id, op.season, op.episode);
        if op.delete {
            changed |= keys.remove(&key);
        } else {
            changed |= keys.insert(key);
        }
    }
    changed
}

fn save_watched_key_set(kv: &KvStore, keys: &HashSet<String>) -> Result<(), String> {
    let mut list: Vec<String> = keys.iter().cloned().collect();
    list.sort();
    save_watched_keys_inner(kv, &list)
}

fn progress_entry_differs(a: &WatchProgressSyncEntry, b: &WatchProgressSyncEntry) -> bool {
    a.content_id != b.content_id
        || a.content_type != b.content_type
        || a.video_id != b.video_id
        || a.season != b.season
        || a.episode != b.episode
        || a.position != b.position
        || a.duration != b.duration
        || a.last_watched != b.last_watched
}

fn progress_key_of(entry: &WatchProgressSyncEntry) -> String {
    if entry.progress_key.is_empty() {
        entry.video_id.clone()
    } else {
        entry.progress_key.clone()
    }
}

fn merge_cloud_progress_into_local(kv: &KvStore, cloud: &[WatchProgressSyncEntry]) -> bool {
    let mut local = load_local_progress_inner(kv);
    let mut changed = false;
    for entry in cloud {
        let pkey = progress_key_of(entry);
        if pkey.is_empty() {
            continue;
        }
        let mut stored = entry.clone();
        stored.progress_key = pkey.clone();
        let (replace, differs) = match local.get(&pkey) {
            Some(cur) => (
                stored.last_watched >= cur.last_watched,
                progress_entry_differs(cur, &stored),
            ),
            None => (true, true),
        };
        if replace && differs {
            local.insert(pkey, stored);
            changed = true;
        }
    }
    if changed && save_local_progress_inner(kv, &local).is_err() {
        return false;
    }
    changed
}

/// Replaces the local map with a complete cloud list plus pending local
/// operations, so deletions from other devices take effect too.
fn replace_local_progress_with_cloud(
    kv: &KvStore,
    cloud: &[WatchProgressSyncEntry],
    pending: &[ProgressPendingOp],
) -> bool {
    let old = load_local_progress_inner(kv);
    let mut next: HashMap<String, WatchProgressSyncEntry> = HashMap::new();
    for entry in cloud {
        let pkey = progress_key_of(entry);
        if pkey.is_empty() {
            continue;
        }
        let mut stored = entry.clone();
        stored.progress_key = pkey.clone();
        next.insert(pkey, stored);
    }
    for op in pending {
        if op.delete {
            next.remove(&op.progress_key);
        } else if let Some(entry) = &op.entry {
            let mut stored = entry.clone();
            if stored.progress_key.is_empty() {
                stored.progress_key = op.progress_key.clone();
            }
            next.insert(op.progress_key.clone(), stored);
        }
    }
    let same = old.len() == next.len()
        && old
            .iter()
            .all(|(k, v)| next.get(k).is_some_and(|n| !progress_entry_differs(v, n)));
    if same {
        return false;
    }
    save_local_progress_inner(kv, &next).is_ok()
}

fn load_progress_pending(kv: &KvStore, uid: &str, pid: i32) -> Vec<ProgressPendingOp> {
    kv.namespace("sync_state")
        .get_string(&format!("progress_pending_{pid}_{uid}"))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_progress_pending(kv: &KvStore, uid: &str, pid: i32, ops: &[ProgressPendingOp]) {
    let key = format!("progress_pending_{pid}_{uid}");
    let ns = kv.namespace("sync_state");
    if ops.is_empty() {
        let _ = ns.remove(&key);
    } else if let Ok(json) = serde_json::to_string(ops) {
        let _ = ns.put_string(&key, Some(&json));
    }
}

fn record_progress_pending(kv: &KvStore, uid: &str, pid: i32, op: ProgressPendingOp) {
    let mut ops = load_progress_pending(kv, uid, pid);
    ops.retain(|o| o.progress_key != op.progress_key);
    ops.push(op);
    save_progress_pending(kv, uid, pid, &ops);
}

fn clear_progress_pending_up_to(kv: &KvStore, uid: &str, pid: i32, key: &str, at: i64) {
    let mut ops = load_progress_pending(kv, uid, pid);
    let before = ops.len();
    ops.retain(|o| !(o.progress_key == key && o.at <= at));
    if ops.len() != before {
        save_progress_pending(kv, uid, pid, &ops);
    }
}

async fn flush_progress_pending(
    client: &SupabaseClient,
    kv: &KvStore,
    pid: i32,
    uid: &str,
) -> Vec<ProgressPendingOp> {
    let ops = load_progress_pending(kv, uid, pid);
    for op in ops {
        let ok = if op.delete {
            client
                .delete_watch_progress(pid, std::slice::from_ref(&op.progress_key))
                .await
                .is_ok()
        } else if let Some(entry) = &op.entry {
            client
                .push_watch_progress(pid, std::slice::from_ref(entry))
                .await
                .is_ok()
        } else {
            true
        };
        if ok {
            clear_progress_pending_up_to(kv, uid, pid, &op.progress_key, op.at);
        }
    }
    load_progress_pending(kv, uid, pid)
}

fn opt_json_string(item: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| item.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn library_sync_payload(item: &Value) -> Value {
    let content_id = opt_json_string(item, &["content_id", "id"]).unwrap_or_default();
    let content_type = opt_json_string(item, &["content_type", "type"])
        .unwrap_or_else(|| "movie".to_string());
    let name = opt_json_string(item, &["name", "title"]).unwrap_or_default();
    let poster = opt_json_string(item, &["poster", "poster_url", "image"]);
    let poster_shape = opt_json_string(item, &["poster_shape", "posterShape"])
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "POSTER".to_string());
    let background = opt_json_string(item, &["background", "banner"]);
    let logo = opt_json_string(item, &["logo"]);
    let description = opt_json_string(item, &["description"]);
    let release_info = opt_json_string(item, &["release_info", "releaseInfo"]);
    let imdb_rating = item
        .get("imdb_rating")
        .or_else(|| item.get("imdbRating"))
        .and_then(|v| match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        });
    let genres: Vec<String> = item
        .get("genres")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let addon_base_url = opt_json_string(item, &["addon_base_url", "addonBaseUrl"]);
    let added_at = item
        .get("added_at")
        .and_then(Value::as_i64)
        .unwrap_or_else(now_unix_ms);
    serde_json::json!({
        "content_id": content_id,
        "content_type": content_type,
        "name": name,
        "poster": poster,
        "poster_shape": poster_shape,
        "background": background,
        "logo": logo,
        "description": description,
        "release_info": release_info,
        "imdb_rating": imdb_rating,
        "genres": genres,
        "addon_base_url": addon_base_url,
        "added_at": added_at,
    })
}

async fn flush_watched_pending(
    client: &SupabaseClient,
    kv: &KvStore,
    pid: i32,
    uid: &str,
) -> Vec<WatchedPendingOp> {
    let ops = load_watched_pending(kv, uid, pid);
    if ops.is_empty() {
        return ops;
    }
    let mut deletes = Vec::new();
    let mut pushes = Vec::new();
    for op in ops {
        if op.delete {
            deletes.push(op);
        } else {
            pushes.push(op);
        }
    }
    let mut remaining = Vec::new();
    if !deletes.is_empty() {
        let keys: Vec<Value> = deletes
            .iter()
            .map(|op| {
                serde_json::json!({
                    "content_id": op.content_id,
                    "season": op.season,
                    "episode": op.episode,
                })
            })
            .collect();
        if client.delete_watched_items(pid, &keys).await.is_err() {
            remaining.extend(deletes);
        }
    }
    if !pushes.is_empty() {
        let items: Vec<SyncedWatchedItem> = pushes
            .iter()
            .map(|op| SyncedWatchedItem {
                content_id: op.content_id.clone(),
                content_type: op.content_type.clone(),
                title: op.title.clone(),
                season: op.season,
                episode: op.episode,
                watched_at: op.watched_at,
            })
            .collect();
        if client.push_watched_items(pid, &items).await.is_err() {
            remaining.extend(pushes);
        }
    }
    save_watched_pending(kv, uid, pid, &remaining);
    remaining
}

async fn flush_library_pending(
    client: &SupabaseClient,
    kv: &KvStore,
    pid: i32,
    uid: &str,
) -> Vec<LibraryPendingOp> {
    let ops = load_library_pending(kv, uid, pid);
    if ops.is_empty() {
        return ops;
    }
    let mut deletes = Vec::new();
    let mut pushes = Vec::new();
    for op in ops {
        if op.delete {
            deletes.push(op);
        } else {
            pushes.push(op);
        }
    }
    let mut remaining = Vec::new();
    if !deletes.is_empty() {
        let keys: Vec<Value> = deletes
            .iter()
            .map(|op| {
                serde_json::json!({
                    "content_id": op.content_id,
                    "content_type": op.content_type,
                })
            })
            .collect();
        if client.delete_library_items(pid, &keys).await.is_err() {
            remaining.extend(deletes);
        }
    }
    if !pushes.is_empty() {
        let items: Vec<Value> = pushes.iter().map(|op| op.item.clone()).collect();
        if client.push_library_items(pid, &items).await.is_err() {
            remaining.extend(pushes);
        }
    }
    save_library_pending(kv, uid, pid, &remaining);
    remaining
}

async fn sync_watched_keys_with_cloud(
    kv: &KvStore,
    client: &SupabaseClient,
    pid: i32,
    uid: &str,
) -> Result<Vec<String>, String> {
    let mut keys: HashSet<String> = load_watched_keys_inner(kv).into_iter().collect();
    let pending = flush_watched_pending(client, kv, pid, uid).await;
    let state = load_watched_sync_state(kv, uid, pid);
    let saved_cursor = state.cursor;

    if state.initialized && saved_cursor > 0 {
        let mut cursor = saved_cursor;
        let mut cursor_changed = false;
        let mut keys_changed = false;
        for _ in 0..WATCHED_SYNC_MAX_PAGES {
            let events = client
                .pull_watched_items_delta(pid, cursor, WATCHED_DELTA_PAGE_SIZE)
                .await
                .map_err(|e| e.to_string())?;
            if events.is_empty() {
                break;
            }
            let full_page = events.len() >= WATCHED_DELTA_PAGE_SIZE as usize;
            keys_changed |= apply_watched_delta_events(&mut keys, &events);
            let page_max = events.iter().map(|e| e.event_id).max().unwrap_or(cursor);
            if page_max <= cursor {
                break;
            }
            cursor = page_max;
            cursor_changed = true;
            if !full_page {
                break;
            }
        }
        keys_changed |= apply_watched_pending_overlay(&mut keys, &pending);
        if keys_changed {
            save_watched_key_set(kv, &keys)?;
        }
        if cursor_changed {
            save_watched_sync_state(
                kv,
                uid,
                pid,
                &WatchedSyncState {
                    cursor,
                    initialized: true,
                },
            );
        }
    } else {
        let cursor_before = client.watched_delta_cursor(pid).await.ok();
        let mut server_keys = HashSet::new();
        let mut complete = false;
        for page in 1..=WATCHED_SYNC_MAX_PAGES as i32 {
            let items = client
                .pull_watched_items(pid, page, WATCHED_PULL_PAGE_SIZE)
                .await
                .map_err(|e| e.to_string())?;
            let full_page = items.len() >= WATCHED_PULL_PAGE_SIZE as usize;
            for it in items {
                server_keys.insert(watched_key(&it.content_id, it.season, it.episode));
            }
            if !full_page {
                complete = true;
                break;
            }
        }
        if !complete {
            return Err("watched pagination limit reached".to_string());
        }
        if server_keys.is_empty() && !keys.is_empty() {
            // First sync against an empty cloud account: keep the local set
            // and upload it instead of wiping it.
            apply_watched_pending_overlay(&mut keys, &pending);
            let items: Vec<SyncedWatchedItem> = keys
                .iter()
                .filter_map(|k| parse_watched_key_item(k))
                .collect();
            if !items.is_empty() {
                client
                    .push_watched_items(pid, &items)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            save_watched_key_set(kv, &keys)?;
        } else {
            let keys_changed = server_keys != keys;
            keys = server_keys;
            let overlay_changed = apply_watched_pending_overlay(&mut keys, &pending);
            if keys_changed || overlay_changed {
                save_watched_key_set(kv, &keys)?;
            }
        }
        if let Some(cursor) = cursor_before {
            save_watched_sync_state(
                kv,
                uid,
                pid,
                &WatchedSyncState {
                    cursor,
                    initialized: true,
                },
            );
        }
    }

    let mut out: Vec<String> = keys.into_iter().collect();
    out.sort();
    Ok(out)
}

async fn list_watched_keys(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    if let (Some(client), Some(session)) = (current_supabase(&state), load_session_inner(&state.kv))
    {
        let uid = sync_account_id(&session);
        client.import_session(session);
        let pid = active_profile_idx(&state.kv);
        match sync_watched_keys_with_cloud(&state.kv, &client, pid, &uid).await {
            Ok(keys) => return Ok(keys),
            Err(err) => tracing::warn!("Watched sync failed: {err}"),
        }
    }
    Ok(load_watched_keys_inner(&state.kv))
}

async fn toggle_watched_item(
    state: State<'_, AppState>,
    content_id: String,
    content_type: String,
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
) -> Result<bool, String> {
    let key = watched_key(&content_id, season, episode);
    let mut keys = load_watched_keys_inner(&state.kv);
    let was_watched = keys.iter().any(|k| k == &key);
    if was_watched {
        keys.retain(|k| k != &key);
    } else {
        keys.push(key.clone());
    }
    save_watched_keys_inner(&state.kv, &keys)?;

    if let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
        let now_ms = now_unix_ms();
        let pending_op = WatchedPendingOp {
            delete: was_watched,
            content_id: content_id.clone(),
            content_type: content_type.clone(),
            title: title.clone(),
            season,
            episode,
            watched_at: now_ms,
        };
        let mut delivered = false;
        if let Some(client) = current_supabase(&state) {
            client.import_session(session);
            let sync_fut = async move {
                if was_watched {
                    let del = serde_json::json!({
                        "content_id": content_id,
                        "season": season,
                        "episode": episode,
                    });
                    client.delete_watched_items(pid, &[del]).await
                } else {
                    let row = SyncedWatchedItem {
                        content_id,
                        content_type,
                        title,
                        season,
                        episode,
                        watched_at: now_ms,
                    };
                    client.push_watched_items(pid, &[row]).await
                }
            };
            delivered = matches!(
                tokio::time::timeout(std::time::Duration::from_secs(6), sync_fut).await,
                Ok(Ok(()))
            );
        }
        if delivered {
            clear_watched_pending(&state.kv, &uid, pid, &key);
        } else {
            record_watched_pending(&state.kv, &uid, pid, pending_op);
        }
    }
    Ok(!was_watched)
}

fn upsert_watch_progress(
    state: State<'_, AppState>,
    entry: WatchProgressSyncEntry,
    sync_remote: bool,
) -> Result<(), String> {
    let mut map = load_local_progress_inner(&state.kv);
    let pkey = if entry.progress_key.is_empty() {
        entry.video_id.clone()
    } else {
        entry.progress_key.clone()
    };
    let mut stored = entry.clone();
    stored.progress_key = pkey.clone();
    map.insert(pkey, stored.clone());
    save_local_progress_inner(&state.kv, &map)?;

    if sync_remote && let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
        let at = now_unix_ms();
        let pkey = stored.progress_key.clone();
        record_progress_pending(
            &state.kv,
            &uid,
            pid,
            ProgressPendingOp {
                delete: false,
                progress_key: pkey.clone(),
                entry: Some(stored.clone()),
                at,
            },
        );
        if let Some(client) = current_supabase(&state) {
            let kv = state.kv.clone();
            tokio::spawn(async move {
                client.import_session(session);
                if client.push_watch_progress(pid, &[stored]).await.is_ok() {
                    clear_progress_pending_up_to(&kv, &uid, pid, &pkey, at);
                }
            });
        }
    }
    Ok(())
}

fn remove_watch_progress(
    state: State<'_, AppState>,
    progress_key: String,
) -> Result<(), String> {
    let mut map = load_local_progress_inner(&state.kv);
    map.remove(&progress_key);
    save_local_progress_inner(&state.kv, &map)?;
    if let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
        let at = now_unix_ms();
        record_progress_pending(
            &state.kv,
            &uid,
            pid,
            ProgressPendingOp {
                delete: true,
                progress_key: progress_key.clone(),
                entry: None,
                at,
            },
        );
        if let Some(client) = current_supabase(&state) {
            let kv = state.kv.clone();
            tokio::spawn(async move {
                client.import_session(session);
                if client
                    .delete_watch_progress(pid, std::slice::from_ref(&progress_key))
                    .await
                    .is_ok()
                {
                    clear_progress_pending_up_to(&kv, &uid, pid, &progress_key, at);
                }
            });
        }
    }
    Ok(())
}

fn clear_continue_watching_cache(state: State<'_, AppState>) -> Result<(), String> {
    state
        .kv
        .namespace("watch_progress")
        .remove("entries_json")
        .map_err(|e| e.to_string())
}

async fn run_js_plugin(
    state: State<'_, AppState>,
    code: String,
    tmdb_id: String,
    media_type: String,
    season: Option<i32>,
    episode: Option<i32>,
) -> Result<Vec<PluginStreamResult>, String> {
    let settings = load_settings_inner(&state.kv);
    PluginRuntime::execute_plugin(
        code,
        "desktop_sandbox".to_string(),
        "{}".to_string(),
        settings.tmdb_api_key,
        PluginCallArgs {
            tmdb_id,
            media_type,
            season,
            episode,
        },
    )
    .await
    .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
fn player_play_native(
    url: String,
    headers: Option<HashMap<String, String>>,
    start_secs: Option<f64>,
    anime: bool,
    audio_url: Option<String>,
    host_hwnd: isize,
    video_w: u32,
    video_h: u32,
) -> Result<String, String> {
    let state = crate::bridge::app_state();
    let clean_url = url.trim().to_string();
    if clean_url.is_empty() {
        return Err("Empty stream URL.".to_string());
    }
    let settings = load_settings_inner(&state.kv);
    let options = video_options_for(&settings, anime, &state.paths.cache_dir)?;
    let audio_url = audio_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if settings.external_player_enabled {
        return launch_mpv_external(&state, &clean_url, headers, &options, audio_url);
    }

    let rect = ViewportRect {
        x: 0,
        y: 0,
        w: video_w.max(16),
        h: video_h.max(16),
    };
    let res = state.player.play(
        app_handle(),
        host_hwnd,
        &clean_url,
        headers.clone(),
        rect,
        start_secs,
        &options,
        audio_url,
    );
    match res {
        Ok(_) => {
            let _ = state.player.apply_subtitle_style(&settings.subtitle_style);
            Ok("embedded".to_string())
        }
        Err(embed_err) => {
            tracing::error!("Embedded libmpv unavailable ({embed_err}); falling back to external mpv");
            launch_mpv_external(&state, &clean_url, headers, &options, audio_url)
        }
    }
}

fn player_set_bounds_native(x: i32, y: i32, w: u32, h: u32) {
    crate::bridge::state_ref().player.set_bounds(x, y, w, h);
}

fn player_child_hwnd() -> Option<isize> {
    crate::bridge::state_ref().player.child_hwnd()
}

fn player_focus_video() {
    crate::bridge::state_ref().player.focus_video();
}

fn player_ui_event(event_type: String, value: f64) {
    let state = crate::bridge::app_state();
    let is_back = event_type == "back";
    state.player.handle_ui_action(&event_type, value);
    let _ = app_handle().emit(
        "player:ui_event",
        PlayerUiEventPayload { event_type, value },
    );
    #[cfg(target_os = "windows")]
    if is_back {
        crate::ui_native::focus_main_window();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = is_back;
}

fn player_set_paused(state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    state.player.set_paused(paused)
}

fn player_seek(state: State<'_, AppState>, secs: f64) -> Result<(), String> {
    state.player.seek_absolute(secs)
}

fn player_set_volume(state: State<'_, AppState>, volume: f64) -> Result<(), String> {
    state.player.set_volume(volume)
}

fn player_set_speed(state: State<'_, AppState>, speed: f64) -> Result<(), String> {
    state.player.set_speed(speed)
}

fn player_set_resize_mode(state: State<'_, AppState>, mode: usize) -> Result<(), String> {
    state.player.set_resize_mode(mode)
}

fn player_set_audio(state: State<'_, AppState>, aid: String) -> Result<(), String> {
    state.player.set_audio_track(&aid)
}

fn player_set_subtitle(state: State<'_, AppState>, sid: String) -> Result<(), String> {
    state.player.set_subtitle_track(&sid)
}

fn player_add_subtitle_url(state: State<'_, AppState>, url: String) -> Result<(), String> {
    state.player.add_subtitle_url(&url)
}

fn player_clear_external_subtitles(state: State<'_, AppState>) -> Result<(), String> {
    state.player.clear_external_subtitles()
}

fn player_set_subtitle_visible(state: State<'_, AppState>, visible: bool) -> Result<(), String> {
    state.player.set_subtitle_visible(visible)
}

fn player_set_subtitle_delay(state: State<'_, AppState>, delay_ms: i64) -> Result<(), String> {
    state.player.set_subtitle_delay_ms(delay_ms)
}

fn player_apply_subtitle_style(
    state: State<'_, AppState>,
    style: SubtitleStylePayload,
) -> Result<(), String> {
    state.player.apply_subtitle_style(&style)
}

async fn player_fetch_addon_subtitles(
    state: State<'_, AppState>,
    media_type: String,
    id: String,
    stream_url: Option<String>,
) -> Result<Vec<AddonSubtitle>, String> {
    let addons = load_addons_inner(&state.kv)?;
    let http = state.addons_http.clone();
    let hash_info = match stream_url.as_deref() {
        Some(url) => http.compute_opensubtitles_hash(url).await,
        None => None,
    };
    let extra = hash_info.map(|(h, size)| format!("videoHash={h}&videoSize={size}"));

    let mut handles = Vec::new();
    for addon in addons.into_iter().filter(|a| a.enabled) {
        if addon
            .manifest
            .subtitles_resource_name(&media_type, &id)
            .is_none()
        {
            continue;
        }
        let hc = http.clone();
        let m = addon.manifest;
        let mt = media_type.clone();
        let vid = id.clone();
        let ex = extra.clone();
        handles.push(tokio::spawn(async move {
            hc.fetch_subtitles(&m, &mt, &vid, ex.as_deref())
                .await
                .unwrap_or_default()
        }));
    }

    let mut out = Vec::new();
    for h in handles {
        if let Ok(subs) = h.await {
            out.extend(subs);
        }
    }
    Ok(out)
}

fn player_set_reference_track(state: State<'_, AppState>, sid: Option<i64>) -> Result<(), String> {
    state.player.set_reference_track(sid)
}

async fn player_load_subtitle_cues(state: State<'_, AppState>, url: String) -> Result<Vec<SubtitleCueItem>, String> {
    let text = state
        .addons_http
        .fetch_subtitle_text(&url)
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_subtitle_cues(&text))
}

#[allow(clippy::too_many_arguments)]
async fn player_resolve_skip_intervals(
    state: State<'_, AppState>,
    video_id: String,
    tmdb_id: Option<String>,
    media_type: String,
    season: Option<i32>,
    episode: Option<i32>,
    chapters: Vec<SkipChapter>,
) -> Result<Vec<SkipInterval>, String> {
    let settings = load_settings_inner(&state.kv);
    if !settings.skip_intro_enabled {
        return Ok(Vec::new());
    }
    let chap_intervals = skip::chapters_to_skip_intervals(&chapters);
    Ok(resolve_skip_intervals(
        &video_id,
        tmdb_id.as_deref(),
        &media_type,
        season,
        episode,
        &settings.introdb_url,
        &settings.tmdb_api_key,
        settings.aniskip_enabled,
        chap_intervals,
    )
    .await)
}

async fn player_submit_intro(
    state: State<'_, AppState>,
    video_id: String,
    season: Option<i32>,
    episode: Option<i32>,
    start_sec: f64,
    end_sec: f64,
    segment_type: String,
) -> Result<(), String> {
    let settings = load_settings_inner(&state.kv);
    submit_introdb_segment(
        &settings.introdb_url,
        &settings.introdb_api_key,
        &video_id,
        season,
        episode,
        start_sec,
        end_sec,
        &segment_type,
    )
    .await
}

fn player_stop_native() -> Result<(), String> {
    crate::bridge::state_ref().player.stop();
    #[cfg(target_os = "windows")]
    crate::ui_native::focus_main_window();
    Ok(())
}

fn launch_mpv_external(
    state: &AppState,
    clean_url: &str,
    headers: Option<HashMap<String, String>>,
    options: &video_options::VideoOptions,
    audio_url: Option<&str>,
) -> Result<String, String> {
    let settings = load_settings_inner(&state.kv);
    let mpv_bin = resolve_mpv_binary(&settings.mpv_path);
    let mut cmd = Command::new(&mpv_bin);
    cmd.arg("--force-window=yes");
    for (name, value) in &options.options {
        cmd.arg(format!("--{name}={value}"));
    }
    for (name, value) in options.buffer_options() {
        cmd.arg(format!("--{name}={value}"));
    }
    #[cfg(target_os = "windows")]
    if let Some(ref adapter) = options.gpu_adapter {
        cmd.arg(format!("--d3d11-adapter={adapter}"));
    }
    // O mpv externo não observa a resolução: recebe o upscaler como antes.
    if let Some(plan) = options.upscale {
        cmd.arg(format!("--scale={}", plan.scaler));
        cmd.arg(format!("--cscale={}", plan.scaler));
        cmd.arg("--sigmoid-upscaling=yes");
    }
    if let Some(ref alang) = options.alang {
        cmd.arg(format!("--alang={alang}"));
    }
    if let Some(ref slang) = options.slang {
        cmd.arg(format!("--slang={slang}"));
    }
    if let Some(path) = &options.config {
        cmd.arg(format!("--include={}", path.display()));
    }
    if let Some(hdrs) = headers
        && let Some(arg_val) = player::format_external_mpv_header_fields(&hdrs)
    {
        cmd.arg(format!("--http-header-fields={arg_val}"));
    }
    if let Some(audio) = audio_url {
        cmd.arg(format!("--audio-file={audio}"));
    }
    cmd.arg("--").arg(clean_url);
    cmd.spawn()
        .map(|child| format!("external:{mpv_bin}:{}", child.id()))
        .map_err(|e| format!("Failed to open '{mpv_bin}': {e}"))
}

fn launch_mpv(
    state: State<'_, AppState>,
    url: String,
    anime: Option<bool>,
    headers: Option<HashMap<String, String>>,
    audio_url: Option<String>,
) -> Result<String, String> {
    let clean_url = url.trim();
    if clean_url.is_empty() {
        return Err("Empty stream URL.".to_string());
    }
    let settings = load_settings_inner(&state.kv);
    let options = video_options_for(&settings, anime.unwrap_or(false), &state.paths.cache_dir)?;
    let audio_url = audio_url.as_deref().map(str::trim).filter(|value| !value.is_empty());
    launch_mpv_external(&state, clean_url, headers, &options, audio_url)
}

async fn complete_auth_session(
    state: &AppState,
    client: &SupabaseClient,
    session: SupabaseSession,
) -> Result<AuthStatusResponse, String> {
    let auth_ns = state.kv.namespace("auth");
    let json = serde_json::to_string(&session).map_err(|e| e.to_string())?;
    auth_ns
        .put_string("session_json", Some(&json))
        .map_err(|e| e.to_string())?;
    auth_ns.put_bool("is_guest", false).map_err(|e| e.to_string())?;

    let profiles = client.pull_profiles().await.unwrap_or_default();
    save_profiles_inner(&state.kv, &profiles)?;
    let first_idx = profiles.first().map(|p| p.profile_index).unwrap_or(1);
    state
        .kv
        .namespace("profiles")
        .put_int("active_index", i64::from(first_idx))
        .map_err(|e| e.to_string())?;

    let server = load_server_config_inner(&state.kv);
    let user = session.user.clone();
    Ok(AuthStatusResponse {
        signed_in: true,
        is_guest: false,
        email: user.as_ref().and_then(|u| u.email.clone()),
        user_id: user.as_ref().map(|u| u.id.clone()),
        server,
        profiles,
        active_profile_index: first_idx,
    })
}

fn default_guest_profile() -> NuvioProfile {
    NuvioProfile {
        id: "guest-1".to_string(),
        user_id: "guest".to_string(),
        profile_index: 1,
        name: "Local".to_string(),
        avatar_color_hex: "#E8A91C".to_string(),
        avatar_id: None,
        avatar_url: None,
        profile_background_id: None,
        profile_background_url: None,
        uses_primary_addons: false,
        uses_primary_plugins: false,
        pin_enabled: false,
    }
}

fn ensure_manifest_suffix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (base, query) = match trimmed.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (trimmed, None),
    };
    let clean_base = base.trim_end_matches('/');
    let with_manifest = if clean_base.ends_with("/manifest.json") {
        clean_base.to_string()
    } else {
        format!("{clean_base}/manifest.json")
    };
    match query {
        Some(q) if !q.is_empty() => format!("{with_manifest}?{q}"),
        _ => with_manifest,
    }
}

fn url_encode_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn format_supabase_err(err: nuvio_core::supabase::SupabaseError) -> String {
    match err {
        nuvio_core::supabase::SupabaseError::Api { status, body } => {
            if let Ok(val) = serde_json::from_str::<Value>(&body)
                && let Some(msg) = val
                    .get("error_description")
                    .or_else(|| val.get("msg"))
                    .or_else(|| val.get("message"))
                    .and_then(|v| v.as_str())
            {
                return msg.to_string();
            }
            format!("HTTP {status}: {body}")
        }
        other => other.to_string(),
    }
}

fn load_session_inner(kv: &KvStore) -> Option<SupabaseSession> {
    kv.namespace("auth")
        .get_string("session_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

fn load_server_config_inner(kv: &KvStore) -> Option<ServerConfigState> {
    kv.namespace("server")
        .get_string("config_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

fn save_server_config_inner(kv: &KvStore, cfg: &ServerConfigState) -> Result<(), String> {
    let json = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
    kv.namespace("server")
        .put_string("config_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn load_profiles_inner(kv: &KvStore) -> Vec<NuvioProfile> {
    kv.namespace("profiles")
        .get_string("list_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_profiles_inner(kv: &KvStore, profiles: &[NuvioProfile]) -> Result<(), String> {
    let json = serde_json::to_string(profiles).map_err(|e| e.to_string())?;
    kv.namespace("profiles")
        .put_string("list_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn profile_settings_key(kv: &KvStore) -> String {
    let user = load_session_inner(kv)
        .and_then(|session| session.user)
        .map(|user| user.id)
        .unwrap_or_else(|| "guest".into());
    format!("config/{user}/{}", active_profile_idx(kv))
}

fn load_settings_inner(kv: &KvStore) -> DesktopSettings {
    let ns = kv.namespace("desktop_settings");
    ns.get_string(&profile_settings_key(kv))
        .ok()
        .flatten()
        .or_else(|| ns.get_string("config_json").ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn load_addons_inner(kv: &KvStore) -> Result<Vec<StoredAddon>, String> {
    let raw = kv
        .namespace("addons")
        .get_string("installed_json")
        .map_err(|e| e.to_string())?;
    match raw {
        Some(json) => serde_json::from_str(&json).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

fn resolve_effective_profile_id(kv: &KvStore, profile_index: i32) -> i32 {
    load_profiles_inner(kv)
        .iter()
        .find(|p| p.profile_index == profile_index)
        .map(|p| if p.uses_primary_addons { 1 } else { p.profile_index })
        .unwrap_or(profile_index)
}

fn load_cached_manifest(kv: &KvStore, manifest_url: &str) -> Option<AddonManifest> {
    kv.namespace("addon_manifests_cache")
        .get_string(manifest_url)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

fn save_cached_manifest(kv: &KvStore, manifest_url: &str, manifest: &AddonManifest) {
    if let Ok(json) = serde_json::to_string(manifest) {
        let _ = kv
            .namespace("addon_manifests_cache")
            .put_string(manifest_url, Some(&json));
    }
}

fn resolve_effective_plugins_profile_id(kv: &KvStore, profile_index: i32) -> i32 {
    load_profiles_inner(kv)
        .iter()
        .find(|p| p.profile_index == profile_index)
        .map(|p| if p.uses_primary_plugins { 1 } else { p.profile_index })
        .unwrap_or(profile_index)
}

fn active_profile_idx(kv: &KvStore) -> i32 {
    kv.namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32
}

fn resolve_effective_plugins_profile_id_active(kv: &KvStore) -> i32 {
    resolve_effective_plugins_profile_id(kv, active_profile_idx(kv))
}

fn watched_key(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}:{s}:{e}"),
        _ => content_id.to_string(),
    }
}

fn load_watched_keys_inner(kv: &KvStore) -> Vec<String> {
    kv.namespace("watched")
        .get_string("keys_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_watched_keys_inner(kv: &KvStore, keys: &[String]) -> Result<(), String> {
    let json = serde_json::to_string(keys).map_err(|e| e.to_string())?;
    kv.namespace("watched")
        .put_string("keys_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn load_local_library_inner(kv: &KvStore) -> Vec<Value> {
    kv.namespace("library")
        .get_string("items_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_local_library_inner(kv: &KvStore, items: &[Value]) -> Result<(), String> {
    let json = serde_json::to_string(items).map_err(|e| e.to_string())?;
    kv.namespace("library")
        .put_string("items_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn load_local_progress_inner(kv: &KvStore) -> HashMap<String, WatchProgressSyncEntry> {
    kv.namespace("watch_progress")
        .get_string("entries_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_local_progress_inner(
    kv: &KvStore,
    map: &HashMap<String, WatchProgressSyncEntry>,
) -> Result<(), String> {
    let json = serde_json::to_string(map).map_err(|e| e.to_string())?;
    kv.namespace("watch_progress")
        .put_string("entries_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn json_same<T: Serialize>(a: &T, b: &T) -> bool {
    match (serde_json::to_string(a), serde_json::to_string(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn addon_rows(list: &[StoredAddon]) -> Vec<SyncedAddonRow> {
    list.iter()
        .enumerate()
        .map(|(idx, item)| SyncedAddonRow {
            url: item.manifest_url.clone(),
            name: Some(item.manifest.name.clone()),
            enabled: item.enabled,
            sort_order: idx as i32,
        })
        .collect()
}

fn load_addons_pending(kv: &KvStore, uid: &str, pid: i32) -> Vec<SyncedAddonRow> {
    kv.namespace("sync_state")
        .get_string(&format!("addons_pending_{pid}_{uid}"))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_addons_pending(kv: &KvStore, uid: &str, pid: i32, rows: &[SyncedAddonRow]) {
    let key = format!("addons_pending_{pid}_{uid}");
    let ns = kv.namespace("sync_state");
    if rows.is_empty() {
        let _ = ns.remove(&key);
    } else if let Ok(json) = serde_json::to_string(rows) {
        let _ = ns.put_string(&key, Some(&json));
    }
}

fn clear_addons_pending_if_matches(
    kv: &KvStore,
    uid: &str,
    pid: i32,
    rows: &[SyncedAddonRow],
) {
    let pending = load_addons_pending(kv, uid, pid);
    if json_same(&pending, &rows.to_vec()) {
        save_addons_pending(kv, uid, pid, &[]);
    }
}

async fn resolve_cloud_addons(
    state: &AppState,
    mut rows: Vec<SyncedAddonRow>,
) -> (Vec<StoredAddon>, bool) {
    rows.sort_by_key(|r| r.sort_order);
    let local = load_addons_inner(&state.kv).unwrap_or_default();
    let mut results: Vec<Option<StoredAddon>> = vec![None; rows.len()];
    let mut missing: Vec<(usize, String, bool)> = Vec::new();

    for (idx, row) in rows.iter().enumerate() {
        let normalized_url = ensure_manifest_suffix(&row.url);
        if let Some(manifest) = load_cached_manifest(&state.kv, &normalized_url) {
            results[idx] = Some(StoredAddon {
                manifest_url: normalized_url,
                manifest,
                enabled: row.enabled,
            });
        } else if let Some(prev) = local
            .iter()
            .find(|a| ensure_manifest_suffix(&a.manifest_url) == normalized_url)
        {
            let mut item = prev.clone();
            item.manifest_url = normalized_url.clone();
            item.enabled = row.enabled;
            save_cached_manifest(&state.kv, &normalized_url, &item.manifest);
            results[idx] = Some(item);
        } else {
            missing.push((idx, normalized_url, row.enabled));
        }
    }

    if !missing.is_empty() {
        let shared_http = state.addons_http.clone();
        let mut handles = Vec::with_capacity(missing.len());
        for (idx, url, enabled) in missing {
            let http = shared_http.clone();
            handles.push(tokio::spawn(async move {
                let fetched = http.fetch_manifest(&url).await.ok();
                (idx, url, enabled, fetched)
            }));
        }
        for h in handles {
            if let Ok((idx, url, enabled, Some(manifest))) = h.await {
                save_cached_manifest(&state.kv, &url, &manifest);
                results[idx] = Some(StoredAddon {
                    manifest_url: url,
                    manifest,
                    enabled,
                });
            }
        }
    }

    let complete = results.iter().all(Option::is_some);
    (results.into_iter().flatten().collect(), complete)
}

async fn sync_addons_from_cloud(
    state: State<'_, AppState>,
) -> Result<Option<Vec<StoredAddon>>, String> {
    let (Some(client), Some(session)) =
        (current_supabase(&state), load_session_inner(&state.kv))
    else {
        return Ok(None);
    };
    let uid = sync_account_id(&session);
    client.import_session(session);
    let profile_index = active_profile_idx(&state.kv);
    let pid = resolve_effective_profile_id(&state.kv, profile_index);

    // Retry local addon edits before pulling; a failed push must not be
    // overwritten by the older cloud list.
    let pending = load_addons_pending(&state.kv, &uid, pid);
    if !pending.is_empty() {
        if client.push_addons(pid, &pending).await.is_err() {
            tracing::warn!("Failed to flush pending addons");
            return Ok(None);
        }
        save_addons_pending(&state.kv, &uid, pid, &[]);
    }

    let flag = "addons_initialized";
    let first_sync = !sync_flag_get(&state.kv, &uid, pid, flag);
    let rows = client
        .pull_addons(pid)
        .await
        .map_err(|e| e.to_string())?;
    if rows.is_empty() {
        if first_sync {
            let local = load_addons_inner(&state.kv)?;
            if !local.is_empty() {
                let payload = addon_rows(&local);
                if client.push_addons(pid, &payload).await.is_err() {
                    return Ok(None);
                }
            }
            sync_flag_set(&state.kv, &uid, pid, flag, true);
            return Ok(None);
        }
        // The list was cleared on another device.
        let local_empty = load_addons_inner(&state.kv)?.is_empty();
        if !local_empty {
            save_addons_inner(&state.kv, &[])?;
            return Ok(Some(Vec::new()));
        }
        return Ok(None);
    }
    let (synced, complete) = resolve_cloud_addons(&state, rows).await;
    if !complete {
        tracing::warn!("Could not resolve all cloud addons; keeping local list");
        return Ok(None);
    }
    save_addons_inner(&state.kv, &synced)?;
    sync_flag_set(&state.kv, &uid, pid, flag, true);
    Ok(Some(synced))
}

fn spawn_cloud_addons_sync(state: &AppState, list: &[StoredAddon]) {
    let Some(session) = load_session_inner(&state.kv) else {
        return;
    };
    let active_idx = active_profile_idx(&state.kv);
    let effective_profile_id = resolve_effective_profile_id(&state.kv, active_idx);
    let uid = sync_account_id(&session);
    let rows = addon_rows(list);
    // Queue the desired list first; a failed push is retried by the next sync.
    save_addons_pending(&state.kv, &uid, effective_profile_id, &rows);
    let Some(client) = current_supabase(state) else {
        return;
    };
    let kv = state.kv.clone();
    tokio::spawn(async move {
        client.import_session(session);
        match client.push_addons(effective_profile_id, &rows).await {
            Ok(()) => clear_addons_pending_if_matches(
                &kv,
                &uid,
                effective_profile_id,
                &rows,
            ),
            Err(err) => tracing::warn!("Failed to push addons to cloud: {err}"),
        }
    });
}

fn save_addons_inner(kv: &KvStore, list: &[StoredAddon]) -> Result<(), String> {
    for item in list {
        save_cached_manifest(kv, &item.manifest_url, &item.manifest);
    }
    let json = serde_json::to_string(list).map_err(|e| e.to_string())?;
    kv.namespace("addons")
        .put_string("installed_json", Some(&json))
        .map_err(|e| e.to_string())
}

fn resolve_mpv_binary(configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if cfg!(target_os = "windows") {
        "mpv.exe".to_string()
    } else {
        "mpv".to_string()
    }
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct GtkWalkCtx {
    is_a: unsafe extern "C" fn(*mut std::ffi::c_void, usize) -> i32,
    forall: unsafe extern "C" fn(
        *mut std::ffi::c_void,
        unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
        *mut std::ffi::c_void,
    ),
    webview_type: usize,
    container_type: usize,
    found: Vec<*mut std::ffi::c_void>,
}

#[cfg(target_os = "linux")]
unsafe extern "C" fn collect_gtk_webviews(widget: *mut std::ffi::c_void, out: *mut std::ffi::c_void) {
    let ctx = unsafe { &mut *(out as *mut GtkWalkCtx) };
    if unsafe { (ctx.is_a)(widget, ctx.webview_type) } != 0 {
        ctx.found.push(widget);
    }
    if unsafe { (ctx.is_a)(widget, ctx.container_type) } != 0 {
        unsafe { (ctx.forall)(widget, collect_gtk_webviews, out) };
    }
}

/// Switches WebKitGTK from desktop-browser page caching to lean document-viewer
/// mode so decoded poster/backdrop bitmaps do not balloon RSS toward 1 GB.
#[cfg(target_os = "linux")]
fn tune_linux_webkit_memory() {
    use std::ffi::c_void;

    #[repr(C)]
    struct GList {
        data: *mut c_void,
        next: *mut GList,
        _prev: *mut GList,
    }

    let Ok(gtk) = (unsafe { libloading::Library::new("libgtk-3.so.0") }) else {
        return;
    };
    let Ok(gobj) = (unsafe { libloading::Library::new("libgobject-2.0.so.0") }) else {
        return;
    };
    let Ok(glib) = (unsafe { libloading::Library::new("libglib-2.0.so.0") }) else {
        return;
    };
    let Ok(wk) = (unsafe { libloading::Library::new("libwebkit2gtk-4.1.so.0") }) else {
        return;
    };

    unsafe {
        let Ok(list_toplevels) = gtk.get::<unsafe extern "C" fn() -> *mut GList>(b"gtk_window_list_toplevels\0") else {
            return;
        };
        let Ok(container_type_fn) = gtk.get::<unsafe extern "C" fn() -> usize>(b"gtk_container_get_type\0") else {
            return;
        };
        let Ok(container_forall) = gtk.get::<unsafe extern "C" fn(
            *mut c_void,
            unsafe extern "C" fn(*mut c_void, *mut c_void),
            *mut c_void,
        )>(b"gtk_container_forall\0") else {
            return;
        };
        let Ok(is_a) = gobj.get::<unsafe extern "C" fn(*mut c_void, usize) -> i32>(b"g_type_check_instance_is_a\0") else {
            return;
        };
        let Ok(g_list_free) = glib.get::<unsafe extern "C" fn(*mut GList)>(b"g_list_free\0") else {
            return;
        };
        let Ok(wv_type_fn) = wk.get::<unsafe extern "C" fn() -> usize>(b"webkit_web_view_get_type\0") else {
            return;
        };
        let Ok(wv_get_ctx) = wk.get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(b"webkit_web_view_get_context\0") else {
            return;
        };
        let Ok(ctx_set_cache) = wk.get::<unsafe extern "C" fn(*mut c_void, i32)>(b"webkit_web_context_set_cache_model\0") else {
            return;
        };
        let Ok(wv_get_settings) = wk.get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(b"webkit_web_view_get_settings\0") else {
            return;
        };
        let Ok(settings_page_cache) = wk.get::<unsafe extern "C" fn(*mut c_void, i32)>(b"webkit_settings_set_enable_page_cache\0") else {
            return;
        };

        let mut ctx = GtkWalkCtx {
            is_a: *is_a,
            forall: *container_forall,
            webview_type: wv_type_fn(),
            container_type: container_type_fn(),
            found: Vec::new(),
        };

        let list = list_toplevels();
        let mut node = list;
        while !node.is_null() {
            let win = (*node).data;
            if !win.is_null() {
                collect_gtk_webviews(win, (&raw mut ctx).cast());
            }
            node = (*node).next;
        }
        g_list_free(list);

        // Enforce WebKitGTK memory pressure thresholds so the main WebKitWebProcess
        // reclaims decoded image bitmaps & JSC heap promptly instead of climbing past 1 GB.
        let pressure_fns = (
            wk.get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(b"webkit_web_context_get_website_data_manager\0").ok(),
            wk.get::<unsafe extern "C" fn() -> *mut c_void>(b"webkit_memory_pressure_settings_new\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void, u32)>(b"webkit_memory_pressure_settings_set_memory_limit\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void, f64)>(b"webkit_memory_pressure_settings_set_strict_threshold\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void, f64)>(b"webkit_memory_pressure_settings_set_conservative_threshold\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void, f64)>(b"webkit_memory_pressure_settings_set_poll_interval\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void, *mut c_void)>(b"webkit_website_data_manager_set_memory_pressure_settings\0").ok(),
            wk.get::<unsafe extern "C" fn(*mut c_void)>(b"webkit_memory_pressure_settings_free\0").ok(),
        );

        for wv in ctx.found {
            let web_ctx = wv_get_ctx(wv);
            if !web_ctx.is_null() {
                // WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER == 0
                ctx_set_cache(web_ctx, 0);
                if let (
                    Some(get_dm),
                    Some(mps_new),
                    Some(mps_limit),
                    Some(mps_strict),
                    Some(mps_cons),
                    Some(mps_poll),
                    Some(dm_set_mps),
                    Some(mps_free),
                ) = &pressure_fns
                {
                    let dm = get_dm(web_ctx);
                    if !dm.is_null() {
                        let mps = mps_new();
                        if !mps.is_null() {
                            mps_limit(mps, 320);
                            mps_strict(mps, 0.72);
                            mps_cons(mps, 0.48);
                            mps_poll(mps, 3.0);
                            dm_set_mps(dm, mps);
                            mps_free(mps);
                        }
                    }
                }
            }
            let settings = wv_get_settings(wv);
            if !settings.is_null() {
                settings_page_cache(settings, 0);
            }
        }
    }
}

fn trim_memory() {
    #[cfg(not(target_os = "android"))]
    player::trim_process_heap();
}

pub fn run() {
    ui_native::run();
}

#[cfg(test)]
mod insights_tests {
    use super::{
        CatalogSection, catalog_items_changed, home_catalog_cache_key, parse_watched_key_item,
    };
    use nuvio_core::integrations::addons::MetaPreview;

    fn sample_meta(id: &str, name: &str) -> MetaPreview {
        MetaPreview {
            id: id.to_string(),
            r#type: "movie".to_string(),
            name: name.to_string(),
            poster: None,
            banner: None,
            logo: None,
            poster_shape: "poster".to_string(),
            description: None,
            release_info: None,
            imdb_rating: None,
            genres: Vec::new(),
            runtime: None,
        }
    }

    #[test]
    fn parses_movie_and_series_watched_keys() {
        let ep = parse_watched_key_item("tt6741278:4:3").expect("episode parsed");
        assert_eq!(ep.content_id, "tt6741278");
        assert_eq!(ep.content_type, "series");
        assert_eq!(ep.season, Some(4));
        assert_eq!(ep.episode, Some(3));

        let mv = parse_watched_key_item("tt4154796").expect("movie parsed");
        assert_eq!(mv.content_id, "tt4154796");
        assert_eq!(mv.content_type, "movie");
        assert_eq!(mv.season, None);
        assert_eq!(mv.episode, None);
    }

    #[test]
    fn detects_catalog_item_changes_for_swr_cache() {
        assert_eq!(home_catalog_cache_key(2), "home_catalogs:p2");
        let item_a = sample_meta("tt01", "Alpha");
        let item_b = sample_meta("tt02", "Beta");
        let cached = CatalogSection {
            order: 0,
            key: "k".to_string(),
            title: "Popular".to_string(),
            addon_name: "Addon".to_string(),
            manifest_url: "https://example.com/manifest.json".to_string(),
            media_type: "movie".to_string(),
            catalog_id: "top".to_string(),
            items: vec![item_a.clone()],
        };
        assert!(!catalog_items_changed(Some(&cached), &[item_a.clone()]));
        assert!(catalog_items_changed(Some(&cached), &[item_b]));
        assert!(catalog_items_changed(None, &[item_a]));
    }
}

#[cfg(test)]
mod descriptions_tests {
    use super::{description_from_wikipedia_extract, truncate_description};

    #[test]
    fn description_from_wikipedia_extract_prefers_plot_section() {
        let with_plot = "Dune er en film fra 2021.\n\n== Handling ==\n\nHistorien foregår i det 22. århundrede hvor verdenen slet ikke ser ud som folk tror. Det er i realiteten en computergenereret verden.\n\n== Medvirkende ==\nKeanu Reeves\n";
        let d = description_from_wikipedia_extract(with_plot).expect("plot section");
        assert!(d.starts_with("Historien foregår"), "{d}");
        assert!(!d.contains("Medvirkende"), "{d}");

        let intro_only = "For alternative betydninger, se Dune. (Se også artikler, som begynder med Dune)\nBetter Call Saul er en amerikansk dramaserie skabt af Vince Gilligan og Peter Gould.\n\n== Referencer ==\nNoter\n";
        let d = description_from_wikipedia_extract(intro_only).expect("intro");
        assert!(
            d.starts_with("Better Call Saul er en amerikansk dramaserie"),
            "{d}"
        );
        assert!(!d.contains("alternative betydninger"), "{d}");

        assert!(description_from_wikipedia_extract("== Referencer ==\nKort").is_none());
    }

    #[test]
    fn description_truncates_at_sentence_end() {
        let text = format!("{} Slut.", "En sætning om filmen.".repeat(40));
        let out = truncate_description(&text, 120);
        assert!(out.ends_with('…'), "{out}");
        assert!(out.chars().count() <= 122, "{}", out.chars().count());
        assert_eq!(truncate_description("Kort tekst.", 120), "Kort tekst.");
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    use nuvio_core::supabase::SupabaseUser;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::AtomicBool;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    #[derive(Default)]
    struct MockState {
        watched: Vec<SyncedWatchedItem>,
        watched_events: Vec<SyncedWatchedDeltaEvent>,
        watched_cursor: i64,
        watched_page_calls: Vec<i32>,
        delta_since_calls: Vec<i64>,
        push_watched_calls: usize,
        delete_watched_calls: usize,
        library: Vec<Value>,
        library_offsets: Vec<i64>,
        last_library_push: Option<Vec<Value>>,
        addons: Vec<Value>,
        addons_push_calls: usize,
        last_addons_push: Option<Value>,
        manifest: Value,
    }

    struct MockServer {
        url: String,
        shared: Arc<Mutex<MockState>>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let port = listener.local_addr().unwrap().port();
            let shared = Arc::new(Mutex::new(MockState::default()));
            let stop = Arc::new(AtomicBool::new(false));
            let stop_thread = stop.clone();
            let shared_thread = shared.clone();
            let handle = std::thread::spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => handle_mock_conn(stream, &shared_thread),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://127.0.0.1:{port}"),
                shared,
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn handle_mock_conn(mut stream: TcpStream, state: &Arc<Mutex<MockState>>) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
        let mut buf = Vec::new();
        let mut tmp = [0u8; 8192];
        let header_end = loop {
            match stream.read(&mut tmp) {
                Ok(0) => return,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos;
                    }
                }
                Err(_) => return,
            }
        };
        let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = head.split("\r\n");
        let req_line = lines.next().unwrap_or("");
        let mut parts = req_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("");
        let mut content_len = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = buf[header_end + 4..].to_vec();
        while body.len() < content_len {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => body.extend_from_slice(&tmp[..n]),
                Err(_) => break,
            }
        }
        let body_json: Value =
            serde_json::from_slice(&body).unwrap_or(Value::Null);
        let (path, _query) = target.split_once('?').unwrap_or((target, ""));
        let resp = {
            let mut st = state.lock().unwrap();
            match (method.as_str(), path) {
                ("GET", "/rest/v1/addons") => {
                    serde_json::to_value(st.addons.clone()).unwrap()
                }
                ("GET", "/manifest.json") => st.manifest.clone(),
                ("POST", "/rest/v1/rpc/sync_get_watched_items_delta_cursor") => {
                    serde_json::json!(st.watched_cursor)
                }
                ("POST", "/rest/v1/rpc/sync_pull_watched_items") => {
                    let page = body_json
                        .get("p_page")
                        .and_then(Value::as_i64)
                        .unwrap_or(1)
                        .max(1);
                    let size = body_json
                        .get("p_page_size")
                        .and_then(Value::as_i64)
                        .unwrap_or(900)
                        .max(1);
                    let page_i32 = page as i32;
                    st.watched_page_calls.push(page_i32);
                    let start = ((page - 1) * size) as usize;
                    let end = (start + size as usize).min(st.watched.len());
                    let slice = if start < st.watched.len() {
                        st.watched[start..end].to_vec()
                    } else {
                        Vec::new()
                    };
                    serde_json::to_value(slice).unwrap()
                }
                ("POST", "/rest/v1/rpc/sync_pull_watched_items_delta") => {
                    let since = body_json
                        .get("p_since_event_id")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let limit = body_json
                        .get("p_limit")
                        .and_then(Value::as_i64)
                        .unwrap_or(900)
                        .max(1) as usize;
                    st.delta_since_calls.push(since);
                    let mut evs: Vec<SyncedWatchedDeltaEvent> = st
                        .watched_events
                        .iter()
                        .filter(|e| e.event_id > since)
                        .cloned()
                        .collect();
                    evs.sort_by_key(|e| e.event_id);
                    evs.truncate(limit);
                    serde_json::to_value(evs).unwrap()
                }
                ("POST", "/rest/v1/rpc/sync_push_watched_items") => {
                    st.push_watched_calls += 1;
                    let items = body_json
                        .get("p_items")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for it in items {
                        if let Ok(item) =
                            serde_json::from_value::<SyncedWatchedItem>(it)
                        {
                            let key = watched_key(
                                &item.content_id,
                                item.season,
                                item.episode,
                            );
                            st.watched.retain(|x| {
                                watched_key(&x.content_id, x.season, x.episode) != key
                            });
                            let event_id = st.watched_cursor + 1;
                            st.watched_events.push(SyncedWatchedDeltaEvent {
                                event_id,
                                operation: "upsert".to_string(),
                                content_id: item.content_id.clone(),
                                content_type: item.content_type.clone(),
                                title: item.title.clone(),
                                season: item.season,
                                episode: item.episode,
                                watched_at: item.watched_at,
                            });
                            st.watched_cursor = event_id;
                            st.watched.push(item);
                        }
                    }
                    Value::Null
                }
                ("POST", "/rest/v1/rpc/sync_delete_watched_items") => {
                    st.delete_watched_calls += 1;
                    let keys = body_json
                        .get("p_keys")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for k in keys {
                        let cid = k
                            .get("content_id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let season = k
                            .get("season")
                            .and_then(Value::as_i64)
                            .map(|v| v as i32);
                        let episode = k
                            .get("episode")
                            .and_then(Value::as_i64)
                            .map(|v| v as i32);
                        let key = watched_key(&cid, season, episode);
                        st.watched.retain(|x| {
                            watched_key(&x.content_id, x.season, x.episode) != key
                        });
                        let event_id = st.watched_cursor + 1;
                        st.watched_events.push(SyncedWatchedDeltaEvent {
                            event_id,
                            operation: "delete".to_string(),
                            content_id: cid,
                            content_type: "movie".to_string(),
                            title: String::new(),
                            season,
                            episode,
                            watched_at: 0,
                        });
                        st.watched_cursor = event_id;
                    }
                    Value::Null
                }
                ("POST", "/rest/v1/rpc/sync_pull_library") => {
                    let offset = body_json
                        .get("p_offset")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let limit = body_json
                        .get("p_limit")
                        .and_then(Value::as_i64)
                        .unwrap_or(500)
                        .max(1);
                    st.library_offsets.push(offset);
                    let start = (offset.max(0) as usize).min(st.library.len());
                    let end = (start + limit as usize).min(st.library.len());
                    serde_json::to_value(st.library[start..end].to_vec()).unwrap()
                }
                ("POST", "/rest/v1/rpc/sync_push_library_items") => {
                    let items = body_json
                        .get("p_items")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    st.last_library_push = Some(items.clone());
                    for it in items {
                        let id = it["content_id"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let ct = it["content_type"]
                            .as_str()
                            .unwrap_or("movie")
                            .to_string();
                        st.library.retain(|x| {
                            !(x["content_id"].as_str() == Some(id.as_str())
                                && x["content_type"].as_str() == Some(ct.as_str()))
                        });
                        st.library.insert(0, it);
                    }
                    Value::Null
                }
                ("POST", "/rest/v1/rpc/sync_delete_library_items") => {
                    let keys = body_json
                        .get("p_keys")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for k in keys {
                        let id = k["content_id"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let ct = k["content_type"]
                            .as_str()
                            .unwrap_or("movie")
                            .to_string();
                        st.library.retain(|x| {
                            !(x["content_id"].as_str() == Some(id.as_str())
                                && x["content_type"].as_str() == Some(ct.as_str()))
                        });
                    }
                    Value::Null
                }
                ("POST", "/rest/v1/rpc/sync_push_addons") => {
                    st.addons_push_calls += 1;
                    st.last_addons_push = body_json.get("p_addons").cloned();
                    Value::Null
                }
                _ => Value::Null,
            }
        };
        let payload = resp.to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    }

    struct TestEnv {
        state: Option<Arc<AppState>>,
        dir: PathBuf,
        server: Option<MockServer>,
    }

    impl TestEnv {
        fn state(&self) -> &AppState {
            self.state.as_deref().unwrap()
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            self.state.take();
            self.server.take();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn make_env() -> TestEnv {
        let server = MockServer::start();
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("nuvio-sync-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kv = KvStore::open(dir.join("test.sqlite3")).unwrap();
        let cache = CacheStore::open(dir.join("cache.redb")).unwrap();
        let addons_http = AddonClient::new().unwrap();
        let state = Arc::new(AppState {
            paths: AppPaths {
                config_dir: dir.clone(),
                cache_dir: dir.clone(),
            },
            kv,
            cache,
            addons_http,
            home_catalog_gen: Arc::new(AtomicU64::new(0)),
            addon_search: Mutex::new((0, None)),
            supabase: Arc::new(RwLock::new(None)),
            player: EmbeddedPlayer::new(),
            party: Arc::new(party::PartyRuntime::new()),
        });
        seed_session(&state, &server.url);
        TestEnv {
            state: Some(state),
            dir,
            server: Some(server),
        }
    }

    fn seed_session(state: &AppState, url: &str) {
        let session = SupabaseSession {
            access_token: "test-token".to_string(),
            refresh_token: None,
            token_type: Some("bearer".to_string()),
            expires_in: None,
            user: Some(SupabaseUser {
                id: "user-1".to_string(),
                email: None,
                role: None,
                app_metadata: None,
                user_metadata: None,
            }),
        };
        let json = serde_json::to_string(&session).unwrap();
        state
            .kv
            .namespace("auth")
            .put_string("session_json", Some(&json))
            .unwrap();
        let client = SupabaseClient::new(SupabaseConfig::new(url, "anon")).unwrap();
        *state.supabase.write().unwrap() = Some(client);
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(fut)
    }

    fn movie_item(id: &str) -> SyncedWatchedItem {
        SyncedWatchedItem {
            content_id: id.to_string(),
            content_type: "movie".to_string(),
            title: String::new(),
            season: None,
            episode: None,
            watched_at: 0,
        }
    }

    fn progress_entry(
        content_id: &str,
        key: &str,
        pos: i64,
        dur: i64,
        last: i64,
    ) -> WatchProgressSyncEntry {
        WatchProgressSyncEntry {
            content_id: content_id.to_string(),
            content_type: "movie".to_string(),
            video_id: content_id.to_string(),
            season: None,
            episode: None,
            position: pos,
            duration: dur,
            last_watched: last,
            progress_key: key.to_string(),
        }
    }

    #[test]
    fn sync_helpers_merge_delta_payload_and_progress() {
        let mut keys: HashSet<String> = ["tt1".to_string(), "tt2".to_string()]
            .into_iter()
            .collect();
        let events = vec![
            SyncedWatchedDeltaEvent {
                event_id: 1,
                operation: "delete".into(),
                content_id: "tt1".into(),
                content_type: "movie".into(),
                title: String::new(),
                season: None,
                episode: None,
                watched_at: 0,
            },
            SyncedWatchedDeltaEvent {
                event_id: 2,
                operation: "upsert".into(),
                content_id: "tt9".into(),
                content_type: "series".into(),
                title: String::new(),
                season: Some(2),
                episode: Some(3),
                watched_at: 0,
            },
        ];
        assert!(apply_watched_delta_events(&mut keys, &events));
        assert!(!keys.contains("tt1"));
        assert!(keys.contains("tt2"));
        assert!(keys.contains("tt9:2:3"));

        let pending = vec![
            WatchedPendingOp {
                delete: false,
                content_id: "ttlocal".into(),
                content_type: "movie".into(),
                title: String::new(),
                season: None,
                episode: None,
                watched_at: 1,
            },
            WatchedPendingOp {
                delete: true,
                content_id: "tt2".into(),
                content_type: "movie".into(),
                title: String::new(),
                season: None,
                episode: None,
                watched_at: 1,
            },
        ];
        assert!(apply_watched_pending_overlay(&mut keys, &pending));
        assert!(keys.contains("ttlocal"));
        assert!(!keys.contains("tt2"));
        assert!(!apply_watched_pending_overlay(&mut keys, &pending));

        let payload = library_sync_payload(&serde_json::json!({
            "id": "tt100",
            "type": "movie",
            "title": "Dune",
            "poster": "p.jpg",
            "imdb_rating": "8.7",
            "genres": ["Sci-Fi", " "],
        }));
        assert_eq!(payload["content_id"], "tt100");
        assert_eq!(payload["content_type"], "movie");
        assert_eq!(payload["name"], "Dune");
        assert_eq!(payload["poster"], "p.jpg");
        assert_eq!(payload["poster_shape"], "POSTER");
        let rating = payload["imdb_rating"].as_f64().unwrap();
        assert!((rating - 8.7).abs() < 1e-6);
        assert_eq!(payload["genres"], serde_json::json!(["Sci-Fi"]));
        assert!(payload["added_at"].as_i64().unwrap() > 0);
        assert!(payload.get("title").is_none());
        let shaped = library_sync_payload(&serde_json::json!({
            "content_id": "x",
            "poster_shape": "landscape",
        }));
        assert_eq!(shaped["poster_shape"], "LANDSCAPE");

        let kv = KvStore::open_in_memory().unwrap();
        let existing = progress_entry("a", "a", 100, 1000, 200);
        let local_map = HashMap::from([("a".to_string(), existing)]);
        save_local_progress_inner(&kv, &local_map).unwrap();
        let cloud = vec![
            progress_entry("a", "a", 50, 1000, 100),
            progress_entry("b", "b", 400, 1000, 300),
            progress_entry("c", "c_s1e2", 40, 100, 50),
        ];
        assert!(merge_cloud_progress_into_local(&kv, &cloud));
        let map = load_local_progress_inner(&kv);
        assert_eq!(map.len(), 3);
        assert_eq!(map["a"].position, 100);
        assert_eq!(map["b"].position, 400);
        assert_eq!(map["c_s1e2"].position, 40);
        assert!(!merge_cloud_progress_into_local(&kv, &cloud));

        let cloud2 = vec![progress_entry("b", "b", 420, 1000, 350)];
        let pending = vec![
            ProgressPendingOp {
                delete: false,
                progress_key: "ttd".into(),
                entry: Some(progress_entry("ttd", "ttd", 70, 100, 10)),
                at: 1,
            },
            ProgressPendingOp {
                delete: true,
                progress_key: "b".into(),
                entry: None,
                at: 2,
            },
        ];
        assert!(replace_local_progress_with_cloud(&kv, &cloud2, &pending));
        let map = load_local_progress_inner(&kv);
        assert_eq!(map.len(), 1);
        assert!(map.contains_key("ttd"));
        assert!(!map.contains_key("a"));
        assert!(!map.contains_key("b"));
        assert!(!replace_local_progress_with_cloud(&kv, &cloud2, &pending));
    }

    #[test]
    fn sync_account_switch_clears_old_local_data_once() {
        let kv = KvStore::open_in_memory().unwrap();
        kv.namespace("watched")
            .put_string("keys_json", Some("[\"tt1\"]"))
            .unwrap();
        kv.namespace("library")
            .put_string("items_json", Some("[{\"content_id\":\"tt1\"}]"))
            .unwrap();
        kv.namespace("watch_progress")
            .put_string("entries_json", Some("{}"))
            .unwrap();
        kv.namespace("addons")
            .put_string("installed_json", Some("[]"))
            .unwrap();
        kv.namespace("sync_state")
            .put_string("watched_1_a", Some("{}"))
            .unwrap();
        assert!(!ensure_sync_account(&kv, "a"));
        assert_eq!(load_watched_keys_inner(&kv).len(), 1);
        assert!(ensure_sync_account(&kv, "b"));
        assert!(load_watched_keys_inner(&kv).is_empty());
        assert!(load_local_library_inner(&kv).is_empty());
        assert!(load_local_progress_inner(&kv).is_empty());
        assert!(load_addons_inner(&kv).unwrap().is_empty());
        assert!(!ensure_sync_account(&kv, "b"));
        assert_eq!(
            kv.namespace("sync_state")
                .get_string("owner_uid")
                .unwrap()
                .as_deref(),
            Some("b")
        );
    }

    #[test]
    fn watched_sync_paginates_replaces_and_uses_delta_cursor() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        {
            let mut st = server.shared.lock().unwrap();
            st.watched_cursor = 50;
            for i in 0..900 {
                st.watched.push(movie_item(&format!("tt{i:07}")));
            }
            st.watched.push(SyncedWatchedItem {
                content_id: "ttseries".into(),
                content_type: "series".into(),
                title: "S".into(),
                season: Some(1),
                episode: Some(2),
                watched_at: 0,
            });
        }
        save_watched_keys_inner(
            &state.kv,
            &["ttstale".to_string(), "tt0000000".to_string()],
        )
        .unwrap();
        record_watched_pending(
            &state.kv,
            "user-1",
            1,
            WatchedPendingOp {
                delete: false,
                content_id: "ttlocal1".into(),
                content_type: "movie".into(),
                title: "Local".into(),
                season: None,
                episode: None,
                watched_at: 10,
            },
        );
        record_watched_pending(
            &state.kv,
            "user-1",
            1,
            WatchedPendingOp {
                delete: true,
                content_id: "tt0000005".into(),
                content_type: "movie".into(),
                title: String::new(),
                season: None,
                episode: None,
                watched_at: 0,
            },
        );

        let keys = block_on(list_watched_keys(bridge::State::new(state))).unwrap();
        assert_eq!(keys.len(), 901);
        assert!(keys.contains(&"ttseries:1:2".to_string()));
        assert!(keys.contains(&"ttlocal1".to_string()));
        assert!(keys.contains(&"tt0000000".to_string()));
        assert!(!keys.contains(&"ttstale".to_string()));
        assert!(!keys.contains(&"tt0000005".to_string()));
        assert_eq!(load_watched_keys_inner(&state.kv), keys);
        assert!(load_watched_pending(&state.kv, "user-1", 1).is_empty());
        {
            let st = server.shared.lock().unwrap();
            assert_eq!(st.watched_page_calls, vec![1, 2]);
            assert_eq!(st.push_watched_calls, 1);
            assert_eq!(st.delete_watched_calls, 1);
            assert_eq!(st.watched_cursor, 52);
        }
        let saved = load_watched_sync_state(&state.kv, "user-1", 1);
        assert!(saved.initialized);
        assert_eq!(saved.cursor, 52);

        {
            let mut st = server.shared.lock().unwrap();
            st.watched_events.push(SyncedWatchedDeltaEvent {
                event_id: 53,
                operation: "delete".into(),
                content_id: "tt0000001".into(),
                content_type: "movie".into(),
                title: String::new(),
                season: None,
                episode: None,
                watched_at: 0,
            });
            st.watched_events.push(SyncedWatchedDeltaEvent {
                event_id: 54,
                operation: "upsert".into(),
                content_id: "ttnew".into(),
                content_type: "movie".into(),
                title: "New".into(),
                season: None,
                episode: None,
                watched_at: 20,
            });
            st.watched_cursor = 54;
        }
        let keys2 = block_on(list_watched_keys(bridge::State::new(state))).unwrap();
        assert_eq!(keys2.len(), 901);
        assert!(!keys2.contains(&"tt0000001".to_string()));
        assert!(keys2.contains(&"ttnew".to_string()));
        {
            let st = server.shared.lock().unwrap();
            assert_eq!(st.delta_since_calls, vec![52]);
            assert_eq!(st.watched_page_calls, vec![1, 2]);
        }
        assert_eq!(load_watched_sync_state(&state.kv, "user-1", 1).cursor, 54);
        assert_eq!(load_watched_keys_inner(&state.kv), keys2);
    }

    #[test]
    fn watched_toggle_queues_pending_when_offline() {
        let env = make_env();
        let state = env.state();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = listener.local_addr().unwrap().port();
        drop(listener);
        let dead_url = format!("http://127.0.0.1:{dead_port}");
        let client = SupabaseClient::new(SupabaseConfig::new(dead_url, "anon")).unwrap();
        *state.supabase.write().unwrap() = Some(client);

        let added = block_on(toggle_watched_item(
            bridge::State::new(state),
            "ttmovie".to_string(),
            "movie".to_string(),
            "Movie".to_string(),
            None,
            None,
        ))
        .unwrap();
        assert!(added);
        let pending = load_watched_pending(&state.kv, "user-1", 1);
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].delete);
        assert_eq!(pending[0].content_id, "ttmovie");

        let keys = block_on(list_watched_keys(bridge::State::new(state))).unwrap();
        assert!(keys.contains(&"ttmovie".to_string()));
        assert_eq!(load_watched_pending(&state.kv, "user-1", 1).len(), 1);
        assert!(!load_watched_sync_state(&state.kv, "user-1", 1).initialized);
    }

    #[test]
    fn offline_changes_queue_pending_when_client_is_not_ready() {
        let env = make_env();
        let state = env.state();
        *state.supabase.write().unwrap() = None;
        let added = block_on(toggle_watched_item(
            bridge::State::new(state),
            "ttw".to_string(),
            "movie".to_string(),
            "W".to_string(),
            None,
            None,
        ))
        .unwrap();
        assert!(added);
        assert_eq!(load_watched_pending(&state.kv, "user-1", 1).len(), 1);
        let added_lib = block_on(toggle_library_item(
            bridge::State::new(state),
            serde_json::json!({
                "content_id": "ttl",
                "content_type": "movie",
                "title": "L",
            }),
        ))
        .unwrap();
        assert!(added_lib);
        assert_eq!(load_library_pending(&state.kv, "user-1", 1).len(), 1);
        assert!(load_local_library_inner(&state.kv)[0].get("name").is_some());
        let entry = progress_entry("ttp", "ttp", 500, 1000, 123);
        upsert_watch_progress(bridge::State::new(state), entry, true).unwrap();
        let pending = load_progress_pending(&state.kv, "user-1", 1);
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].delete);
        assert_eq!(pending[0].progress_key, "ttp");
        remove_watch_progress(bridge::State::new(state), "ttp".into()).unwrap();
        let pending = load_progress_pending(&state.kv, "user-1", 1);
        assert_eq!(pending.len(), 1);
        assert!(pending[0].delete);
    }

    #[test]
    fn watched_sync_migrates_local_keys_to_empty_cloud() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        {
            let mut st = server.shared.lock().unwrap();
            st.watched_cursor = 7;
        }
        save_watched_keys_inner(
            &state.kv,
            &["tt1".to_string(), "tt2:1:2".to_string()],
        )
        .unwrap();
        let keys = block_on(list_watched_keys(bridge::State::new(state))).unwrap();
        assert_eq!(keys, vec!["tt1".to_string(), "tt2:1:2".to_string()]);
        {
            let st = server.shared.lock().unwrap();
            assert_eq!(st.push_watched_calls, 1);
            assert_eq!(st.watched.len(), 2);
            assert_eq!(st.watched_cursor, 9);
            assert_eq!(st.watched_page_calls, vec![1]);
        }
        let saved = load_watched_sync_state(&state.kv, "user-1", 1);
        assert!(saved.initialized);
        assert_eq!(saved.cursor, 7);
        assert_eq!(load_watched_keys_inner(&state.kv).len(), 2);
    }

    #[test]
    fn library_sync_migrates_empty_cloud_and_applies_remote_clear() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        save_local_library_inner(
            &state.kv,
            &[serde_json::json!({
                "content_id": "tt1",
                "content_type": "movie",
                "title": "One",
                "poster": "p",
            })],
        )
        .unwrap();
        let items = block_on(pull_account_library(bridge::State::new(state))).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], "One");
        {
            let st = server.shared.lock().unwrap();
            let pushed = st.last_library_push.as_ref().unwrap();
            assert_eq!(pushed.len(), 1);
            assert_eq!(pushed[0]["content_id"], "tt1");
            assert_eq!(pushed[0]["name"], "One");
            assert_eq!(pushed[0]["poster_shape"], "POSTER");
        }
        server.shared.lock().unwrap().library.clear();
        let items2 = block_on(pull_account_library(bridge::State::new(state))).unwrap();
        assert!(items2.is_empty());
        assert!(load_local_library_inner(&state.kv).is_empty());
    }

    #[test]
    fn library_pull_paginates_and_push_uses_server_fields() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        {
            let mut st = server.shared.lock().unwrap();
            for i in 0..501 {
                st.library.push(serde_json::json!({
                    "content_id": format!("ttlib{i:04}"),
                    "content_type": "movie",
                    "name": format!("Movie {i}"),
                    "poster_shape": "POSTER",
                    "added_at": 1700000000 + i,
                }));
            }
        }
        save_local_library_inner(
            &state.kv,
            &[serde_json::json!({
                "content_id": "old",
                "content_type": "movie",
                "title": "Old",
            })],
        )
        .unwrap();
        let items = block_on(pull_account_library(bridge::State::new(state))).unwrap();
        assert_eq!(items.len(), 501);
        assert_eq!(load_local_library_inner(&state.kv).len(), 501);
        assert!(items.iter().all(|x| x["content_id"] != "old"));
        assert_eq!(server.shared.lock().unwrap().library_offsets, vec![0, 500]);

        let added = block_on(toggle_library_item(
            bridge::State::new(state),
            serde_json::json!({
                "content_id": "tt999",
                "content_type": "movie",
                "title": "Dune",
                "poster": "https://img/dune.jpg",
                "imdb_rating": "8.7",
            }),
        ))
        .unwrap();
        assert!(added);
        {
            let st = server.shared.lock().unwrap();
            let pushed = st.last_library_push.as_ref().unwrap();
            assert_eq!(pushed.len(), 1);
            let p = &pushed[0];
            assert_eq!(p["content_id"], "tt999");
            assert_eq!(p["name"], "Dune");
            assert_eq!(p["poster"], "https://img/dune.jpg");
            assert_eq!(p["poster_shape"], "POSTER");
            assert!(p["added_at"].as_i64().unwrap() > 0);
            let rating = p["imdb_rating"].as_f64().unwrap();
            assert!((rating - 8.7).abs() < 1e-6);
            assert!(p.get("title").is_none());
            assert_eq!(st.library.len(), 502);
        }
        let local = load_local_library_inner(&state.kv);
        assert_eq!(local.len(), 502);
        assert_eq!(local[0]["content_id"], "tt999");
        assert!(load_library_pending(&state.kv, "user-1", 1).is_empty());

        let removed = block_on(toggle_library_item(
            bridge::State::new(state),
            serde_json::json!({"content_id": "tt999", "content_type": "movie"}),
        ))
        .unwrap();
        assert!(!removed);
        assert_eq!(load_local_library_inner(&state.kv).len(), 501);
        assert_eq!(server.shared.lock().unwrap().library.len(), 501);
    }

    #[test]
    fn addons_sync_migrates_empty_cloud_and_tracks_remote_clear() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        let manifest_url = format!("{}/manifest.json", server.url);
        let manifest_json = serde_json::json!({
            "id": "org.test",
            "name": "Test Addon",
            "description": "Test",
            "version": "1.0.0",
            "resources": ["catalog"],
            "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}],
            "idPrefixes": ["tt"],
        });
        {
            let mut st = server.shared.lock().unwrap();
            st.manifest = manifest_json.clone();
        }
        let manifest = AddonManifest::parse(&manifest_url, &manifest_json.to_string()).unwrap();
        let local_list = vec![StoredAddon {
            manifest_url: manifest_url.clone(),
            manifest,
            enabled: true,
        }];
        save_addons_inner(&state.kv, &local_list).unwrap();

        // Fresh empty cloud profile: local addons migrate up.
        let none = block_on(sync_addons_from_cloud(bridge::State::new(state))).unwrap();
        assert!(none.is_none());
        {
            let st = server.shared.lock().unwrap();
            assert_eq!(st.addons_push_calls, 1);
            let pushed = st.last_addons_push.as_ref().unwrap();
            assert_eq!(pushed.as_array().unwrap().len(), 1);
            assert_eq!(pushed[0]["url"], manifest_url);
            assert_eq!(pushed[0]["enabled"], true);
        }
        assert_eq!(load_addons_inner(&state.kv).unwrap().len(), 1);

        // Same account, cloud list cleared remotely: local list clears too.
        let cleared = block_on(sync_addons_from_cloud(bridge::State::new(state))).unwrap();
        assert!(cleared.expect("empty list pushed").is_empty());
        assert!(load_addons_inner(&state.kv).unwrap().is_empty());

        // Cloud list returns: manifests resolve and get saved.
        {
            let mut st = server.shared.lock().unwrap();
            st.addons = vec![serde_json::json!({
                "url": manifest_url.clone(),
                "name": "Test Addon",
                "enabled": true,
                "sort_order": 0,
            })];
        }
        let synced = block_on(sync_addons_from_cloud(bridge::State::new(state))).unwrap();
        let list = synced.expect("cloud addons saved");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].manifest.name, "Test Addon");
        assert_eq!(list[0].manifest_url, manifest_url);
        assert!(list[0].enabled);
        assert_eq!(load_addons_inner(&state.kv).unwrap().len(), 1);
        assert!(load_addons_pending(&state.kv, "user-1", 1).is_empty());
    }
}

#[cfg(test)]
mod continue_tests {
    use super::*;

    fn entry(
        cid: &str,
        position: i64,
        duration: i64,
        last_watched: i64,
    ) -> WatchProgressSyncEntry {
        WatchProgressSyncEntry {
            content_id: cid.to_string(),
            content_type: "movie".to_string(),
            video_id: cid.to_string(),
            season: None,
            episode: None,
            position,
            duration,
            last_watched,
            progress_key: cid.to_string(),
        }
    }

    #[test]
    fn select_continue_watching_keeps_more_than_twenty_and_caps_at_limit() {
        let entries: Vec<_> = (0..25)
            .map(|i| entry(&format!("tt{i}"), 1000, 10000, i))
            .collect();
        let picked = select_continue_watching(entries, CONTINUE_WATCHING_LIMIT);
        assert_eq!(picked.len(), 25);
        assert_eq!(picked[0].content_id, "tt24");

        let many: Vec<_> = (0..305)
            .map(|i| entry(&format!("tt{i}"), 1000, 10000, i))
            .collect();
        assert_eq!(
            select_continue_watching(many, CONTINUE_WATCHING_LIMIT).len(),
            CONTINUE_WATCHING_LIMIT
        );
    }

    #[test]
    fn select_continue_watching_skips_finished_and_keeps_newest_per_title() {
        let entries = vec![
            entry("tt1", 0, 10000, 50),
            entry("tt2", 9500, 10000, 40),
            entry("tt3", 2000, 10000, 30),
            entry("tt3", 6000, 10000, 10),
            entry("tt4", 1000, 0, 20),
        ];
        let picked = select_continue_watching(entries, CONTINUE_WATCHING_LIMIT);
        let ids: Vec<&str> = picked.iter().map(|e| e.content_id.as_str()).collect();
        assert_eq!(ids, vec!["tt3", "tt4"]);
        assert_eq!(picked[0].position, 2000);
    }
}
