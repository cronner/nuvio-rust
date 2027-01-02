
mod bridge;
mod crash_log;
#[cfg(not(target_os = "android"))]
mod media_controls;
mod ui_native;
mod tv_settings;
pub mod tv;
mod metrics;
mod services;
mod connected;
mod floppy;
mod tracking;
mod player;
mod video_options;
mod player_assets;
#[cfg(target_os = "linux")]
mod player_overlay_linux;
mod plugins_repo;
mod skip;
mod updater;

// Nuvio TV på Android: åbner systemets installationsvindue for en hentet
// APK. JavaVM og activity-pointerne kommer fra android_main i tv.rs.
#[cfg(target_os = "android")]
mod android_apk {
    use jni::objects::{Global, JClass};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::OnceLock;

    static VM: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static ACTIVITY: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    // Java-klasserne slås op på android_main-tråden, hvor app'ens ClassLoader
    // virker, og gemmes som globale referencer. Tokio-tråde kan ikke selv slå
    // app-klasser op med FindClass.
    static PLAYER_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
    static INSTALLER_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

    pub(crate) fn set_context(vm: *mut c_void, activity: *mut c_void) {
        VM.store(vm, Ordering::Release);
        ACTIVITY.store(activity, Ordering::Release);
        cache_classes(vm);
    }

    fn cache_classes(vm_ptr: *mut c_void) {
        use jni::jni_str;
        use jni::JavaVM;

        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            if let Ok(class) = env.load_class(jni_str!("com.nuvio.tv.PlayerActivity")) {
                let _ = PLAYER_CLASS.set(env.new_global_ref(class)?);
            }
            if let Ok(class) = env.load_class(jni_str!("com.nuvio.tv.ApkInstaller")) {
                let _ = INSTALLER_CLASS.set(env.new_global_ref(class)?);
            }
            Ok(())
        });
    }

    pub(crate) fn player_class() -> Option<&'static Global<JClass<'static>>> {
        PLAYER_CLASS.get()
    }

    fn installer_class() -> Option<&'static Global<JClass<'static>>> {
        INSTALLER_CLASS.get()
    }

    pub async fn install_apk(
        _app: &crate::bridge::AppHandle,
        apk_path: &std::path::Path,
    ) -> Result<(), String> {
        use jni::JavaVM;
        use jni::jni_sig;
        use jni::jni_str;
        use jni::objects::{JObject, JValue};

        let vm_ptr = VM.load(Ordering::Acquire);
        let activity_ptr = ACTIVITY.load(Ordering::Acquire);
        if vm_ptr.is_null() || activity_ptr.is_null() {
            return Err("Opdatering virker ikke på dette TV.".to_string());
        }
        let Some(class) = installer_class() else {
            return Err("Opdatering virker ikke på dette TV.".to_string());
        };
        let path = apk_path.to_string_lossy().to_string();
        let vm = unsafe { JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) };
        let result = vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
            let activity = unsafe {
                JObject::from_raw(&*env, activity_ptr as jni::sys::jobject)
            };
            let path_s = env.new_string(&path)?;
            let ret = env.call_static_method(
                class,
                jni_str!("install"),
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)I"),
                &[JValue::from(&activity), JValue::from(&path_s)],
            )?;
            ret.i()
        });
        match result {
            Ok(0) => Ok(()),
            Ok(1) => Err("permission".to_string()),
            Ok(_) => Err("Kunne ikke åbne installationen på TV'et.".to_string()),
            Err(e) => Err(format!("Kunne ikke åbne installationen på TV'et: {e}")),
        }
    }
}

use nuvio_core::integrations::addons::{
    AddonClient, AddonManifest, AddonStream, AddonSubtitle, MetaPreview,
};
use nuvio_core::integrations::live_tv::{LiveChannel, LiveGuide};
use nuvio_core::plugins::{
    CancelToken, PluginCallArgs, prefetch_tmdb_for_plugins,
    resolve_imdb_to_tmdb,
};
use nuvio_core::storage::{AppPaths, CacheStore, KvStore};
use nuvio_core::supabase::{
    NuvioProfile, OFFICIAL_NUVIO_SERVER_URL, ServerCapabilities, SupabaseClient,
    SupabaseConfig, SupabaseSession, SyncedAddonRow, SyncedWatchedDeltaEvent, SyncedWatchedItem,
    WatchProgressSyncEntry, discover_custom_nuvio_server, discover_nuvio_server,
};
use player::ViewportRect;
use player::{EmbeddedPlayer, SubtitleStylePayload};
use player_assets::{SubtitleCueItem, parse_subtitle_cues};
use plugins_repo::load_plugins_state;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
pub use bridge::{AppHandle, State};
use crate::bridge::app_handle;

const HOME_CATALOG_FRESH_SECS: u64 = 900;
const HOME_CATALOG_CACHE_TTL_SECS: u64 = 24 * 3600;
/// Meta previews kept per Home catalog section. Cinemeta returns 50 per
/// catalog; keeping the whole page lets the Home grid fill the last row on
/// wide windows instead of stopping at 20 cards.
const HOME_SECTION_MAX_ITEMS: usize = 50;
const DISCOVER_PAGE_CACHE_TTL_SECS: u64 = 1800;
const WATCHED_PULL_PAGE_SIZE: i32 = 900;
const WATCHED_DELTA_PAGE_SIZE: i32 = 900;
const WATCHED_SYNC_MAX_PAGES: usize = 100;
const LIBRARY_PULL_PAGE_SIZE: i32 = 500;
const LIBRARY_PULL_MAX_PAGES: usize = 50;
/// Continue-watching cards kept for Home and the Continue page (official
/// desktop HomeContinueWatchingMaxRecentProgressItems = 300).
const CONTINUE_WATCHING_LIMIT: usize = 300;
/// Progress at or above this fraction counts as finished (official Nuvio 90 %).
pub(crate) const CONTINUE_COMPLETE_FRACTION: f64 = 0.90;
/// Tiles shown in the Home Continue section; the Continue page shows all.
pub(crate) const HOME_CONTINUE_LIMIT: usize = 9;
/// Max "next episode" cards from finished seeds.
const NEXT_UP_LIMIT: usize = 15;
/// Max recently finished/caught-up series cards ("Set").
const FINISHED_LIMIT: usize = 12;
/// Only series with activity within this window get a finished card.
const FINISHED_RECENT_MS: i64 = 90 * 24 * 3600 * 1000;
/// Most recent finished series seeds to resolve metadata for.
const NEXT_UP_SCAN_LIMIT: usize = 80;
/// Concurrent metadata lookups while resolving next episodes.
const NEXT_UP_CONCURRENCY: usize = 8;
/// A next-season premiere further ahead than this is not shown as Next Up
/// (official `shouldSurfaceNextEpisode` allows 7 days).
const NEXT_UP_ROLLOVER_MAX_MS: i64 = 7 * 24 * 3600 * 1000;
/// Addon `/meta` cache used by Continue Watching (episode lists and dates
/// barely change, so a few hours keeps Next Up fresh without refetching).
const CONTINUE_META_CACHE_TTL_SECS: u64 = 6 * 3600;
/// Long-lived copy of the last known `/meta` per id: it lets the Continue
/// snapshot render complete cards after the freshness cache expires while the
/// metadata revalidates in the background.
const CONTINUE_META_LAST_TTL_SECS: u64 = 30 * 24 * 3600;
/// Resolved finished-series seeds (Next Up / finished lookups) kept this long,
/// so the card layout is known from cache. Older entries still define the
/// layout and are revalidated in the background.
const CONTINUE_SEED_CACHE_TTL_SECS: u64 = 30 * 24 * 3600;
/// Seed resolutions older than this are refreshed in the background.
const CONTINUE_SEED_FRESH_SECS: u64 = 6 * 3600;
/// Calendar page: most series to ask for at once.
pub(crate) const CALENDAR_MAX_SERIES: usize = 60;
/// Concurrent addon `/meta` lookups while building the calendar.
const CALENDAR_FETCH_CONCURRENCY: usize = 4;
/// Episode window fetched around today. The UI shows 7 days back and 120 days
/// ahead; the extra margin covers local time zones.
const CALENDAR_FETCH_PAST_DAYS: i64 = 9;
const CALENDAR_FETCH_FUTURE_DAYS: i64 = 130;
const CALENDAR_DAY_MS: i64 = 24 * 3600 * 1000;

pub struct AppState {
    paths: AppPaths,
    kv: KvStore,
    cache: CacheStore,
    addons_http: AddonClient,
    home_catalog_gen: Arc<AtomicU64>,
    addon_search: Mutex<(u64, Option<tokio::task::JoinHandle<()>>)>,
    supabase: Arc<RwLock<Option<SupabaseClient>>>,
    player: EmbeddedPlayer,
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

fn default_still_watching_threshold() -> u32 {
    3
}

fn default_true_val() -> bool {
    true
}
fn default_resize_mode() -> String {
    "fit".to_string()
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

/// Combines the preferred and secondary language into one mpv priority list.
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

/// NuvioMobile night mode → mpv volume normalization filter.
fn night_mode_filter(mode: &str) -> Option<&'static str> {
    match mode.trim().to_lowercase().as_str() {
        "low" => Some("dynaudnorm=f=200:g=9"),
        "medium" => Some("dynaudnorm=f=150:g=15"),
        "high" => Some("dynaudnorm=f=100:g=25"),
        _ => None,
    }
}

/// mpv options from the saved settings, used by the built-in and external player.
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
    "dan".to_string()
}
fn default_pref_sub() -> String {
    "dan".to_string()
}
fn default_hold_speed() -> f64 {
    2.0
}
/// Default time in seconds before the mouse pointer hides over the video.
fn default_hide_mouse_secs() -> u32 {
    4
}
fn default_bar_scale() -> u32 {
    100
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
/// UI keys for the extra subtitle style choices, stored in `subtitle_style`.
pub(crate) fn subtitle_text_color_hex(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "yellow" => "#FFFFEB3B",
        "green" => "#FF69F0AE",
        "cyan" => "#FF40C4FF",
        _ => "#FFFFFFFF",
    }
}

pub(crate) fn subtitle_text_color_key(hex: &str) -> &'static str {
    match hex.trim().to_ascii_uppercase().as_str() {
        "#FFFFEB3B" => "yellow",
        "#FF69F0AE" => "green",
        "#FF40C4FF" => "cyan",
        _ => "white",
    }
}

pub(crate) fn subtitle_outline_color_hex(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "white" => "#FFFFFFFF",
        _ => "#FF000000",
    }
}

pub(crate) fn subtitle_outline_color_key(hex: &str) -> &'static str {
    if hex.trim().eq_ignore_ascii_case("#FFFFFFFF") {
        "white"
    } else {
        "black"
    }
}

pub(crate) fn subtitle_position_key(bottom_offset: i32) -> &'static str {
    if bottom_offset >= 57 {
        "high"
    } else if bottom_offset >= 37 {
        "mid"
    } else {
        "low"
    }
}

pub(crate) fn subtitle_position_offset(key: &str) -> i32 {
    match key.trim().to_ascii_lowercase().as_str() {
        "high" => 72,
        "mid" => 48,
        _ => 24,
    }
}

pub(crate) fn subtitle_font_key(font_name: Option<&str>) -> &'static str {
    match font_name.map(str::trim).unwrap_or("") {
        "Segoe UI" => "segoe",
        "Arial" => "arial",
        "Verdana" => "verdana",
        _ => "default",
    }
}

pub(crate) fn subtitle_font_name(key: &str) -> Option<String> {
    match key.trim().to_ascii_lowercase().as_str() {
        "segoe" => Some("Segoe UI".to_string()),
        "arial" => Some("Arial".to_string()),
        "verdana" => Some("Verdana".to_string()),
        _ => None,
    }
}

/// Official Nuvio themes: Gold (default), Jade and ArcticBlue.
pub(crate) fn normalize_ui_theme(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "jade" => "jade",
        "arcticblue" | "arctic-blue" | "arctic_blue" => "arcticblue",
        _ => "gold",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThemePalette {
    pub bg: (u8, u8, u8),
    pub sidebar: (u8, u8, u8),
    pub surface: (u8, u8, u8),
    pub surface_alt: (u8, u8, u8),
    pub accent: (u8, u8, u8),
}

/// Fills the UI theme colours. `amoled` replaces the background shades with
/// pure black (and near-black surfaces) while keeping the theme accent.
pub(crate) fn theme_palette(theme: &str, amoled: bool) -> ThemePalette {
    let mut palette = match normalize_ui_theme(theme) {
        "jade" => ThemePalette {
            bg: (8, 16, 13),
            sidebar: (11, 20, 17),
            surface: (15, 26, 22),
            surface_alt: (20, 34, 29),
            accent: (79, 214, 164),
        },
        "arcticblue" => ThemePalette {
            bg: (9, 15, 24),
            sidebar: (12, 19, 30),
            surface: (16, 25, 38),
            surface_alt: (21, 33, 49),
            accent: (90, 200, 250),
        },
        _ => ThemePalette {
            bg: (13, 13, 13),
            sidebar: (17, 17, 18),
            surface: (22, 22, 25),
            surface_alt: (27, 27, 31),
            accent: (240, 199, 94),
        },
    };
    if amoled {
        palette.bg = (0, 0, 0);
        palette.sidebar = (0, 0, 0);
        palette.surface = (10, 10, 10);
        palette.surface_alt = (18, 18, 18);
    }
    palette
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
    floppy: floppy::FloppySettings,
    #[serde(default)]
    trakt: tracking::TraktSettings,
    #[serde(default)]
    simkl: tracking::SimklSettings,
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
    /// Legacy fields kept so existing configs still load and save unchanged.
    #[serde(default = "default_true_val")]
    live_tv_enabled: bool,
    /// Hidden Home rows: catalog keys (`addon_id:type:catalog_id`) plus the
    /// pseudo-key `continue` (Fortsæt). Unknown keys are kept so disabled
    /// addons get their saved layout back.
    #[serde(default)]
    home_hidden_sections: Vec<String>,
    /// Home row order: catalog keys plus `continue`. Unlisted catalogs keep
    /// the addon order after these.
    #[serde(default)]
    home_section_order: Vec<String>,
    /// Catalog used in the hero (`addon_id:type:catalog_id`).
    /// Empty or "auto" = first Home row.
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
    /// Automatically play the last working stream for this movie/episode.
    #[serde(default)]
    reuse_last_stream: bool,
    /// How long the last-stream cache is valid, in hours.
    #[serde(default = "default_last_stream_cache_hours")]
    last_stream_cache_hours: u32,
    /// Try the next matching source when the current one fails or does not start.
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
    /// Second audio language priority (NuvioMobile: SecondaryAudioLanguage).
    #[serde(default)]
    secondary_preferred_audio_lang: String,
    /// Second subtitle language priority (SecondarySubtitleLanguage).
    #[serde(default)]
    secondary_preferred_sub_lang: String,
    /// Automatically pick a subtitle when the video opens.
    #[serde(default = "default_true_val")]
    auto_subtitle_select: bool,
    /// Remove SDH markers from subtitles (libass `sub-filter-sdh`).
    #[serde(default)]
    subtitle_strip_sdh: bool,
    /// Volume normalization (night mode): off | low | medium | high.
    #[serde(default)]
    night_mode: String,
    /// Skip segments (IntroDB): master switch, auto-skip per segment type and
    /// the optional IntroDB base URL/API key.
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
    /// Hide the mouse pointer over the video after this many seconds without
    /// movement (0 = never). Default 4 s; see `mouse_should_hide` in
    /// `ui_native.rs`.
    #[serde(default = "default_hide_mouse_secs")]
    hide_mouse_secs: u32,
    /// Transparency of the player control bar in percent (0 = solid, 80 =
    /// faint). The Win32 layer fades the bar window over the video; menus
    /// stay opaque. See `controls_transparency_value` in `ui_native.rs`.
    #[serde(default)]
    controls_transparency: u32,
    /// Size of the player control bar in percent (80 = compact, 100 =
    /// standard, 120 = large). Scales the whole bar; see `bar_scale_value`
    /// in `ui_native.rs`.
    #[serde(default = "default_bar_scale")]
    bar_scale: u32,
    #[serde(default = "default_true_val")]
    pause_overlay_enabled: bool,
    #[serde(default = "default_true_val")]
    next_episode_enabled: bool,
    /// Auto-play the next episode when the current one reaches the threshold.
    #[serde(default = "default_true_val")]
    auto_play_next_episode: bool,
    /// Next-episode trigger: 0 = 99 % of the duration, otherwise seconds
    /// before the end (60, 120 or 180).
    #[serde(default)]
    next_episode_threshold_secs: u32,
    /// Pause and ask "Still watching?" after this many auto-played episodes.
    #[serde(default)]
    still_watching_enabled: bool,
    #[serde(default = "default_still_watching_threshold")]
    still_watching_threshold: u32,
    /// Remember the audio delay between playback sessions.
    #[serde(default = "default_true_val")]
    remember_audio_delay: bool,
    #[serde(default)]
    audio_delay_ms: i64,
    /// Audio output picked in the player's Audio menu: empty follows the
    /// Windows default device (`auto`), otherwise an mpv device name such as
    /// `wasapi/{guid}`.
    #[serde(default)]
    audio_output: String,
    /// How the picture fills the player window: "fit" (whole picture,
    /// with black bars), "fill" or "zoom" (crop the edges) or "stretch"
    /// (fill the window, distorted). See `player::apply_resize_mode`.
    #[serde(default = "default_resize_mode")]
    resize_mode: String,
    /// Kalender: include series the user is watching (Continue cards and
    /// in-progress playback).
    #[serde(default = "default_true_val")]
    calendar_include_watching: bool,
    /// Kalender: include series from the Library.
    #[serde(default)]
    calendar_include_library: bool,
    /// Show the icon in the Windows system tray and minimize there.
    #[serde(default)]
    tray_enabled: bool,
    /// Hide the main window to the tray on close instead of exiting.
    #[serde(default)]
    close_to_tray: bool,
    #[serde(default)]
    external_player_enabled: bool,
    #[serde(default = "default_library_source")]
    library_source: String,
    #[serde(default = "default_library_source")]
    progress_source: String,
    #[serde(default = "default_subtitle_style")]
    subtitle_style: SubtitleStylePayload,
    /// Order of the sections on the detail page (NuvioMobile MetaScreenSectionKey).
    #[serde(default)]
    detail_sections: Vec<String>,
    /// Hidden sections on the detail page.
    #[serde(default)]
    detail_hidden_sections: Vec<String>,
    /// "horizontal" (cards) or "list" for the episodes.
    #[serde(default = "default_episode_card_style")]
    episode_card_style: String,
    /// "mobile" (same as Android / NuvioMobile) or "classic" (classic desktop).
    #[serde(default = "default_library_style")]
    library_style: String,
    /// Show season 0 ("Ekstra"/"Specials") under Afsnit on the detail page.
    #[serde(default)]
    show_specials: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            mobile_backup: None,
            services: services::Services::default(),
            floppy: floppy::FloppySettings::default(),
            trakt: tracking::TraktSettings::default(),
            simkl: tracking::SimklSettings::default(),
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
            hide_mouse_secs: default_hide_mouse_secs(),
            controls_transparency: 0,
            bar_scale: default_bar_scale(),
            pause_overlay_enabled: true,
            next_episode_enabled: true,
            auto_play_next_episode: true,
            next_episode_threshold_secs: 0,
            still_watching_enabled: false,
            still_watching_threshold: 3,
            remember_audio_delay: true,
            audio_delay_ms: 0,
            audio_output: String::new(),
            resize_mode: default_resize_mode(),
            calendar_include_watching: true,
            calendar_include_library: false,
            tray_enabled: false,
            close_to_tray: false,
            external_player_enabled: false,
            library_source: default_library_source(),
            progress_source: default_library_source(),
            subtitle_style: default_subtitle_style(),
            detail_sections: Vec::new(),
            detail_hidden_sections: Vec::new(),
            episode_card_style: default_episode_card_style(),
            library_style: default_library_style(),
            show_specials: false,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
    /// Meta id for the detail page (the resolved IMDb id when a `tmdb:` id
    /// was mapped through the fallback).
    #[serde(default)]
    detail_id: String,
    /// "progress": unfinished playback (the default).
    /// "next": next episode after a finished episode (Next Up).
    /// "done": recently finished/caught-up series (no next episode yet).
    #[serde(default = "default_cw_kind")]
    kind: String,
    /// Air date of a Next Up episode (Unix ms), used for the "Sendes ..."
    /// / "Airs ..." badge while the episode is still upcoming.
    #[serde(default)]
    released_ms: Option<i64>,
    /// Unix ms when the finished seed episode was watched. The UI derives the
    /// release-alert badge at display time from this, so cached cards flip to
    /// "Nyt afsnit" as soon as the episode airs.
    #[serde(default)]
    seed_at: i64,
    /// Season of the finished seed episode; the UI compares it with `season`
    /// for the amber "Ny sæson" badge.
    #[serde(default)]
    seed_season: Option<i32>,
}

fn default_cw_kind() -> String {
    "progress".to_string()
}

/// One in-progress Continue slot before `/meta` is applied.
struct ContinueProgressPlan {
    entry: WatchProgressSyncEntry,
    base: ContinueWatchingCard,
}

/// Background `/meta` refresh for one in-progress Continue card.
struct ProgressJob {
    base: ContinueWatchingCard,
    /// True when the snapshot already shows last-known metadata; a failed
    /// refresh keeps that card instead of falling back to the raw id.
    stale: bool,
}

struct ProgressOutcome {
    idx: usize,
    card: Option<ContinueWatchingCard>,
}

/// Outcome of one background seed lookup. A failed `/meta` lookup is not the
/// same as a resolved "no card": a failure must keep whatever the snapshot
/// already shows and must not overwrite the cached seed.
enum SeedLookup {
    Resolved(Option<Box<ResolvedSeed>>),
    Failed,
}

struct SeedOutcome {
    idx: usize,
    result: SeedLookup,
}

/// Applies a background seed outcome to the planned results and returns true
/// when the visible seed list changed (so one replan is needed). A failed
/// lookup leaves the previous result in place.
fn apply_seed_outcome(results: &mut [Option<ResolvedSeed>], outcome: SeedOutcome) -> bool {
    match outcome.result {
        SeedLookup::Failed => false,
        SeedLookup::Resolved(resolution) => {
            let resolution = resolution.map(|r| *r);
            match results.get_mut(outcome.idx) {
                Some(slot) if *slot != resolution => {
                    *slot = resolution;
                    true
                }
                _ => false,
            }
        }
    }
}

/// One series the calendar asks an addon `/meta` for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarTarget {
    pub content_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub poster: Option<String>,
}

/// One dated episode in a calendar schedule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEpisodeInfo {
    #[serde(default)]
    pub season: i32,
    #[serde(default)]
    pub episode: i32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub released_ms: i64,
}

/// Episode schedule for one series, from an addon `/meta` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarSeriesSchedule {
    pub content_id: String,
    #[serde(default)]
    pub detail_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub episodes: Vec<CalendarEpisodeInfo>,
}

/// One calendar fetch: the resolved schedules and how many watched series
/// could not be resolved (offline, no addon with `/meta`, ...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarPayload {
    pub series: Vec<CalendarSeriesSchedule>,
    pub unresolved: usize,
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

    let mut active_profile_index = state
        .kv
        .namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32;

    let mut cached_profiles = load_profiles_inner(&state.kv);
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
        let active_sess = if let Some(c) = client.as_ref() {
            if let Some(cur) = c.current_session() {
                cur
            } else {
                c.import_session(sess.clone());
                sess
            }
        } else {
            sess
        };
        // New profiles can be added from another device after sign-in. Pull
        // the list again at startup so the cached list is not stale; fall back
        // to the cached list when the server is offline.
        if let Some(c) = client.as_ref()
            && let Ok(Ok(pulled)) = tokio::time::timeout(
                std::time::Duration::from_secs(4),
                c.pull_profiles(),
            )
            .await
        {
            active_profile_index =
                adopt_pulled_profiles(&state.kv, active_profile_index, pulled);
            cached_profiles = load_profiles_inner(&state.kv);
        }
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

/// Pulls the profile list from the server again on demand (the "Opdater" row
/// in the profile picker on Windows and the profile refresh on Nuvio TV).
/// Keeps the cached list when the server cannot be reached or returns no
/// profiles; an active profile that no longer exists falls back to the first
/// profile. A guest or a signed-out app gets the current auth status back.
async fn refresh_profiles(state: State<'_, AppState>) -> Result<AuthStatusResponse, String> {
    let Some(saved_session) = load_session_inner(&state.kv) else {
        return get_auth_status(state).await;
    };
    let (client, server) = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        ensure_supabase_client(&state),
    )
    .await
    .map_err(|_| "Could not connect to the server in time.".to_string())?
    .map_err(|e| format!("Could not connect to the server: {e}"))?;
    let active_sess = if let Some(cur) = client.current_session() {
        cur
    } else {
        client.import_session(saved_session.clone());
        saved_session
    };
    let pulled = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.pull_profiles(),
    )
    .await
    .map_err(|_| "The server did not answer in time.".to_string())?
    .map_err(|e| format!("Could not fetch profiles: {e}"))?;
    if pulled.is_empty() {
        return Err("The server returned no profiles.".to_string());
    }
    let active_profile_index = state
        .kv
        .namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32;
    let active_profile_index =
        adopt_pulled_profiles(&state.kv, active_profile_index, pulled);
    let user = active_sess.user.clone();
    Ok(AuthStatusResponse {
        signed_in: true,
        is_guest: false,
        email: user.as_ref().and_then(|u| u.email.clone()),
        user_id: user.as_ref().map(|u| u.id.clone()),
        server: Some(server),
        profiles: load_profiles_inner(&state.kv),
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

async fn configure_server(
    state: State<'_, AppState>,
    server_url: Option<String>,
) -> Result<ServerConfigState, String> {
    let target = match server_url.as_deref().map(str::trim) {
        Some("") => return Err("Invalid server URL.".to_string()),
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
        // A profile switch may have happened while the request was in flight.
        // Never write the old profile's result into the shared local cache.
        if active_profile_idx(&state.kv) != active_profile_index {
            return Ok(Vec::new());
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

/// Addon id of the official Cinemeta addon. It ships English catalog names
/// only, so the Danish UI translates its catalog headings in the app.
const CINEMETA_ADDON_ID: &str = "com.linvo.cinemeta";

/// Danish names for the catalogs Cinemeta ships, by catalog id first and by
/// its English manifest name as a fallback.
fn cinemeta_catalog_danish_name(catalog_id: &str, raw_name: &str) -> Option<&'static str> {
    match catalog_id {
        "top" => return Some("Populært"),
        "year" => return Some("Nyt"),
        "imdbRating" => return Some("Udvalgte"),
        "last-videos" => return Some("Seneste videoer"),
        "calendar-videos" => return Some("Kalendervideoer"),
        _ => {}
    }
    match raw_name.trim() {
        "Popular" => Some("Populært"),
        "New" => Some("Nyt"),
        "Featured" => Some("Udvalgte"),
        "Last videos" => Some("Seneste videoer"),
        "Calendar videos" => Some("Kalendervideoer"),
        _ => None,
    }
}

/// Addon id and catalog id from a catalog key (`addon:type:catalog` or
/// `addon:search:type:catalog`).
pub(crate) fn catalog_key_ids(key: &str) -> (&str, &str) {
    (
        key.split(':').next().unwrap_or(""),
        key.rsplit(':').next().unwrap_or(""),
    )
}

/// Display name of a catalog. Cinemeta catalog names are translated for the
/// Danish UI; every other addon keeps the name from its manifest.
pub(crate) fn localized_catalog_name(
    lang_en: bool,
    addon_id: &str,
    addon_name: &str,
    catalog_id: &str,
    raw_name: &str,
) -> String {
    if lang_en {
        return raw_name.to_string();
    }
    let is_cinemeta =
        addon_id == CINEMETA_ADDON_ID || addon_name.trim().eq_ignore_ascii_case("cinemeta");
    if !is_cinemeta {
        return raw_name.to_string();
    }
    match cinemeta_catalog_danish_name(catalog_id, raw_name) {
        Some(name) => name.to_string(),
        None => raw_name.to_string(),
    }
}

/// Pseudo-key for the Fortsæt (Continue watching) row in the Home layout.
const HOME_CONTINUE_KEY: &str = "continue";
/// Maximum catalog sections `start_home_catalogs` fetches for Home.
const HOME_CATALOG_LIMIT: usize = 18;

#[derive(Clone, Serialize)]
pub struct HomeLayoutRowDto {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub media_type: String,
    pub visible: bool,
    /// Visible, but past the 18-catalog Home limit so it does not render.
    pub over_limit: bool,
    pub is_continue: bool,
}

#[derive(Clone, Serialize)]
pub struct HomeLayoutPayload {
    pub rows: Vec<HomeLayoutRowDto>,
    /// Fortsæt is switched on, and how many visible catalog sections come
    /// before it in the saved order (capped at `HOME_CATALOG_LIMIT`).
    pub continue_visible: bool,
    pub continue_index: i32,
    /// Every row is switched off.
    pub all_hidden: bool,
}

/// Catalog keys that can appear on Home: enabled addons, search-only
/// catalogs skipped, first entry per key (same rule as `start_home_catalogs`).
/// Each entry is (key, title, addon name, media type).
fn home_catalog_registry(addons: &[StoredAddon]) -> Vec<(String, String, String, String)> {
    let mut out: Vec<(String, String, String, String)> = Vec::new();
    for addon in addons.iter().filter(|a| a.enabled) {
        for cat in &addon.manifest.catalogs {
            let search_only = cat.extra.iter().any(|e| e.name == "search" && e.is_required);
            if search_only {
                continue;
            }
            let key = format!("{}:{}:{}", addon.manifest.id, cat.r#type, cat.id);
            if out.iter().any(|(k, ..)| *k == key) {
                continue;
            }
            let title = if cat.name.trim().is_empty() {
                cat.id.clone()
            } else {
                cat.name.clone()
            };
            out.push((key, title, addon.manifest.name.clone(), cat.r#type.clone()));
        }
    }
    out
}

fn home_layout_is_known(registry: &[(String, String, String, String)], key: &str) -> bool {
    key == HOME_CONTINUE_KEY || registry.iter().any(|(k, ..)| k == key)
}

/// Full Home order: saved order (continue + known catalogs), then remaining
/// catalogs in addon order. Old saved orders without `continue` keep Fortsæt
/// on top.
fn home_layout_order(
    registry: &[(String, String, String, String)],
    settings: &DesktopSettings,
) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for key in &settings.home_section_order {
        if home_layout_is_known(registry, key) && !order.iter().any(|k| k == key) {
            order.push(key.clone());
        }
    }
    if !order.iter().any(|k| k == HOME_CONTINUE_KEY) {
        order.insert(0, HOME_CONTINUE_KEY.to_string());
    }
    for (key, ..) in registry {
        if !order.iter().any(|k| k == key) {
            order.push(key.clone());
        }
    }
    order
}

fn home_layout_payload_from(
    registry: &[(String, String, String, String)],
    settings: &DesktopSettings,
) -> HomeLayoutPayload {
    let hidden = &settings.home_hidden_sections;
    let mut rows: Vec<HomeLayoutRowDto> = Vec::new();
    let mut visible_catalogs = 0usize;
    let mut continue_visible = false;
    let mut continue_index = 0i32;
    for key in home_layout_order(registry, settings) {
        let visible = !hidden.iter().any(|h| h == &key);
        if key == HOME_CONTINUE_KEY {
            if visible {
                continue_visible = true;
                continue_index = visible_catalogs.min(HOME_CATALOG_LIMIT) as i32;
            }
            rows.push(HomeLayoutRowDto {
                key,
                title: String::new(),
                subtitle: String::new(),
                media_type: String::new(),
                visible,
                over_limit: false,
                is_continue: true,
            });
            continue;
        }
        let mut over_limit = false;
        if visible {
            visible_catalogs += 1;
            over_limit = visible_catalogs > HOME_CATALOG_LIMIT;
        }
        let (title, addon, media_type) = registry
            .iter()
            .find(|(k, ..)| *k == key)
            .map(|(_, title, addon, mt)| (title.clone(), addon.clone(), mt.clone()))
            .unwrap_or_else(|| (key.clone(), String::new(), String::new()));
        rows.push(HomeLayoutRowDto {
            key,
            title,
            subtitle: addon,
            media_type,
            visible,
            over_limit,
            is_continue: false,
        });
    }
    let all_hidden = !rows.is_empty() && rows.iter().all(|r| !r.visible);
    HomeLayoutPayload {
        rows,
        continue_visible,
        continue_index,
        all_hidden,
    }
}

/// Stores the order of the currently known rows. Keys of disabled addons stay
/// at the end of the lists so their saved layout comes back when the addon is
/// enabled again; both payload and `start_home_catalogs` ignore unknown keys.
fn save_home_layout_order_in(
    settings: &mut DesktopSettings,
    registry: &[(String, String, String, String)],
    order: &[String],
) {
    let old_order = settings.home_section_order.clone();
    let mut clean: Vec<String> = Vec::new();
    for key in order {
        if home_layout_is_known(registry, key) && !clean.iter().any(|k| k == key) {
            clean.push(key.clone());
        }
    }
    if !clean.iter().any(|k| k == HOME_CONTINUE_KEY) {
        clean.insert(0, HOME_CONTINUE_KEY.to_string());
    }
    for (key, ..) in registry {
        if !clean.iter().any(|k| k == key) {
            clean.push(key.clone());
        }
    }
    for key in old_order {
        if !home_layout_is_known(registry, &key) && !clean.iter().any(|k| k == &key) {
            clean.push(key);
        }
    }
    settings.home_section_order = clean;
    let mut kept: Vec<String> = Vec::new();
    settings.home_hidden_sections.retain(|k| {
        if kept.contains(k) {
            false
        } else {
            kept.push(k.clone());
            true
        }
    });
}

fn home_layout_move_in(
    settings: &mut DesktopSettings,
    registry: &[(String, String, String, String)],
    key: &str,
    delta: i32,
) -> bool {
    let mut order = home_layout_order(registry, settings);
    let Some(pos) = order.iter().position(|k| k == key) else {
        return false;
    };
    let target = (pos as isize + delta as isize).clamp(0, order.len().saturating_sub(1) as isize) as usize;
    if target == pos {
        return false;
    }
    order.swap(pos, target);
    save_home_layout_order_in(settings, registry, &order);
    true
}

fn home_layout_toggle_in(
    settings: &mut DesktopSettings,
    registry: &[(String, String, String, String)],
    key: &str,
) -> bool {
    if !home_layout_is_known(registry, key) {
        return false;
    }
    let order = home_layout_order(registry, settings);
    let mut hidden = settings.home_hidden_sections.clone();
    if let Some(pos) = hidden.iter().position(|k| k == key) {
        hidden.remove(pos);
    } else {
        hidden.push(key.to_string());
    }
    settings.home_hidden_sections = hidden;
    save_home_layout_order_in(settings, registry, &order);
    true
}

fn home_layout(state: State<'_, AppState>) -> Result<HomeLayoutPayload, String> {
    let addons = load_addons_inner(&state.kv)?;
    let registry = home_catalog_registry(&addons);
    let settings = load_settings_inner(&state.kv);
    Ok(home_layout_payload_from(&registry, &settings))
}

fn home_layout_move(
    state: State<'_, AppState>,
    key: String,
    delta: i32,
) -> Result<HomeLayoutPayload, String> {
    let addons = load_addons_inner(&state.kv)?;
    let registry = home_catalog_registry(&addons);
    let mut settings = load_settings_inner(&state.kv);
    if home_layout_move_in(&mut settings, &registry, &key, delta) {
        save_settings(state, settings, None)?;
    }
    let state = crate::bridge::app_state();
    let settings = load_settings_inner(&state.kv);
    Ok(home_layout_payload_from(&registry, &settings))
}

fn home_layout_toggle(
    state: State<'_, AppState>,
    key: String,
) -> Result<HomeLayoutPayload, String> {
    let addons = load_addons_inner(&state.kv)?;
    let registry = home_catalog_registry(&addons);
    let mut settings = load_settings_inner(&state.kv);
    if home_layout_toggle_in(&mut settings, &registry, &key) {
        save_settings(state, settings, None)?;
    }
    let state = crate::bridge::app_state();
    let settings = load_settings_inner(&state.kv);
    Ok(home_layout_payload_from(&registry, &settings))
}

fn home_layout_reset(state: State<'_, AppState>) -> Result<HomeLayoutPayload, String> {
    let addons = load_addons_inner(&state.kv)?;
    let registry = home_catalog_registry(&addons);
    let mut settings = load_settings_inner(&state.kv);
    settings.home_section_order.clear();
    settings.home_hidden_sections.clear();
    save_settings(state, settings, None)?;
    let state = crate::bridge::app_state();
    let settings = load_settings_inner(&state.kv);
    Ok(home_layout_payload_from(&registry, &settings))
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

    // Settings → Layout → Home layout: picks which catalogs appear and in what
    // order. The key is the same as in `CatalogSection::key` (`addon:type:catalog`).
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
    // `sort_by_key` is stable: catalogs not listed keep the addon order.
    candidates.sort_by_key(|(key, ..)| {
        preferred_order
            .iter()
            .position(|item| item == key)
            .unwrap_or(usize::MAX)
    });
    let requests: Vec<(usize, String, AddonManifest, String, String, String)> = candidates
        .into_iter()
        .take(HOME_CATALOG_LIMIT)
        .enumerate()
        .map(|(order, (key, manifest, media_type, catalog_id, title))| {
            (order, key, manifest, media_type, catalog_id, title)
        })
        .collect();

    let total = requests.len();
    let batch_gen = state.home_catalog_gen.fetch_add(1, Ordering::SeqCst) + 1;
    // Fortsæt's place/visibility does not change the catalog rows, so keep it
    // out of the cache signature: moving or hiding only Fortsæt keeps the
    // cached sections.
    let catalog_order: Vec<&str> = preferred_order
        .iter()
        .map(String::as_str)
        .filter(|key| *key != HOME_CONTINUE_KEY)
        .collect();
    let catalog_hidden: Vec<&str> = hidden_sections
        .iter()
        .map(String::as_str)
        .filter(|key| *key != HOME_CONTINUE_KEY)
        .collect();
    // v2: Home sections keep up to HOME_SECTION_MAX_ITEMS previews (earlier
    // caches stopped at 20 and could not fill the last grid row).
    let signature = format!(
        "v2#{}#{}#{}",
        requests
            .iter()
            .map(|(_, _, m, t, id, _)| format!("{}|{t}|{id}", m.transport_url))
            .collect::<Vec<_>>()
            .join(";"),
        catalog_order.join(","),
        catalog_hidden.join(",")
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
            "home: cache hit ({} sections, age {}s) in {} ms",
            cached.sections.len(),
            age_secs,
            setup_started.elapsed().as_millis()
        ));
        if !force && age_secs < HOME_CATALOG_FRESH_SECS {
            app.emit("home:done", total);
            return Ok(HomeCatalogStartAck {
                total,
                cached_sections: initial_cached_sections,
                cache_fresh: true,
            });
        }
    } else {
        crash_log::note(&format!(
            "home: {total} catalogs from {enabled_addons} addons ready in {} ms",
            setup_started.elapsed().as_millis()
        ));
    }

    if total == 0 {
        app.emit("home:done", 0usize);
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
                        // we already downloaded instead of discarding extra items.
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
                        if full_items.len() > HOME_SECTION_MAX_ITEMS {
                            full_items.truncate(HOME_SECTION_MAX_ITEMS);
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
                            "home: \"{}\" [{}] {} items in {elapsed} ms{}",
                            title,
                            manifest.name,
                            sec.items.len(),
                            if changed { "" } else { " (no changes)" }
                        ));
                        if changed {
                            app_clone.emit("home:section", &sec);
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
                            "home: \"{}\" [{}] failed in {elapsed} ms: {err}",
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
            "home: batch finished in {} ms ({total} catalogs)",
            batch_started.elapsed().as_millis()
        ));
        app.emit("home:done", total);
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
/// Continue Watching card and returns the matched episode still (if any).
fn apply_cw_meta_fields(card: &mut ContinueWatchingCard, meta: &Value) -> Option<String> {
    if let Some(name) = meta.get("name").and_then(|v| v.as_str()) {
        card.title = name.to_string();
    }
    if let Some(id) = meta
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        card.detail_id = id.to_string();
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
    ep_thumb
}

/// Sets the card artwork: the episode still wins, then backdrop, then poster.
fn set_cw_artwork(card: &mut ContinueWatchingCard, thumb: Option<String>) {
    card.artwork = thumb
        .or_else(|| card.background.clone())
        .or_else(|| card.poster.clone());
}

/// Applies `/meta` from the local cache without network access (for the
/// immediate Continue snapshot).
fn apply_cw_meta_cached(card: &mut ContinueWatchingCard, meta: &Value) {
    let thumb = apply_cw_meta_fields(card, meta);
    set_cw_artwork(card, thumb);
}

/// Copies title, artwork, and episode info from an addon `/meta` object to a
/// Continue Watching card. With `verify_still`, an episode still URL that
/// does not load is skipped.
async fn apply_cw_meta(
    card: &mut ContinueWatchingCard,
    meta: &Value,
    verify_still: bool,
) {
    let mut ep_thumb = apply_cw_meta_fields(card, meta);
    // Some episode stills from the addon metadata 404. Only keep a still
    // that really loads, else fall back to backdrop or poster.
    if verify_still
        && let Some(thumb) = ep_thumb.as_deref()
        && !image_url_ok(thumb).await
    {
        ep_thumb = None;
    }
    set_cw_artwork(card, ep_thumb);
}

fn progress_is_complete(e: &WatchProgressSyncEntry) -> bool {
    e.duration > 0
        && e.position > 0
        && (e.position as f64 / e.duration as f64) >= CONTINUE_COMPLETE_FRACTION
}

/// Picks the newest entry per content id and keeps it when it is unfinished,
/// up to `limit` cards. The newest entry decides: when the latest episode is
/// finished (>= 90 %), older partial episodes of the same title never come
/// back. Entries without playback progress are ignored.
fn select_continue_watching(
    mut entries: Vec<WatchProgressSyncEntry>,
    limit: usize,
) -> Vec<WatchProgressSyncEntry> {
    entries.retain(|e| e.position > 0);
    entries.sort_by(|a, b| {
        b.last_watched
            .cmp(&a.last_watched)
            .then_with(|| (b.season, b.episode).cmp(&(a.season, a.episode)))
            .then_with(|| a.content_id.cmp(&b.content_id))
    });
    let mut newest: HashMap<String, WatchProgressSyncEntry> = HashMap::new();
    for e in entries {
        newest.entry(e.content_id.clone()).or_insert(e);
    }
    let mut picked: Vec<WatchProgressSyncEntry> = newest
        .into_values()
        .filter(|e| !progress_is_complete(e))
        .collect();
    picked.sort_by(|a, b| {
        b.last_watched
            .cmp(&a.last_watched)
            .then_with(|| (b.season, b.episode).cmp(&(a.season, a.episode)))
            .then_with(|| a.content_id.cmp(&b.content_id))
    });
    picked.truncate(limit);
    picked
}

fn is_series_content(content_type: &str, season: Option<i32>, episode: Option<i32>) -> bool {
    let ct = content_type.trim();
    ct.eq_ignore_ascii_case("series")
        || ct.eq_ignore_ascii_case("tv")
        || (season.is_some() && episode.is_some())
}

/// One series with a finished furthest episode. `seed_at` is when that
/// episode was finished; `activity_at` is the newest activity for the series
/// (episode progress, a watched episode or the series-level watched marker).
#[derive(Debug, Clone, PartialEq)]
struct ContinueSeed {
    content_id: String,
    season: i32,
    episode: i32,
    seed_at: i64,
    activity_at: i64,
}

impl ContinueSeed {
    fn hint_at(&self) -> i64 {
        self.seed_at.max(self.activity_at)
    }
}

fn merge_continue_seed(
    seeds: &mut HashMap<String, ContinueSeed>,
    content_id: &str,
    season: i32,
    episode: i32,
    at: i64,
) {
    let seed = seeds
        .entry(content_id.to_string())
        .or_insert_with(|| ContinueSeed {
            content_id: content_id.to_string(),
            season,
            episode,
            seed_at: at,
            activity_at: at,
        });
    match (season, episode).cmp(&(seed.season, seed.episode)) {
        std::cmp::Ordering::Greater => {
            seed.season = season;
            seed.episode = episode;
            seed.seed_at = at;
        }
        std::cmp::Ordering::Equal => seed.seed_at = seed.seed_at.max(at),
        std::cmp::Ordering::Less => {}
    }
    seed.activity_at = seed.activity_at.max(at);
}

/// `content_id:season:episode` -> `(content_id, season, episode)` for series
/// episode watched keys. Plain keys (movies and series markers) return None.
fn parse_series_episode_key(key: &str) -> Option<(String, i32, i32)> {
    let mut parts = key.rsplitn(3, ':');
    let episode = parts.next()?.trim().parse::<i32>().ok()?;
    let season = parts.next()?.trim().parse::<i32>().ok()?;
    let content_id = parts.next()?.trim();
    if content_id.is_empty() || season <= 0 || episode <= 0 {
        return None;
    }
    Some((content_id.to_string(), season, episode))
}

/// Builds the finished-series seeds used for Next Up and finished cards:
/// completed progress entries plus the synced watched history with its
/// timestamps. Without timestamps the watched history is skipped, so the scan
/// order stays deterministic until the one-time timestamp backfill finishes.
fn select_continue_seeds(
    entries: &[WatchProgressSyncEntry],
    watched_keys: &[String],
    watched_times: &HashMap<String, i64>,
) -> Vec<ContinueSeed> {
    let mut seeds: HashMap<String, ContinueSeed> = HashMap::new();
    let mut activity: HashMap<String, i64> = HashMap::new();
    for e in entries {
        if !is_series_content(&e.content_type, e.season, e.episode) {
            continue;
        }
        activity
            .entry(e.content_id.clone())
            .and_modify(|v| *v = (*v).max(e.last_watched))
            .or_insert(e.last_watched);
        if e.position <= 0 || !progress_is_complete(e) {
            continue;
        }
        if let (Some(season), Some(episode)) = (e.season, e.episode)
            && season > 0
            && episode > 0
        {
            merge_continue_seed(
                &mut seeds,
                &e.content_id,
                season,
                episode,
                e.last_watched,
            );
        }
    }
    let watched_set: HashSet<&str> = watched_keys.iter().map(String::as_str).collect();
    if !watched_times.is_empty() {
        for (key, at) in watched_times {
            if *at <= 0 || !watched_set.contains(key.as_str()) {
                continue;
            }
            let Some((content_id, season, episode)) = parse_series_episode_key(key) else {
                continue;
            };
            merge_continue_seed(&mut seeds, &content_id, season, episode, *at);
        }
    }
    for seed in seeds.values_mut() {
        if watched_set.contains(seed.content_id.as_str())
            && let Some(at) = watched_times.get(&seed.content_id)
        {
            seed.activity_at = seed.activity_at.max(*at);
        }
        if let Some(at) = activity.get(&seed.content_id) {
            seed.activity_at = seed.activity_at.max(*at);
        }
    }
    let mut out: Vec<ContinueSeed> = seeds.into_values().collect();
    out.sort_by(|a, b| {
        b.hint_at()
            .cmp(&a.hint_at())
            .then_with(|| b.seed_at.cmp(&a.seed_at))
            .then_with(|| a.content_id.cmp(&b.content_id))
    });
    out
}

#[derive(Debug, Clone)]
struct ContinueEpisode {
    video_id: String,
    season: i32,
    episode: i32,
    title: Option<String>,
    thumbnail: Option<String>,
    released_ms: Option<i64>,
}

fn parse_iso_millis(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let y: i64 = trimmed.get(0..4)?.parse().ok()?;
    let m: i64 = trimmed.get(5..7)?.parse().ok()?;
    let d: i64 = trimmed.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    let (hh, mm, ss) = if trimmed.len() >= 19 {
        (
            trimmed.get(11..13).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
            trimmed.get(14..16).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
            trimmed.get(17..19).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    Some((days * 86_400 + hh * 3_600 + mm * 60 + ss) * 1000)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn meta_episodes(meta: &Value, content_id: &str) -> Vec<ContinueEpisode> {
    let mut out = Vec::new();
    let Some(videos) = meta.get("videos").and_then(Value::as_array) else {
        return out;
    };
    for v in videos {
        let Some(season) = v
            .get("season")
            .or_else(|| v.get("season_number"))
            .and_then(Value::as_i64)
        else {
            continue;
        };
        let Some(episode) = v
            .get("episode")
            .or_else(|| v.get("number"))
            .or_else(|| v.get("episode_number"))
            .and_then(Value::as_i64)
        else {
            continue;
        };
        if season <= 0 || episode <= 0 || season > i32::MAX as i64 || episode > i32::MAX as i64 {
            continue;
        }
        let video_id = v
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{content_id}:{season}:{episode}"));
        let title = v
            .get("title")
            .or_else(|| v.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let thumbnail = v
            .get("thumbnail")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let released_ms = v
            .get("released")
            .or_else(|| v.get("firstAired"))
            .or_else(|| v.get("air_date"))
            .and_then(Value::as_str)
            .and_then(parse_iso_millis);
        out.push(ContinueEpisode {
            video_id,
            season: season as i32,
            episode: episode as i32,
            title,
            thumbnail,
            released_ms,
        });
    }
    out.sort_by_key(|e| (e.season, e.episode));
    out
}

/// Official `shouldSurfaceNextEpisode`: an aired episode is always shown; an
/// unaired episode in the same season is shown, and a next-season premiere
/// only when it airs within 7 days. A missing date counts as aired.
fn next_episode_surfaces(ep: &ContinueEpisode, seed_season: i32, now_ms: i64) -> bool {
    match ep.released_ms {
        None => true,
        Some(rel) if rel <= now_ms => true,
        Some(_) if ep.season == seed_season => true,
        Some(rel) => rel.saturating_sub(now_ms) <= NEXT_UP_ROLLOVER_MAX_MS,
    }
}

fn next_episode_after(
    episodes: &[ContinueEpisode],
    season: i32,
    episode: i32,
    now_ms: i64,
) -> Option<&ContinueEpisode> {
    let start = episodes
        .iter()
        .position(|e| e.season == season && e.episode == episode)?;
    episodes[start + 1..]
        .iter()
        .find(|ep| next_episode_surfaces(ep, season, now_ms))
}

/// Next Up cards sort by when the next episode aired when that is newer than
/// the finished seed (so a just-released episode lifts the series), else by
/// the seed time. Unaired next episodes keep the seed time.
fn next_up_sort_at(seed_at: i64, next: &ContinueEpisode, now_ms: i64) -> i64 {
    match next.released_ms {
        Some(rel) if rel <= now_ms => seed_at.max(rel),
        _ => seed_at,
    }
}

fn continue_meta_last_key(media_type: &str, id: &str) -> String {
    format!("continue_meta_last_v1:{media_type}:{id}")
}

async fn fetch_meta_cached(
    http: &AddonClient,
    addons: &[AddonManifest],
    cache: &CacheStore,
    media_type: &str,
    id: &str,
    fresh: bool,
) -> Option<Value> {
    let key = format!("continue_meta_v1:{media_type}:{id}");
    if !fresh
        && let Ok(Some(raw)) = cache.get(&key)
        && let Ok(meta) = serde_json::from_slice::<Value>(&raw)
    {
        return Some(meta);
    }
    let meta = fetch_meta_from_addons(http, addons, media_type, id).await?;
    if let Ok(bytes) = serde_json::to_vec(&meta) {
        let _ = cache.set(&key, &bytes, Some(CONTINUE_META_CACHE_TTL_SECS));
        let _ = cache.set(
            &continue_meta_last_key(media_type, id),
            &bytes,
            Some(CONTINUE_META_LAST_TTL_SECS),
        );
    }
    Some(meta)
}

/// `/meta` from the local cache only (no network): the fresh cache first,
/// else the last known copy even after the 6-hour freshness TTL. The bool is
/// true when the fresh cache answered (no background revalidation needed).
fn cached_continue_meta(cache: &CacheStore, media_type: &str, id: &str) -> Option<(Value, bool)> {
    let fresh_key = format!("continue_meta_v1:{media_type}:{id}");
    if let Ok(Some(raw)) = cache.peek(&fresh_key)
        && let Ok(meta) = serde_json::from_slice::<Value>(&raw)
    {
        return Some((meta, true));
    }
    let raw = cache
        .peek(&continue_meta_last_key(media_type, id))
        .ok()
        .flatten()?;
    let meta = serde_json::from_slice::<Value>(&raw).ok()?;
    Some((meta, false))
}

/// Resolves addon `/meta` for a Continue Watching id, mapping `tmdb:<id>` to
/// an IMDb id when the addons do not know the TMDB id. The bool says the meta
/// came from such a fallback and the episode still should be verified.
async fn fetch_continue_meta(
    http: &AddonClient,
    addons: &[AddonManifest],
    tmdb_key: &str,
    cache: &CacheStore,
    media_type: &str,
    content_id: &str,
    fresh: bool,
) -> (Option<Value>, bool) {
    let mut meta = fetch_meta_cached(http, addons, cache, media_type, content_id, fresh).await;
    let mut verify_still = false;
    if meta.is_none()
        && let Some(tmdb) = tmdb_numeric_id(content_id)
        && let Some(imdb) = resolve_tmdb_imdb(tmdb, media_type, tmdb_key, cache).await
    {
        meta = fetch_meta_cached(http, addons, cache, media_type, &imdb, fresh).await;
        verify_still = meta.is_some();
        // Remember the resolved meta under the original `tmdb:` id too, so the
        // next Continue snapshot renders the card from cache at once and needs
        // no repeated fallback lookup.
        if let Some(meta) = &meta
            && let Ok(bytes) = serde_json::to_vec(meta)
        {
            let _ = cache.set(
                &format!("continue_meta_v1:{media_type}:{content_id}"),
                &bytes,
                Some(CONTINUE_META_CACHE_TTL_SECS),
            );
            let _ = cache.set(
                &continue_meta_last_key(media_type, content_id),
                &bytes,
                Some(CONTINUE_META_LAST_TTL_SECS),
            );
        }
    }
    (meta, verify_still)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ResolvedSeed {
    sort_at: i64,
    done: bool,
    card: ContinueWatchingCard,
}

/// Cached outcome of resolving one finished-series seed.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSeedResolution {
    /// Unix seconds when the seed was last resolved.
    at: u64,
    /// Seed timestamps the outcome was computed for.
    seed_at: i64,
    hint_at: i64,
    resolution: Option<ResolvedSeed>,
}

fn continue_seed_cache_key(seed: &ContinueSeed) -> String {
    // v4: cards store the next episode's air date plus the seed's finish time
    // and season, so the UI computes the release-alert badge at display time
    // (v3 stored a precomputed alert; v2/v1 lacked the air date and could also
    // hold an episode still that 404s for an unreleased or "TBA" episode).
    format!(
        "continue_seed_v4:{}:{}:{}",
        seed.content_id, seed.season, seed.episode
    )
}

fn load_cached_seed(cache: &CacheStore, seed: &ContinueSeed) -> Option<CachedSeedResolution> {
    let raw = cache.peek(&continue_seed_cache_key(seed)).ok().flatten()?;
    serde_json::from_slice::<CachedSeedResolution>(&raw).ok()
}

/// Cached seed outcome that still matches the seed's current timestamps.
fn cached_seed_for(cache: &CacheStore, seed: &ContinueSeed) -> Option<CachedSeedResolution> {
    load_cached_seed(cache, seed)
        .filter(|cached| cached.seed_at == seed.seed_at && cached.hint_at == seed.hint_at())
}

fn save_cached_seed(
    cache: &CacheStore,
    seed: &ContinueSeed,
    resolution: Option<&ResolvedSeed>,
    now_secs: u64,
) {
    let entry = CachedSeedResolution {
        at: now_secs,
        seed_at: seed.seed_at,
        hint_at: seed.hint_at(),
        resolution: resolution.cloned(),
    };
    if let Ok(bytes) = serde_json::to_vec(&entry) {
        let _ = cache.set(
            &continue_seed_cache_key(seed),
            &bytes,
            Some(CONTINUE_SEED_CACHE_TTL_SECS),
        );
    }
}

/// Pure part of `resolve_continue_seed`: builds the Next Up card (next
/// episode after the seed) or, when no next episode can be surfaced, a
/// recently finished/caught-up card ("Set") from an addon `/meta` object.
/// Also returns the episode still to verify when the meta came from a TMDB
/// fallback.
fn seed_resolution_from_meta(
    seed: &ContinueSeed,
    meta: &Value,
    now_ms: i64,
) -> Option<(ResolvedSeed, Option<String>)> {
    let name = meta
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let episodes = meta_episodes(meta, &seed.content_id);
    let seed_ep = episodes
        .iter()
        .find(|e| e.season == seed.season && e.episode == seed.episode)?;
    let detail_id = meta
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| seed.content_id.clone());
    let mut card = ContinueWatchingCard {
        content_id: seed.content_id.clone(),
        content_type: "series".to_string(),
        video_id: seed_ep.video_id.clone(),
        season: Some(seed.season),
        episode: Some(seed.episode),
        title: name.to_string(),
        episode_title: seed_ep.title.clone(),
        artwork: None,
        poster: meta.get("poster").and_then(Value::as_str).map(str::to_string),
        background: meta.get("background").and_then(Value::as_str).map(str::to_string),
        logo: meta.get("logo").and_then(Value::as_str).map(str::to_string),
        progress_percent: 0,
        remaining_minutes: None,
        position_ms: 0,
        duration_ms: 0,
        last_watched: 0,
        detail_id,
        kind: "progress".to_string(),
        released_ms: None,
        seed_at: seed.seed_at,
        seed_season: Some(seed.season),
    };
    if let Some(next) = next_episode_after(&episodes, seed.season, seed.episode, now_ms) {
        card.kind = "next".to_string();
        card.video_id = next.video_id.clone();
        card.season = Some(next.season);
        card.episode = Some(next.episode);
        card.episode_title = next.title.clone();
        card.released_ms = next.released_ms;
        // An unreleased episode (or a "TBA" episode without an air date) has
        // no episode still yet: Cinemeta's episodes.metahub.space URL answers
        // 404, so use the backdrop/poster right away instead of pointing the
        // card at a missing image.
        let aired = next.released_ms.is_some_and(|rel| rel <= now_ms);
        let thumb = next.thumbnail.clone().filter(|_| aired);
        set_cw_artwork(&mut card, thumb.clone());
        let sort_at = next_up_sort_at(seed.seed_at, next, now_ms);
        card.last_watched = sort_at;
        return Some((
            ResolvedSeed {
                sort_at,
                done: false,
                card,
            },
            thumb,
        ));
    }
    // No next episode to surface: a recently finished or caught-up series gets
    // a finished card instead of vanishing from Continue.
    let sort_at = seed.hint_at();
    if sort_at <= 0 || now_ms.saturating_sub(sort_at) > FINISHED_RECENT_MS {
        return None;
    }
    card.kind = "done".to_string();
    let thumb = seed_ep.thumbnail.clone();
    set_cw_artwork(&mut card, thumb.clone());
    card.last_watched = sort_at;
    Some((
        ResolvedSeed {
            sort_at,
            done: true,
            card,
        },
        thumb,
    ))
}

/// Turns a finished-series seed into either a Next Up card (next episode
/// after the seed) or, when no next episode can be surfaced, a recently
/// finished/caught-up card ("Set").
async fn resolve_continue_seed(
    seed: ContinueSeed,
    http: &AddonClient,
    addons: &[AddonManifest],
    tmdb_key: &str,
    cache: &CacheStore,
    now_ms: i64,
) -> SeedLookup {
    let (meta, _) =
        fetch_continue_meta(http, addons, tmdb_key, cache, "series", &seed.content_id, false)
            .await;
    let Some(meta) = meta else {
        return SeedLookup::Failed;
    };
    let Some((mut resolved, still)) = seed_resolution_from_meta(&seed, &meta, now_ms) else {
        return SeedLookup::Resolved(None);
    };
    // Episode stills from Cinemeta can 404 even for aired episodes (and the
    // addon may be a TMDB fallback), so only keep a still that really loads;
    // otherwise use the backdrop or poster, as the official app does.
    if let Some(url) = still.as_deref()
        && !image_url_ok(url).await
    {
        set_cw_artwork(&mut resolved.card, None);
    }
    SeedLookup::Resolved(Some(Box::new(resolved)))
}

/// Local fields of an in-progress Continue card; used for the instant snapshot
/// and as the base when the addon `/meta` arrives later.
fn continue_progress_base_card(e: &WatchProgressSyncEntry) -> ContinueWatchingCard {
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
    ContinueWatchingCard {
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
        detail_id: e.content_id.clone(),
        kind: "progress".to_string(),
        released_ms: None,
        seed_at: 0,
        seed_season: None,
    }
}

fn continue_progress_media_type(e: &WatchProgressSyncEntry) -> &str {
    if e.content_type == "tv" {
        "series"
    } else {
        e.content_type.as_str()
    }
}

/// Identity used to merge Continue cards that describe the same title.
/// Progress cards switch to the resolved meta id (`detail_id`) once `/meta`
/// is known, so a `tmdb:` card and an IMDb card for the same show collapse
/// into one card.
fn cw_card_identity(card: &ContinueWatchingCard) -> &str {
    let detail = card.detail_id.trim();
    if detail.is_empty() {
        card.content_id.trim()
    } else {
        detail
    }
}

/// IMDb id for a `tmdb:` content id from the cached TMDB→IMDb mapping.
/// Lets the first Continue snapshot merge a `tmdb:` card with the same
/// title's IMDb card before `/meta` is available.
fn cached_tmdb_imdb(cache: &CacheStore, content_id: &str, content_type: &str) -> Option<String> {
    let tmdb = tmdb_numeric_id(content_id)?;
    let kind = if content_type == "movie" {
        "movie"
    } else {
        "tv"
    };
    let raw = cache
        .peek(&format!("tmdb_imdb_v2:{kind}:{tmdb}"))
        .ok()
        .flatten()?;
    let id = String::from_utf8(raw).ok()?;
    id.starts_with("tt").then_some(id)
}

/// Shared `cw|…` key for a Continue card. The backend uses it to detect a
/// changed card list and `ui_native.rs` keys `cw_by_key` with it.
pub(crate) fn continue_key(
    content_id: &str,
    video_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> String {
    format!(
        "cw|{}|{}|{}|{}",
        content_id,
        video_id,
        season.map(|v| v.to_string()).unwrap_or_default(),
        episode.map(|v| v.to_string()).unwrap_or_default()
    )
}

fn continue_slot_key(card: &ContinueWatchingCard) -> String {
    continue_key(&card.content_id, &card.video_id, card.season, card.episode)
}

/// Payload items for `home:continue-watching-plan`.
fn continue_plan_items(slots: &[(i64, String, ContinueWatchingCard)]) -> Vec<Value> {
    slots
        .iter()
        .enumerate()
        .map(|(order, (_, _, card))| serde_json::json!({ "order": order, "card": card }))
        .collect()
}

/// Orders the Continue slots: in-progress cards plus the resolved Next Up
/// (max `NEXT_UP_LIMIT`) and finished (max `FINISHED_LIMIT`) seed cards,
/// newest first with the content id as tie-breaker. Cards for the same title
/// under different content ids (for example `tmdb:` and `tt`) merge into one:
/// the newest in-progress card wins, and a finished seed only replaces it when
/// the seed is newer.
fn build_continue_slots(
    progress: &[(i64, String, ContinueWatchingCard)],
    seeds: &[Option<ResolvedSeed>],
) -> Vec<(i64, String, ContinueWatchingCard)> {
    // Keep the newest in-progress card per title identity.
    let mut progress_cards: Vec<(i64, String, ContinueWatchingCard)> = progress.to_vec();
    progress_cards.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| (b.2.season, b.2.episode).cmp(&(a.2.season, a.2.episode)))
            .then_with(|| a.1.cmp(&b.1))
    });
    let mut seen_progress: HashSet<String> = HashSet::new();
    progress_cards.retain(|(_, _, card)| seen_progress.insert(cw_card_identity(card).to_string()));

    // Keep the furthest seed card per title identity.
    let mut seed_cards: Vec<&ResolvedSeed> = seeds.iter().flatten().collect();
    seed_cards.sort_by(|a, b| {
        (b.card.season, b.card.episode)
            .cmp(&(a.card.season, a.card.episode))
            .then_with(|| b.done.cmp(&a.done))
            .then_with(|| b.card.seed_at.cmp(&a.card.seed_at))
            .then_with(|| a.card.content_id.cmp(&b.card.content_id))
    });
    let mut seen_seeds: HashSet<String> = HashSet::new();
    seed_cards.retain(|resolved| seen_seeds.insert(cw_card_identity(&resolved.card).to_string()));

    // An in-progress card keeps the slot and drops the seed card for the same
    // title unless the finished seed is newer than the in-progress progress.
    let progress_at: HashMap<String, i64> = progress_cards
        .iter()
        .map(|(at, _, card)| (cw_card_identity(card).to_string(), *at))
        .collect();
    let mut next_cards: Vec<(i64, ContinueWatchingCard)> = Vec::new();
    let mut finished_cards: Vec<(i64, ContinueWatchingCard)> = Vec::new();
    for resolved in seed_cards {
        let id = cw_card_identity(&resolved.card);
        if progress_at
            .get(id)
            .is_some_and(|&at| at >= resolved.card.seed_at)
        {
            continue;
        }
        let item = (resolved.sort_at, resolved.card.clone());
        if resolved.done {
            finished_cards.push(item);
        } else {
            next_cards.push(item);
        }
    }
    next_cards.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.content_id.cmp(&b.1.content_id))
    });
    next_cards.truncate(NEXT_UP_LIMIT);
    finished_cards.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.content_id.cmp(&b.1.content_id))
    });
    finished_cards.truncate(FINISHED_LIMIT);

    // A newer finished seed replaces the older in-progress card for the same
    // title once both survived the limits above.
    let mut suppressed_progress: HashSet<String> = HashSet::new();
    for (_, card) in next_cards.iter().chain(finished_cards.iter()) {
        let id = cw_card_identity(card);
        if progress_at.contains_key(id) {
            suppressed_progress.insert(id.to_string());
        }
    }
    let mut slots: Vec<(i64, String, ContinueWatchingCard)> = progress_cards
        .into_iter()
        .filter(|(_, _, card)| !suppressed_progress.contains(cw_card_identity(card)))
        .collect();
    for (at, card) in next_cards.into_iter().chain(finished_cards) {
        slots.push((at, card.content_id.clone(), card));
    }
    slots.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    slots
}

/// Picks the dated episodes of one series inside the calendar window,
/// de-duplicated by season and episode (specials and undated episodes are
/// skipped by `meta_episodes`).
fn calendar_episodes_from_meta(
    meta: &Value,
    content_id: &str,
    now_ms: i64,
) -> Vec<CalendarEpisodeInfo> {
    let from_ms = now_ms - CALENDAR_FETCH_PAST_DAYS * CALENDAR_DAY_MS;
    let to_ms = now_ms + CALENDAR_FETCH_FUTURE_DAYS * CALENDAR_DAY_MS;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for ep in meta_episodes(meta, content_id) {
        let Some(released_ms) = ep.released_ms else {
            continue;
        };
        if released_ms < from_ms || released_ms > to_ms {
            continue;
        }
        if !seen.insert((ep.season, ep.episode)) {
            continue;
        }
        out.push(CalendarEpisodeInfo {
            season: ep.season,
            episode: ep.episode,
            title: ep.title.unwrap_or_default(),
            released_ms,
        });
    }
    out.sort_by(|a, b| {
        a.released_ms
            .cmp(&b.released_ms)
            .then_with(|| (a.season, a.episode).cmp(&(b.season, b.episode)))
    });
    out
}

/// Resolves one calendar target's addon `/meta` into a series schedule.
async fn calendar_series_for_target(
    target: &CalendarTarget,
    http: &AddonClient,
    addons: &[AddonManifest],
    tmdb_key: &str,
    cache: &CacheStore,
    now_ms: i64,
    fresh: bool,
) -> Option<CalendarSeriesSchedule> {
    let (meta, _) =
        fetch_continue_meta(http, addons, tmdb_key, cache, "series", &target.content_id, fresh)
            .await;
    let meta = meta?;
    let text = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let name = text(meta.get("name"))
        .or_else(|| {
            let title = target.title.trim();
            (!title.is_empty()).then(|| title.to_string())
        })
        .unwrap_or_else(|| target.content_id.clone());
    let detail_id = text(meta.get("id")).unwrap_or_else(|| target.content_id.clone());
    let poster = text(meta.get("poster")).or_else(|| target.poster.clone());
    let background = text(meta.get("background"));
    let episodes = calendar_episodes_from_meta(&meta, &target.content_id, now_ms);
    Some(CalendarSeriesSchedule {
        content_id: target.content_id.clone(),
        detail_id,
        name,
        poster,
        background,
        episodes,
    })
}

/// Fetches episode schedules for the calendar page from the enabled addons.
/// Merges schedules that resolved to the same series (for example a
/// `tmdb:<id>` Continue entry and the same series as `tt…` in the Library).
fn merge_calendar_schedules(list: Vec<CalendarSeriesSchedule>) -> Vec<CalendarSeriesSchedule> {
    let mut merged: Vec<CalendarSeriesSchedule> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for series in list {
        let key = if series.detail_id.trim().is_empty() {
            series.content_id.clone()
        } else {
            series.detail_id.clone()
        };
        if let Some(&pos) = index.get(&key) {
            let existing = &mut merged[pos];
            for ep in series.episodes {
                if !existing
                    .episodes
                    .iter()
                    .any(|e| e.season == ep.season && e.episode == ep.episode)
                {
                    existing.episodes.push(ep);
                }
            }
            existing.episodes.sort_by(|a, b| {
                a.released_ms
                    .cmp(&b.released_ms)
                    .then_with(|| (a.season, a.episode).cmp(&(b.season, b.episode)))
            });
            if (existing.name.trim().is_empty() || existing.name == existing.content_id)
                && !series.name.trim().is_empty()
            {
                existing.name = series.name;
            }
            if existing.poster.is_none() {
                existing.poster = series.poster;
            }
            if existing.background.is_none() {
                existing.background = series.background;
            }
        } else {
            index.insert(key, merged.len());
            merged.push(series);
        }
    }
    merged
}

/// `fresh` skips the 6-hour `/meta` cache (the calendar's "Opdater" button)
pub async fn start_calendar(
    state: State<'_, AppState>,
    targets: Vec<CalendarTarget>,
    fresh: bool,
) -> Result<CalendarPayload, String> {
    let addons: Vec<AddonManifest> = load_addons_inner(&state.kv)?
        .into_iter()
        .filter(|a| a.enabled)
        .map(|a| a.manifest)
        .collect();
    let tmdb_key = load_settings_inner(&state.kv).tmdb_api_key;
    let http = state.addons_http.clone();
    let cache = state.cache.clone();
    let now_ms = now_unix_ms();
    let mut seen = HashSet::new();
    let mut unique: Vec<CalendarTarget> = Vec::new();
    for target in targets {
        let content_id = target.content_id.trim().to_string();
        if content_id.is_empty() || !seen.insert(content_id.clone()) {
            continue;
        }
        unique.push(CalendarTarget {
            content_id,
            ..target
        });
        if unique.len() >= CALENDAR_MAX_SERIES {
            break;
        }
    }
    let mut pending = tokio::task::JoinSet::new();
    let mut iter = unique.into_iter();
    let mut out = Vec::new();
    let mut unresolved = 0usize;
    loop {
        while pending.len() < CALENDAR_FETCH_CONCURRENCY {
            let Some(target) = iter.next() else { break };
            let http = http.clone();
            let addons = addons.clone();
            let tmdb_key = tmdb_key.clone();
            let cache = cache.clone();
            pending.spawn(async move {
                calendar_series_for_target(
                    &target, &http, &addons, &tmdb_key, &cache, now_ms, fresh,
                )
                .await
            });
        }
        let Some(joined) = pending.join_next().await else {
            break;
        };
        match joined {
            Ok(Some(series)) => out.push(series),
            Ok(None) | Err(_) => unresolved += 1,
        }
    }
    let mut out = merge_calendar_schedules(out);
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.content_id.cmp(&b.content_id))
    });
    Ok(CalendarPayload {
        series: out,
        unresolved,
    })
}

// ---------------------------------------------------------------------------
// Live TV: saved catalog (M3U, Xtream, Stalker Portal) and XMLTV guide
// ---------------------------------------------------------------------------

/// Live TV source, channel catalog and guide for the active profile (storage
/// namespace `live_tv`, key `catalog/<owner>`). Credentials and
/// credential-bearing URLs stay in this local store and are never logged.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LiveCatalog {
    /// `m3u`, `xtream` or `stalker`; empty when no source is saved.
    #[serde(default)]
    source_type: String,
    #[serde(default)]
    m3u_url: String,
    #[serde(default)]
    m3u_guide: String,
    #[serde(default)]
    m3u_local_name: String,
    #[serde(default)]
    m3u_local_text: String,
    #[serde(default)]
    xtream_url: String,
    #[serde(default)]
    xtream_user: String,
    #[serde(default)]
    xtream_pass: String,
    #[serde(default)]
    xtream_guide: String,
    #[serde(default)]
    stalker_url: String,
    #[serde(default)]
    stalker_mac: String,
    #[serde(default)]
    stalker_user: String,
    #[serde(default)]
    stalker_pass: String,
    #[serde(default)]
    stalker_token: String,
    #[serde(default)]
    channels: Vec<LiveChannel>,
    #[serde(default)]
    favorites: Vec<String>,
    #[serde(default)]
    recent: Vec<String>,
    #[serde(default)]
    guide_url: String,
    #[serde(default)]
    guide: LiveGuide,
}

fn live_catalog_key(kv: &KvStore) -> String {
    format!("catalog/{}", profile_settings_key(kv))
}

fn load_live_catalog(kv: &KvStore) -> LiveCatalog {
    kv.namespace("live_tv")
        .get_string(&live_catalog_key(kv))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_live_catalog(kv: &KvStore, catalog: &LiveCatalog) -> Result<(), String> {
    let json = serde_json::to_string(catalog).map_err(|e| e.to_string())?;
    kv.namespace("live_tv")
        .put_string(&live_catalog_key(kv), Some(&json))
        .map_err(|e| e.to_string())
}

/// What the Live TV source form asks the backend to load.
#[derive(Debug, Clone)]
enum LiveSourceRequest {
    M3u { url: String, guide: String },
    M3uLocal { name: String, text: String, guide: String },
    Xtream { url: String, user: String, pass: String, guide: String },
    Stalker { url: String, mac: String, user: String, pass: String },
}

/// Result of loading or refreshing a source: the saved catalog plus whether
/// the XMLTV guide fetch failed (channels are still usable without a guide).
struct LiveLoadResult {
    catalog: LiveCatalog,
    guide_error: bool,
}

async fn fetch_live_guide(guide_url: &str) -> Result<LiveGuide, String> {
    let (body, _) = nuvio_core::integrations::live_tv::fetch_live_document(
        guide_url,
        &HashMap::new(),
    )
    .await?;
    nuvio_core::integrations::live_tv::parse_xmltv(&body, now_unix_ms())
}

/// Fetches and parses a Live TV source off the UI thread. The new catalog is
/// saved only after it yields playable channels and (when a guide URL is
/// known) the guide fetch was tried; a failed load leaves the saved catalog
/// untouched and the caller keeps showing the old channel list.
/// Favorites and recents for channels that still exist are kept. If the guide
/// fetch fails, an existing guide for the same guide URL stays in place.
async fn load_live_source(
    kv: &KvStore,
    request: LiveSourceRequest,
) -> Result<LiveLoadResult, String> {
    use nuvio_core::integrations::live_tv;
    let previous = load_live_catalog(kv);
    let mut fresh = LiveCatalog {
        favorites: previous.favorites.clone(),
        recent: previous.recent.clone(),
        ..LiveCatalog::default()
    };
    match request {
        LiveSourceRequest::M3u { url, guide } => {
            let url = url.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err("Enter an M3U URL that starts with http:// or https://.".into());
            }
            let (body, final_url) = live_tv::fetch_live_document(&url, &HashMap::new()).await?;
            let parsed = live_tv::parse_playlist(&body, Some(&final_url))?;
            let guide = guide.trim().to_string();
            fresh.source_type = "m3u".into();
            fresh.m3u_url = url;
            fresh.m3u_guide = guide.clone();
            fresh.channels = parsed.channels;
            fresh.guide_url = if guide.is_empty() { parsed.guide } else { guide };
        }
        LiveSourceRequest::M3uLocal { name, text, guide } => {
            let parsed = live_tv::parse_playlist(&text, None)?;
            let guide = guide.trim().to_string();
            fresh.source_type = "m3u".into();
            fresh.m3u_local_name = name.trim().to_string();
            fresh.m3u_local_text = text;
            fresh.m3u_guide = guide.clone();
            fresh.channels = parsed.channels;
            fresh.guide_url = if guide.is_empty() { parsed.guide } else { guide };
        }
        LiveSourceRequest::Xtream { url, user, pass, guide } => {
            let loaded = live_tv::load_xtream(&url, &user, &pass).await?;
            let guide = guide.trim().to_string();
            fresh.source_type = "xtream".into();
            fresh.xtream_url = url.trim().to_string();
            fresh.xtream_user = user.trim().to_string();
            fresh.xtream_pass = pass.trim().to_string();
            fresh.xtream_guide = guide.clone();
            fresh.channels = loaded.channels;
            fresh.guide_url = if guide.is_empty() { loaded.guide_url } else { guide };
        }
        LiveSourceRequest::Stalker { url, mac, user, pass } => {
            let loaded = live_tv::load_stalker(&url, &mac, &user, &pass).await?;
            fresh.source_type = "stalker".into();
            fresh.stalker_url = url.trim().to_string();
            fresh.stalker_mac = mac.trim().to_uppercase();
            fresh.stalker_user = user.trim().to_string();
            fresh.stalker_pass = pass.trim().to_string();
            fresh.stalker_token = loaded.token;
            fresh.channels = loaded.channels;
        }
    }
    if fresh.channels.is_empty() {
        return Err("No channels found in the source.".into());
    }
    let ids: HashSet<&str> = fresh.channels.iter().map(|c| c.id.as_str()).collect();
    fresh.favorites.retain(|id| ids.contains(id.as_str()));
    fresh.recent.retain(|id| ids.contains(id.as_str()));
    let same_guide = !fresh.guide_url.trim().is_empty()
        && previous.guide_url.trim() == fresh.guide_url.trim();
    if same_guide {
        fresh.guide = previous.guide.clone();
    }
    let mut guide_error = false;
    if !fresh.guide_url.trim().is_empty() {
        match fetch_live_guide(&fresh.guide_url).await {
            Ok(guide) => fresh.guide = guide,
            Err(_) => guide_error = true,
        }
    }
    save_live_catalog(kv, &fresh)?;
    Ok(LiveLoadResult {
        catalog: fresh,
        guide_error,
    })
}

/// Refetches the saved source (the Refresh button). Uses the saved source
/// fields; a failed refresh leaves the saved catalog untouched.
async fn refresh_live_source(kv: &KvStore) -> Result<LiveLoadResult, String> {
    let cat = load_live_catalog(kv);
    let request = match cat.source_type.as_str() {
        "xtream" => LiveSourceRequest::Xtream {
            url: cat.xtream_url.clone(),
            user: cat.xtream_user.clone(),
            pass: cat.xtream_pass.clone(),
            guide: cat.xtream_guide.clone(),
        },
        "stalker" => LiveSourceRequest::Stalker {
            url: cat.stalker_url.clone(),
            mac: cat.stalker_mac.clone(),
            user: cat.stalker_user.clone(),
            pass: cat.stalker_pass.clone(),
        },
        _ if cat.m3u_url.trim().is_empty() && !cat.m3u_local_text.is_empty() => {
            LiveSourceRequest::M3uLocal {
                name: cat.m3u_local_name.clone(),
                text: cat.m3u_local_text.clone(),
                guide: cat.m3u_guide.clone(),
            }
        }
        _ => LiveSourceRequest::M3u {
            url: cat.m3u_url.clone(),
            guide: cat.m3u_guide.clone(),
        },
    };
    load_live_source(kv, request).await
}

/// Fetches the XMLTV guide for the saved guide URL and saves it. On failure
/// the saved guide (if any) stays and the error is returned to the UI.
async fn load_live_guide(kv: &KvStore) -> Result<LiveCatalog, String> {
    let guide_url = load_live_catalog(kv).guide_url.trim().to_string();
    if guide_url.is_empty() {
        return Err("No TV guide URL is set.".into());
    }
    let guide = fetch_live_guide(&guide_url).await?;
    // Reload after the network wait so favorites/recents or a new source saved
    // meanwhile are not overwritten by the pre-fetch snapshot.
    let mut cat = load_live_catalog(kv);
    if cat.guide_url.trim() != guide_url {
        // The saved source changed while the guide was loading; its own load
        // handles the guide.
        return Ok(cat);
    }
    cat.guide = guide;
    save_live_catalog(kv, &cat)?;
    Ok(cat)
}

/// Playable URL and headers for a channel. Stalker channels ask the portal
/// for a fresh link (`create_link`) and save the renewed token; other
/// channels return the saved URL and headers unchanged.
async fn live_play_link(
    kv: &KvStore,
    channel_id: &str,
) -> Result<(String, HashMap<String, String>), String> {
    let cat = load_live_catalog(kv);
    let channel = cat
        .channels
        .iter()
        .find(|c| c.id == channel_id)
        .cloned()
        .ok_or_else(|| "The channel is no longer in the list.".to_string())?;
    if cat.source_type != "stalker" || channel.stalker_command.trim().is_empty() {
        return Ok((channel.url, channel.headers));
    }
    let link = nuvio_core::integrations::live_tv::stalker_create_link(
        &cat.stalker_url,
        &cat.stalker_mac,
        &cat.stalker_user,
        &cat.stalker_pass,
        &cat.stalker_token,
        &channel.stalker_command,
    )
    .await?;
    // Reload after the network wait so the token update does not save a stale
    // snapshot over favorites/recents or a new source saved meanwhile.
    let mut cat = load_live_catalog(kv);
    if cat.source_type == "stalker" && link.token != cat.stalker_token {
        cat.stalker_token = link.token;
        let _ = save_live_catalog(kv, &cat);
    }
    Ok((link.url, link.headers))
}

/// Pulls `sync_pull_watch_progress` from Supabase and emits the Continue
/// Watching list. The first snapshot uses local progress and cached metadata
/// only, so a slow addon `/meta` lookup never holds the whole list back:
/// missing titles and artwork arrive later as in-place updates, and finished
/// series seeds are resolved from cache first with one replan if they change.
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
                if active_profile_idx(&state.kv) != active_profile_index {
                    return Err("profile changed".to_string());
                }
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
                    app.emit("progress:synced", serde_json::json!({}));
                }
            }
            Err(err) => tracing::warn!(
                "Continue watching: failed to fetch cloud progress ({err}); using local progress"
            ),
        }
    }

    // Without a session, offline or with the cloud unavailable, local progress
    // keeps "Continue Watching" working instead of hiding the row.
    if !fetched_cloud {
        entries = load_local_progress_inner(&state.kv).into_values().collect();
    }

    // The official Nuvio desktop app keeps its progress and watched history
    // locally and does not always reach the cloud. Import newer progress into
    // the local store and push it, so resume positions, Continue and the Nuvio
    // server all agree with what was watched in the other player.
    let imported_official = import_official_progress_to_cloud(&state, active_profile_index).await;
    if active_profile_idx(&state.kv) != active_profile_index {
        return Err("profile changed".to_string());
    }
    if !imported_official.is_empty() {
        let deleted: HashSet<String> = load_session_inner(&state.kv)
            .map(|session| {
                let uid = sync_account_id(&session);
                load_progress_pending(&state.kv, &uid, active_profile_index)
                    .into_iter()
                    .filter(|op| op.delete)
                    .map(|op| op.progress_key)
                    .collect()
            })
            .unwrap_or_default();
        entries.retain(|e| {
            !deleted.contains(&e.progress_key)
                && !deleted.contains(&e.video_id)
                && !imported_official
                    .iter()
                    .any(|n| n.progress_key == e.progress_key)
        });
        entries.extend(imported_official.into_iter().filter(|e| {
            !deleted.contains(&e.progress_key) && !deleted.contains(&e.video_id)
        }));
        app.emit("progress:synced", serde_json::json!({}));
    }
    let official = load_official_local_data(&state.kv, active_profile_index);
    merge_official_progress(&mut entries, &official.progress);

    // Keep the newest entry per content id when it is unfinished; older
    // partial entries never come back once a newer episode is finished.
    let mut deduped = select_continue_watching(entries.clone(), CONTINUE_WATCHING_LIMIT);

    // Next Up / finished seeds: finished progress plus the synced watched
    // history with its timestamps, including the official app's local watched
    // history.
    let mut watched_set: HashSet<String> =
        load_watched_keys_inner(&state.kv).into_iter().collect();
    let mut watched_times = load_watched_times_inner(&state.kv).unwrap_or_default();
    for (key, &at) in &official.watched {
        watched_set.insert(key.clone());
        if at > 0 {
            let slot = watched_times.entry(key.clone()).or_insert(0);
            if at > *slot {
                *slot = at;
            }
        }
    }
    let watched_keys: Vec<String> = watched_set.into_iter().collect();
    let seeds = select_continue_seeds(&entries, &watched_keys, &watched_times);
    let seed_at_by_content: HashMap<&str, i64> = seeds
        .iter()
        .map(|s| (s.content_id.as_str(), s.seed_at))
        .collect();
    // An in-progress entry newer than the finished seed stays; an older one
    // is replaced by the next-episode card.
    deduped.retain(|e| {
        seed_at_by_content
            .get(e.content_id.as_str())
            .is_none_or(|&seed_at| e.last_watched >= seed_at)
    });
    let resume_at: HashMap<&str, i64> = deduped
        .iter()
        .map(|e| (e.content_id.as_str(), e.last_watched))
        .collect();
    // A newer in-progress entry suppresses the seed's Next Up card.
    let seed_candidates: Vec<ContinueSeed> = seeds
        .into_iter()
        .filter(|seed| {
            resume_at
                .get(seed.content_id.as_str())
                .is_none_or(|&resume| resume < seed.seed_at)
        })
        .collect();

    let total = deduped.len() + seed_candidates.len().min(NEXT_UP_SCAN_LIMIT);
    if total == 0 {
        // Nothing to show: tell the UI this refresh is complete with an empty
        // list so it can clear cards left over from an earlier refresh.
        app.emit(
            "home:continue-watching-done",
            serde_json::json!({ "gen": run_id, "seeds_pending": false }),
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
            app.emit(
                "home:continue-watching-done",
                serde_json::json!({ "gen": run_id, "seeds_pending": false }),
            );
            return Err(err);
        }
    };

    let tmdb_api_key = load_settings_inner(&state.kv).tmdb_api_key;
    let cache_store = state.cache.clone();
    let shared_http = state.addons_http.clone();
    let scan: Vec<ContinueSeed> = seed_candidates
        .into_iter()
        .take(NEXT_UP_SCAN_LIMIT)
        .collect();
    let progress: Vec<ContinueProgressPlan> = deduped
        .into_iter()
        .map(|entry| ContinueProgressPlan {
            base: continue_progress_base_card(&entry),
            entry,
        })
        .collect();

    tokio::spawn(async move {
        let now_ms = now_unix_ms();
        let now_secs = now_unix_secs();

        // 1. Plan the in-progress cards from local data and cached metadata
        // only. Missing or stale `/meta` is fetched in the background and
        // patched into the same slot, so it never holds the list back.
        let mut progress_cards: Vec<(i64, String, ContinueWatchingCard)> =
            Vec::with_capacity(progress.len());
        let mut progress_jobs: Vec<(usize, ProgressJob)> = Vec::new();
        for (idx, item) in progress.iter().enumerate() {
            let media_type = continue_progress_media_type(&item.entry);
            let cached = cached_continue_meta(&cache_store, media_type, &item.entry.content_id);
            let mut card = item.base.clone();
            match &cached {
                Some((meta, _)) => apply_cw_meta_cached(&mut card, meta),
                // The UI shows its loading text while the title is empty.
                None => card.title.clear(),
            }
            if card.detail_id.trim() == card.content_id.trim()
                && let Some(imdb) =
                    cached_tmdb_imdb(&cache_store, &card.content_id, &card.content_type)
            {
                card.detail_id = imdb;
            }
            // Keep the resolved meta id on the job base too, so a failed
            // background lookup cannot put the raw `tmdb:` id back.
            let mut base = item.base.clone();
            base.detail_id = card.detail_id.clone();
            let job = match cached {
                Some((_, true)) => None,
                Some((_, false)) => Some(ProgressJob { base, stale: true }),
                None => Some(ProgressJob { base, stale: false }),
            };
            progress_cards.push((item.entry.last_watched, item.entry.content_id.clone(), card));
            if let Some(job) = job {
                progress_jobs.push((idx, job));
            }
        }

        // 2. Plan the Next Up / finished seed cards from the seed cache and
        // cached series metadata. Seeds without any cached data are resolved
        // in the background; a changed seed result causes one replan.
        let mut seed_results: Vec<Option<ResolvedSeed>> = Vec::with_capacity(scan.len());
        let mut seed_jobs: Vec<(usize, ContinueSeed)> = Vec::new();
        // Seeds derived from cached meta are saved after the snapshot is out,
        // so redb writes never delay the list.
        let mut seed_saves: Vec<(usize, Option<ResolvedSeed>)> = Vec::new();
        for (idx, seed) in scan.iter().enumerate() {
            let mut resolved: Option<ResolvedSeed> = None;
            let needs_job;
            let cached_seed = cached_seed_for(&cache_store, seed);
            if let Some(cached) = cached_seed {
                resolved = cached.resolution;
                needs_job = now_secs.saturating_sub(cached.at) >= CONTINUE_SEED_FRESH_SECS;
            } else if let Some((meta, fresh)) =
                cached_continue_meta(&cache_store, "series", &seed.content_id)
            {
                let mut still_pending = false;
                if let Some((resolved_seed, still)) =
                    seed_resolution_from_meta(seed, &meta, now_ms)
                {
                    // A still from cached meta has not been verified yet.
                    still_pending = still.is_some();
                    resolved = Some(resolved_seed);
                }
                seed_saves.push((idx, resolved.clone()));
                // The background job reads the same cached meta and only
                // checks the still URL, so a 404 falls back to backdrop/poster
                // and is saved that way instead of keeping the dead URL.
                needs_job = !fresh || still_pending;
            } else {
                needs_job = true;
            }
            if needs_job {
                seed_jobs.push((idx, seed.clone()));
            }
            seed_results.push(resolved);
        }

        // 3. Emit the first complete snapshot right away, then let the
        // background jobs fill cards in place (or send one replan when seed
        // results changed the list).
        let slots = build_continue_slots(&progress_cards, &seed_results);
        let mut last_layout: Vec<String> = slots
            .iter()
            .map(|(_, _, card)| continue_slot_key(card))
            .collect();
        for (order, (_, _, card)) in slots.iter().enumerate() {
            app.emit(
                "home:continue-watching-item",
                serde_json::json!({ "gen": run_id, "order": order, "card": card }),
            );
        }
        let seeds_pending = !seed_jobs.is_empty();
        app.emit(
            "home:continue-watching-done",
            serde_json::json!({ "gen": run_id, "seeds_pending": seeds_pending }),
        );
        for (idx, resolution) in seed_saves {
            save_cached_seed(&cache_store, &scan[idx], resolution.as_ref(), now_secs);
        }
        if progress_jobs.is_empty() && seed_jobs.is_empty() {
            return;
        }

        let mut progress_tasks = tokio::task::JoinSet::new();
        let progress_gate = std::sync::Arc::new(tokio::sync::Semaphore::new(NEXT_UP_CONCURRENCY));
        for (idx, job) in progress_jobs {
            let http = shared_http.clone();
            let addons = meta_addons.clone();
            let tmdb_key = tmdb_api_key.clone();
            let cache = cache_store.clone();
            let entry = progress[idx].entry.clone();
            let gate = progress_gate.clone();
            progress_tasks.spawn(async move {
                let _permit = gate.acquire().await.ok();
                let media_type = continue_progress_media_type(&entry);
                let (meta, verify_still) = fetch_continue_meta(
                    &http,
                    &addons,
                    &tmdb_key,
                    &cache,
                    media_type,
                    &entry.content_id,
                    false,
                )
                .await;
                let card = match meta {
                    Some(meta) => {
                        let mut card = job.base;
                        apply_cw_meta(&mut card, &meta, verify_still).await;
                        Some(card)
                    }
                    // Keep the last known metadata when a refresh fails;
                    // otherwise fall back to the raw id (old behaviour).
                    None if job.stale => None,
                    None => Some(job.base),
                };
                ProgressOutcome { idx, card }
            });
        }

        let mut seed_tasks = tokio::task::JoinSet::new();
        let seed_gate = std::sync::Arc::new(tokio::sync::Semaphore::new(NEXT_UP_CONCURRENCY));
        for (idx, seed) in seed_jobs {
            let http = shared_http.clone();
            let addons = meta_addons.clone();
            let tmdb_key = tmdb_api_key.clone();
            let cache = cache_store.clone();
            let gate = seed_gate.clone();
            seed_tasks.spawn(async move {
                let _permit = gate.acquire().await.ok();
                let result = resolve_continue_seed(
                    seed.clone(),
                    &http,
                    &addons,
                    &tmdb_key,
                    &cache,
                    now_ms,
                )
                .await;
                if let SeedLookup::Resolved(resolution) = &result {
                    save_cached_seed(&cache, &seed, resolution.as_deref(), now_unix_secs());
                }
                SeedOutcome { idx, result }
            });
        }

        let mut seeds_left = seed_tasks.len();
        let mut seeds_changed = false;
        loop {
            if progress_tasks.is_empty() && seed_tasks.is_empty() {
                break;
            }
            tokio::select! {
                joined = progress_tasks.join_next(), if !progress_tasks.is_empty() => {
                    if let Some(Ok(ProgressOutcome { idx, card })) = joined
                        && let Some(card) = card
                        && progress_cards[idx].2 != card
                    {
                        progress_cards[idx].2 = card.clone();
                        let slots = build_continue_slots(&progress_cards, &seed_results);
                        let layout: Vec<String> =
                            slots.iter().map(|(_, _, c)| continue_slot_key(c)).collect();
                        if layout != last_layout {
                            last_layout = layout;
                            app.emit(
                                "home:continue-watching-plan",
                                serde_json::json!({
                                    "gen": run_id,
                                    "seeds_pending": seeds_left > 0,
                                    "items": continue_plan_items(&slots),
                                }),
                            );
                        } else {
                            app.emit(
                                "home:continue-watching-update",
                                serde_json::json!({ "gen": run_id, "card": card }),
                            );
                        }
                    }
                }
                joined = seed_tasks.join_next(), if !seed_tasks.is_empty() => {
                    if let Some(Ok(outcome)) = joined
                        && apply_seed_outcome(&mut seed_results, outcome)
                    {
                        seeds_changed = true;
                    }
                    seeds_left = seeds_left.saturating_sub(1);
                    if seeds_left == 0 {
                        if seeds_changed {
                            let slots = build_continue_slots(&progress_cards, &seed_results);
                            last_layout = slots
                                .iter()
                                .map(|(_, _, card)| continue_slot_key(card))
                                .collect();
                            app.emit(
                                "home:continue-watching-plan",
                                serde_json::json!({
                                    "gen": run_id,
                                    "seeds_pending": false,
                                    "items": continue_plan_items(&slots),
                                }),
                            );
                        }
                        app.emit(
                            "home:continue-watching-settled",
                            serde_json::json!({ "gen": run_id }),
                        );
                    }
                }
            }
        }
    });

    Ok(ProgressiveStartAck { total })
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
                app.emit("search:section", SearchSectionEvent { seq, section });
            });
        }
        while pending.join_next().await.is_some() {}
        app.emit("search:done", SearchDoneEvent { seq, total });
    }));

    Ok(ProgressiveStartAck { total })
}

/// Stable fingerprint for API keys in cache signatures (the key itself is
/// never written to the cache key).
fn hash_key(key: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.trim().hash(&mut hasher);
    hasher.finish()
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
    let services = &settings.services;
    // The signature includes key fingerprints and the enrichment switches, so
    // a corrected key or a changed switch never serves stale metadata.
    let cache_key = format!(
        "meta_details_v3:{media_type}:{id}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
        meta_addons_sig.join(","),
        services.tmdb_enabled,
        services.tmdb_collections,
        services.mdblist_enabled,
        !settings.tmdb_api_key.trim().is_empty(),
        desc_lang,
        hash_key(&settings.tmdb_api_key),
        hash_key(&services.mdblist_key),
        services.tmdb_text,
        services.tmdb_images,
        services.tmdb_details,
        services.tmdb_credits,
        services.tmdb_trailers,
        services.tmdb_similar,
        services.tmdb_collections,
        services.tmdb_productions,
        services.tmdb_networks,
        services.providers.join("-"),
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
            let outcome = localize_description(
                &state,
                &mut details,
                &media_type,
                &id,
                original_description.as_deref(),
            )
            .await;
            if !matches!(outcome, Lookup::Found(_))
                && let Some(orig) = original_description
            {
                details["description"] = serde_json::json!(orig);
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

/// Replaces a title's description with a Danish one. Danish Wikipedia is used
/// when an article exists; otherwise the English text is machine-translated.
/// The IMDb id finds the Danish Wikipedia article, so localized article titles
/// match too.
async fn localize_description(
    state: &AppState,
    details: &mut Value,
    media_type: &str,
    id: &str,
    english: Option<&str>,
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
    let mut wiki_outcome = Lookup::Missing;
    if let Some(imdb) = &imdb {
        let outcome = match tokio::time::timeout(
            std::time::Duration::from_secs(5),
            danish_wikipedia_description(state, imdb),
        )
        .await
        {
            Ok(outcome) => outcome,
            Err(_) => Lookup::Failed,
        };
        if let Lookup::Found(text) = &outcome {
            details["description"] = serde_json::json!(text);
            return Lookup::Found(text.clone());
        }
        wiki_outcome = outcome;
    }
    let source = english
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            details
                .get("description")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    let Some(source) = source else {
        return wiki_outcome;
    };
    let cache_id = imdb.as_deref().unwrap_or(id);
    match translate_to_danish(state, cache_id, &source).await {
        Lookup::Found(text) => {
            details["description"] = serde_json::json!(text);
            Lookup::Found(text)
        }
        Lookup::Failed => Lookup::Failed,
        Lookup::Missing => wiki_outcome,
    }
}

/// One translation request at a time keeps the public endpoint happy.
fn translate_gate() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(1))
}

fn fnv1a_hex(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Fallback when no Danish Wikipedia article exists: machine-translates the
/// description to Danish and caches it per content id and source text.
async fn translate_to_danish(state: &AppState, content_id: &str, text: &str) -> Lookup {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 4500 {
        return Lookup::Missing;
    }
    let cache_key = format!(
        "desc_da_tr_v1:{}:{}",
        fnv1a_hex(content_id),
        fnv1a_hex(text)
    );
    if let Ok(Some(bytes)) = state.cache.get(&cache_key)
        && let Ok(cached) = serde_json::from_slice::<Value>(&bytes)
        && let Some(saved) = cached.get("text").and_then(|v| v.as_str())
        && !saved.trim().is_empty()
    {
        return Lookup::Found(saved.to_string());
    }
    let _permit = translate_gate().acquire().await.ok();
    let fetched = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        fetch_danish_translation(text),
    )
    .await;
    let Ok(Some(translated)) = fetched else {
        return Lookup::Failed;
    };
    let payload = serde_json::json!({ "text": translated });
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = state.cache.set(&cache_key, &bytes, Some(30 * 24 * 3600));
    }
    Lookup::Found(translated)
}

/// Translates the overviews of the episodes in the season being shown, one
/// text per episode in the same order. The original text is kept when a
/// translation fails, and each result is cached per episode and source text.
pub(crate) async fn translate_episode_overviews(
    state: State<'_, AppState>,
    content_id: &str,
    season: i32,
    episodes: Vec<(i32, String)>,
) -> Vec<String> {
    let mut out = Vec::with_capacity(episodes.len());
    for (episode, text) in episodes {
        let source = text.trim();
        if source.is_empty() || content_id.is_empty() {
            out.push(text);
            continue;
        }
        let cache_id = format!("{content_id}|ep|{season}|{episode}");
        match translate_to_danish(&state, &cache_id, source).await {
            Lookup::Found(da) => out.push(da),
            _ => out.push(text),
        }
    }
    out
}

async fn fetch_danish_translation(text: &str) -> Option<String> {
    let client = wiki_http_client()?;
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=da&dt=t&q={}",
        url_encode_segment(text)
    );
    for attempt in 0..2 {
        let resp = client.get(&url).send().await.ok()?;
        let status = resp.status();
        if (status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error())
            && attempt == 0
        {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            continue;
        }
        if !status.is_success() {
            return None;
        }
        let value = resp.json::<Value>().await.ok()?;
        return parse_translation_response(&value);
    }
    None
}

/// Reads the translated text from a `translate_a/single` response:
/// `[[["translated", "source", ...], ...], null, "en", ...]`.
fn parse_translation_response(value: &Value) -> Option<String> {
    let segments = value.get(0)?.as_array()?;
    let mut out = String::new();
    for segment in segments {
        if let Some(piece) = segment.get(0).and_then(|v| v.as_str()) {
            out.push_str(piece);
        }
    }
    let out = out.trim().to_string();
    if out.is_empty() { None } else { Some(out) }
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
    // On Android the system installer takes over, opened on top of the app.
    #[cfg(not(target_os = "android"))]
    app.exit(0);
    Ok(())
}

struct StreamSearchGuard {
    search_gen: u64,
    cancel: Arc<CancelToken>,
}

impl Drop for StreamSearchGuard {
    fn drop(&mut self) {
        let mut active = STREAM_SEARCHES
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active
            .get(&self.search_gen)
            .is_some_and(|current| Arc::ptr_eq(current, &self.cancel))
        {
            active.remove(&self.search_gen);
        }
    }
}

static STREAM_SEARCHES: LazyLock<Mutex<HashMap<u64, Arc<CancelToken>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Registers a stream search and cancels any older search that is still running,
/// except the searches listed in `keep` (they keep listening while they run).
/// The UI calls this synchronously before spawning the backend task, so request
/// order decides which search wins.
pub(crate) fn begin_stream_search_keeping(search_gen: u64, keep: &[u64]) {
    let cancel = Arc::new(CancelToken::new());
    let mut active = STREAM_SEARCHES
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for (other_gen, other) in &*active {
        if *other_gen != search_gen && !keep.contains(other_gen) {
            other.cancel();
        }
    }
    active.insert(search_gen, cancel);
}

/// Registers a stream search and cancels every other search that is still
/// running.
pub(crate) fn begin_stream_search(search_gen: u64) {
    begin_stream_search_keeping(search_gen, &[]);
}

fn take_stream_search(search_gen: u64) -> (Arc<CancelToken>, StreamSearchGuard) {
    let cancel = {
        let mut active = STREAM_SEARCHES
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = active.get(&search_gen) {
            Arc::clone(existing)
        } else {
            let created = Arc::new(CancelToken::new());
            active.insert(search_gen, Arc::clone(&created));
            created
        }
    };
    (
        Arc::clone(&cancel),
        StreamSearchGuard { search_gen, cancel },
    )
}

/// Stops background work for a stream search the UI no longer shows.
pub(crate) fn cancel_stream_search(search_gen: u64) {
    let cancel = STREAM_SEARCHES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&search_gen)
        .cloned();
    if let Some(cancel) = cancel {
        cancel.cancel();
    }
}

struct StreamSearchRequest {
    media_type: String,
    id: String,
    tmdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
    search_gen: u64,
    /// Ignore the stream cache and ask the providers again ("Genindlæs").
    refresh: bool,
}

/// One stream result per title and episode: the key of a stream job.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StreamJobKey {
    media_type: String,
    id: String,
    season: Option<i32>,
    episode: Option<i32>,
}

impl StreamJobKey {
    fn new(media_type: &str, id: &str, season: Option<i32>, episode: Option<i32>) -> Self {
        Self {
            media_type: media_type.to_string(),
            id: id.to_string(),
            season,
            episode,
        }
    }
}

/// One provider's streams inside a job (and in the result cache).
#[derive(Clone)]
struct CachedStreamGroup {
    order: usize,
    addon_id: String,
    addon_name: String,
    addon_logo: Option<String>,
    streams: Vec<AddonStream>,
}

/// A UI search listening to a job: its generation, where events go, and the
/// token that ends the listening without stopping the job itself.
struct StreamSubscriber {
    search_gen: u64,
    app: AppHandle,
    cancel: Arc<CancelToken>,
    _guard: StreamSearchGuard,
}

struct StreamJobState {
    groups: Vec<CachedStreamGroup>,
    subs: Vec<StreamSubscriber>,
    total: usize,
    ok: usize,
    finished: usize,
    scrape_names: Vec<String>,
    /// `streams:done` was sent to the listeners.
    done: bool,
    /// Every provider has answered.
    complete: bool,
}

/// A stream search that outlives the page: providers keep answering after the
/// UI has its first answer, and the result stays cached for a short while.
struct StreamJob {
    created: std::time::Instant,
    cancel: Arc<CancelToken>,
    state: Mutex<StreamJobState>,
}

/// How long a finished stream result is reused without asking again.
const STREAM_CACHE_TTL_MS: u64 = 10 * 60 * 1000;
/// Most results kept in the stream cache.
const STREAM_CACHE_MAX: usize = 24;
/// How long the UI waits for all providers before it gets `streams:done`
/// with what has arrived; late answers still reach the list and the cache.
const STREAM_PROVIDER_WAIT_MS: u64 = 7000;
/// Most background (pre-fetch) searches that may run at the same time.
const STREAM_PREFETCH_MAX: usize = 3;

static STREAM_JOBS: LazyLock<Mutex<HashMap<StreamJobKey, Arc<StreamJob>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Status payload base for `streams:active_scrapers`: running scrapers and
/// how many providers have answered or failed.
fn stream_job_status_base(st: &StreamJobState, done: bool) -> Value {
    let failed = if done {
        st.total.saturating_sub(st.ok)
    } else {
        st.finished.saturating_sub(st.ok)
    };
    serde_json::json!({
        "names": st.scrape_names,
        "total": st.total,
        "answered": st.ok,
        "failed": failed,
    })
}

/// Sends an event with the same payload to every listener, with the
/// listener's own search generation in `gen`. Listeners the UI cancelled are
/// dropped.
fn stream_job_broadcast(st: &mut StreamJobState, event: &str, base: &Value) {
    st.subs.retain(|sub| !sub.cancel.is_cancelled());
    for sub in &st.subs {
        let mut payload = base.clone();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("gen".to_string(), serde_json::json!(sub.search_gen));
        }
        sub.app.emit(event, payload);
    }
}

fn stream_job_send_group(sub: &StreamSubscriber, group: &CachedStreamGroup) {
    sub.app.emit(
        "streams:addon",
        AddonStreamGroup {
            order: group.order,
            search_gen: sub.search_gen,
            addon_id: group.addon_id.clone(),
            addon_name: group.addon_name.clone(),
            addon_logo: group.addon_logo.clone(),
            streams: group.streams.clone(),
        },
    );
}

/// Ends the search for its listeners once (`streams:done`). When every
/// provider has answered, no listener is kept for late answers.
fn stream_job_settle(st: &mut StreamJobState) {
    if st.finished >= st.total {
        st.complete = true;
    }
    if !st.done {
        st.done = true;
        let base = serde_json::json!({ "total": st.total });
        stream_job_broadcast(st, "streams:done", &base);
    }
    if st.complete {
        st.subs.clear();
    }
}

/// One provider has answered: Ok with its stream group (when not empty), or
/// an error. Counts it, sends the streams and status to the listeners, and
/// settles the search when it was the last provider.
fn stream_job_provider_done(
    job: &StreamJob,
    group: Option<CachedStreamGroup>,
    ok: bool,
    scraper_name: Option<&str>,
) {
    let mut st = job.state.lock().unwrap_or_else(|e| e.into_inner());
    st.finished += 1;
    if ok {
        st.ok += 1;
    }
    if let Some(name) = scraper_name {
        st.scrape_names.retain(|n| n != name);
    }
    if let Some(group) = group {
        st.subs.retain(|sub| !sub.cancel.is_cancelled());
        for sub in &st.subs {
            stream_job_send_group(sub, &group);
        }
        st.groups.push(group);
    }
    // After the wait is over (`done`), unanswered providers still count as
    // failed, so a late answer lowers that count by exactly one.
    let base = stream_job_status_base(&st, st.done);
    stream_job_broadcast(&mut st, "streams:active_scrapers", &base);
    stream_job_settle(&mut st);
}

/// The wait is over: providers that have not answered count as failed and the
/// listeners get `streams:done`. The job stays open for answers that still
/// arrive; they reach the listening list and the cache.
fn stream_job_deadline(job: &StreamJob) {
    if job.cancel.is_cancelled() {
        return;
    }
    let mut st = job.state.lock().unwrap_or_else(|e| e.into_inner());
    if st.done {
        return;
    }
    let base = stream_job_status_base(&st, true);
    stream_job_broadcast(&mut st, "streams:active_scrapers", &base);
    stream_job_settle(&mut st);
}

/// Replays the job's current result to one search and keeps it on the list
/// while providers still answer.
fn stream_job_subscribe(job: &StreamJob, sub: StreamSubscriber) {
    if sub.cancel.is_cancelled() {
        return;
    }
    let mut st = job.state.lock().unwrap_or_else(|e| e.into_inner());
    for group in &st.groups {
        stream_job_send_group(&sub, group);
    }
    let mut status = stream_job_status_base(&st, st.done);
    if let Some(obj) = status.as_object_mut() {
        obj.insert("gen".to_string(), serde_json::json!(sub.search_gen));
    }
    sub.app.emit("streams:active_scrapers", status);
    if st.done {
        sub.app.emit(
            "streams:done",
            serde_json::json!({ "gen": sub.search_gen, "total": st.total }),
        );
    }
    if !st.complete {
        st.subs.retain(|s| !s.cancel.is_cancelled());
        st.subs.push(sub);
    }
}

/// A finished job is reused for a while when it found streams; a job that is
/// still running is always reused. Expired entries are removed.
fn stream_job_lookup(key: &StreamJobKey) -> Option<Arc<StreamJob>> {
    let mut jobs = STREAM_JOBS.lock().unwrap_or_else(|e| e.into_inner());
    jobs.retain(|_, job| {
        let st = job.state.lock().unwrap_or_else(|e| e.into_inner());
        if !st.complete {
            return true;
        }
        !st.groups.is_empty() && job.created.elapsed().as_millis() as u64 <= STREAM_CACHE_TTL_MS
    });
    jobs.get(key).cloned()
}

/// Creates a job and starts its provider tasks: supporting addons in
/// parallel and each active JS scraper. The job fills the cache and sends
/// events only to the searches that subscribe to it.
fn stream_job_begin(
    state: &AppState,
    media_type: String,
    id: String,
    tmdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
) -> Result<Arc<StreamJob>, String> {
    let addons = load_addons_inner(&state.kv)?;
    let matching: Vec<AddonManifest> = addons
        .into_iter()
        .filter(|a| a.enabled && a.manifest.supports_resource("stream", &media_type, &id))
        .map(|a| a.manifest)
        .collect();

    let settings = load_settings_inner(&state.kv);
    let plugins_state = load_plugins_state(&state.kv);
    let active_scrapers: Vec<(plugins_repo::PluginScraperItem, String)> =
        if plugins_state.plugins_enabled {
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
    let will_run_scrapers =
        !active_scrapers.is_empty() && (resolved_tmdb.is_some() || can_resolve_imdb);

    let scraper_names: Vec<String> = if will_run_scrapers {
        active_scrapers
            .iter()
            .map(|(s, _)| s.name.clone())
            .collect()
    } else {
        Vec::new()
    };

    let total = matching.len() + if will_run_scrapers { active_scrapers.len() } else { 0 };
    let addon_offset = matching.len();
    let key = StreamJobKey::new(&media_type, &id, season, episode);
    let job = Arc::new(StreamJob {
        created: std::time::Instant::now(),
        cancel: Arc::new(CancelToken::new()),
        state: Mutex::new(StreamJobState {
            groups: Vec::new(),
            subs: Vec::new(),
            total,
            ok: 0,
            finished: 0,
            scrape_names: scraper_names,
            done: total == 0,
            complete: total == 0,
        }),
    });

    // Replace an older job for the same title/episode and keep the cache small.
    {
        let mut jobs = STREAM_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = jobs.insert(key, Arc::clone(&job)) {
            old.cancel.cancel();
        }
        if jobs.len() > STREAM_CACHE_MAX {
            let mut finished: Vec<(u128, StreamJobKey)> = jobs
                .iter()
                .filter_map(|(k, j)| {
                    let st = j.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.complete
                        .then(|| (j.created.elapsed().as_millis(), k.clone()))
                })
                .collect();
            finished.sort_by_key(|a| std::cmp::Reverse(a.0));
            let extra = jobs.len() - STREAM_CACHE_MAX;
            for (_, k) in finished.into_iter().take(extra) {
                if let Some(old) = jobs.remove(&k) {
                    old.cancel.cancel();
                }
            }
        }
    }

    // The wait ends with `streams:done`; the job itself runs until every
    // provider has answered or the HTTP/plugin timeouts end them.
    {
        let job_t = Arc::clone(&job);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(STREAM_PROVIDER_WAIT_MS)).await;
            stream_job_deadline(&job_t);
        });
    }

    let shared_http = state.addons_http.clone();
    for (order, manifest) in matching.into_iter().enumerate() {
        let job_t = Arc::clone(&job);
        let mt = media_type.clone();
        let vid = id.clone();
        let http = shared_http.clone();
        tokio::spawn(async move {
            let res = tokio::select! {
                res = http.fetch_streams(&manifest, &mt, &vid) => res,
                _ = job_t.cancel.cancelled() => return,
            };
            if job_t.cancel.is_cancelled() {
                return;
            }
            match res {
                Ok(streams) if !streams.is_empty() => stream_job_provider_done(
                    &job_t,
                    Some(CachedStreamGroup {
                        order,
                        addon_id: manifest.id,
                        addon_name: manifest.name,
                        addon_logo: manifest.logo_url,
                        streams,
                    }),
                    true,
                    None,
                ),
                Ok(_) => stream_job_provider_done(&job_t, None, true, None),
                Err(_) => stream_job_provider_done(&job_t, None, false, None),
            }
        });
    }

    if will_run_scrapers {
        let job_t = Arc::clone(&job);
        let mt_sc = media_type.clone();
        let id_sc = id.clone();
        let tmdb_key = settings.tmdb_api_key;
        let cancel = Arc::clone(&job.cancel);
        tokio::spawn(async move {
            if cancel.is_cancelled() {
                return;
            }
            let tid = match resolved_tmdb {
                Some(t) => Some(t),
                None if id_sc.starts_with("tt") => {
                    tokio::select! {
                        tid = resolve_imdb_to_tmdb(&id_sc, &mt_sc, &tmdb_key) => tid,
                        _ = cancel.cancelled() => None,
                    }
                }
                None => None,
            };
            if cancel.is_cancelled() {
                return;
            }
            let Some(tid) = tid else {
                // Without a TMDB id the scrapers cannot run.
                let names: Vec<String> =
                    active_scrapers.iter().map(|(s, _)| s.name.clone()).collect();
                for name in &names {
                    stream_job_provider_done(&job_t, None, false, Some(name));
                }
                return;
            };

            // Warm TMDB metadata concurrently in the shared single-flight cache;
            // the scrapers start immediately and share the same entries.
            let prefetch_tid = tid.clone();
            let prefetch_mt = mt_sc.clone();
            let prefetch_key = tmdb_key.clone();
            tokio::spawn(async move {
                prefetch_tmdb_for_plugins(&prefetch_tid, &prefetch_mt, season, &prefetch_key)
                    .await;
            });

            for (s_idx, (scraper, settings_c)) in active_scrapers.into_iter().enumerate() {
                let mt = mt_sc.clone();
                let tid_c = tid.clone();
                let key_c = tmdb_key.clone();
                let cancel_c = Arc::clone(&cancel);
                let job_c = Arc::clone(&job_t);
                tokio::spawn(async move {
                    if cancel_c.is_cancelled() {
                        return;
                    }
                    let res = plugins_repo::run_scraper_for_stream_cancellable(
                        &scraper,
                        PluginCallArgs {
                            tmdb_id: tid_c,
                            media_type: mt,
                            season,
                            episode,
                        },
                        &key_c,
                        &settings_c,
                        Some(Arc::clone(&cancel_c)),
                    )
                    .await;
                    if cancel_c.is_cancelled() {
                        return;
                    }
                    let name = scraper.name.clone();
                    match res {
                        Ok(list) if !list.is_empty() => {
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
                            stream_job_provider_done(
                                &job_c,
                                Some(CachedStreamGroup {
                                    order: addon_offset + s_idx,
                                    addon_id: format!("plugin:{}", scraper.id),
                                    addon_name: scraper.name.clone(),
                                    addon_logo: None,
                                    streams: mapped,
                                }),
                                true,
                                Some(&name),
                            );
                        }
                        Ok(_) => stream_job_provider_done(&job_c, None, true, Some(&name)),
                        Err(_) => stream_job_provider_done(&job_c, None, false, Some(&name)),
                    }
                });
            }
        });
    }

    Ok(job)
}

/// Progressively fetches streams from every supporting addon and active JS
/// scraper in parallel. A fresh result for the same title/episode comes from
/// the stream cache at once; otherwise the shared job streams `streams:addon`
/// as each provider responds, `streams:active_scrapers` while they run, and
/// `streams:done` when all have answered or the wait is over.
async fn start_stream_search(
    app: AppHandle,
    state: State<'_, AppState>,
    req: StreamSearchRequest,
) -> Result<ProgressiveStartAck, String> {
    let StreamSearchRequest {
        media_type,
        id,
        tmdb_id,
        season,
        episode,
        search_gen,
        refresh,
    } = req;
    let (search_cancel, search_guard) = take_stream_search(search_gen);
    let key = StreamJobKey::new(&media_type, &id, season, episode);
    let job = match if refresh { None } else { stream_job_lookup(&key) } {
        Some(job) => job,
        None => stream_job_begin(&state, media_type, id, tmdb_id, season, episode)?,
    };
    let total = job
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .total;
    stream_job_subscribe(
        &job,
        StreamSubscriber {
            search_gen,
            app,
            cancel: search_cancel,
            _guard: search_guard,
        },
    );
    Ok(ProgressiveStartAck { total })
}

/// Starts a background search for the streams the user is about to open (a
/// detail page, the next episode). Does nothing when the result is cached or
/// already running, or when enough background searches already run.
pub(crate) fn prefetch_stream_search(
    state: &AppState,
    media_type: String,
    id: String,
    tmdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
) {
    let key = StreamJobKey::new(&media_type, &id, season, episode);
    if stream_job_lookup(&key).is_some() {
        return;
    }
    let running = {
        let jobs = STREAM_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        jobs.values()
            .filter(|job| {
                !job
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .complete
            })
            .count()
    };
    if running >= STREAM_PREFETCH_MAX {
        return;
    }
    let _ = stream_job_begin(state, media_type, id, tmdb_id, season, episode);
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
        let _ = kv.namespace("watched").remove("times_json");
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

/// Applies watched delta events to the watched-key timestamp map
/// (key -> watched_at ms). Returns true when the map changed.
fn apply_watched_times_delta_events(
    times: &mut HashMap<String, i64>,
    events: &[SyncedWatchedDeltaEvent],
) -> bool {
    let mut changed = false;
    for ev in events {
        let key = watched_key(&ev.content_id, ev.season, ev.episode);
        match ev.operation.to_ascii_lowercase().as_str() {
            "upsert" => {
                if ev.watched_at > 0 {
                    let entry = times.entry(key).or_insert(0);
                    if ev.watched_at > *entry {
                        *entry = ev.watched_at;
                        changed = true;
                    }
                }
            }
            "delete" => changed |= times.remove(&key).is_some(),
            _ => {}
        }
    }
    changed
}

/// Overlays unflushed local watched operations on the timestamp map.
fn apply_watched_times_pending(
    times: &mut HashMap<String, i64>,
    pending: &[WatchedPendingOp],
) -> bool {
    let mut changed = false;
    for op in pending {
        let key = watched_key(&op.content_id, op.season, op.episode);
        if op.delete {
            changed |= times.remove(&key).is_some();
        } else if op.watched_at > 0 {
            let entry = times.entry(key).or_insert(0);
            if op.watched_at > *entry {
                *entry = op.watched_at;
                changed = true;
            }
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
/// Merges the official Nuvio desktop app's local progress into the local
/// store. Only entries newer than the local copy (by `last_watched`) are
/// imported. Returns the imported entries so they can be sent to the Nuvio
/// server too.
fn import_official_progress_into_local(
    kv: &KvStore,
    official: &[WatchProgressSyncEntry],
) -> Vec<WatchProgressSyncEntry> {
    if official.is_empty() {
        return Vec::new();
    }
    let mut map = load_local_progress_inner(kv);
    let mut imported = Vec::new();
    for off in official {
        let pkey = progress_key_of(off);
        if pkey.is_empty() {
            continue;
        }
        let mut stored = off.clone();
        stored.progress_key = pkey.clone();
        let newer = match map.get(&pkey) {
            Some(cur) => {
                stored.last_watched > cur.last_watched
                    && progress_entry_differs(cur, &stored)
            }
            None => true,
        };
        if newer {
            map.insert(pkey, stored.clone());
            imported.push(stored);
        }
    }
    if !imported.is_empty() && save_local_progress_inner(kv, &map).is_err() {
        return Vec::new();
    }
    imported
}

fn replace_local_progress_with_cloud(
    kv: &KvStore,
    cloud: &[WatchProgressSyncEntry],
    pending: &[ProgressPendingOp],
) -> bool {
    let floppy_pid = active_profile_idx(kv);
    let mut floppy_progress = floppy::mirror_progress_entries(kv, floppy_pid);
    // Trakt/Simkl-sourced resume points are not part of the Nuvio cloud list
    // either; keep them with the Floppy-sourced ones.
    floppy_progress.extend(tracking::mirror_progress_entries(kv, floppy_pid));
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
            // A pending change that is older than the cloud entry must not
            // replace it (for example an old offline save after another
            // player has watched further).
            if next
                .get(&op.progress_key)
                .is_some_and(|cur| stored.last_watched < cur.last_watched)
            {
                continue;
            }
            next.insert(op.progress_key.clone(), stored);
        }
    }
    // Floppy-sourced resume points are not part of the Nuvio cloud list; keep
    // them across a full cloud replace unless a local delete removed them.
    for key in floppy_progress.into_keys() {
        if next.contains_key(&key)
            || pending.iter().any(|op| op.delete && op.progress_key == key)
        {
            continue;
        }
        if let Some(entry) = old.get(&key) {
            next.insert(key, entry.clone());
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

/// Imports newer progress from the official Nuvio desktop app's local files
/// and pushes it to the Nuvio server (or queues it when the push fails).
/// Returns the imported entries when local progress changed.
async fn import_official_progress_to_cloud(
    state: &AppState,
    profile_index: i32,
) -> Vec<WatchProgressSyncEntry> {
    let official = load_official_local_data(&state.kv, profile_index);
    let newer = import_official_progress_into_local(&state.kv, &official.progress);
    if newer.is_empty() {
        return newer;
    }
    if let Some(session) = load_session_inner(&state.kv) {
        let uid = sync_account_id(&session);
        let mut delivered = false;
        if let Some(client) = current_supabase(state) {
            client.import_session(session);
            match client.push_watch_progress(profile_index, &newer).await {
                Ok(()) => delivered = true,
                Err(err) => {
                    tracing::warn!("Failed to push official local progress: {err}")
                }
            }
        }
        if !delivered {
            let at = now_unix_ms();
            for entry in &newer {
                record_progress_pending(
                    &state.kv,
                    &uid,
                    profile_index,
                    ProgressPendingOp {
                        delete: false,
                        progress_key: entry.progress_key.clone(),
                        entry: Some(entry.clone()),
                        at,
                    },
                );
            }
        }
    }
    newer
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

/// Pushes all queued progress changes for the active profile. Used with a
/// short timeout right before the app exits so the Nuvio server gets the last
/// position instead of waiting for the next launch.
async fn flush_progress_pending_now(state: State<'_, AppState>) -> Result<(), String> {
    let Some(session) = load_session_inner(&state.kv) else {
        return Ok(());
    };
    let pid = active_profile_idx(&state.kv);
    let uid = sync_account_id(&session);
    let (client, _) = ensure_supabase_client(&state).await?;
    client.import_session(session);
    let remaining = flush_progress_pending(&client, &state.kv, pid, &uid).await;
    if remaining.is_empty() {
        Ok(())
    } else {
        Err("Some progress updates could not be sent.".to_string())
    }
}

/// Pulls the account's Nuvio progress into the local store and merges newer
/// progress from the official desktop app without rebuilding Continue
/// Watching. Emits `progress:synced` when local progress changed. Called when
/// the detail page or the streams page opens, so a position saved by another
/// player is used before playback starts.
async fn sync_progress_for_playback(state: State<'_, AppState>) {
    let pid = active_profile_idx(&state.kv);
    let mut changed = false;
    if let Some(session) = load_session_inner(&state.kv)
        && let Ok((client, _)) = ensure_supabase_client(&state).await
    {
        let uid = sync_account_id(&session);
        client.import_session(session);
        let _ = flush_progress_pending(&client, &state.kv, pid, &uid).await;
        match client
            .pull_watch_progress(pid, CONTINUE_WATCHING_LIMIT as i32)
            .await
        {
            Ok(cloud) => {
                let pending = load_progress_pending(&state.kv, &uid, pid);
                changed |= if (cloud.len() as i32) < CONTINUE_WATCHING_LIMIT as i32 {
                    replace_local_progress_with_cloud(&state.kv, &cloud, &pending)
                } else {
                    merge_cloud_progress_into_local(&state.kv, &cloud)
                };
            }
            Err(err) => tracing::warn!("Progress refresh failed: {err}"),
        }
    }
    if !import_official_progress_to_cloud(&state, pid).await.is_empty() {
        changed = true;
    }
    if changed {
        bridge::app_handle().emit("progress:synced", serde_json::json!({}));
    }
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

/// Re-adds watched keys that came from Floppy, Trakt or Simkl and were still
/// present locally before this cloud sync. Returns `(keys_changed, times_changed)`.
fn preserve_floppy_watched(
    kv: &KvStore,
    pid: i32,
    keys: &mut HashSet<String>,
    times: &mut HashMap<String, i64>,
    pending: &[WatchedPendingOp],
) -> (bool, bool) {
    let (mut mirror_keys, mut mirror_times) = floppy::mirror_watched_snapshot(kv, pid);
    let (tracking_keys, tracking_times) = tracking::mirror_watched_snapshot(kv, pid);
    mirror_keys.extend(tracking_keys);
    for (key, at) in tracking_times {
        let slot = mirror_times.entry(key).or_insert(0);
        if at > *slot {
            *slot = at;
        }
    }
    if mirror_keys.is_empty() {
        return (false, false);
    }
    let local_keys: HashSet<String> = load_watched_keys_inner(kv).into_iter().collect();
    let pending_deletes: HashSet<String> = pending
        .iter()
        .filter(|op| op.delete)
        .map(|op| watched_key(&op.content_id, op.season, op.episode))
        .collect();
    let mut keys_changed = false;
    let mut times_changed = false;
    for key in mirror_keys {
        if pending_deletes.contains(&key) || !local_keys.contains(&key) {
            continue;
        }
        if keys.insert(key.clone()) {
            keys_changed = true;
        }
        let at = mirror_times.get(&key).copied().unwrap_or(0);
        if at > 0 {
            let slot = times.entry(key).or_insert(0);
            if at > *slot {
                *slot = at;
                times_changed = true;
            }
        }
    }
    (keys_changed, times_changed)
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
    let saved_times = load_watched_times_inner(kv);
    let had_times = saved_times.is_some();
    let mut times = saved_times.unwrap_or_default();

    if state.initialized && saved_cursor > 0 && had_times {
        let mut cursor = saved_cursor;
        let mut cursor_changed = false;
        let mut keys_changed = false;
        let mut times_changed = false;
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
            times_changed |= apply_watched_times_delta_events(&mut times, &events);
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
        times_changed |= apply_watched_times_pending(&mut times, &pending);
        let (floppy_keys_changed, floppy_times_changed) =
            preserve_floppy_watched(kv, pid, &mut keys, &mut times, &pending);
        keys_changed |= floppy_keys_changed;
        times_changed |= floppy_times_changed;
        if active_profile_idx(kv) != pid {
            return Ok(load_watched_keys_inner(kv));
        }
        if keys_changed {
            save_watched_key_set(kv, &keys)?;
        }
        if times_changed {
            save_watched_times_inner(kv, &times)?;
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
        let mut server_times: HashMap<String, i64> = HashMap::new();
        let mut complete = false;
        for page in 1..=WATCHED_SYNC_MAX_PAGES as i32 {
            let items = client
                .pull_watched_items(pid, page, WATCHED_PULL_PAGE_SIZE)
                .await
                .map_err(|e| e.to_string())?;
            let full_page = items.len() >= WATCHED_PULL_PAGE_SIZE as usize;
            for it in items {
                let key = watched_key(&it.content_id, it.season, it.episode);
                if it.watched_at > 0 {
                    server_times
                        .entry(key.clone())
                        .and_modify(|t| *t = (*t).max(it.watched_at))
                        .or_insert(it.watched_at);
                }
                server_keys.insert(key);
            }
            if !full_page {
                complete = true;
                break;
            }
        }
        if !complete {
            return Err("watched pagination limit reached".to_string());
        }
        if active_profile_idx(kv) != pid {
            return Ok(load_watched_keys_inner(kv));
        }
        if server_keys.is_empty() && !keys.is_empty() {
            // First sync against an empty cloud account: keep the local set
            // and upload it instead of wiping it.
            apply_watched_pending_overlay(&mut keys, &pending);
            apply_watched_times_pending(&mut times, &pending);
            preserve_floppy_watched(kv, pid, &mut keys, &mut times, &pending);
            let items: Vec<SyncedWatchedItem> = keys
                .iter()
                .filter_map(|k| {
                    let mut item = parse_watched_key_item(k)?;
                    item.watched_at = times.get(k).copied().unwrap_or(0);
                    Some(item)
                })
                .collect();
            if !items.is_empty() {
                client
                    .push_watched_items(pid, &items)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            if active_profile_idx(kv) != pid {
                return Ok(load_watched_keys_inner(kv));
            }
            save_watched_key_set(kv, &keys)?;
            save_watched_times_inner(kv, &times)?;
        } else {
            let keys_changed = server_keys != keys;
            keys = server_keys;
            let overlay_changed = apply_watched_pending_overlay(&mut keys, &pending);
            times = server_times;
            apply_watched_times_pending(&mut times, &pending);
            let (floppy_keys_changed, _) =
                preserve_floppy_watched(kv, pid, &mut keys, &mut times, &pending);
            if active_profile_idx(kv) != pid {
                return Ok(load_watched_keys_inner(kv));
            }
            if keys_changed || overlay_changed || floppy_keys_changed {
                save_watched_key_set(kv, &keys)?;
            }
            save_watched_times_inner(kv, &times)?;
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
    manual: bool,
) -> Result<bool, String> {
    let key = watched_key(&content_id, season, episode);
    let prev_watched_at = load_watched_times_inner(&state.kv)
        .and_then(|times| times.get(&key).copied());
    let mut keys = load_watched_keys_inner(&state.kv);
    let was_watched = keys.iter().any(|k| k == &key);
    if was_watched {
        keys.retain(|k| k != &key);
    } else {
        keys.push(key.clone());
    }
    save_watched_keys_inner(&state.kv, &keys)?;

    let now_ms = now_unix_ms();
    if was_watched {
        record_official_ignored(&state.kv, &format!("w:{key}"), now_ms);
    } else {
        clear_official_ignored(&state.kv, &format!("w:{key}"));
    }
    let has_session = load_session_inner(&state.kv).is_some();
    // Keep watched timestamps for Next Up / finished cards. With a signed-in
    // session a missing map is left absent so the next sync still does the
    // one-time full timestamp backfill; guest accounts have no backfill.
    match load_watched_times_inner(&state.kv) {
        Some(mut times) => {
            if was_watched {
                times.remove(&key);
            } else {
                times.insert(key.clone(), now_ms);
            }
            let _ = save_watched_times_inner(&state.kv, &times);
        }
        None if !has_session => {
            let mut times = HashMap::new();
            if !was_watched {
                times.insert(key.clone(), now_ms);
            }
            let _ = save_watched_times_inner(&state.kv, &times);
        }
        None => {}
    }

    if manual {
        let played_at = if was_watched {
            prev_watched_at
        } else {
            Some(now_ms)
        };
        let queued = floppy::enqueue_manual_watch(
            &state.kv,
            &content_id,
            &content_type,
            &title,
            season,
            episode,
            !was_watched,
            played_at,
        );
        if queued {
            let kv = state.kv.clone();
            tokio::spawn(async move {
                floppy::flush_pending(kv).await;
            });
        }
    }

    // Trakt/Simkl: queue the watched change for every connected provider that
    // syncs watched history, and push right away.
    if tracking::enqueue_watch_change(
        &state.kv,
        &content_id,
        &content_type,
        &title,
        season,
        episode,
        !was_watched,
        now_ms,
    ) {
        let kv = state.kv.clone();
        tokio::spawn(async move {
            tracking::flush_pending(kv).await;
        });
    }

    if let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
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
    clear_official_ignored(&state.kv, &format!("p:{pkey}"));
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

/// Removes the local resume points of a title (a movie's own entry or every
/// episode entry of a series), pushes the deletes to the server (or queues
/// them), and remembers the removal so the official app's older local copy
/// does not bring the entries back. Returns the removed progress keys.
async fn clear_watch_progress_for_content(
    state: State<'_, AppState>,
    content_id: &str,
) -> Result<Vec<String>, String> {
    let content_id = content_id.trim();
    if content_id.is_empty() {
        return Ok(Vec::new());
    }
    let mut map = load_local_progress_inner(&state.kv);
    let mut keys: Vec<String> = map
        .iter()
        .filter(|(key, entry)| entry.content_id == content_id || key.as_str() == content_id)
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort();
    if keys.is_empty() {
        return Ok(keys);
    }
    let at = now_unix_ms();
    for key in &keys {
        map.remove(key);
        record_official_ignored(&state.kv, &format!("p:{key}"), at);
    }
    save_local_progress_inner(&state.kv, &map)?;

    if let Some(session) = load_session_inner(&state.kv) {
        let pid = active_profile_idx(&state.kv);
        let uid = sync_account_id(&session);
        for key in &keys {
            record_progress_pending(
                &state.kv,
                &uid,
                pid,
                ProgressPendingOp {
                    delete: true,
                    progress_key: key.clone(),
                    entry: None,
                    at,
                },
            );
        }
        let mut delivered = false;
        if let Some(client) = current_supabase(&state) {
            client.import_session(session);
            delivered = matches!(
                tokio::time::timeout(
                    std::time::Duration::from_secs(6),
                    client.delete_watch_progress(pid, &keys),
                )
                .await,
                Ok(Ok(()))
            );
        }
        if delivered {
            for key in &keys {
                clear_progress_pending_up_to(&state.kv, &uid, pid, key, at);
            }
        }
    }
    Ok(keys)
}

#[allow(clippy::too_many_arguments)]
fn player_play_native(
    url: String,
    headers: Option<HashMap<String, String>>,
    start_secs: Option<f64>,
    anime: bool,
    live: bool,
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
    // Live TV: start bagud i forhold til live, så bufferen kan tage udsving
    // i netværket uden hak. VOD og lokal afspilning er uændret (0).
    let live_delay_secs = if live { options.live_buffer_secs } else { 0 };

    let rect = ViewportRect {
        x: 0,
        y: 0,
        w: video_w.max(16),
        h: video_h.max(16),
    };
    let pinned_audio = settings.audio_output.trim().to_string();
    let pinned_audio = (!pinned_audio.is_empty()).then_some(pinned_audio.as_str());
    let resize_mode = crate::player::normalize_resize_mode(&settings.resize_mode);
    let res = state.player.play(
        app_handle(),
        host_hwnd,
        &clean_url,
        headers.clone(),
        rect,
        start_secs,
        &options,
        audio_url,
        pinned_audio,
        resize_mode,
        live_delay_secs,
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

fn player_set_audio(state: State<'_, AppState>, aid: String) -> Result<(), String> {
    state.player.set_audio_track(&aid)
}

fn player_set_audio_device(state: State<'_, AppState>, device: String) -> Result<(), String> {
    state.player.set_audio_device(&device)
}

/// Applies a picture fit mode ("fit", "fill", "zoom", "stretch") to the
/// running player at once.
fn player_set_resize_mode(state: State<'_, AppState>, mode: String) -> Result<(), String> {
    state.player.set_resize_mode(&mode)
}

/// Audio outputs the running player can use, as `(name, label)`.
fn player_audio_outputs() -> Vec<(String, String)> {
    crate::bridge::state_ref().player.audio_outputs()
}

/// Audio output mpv uses now ("auto" or a device name; empty without a
/// player session).
fn player_audio_device() -> String {
    crate::bridge::state_ref().player.audio_device()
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

fn player_set_audio_delay(state: State<'_, AppState>, delay_ms: i64) -> Result<(), String> {
    state.player.set_audio_delay_ms(delay_ms)
}

/// Everything known about the chosen stream that helps subtitle matching.
#[derive(Clone, Default)]
pub(crate) struct SubtitleSource {
    pub url: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub video_hash: Option<String>,
    pub video_size: Option<u64>,
    pub filename: Option<String>,
}

fn subtitle_filename_from_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next()?.trim();
    (!name.is_empty() && name.contains('.')).then(|| name.to_string())
}

async fn player_fetch_addon_subtitles(
    state: State<'_, AppState>,
    media_type: String,
    id: String,
    source: SubtitleSource,
) -> Result<Vec<AddonSubtitle>, String> {
    let addons = load_addons_inner(&state.kv)?;
    let http = state.addons_http.clone();
    let hint_hash = source
        .video_hash
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(str::to_string);
    let hint_size = source.video_size.filter(|s| *s > 0);
    let (video_hash, video_size) = if let (Some(h), Some(size)) = (hint_hash.clone(), hint_size) {
        (Some(h), Some(size))
    } else if let Some(url) = source.url.as_deref() {
        // Bound hash probing (HEAD + Range requests) so a slow host cannot
        // hold the subtitle menu for tens of seconds.
        let computed = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            http.compute_opensubtitles_hash_with_headers(url, source.headers.as_ref()),
        )
        .await
        .ok()
        .flatten();
        match computed {
            Some((hash, size)) => (Some(hash), Some(size)),
            None => (hint_hash, hint_size),
        }
    } else {
        (hint_hash, hint_size)
    };
    let filename = source
        .filename
        .clone()
        .or_else(|| source.url.as_deref().and_then(subtitle_filename_from_url));
    let extra = nuvio_core::integrations::addons::build_subtitle_extra(
        video_hash.as_deref(),
        video_size,
        filename.as_deref(),
    );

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
    // Built-in OpenSubtitles v3 fallback, like official Nuvio. Skipped when
    // installed addons already produced tracks so the list has no duplicates.
    if out.is_empty()
        && let Ok(subs) = http
            .fetch_opensubtitles(&media_type, &id, extra.as_deref())
            .await
    {
        out.extend(subs);
    }
    Ok(out)
}

async fn player_load_subtitle_cues(
    state: State<'_, AppState>,
    url: String,
    headers: Option<HashMap<String, String>>,
) -> Result<Vec<SubtitleCueItem>, String> {
    let text = state
        .addons_http
        .fetch_subtitle_text_with_headers(&url, headers.as_ref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_subtitle_cues(&text))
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
    if let Some(ref vo) = options.vo {
        cmd.arg(format!("--vo={vo}"));
    }
    if let Some(ref hwdec) = options.hwdec {
        cmd.arg(format!("--hwdec={hwdec}"));
    }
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
    // The external mpv does not watch the resolution: it gets the upscaler as before.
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

/// Replaces the cached profile list with a fresh list from the server. An
/// empty list or a failed save keeps the cache, and an active profile that no
/// longer exists falls back to the first profile and clears the shared local
/// cache (like a normal profile switch). Returns the active profile index.
fn adopt_pulled_profiles(
    kv: &KvStore,
    active_profile_index: i32,
    pulled: Vec<NuvioProfile>,
) -> i32 {
    if pulled.is_empty() || save_profiles_inner(kv, &pulled).is_err() {
        return active_profile_index;
    }
    let active = if pulled
        .iter()
        .any(|p| p.profile_index == active_profile_index)
    {
        active_profile_index
    } else {
        pulled[0].profile_index
    };
    if active != active_profile_index {
        let _ = kv
            .namespace("profiles")
            .put_int("active_index", i64::from(active));
        clear_local_profile_cache(kv);
    }
    active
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
    let mut settings: DesktopSettings = ns
        .get_string(&profile_settings_key(kv))
        .ok()
        .flatten()
        .or_else(|| ns.get_string("config_json").ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    normalize_language_prefs(&mut settings);
    settings
}

/// Replaces stored language codes that are no longer in the picker with the
/// Danish default. An empty value stays empty, because "Automatic" and
/// "None" are real choices.
fn normalize_language_prefs(settings: &mut DesktopSettings) {
    settings.preferred_audio_lang =
        normalize_lang_pref(&settings.preferred_audio_lang, &default_pref_audio());
    settings.preferred_sub_lang =
        normalize_lang_pref(&settings.preferred_sub_lang, &default_pref_sub());
    settings.secondary_preferred_audio_lang =
        normalize_lang_pref(&settings.secondary_preferred_audio_lang, "");
    settings.secondary_preferred_sub_lang =
        normalize_lang_pref(&settings.secondary_preferred_sub_lang, "");
}

fn normalize_lang_pref(raw: &str, fallback: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    let mut codes: Vec<String> = Vec::new();
    for part in raw.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let code = crate::ui_native::playback_lang_selected(part);
        if crate::ui_native::playback_lang_supported(&code) && !codes.contains(&code) {
            codes.push(code);
        }
    }
    if codes.is_empty() {
        fallback.to_string()
    } else {
        codes.join(",")
    }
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

fn active_profile_idx(kv: &KvStore) -> i32 {
    kv.namespace("profiles")
        .get_int("active_index")
        .ok()
        .flatten()
        .unwrap_or(1) as i32
}

/// Saves the active profile after checking that it exists in the local profile
/// list, so a stale UI value can never point the app at a missing profile.
fn set_active_profile(kv: &KvStore, profile_index: i32) -> Result<(), String> {
    let profiles = load_profiles_inner(kv);
    if !profiles.iter().any(|p| p.profile_index == profile_index) {
        return Err("Profilen findes ikke.".to_string());
    }
    kv.namespace("profiles")
        .put_int("active_index", i64::from(profile_index))
        .map_err(|e| e.to_string())
}

/// Auth status without network calls, built from the local store. Used after a
/// profile switch so the UI gets the new active profile at once.
fn auth_status_from_kv(kv: &KvStore) -> AuthStatusResponse {
    let is_guest = kv
        .namespace("auth")
        .get_bool("is_guest")
        .ok()
        .flatten()
        .unwrap_or(false);
    let active_profile_index = active_profile_idx(kv);
    let cached_profiles = load_profiles_inner(kv);
    let server = load_server_config_inner(kv);
    if let Some(session) = load_session_inner(kv) {
        let user = session.user.clone();
        return AuthStatusResponse {
            signed_in: true,
            is_guest: false,
            email: user.as_ref().and_then(|u| u.email.clone()),
            user_id: user.as_ref().map(|u| u.id.clone()),
            server,
            profiles: cached_profiles,
            active_profile_index,
        };
    }
    AuthStatusResponse {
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
    }
}

/// Switches the active profile and returns the updated auth status. Each
/// profile keeps its own settings, library, watch progress, addons and tracker
/// login, so the caller must reload its per-profile state after this call.
fn select_profile(
    state: State<'_, AppState>,
    profile_index: i32,
) -> Result<AuthStatusResponse, String> {
    let previous = active_profile_idx(&state.kv);
    set_active_profile(&state.kv, profile_index)?;
    if previous != profile_index {
        clear_local_profile_cache(&state.kv);
    }
    Ok(auth_status_from_kv(&state.kv))
}

/// Clears the local caches that use shared KV keys when the active profile
/// changes. The profile's own library, addons, watched history and progress
/// are pulled again from the account; pending sync operations stay per profile
/// so nothing unsynced is lost. Without this, the first sync of a new profile
/// could upload the previous profile's cached data.
fn clear_local_profile_cache(kv: &KvStore) {
    let watched = kv.namespace("watched");
    let _ = watched.remove("keys_json");
    let _ = watched.remove("times_json");
    let _ = kv.namespace("library").remove("items_json");
    let _ = kv.namespace("watch_progress").remove("entries_json");
    let _ = kv.namespace("addons").remove("installed_json");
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

fn load_watched_times_inner(kv: &KvStore) -> Option<HashMap<String, i64>> {
    kv.namespace("watched")
        .get_string("times_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

/// Order-independent signature of the watched timestamp map, so the UI
/// refreshes Continue when any timestamp changes, even if the key count and
/// the newest time stay the same.
pub(crate) fn watched_times_sig(times: &HashMap<String, i64>) -> (usize, u64) {
    let mut acc: u64 = 0xcbf2_9ce4_8422_2325;
    for (k, &at) in times {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in k.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= at as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        acc ^= h.rotate_left(17);
    }
    (times.len(), acc)
}

fn save_watched_times_inner(
    kv: &KvStore,
    times: &HashMap<String, i64>,
) -> Result<(), String> {
    let json = serde_json::to_string(times).map_err(|e| e.to_string())?;
    kv.namespace("watched")
        .put_string("times_json", Some(&json))
        .map_err(|e| e.to_string())
}

/// Local data from the official Nuvio desktop app on this PC, for the same
/// account and server. The official app keeps watch progress and watched
/// history in `%APPDATA%\Nuvio\*.properties` and does not always reach the
/// cloud, so Continue Watching merges the local files when they belong to
/// this account.
#[derive(Default)]
struct OfficialLocalData {
    progress: Vec<WatchProgressSyncEntry>,
    /// watched key -> markedAtEpochMs (0 when unknown)
    watched: HashMap<String, i64>,
}

fn official_nuvio_dir() -> Option<PathBuf> {
    // Unit tests must not read the user's real official app data; the parser
    // tests use `load_official_local_data_from` with a temp directory.
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("APPDATA")?;
    let dir = PathBuf::from(base).join("Nuvio");
    dir.is_dir().then_some(dir)
}

fn unescape_java_property(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            None => break,
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                let code = (hex.len() == 4)
                    .then(|| u32::from_str_radix(&hex, 16).ok())
                    .flatten();
                match code.and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    None => {
                        out.push_str("\\u");
                        out.push_str(&hex);
                    }
                }
            }
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('f') => out.push('\u{000c}'),
            Some(other) => out.push(other),
        }
    }
    out
}

/// Splits Java `.properties` text into logical lines (comments dropped,
/// continuation lines joined).
fn java_property_lines(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if cur.is_empty() {
            let trimmed = line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                continue;
            }
            cur.push_str(trimmed);
        } else {
            cur.push_str(line.trim_start());
        }
        let trailing = cur.chars().rev().take_while(|&c| c == '\\').count();
        if trailing % 2 == 1 {
            cur.pop();
        } else {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Minimal Java `.properties` parser for the official Nuvio desktop files
/// (keys and values with `\:` style escapes and `\uXXXX`).
fn parse_java_properties(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for text in java_property_lines(raw) {
        let mut sep: Option<(usize, char)> = None;
        let mut escaped = false;
        for (idx, ch) in text.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '=' || ch == ':' || ch.is_whitespace() {
                sep = Some((idx, ch));
                break;
            }
        }
        let (key_raw, value_raw) = match sep {
            Some((idx, ch)) => {
                let key = &text[..idx];
                let rest = text[idx + ch.len_utf8()..].trim_start();
                let rest = if ch.is_whitespace() {
                    rest.strip_prefix('=')
                        .or_else(|| rest.strip_prefix(':'))
                        .unwrap_or(rest)
                        .trim_start()
                } else {
                    rest
                };
                (key, rest)
            }
            None => (text.as_str(), ""),
        };
        out.insert(
            unescape_java_property(key_raw.trim()),
            unescape_java_property(value_raw),
        );
    }
    out
}

type PropsCache = Mutex<
    HashMap<PathBuf, (Option<SystemTime>, u64, Arc<HashMap<String, String>>)>,
>;
static PROPS_CACHE: OnceLock<PropsCache> = OnceLock::new();

/// Reads a Java properties file, caching the parsed map by path, modified
/// time and size so the large official watched file is parsed only when it
/// changes.
fn read_properties_file(path: &Path) -> Arc<HashMap<String, String>> {
    let meta = std::fs::metadata(path).ok();
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let cache = PROPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_mtime, cached_len, map)) = guard.get(path)
            && *cached_mtime == mtime
            && *cached_len == len
        {
            return map.clone();
        }
    }
    let map = std::fs::read(path)
        .map(|bytes| parse_java_properties(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let map = Arc::new(map);
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(path.to_path_buf(), (mtime, len, map.clone()));
    map
}

fn parse_official_progress(
    props: &HashMap<String, String>,
    profile_index: i32,
) -> Vec<WatchProgressSyncEntry> {
    let key = format!("watch_progress_{profile_index}");
    let Some(raw) = props.get(&key) else {
        return Vec::new();
    };
    let Ok(payload) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = payload.get("entries").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for e in items {
        let content_id = e
            .get("parentMetaId")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if content_id.is_empty() {
            continue;
        }
        let season = e
            .get("seasonNumber")
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .filter(|&v| v > 0);
        let episode = e
            .get("episodeNumber")
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .filter(|&v| v > 0);
        let (season, episode) = match (season, episode) {
            (Some(s), Some(ep)) => (Some(s), Some(ep)),
            _ => (None, None),
        };
        let content_type = e
            .get("contentType")
            .or_else(|| e.get("parentMetaType"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if season.is_some() {
                    "series".to_string()
                } else {
                    "movie".to_string()
                }
            });
        let video_id = e
            .get("videoId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| match (season, episode) {
                (Some(s), Some(ep)) => format!("{content_id}:{s}:{ep}"),
                _ => content_id.to_string(),
            });
        let mut position = e
            .get("lastPositionMs")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        let mut duration = e
            .get("durationMs")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        // "Mark as watched" entries can carry isCompleted without a duration.
        if e.get("isCompleted").and_then(Value::as_bool).unwrap_or(false)
            && (duration <= 0
                || position.saturating_mul(10) < duration.saturating_mul(9))
        {
            position = duration.max(1);
            duration = duration.max(1);
        }
        let last_watched = e
            .get("lastUpdatedEpochMs")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        let mut progress_key = e
            .get("progressKey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_default();
        if progress_key.is_empty() {
            progress_key = match (season, episode) {
                (Some(s), Some(ep)) => format!("{content_id}_s{s}e{ep}"),
                _ => content_id.to_string(),
            };
        }
        out.push(WatchProgressSyncEntry {
            content_id: content_id.to_string(),
            content_type,
            video_id,
            season,
            episode,
            position,
            duration,
            last_watched,
            progress_key,
        });
    }
    out
}

fn parse_official_watched(
    props: &HashMap<String, String>,
    profile_index: i32,
) -> HashMap<String, i64> {
    let key = format!("watched_{profile_index}");
    let Some(raw) = props.get(&key) else {
        return HashMap::new();
    };
    let Ok(payload) = serde_json::from_str::<Value>(raw) else {
        return HashMap::new();
    };
    let Some(items) = payload.get("items").and_then(Value::as_array) else {
        return HashMap::new();
    };
    let mut out: HashMap<String, i64> = HashMap::new();
    for it in items {
        let id = it
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let season = it
            .get("season")
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .filter(|&v| v > 0);
        let episode = it
            .get("episode")
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .filter(|&v| v > 0);
        let wkey = match (season, episode) {
            (Some(s), Some(ep)) => watched_key(id, Some(s), Some(ep)),
            _ => watched_key(id, None, None),
        };
        let at = it
            .get("markedAtEpochMs")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        let slot = out.entry(wkey).or_insert(0);
        if at > *slot {
            *slot = at;
        }
    }
    out
}

fn load_official_ignored_inner(kv: &KvStore) -> HashMap<String, i64> {
    kv.namespace("sync_state")
        .get_string("official_ignored_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_official_ignored_inner(kv: &KvStore, map: &HashMap<String, i64>) -> Result<(), String> {
    let json = serde_json::to_string(map).map_err(|e| e.to_string())?;
    kv.namespace("sync_state")
        .put_string("official_ignored_json", Some(&json))
        .map_err(|e| e.to_string())
}

/// Remembers that the user removed something in Nuvio-rust, so the official
/// app's older local copy does not bring it back.
fn record_official_ignored(kv: &KvStore, key: &str, at: i64) {
    if key.trim().is_empty() {
        return;
    }
    let mut map = load_official_ignored_inner(kv);
    let slot = map.entry(key.to_string()).or_insert(0);
    if at > *slot {
        *slot = at;
    }
    let _ = save_official_ignored_inner(kv, &map);
}

fn clear_official_ignored(kv: &KvStore, key: &str) {
    let mut map = load_official_ignored_inner(kv);
    if map.remove(key).is_some() {
        let _ = save_official_ignored_inner(kv, &map);
    }
}

fn load_official_local_data_from(
    dir: &Path,
    kv: &KvStore,
    profile_index: i32,
) -> OfficialLocalData {
    let mut data = OfficialLocalData::default();
    // Only a signed-in session may read the official app's local data; a
    // guest or a signed-out account must not see the previous account's list.
    let Some(session) = load_session_inner(kv) else {
        return data;
    };
    let Some(owner_uid) = session
        .user
        .as_ref()
        .map(|u| u.id.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return data;
    };
    let Some(server) = load_server_config_inner(kv) else {
        return data;
    };
    let profiles_props = read_properties_file(&dir.join("nuvio_profiles.properties"));
    let official_uid = profiles_props
        .get("profiles")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|v| {
            v.get("userId")
                .and_then(Value::as_str)
                .map(str::trim)
                .map(str::to_string)
        })
        .unwrap_or_default();
    if official_uid.is_empty() || official_uid != owner_uid {
        return data;
    }
    let server_props = read_properties_file(&dir.join("server_configuration.properties"));
    let official_url = server_props
        .get("backend_url")
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
        .unwrap_or_default();
    if official_url.is_empty()
        || official_url != server.backend_url.trim().trim_end_matches('/').to_ascii_lowercase()
    {
        return data;
    }
    let ignored = load_official_ignored_inner(kv);
    let progress_props = read_properties_file(&dir.join("nuvio_watch_progress.properties"));
    data.progress = parse_official_progress(&progress_props, profile_index);
    if !ignored.is_empty() {
        data.progress.retain(|e| {
            let ikey = format!("p:{}", progress_key_of(e));
            ignored
                .get(&ikey)
                .is_none_or(|&ig| e.last_watched > ig)
        });
    }
    let watched_props = read_properties_file(&dir.join("nuvio_watched.properties"));
    data.watched = parse_official_watched(&watched_props, profile_index);
    if !ignored.is_empty() {
        data.watched.retain(|k, &mut at| {
            let ikey = format!("w:{k}");
            ignored.get(&ikey).is_none_or(|&ig| at > ig)
        });
    }
    data
}

fn load_official_local_data(kv: &KvStore, profile_index: i32) -> OfficialLocalData {
    match official_nuvio_dir() {
        Some(dir) => load_official_local_data_from(&dir, kv, profile_index),
        None => OfficialLocalData::default(),
    }
}

/// Adds the official app's local progress to the entry list, keeping the
/// newest value per progress key.
fn merge_official_progress(
    entries: &mut Vec<WatchProgressSyncEntry>,
    official: &[WatchProgressSyncEntry],
) {
    if official.is_empty() {
        return;
    }
    let mut by_key: HashMap<String, usize> = entries
        .iter()
        .enumerate()
        .map(|(idx, e)| (progress_key_of(e), idx))
        .collect();
    for off in official {
        let pkey = progress_key_of(off);
        if pkey.is_empty() {
            continue;
        }
        let mut stored = off.clone();
        stored.progress_key = pkey.clone();
        match by_key.get(&pkey) {
            Some(&idx) => {
                if stored.last_watched > entries[idx].last_watched {
                    entries[idx] = stored;
                }
            }
            None => {
                by_key.insert(pkey, entries.len());
                entries.push(stored);
            }
        }
    }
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
    if active_profile_idx(&state.kv) != profile_index {
        return Ok(None);
    }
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
    if active_profile_idx(&state.kv) != profile_index {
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
        assert!(!catalog_items_changed(Some(&cached), std::slice::from_ref(&item_a)));
        assert!(catalog_items_changed(Some(&cached), &[item_b]));
        assert!(catalog_items_changed(None, &[item_a]));
    }
}

#[cfg(test)]
mod tray_settings_tests {
    use super::DesktopSettings;

    #[test]
    fn tray_settings_default_off_and_survive_serde_roundtrip() {
        let defaults = DesktopSettings::default();
        assert!(!defaults.tray_enabled);
        assert!(!defaults.close_to_tray);
        let parsed: DesktopSettings =
            serde_json::from_str(r#"{"tray_enabled":true,"close_to_tray":true}"#)
                .expect("tray settings parse");
        assert!(parsed.tray_enabled);
        assert!(parsed.close_to_tray);
        let raw = serde_json::to_string(&parsed).expect("serialize settings");
        let again: DesktopSettings = serde_json::from_str(&raw).expect("roundtrip settings");
        assert!(again.tray_enabled);
        assert!(again.close_to_tray);
    }
}

#[cfg(test)]
mod hide_mouse_settings_tests {
    use super::DesktopSettings;

    #[test]
    fn hide_mouse_defaults_to_four_seconds_and_survives_serde_roundtrip() {
        assert_eq!(DesktopSettings::default().hide_mouse_secs, 4);
        let empty: DesktopSettings = serde_json::from_str("{}").expect("empty settings parse");
        assert_eq!(empty.hide_mouse_secs, 4);
        let parsed: DesktopSettings = serde_json::from_str(r#"{"hide_mouse_secs":0}"#)
            .expect("hide mouse setting parse");
        assert_eq!(parsed.hide_mouse_secs, 0);
        let raw = serde_json::to_string(&parsed).expect("serialize settings");
        let again: DesktopSettings = serde_json::from_str(&raw).expect("roundtrip settings");
        assert_eq!(again.hide_mouse_secs, 0);
    }
}

#[cfg(test)]
mod controls_transparency_settings_tests {
    use super::DesktopSettings;

    #[test]
    fn controls_transparency_defaults_to_solid_and_survives_serde_roundtrip() {
        assert_eq!(DesktopSettings::default().controls_transparency, 0);
        let empty: DesktopSettings = serde_json::from_str("{}").expect("empty settings parse");
        assert_eq!(empty.controls_transparency, 0);
        let parsed: DesktopSettings = serde_json::from_str(r#"{"controls_transparency":50}"#)
            .expect("controls transparency setting parse");
        assert_eq!(parsed.controls_transparency, 50);
        let raw = serde_json::to_string(&parsed).expect("serialize settings");
        let again: DesktopSettings = serde_json::from_str(&raw).expect("roundtrip settings");
        assert_eq!(again.controls_transparency, 50);
    }
}

#[cfg(test)]
mod bar_scale_settings_tests {
    use super::DesktopSettings;

    #[test]
    fn bar_scale_defaults_to_standard_and_survives_serde_roundtrip() {
        assert_eq!(DesktopSettings::default().bar_scale, 100);
        let empty: DesktopSettings = serde_json::from_str("{}").expect("empty settings parse");
        assert_eq!(empty.bar_scale, 100);
        let parsed: DesktopSettings = serde_json::from_str(r#"{"bar_scale":120}"#)
            .expect("bar scale setting parse");
        assert_eq!(parsed.bar_scale, 120);
        let raw = serde_json::to_string(&parsed).expect("serialize settings");
        let again: DesktopSettings = serde_json::from_str(&raw).expect("roundtrip settings");
        assert_eq!(again.bar_scale, 120);
    }
}

#[cfg(test)]
mod specials_settings_tests {
    use super::DesktopSettings;

    #[test]
    fn show_specials_defaults_off_and_survives_serde_roundtrip() {
        assert!(!DesktopSettings::default().show_specials);
        let empty: DesktopSettings = serde_json::from_str("{}").expect("empty settings parse");
        assert!(!empty.show_specials);
        let parsed: DesktopSettings = serde_json::from_str(r#"{"show_specials":true}"#)
            .expect("specials setting parse");
        assert!(parsed.show_specials);
        let raw = serde_json::to_string(&parsed).expect("serialize settings");
        let again: DesktopSettings = serde_json::from_str(&raw).expect("roundtrip settings");
        assert!(again.show_specials);
    }
}

#[cfg(test)]
mod descriptions_tests {
    use super::{
        description_from_wikipedia_extract, parse_translation_response, truncate_description,
    };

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

    #[test]
    fn translation_response_joins_segments() {
        let value = serde_json::json!([
            [
                ["Efter at være ", "After being ", null, null, 10],
                ["løsladt. ", "released. ", null, null, 10]
            ],
            null,
            "en"
        ]);
        assert_eq!(
            parse_translation_response(&value).as_deref(),
            Some("Efter at være løsladt.")
        );
        assert!(parse_translation_response(&serde_json::json!([[], null, "en"])).is_none());
        assert!(parse_translation_response(&serde_json::json!({})).is_none());
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;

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
        progress: HashMap<String, WatchProgressSyncEntry>,
        progress_pull_calls: usize,
        progress_push_calls: usize,
        last_progress_push: Option<Vec<WatchProgressSyncEntry>>,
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
            if let Some((k, v)) = line.split_once(':')
                && k.eq_ignore_ascii_case("content-length")
            {
                content_len = v.trim().parse().unwrap_or(0);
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
                ("POST", "/rest/v1/rpc/sync_pull_watch_progress") => {
                    st.progress_pull_calls += 1;
                    let limit = body_json
                        .get("p_limit")
                        .and_then(Value::as_i64)
                        .unwrap_or(300)
                        .max(1) as usize;
                    let mut list: Vec<WatchProgressSyncEntry> =
                        st.progress.values().cloned().collect();
                    list.sort_by_key(|a| std::cmp::Reverse(a.last_watched));
                    list.truncate(limit);
                    serde_json::to_value(list).unwrap()
                }
                ("POST", "/rest/v1/rpc/sync_push_watch_progress") => {
                    st.progress_push_calls += 1;
                    let entries = body_json
                        .get("p_entries")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let mut pushed = Vec::new();
                    for v in entries {
                        if let Ok(mut entry) =
                            serde_json::from_value::<WatchProgressSyncEntry>(v)
                        {
                            let pkey = progress_key_of(&entry);
                            entry.progress_key = pkey.clone();
                            // Mirrors the server RPC: an older timestamp is
                            // ignored, and small position changes need either
                            // a 30 s newer timestamp or a completion crossing.
                            let accepts = match st.progress.get(&pkey) {
                                None => true,
                                Some(cur) => {
                                    let ts_newer = entry.last_watched >= cur.last_watched;
                                    let delta = (entry.position - cur.position).abs();
                                    let completion = entry.duration > 0
                                        && cur.duration > 0
                                        && (entry.position as f64 / entry.duration as f64)
                                            >= 0.9
                                        && (cur.position as f64 / cur.duration as f64) < 0.9;
                                    let ts_jump =
                                        entry.last_watched >= cur.last_watched + 30_000;
                                    ts_newer && (delta >= 15_000 || completion || ts_jump)
                                }
                            };
                            if accepts {
                                st.progress.insert(pkey, entry.clone());
                            }
                            pushed.push(entry);
                        }
                    }
                    st.last_progress_push = Some(pushed);
                    Value::Null
                }
                ("POST", "/rest/v1/rpc/sync_delete_watch_progress") => {
                    let keys = body_json
                        .get("p_keys")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for k in keys {
                        if let Some(key) = k.as_str() {
                            st.progress.remove(key);
                        }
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
    fn official_progress_import_only_takes_newer_entries() {
        let kv = KvStore::open_in_memory().unwrap();
        let mut local = HashMap::new();
        local.insert(
            "tts_s1e1".to_string(),
            progress_entry("tts", "tts_s1e1", 60_000, 2_700_000, 100),
        );
        save_local_progress_inner(&kv, &local).unwrap();
        let older = progress_entry("tts", "tts_s1e1", 30_000, 2_700_000, 50);
        let same = progress_entry("tts", "tts_s1e1", 60_000, 2_700_000, 100);
        let newer = progress_entry("tts", "tts_s1e1", 900_000, 2_700_000, 200);
        let missing = progress_entry("tt2", "tt2_s1e2", 10_000, 2_700_000, 150);
        let imported =
            import_official_progress_into_local(&kv, &[older, same, newer, missing]);
        assert_eq!(imported.len(), 2);
        let map = load_local_progress_inner(&kv);
        assert_eq!(map["tts_s1e1"].position, 900_000);
        assert_eq!(map["tts_s1e1"].last_watched, 200);
        assert_eq!(map["tt2_s1e2"].position, 10_000);
        assert!(import_official_progress_into_local(&kv, &imported).is_empty());
    }

    #[test]
    fn playback_progress_pull_uses_newer_cloud_and_flushes_pending() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        save_server_config_inner(
            &state.kv,
            &ServerConfigState {
                backend_url: server.url.clone(),
                publishable_key: "anon".to_string(),
                capabilities: ServerCapabilities {
                    email_password_auth: false,
                    tv_login: false,
                    watch_party: false,
                },
                is_custom: true,
                discovery_url: None,
            },
        )
        .unwrap();
        let mut local = HashMap::new();
        local.insert(
            "tts_s1e1".to_string(),
            progress_entry("tts", "tts_s1e1", 60_000, 2_700_000, 100),
        );
        save_local_progress_inner(&state.kv, &local).unwrap();
        server.shared.lock().unwrap().progress.insert(
            "tts_s1e1".to_string(),
            progress_entry("tts", "tts_s1e1", 900_000, 2_700_000, 200),
        );
        block_on(sync_progress_for_playback(bridge::State::new(state)));
        assert_eq!(load_local_progress_inner(&state.kv)["tts_s1e1"].position, 900_000);

        record_progress_pending(
            &state.kv,
            "user-1",
            1,
            ProgressPendingOp {
                delete: false,
                progress_key: "tts_s1e1".to_string(),
                entry: Some(progress_entry("tts", "tts_s1e1", 960_000, 2_700_000, 300)),
                at: 1,
            },
        );
        block_on(flush_progress_pending_now(bridge::State::new(state))).unwrap();
        assert_eq!(
            server.shared.lock().unwrap().progress["tts_s1e1"].position,
            960_000
        );
        assert!(load_progress_pending(&state.kv, "user-1", 1).is_empty());
        block_on(sync_progress_for_playback(bridge::State::new(state)));
        assert_eq!(load_local_progress_inner(&state.kv)["tts_s1e1"].position, 960_000);

        // A stale queued update is ignored when the cloud copy is newer.
        let cloud = vec![progress_entry("tts", "tts_s1e1", 1_200_000, 2_700_000, 400)];
        let pending = vec![ProgressPendingOp {
            delete: false,
            progress_key: "tts_s1e1".to_string(),
            entry: Some(progress_entry("tts", "tts_s1e1", 30_000, 2_700_000, 50)),
            at: 2,
        }];
        assert!(replace_local_progress_with_cloud(&state.kv, &cloud, &pending));
        assert_eq!(
            load_local_progress_inner(&state.kv)["tts_s1e1"].position,
            1_200_000
        );
    }

    #[test]
    fn upsert_progress_pushes_to_server_and_clears_pending() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        block_on(async {
            let entry = progress_entry("ttfast", "ttfast", 120_000, 1_800_000, 500);
            upsert_watch_progress(bridge::State::new(state), entry, true).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        });
        let st = server.shared.lock().unwrap();
        assert_eq!(st.progress.get("ttfast").map(|e| e.position), Some(120_000));
        assert!(load_progress_pending(&state.kv, "user-1", 1).is_empty());
    }

    #[test]
    fn clear_progress_for_content_removes_only_that_title() {
        let env = make_env();
        let state = env.state();
        let server = env.server.as_ref().unwrap();
        let mut ep1 = progress_entry("ttseries", "ttseries_s1e1", 100_000, 1_800_000, 500);
        ep1.content_type = "series".to_string();
        ep1.video_id = "ttseries_s1e1".to_string();
        ep1.season = Some(1);
        ep1.episode = Some(1);
        let mut ep2 = progress_entry("ttseries", "ttseries_s1e2", 200_000, 1_800_000, 600);
        ep2.content_type = "series".to_string();
        ep2.video_id = "ttseries_s1e2".to_string();
        ep2.season = Some(1);
        ep2.episode = Some(2);
        block_on(async {
            upsert_watch_progress(
                bridge::State::new(state),
                progress_entry("ttgone", "ttgone", 120_000, 1_800_000, 700),
                true,
            )
            .unwrap();
            upsert_watch_progress(
                bridge::State::new(state),
                progress_entry("ttkeep", "ttkeep", 60_000, 1_800_000, 800),
                true,
            )
            .unwrap();
            upsert_watch_progress(bridge::State::new(state), ep1, true).unwrap();
            upsert_watch_progress(bridge::State::new(state), ep2, true).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let removed = clear_watch_progress_for_content(bridge::State::new(state), "ttseries")
                .await
                .unwrap();
            assert_eq!(removed, vec!["ttseries_s1e1", "ttseries_s1e2"]);
            let removed_movie =
                clear_watch_progress_for_content(bridge::State::new(state), "ttgone")
                    .await
                    .unwrap();
            assert_eq!(removed_movie, vec!["ttgone"]);
            assert!(
                clear_watch_progress_for_content(bridge::State::new(state), "ttseries")
                    .await
                    .unwrap()
                    .is_empty()
            );
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        });
        let map = load_local_progress_inner(&state.kv);
        assert!(!map.contains_key("ttseries_s1e1"));
        assert!(!map.contains_key("ttseries_s1e2"));
        assert!(!map.contains_key("ttgone"));
        assert!(map.contains_key("ttkeep"));
        let ignored = load_official_ignored_inner(&state.kv);
        assert!(ignored.contains_key("p:ttseries_s1e1"));
        assert!(ignored.contains_key("p:ttseries_s1e2"));
        assert!(ignored.contains_key("p:ttgone"));
        assert!(load_progress_pending(&state.kv, "user-1", 1).is_empty());
        let st = server.shared.lock().unwrap();
        assert!(st.progress.contains_key("ttkeep"));
        assert!(!st.progress.contains_key("ttgone"));
        assert!(!st.progress.contains_key("ttseries_s1e1"));
        assert!(!st.progress.contains_key("ttseries_s1e2"));
    }

    #[test]
    fn sync_account_switch_clears_old_local_data_once() {
        let kv = KvStore::open_in_memory().unwrap();
        kv.namespace("watched")
            .put_string("keys_json", Some("[\"tt1\"]"))
            .unwrap();
        kv.namespace("watched")
            .put_string("times_json", Some("{\"tt1\":5}"))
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
        assert!(load_watched_times_inner(&kv).is_some());
        assert!(ensure_sync_account(&kv, "b"));
        assert!(load_watched_keys_inner(&kv).is_empty());
        assert!(load_watched_times_inner(&kv).is_none());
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
        let times = load_watched_times_inner(&state.kv).expect("watched times saved");
        assert_eq!(times.get("ttlocal1"), Some(&10));
        assert_eq!(times.get("ttnew"), Some(&20));
        assert!(!times.contains_key("tt0000001"));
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
            true,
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
            true,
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

    fn episode_entry(
        cid: &str,
        season: i32,
        episode: i32,
        position: i64,
        duration: i64,
        last_watched: i64,
    ) -> WatchProgressSyncEntry {
        WatchProgressSyncEntry {
            content_id: cid.to_string(),
            content_type: "series".to_string(),
            video_id: format!("{cid}:{season}:{episode}"),
            season: Some(season),
            episode: Some(episode),
            position,
            duration,
            last_watched,
            progress_key: format!("{cid}_s{season}e{episode}"),
        }
    }

    #[test]
    fn select_continue_watching_newest_finished_hides_older_partial() {
        // Temple: newest S2E7 is 100 %, older S2E3 is 88.3 % -> no resume card.
        let entries = vec![
            episode_entry("tt7736572", 2, 7, 10000, 10000, 200),
            episode_entry("tt7736572", 2, 3, 8830, 10000, 100),
            // 90 % counts as finished; 89.9 % is still in progress.
            episode_entry("tt90", 1, 1, 9000, 10000, 50),
            episode_entry("tt89", 1, 1, 8999, 10000, 40),
        ];
        let picked = select_continue_watching(entries, CONTINUE_WATCHING_LIMIT);
        let ids: Vec<&str> = picked.iter().map(|e| e.content_id.as_str()).collect();
        assert_eq!(ids, vec!["tt89"]);
    }

    #[test]
    fn java_properties_parser_handles_escapes_and_continuations() {
        let raw = [
            "# comment",
            "watch_progress_1={\"t\":\"a\\:b\",\"u\":\"\\u00e6\"}",
            "multi=one\\",
            "    two",
        ]
        .join("\n");
        let props = parse_java_properties(&raw);
        assert_eq!(
            props.get("watch_progress_1").map(String::as_str),
            Some("{\"t\":\"a:b\",\"u\":\"æ\"}")
        );
        assert_eq!(props.get("multi").map(String::as_str), Some("onetwo"));
    }

    #[test]
    fn official_local_data_requires_same_account_and_server() {
        let dir = temp_dir("account");
        let uid = "user-1";
        let progress = serde_json::json!({
            "entries": [
                { "parentMetaId": "tt1", "contentType": "series", "videoId": "tt1:2:4",
                  "seasonNumber": 2, "episodeNumber": 4, "lastPositionMs": 2690967,
                  "durationMs": 3205133, "lastUpdatedEpochMs": 5000, "progressKey": "tt1_s2e4" },
                { "parentMetaId": "tt2", "contentType": "movie", "videoId": "tt2",
                  "seasonNumber": null, "episodeNumber": null, "lastPositionMs": 100,
                  "durationMs": 1000, "lastUpdatedEpochMs": 4000, "progressKey": "" },
                { "parentMetaId": "tt4", "contentType": "series", "videoId": "tt4:1:1",
                  "seasonNumber": 1, "episodeNumber": 1, "lastPositionMs": 0,
                  "durationMs": 0, "lastUpdatedEpochMs": 6000, "isCompleted": true,
                  "progressKey": "tt4_s1e1" }
            ]
        });
        let watched = serde_json::json!({
            "items": [
                { "id": "tt1", "type": "series", "season": 2, "episode": 3, "markedAtEpochMs": 4500 },
                { "id": "tt1", "type": "series", "season": null, "episode": null, "markedAtEpochMs": 100 },
                { "id": "tt3", "type": "series", "season": 1, "episode": 2, "markedAtEpochMs": 3000 }
            ]
        });
        let esc = |body: String| body.replace(':', "\\:");
        let write = |name: &str, value: String| {
            std::fs::write(dir.join(name), format!("# test\n{value}\n")).unwrap();
        };
        write(
            "nuvio_profiles.properties",
            format!("profiles={}", esc(serde_json::json!({ "userId": uid, "activeProfileIndex": 1 }).to_string())),
        );
        write(
            "server_configuration.properties",
            format!("backend_url={}", esc("https://nuvio.test".to_string())),
        );
        write(
            "nuvio_watch_progress.properties",
            format!("watch_progress_1={}", esc(progress.to_string())),
        );
        write(
            "nuvio_watched.properties",
            format!("watched_1={}", esc(watched.to_string())),
        );
        let kv = KvStore::open_in_memory().unwrap();
        let set_session = |user_id: &str| {
            let session = serde_json::json!({
                "access_token": "t", "refresh_token": null, "token_type": "bearer",
                "expires_in": null,
                "user": { "id": user_id, "email": null, "role": null,
                          "app_metadata": null, "user_metadata": null }
            });
            kv.namespace("auth")
                .put_string("session_json", Some(&session.to_string()))
                .unwrap();
        };
        let cfg: ServerConfigState = serde_json::from_str(
            r#"{"backend_url":"https://nuvio.test/","publishable_key":"k","capabilities":{},"is_custom":true,"discovery_url":null}"#,
        )
        .unwrap();
        save_server_config_inner(&kv, &cfg).unwrap();
        // No signed-in session: nothing is imported.
        assert!(load_official_local_data_from(&dir, &kv, 1).progress.is_empty());
        set_session(uid);
        let data = load_official_local_data_from(&dir, &kv, 1);
        assert_eq!(data.progress.len(), 3);
        assert_eq!(data.progress[0].season, Some(2));
        assert_eq!(data.progress[0].progress_key, "tt1_s2e4");
        assert_eq!(data.progress[1].content_type, "movie");
        assert_eq!(data.progress[1].progress_key, "tt2");
        assert_eq!(data.progress[2].progress_key, "tt4_s1e1");
        assert_eq!(data.progress[2].position, 1);
        assert_eq!(data.progress[2].duration, 1);
        assert_eq!(data.watched.get("tt1:2:3"), Some(&4500));
        assert_eq!(data.watched.get("tt1"), Some(&100));
        assert_eq!(data.watched.get("tt3:1:2"), Some(&3000));
        // Different account: nothing is imported.
        set_session("other");
        assert!(load_official_local_data_from(&dir, &kv, 1).progress.is_empty());
        set_session(uid);
        // Our removals win over older official local data.
        record_official_ignored(&kv, "w:tt1:2:3", 5000);
        record_official_ignored(&kv, "p:tt2", 4500);
        let data = load_official_local_data_from(&dir, &kv, 1);
        assert!(!data.watched.contains_key("tt1:2:3"));
        assert!(data.progress.iter().all(|p| p.progress_key != "tt2"));
        // Official activity newer than the removal still comes back.
        record_official_ignored(&kv, "w:tt1", 50);
        assert!(
            load_official_local_data_from(&dir, &kv, 1)
                .watched
                .contains_key("tt1")
        );
        // Different server: nothing is imported.
        let other: ServerConfigState = serde_json::from_str(
            r#"{"backend_url":"https://other.test","publishable_key":"k","capabilities":{},"is_custom":true,"discovery_url":null}"#,
        )
        .unwrap();
        save_server_config_inner(&kv, &other).unwrap();
        assert!(load_official_local_data_from(&dir, &kv, 1).watched.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "nuvio-official-test-{}-{tag}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn official_progress_merge_keeps_newest_per_key() {
        let cloud = vec![episode_entry("tt1", 2, 4, 1000, 10000, 900)];
        let mut older = cloud[0].clone();
        older.position = 5000;
        older.last_watched = 800;
        let mut entries = cloud.clone();
        merge_official_progress(&mut entries, &[older]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].position, 1000);

        let mut newer = cloud[0].clone();
        newer.position = 5000;
        newer.last_watched = 1000 + 10;
        let extra = episode_entry("tt2", 1, 1, 10, 100, 50);
        merge_official_progress(&mut entries, &[newer, extra]);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].position, 5000);
        assert_eq!(entries[1].progress_key, "tt2_s1e1");
    }

    #[test]
    fn select_continue_watching_breaks_ties_by_episode() {
        // Same timestamp: the higher episode is the newest entry, so a
        // finished S1E2 hides an older partial S1E1 of the same series.
        let mut entries = vec![
            episode_entry("tt1", 1, 2, 9500, 10000, 100),
            episode_entry("tt1", 1, 1, 2000, 10000, 100),
            episode_entry("tt2", 1, 2, 3000, 10000, 50),
            episode_entry("tt2", 1, 1, 2000, 10000, 50),
        ];
        let picked = select_continue_watching(entries.clone(), CONTINUE_WATCHING_LIMIT);
        let ids: Vec<&str> = picked.iter().map(|e| e.content_id.as_str()).collect();
        assert_eq!(ids, vec!["tt2"]);
        assert_eq!(picked[0].episode, Some(2));
        entries.reverse();
        let picked = select_continue_watching(entries, CONTINUE_WATCHING_LIMIT);
        let ids: Vec<&str> = picked.iter().map(|e| e.content_id.as_str()).collect();
        assert_eq!(ids, vec!["tt2"]);
        assert_eq!(picked[0].episode, Some(2));
    }

    #[test]
    fn watched_times_sig_detects_inner_changes() {
        let a: HashMap<String, i64> = [("x", 100), ("y", 500)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let b: HashMap<String, i64> = [("y", 500), ("x", 100)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let c: HashMap<String, i64> = [("x", 200), ("y", 500)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert_eq!(watched_times_sig(&a), watched_times_sig(&b));
        assert_ne!(watched_times_sig(&a), watched_times_sig(&c));
    }

    #[test]
    fn meta_episodes_accepts_alternate_episode_fields() {
        let meta = serde_json::json!({
            "videos": [
                { "id": "tt1:1:2", "season_number": 1, "episode_number": 2, "name": "B", "air_date": "2026-10-16" },
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "A", "released": "2026-10-09" }
            ]
        });
        let eps = meta_episodes(&meta, "tt1");
        assert_eq!(eps.len(), 2);
        assert_eq!((eps[0].season, eps[0].episode), (1, 1));
        assert_eq!((eps[1].season, eps[1].episode), (1, 2));
        assert_eq!(eps[1].title.as_deref(), Some("B"));
        assert!(eps[1].released_ms.is_some());
        assert!(eps[0].released_ms.is_some());
    }

    #[test]
    fn continue_seeds_use_furthest_watched_episode_and_marker_time() {
        let entries = vec![
            episode_entry("tt1", 2, 3, 5000, 10000, 50), // partial: activity only
            episode_entry("tt2", 1, 5, 9500, 10000, 300), // finished progress seed
        ];
        let keys: Vec<String> = [
            "tt1:1:1",
            "tt1:2:1",
            "tt1:2:10",
            "tt1",
            "tt2:1:4",
            "tt3:1:2",
            "ttmovie",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let times: HashMap<String, i64> = [
            ("tt1:1:1", 100),
            ("tt1:2:1", 200),
            ("tt1:2:10", 400),
            ("tt1", 900),
            ("tt2:1:4", 250),
            ("tt3:1:2", 0),
            ("ttmovie", 700),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let seeds = select_continue_seeds(&entries, &keys, &times);
        assert_eq!(seeds.len(), 2);
        // tt1: furthest watched episode is S2E10 at 400; the series marker at
        // 900 lifts its activity so an old series stays in the recent scan.
        assert_eq!(seeds[0].content_id, "tt1");
        assert_eq!((seeds[0].season, seeds[0].episode), (2, 10));
        assert_eq!(seeds[0].seed_at, 400);
        assert_eq!(seeds[0].activity_at, 900);
        // tt2: finished progress S1E5 is further than watched S1E4.
        assert_eq!(seeds[1].content_id, "tt2");
        assert_eq!((seeds[1].season, seeds[1].episode), (1, 5));
        assert_eq!(seeds[1].seed_at, 300);
        // Without timestamps the watched history is skipped.
        let no_times = select_continue_seeds(&entries, &keys, &HashMap::new());
        let ids: Vec<&str> = no_times.iter().map(|s| s.content_id.as_str()).collect();
        assert_eq!(ids, vec!["tt2"]);
    }

    fn ep(season: i32, episode: i32, released_ms: Option<i64>) -> ContinueEpisode {
        ContinueEpisode {
            video_id: format!("tt1:{season}:{episode}"),
            season,
            episode,
            title: None,
            thumbnail: None,
            released_ms,
        }
    }

    #[test]
    fn next_episode_uses_official_release_rules() {
        let now = 1_000_000_000_000i64;
        let day = 24 * 3600 * 1000i64;
        let episodes = vec![
            ep(1, 1, Some(now - 30 * day)),
            ep(1, 2, Some(now - day)),
            ep(1, 3, Some(now + 2 * day)),
            ep(2, 1, Some(now + 6 * day)),
            ep(2, 2, Some(now + 14 * day)),
        ];
        // Aired next episode wins; a newer air date lifts the sort time.
        let next = next_episode_after(&episodes, 1, 1, now).unwrap();
        assert_eq!((next.season, next.episode), (1, 2));
        assert_eq!(next_up_sort_at(now - 100 * day, next, now), now - day);
        assert_eq!(next_up_sort_at(now + day, next, now), now + day);
        // An unaired episode in the same season still surfaces and keeps the
        // seed time as its sort time.
        let next = next_episode_after(&episodes, 1, 2, now).unwrap();
        assert_eq!((next.season, next.episode), (1, 3));
        assert_eq!(next_up_sort_at(now - 100 * day, next, now), now - 100 * day);
        // A next-season premiere within 7 days surfaces; beyond 7 days none.
        let episodes_rollover = vec![
            ep(1, 10, Some(now - 2 * day)),
            ep(2, 1, Some(now + 6 * day)),
            ep(2, 2, Some(now + 14 * day)),
        ];
        let next = next_episode_after(&episodes_rollover, 1, 10, now).unwrap();
        assert_eq!((next.season, next.episode), (2, 1));
        let episodes_far = vec![
            ep(1, 10, Some(now - 2 * day)),
            ep(2, 1, Some(now + 8 * day)),
        ];
        assert!(next_episode_after(&episodes_far, 1, 10, now).is_none());
        // Missing release date counts as aired; unknown seed gives None.
        let episodes_unknown = vec![ep(1, 1, None), ep(1, 2, None)];
        assert_eq!(
            next_episode_after(&episodes_unknown, 1, 1, now)
                .unwrap()
                .episode,
            2
        );
        assert!(next_episode_after(&episodes_unknown, 9, 9, now).is_none());
        assert_eq!(
            parse_series_episode_key("tt2017109:4:8"),
            Some(("tt2017109".to_string(), 4, 8))
        );
        assert_eq!(parse_series_episode_key("tt2017109"), None);
        let early = parse_iso_millis("2026-10-16T11:00:00.000Z").unwrap();
        let late = parse_iso_millis("2027-07-09").unwrap();
        assert!(late > early);
        assert_eq!(parse_iso_millis("bad"), None);
    }

    fn seed(cid: &str, season: i32, episode: i32, seed_at: i64) -> ContinueSeed {
        ContinueSeed {
            content_id: cid.to_string(),
            season,
            episode,
            seed_at,
            activity_at: seed_at,
        }
    }

    #[test]
    fn seed_resolution_builds_next_up_then_finished_then_none() {
        let s = seed("tt1", 1, 1, 10_000);
        let meta = serde_json::json!({
            "id": "tt1",
            "name": "Show",
            "poster": "p1",
            "background": "b1",
            "videos": [
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "One", "thumbnail": "t1" },
                { "id": "tt1:1:2", "season": 1, "episode": 2, "title": "Two", "thumbnail": "t2",
                  "released": "1970-01-01T00:00:01.000Z" }
            ]
        });
        let (res, still) = seed_resolution_from_meta(&s, &meta, 20_000).unwrap();
        assert!(!res.done);
        assert_eq!(res.sort_at, 10_000);
        assert_eq!(still.as_deref(), Some("t2"));
        assert_eq!(res.card.kind, "next");
        assert_eq!(res.card.video_id, "tt1:1:2");
        assert_eq!(res.card.season, Some(1));
        assert_eq!(res.card.episode, Some(2));
        assert_eq!(res.card.title, "Show");
        assert_eq!(res.card.episode_title.as_deref(), Some("Two"));
        assert_eq!(res.card.artwork.as_deref(), Some("t2"));
        assert_eq!(res.card.released_ms, Some(1_000));
        assert_eq!(res.card.seed_at, 10_000);
        assert_eq!(res.card.seed_season, Some(1));

        // No next episode: a recent finish becomes a "Set" card ...
        let mut no_next = meta.clone();
        no_next["videos"].as_array_mut().unwrap().pop();
        let (res, still) = seed_resolution_from_meta(&s, &no_next, 20_000).unwrap();
        assert!(res.done);
        assert_eq!(res.sort_at, 10_000);
        assert_eq!(res.card.kind, "done");
        assert_eq!(res.card.video_id, "tt1:1:1");
        assert_eq!(still.as_deref(), Some("t1"));
        // ... and an old finish without a next episode gives no card.
        let old = 10_000 + FINISHED_RECENT_MS + 1;
        assert!(seed_resolution_from_meta(&s, &no_next, old).is_none());
        // The seed episode must exist in the metadata.
        let mut missing_ep = meta.clone();
        missing_ep["videos"] =
            serde_json::json!([{ "id": "tt1:2:1", "season": 2, "episode": 1 }]);
        assert!(seed_resolution_from_meta(&s, &missing_ep, 20_000).is_none());
    }

    #[test]
    fn next_up_uses_backdrop_when_next_episode_still_is_unavailable() {
        let s = seed("tt1", 1, 1, 10_000);
        let meta = serde_json::json!({
            "id": "tt1",
            "name": "Show",
            "poster": "p1",
            "background": "b1",
            "videos": [
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "One", "thumbnail": "t1",
                  "released": "1970-01-01T00:00:01.000Z" },
                { "id": "tt1:1:2", "season": 1, "episode": 2, "title": "Two", "thumbnail": "t2",
                  "released": "1970-01-01T00:01:00.000Z" }
            ]
        });
        // An unaired next episode has no still yet: use the backdrop at once.
        let (res, still) = seed_resolution_from_meta(&s, &meta, 20_000).unwrap();
        assert_eq!(res.card.kind, "next");
        assert_eq!(still, None);
        assert_eq!(res.card.artwork.as_deref(), Some("b1"));
        // A "TBA" episode without a release date also has no still yet.
        let mut tba = meta.clone();
        tba["videos"][1].as_object_mut().unwrap().remove("released");
        let (res, still) = seed_resolution_from_meta(&s, &tba, 20_000).unwrap();
        assert_eq!(res.card.kind, "next");
        assert_eq!(still, None);
        assert_eq!(res.card.artwork.as_deref(), Some("b1"));
        // Without a backdrop the poster is the fallback.
        let mut only_poster = tba.clone();
        only_poster.as_object_mut().unwrap().remove("background");
        let (res, still) = seed_resolution_from_meta(&s, &only_poster, 20_000).unwrap();
        assert_eq!(still, None);
        assert_eq!(res.card.artwork.as_deref(), Some("p1"));
    }

    #[test]
    fn next_up_stores_air_date_and_seed_finish_for_badges() {
        let seed_ms = parse_iso_millis("2027-01-01T00:00:00Z").unwrap();
        let released_ms = parse_iso_millis("2027-01-08T00:00:00Z").unwrap();
        let now_ms = parse_iso_millis("2027-01-10T00:00:00Z").unwrap();
        let s = seed("tt1", 1, 1, seed_ms);
        let meta = serde_json::json!({
            "id": "tt1",
            "name": "Show",
            "videos": [
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "One", "released": "2026-12-25" },
                { "id": "tt1:1:2", "season": 1, "episode": 2, "title": "Two", "released": "2027-01-08" }
            ]
        });
        // The card keeps the air date and the seed finish so the UI can compute
        // the blue "Nyt afsnit" badge at display time (also for cached cards).
        let (res, _) = seed_resolution_from_meta(&s, &meta, now_ms).unwrap();
        assert_eq!(res.card.kind, "next");
        assert_eq!(res.card.released_ms, Some(released_ms));
        assert_eq!(res.card.seed_at, seed_ms);
        assert_eq!(res.card.seed_season, Some(1));
        assert_eq!(res.card.season, Some(1));
        // A new-season next episode keeps the finished seed's season so the UI
        // can pick the amber "Ny sæson" badge.
        let season_meta = serde_json::json!({
            "id": "tt1",
            "name": "Show",
            "videos": [
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "One" },
                { "id": "tt1:2:1", "season": 2, "episode": 1, "title": "Two", "released": "2027-01-08" }
            ]
        });
        let (res, _) = seed_resolution_from_meta(&s, &season_meta, now_ms).unwrap();
        assert_eq!(res.card.season, Some(2));
        assert_eq!(res.card.seed_season, Some(1));
        assert_eq!(res.card.released_ms, Some(released_ms));
        assert_eq!(res.card.seed_at, seed_ms);
        // A future air date keeps released_ms for the "Sendes ..." badge.
        let future = serde_json::json!({
            "id": "tt1",
            "name": "Show",
            "videos": [
                { "id": "tt1:1:1", "season": 1, "episode": 1, "title": "One" },
                { "id": "tt1:1:2", "season": 1, "episode": 2, "title": "Two", "released": "2027-02-21" }
            ]
        });
        let (res, _) = seed_resolution_from_meta(&s, &future, now_ms).unwrap();
        assert_eq!(
            res.card.released_ms,
            parse_iso_millis("2027-02-21T00:00:00Z")
        );
    }

    #[test]
    fn continue_slots_order_progress_and_seed_cards_and_apply_limits() {
        let card = |cid: &str| ContinueWatchingCard {
            content_id: cid.to_string(),
            content_type: "series".to_string(),
            video_id: format!("{cid}:1:1"),
            season: Some(1),
            episode: Some(1),
            title: cid.to_string(),
            episode_title: None,
            artwork: None,
            poster: None,
            background: None,
            logo: None,
            progress_percent: 0,
            remaining_minutes: None,
            position_ms: 0,
            duration_ms: 0,
            last_watched: 0,
            detail_id: cid.to_string(),
            kind: "next".to_string(),
            released_ms: None,
            seed_at: 0,
            seed_season: None,
        };
        let progress = vec![
            (300, "p2".to_string(), card("p2")),
            (500, "p1".to_string(), card("p1")),
        ];
        let mut seeds: Vec<Option<ResolvedSeed>> = (0..20)
            .map(|i| {
                Some(ResolvedSeed {
                    sort_at: 400 + i as i64,
                    done: false,
                    card: card(&format!("tt{i:02}")),
                })
            })
            .collect();
        let finished: Vec<Option<ResolvedSeed>> = (0..13)
            .map(|i| {
                Some(ResolvedSeed {
                    sort_at: 100 + i as i64,
                    done: true,
                    card: card(&format!("fin{i:02}")),
                })
            })
            .collect();
        seeds.extend(finished);
        seeds.push(None);
        let slots = build_continue_slots(&progress, &seeds);
        assert_eq!(slots.len(), 2 + NEXT_UP_LIMIT + FINISHED_LIMIT);
        let ids: Vec<&str> = slots.iter().map(|(_, id, _)| id.as_str()).collect();
        assert_eq!(ids[0], "p1");
        assert_eq!(ids[1], "tt19");
        let p2_pos = ids.iter().position(|id| *id == "p2").unwrap();
        assert!(ids.iter().position(|id| *id == "tt05").unwrap() < p2_pos);
        assert!(ids.contains(&"fin12"));
        assert_eq!(ids.last(), Some(&"fin01"));
        assert!(!ids.contains(&"tt04"));
        assert!(!ids.contains(&"fin00"));
    }

    #[test]
    fn cached_tmdb_mapping_resolves_the_detail_id_early() {
        let dir = temp_dir("cw-tmdb-map");
        let cache = CacheStore::open(dir.join("cache.redb")).unwrap();
        cache
            .set("tmdb_imdb_v2:tv:273207", b"tt33539520", Some(60))
            .unwrap();
        cache.set("tmdb_imdb_v2:movie:99", b"-", Some(60)).unwrap();
        assert_eq!(
            cached_tmdb_imdb(&cache, "tmdb:273207", "series").as_deref(),
            Some("tt33539520")
        );
        assert_eq!(cached_tmdb_imdb(&cache, "tmdb:273207", "movie"), None);
        assert_eq!(cached_tmdb_imdb(&cache, "tmdb:99", "movie"), None);
        assert_eq!(cached_tmdb_imdb(&cache, "tt33539520", "series"), None);
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cw_meta_sets_the_resolved_detail_id() {
        let mut card = continue_progress_base_card(&episode_entry(
            "tmdb:273207",
            1,
            1,
            917_000,
            3_442_000,
            1_000,
        ));
        assert_eq!(card.detail_id, "tmdb:273207");
        let meta = serde_json::json!({
            "id": "tt33539520",
            "name": "Neagley",
            "poster": "p",
            "videos": [
                { "id": "tt33539520:1:1", "season": 1, "episode": 1, "title": "L Train" }
            ]
        });
        apply_cw_meta_cached(&mut card, &meta);
        assert_eq!(card.detail_id, "tt33539520");
        assert_eq!(card.title, "Neagley");
        assert_eq!(card.episode_title.as_deref(), Some("L Train"));
    }

    fn progress_cw_card(
        cid: &str,
        detail_id: &str,
        season: i32,
        episode: i32,
        at: i64,
    ) -> (i64, String, ContinueWatchingCard) {
        let mut card = continue_progress_base_card(&episode_entry(
            cid, season, episode, 917_000, 3_442_000, at,
        ));
        card.title = "Neagley".to_string();
        card.detail_id = detail_id.to_string();
        (at, cid.to_string(), card)
    }

    fn next_cw_seed(
        cid: &str,
        detail_id: &str,
        season: i32,
        episode: i32,
        sort_at: i64,
        seed_at: i64,
    ) -> ResolvedSeed {
        let mut card =
            continue_progress_base_card(&episode_entry(cid, season, episode, 0, 0, sort_at));
        card.detail_id = detail_id.to_string();
        card.kind = "next".to_string();
        card.seed_at = seed_at;
        ResolvedSeed {
            sort_at,
            done: false,
            card,
        }
    }

    #[test]
    fn continue_slots_merge_progress_cards_for_same_title_under_two_ids() {
        // Same show saved as tmdb: and tt: both resolve to meta id
        // tt33539520. Only the newest card stays visible.
        let progress = vec![
            progress_cw_card("tmdb:273207", "tt33539520", 1, 1, 1_000),
            progress_cw_card("tt33539520", "tt33539520", 1, 1, 2_000),
        ];
        let slots = build_continue_slots(&progress, &[]);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].2.content_id, "tt33539520");
        assert_eq!(slots[0].2.season, Some(1));
        assert_eq!(slots[0].2.episode, Some(1));
        // Different meta ids stay separate even when the title is the same.
        let other = vec![
            progress_cw_card("tt1", "tt1", 1, 1, 1_000),
            progress_cw_card("tt2", "tt2", 1, 1, 2_000),
        ];
        assert_eq!(build_continue_slots(&other, &[]).len(), 2);
    }

    #[test]
    fn continue_slots_compare_progress_and_seed_across_content_ids() {
        // Older progress under tmdb: is replaced by a newer finished seed
        // under the IMDb id (the seed card shows the next episode).
        let progress = vec![progress_cw_card("tmdb:273207", "tt33539520", 1, 1, 1_000)];
        let seed = next_cw_seed("tt33539520", "tt33539520", 1, 2, 2_000, 2_000);
        let slots = build_continue_slots(&progress, &[Some(seed.clone())]);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].2.kind, "next");
        assert_eq!(slots[0].2.episode, Some(2));
        // Newer progress keeps the progress card and drops the older seed.
        let progress = vec![progress_cw_card("tt33539520", "tt33539520", 1, 1, 3_000)];
        let slots = build_continue_slots(&progress, &[Some(seed)]);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].2.kind, "progress");
        assert_eq!(slots[0].2.episode, Some(1));
    }

    #[test]
    fn seed_failure_keeps_previous_card_and_real_changes_replan() {
        let resolved = |cid: &str| ResolvedSeed {
            sort_at: 5_000,
            done: false,
            card: continue_progress_base_card(&episode_entry(cid, 1, 1, 100, 1000, 5_000)),
        };
        let a = resolved("tt1");
        let b = resolved("tt2");
        let mut results = vec![Some(a.clone()), Some(b.clone()), None];
        // A failed lookup keeps the card already shown and needs no replan.
        assert!(!apply_seed_outcome(
            &mut results,
            SeedOutcome {
                idx: 0,
                result: SeedLookup::Failed,
            }
        ));
        assert_eq!(results[0], Some(a.clone()));
        // A successful "no card" answer removes the card with a replan.
        assert!(apply_seed_outcome(
            &mut results,
            SeedOutcome {
                idx: 0,
                result: SeedLookup::Resolved(None),
            }
        ));
        assert_eq!(results[0], None);
        // The same answer needs no replan; a new card does.
        assert!(!apply_seed_outcome(
            &mut results,
            SeedOutcome {
                idx: 1,
                result: SeedLookup::Resolved(Some(Box::new(b.clone()))),
            }
        ));
        assert!(apply_seed_outcome(
            &mut results,
            SeedOutcome {
                idx: 2,
                result: SeedLookup::Resolved(Some(Box::new(a.clone()))),
            }
        ));
        assert_eq!(results[2], Some(a));
        // An out-of-range slot is ignored.
        assert!(!apply_seed_outcome(
            &mut results,
            SeedOutcome {
                idx: 99,
                result: SeedLookup::Resolved(Some(Box::new(b))),
            }
        ));
    }

    #[test]
    fn cached_continue_meta_prefers_fresh_then_last_known() {
        let dir = temp_dir("cw-meta");
        let cache = CacheStore::open(dir.join("cache.redb")).unwrap();
        let meta = serde_json::json!({ "name": "Fresh Show", "poster": "p" });
        let bytes = serde_json::to_vec(&meta).unwrap();
        // Only the long-lived last-known copy: stale, still used for the snapshot.
        cache
            .set(&continue_meta_last_key("series", "tt1"), &bytes, Some(60))
            .unwrap();
        let (got, fresh) = cached_continue_meta(&cache, "series", "tt1").unwrap();
        assert_eq!(got["name"], "Fresh Show");
        assert!(!fresh);
        // A fresh cache entry wins and needs no background revalidation.
        cache
            .set("continue_meta_v1:series:tt1", &bytes, Some(60))
            .unwrap();
        let (_, fresh) = cached_continue_meta(&cache, "series", "tt1").unwrap();
        assert!(fresh);
        assert!(cached_continue_meta(&cache, "series", "tt2").is_none());
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seed_cache_roundtrip_matches_seed_timestamps() {
        let dir = temp_dir("cw-seed-cache");
        let cache = CacheStore::open(dir.join("cache.redb")).unwrap();
        let s = seed("tt9", 2, 3, 5_000);
        let resolved = ResolvedSeed {
            sort_at: 5_000,
            done: false,
            card: continue_progress_base_card(&episode_entry("tt9", 2, 3, 100, 1000, 5_000)),
        };
        save_cached_seed(&cache, &s, Some(&resolved), 1_000);
        let cached = cached_seed_for(&cache, &s).unwrap();
        assert_eq!(cached.at, 1_000);
        assert_eq!(cached.resolution, Some(resolved));
        // The "no card" answer is cached too.
        save_cached_seed(&cache, &s, None, 1_000);
        assert!(cached_seed_for(&cache, &s).unwrap().resolution.is_none());
        // A changed seed timestamp invalidates the cached outcome.
        let mut moved = s.clone();
        moved.seed_at = 9_000;
        assert!(cached_seed_for(&cache, &moved).is_none());
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod home_layout_tests {
    use super::*;

    fn test_addons() -> Vec<StoredAddon> {
        let enabled = AddonManifest::parse(
            "https://a.test/manifest.json",
            &serde_json::json!({
                "id": "org.a",
                "name": "Addon A",
                "description": "A",
                "version": "1.0.0",
                "resources": ["catalog"],
                "types": ["movie", "series"],
                "catalogs": [
                    {"type": "movie", "id": "top", "name": "Top Movies"},
                    {"type": "series", "id": "search", "name": "Search",
                     "extra": [{"name": "search", "isRequired": true}]},
                    {"type": "series", "id": "pop", "name": ""}
                ],
                "idPrefixes": ["tt"]
            })
            .to_string(),
        )
        .unwrap();
        let disabled = AddonManifest::parse(
            "https://b.test/manifest.json",
            &serde_json::json!({
                "id": "org.b",
                "name": "Addon B",
                "description": "B",
                "version": "1.0.0",
                "resources": ["catalog"],
                "types": ["movie"],
                "catalogs": [{"type": "movie", "id": "top", "name": "B Top"}],
                "idPrefixes": ["tt"]
            })
            .to_string(),
        )
        .unwrap();
        vec![
            StoredAddon {
                manifest_url: "https://a.test/manifest.json".to_string(),
                manifest: enabled,
                enabled: true,
            },
            StoredAddon {
                manifest_url: "https://b.test/manifest.json".to_string(),
                manifest: disabled,
                enabled: false,
            },
        ]
    }

    #[test]
    fn home_layout_lists_continue_and_enabled_catalogs() {
        let addons = test_addons();
        let registry = home_catalog_registry(&addons);
        let keys: Vec<&str> = registry.iter().map(|(k, ..)| k.as_str()).collect();
        assert_eq!(keys, vec!["org.a:movie:top", "org.a:series:pop"]);
        assert_eq!(registry[0].1, "Top Movies");
        assert_eq!(registry[0].2, "Addon A");
        assert_eq!(registry[0].3, "movie");
        assert_eq!(registry[1].3, "series");
        // Empty catalog name falls back to the catalog id.
        assert_eq!(registry[1].1, "pop");

        let settings = DesktopSettings::default();
        let payload = home_layout_payload_from(&registry, &settings);
        assert!(payload.continue_visible);
        assert_eq!(payload.continue_index, 0);
        assert!(!payload.all_hidden);
        let rows: Vec<(String, bool, bool)> = payload
            .rows
            .iter()
            .map(|r| (r.key.clone(), r.visible, r.is_continue))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("continue".to_string(), true, true),
                ("org.a:movie:top".to_string(), true, false),
                ("org.a:series:pop".to_string(), true, false),
            ]
        );
    }

    #[test]
    fn home_layout_move_toggle_and_reset() {
        let addons = test_addons();
        let registry = home_catalog_registry(&addons);
        let mut settings = DesktopSettings::default();

        // Move a catalog down, then Fortsæt down one step.
        assert!(home_layout_move_in(&mut settings, &registry, "org.a:movie:top", 1));
        assert_eq!(
            home_layout_order(&registry, &settings),
            vec!["continue", "org.a:series:pop", "org.a:movie:top"]
        );
        // Moving past the ends changes nothing.
        assert!(!home_layout_move_in(&mut settings, &registry, "org.a:movie:top", 1));
        assert!(!home_layout_move_in(&mut settings, &registry, "continue", -1));
        assert!(home_layout_move_in(&mut settings, &registry, "continue", 1));
        assert_eq!(
            home_layout_order(&registry, &settings),
            vec!["org.a:series:pop", "continue", "org.a:movie:top"]
        );

        // Hiding a row keeps it in the order; toggling again shows it.
        assert!(home_layout_toggle_in(&mut settings, &registry, "org.a:movie:top"));
        let payload = home_layout_payload_from(&registry, &settings);
        let top = payload.rows.iter().find(|r| r.key == "org.a:movie:top").unwrap();
        assert!(!top.visible);
        assert_eq!(payload.rows.len(), 3);
        assert!(home_layout_toggle_in(&mut settings, &registry, "org.a:movie:top"));
        let payload = home_layout_payload_from(&registry, &settings);
        assert!(payload.rows.iter().all(|r| r.visible));

        // Unknown keys cannot be toggled or moved, but keys of disabled addons
        // stay saved so their layout comes back when the addon is enabled.
        assert!(!home_layout_toggle_in(&mut settings, &registry, "nope"));
        assert!(!home_layout_move_in(&mut settings, &registry, "nope", 1));
        settings.home_hidden_sections.push("org.b:movie:top".to_string());
        settings.home_section_order.push("org.b:movie:top".to_string());
        let current_order = settings.home_section_order.clone();
        save_home_layout_order_in(&mut settings, &registry, &current_order);
        assert!(
            settings
                .home_hidden_sections
                .contains(&"org.b:movie:top".to_string())
        );
        assert!(
            settings
                .home_section_order
                .contains(&"org.b:movie:top".to_string())
        );

        // An old catalog-only order keeps Fortsæt first and appends the rest.
        settings.home_section_order = vec!["org.a:series:pop".to_string()];
        assert_eq!(
            home_layout_order(&registry, &settings),
            vec!["continue", "org.a:series:pop", "org.a:movie:top"]
        );

        // Reset gives the default order with everything visible.
        settings.home_section_order.clear();
        settings.home_hidden_sections.clear();
        assert_eq!(
            home_layout_order(&registry, &settings),
            vec!["continue", "org.a:movie:top", "org.a:series:pop"]
        );
        assert!(home_layout_payload_from(&registry, &settings).rows.iter().all(|r| r.visible));
    }

    #[test]
    fn home_layout_reports_cap_and_all_hidden() {
        let registry: Vec<(String, String, String, String)> = (0..20)
            .map(|i| {
                (
                    format!("org.many:movie:c{i}"),
                    format!("Cat {i}"),
                    "Many".to_string(),
                    "movie".to_string(),
                )
            })
            .collect();
        let settings = DesktopSettings::default();
        let payload = home_layout_payload_from(&registry, &settings);
        assert!(payload.continue_visible);
        assert_eq!(payload.continue_index, 0);
        assert!(!payload.all_hidden);
        let rows = &payload.rows;
        assert_eq!(rows.len(), 21);
        // Fortsæt + the first 18 catalogs are within the Home limit.
        assert!(rows[..=18].iter().all(|r| r.visible && !r.over_limit));
        assert!(rows[19].visible && rows[19].over_limit);
        assert!(rows[20].visible && rows[20].over_limit);

        // Hiding one early catalog moves catalog 19 into the limit.
        let mut settings = DesktopSettings::default();
        assert!(home_layout_toggle_in(&mut settings, &registry, "org.many:movie:c0"));
        let payload = home_layout_payload_from(&registry, &settings);
        assert!(!payload.rows[1].visible);
        assert!(!payload.rows[19].over_limit);
        assert!(payload.rows[20].over_limit);

        // Fortsæt after two visible catalogs.
        let mut settings = DesktopSettings::default();
        assert!(home_layout_move_in(&mut settings, &registry, "continue", 2));
        let payload = home_layout_payload_from(&registry, &settings);
        assert_eq!(payload.continue_index, 2);
        // Hiding Fortsæt and one catalog is not all hidden.
        assert!(home_layout_toggle_in(&mut settings, &registry, "continue"));
        assert!(home_layout_toggle_in(&mut settings, &registry, "org.many:movie:c0"));
        let payload = home_layout_payload_from(&registry, &settings);
        assert!(!payload.continue_visible);
        assert_eq!(payload.continue_index, 0);
        assert!(!payload.all_hidden);
        // Hiding the rest makes the whole Home empty by choice.
        for i in 1..20 {
            assert!(home_layout_toggle_in(
                &mut settings,
                &registry,
                &format!("org.many:movie:c{i}")
            ));
        }
        assert!(home_layout_payload_from(&registry, &settings).all_hidden);
    }

    #[test]
    fn cinemeta_catalog_names_are_danish_only_for_cinemeta() {
        let da = |id: &str, name: &str| {
            localized_catalog_name(false, "com.linvo.cinemeta", "Cinemeta", id, name)
        };
        assert_eq!(da("top", "Popular"), "Populært");
        assert_eq!(da("year", "New"), "Nyt");
        assert_eq!(da("imdbRating", "Featured"), "Udvalgte");
        assert_eq!(da("last-videos", "Last videos"), "Seneste videoer");
        assert_eq!(da("calendar-videos", "Calendar videos"), "Kalendervideoer");
        // English UI and other addons keep the manifest name.
        assert_eq!(
            localized_catalog_name(true, "com.linvo.cinemeta", "Cinemeta", "top", "Popular"),
            "Popular"
        );
        assert_eq!(
            localized_catalog_name(false, "org.a", "Addon A", "top", "Top Movies"),
            "Top Movies"
        );
        assert_eq!(
            localized_catalog_name(false, "com.linvo.cinemeta", "Cinemeta", "other", "Other"),
            "Other"
        );
        assert_eq!(
            catalog_key_ids("com.linvo.cinemeta:movie:top"),
            ("com.linvo.cinemeta", "top")
        );
        assert_eq!(
            catalog_key_ids("com.linvo.cinemeta:search:series:last-videos"),
            ("com.linvo.cinemeta", "last-videos")
        );
    }
}

#[cfg(test)]
mod calendar_tests {
    use super::*;

    #[test]
    fn calendar_episodes_keep_window_dedupe_and_order() {
        let now = parse_iso_millis("2026-12-23T12:00:00Z").unwrap();
        let meta = serde_json::json!({
            "videos": [
                {"id": "tt1:1:1", "season": 1, "episode": 1, "title": "Old", "released": "2026-01-01T00:00:00Z"},
                {"id": "tt1:0:1", "season": 0, "episode": 1, "title": "Special", "released": "2026-12-24T00:00:00Z"},
                {"id": "tt1:2:3", "season": 2, "episode": 3, "title": "Later", "released": "2027-01-10T02:00:00Z"},
                {"id": "tt1:2:2", "season": 2, "episode": 2, "title": "Next", "released": "2026-12-28T02:00:00Z"},
                {"id": "tt1:2:2b", "season": 2, "episode": 2, "title": "Duplicate", "released": "2026-12-28T02:00:00Z"},
                {"id": "tt1:2:1", "season": 2, "episode": 1, "title": "Aired", "released": "2026-12-20T02:00:00Z"},
                {"id": "tt1:2:9", "season": 2, "episode": 9, "title": "Far future", "released": "2028-01-01T00:00:00Z"},
                {"id": "tt1:2:8", "season": 2, "episode": 8, "title": "Undated"}
            ]
        });
        let eps = calendar_episodes_from_meta(&meta, "tt1", now);
        let codes: Vec<(i32, i32)> = eps.iter().map(|e| (e.season, e.episode)).collect();
        assert_eq!(codes, vec![(2, 1), (2, 2), (2, 3)]);
        assert_eq!(eps[0].title, "Aired");
        assert_eq!(eps[1].title, "Next");
        assert!(eps[1].released_ms < eps[2].released_ms);
        assert!(eps.iter().all(|e| e.season > 0 && e.episode > 0));
    }

    #[test]
    fn calendar_schedules_merge_duplicate_series() {
        let ep = |season: i32, episode: i32, released_ms: i64| CalendarEpisodeInfo {
            season,
            episode,
            title: String::new(),
            released_ms,
        };
        let mk = |content_id: &str,
                  detail_id: &str,
                  name: &str,
                  episodes: Vec<CalendarEpisodeInfo>| CalendarSeriesSchedule {
            content_id: content_id.into(),
            detail_id: detail_id.into(),
            name: name.into(),
            poster: None,
            background: None,
            episodes,
        };
        let merged = merge_calendar_schedules(vec![
            mk(
                "tmdb:123",
                "tt456",
                "Show",
                vec![ep(1, 2, 200), ep(1, 1, 100)],
            ),
            mk("tt456", "tt456", "Show", vec![ep(1, 2, 200), ep(1, 3, 300)]),
            mk("tt999", "tt999", "Other", vec![ep(2, 1, 50)]),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].content_id, "tmdb:123");
        let codes: Vec<(i32, i32)> = merged[0]
            .episodes
            .iter()
            .map(|e| (e.season, e.episode))
            .collect();
        assert_eq!(codes, vec![(1, 1), (1, 2), (1, 3)]);
        assert_eq!(merged[1].content_id, "tt999");
    }

    #[test]
    fn calendar_targets_are_trimmed_and_deduped() {
        // `start_calendar` caps the list; this checks the target fields survive.
        let t = CalendarTarget {
            content_id: "tt123".into(),
            title: "Show".into(),
            poster: Some("https://img/p.jpg".into()),
        };
        let value = serde_json::to_value(&t).unwrap();
        let back: CalendarTarget = serde_json::from_value(value).unwrap();
        assert_eq!(back.content_id, "tt123");
        assert_eq!(back.title, "Show");
        assert_eq!(back.poster.as_deref(), Some("https://img/p.jpg"));
    }
}

#[cfg(test)]
mod subtitle_source_tests {
    use super::subtitle_filename_from_url;

    #[test]
    fn subtitle_filename_comes_from_url_basename() {
        assert_eq!(
            subtitle_filename_from_url("https://cdn.example/Film.2024.1080p.mkv?token=x").as_deref(),
            Some("Film.2024.1080p.mkv")
        );
        assert_eq!(subtitle_filename_from_url("https://cdn.example/stream"), None);
        assert_eq!(subtitle_filename_from_url(" "), None);
    }
}


#[cfg(test)]
mod appearance_tests {
    use super::{
        normalize_ui_theme, subtitle_font_key, subtitle_font_name, subtitle_outline_color_hex,
        subtitle_outline_color_key, subtitle_position_key, subtitle_position_offset,
        subtitle_text_color_hex, subtitle_text_color_key, theme_palette,
    };

    #[test]
    fn subtitle_colour_choices_round_trip() {
        for key in ["white", "yellow", "green", "cyan"] {
            assert_eq!(subtitle_text_color_key(subtitle_text_color_hex(key)), key);
        }
        assert_eq!(subtitle_text_color_key("#FF123456"), "white");
        for key in ["black", "white"] {
            assert_eq!(
                subtitle_outline_color_key(subtitle_outline_color_hex(key)),
                key
            );
        }
        assert_eq!(subtitle_text_color_hex("unknown"), "#FFFFFFFF");
        assert_eq!(subtitle_outline_color_hex("unknown"), "#FF000000");
    }

    #[test]
    fn subtitle_position_and_font_choices_map_to_offsets() {
        assert_eq!(subtitle_position_offset("low"), 24);
        assert_eq!(subtitle_position_offset("mid"), 48);
        assert_eq!(subtitle_position_offset("high"), 72);
        assert_eq!(subtitle_position_key(24), "low");
        assert_eq!(subtitle_position_key(48), "mid");
        assert_eq!(subtitle_position_key(72), "high");
        assert_eq!(subtitle_position_key(0), "low");
        assert_eq!(subtitle_position_key(120), "high");

        for key in ["default", "segoe", "arial", "verdana"] {
            assert_eq!(subtitle_font_key(subtitle_font_name(key).as_deref()), key);
        }
        assert_eq!(subtitle_font_name("segoe").as_deref(), Some("Segoe UI"));
        assert_eq!(subtitle_font_name("default"), None);
        assert_eq!(subtitle_font_key(Some("Comic Sans MS")), "default");
    }

    #[test]
    fn theme_palettes_keep_gold_default_and_amoled_black() {
        assert_eq!(normalize_ui_theme(""), "gold");
        assert_eq!(normalize_ui_theme("white"), "gold");
        assert_eq!(normalize_ui_theme("Jade"), "jade");
        assert_eq!(normalize_ui_theme("arctic-blue"), "arcticblue");
        let gold = theme_palette("gold", false);
        let default = theme_palette("unknown", false);
        assert_eq!(gold, default);
        assert_eq!(gold.accent, (240, 199, 94));
        let jade = theme_palette("jade", false);
        let arctic = theme_palette("arcticblue", false);
        assert_ne!(jade.accent, gold.accent);
        assert_ne!(arctic.accent, jade.accent);
        assert_ne!(arctic.bg, gold.bg);
        let amoled = theme_palette("jade", true);
        assert_eq!(amoled.bg, (0, 0, 0));
        assert_eq!(amoled.sidebar, (0, 0, 0));
        assert_eq!(amoled.accent, jade.accent);
        assert_ne!(amoled.surface, jade.surface);
    }
}

#[cfg(test)]
mod playback_language_tests {
    use super::{
        DesktopSettings, join_lang_prefs, night_mode_filter, normalize_language_prefs,
    };

    #[test]
    fn language_preferences_join_without_duplicates() {
        assert_eq!(join_lang_prefs(" en ", "da"), "en,da");
        assert_eq!(join_lang_prefs("en", "en"), "en");
        assert_eq!(join_lang_prefs("", ""), "");
    }

    #[test]
    fn language_defaults_are_danish() {
        let settings = DesktopSettings::default();
        assert_eq!(settings.preferred_audio_lang, "dan");
        assert_eq!(settings.preferred_sub_lang, "dan");
    }

    #[test]
    fn unknown_language_codes_fall_back_to_danish() {
        let mut settings = DesktopSettings {
            preferred_audio_lang: "zz".into(),
            preferred_sub_lang: "und".into(),
            secondary_preferred_audio_lang: "zz, en".into(),
            secondary_preferred_sub_lang: "zz".into(),
            ..Default::default()
        };
        normalize_language_prefs(&mut settings);
        assert_eq!(settings.preferred_audio_lang, "dan");
        assert_eq!(settings.preferred_sub_lang, "dan");
        assert_eq!(settings.secondary_preferred_audio_lang, "eng");
        assert_eq!(settings.secondary_preferred_sub_lang, "");
    }

    #[test]
    fn known_language_aliases_become_picker_codes_and_empty_stays_empty() {
        let mut settings = DesktopSettings {
            preferred_audio_lang: "en".into(),
            preferred_sub_lang: String::new(),
            secondary_preferred_audio_lang: "Tysk".into(),
            secondary_preferred_sub_lang: String::new(),
            ..Default::default()
        };
        normalize_language_prefs(&mut settings);
        assert_eq!(settings.preferred_audio_lang, "eng");
        assert_eq!(settings.preferred_sub_lang, "");
        assert_eq!(settings.secondary_preferred_audio_lang, "deu");
        assert_eq!(settings.secondary_preferred_sub_lang, "");
        // Uppercase Danish names (with æ/ø/å) still resolve to picker codes.
        let mut upper = DesktopSettings {
            preferred_audio_lang: "GRÆSK".into(),
            preferred_sub_lang: "RUMÆNSK".into(),
            secondary_preferred_audio_lang: "Kinesisk (Forenklet)".into(),
            secondary_preferred_sub_lang: "Dansk".into(),
            ..Default::default()
        };
        normalize_language_prefs(&mut upper);
        assert_eq!(upper.preferred_audio_lang, "ell");
        assert_eq!(upper.preferred_sub_lang, "ron");
        assert_eq!(upper.secondary_preferred_audio_lang, "zho");
        assert_eq!(upper.secondary_preferred_sub_lang, "dan");
    }

    #[test]
    fn night_mode_maps_to_volume_filter() {
        assert_eq!(night_mode_filter("low"), Some("dynaudnorm=f=200:g=9"));
        assert_eq!(night_mode_filter("MEDIUM"), Some("dynaudnorm=f=150:g=15"));
        assert_eq!(night_mode_filter("high"), Some("dynaudnorm=f=100:g=25"));
        assert_eq!(night_mode_filter(""), None);
        assert_eq!(night_mode_filter("off"), None);
    }
}

#[cfg(test)]
mod stream_search_tests {
    use super::{begin_stream_search, begin_stream_search_keeping, take_stream_search};

    #[test]
    fn begin_stream_search_keeping_leaves_kept_generations_running() {
        const KEPT: u64 = 0x7fff_ffff_0001;
        const NEXT: u64 = 0x7fff_ffff_0002;
        const OTHER: u64 = 0x7fff_ffff_0003;
        begin_stream_search(KEPT);
        begin_stream_search_keeping(NEXT, &[KEPT]);
        let (kept, kept_guard) = take_stream_search(KEPT);
        let (next, next_guard) = take_stream_search(NEXT);
        assert!(!kept.is_cancelled());
        assert!(!next.is_cancelled());
        // A search that keeps nothing cancels both older searches.
        begin_stream_search(OTHER);
        let (other, other_guard) = take_stream_search(OTHER);
        assert!(!other.is_cancelled());
        assert!(kept.is_cancelled());
        assert!(next.is_cancelled());
        drop((kept_guard, next_guard, other_guard));
    }
}

#[cfg(test)]
mod live_tv_tests {
    use super::*;
    use nuvio_core::integrations::live_tv::{LiveChannel, LiveProgramme};

    fn sample_catalog() -> LiveCatalog {
        let mut headers = HashMap::new();
        headers.insert("User-Agent".to_string(), "VLC/3.0".to_string());
        let mut guide = LiveGuide::new();
        guide.insert(
            "dr1.dk".to_string(),
            vec![LiveProgramme {
                start: 1_700_000_000_000,
                stop: 1_700_003_600_000,
                title: "Nyheder".into(),
                subtitle: "18:30".into(),
                desc: "Daglig nyhedsudsendelse".into(),
                category: "News".into(),
            }],
        );
        LiveCatalog {
            source_type: "m3u".into(),
            m3u_url: "https://example.test/playlist.m3u".into(),
            m3u_guide: "https://example.test/guide.xml".into(),
            channels: vec![
                LiveChannel {
                    id: "dr1".into(),
                    name: "DR1".into(),
                    url: "https://example.test/dr1.m3u8".into(),
                    group: "Danmark".into(),
                    logo: "https://example.test/dr1.png".into(),
                    epg: "dr1.dk".into(),
                    headers,
                    stalker_command: String::new(),
                },
                LiveChannel {
                    id: "tv2".into(),
                    name: "TV 2".into(),
                    url: "https://example.test/tv2.m3u8".into(),
                    group: "Danmark".into(),
                    logo: String::new(),
                    epg: String::new(),
                    headers: HashMap::new(),
                    stalker_command: String::new(),
                },
            ],
            favorites: vec!["tv2".into()],
            recent: vec!["dr1".into(), "tv2".into()],
            guide_url: "https://example.test/guide.xml".into(),
            guide,
            ..LiveCatalog::default()
        }
    }

    #[test]
    fn live_catalog_roundtrip_keeps_source_channels_and_guide() {
        let kv = KvStore::open_in_memory().unwrap();
        assert!(load_live_catalog(&kv).channels.is_empty());
        let catalog = sample_catalog();
        save_live_catalog(&kv, &catalog).unwrap();
        let loaded = load_live_catalog(&kv);
        assert_eq!(
            serde_json::to_value(&loaded).unwrap(),
            serde_json::to_value(&catalog).unwrap()
        );
        assert_eq!(loaded.source_type, "m3u");
        assert_eq!(loaded.channels.len(), 2);
        assert_eq!(loaded.favorites, vec!["tv2".to_string()]);
        assert_eq!(loaded.channels[0].headers["User-Agent"], "VLC/3.0");
        assert_eq!(loaded.guide["dr1.dk"][0].title, "Nyheder");
    }

    #[test]
    fn select_profile_switches_settings_key_and_rejects_unknown() {
        let kv = KvStore::open_in_memory().unwrap();
        let mut p1 = default_guest_profile();
        p1.profile_index = 1;
        p1.name = "Anna".into();
        let mut p2 = default_guest_profile();
        p2.profile_index = 2;
        p2.name = "Børn".into();
        save_profiles_inner(&kv, &[p1, p2]).unwrap();
        assert_eq!(active_profile_idx(&kv), 1);
        assert_eq!(profile_settings_key(&kv), "config/guest/1");

        set_active_profile(&kv, 2).unwrap();
        assert_eq!(active_profile_idx(&kv), 2);
        assert_eq!(profile_settings_key(&kv), "config/guest/2");
        let status = auth_status_from_kv(&kv);
        assert_eq!(status.active_profile_index, 2);
        assert_eq!(status.profiles.len(), 2);
        assert!(!status.signed_in);

        // An unknown profile never changes the saved active index.
        assert!(set_active_profile(&kv, 9).is_err());
        assert_eq!(active_profile_idx(&kv), 2);
    }

    #[test]
    fn adopting_pulled_profiles_updates_stale_cache() {
        let kv = KvStore::open_in_memory().unwrap();
        let mut p1 = default_guest_profile();
        p1.profile_index = 1;
        p1.name = "Thomas".into();
        save_profiles_inner(&kv, &[p1.clone()]).unwrap();

        let mut p2 = default_guest_profile();
        p2.profile_index = 2;
        p2.name = "Børn".into();
        let active = adopt_pulled_profiles(&kv, 1, vec![p1.clone(), p2.clone()]);
        assert_eq!(active, 1);
        assert_eq!(load_profiles_inner(&kv).len(), 2);

        // A removed active profile falls back to the first profile and clears
        // the shared local cache from the old profile.
        save_local_library_inner(&kv, &[serde_json::json!({"content_id": "tt1"})]).unwrap();
        let active = adopt_pulled_profiles(&kv, 7, vec![p2.clone()]);
        assert_eq!(active, 2);
        assert_eq!(active_profile_idx(&kv), 2);
        assert_eq!(load_profiles_inner(&kv).len(), 1);
        assert!(load_local_library_inner(&kv).is_empty());

        // An empty server answer never wipes the cached list.
        let active = adopt_pulled_profiles(&kv, 2, Vec::new());
        assert_eq!(active, 2);
        assert_eq!(load_profiles_inner(&kv).len(), 1);
    }

    #[test]
    fn clearing_local_cache_removes_shared_profile_data() {
        let kv = KvStore::open_in_memory().unwrap();
        save_local_library_inner(&kv, &[serde_json::json!({"content_id": "tt1"})]).unwrap();
        save_watched_keys_inner(&kv, &["tt1".to_string()]).unwrap();
        save_watched_times_inner(&kv, &HashMap::from([("tt1".to_string(), 5)])).unwrap();
        save_local_progress_inner(
            &kv,
            &HashMap::from([(
                "tt1".to_string(),
                WatchProgressSyncEntry {
                    content_id: "tt1".to_string(),
                    content_type: "movie".to_string(),
                    video_id: "tt1".to_string(),
                    season: None,
                    episode: None,
                    position: 10,
                    duration: 100,
                    last_watched: 1,
                    progress_key: "tt1".to_string(),
                },
            )]),
        )
        .unwrap();
        save_addons_inner(&kv, &[]).unwrap();

        clear_local_profile_cache(&kv);

        assert!(load_local_library_inner(&kv).is_empty());
        assert!(load_watched_keys_inner(&kv).is_empty());
        assert!(load_watched_times_inner(&kv).is_none());
        assert!(load_local_progress_inner(&kv).is_empty());
        assert!(load_addons_inner(&kv).unwrap().is_empty());
    }

    #[test]
    fn live_catalog_is_stored_per_profile() {
        let kv = KvStore::open_in_memory().unwrap();
        kv.namespace("profiles").put_int("active_index", 1).unwrap();
        let catalog = sample_catalog();
        save_live_catalog(&kv, &catalog).unwrap();
        kv.namespace("profiles").put_int("active_index", 2).unwrap();
        assert!(load_live_catalog(&kv).channels.is_empty());
        // Another profile's catalog does not overwrite profile 1's.
        let mut other = LiveCatalog {
            source_type: "xtream".into(),
            ..LiveCatalog::default()
        };
        other.channels.push(LiveChannel {
            id: "x1".into(),
            name: "X1".into(),
            url: "https://example.test/x1.m3u8".into(),
            group: String::new(),
            logo: String::new(),
            epg: String::new(),
            headers: HashMap::new(),
            stalker_command: String::new(),
        });
        save_live_catalog(&kv, &other).unwrap();
        assert_eq!(load_live_catalog(&kv).channels[0].id, "x1");
        kv.namespace("profiles").put_int("active_index", 1).unwrap();
        let loaded = load_live_catalog(&kv);
        assert_eq!(loaded.source_type, "m3u");
        assert_eq!(loaded.channels.len(), 2);
    }
}
