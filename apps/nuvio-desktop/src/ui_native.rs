//! Native Slint front end (no WebView2 / Chromium).
//!
//! The UI is Slint. Video is drawn by libmpv in a child window of the main
//! window, and the player controls are an owned Slint overlay window that
//! stays glued to the bottom of the main window.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use slint::{
    ComponentHandle, Image, Model, ModelRc, PhysicalPosition, PhysicalSize, SharedPixelBuffer,
    SharedString, Timer, TimerMode, VecModel,
};

slint::include_modules!();

use crate::bridge;
use nuvio_core::integrations::floppy::{
    FloppyAction, FloppyConnectionSummary, FloppyTarget,
};
use nuvio_core::integrations::live_tv::{LiveChannel, LiveGuide, LiveProgramme};

#[cfg(target_os = "windows")]
#[path = "ui_native_win.rs"]
mod win;

#[cfg(not(target_os = "windows"))]
mod win {
    pub type Hwnd = isize;
    pub fn epoch_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
    pub fn touch() {}
    pub fn last_activity_ms() -> u64 {
        0
    }
    pub fn hwnd_from_window(_w: &slint::Window) -> isize {
        0
    }
    pub fn enable_dark_menus() {}
    pub fn open_url(_url: &str) -> bool {
        false
    }
    pub fn install_subclass(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn install_shell_hook(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn hook_bar_window(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn set_bar_height(_h: u32) {}
    pub fn set_bar_shape(_bw: i32, _bh: i32, _panel_w: u32, _strip_h: u32) {}
    pub fn set_bar_transparency(_percent: u32) {}
    pub fn place_video(_x: i32, _y: i32, _w: u32, _h: u32) {}
    pub fn release_bar() {}
    pub fn hook_banner_window(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn set_banner_region(_w: u32, _h: u32, _radius: u32) {}
    pub fn set_banner_rect(_x: i32, _y: i32, _w: u32, _h: u32) {}
    pub fn release_banner() {}
    pub fn hook_child_windows(_parent: Hwnd, _tx: super::UiSender) {}
    pub fn set_player_active(_on: bool) {}
    pub fn set_hold_to_speed(_on: bool) {}
    pub fn set_cursor_hidden(_hidden: bool) {}
    pub fn set_bar_menu_open(_on: bool) {}
    pub fn set_tray_enabled(_hwnd: Hwnd, on: bool) -> bool { !on }
    pub fn set_close_to_tray(_on: bool) {}
    pub fn set_tray_lang(_en: bool) {}
    pub fn tray_remove(_hwnd: Hwnd) {}
    pub fn claim_single_instance() -> bool {
        true
    }
    pub fn signal_running_instance() {}
    pub fn hide_main(_hwnd: Hwnd) {}
    pub fn show_and_focus(_hwnd: Hwnd) {}
    pub fn release_subclass() {}
    pub fn client_geometry(_hwnd: Hwnd) -> Option<(i32, i32, u32, u32)> {
        None
    }
    pub fn cursor_pos() -> (i32, i32) {
        (0, 0)
    }
    pub fn cursor_on_player(_hwnd: Hwnd, _cursor: (i32, i32)) -> bool {
        false
    }
    pub fn cursor_on_video(_hwnd: Hwnd, _cursor: (i32, i32)) -> bool {
        false
    }
    pub fn main_visible(_hwnd: Hwnd) -> bool {
        true
    }
    pub fn app_is_active(_hwnd: Hwnd) -> bool {
        true
    }
    pub fn size_drag_active() -> bool {
        false
    }
    pub fn local_date() -> Option<(i32, i32, i32)> {
        None
    }
    pub fn local_date_at(ms: i64) -> Option<(i32, i32, i32)> {
        Some(super::civil_from_days(
            ms.div_euclid(super::CALENDAR_DAY_MS),
        ))
    }
    pub fn local_clock_at(_ms: i64) -> Option<(u32, u32)> {
        None
    }
    pub fn pick_playlist_file(_title: &str, _all_files: &str) -> Option<String> {
        None
    }
    pub fn focus(_hwnd: Hwnd) {}
    pub fn focus_raw(_hwnd: Hwnd) {}
}

const PAGE_LOGIN: i32 = 0;
const PAGE_HOME: i32 = 1;
const PAGE_SEARCH: i32 = 2;
const PAGE_LIBRARY: i32 = 3;
const PAGE_DETAIL: i32 = 4;
const PAGE_STREAMS: i32 = 5;
const PAGE_SETTINGS: i32 = 6;
const PAGE_ADDONS: i32 = 7;
const PAGE_CONTINUE: i32 = 8;
const PAGE_CALENDAR: i32 = 9;
const PAGE_LIVE: i32 = 10;

/// A failed update check (for example offline at startup) is tried again
/// after this long while the login page is showing, so a logged-out user
/// still gets the update bar once the network is back. The Settings card
/// has its own manual check; a successful check clears the retry.
const UPDATE_RETRY_MS: u64 = 30_000;

/// Live TV: channel logos are fetched only for this many rows at the top of
/// the visible list per rebuild (favorites always get one), so a playlist
/// with thousands of channels does not queue thousands of image downloads.
/// The channel list and the TV guide are virtualized with a Slint `ListView`.
const LIVE_LOGO_LIMIT: usize = 250;
/// TV guide grid: pixels per minute on the time axis (30 min = 90 px, one
/// hour = 180 px), like TiviMate's half-hour columns.
const GUIDE_PX_PER_MIN: f32 = 3.0;
/// TV guide grid: the time axis starts at the local midnight of the current
/// day (so a programme that started before midnight is cut at the day
/// start) and runs to the end of the guide data, but at least 24 hours
/// ahead; rows beyond the data stay empty like in TiviMate.
const GUIDE_MIN_FUTURE_MS: i64 = 24 * 3600 * 1000;
const GUIDE_TICK_MS: i64 = 30 * 60 * 1000;
const LIVE_RECENT_MAX: usize = 100;

/// Kalender page: days shown on each side of today, and the refresh interval
/// before entering the page asks the addons again (the meta cache keeps the
/// requests cheap in between).
const CALENDAR_PAST_DAYS: i64 = 7;
const CALENDAR_FUTURE_DAYS: i64 = 120;
const CALENDAR_DAY_MS: i64 = 24 * 3600 * 1000;
const CALENDAR_GRID_WEEKS: usize = 6;
const CALENDAR_REFRESH_TTL: Duration = Duration::from_secs(300);

const HISTORY_MAX: usize = 8;
// All recent searches go into one row; the view wraps it like the poster grids.
const HISTORY_COLS: usize = HISTORY_MAX;

/// Titles a Home catalog section shows before the last row is completed.
const HOME_SECTION_BASE_ITEMS: usize = 20;
/// HomeView layout constants mirrored for the column estimate before
/// SectionView reports the exact width: the sidebar is always the 68 px
/// icon rail (it only opens as a hover overlay, which does not move the
/// page), HomeView padding 32 px on each side and 16 px card spacing. The
/// vertical scrollbar overlays the content and is not subtracted.
const HOME_SIDEBAR_W: f32 = 68.0;
const HOME_PADDING_W: f32 = 64.0;
const HOME_GRID_GAP: f32 = 16.0;

/// Cards to show in one Home section: at least the first
/// `HOME_SECTION_BASE_ITEMS` titles (or all when the catalog has fewer),
/// rounded up to complete the last row for `cols` columns. Extra fetched
/// previews fill the remaining slots; when the addon has no more, all of
/// them are shown.
fn home_section_show_count(total: usize, cols: usize) -> usize {
    if total == 0 {
        return 0;
    }
    let cols = cols.max(1);
    let base = total.min(HOME_SECTION_BASE_ITEMS);
    total.min(base.div_ceil(cols).saturating_mul(cols))
}

/// Poster width for a HomeView width, mirroring `HomeView.card-w` in
/// `app.slint`.
fn home_card_w(view_w: f32) -> f32 {
    if view_w >= 900.0 {
        176.0
    } else if view_w >= 700.0 {
        160.0
    } else {
        140.0
    }
}

/// Estimated poster columns for a window width (logical px). The exact count
/// comes from `SectionView.cols`; this is used until the first report.
fn home_cols_for_window(window_w: f32) -> usize {
    let view_w = (window_w - HOME_SIDEBAR_W).max(0.0);
    let card_w = home_card_w(view_w);
    let content_w = (view_w - HOME_PADDING_W).max(card_w);
    let cols = ((content_w + HOME_GRID_GAP) / (card_w + HOME_GRID_GAP)).floor();
    (cols as usize).max(1)
}

/// True when changing the column count changes how many cards at least one
/// Home section shows. Used to skip needless grid rebuilds on resize (for
/// example when the first SectionView report matches the window estimate).
fn home_show_counts_change(lengths: impl Iterator<Item = usize>, from: usize, to: usize) -> bool {
    lengths
        .into_iter()
        .any(|len| home_section_show_count(len, from) != home_section_show_count(len, to))
}

/// Auto Sync lists the subtitle lines within this distance of the captured
/// time (±5 min, 10 min in total), in playback order. The official desktop
/// only lists its five nearest lines, which is often too few when the
/// subtitle is far out of sync.
const SUB_SYNC_WINDOW_MS: i64 = 300_000;
/// Upper bound of the Auto Sync cue list.
const SUB_SYNC_CUE_MAX: usize = 200;
/// Delay range accepted from Auto Sync and the subtitle delay buttons (ms).
const SUB_DELAY_LIMIT_MS: i64 = 300_000;

// Next-episode card: logical size at bar scale 1.0 (292 px wide, 62 px tall,
// 77 px with a status line — the official desktop card's width and content).
const BANNER_W: f32 = 292.0;
const BANNER_H: f32 = 62.0;
const BANNER_H_STATUS: f32 = 77.0;
// Official default threshold: position / duration >= 99 % (official clamps
// 97..100 %) of an episode longer than 60 s.
const NEXT_EPISODE_THRESHOLD: f64 = 0.99;
// Official next-episode source search: settles after this long with the
// streams that have arrived (streamAutoPlayTimeoutSeconds default is 3 s).
const NEXT_EPISODE_SEARCH_MS: u64 = 3000;
// Next-episode countdown before the matching stream starts (official: 3 s).
const NEXT_EPISODE_COUNTDOWN_SECS: u8 = 3;
// At this part of the episode the next episode's streams are pre-fetched in
// the background, so the next-episode flow has them at once.
const NEXT_EPISODE_PREFETCH_THRESHOLD: f64 = 0.90;
// "Still watching?" prompt: countdown before playback stops (official: 60 s).
const STILL_WATCHING_COUNTDOWN_SECS: u8 = 60;
// Next-episode stream events use their own generation range so they never
// collide with the streams page search (which counts from 0).
const NEXT_SEARCH_GEN_BASE: u64 = 1 << 40;
// In-player Sources searches use their own generation range as well, so they
// never collide with the streams page or the next-episode search.
const SOURCES_SEARCH_GEN_BASE: u64 = 1 << 41;

#[derive(Clone, Copy, Debug)]
pub(crate) enum VideoAction {
    TogglePause,
    SeekRelative(f64),
    VolumeDelta(f64),
    ToggleFullscreen,
    ShowBar,
    Mute,
    NextEpisode,
    HoldSpeedStart,
    HoldSpeedEnd,
    DismissNext,
    /// Live TV: previous/next channel (Page Up / Page Down).
    PrevChannel,
    NextChannel,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum NavAction {
    Back,
    Forward,
    /// Main-window shortcut: 1-6 switch page (2 = Search with focus), see
    /// `Ctl::shortcut`.
    Shortcut(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TrayAction {
    Show,
    Hide,
    Exit,
}

#[derive(Clone, Debug)]
enum BarAct {
    PlayPause,
    SeekBack,
    SeekForward,
    SeekTo(f64),
    SeekPreview(f64),
    Volume(f64),
    ToggleMenu(i32),
    AudioPicked(String),
    AudioOutputPicked(String),
    SubtitlePicked(String),
    SubtitleLangPicked(String),
    SpeedPicked(String),
    ResizePicked(String),
    SourcesPicked(i32),
    SourcesFilterPicked(String),
    SourcesReload,
    SubDelay(i64),
    SubDelayReset,
    AudioDelay(i64),
    AudioDelayReset,
    SkipSegment,
    ChapterPicked(String),
    StillWatchingContinue,
    StillWatchingExit,
    SyncReload,
    SyncCapture,
    SyncCuePicked(String),
    ToggleFullscreen,
    ToggleMaximize,
    NextEpisode,
    PrevChannel,
    NextChannel,
    Close,
}

enum Msg {
    Auth(Result<crate::AuthStatusResponse, String>),
    ProfilesRefreshed(u64, Result<crate::AuthStatusResponse, String>),
    SignOut(Result<(), String>),
    ServerSaved(Result<(), String>),
    HomeAck(u64, Result<crate::HomeCatalogStartAck, String>),
    Calendar {
        run_id: u64,
        result: Result<crate::CalendarPayload, String>,
    },
    LiveLoaded {
        run_id: u64,
        result: Result<crate::LiveLoadResult, String>,
    },
    LiveGuide {
        run_id: u64,
        result: Result<crate::LiveCatalog, String>,
    },
    LiveLink {
        run_id: u64,
        channel_id: String,
        result: Result<(String, HashMap<String, String>), String>,
    },
    SearchAck { seq: u64, result: Result<usize, String> },
    Detail(String, String, Result<Value, String>),
    EpisodeOverviews {
        content_id: String,
        season: i32,
        texts: Vec<String>,
    },
    StreamAck { search_gen: u64, result: Result<usize, String> },
    SourcesAck { search_gen: u64, result: Result<usize, String> },
    NextStreamAck { search_gen: u64, result: Result<usize, String> },
    NextEp {
        content_id: String,
        season: i32,
        episode: i32,
        result: Result<Value, String>,
    },
    WatchedKeys(u64, Result<Vec<String>, String>),
    WatchedToggled(Result<bool, String>),
    FloppyConnected(Result<FloppyConnectionSummary, String>),
    FloppySynced(Result<crate::floppy::FloppySyncSummary, String>),
    FloppyDiag(u64, Result<FloppyConnectionSummary, String>),
    TraktAuthStarted(u64, Result<crate::tracking::TraktDeviceStart, String>),
    TraktAuthDone(u64, Result<String, String>),
    SimklAuthStarted(u64, Result<crate::tracking::SimklPinStart, String>),
    SimklAuthDone(u64, Result<String, String>),
    TrackingSynced(Result<crate::tracking::TrackingSyncSummary, String>),
    LibraryPulled(u64, Result<Vec<Value>, String>),
    LibraryToggled(String, Result<bool, String>),
    ContinueAction(Result<(), String>),
    Addons(u64, Result<Vec<crate::StoredAddon>, String>),
    AddonAdded(Result<Vec<crate::StoredAddon>, String>),
    AddonSubs {
        generation: u64,
        result: Result<Vec<AddonSubDto>, String>,
    },
    SubtitleCues { generation: u64, result: Result<Vec<crate::player_assets::SubtitleCueItem>, String> },
    SkipSegments { generation: u64, result: Result<Vec<crate::skip::SkipSegment>, String> },
    UpdateChecked(Result<crate::updater::AppUpdateInfo, String>),
    UpdateInstalled(Result<(), String>),
    Image { url: String, result: Result<ImgPayload, String> },
    Video(VideoAction),
    Bar(BarAct),
    Nav(NavAction),
    Tray(TrayAction),
}

/// Login page error. Stored so it can be shown again in the selected language.
#[derive(Clone)]
enum LoginErr {
    Backend(String),
    MissingFields,
}

/// Login page status line. Stored so it can be shown again in the selected language.
#[derive(Clone, Copy)]
enum LoginStatus {
    SigningIn,
    SavingServer,
    ServerSaved,
}

#[derive(Clone, Debug)]
enum ImgPayload {
    Rgba(Vec<u8>, u32, u32),
    Svg(Vec<u8>),
}

// ---------------------------------------------------------------------------
// DTOs for backend events (backend structs only implement Serialize).
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
struct MetaDto {
    #[serde(default)]
    id: String,
    #[serde(rename = "type", default)]
    media_type: String,
    #[serde(default, alias = "title")]
    name: String,
    #[serde(default)]
    poster: Option<String>,
    #[serde(default)]
    banner: Option<String>,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default, alias = "releaseInfo")]
    release_info: Option<String>,
    #[serde(default, alias = "imdbRating")]
    imdb_rating: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
}

#[derive(Deserialize, Clone, Default)]
struct SectionDto {
    #[serde(default)]
    order: usize,
    #[serde(default)]
    key: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    addon_name: String,
    #[serde(default)]
    media_type: String,
    #[serde(default)]
    items: Vec<MetaDto>,
}

#[derive(Deserialize, Clone, PartialEq)]
struct CwCardDto {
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
    progress_percent: u8,
    /// Minutes left from the last saved progress (in-progress cards).
    #[serde(default)]
    remaining_minutes: Option<i64>,
    position_ms: i64,
    /// Unix ms of the last activity; used to order calendar series.
    #[serde(default)]
    last_watched: i64,
    /// Meta id for the detail page (resolved IMDb id for `tmdb:` ids).
    #[serde(default)]
    detail_id: String,
    /// "progress" (default), "next" (Next Up) or "done" (finished/caught up).
    #[serde(default)]
    kind: String,
    /// Air date of a Next Up episode (Unix ms) for the "Sendes ..." badge.
    #[serde(default)]
    released_ms: Option<i64>,
    /// Unix ms when the finished seed episode was watched (Next Up cards);
    /// the release alert is computed from it at display time.
    #[serde(default)]
    seed_at: i64,
    /// Season of the finished seed episode (Next Up cards).
    #[serde(default)]
    seed_season: Option<i32>,
}

#[derive(Deserialize)]
struct CwItemDto {
    #[serde(rename = "gen", default)]
    run_id: u64,
    order: usize,
    card: CwCardDto,
}

#[derive(Deserialize)]
struct CwDoneDto {
    #[serde(rename = "gen", default)]
    run_id: u64,
    /// True while finished-series seeds are still resolving in the background;
    /// an empty initial list keeps its loading state until `-settled`/`-plan`.
    #[serde(default)]
    seeds_pending: bool,
}

#[derive(Deserialize)]
struct CwUpdateDto {
    #[serde(rename = "gen", default)]
    run_id: u64,
    card: CwCardDto,
}

#[derive(Deserialize)]
struct CwPlanItemDto {
    order: usize,
    card: CwCardDto,
}

#[derive(Deserialize)]
struct CwPlanDto {
    #[serde(rename = "gen", default)]
    run_id: u64,
    items: Vec<CwPlanItemDto>,
    /// True while finished-series seeds are still resolving in the background.
    #[serde(default)]
    seeds_pending: bool,
}

#[derive(Deserialize)]
struct CwSettledDto {
    #[serde(rename = "gen", default)]
    run_id: u64,
}

#[derive(Deserialize)]
struct SearchSectionDto {
    seq: u64,
    section: SectionDto,
}

#[derive(Deserialize)]
struct SearchDoneDto {
    seq: u64,
    total: usize,
}

/// One recent search. Stored as {"q": query, "img": poster url of the first hit}.
#[derive(Serialize, Deserialize, Clone, Default)]
struct HistoryEntry {
    #[serde(rename = "q", default)]
    query: String,
    #[serde(rename = "img", default)]
    image_url: Option<String>,
}

#[derive(Deserialize, Clone, Default)]
struct StreamDto {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(rename = "infoHash", default)]
    info_hash: Option<String>,
    #[serde(rename = "behaviorHints", default)]
    behavior_hints: Option<Value>,
}

#[derive(Deserialize)]
struct StreamGroupDto {
    #[serde(default)]
    search_gen: u64,
    #[serde(default)]
    order: usize,
    #[serde(default)]
    addon_id: String,
    addon_name: String,
    #[serde(default)]
    streams: Vec<StreamDto>,
}

#[derive(Deserialize, Clone, Default)]
struct TrackDto {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    codec: String,
    #[serde(default)]
    forced: bool,
    #[serde(default)]
    external: bool,
}

#[derive(Deserialize, Clone, Default)]
struct AddonSubDto {
    #[serde(default)]
    url: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    addon_name: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

// ---------------------------------------------------------------------------
// Controller data
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PlayTarget {
    content_id: String,
    /// Meta id for the detail page (resolved IMDb id for `tmdb:` content ids),
    /// used when the title on the streams page opens the title's page.
    detail_id: String,
    media_type: String,
    video_id: String,
    play_id: String,
    tmdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
    title: String,
    episode_title: String,
    start_secs: Option<f64>,
}

struct PlayInfo {
    content_id: String,
    content_type: String,
    video_id: String,
    season: Option<i32>,
    episode: Option<i32>,
    title: String,
    progress_key: String,
}

/// Live TV channel being played. While this is set the player is in live
/// mode: no seek bar, no saved progress, no next episode and no IntroDB.
/// `Ctl::play` stays `None` during live playback.
#[derive(Clone)]
struct LivePlayInfo {
    channel_id: String,
}

#[derive(Clone)]
struct FloppyPlaySession {
    target: FloppyTarget,
    started: bool,
    paused: bool,
}

/// State of one provider card (Trakt or Simkl) in the settings UI.
#[derive(Clone)]
enum ProviderStatus {
    Waiting { code: String, url: String },
    Connected,
    Syncing,
    Synced { watched: usize, resume: usize },
    Disconnected,
    Error(String),
}

/// Active movie/episode playback reported to Trakt and Simkl (start, pause,
/// resume and stop scrobbles).
#[derive(Clone)]
struct TrackPlaySession {
    content_id: String,
    content_type: String,
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
    started: bool,
    paused: bool,
}

#[derive(Clone)]
enum FloppyStatus {
    Source,
    Syncing,
    Connected,
    Synced {
        watched: usize,
        resume: usize,
    },
    Disconnected,
    Error(String),
}

/// True when the Floppy diagnostics show nothing wrong (green status line).
fn floppy_diag_is_clean(
    failed_deliveries: u64,
    behind_by: u64,
    last_error: Option<&str>,
) -> bool {
    failed_deliveries == 0
        && behind_by == 0
        && last_error.map(str::trim).unwrap_or("").is_empty()
}

#[derive(Clone)]
struct StreamChoice {
    addon_id: String,
    /// Index of the addon in the installed list (backend `order`); keeps the
    /// Sources rows and filter chips in a stable addon order.
    addon_order: usize,
    provider: String,
    name: String,
    detail: String,
    meta: String,
    quality: &'static str,
    playable: bool,
    url: String,
    headers: Option<HashMap<String, String>>,
    binge_group: Option<String>,
    sub_hash: Option<String>,
    sub_size: Option<u64>,
    sub_filename: Option<String>,
}

#[derive(Clone)]
struct EpisodeData {
    id: String,
    season: i32,
    episode: i32,
    title: String,
    overview: String,
    thumb: Option<String>,
    released: Option<String>,
}

#[derive(Clone)]
struct SeasonGroup {
    number: i32,
    episodes: Vec<EpisodeData>,
}

#[derive(Clone)]
struct DetailData {
    content_id: String,
    media_type: String,
    play_id: String,
    tmdb_id: Option<String>,
    is_series: bool,
    title: String,
    backdrop_url: Option<String>,
    seasons: Vec<SeasonGroup>,
}

struct ImgEntry {
    state: u8, // 0 = queued, 1 = loading, 2 = ready, 3 = failed
    image: Image,
    last_used: u64,
}

/// Looks up a decoded image, or queues it for download. The same cache is
/// used for every page; `sync_page_images` drops a page's entries when the
/// page is left so the bitmaps do not stay alive in hidden views.
fn image_lookup(
    images: &mut HashMap<String, ImgEntry>,
    pending: &mut VecDeque<(String, u32)>,
    url: Option<&str>,
    max_w: u32,
    frame: u64,
) -> Image {
    let Some(u) = url.map(str::trim).filter(|u| !u.is_empty()) else {
        return Image::default();
    };
    if let Some(entry) = images.get_mut(u) {
        entry.last_used = frame;
        return entry.image.clone();
    }
    images.insert(
        u.to_string(),
        ImgEntry {
            state: 0,
            image: Image::default(),
            last_used: frame,
        },
    );
    pending.push_back((u.to_string(), max_w));
    Image::default()
}

fn image_url_opt(url: &Option<String>) -> Option<String> {
    url.as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
}

/// Re-queues the images of a card grid after it was stripped by
/// `CardGrid::clear_images`. Images still in the disk cache show at once;
/// the rest arrive through `on_image`.
fn restore_grid_images(
    grid: &mut CardGrid,
    images: &mut HashMap<String, ImgEntry>,
    pending: &mut VecDeque<(String, u32)>,
    frame: u64,
) {
    let urls: Vec<String> = grid
        .sections
        .iter()
        .flat_map(|s| s.urls.iter().filter_map(image_url_opt))
        .collect();
    for url in urls {
        let image = image_lookup(images, pending, Some(url.as_str()), 300, frame);
        if image.size().width > 0 {
            grid.apply_image(&url, &image);
        }
    }
}

/// Clears a grid and drops its images from the cache. Use this for every
/// path that empties a grid (refresh, filter, language rebuild) so the URLs
/// do not linger in `Ctl.images` after the grid no longer lists them.
fn drop_grid_cache(grid: &mut CardGrid, images: &mut HashMap<String, ImgEntry>) {
    for url in grid.urls() {
        images.remove(&url);
    }
    grid.clear();
}

struct GridSection {
    items: Vec<CardItem>,
    urls: Vec<Option<String>>,
    row_models: Vec<Rc<VecModel<CardItem>>>,
}

type SectionSpec = (String, String, Vec<CardItem>, Vec<Option<String>>);

struct CardGrid {
    model: Rc<VecModel<Section>>,
    sections: Vec<GridSection>,
    /// Image URL -> (section index, card index), so an arrived poster updates
    /// only the cards that use it instead of scanning every section.
    index: HashMap<String, Vec<(usize, usize)>>,
}

impl CardGrid {
    fn new() -> Self {
        Self {
            model: Rc::new(VecModel::from(Vec::<Section>::new())),
            sections: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn clear(&mut self) {
        self.sections.clear();
        self.index.clear();
        self.model.set_vec(Vec::<Section>::new());
    }

    /// Drops the decoded posters while keeping the cards (titles and URLs), so
    /// the grid can reload them from the disk cache when the page returns.
    fn clear_images(&mut self, removed: &mut Vec<String>) {
        for sec in &mut self.sections {
            for item in &mut sec.items {
                item.image = Image::default();
            }
            if let Some(m) = sec.row_models.first() {
                for (i, item) in sec.items.iter().enumerate() {
                    m.set_row_data(i, item.clone());
                }
            }
            removed.extend(sec.urls.iter().filter_map(image_url_opt));
        }
    }

    fn urls(&self) -> Vec<String> {
        self.sections
            .iter()
            .flat_map(|s| s.urls.iter().filter_map(image_url_opt))
            .collect()
    }

    fn index_section(&mut self, sec_idx: usize) {
        let Some(sec) = self.sections.get(sec_idx) else {
            return;
        };
        for (i, url) in sec.urls.iter().enumerate() {
            if let Some(u) = url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
                self.index.entry(u.to_string()).or_default().push((sec_idx, i));
            }
        }
    }

    /// One row per section. The Slint FlexboxLayout wraps the cards to the
    /// available width, so a section can hold any number of cards.
    fn build_section(
        title: String,
        subtitle: String,
        items: Vec<CardItem>,
        urls: Vec<Option<String>>,
    ) -> (Section, GridSection) {
        let m = Rc::new(VecModel::from(items.clone()));
        let rows = vec![CardRow {
            cards: ModelRc::from(m.clone()),
        }];
        let section = Section {
            title: title.into(),
            subtitle: subtitle.into(),
            rows: ModelRc::new(VecModel::from(rows)),
        };
        (
            section,
            GridSection {
                items,
                urls,
                row_models: vec![m],
            },
        )
    }

    fn push_section(
        &mut self,
        title: String,
        subtitle: String,
        items: Vec<CardItem>,
        urls: Vec<Option<String>>,
    ) {
        if items.is_empty() {
            return;
        }
        let (section, grid) = Self::build_section(title, subtitle, items, urls);
        self.model.push(section);
        self.sections.push(grid);
        self.index_section(self.sections.len() - 1);
    }

    fn set_sections(&mut self, list: Vec<SectionSpec>) {
        self.sections.clear();
        self.index.clear();
        let mut out = Vec::new();
        for (title, subtitle, items, urls) in list {
            if items.is_empty() {
                continue;
            }
            let (section, grid) = Self::build_section(title, subtitle, items, urls);
            out.push(section);
            self.sections.push(grid);
            self.index_section(self.sections.len() - 1);
        }
        self.model.set_vec(out);
    }

    fn apply_image(&mut self, url: &str, image: &Image) {
        let Some(locs) = self.index.get(url).cloned() else {
            return;
        };
        for (si, ii) in locs {
            let Some(sec) = self.sections.get_mut(si) else {
                continue;
            };
            if sec.urls.get(ii).and_then(|u| u.as_deref()).map(str::trim) != Some(url) {
                continue;
            }
            let Some(item) = sec.items.get_mut(ii) else {
                continue;
            };
            item.image = image.clone();
            if let Some(m) = sec.row_models.first() {
                m.set_row_data(ii, item.clone());
            }
        }
    }

    /// Updates the watched check on the existing cards in place, so the
    /// grid keeps its scroll position (no section rebuild).
    fn set_watched(&mut self, watched: &HashSet<String>) {
        for sec in &mut self.sections {
            for (i, item) in sec.items.iter_mut().enumerate() {
                let id = item.key.rsplit('|').next().unwrap_or("");
                let want = watched.contains(id);
                if item.watched != want {
                    item.watched = want;
                    if let Some(m) = sec.row_models.first() {
                        m.set_row_data(i, item.clone());
                    }
                }
            }
        }
    }

    /// Updates the library membership flag on the existing cards in place, so
    /// the card context menus show the right library action.
    fn set_in_library(&mut self, ids: &HashSet<String>) {
        for sec in &mut self.sections {
            for (i, item) in sec.items.iter_mut().enumerate() {
                let id = item.key.rsplit('|').next().unwrap_or("");
                let want = ids.contains(id);
                if item.in_library != want {
                    item.in_library = want;
                    if let Some(m) = sec.row_models.first() {
                        m.set_row_data(i, item.clone());
                    }
                }
            }
        }
    }

    fn model(&self) -> ModelRc<Section> {
        ModelRc::from(self.model.clone())
    }
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// True when `new_pos` is meaningfully further than both the last local
/// progress and the current playback position, and not at the completed end.
/// Used to adopt progress saved by another player when this player resumes.
fn should_adopt_remote_progress(
    prev_pos_ms: i64,
    cur_pos_ms: i64,
    new_pos_ms: i64,
    new_dur_ms: i64,
) -> bool {
    if new_pos_ms <= prev_pos_ms + 2_000 || new_pos_ms <= cur_pos_ms + 3_000 {
        return false;
    }
    if new_dur_ms > 0
        && (new_pos_ms as f64 / new_dur_ms as f64) >= crate::CONTINUE_COMPLETE_FRACTION
    {
        return false;
    }
    true
}

/// True when a progress snapshot differs from the last stored one. A paused
/// or stalled player produces the same snapshot every tick; saving it again
/// would only give the old position a new timestamp and could overwrite newer
/// progress from another player on the Nuvio server.
fn progress_snapshot_changed(
    prev: Option<&crate::WatchProgressSyncEntry>,
    entry: &crate::WatchProgressSyncEntry,
) -> bool {
    let Some(prev) = prev else {
        return true;
    };
    prev.content_id != entry.content_id
        || prev.video_id != entry.video_id
        || prev.season != entry.season
        || prev.episode != entry.episode
        || prev.position != entry.position
        || prev.duration != entry.duration
}

fn shared(s: &str) -> SharedString {
    SharedString::from(s.to_string())
}

// ----- calendar dates -----
// Dates use days since 1970-01-01 in local time, so episodes group under the
// day they air where the user lives.

const MONTHS_DA: [&str; 12] = [
    "januar", "februar", "marts", "april", "maj", "juni", "juli", "august",
    "september", "oktober", "november", "december",
];
const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August",
    "September", "October", "November", "December",
];
const WEEKDAYS_SHORT_DA: [&str; 7] = ["Man", "Tir", "Ons", "Tor", "Fre", "Lør", "Søn"];
const WEEKDAYS_SHORT_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WEEKDAYS_LONG_DA: [&str; 7] = [
    "Mandag", "Tirsdag", "Onsdag", "Torsdag", "Fredag", "Lørdag", "Søndag",
];
const WEEKDAYS_LONG_EN: [&str; 7] = [
    "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
];

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date (year, month, day) for days since 1970-01-01.
fn civil_from_days(z: i64) -> (i32, i32, i32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    (y as i32, m as i32, d as i32)
}

/// Weekday index with Monday = 0 (1970-01-01 was a Thursday).
fn weekday_index(epoch_day: i64) -> usize {
    (epoch_day + 3).rem_euclid(7) as usize
}

fn calendar_month_index(year: i32, month: i32) -> i32 {
    year * 12 + month - 1
}

fn calendar_month_from_index(idx: i32) -> (i32, i32) {
    (idx.div_euclid(12), idx.rem_euclid(12) + 1)
}

fn calendar_month_of_day(day: i64) -> i32 {
    let (y, m, _) = civil_from_days(day);
    calendar_month_index(y, m)
}

fn days_in_month(year: i32, month: i32) -> i64 {
    let next = if month >= 12 {
        days_from_civil(year as i64 + 1, 1, 1)
    } else {
        days_from_civil(year as i64, month as i64 + 1, 1)
    };
    next - days_from_civil(year as i64, month as i64, 1)
}

/// Today as a local epoch day.
fn calendar_today() -> i64 {
    match win::local_date() {
        Some((y, m, d)) if y > 0 && (1..=12).contains(&m) && (1..=31).contains(&d) => {
            days_from_civil(y as i64, m as i64, d as i64)
        }
        _ => unix_ms().div_euclid(CALENDAR_DAY_MS),
    }
}

/// Local epoch day for a UTC Unix timestamp in milliseconds.
fn local_day_of(ms: i64) -> i64 {
    match win::local_date_at(ms) {
        Some((y, m, d)) if y > 0 && (1..=12).contains(&m) && (1..=31).contains(&d) => {
            days_from_civil(y as i64, m as i64, d as i64)
        }
        _ => ms.div_euclid(CALENDAR_DAY_MS),
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "December 2026" in the selected language.
fn format_month(en: bool, year: i32, month: i32) -> String {
    let idx = (month - 1).clamp(0, 11) as usize;
    let name = if en { MONTHS_EN[idx] } else { MONTHS_DA[idx] };
    format!("{} {year}", capitalize(name))
}

/// "Tirsdag 23. december" / "Tuesday, December 23". Includes the year when it
/// differs from today's year.
fn format_full_date(en: bool, epoch_day: i64, today: i64) -> String {
    let (y, m, d) = civil_from_days(epoch_day);
    let (ty, _, _) = civil_from_days(today);
    let wd = weekday_index(epoch_day);
    let mi = (m - 1).clamp(0, 11) as usize;
    if en {
        if y == ty {
            format!("{}, {} {d}", WEEKDAYS_LONG_EN[wd], MONTHS_EN[mi])
        } else {
            format!("{}, {} {d}, {y}", WEEKDAYS_LONG_EN[wd], MONTHS_EN[mi])
        }
    } else if y == ty {
        format!("{} {d}. {}", WEEKDAYS_LONG_DA[wd], MONTHS_DA[mi])
    } else {
        format!("{} {d}. {} {y}", WEEKDAYS_LONG_DA[wd], MONTHS_DA[mi])
    }
}

/// Like `format_full_date`, with a lowercase weekday in Danish sentences.
fn format_day_sentence(en: bool, epoch_day: i64, today: i64) -> String {
    let s = format_full_date(en, epoch_day, today);
    if en { s } else { lower_first(&s) }
}

fn relative_day(en: bool, day: i64, today: i64) -> Option<&'static str> {
    match day - today {
        0 => Some(if en { "Today" } else { "I dag" }),
        1 => Some(if en { "Tomorrow" } else { "I morgen" }),
        -1 => Some(if en { "Yesterday" } else { "I går" }),
        _ => None,
    }
}

fn calendar_day_title(en: bool, day: i64, today: i64) -> String {
    let date = format_full_date(en, day, today);
    match relative_day(en, day, today) {
        Some(rel) if en => format!("{rel} · {date}"),
        Some(rel) => format!("{rel} · {}", lower_first(&date)),
        None => date,
    }
}

/// One scheduled episode of a series the user is watching.
#[derive(Clone)]
struct CalendarEntry {
    content_id: String,
    detail_id: String,
    series: String,
    poster: Option<String>,
    season: i32,
    episode: i32,
    episode_title: String,
    released_ms: i64,
    day: i64,
}

fn merge_calendar_target(
    map: &mut HashMap<String, (i64, crate::CalendarTarget)>,
    target: crate::CalendarTarget,
    sort_at: i64,
) {
    let id = target.content_id.trim().to_string();
    if id.is_empty() {
        return;
    }
    let entry = map.entry(id.clone()).or_insert_with(|| {
        (
            0,
            crate::CalendarTarget {
                content_id: id,
                title: String::new(),
                poster: None,
            },
        )
    });
    if !target.title.trim().is_empty() {
        entry.1.title = target.title;
    }
    if entry.1.poster.is_none() {
        entry.1.poster = target.poster;
    }
    entry.0 = entry.0.max(sort_at);
}

/// Series from the local library JSON (movies are skipped). `added_at`
/// orders library-only series after watched ones.
fn calendar_library_series(items: &[Value]) -> Vec<(i64, crate::CalendarTarget)> {
    let mut out = Vec::new();
    for item in items {
        let Some(id) = item
            .get("content_id")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let ctype = item
            .get("content_type")
            .or_else(|| item.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("movie");
        if !(ctype.eq_ignore_ascii_case("series") || ctype.eq_ignore_ascii_case("tv")) {
            continue;
        }
        let title = item
            .get("title")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let poster = item
            .get("poster")
            .or_else(|| item.get("poster_url"))
            .or_else(|| item.get("image"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let added_at = item.get("added_at").and_then(Value::as_i64).unwrap_or(0);
        out.push((
            added_at,
            crate::CalendarTarget {
                content_id: id.to_string(),
                title,
                poster,
            },
        ));
    }
    out
}

/// Merges the selected calendar sources, newest first, capped at
/// `CALENDAR_MAX_SERIES`. Watching and Library entries with the same
/// content id become one series.
fn build_calendar_targets(
    watching: Vec<(i64, crate::CalendarTarget)>,
    library_items: &[Value],
    include_watching: bool,
    include_library: bool,
) -> Vec<crate::CalendarTarget> {
    let mut map: HashMap<String, (i64, crate::CalendarTarget)> = HashMap::new();
    if include_watching {
        for (sort_at, target) in watching {
            merge_calendar_target(&mut map, target, sort_at);
        }
    }
    if include_library {
        for (sort_at, target) in calendar_library_series(library_items) {
            merge_calendar_target(&mut map, target, sort_at);
        }
    }
    let mut list: Vec<(i64, crate::CalendarTarget)> = map.into_values().collect();
    list.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.content_id.cmp(&b.1.content_id))
    });
    list.truncate(crate::CALENDAR_MAX_SERIES);
    list.into_iter().map(|(_, target)| target).collect()
}

/// Flattens the backend schedules into dated entries inside the display
/// window (7 days back, 120 days ahead), one per series/season/episode.
fn build_calendar_entries(
    series: &[crate::CalendarSeriesSchedule],
    today: i64,
) -> Vec<CalendarEntry> {
    let min_day = today - CALENDAR_PAST_DAYS;
    let max_day = today + CALENDAR_FUTURE_DAYS;
    let mut seen: HashSet<(String, i32, i32)> = HashSet::new();
    let mut out = Vec::new();
    for s in series {
        let detail_id = if s.detail_id.trim().is_empty() {
            s.content_id.clone()
        } else {
            s.detail_id.clone()
        };
        let name = if s.name.trim().is_empty() {
            s.content_id.clone()
        } else {
            s.name.clone()
        };
        for ep in &s.episodes {
            if ep.released_ms <= 0 || ep.season <= 0 || ep.episode <= 0 {
                continue;
            }
            let day = local_day_of(ep.released_ms);
            if day < min_day || day > max_day {
                continue;
            }
            if !seen.insert((s.content_id.clone(), ep.season, ep.episode)) {
                continue;
            }
            out.push(CalendarEntry {
                content_id: s.content_id.clone(),
                detail_id: detail_id.clone(),
                series: name.clone(),
                poster: s.poster.clone().or_else(|| s.background.clone()),
                season: ep.season,
                episode: ep.episode,
                episode_title: ep.title.trim().to_string(),
                released_ms: ep.released_ms,
                day,
            });
        }
    }
    out.sort_by(|a, b| {
        a.day
            .cmp(&b.day)
            .then_with(|| a.released_ms.cmp(&b.released_ms))
            .then_with(|| a.series.to_lowercase().cmp(&b.series.to_lowercase()))
            .then_with(|| (a.season, a.episode).cmp(&(b.season, b.episode)))
    });
    out
}

/// 42 cells (6 weeks, Monday first) for the displayed month.
fn build_calendar_cells(
    year: i32,
    month: i32,
    today: i64,
    selected: i64,
    entries: &[CalendarEntry],
) -> Vec<CalendarCell> {
    let first = days_from_civil(year as i64, month as i64, 1);
    let start = first - weekday_index(first) as i64;
    let mut cells = Vec::with_capacity(CALENDAR_GRID_WEEKS * 7);
    for i in 0..(CALENDAR_GRID_WEEKS * 7) {
        let day = start + i as i64;
        let (cy, cm, cd) = civil_from_days(day);
        let count = entries.iter().filter(|e| e.day == day).count();
        cells.push(CalendarCell {
            day: shared(&cd.to_string()),
            epoch_day: day as i32,
            in_month: cy == year && cm == month,
            today: day == today,
            selected: day == selected,
            has_episodes: count > 0,
            count_text: shared(&count.to_string()),
        });
    }
    cells
}

fn next_calendar_day(entries: &[CalendarEntry], after: i64) -> Option<i64> {
    entries
        .iter()
        .map(|e| e.day)
        .filter(|d| *d > after)
        .min()
}

/// Network errors come from the HTTP library in English.
fn translate_network_da(inner: &str) -> String {
    let low = inner.to_lowercase();
    if low.contains("error sending request")
        || low.contains("connection refused")
        || low.contains("dns error")
        || low.contains("failed to lookup")
        || low.contains("connect")
    {
        return "Netværksfejl: kunne ikke få forbindelse til serveren.".to_string();
    }
    if low.contains("timed out") || low.contains("timeout") {
        return "Netværksfejl: tiden løb ud. Prøv igen.".to_string();
    }
    if low.contains("insecure connection") {
        return "Netværksfejl: serveren omdirigerede til en usikker forbindelse.".to_string();
    }
    if low.contains("builder error")
        || low.contains("relative url without a base")
        || low.contains("invalid url")
        || low.contains("invalid dns name")
    {
        return "Ugyldig URL.".to_string();
    }
    format!("Netværksfejl: {inner}")
}

/// Backend errors are English strings. Show them in Danish when Danish is
/// selected. Unknown messages are returned unchanged.
fn translate_error_da(msg: &str) -> String {
    let m = msg.trim();
    let exact: Option<&str> = match m {
        "Invalid login credentials" => Some("Forkert e-mail eller adgangskode."),
        "Email address is invalid" => Some("E-mailadressen er ugyldig."),
        "Signup requires a valid password" => Some("Du skal skrive en adgangskode."),
        "Request rate limit reached" => Some("For mange forsøg. Prøv igen senere."),
        "server redirected to an insecure connection" => {
            Some("serveren omdirigerede til en usikker forbindelse")
        }
        "Email not confirmed" => Some("E-mailadressen er ikke bekræftet."),
        "User already registered" => Some("E-mailadressen er allerede registreret."),
        "User not found" => Some("Brugeren blev ikke fundet."),
        "Unable to validate email address: invalid format" => Some("E-mailadressen er ugyldig."),
        "Signups not allowed for this instance" => {
            Some("Det er ikke muligt at oprette en konto på denne server.")
        }
        "Email rate limit exceeded" => Some("For mange forsøg. Prøv igen senere."),
        "No active Supabase session" => Some("Ingen aktiv session. Log ind igen."),
        "Invalid server URL." => Some("Ugyldig server-URL."),
        "This is the official Nuvio server. Use the official server option instead." => {
            Some("Dette er den officielle Nuvio-server. Brug den officielle server i stedet.")
        }
        "Server discovery response is too large." => {
            Some("Svaret fra serveropslaget er for stort.")
        }
        "Unsupported server discovery version." => {
            Some("Serveropslaget bruger en version, som ikke understøttes.")
        }
        "This URL does not point to a Nuvio server." => {
            Some("Denne URL peger ikke på en Nuvio-server.")
        }
        "This is not a self-hosted Nuvio server." => {
            Some("Dette er ikke en selvhostet Nuvio-server.")
        }
        "Server discovery document is missing required configuration." => {
            Some("Serveropslaget mangler påkrævet konfiguration.")
        }
        "This server does not support email and password sign-in." => {
            Some("Denne server understøtter ikke login med e-mail og adgangskode.")
        }
        "No service returned metadata for this title." => {
            Some("Ingen tjeneste returnerede oplysninger om denne titel.")
        }
        "Missing content_id" => Some("Mangler indhold-id."),
        "Empty stream URL." => Some("Tom stream-URL."),
        "Manifest root must be an object" => Some("Manifestet skal være et JSON-objekt."),
        "Invalid Floppy server URL." => Some("Ugyldig Floppy-server-URL."),
        "Floppy token is invalid or revoked." => Some("Floppy-token er ugyldig eller tilbagekaldt."),
        "Floppy token lacks the required permission." => {
            Some("Floppy-token mangler den nødvendige tilladelse.")
        }
        "Floppy sync is initializing. Try again shortly." => {
            Some("Floppy-synkroniseringen starter. Prøv igen om lidt.")
        }
        "Floppy sync state expired. The sync was restarted." => {
            Some("Floppy-synkroniseringen er udløbet. Prøv igen.")
        }
        "Floppy could not find the title." => Some("Floppy kunne ikke finde titlen."),
        "Floppy rejected the request." => Some("Floppy afviste forespørgslen."),
        "Floppy is not configured." => Some("Floppy er ikke forbundet."),
        "Missing Floppy server URL or token." => Some("Skriv Floppy-server og token."),
        "Enter an M3U URL that starts with http:// or https://." => {
            Some("Skriv en M3U-URL, der starter med http:// eller https://.")
        }
        "Enter an HTTP or HTTPS URL for the server." => {
            Some("Skriv en HTTP- eller HTTPS-URL til serveren.")
        }
        "Invalid Xtream response. Check the credentials." => {
            Some("Ugyldigt svar fra Xtream. Tjek brugernavn og adgangskode.")
        }
        "The server refused the login. Check the username and password." => {
            Some("Serveren afviste login. Tjek brugernavn og adgangskode.")
        }
        "Invalid portal URL." => Some("Ugyldig portal-URL."),
        "Invalid portal response." => Some("Ugyldigt svar fra portalen."),
        "Stalker Portal token unavailable." => {
            Some("Stalker-portalen gav ingen adgangskode (token).")
        }
        "Enter an HTTP/HTTPS portal URL and the MAC address." => {
            Some("Skriv portalens URL og MAC-adressen.")
        }
        "Invalid XMLTV guide." => Some("Ugyldig XMLTV-guide."),
        "Invalid URL." => Some("Ugyldig URL."),
        "HTTP client unavailable." => Some("HTTP-klienten er ikke tilgængelig."),
        "Could not fetch the document." => Some("Kunne ikke hente dokumentet."),
        "The server did not respond in time." => Some("Serveren svarede ikke i tide."),
        "Could not read the response." => Some("Kunne ikke læse svaret."),
        "No channels found in the source." => Some("Ingen kanaler fundet i kilden."),
        "No TV guide URL is set." => Some("Der er ingen TV-guide-URL."),
        "The channel is no longer in the list." => {
            Some("Kanalen findes ikke længere på listen.")
        }
        "For this HLS manifest, enter the stream URL." => {
            Some("Dette er en HLS-manifest. Skriv stream-URL'en i stedet.")
        }
        _ => None,
    };
    if let Some(da) = exact {
        return da.to_string();
    }
    if m.to_lowercase().starts_with("password is known to be weak") {
        return "Adgangskoden er for svag. Vælg en stærkere adgangskode.".to_string();
    }
    if let Some(rest) = m.strip_prefix("The server returned HTTP ") {
        return format!("Serveren svarede med HTTP {}", rest.trim_end_matches('.'));
    }
    if let Some(rest) = m.strip_prefix("Failed to open '")
        && let Some((bin, err)) = rest.split_once("': ")
    {
        return format!(
            "Kunne ikke starte ekstern afspiller ({bin}): {}",
            translate_error_da(err)
        );
    }
    if let Some(rest) = m.strip_prefix("Floppy server error (") {
        return format!("Floppy-serverfejl ({rest}");
    }
    if let Some(rest) = m.strip_prefix("Could not reach Floppy: ") {
        return format!("Kunne ikke få forbindelse til Floppy: {}", translate_network_da(rest));
    }
    if let Some(rest) = m.strip_prefix("Invalid response from Floppy: ") {
        return format!("Ugyldigt svar fra Floppy: {rest}");
    }
    if let Some(rest) = m.strip_prefix("Invalid server discovery document: ") {
        return format!("Ugyldigt svar fra serveropslaget: {rest}");
    }
    if let Some(rest) = m.strip_prefix("Server discovery failed with HTTP ") {
        return format!("Serveropslaget svarede med HTTP {}", rest.trim_end_matches('.'));
    }
    if let Some(rest) = m.strip_prefix("Connection failed: ") {
        return format!("Forbindelsen mislykkedes: {}", translate_error_da(rest));
    }
    if let Some(rest) = m.strip_prefix("Server discovery failed (") {
        if let Some((target, err)) = rest.split_once("): ") {
            return format!(
                "Serveropslag mislykkedes ({target}): {}",
                translate_error_da(err)
            );
        }
        return format!("Serveropslag mislykkedes ({rest}");
    }
    if let Some(rest) = m.strip_prefix("Failed to connect to ") {
        if let Some((target, err)) = rest.split_once(": ") {
            return format!(
                "Kunne ikke få forbindelse til {target}: {}",
                translate_error_da(err)
            );
        }
        return format!("Kunne ikke få forbindelse til {rest}");
    }
    if let Some(rest) = m.strip_prefix("Manifest error: ") {
        return format!("Manifestfejl: {}", translate_error_da(rest));
    }
    if let Some(rest) = m.strip_prefix("Missing required field: ") {
        return format!("Manifestet mangler feltet: {rest}");
    }
    if let Some(rest) = m.strip_prefix("URL error: ") {
        return format!("URL-fejl: {rest}");
    }
    if let Some(rest) = m.strip_prefix("JSON error: ") {
        return format!("Formatfejl: {rest}");
    }
    if let Some(rest) = m.strip_prefix("API error (") {
        return format!("Serverfejl ({rest}");
    }
    if let Some(rest) = m.strip_prefix("HTTP error: ") {
        return translate_network_da(rest);
    }
    if let Some(rest) = m.strip_prefix("HTTP ")
        && let Some((code, body)) = rest.split_once(": ")
        && !code.is_empty()
        && code.chars().all(|c| c.is_ascii_digit())
    {
        return format!("HTTP-fejl {code}: {body}");
    }
    if let Some(rest) = m.strip_prefix("For security purposes, you can only request this after ") {
        if let Some(secs) = rest.strip_suffix(" seconds") {
            return format!("Af sikkerhedshensyn kan du først prøve igen om {secs} sekunder.");
        }
        return format!("Af sikkerhedshensyn kan du først prøve igen om {rest}");
    }
    if let Some(rest) = m.strip_prefix("Password should be at least ") {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return format!("Adgangskoden skal være mindst {digits} tegn.");
        }
        return "Adgangskoden er for kort.".to_string();
    }
    m.to_string()
}

fn model_rc<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

/// Matches an already lowercased title against a trimmed, lowercased query.
fn library_matches_query(title_lower: &str, query_lower: &str) -> bool {
    query_lower.is_empty() || title_lower.contains(query_lower)
}

/// Sort key for A-Å/A-Z that keeps Danish Æ, Ø, Å after Z (and in that order).
fn danish_sort_key(title_lower: &str) -> String {
    title_lower
        .chars()
        .map(|c| match c {
            'æ' => '\u{7b}',
            'ø' => '\u{7c}',
            'å' => '\u{7d}',
            other => other,
        })
        .collect()
}

/// Year from a release info string ("2021–", "2023-05-01"). A year in
/// parentheses wins, so "Blade Runner 2049 (2017)" gives 2017.
fn parse_year(text: &str) -> Option<i32> {
    let valid = |s: &str| s.parse::<i32>().ok().filter(|y| (1880..=2100).contains(y));
    if let Some(start) = text.find('(')
        && let Some(len) = text[start + 1..].find(')')
        && let Some(year) = valid(text[start + 1..start + 1 + len].trim())
    {
        return Some(year);
    }
    text.split(|c: char| !c.is_ascii_digit())
        .find(|s| s.len() == 4)
        .and_then(valid)
}

/// Rating stored as a number or a string ("8.0", "8,0"); 0 and invalid = none.
fn parse_rating(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    let n = v.as_f64().or_else(|| {
        v.as_str()
            .map(|s| s.trim().replace(',', "."))
            .and_then(|s| s.parse::<f64>().ok())
    })?;
    (n.is_finite() && n > 0.0).then_some(n)
}

/// Caption under a library card: "★ 7.9 · 2021", or the part that exists.
fn library_card_caption(rating: Option<f64>, year: Option<i32>) -> String {
    match (rating, year) {
        (Some(r), Some(y)) => format!("★ {r:.1} · {y}"),
        (Some(r), None) => format!("★ {r:.1}"),
        (None, Some(y)) => y.to_string(),
        (None, None) => String::new(),
    }
}

fn normalize_library_sort(key: &str) -> &'static str {
    match key.trim() {
        "title" => "title",
        "year" => "year",
        "rating" => "rating",
        _ => "added",
    }
}

/// Subtitle size preset shown in Settings: "16", "20" (default), "24" or "28".
fn normalize_subtitle_size(v: f64) -> &'static str {
    if (v - 16.0).abs() < 0.5 {
        "16"
    } else if (v - 24.0).abs() < 0.5 {
        "24"
    } else if (v - 28.0).abs() < 0.5 {
        "28"
    } else {
        "20"
    }
}

fn json_names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|n| {
                n.as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// Fact line on the detail page: country, age rating, status and studio.
fn detail_facts_line(meta: &Value, is_series: bool, lang_en: bool) -> String {
    let mut facts: Vec<String> = Vec::new();
    if let Some(country) = vstr(meta, &["country"]) {
        facts.push(country);
    }
    if let Some(age) = vstr(meta, &["ageRating"]) {
        facts.push(age);
    }
    if let Some(status) = vstr(meta, &["status"]) {
        let status = if lang_en {
            status
        } else {
            match status.as_str() {
                "Returning Series" => "Fortsætter".to_string(),
                "Ended" => "Afsluttet".to_string(),
                "Released" => "Udgivet".to_string(),
                "In Production" => "I produktion".to_string(),
                "Planned" => "Planlagt".to_string(),
                "Canceled" | "Cancelled" => "Annulleret".to_string(),
                "Rumored" => "Rygte".to_string(),
                _ => status,
            }
        };
        facts.push(status);
    }
    let company_key = if is_series { "networks" } else { "production" };
    if let Some(company) = vstr(meta, &[company_key]) {
        let short: Vec<&str> = company
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(2)
            .collect();
        if !short.is_empty() {
            facts.push(short.join(", "));
        }
    }
    facts.join(" · ")
}

/// Crew line on the detail page: creator/director and writers.
fn detail_crew_line(meta: &Value, is_series: bool, lang_en: bool) -> String {
    let directors = json_names(meta.get("director"));
    let mut writers = json_names(meta.get("writers"));
    if writers.is_empty() {
        // Cinemeta calls the writers field `writer`.
        writers = json_names(meta.get("writer"));
    }
    let mut crew: Vec<String> = Vec::new();
    if !directors.is_empty() {
        let label = match (lang_en, is_series) {
            (true, true) => "Created by",
            (true, false) => "Directed by",
            (false, true) => "Skabt af",
            (false, false) => "Instrueret af",
        };
        crew.push(format!("{label} {}", directors.join(", ")));
    }
    if !writers.is_empty() && writers != directors {
        let label = if lang_en { "Written by" } else { "Skrevet af" };
        crew.push(format!("{label} {}", writers.join(", ")));
    }
    crew.join(" · ")
}

/// Detail page tab index: `0` is the details tab and `1..` picks one extra
/// section ("Mere som dette", collection). Unknown or stale picks clamp to a
/// valid tab so the page never shows an empty tab.
fn detail_tab_for(index: i32, sections: usize) -> usize {
    if index <= 0 {
        0
    } else {
        (index as usize).min(sections)
    }
}

/// Formats one MDBList rating as a pill label and value.
fn detail_rating_pill(
    source: &str,
    value: f64,
    maximum: f64,
    lang_en: bool,
) -> Option<(String, String)> {
    let source = source.trim();
    if source.is_empty() || value < 0.0 || maximum <= 0.0 || value > maximum {
        return None;
    }
    let percent = format!("{:.0}%", value / maximum * 100.0);
    let one_decimal = format!("{value:.1}");
    Some(match source {
        "imdb" => ("IMDb".to_string(), one_decimal),
        "tmdb" => ("TMDB".to_string(), one_decimal),
        "letterboxd" => ("Letterboxd".to_string(), one_decimal),
        "metacritic" => ("Metacritic".to_string(), percent),
        "rottentomatoes" | "tomatoes" => ("Rotten Tomatoes".to_string(), percent),
        "audience" => (
            if lang_en { "Audience" } else { "Publikum" }.to_string(),
            percent,
        ),
        "mal" => ("MyAnimeList".to_string(), one_decimal),
        "trakt" => ("Trakt".to_string(), one_decimal),
        other => (
            other.to_string(),
            if maximum > 10.0 { percent } else { one_decimal },
        ),
    })
}

/// Window icon for the title bar and taskbar, decoded from the bundled PNG.
fn app_icon() -> Image {
    const ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
    match image::load_from_memory(ICON_PNG) {
        Ok(img) => {
            let rgba = img
                .resize_exact(256, 256, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            let (w, h) = rgba.dimensions();
            let buffer =
                SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), w, h);
            Image::from_rgba8(buffer)
        }
        Err(_) => Image::default(),
    }
}

/// Loads the bundled SVG icons into the `Ico` global of one window component.
/// Slint globals are per component instance, so the main window and the player
/// bar each get their own copy.
fn load_icons(ico: Ico) {
    fn svg(data: &'static [u8]) -> Image {
        slint::Image::load_from_svg_data(data).unwrap_or_default()
    }
    ico.set_home(svg(include_bytes!("../ui-native/icons/home.svg")));
    ico.set_search(svg(include_bytes!("../ui-native/icons/search.svg")));
    ico.set_library(svg(include_bytes!("../ui-native/icons/library.svg")));
    ico.set_continue_watching(svg(include_bytes!("../ui-native/icons/continue.svg")));
    ico.set_calendar(svg(include_bytes!("../ui-native/icons/calendar.svg")));
    ico.set_live_tv(svg(include_bytes!("../ui-native/icons/live-tv.svg")));
    ico.set_chevron_left(svg(include_bytes!("../ui-native/icons/chevron-left.svg")));
    ico.set_chevron_right(svg(include_bytes!("../ui-native/icons/chevron-right.svg")));
    ico.set_settings(svg(include_bytes!("../ui-native/icons/settings.svg")));
    ico.set_play(svg(include_bytes!("../ui-native/icons/play.svg")));
    ico.set_play_light(svg(include_bytes!("../ui-native/icons/play-light.svg")));
    ico.set_pause(svg(include_bytes!("../ui-native/icons/pause.svg")));
    ico.set_volume(svg(include_bytes!("../ui-native/icons/volume.svg")));
    ico.set_audio(svg(include_bytes!("../ui-native/icons/audio.svg")));
    ico.set_subtitles(svg(include_bytes!("../ui-native/icons/subtitles.svg")));
    ico.set_sources(svg(include_bytes!("../ui-native/icons/source.svg")));
    ico.set_fullscreen(svg(include_bytes!("../ui-native/icons/fullscreen.svg")));
    ico.set_fullscreen_exit(svg(include_bytes!(
        "../ui-native/icons/fullscreen-exit.svg"
    )));
    ico.set_close(svg(include_bytes!("../ui-native/icons/close.svg")));
    ico.set_refresh(svg(include_bytes!("../ui-native/icons/refresh.svg")));
    ico.set_trash(svg(include_bytes!("../ui-native/icons/trash.svg")));
    ico.set_back(svg(include_bytes!("../ui-native/icons/back.svg")));
    ico.set_add(svg(include_bytes!("../ui-native/icons/add.svg")));
    ico.set_back10(svg(include_bytes!("../ui-native/icons/back10.svg")));
    ico.set_forward10(svg(include_bytes!("../ui-native/icons/forward10.svg")));
    ico.set_mute(svg(include_bytes!("../ui-native/icons/mute.svg")));
    ico.set_speed(svg(include_bytes!("../ui-native/icons/speed.svg")));
    ico.set_aspect(svg(include_bytes!("../ui-native/icons/aspect.svg")));
    ico.set_check(svg(include_bytes!("../ui-native/icons/check.svg")));
    ico.set_bookmark(svg(include_bytes!("../ui-native/icons/bookmark.svg")));
    ico.set_bookmark_fill(svg(include_bytes!("../ui-native/icons/bookmark-fill.svg")));
    ico.set_sync(svg(include_bytes!("../ui-native/icons/sync.svg")));
    ico.set_spinner(svg(include_bytes!("../ui-native/icons/spinner.svg")));
    ico.set_arrow_up(svg(include_bytes!("../ui-native/icons/arrow-up.svg")));
    ico.set_arrow_down(svg(include_bytes!("../ui-native/icons/arrow-down.svg")));
    ico.set_skip_next(svg(include_bytes!("../ui-native/icons/skip-next.svg")));
    ico.set_logo(app_icon());
}

/// Runs one UI handler. A panic is written to the crash log (by the global
/// panic hook) and contained here, so a single bad event does not close the app.
fn guard(f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        crate::crash_log::note("ui: panic i haendelse fanget - appen fortsaetter");
    }
}

fn fmt_time(secs: f64) -> String {
    let total = if secs.is_finite() && secs > 0.0 { secs as u64 } else { 0 };
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn fmt_speed(speed: f64) -> String {
    let rounded = (speed * 100.0).round() / 100.0;
    format!("{rounded}x")
}

fn format_sub_delay(ms: i64) -> String {
    if ms == 0 {
        "0.0 s".to_string()
    } else {
        format!("{:+.1} s", ms as f64 / 1000.0)
    }
}

/// Auto Sync cue list: the lines within `window_ms` of the captured time,
/// ordered by playback time so the list reads like the subtitles do. When the
/// window holds more than `max` lines, the ones closest to the captured time
/// are kept (still in playback order). With no line inside the window the
/// closest `max` lines are offered, so the list is never empty.
fn nearby_cue_indices(
    cues: &[crate::player_assets::SubtitleCueItem],
    captured_ms: i64,
    window_ms: i64,
    max: usize,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..cues.len())
        .filter(|&i| (cues[i].time_ms - captured_ms).abs() <= window_ms)
        .collect();
    if order.is_empty() {
        order = (0..cues.len()).collect();
    }
    if order.len() > max {
        order.sort_by_key(|&i| ((cues[i].time_ms - captured_ms).abs(), cues[i].time_ms));
        order.truncate(max);
    }
    order.sort_by_key(|&i| (cues[i].time_ms, i));
    order
}

/// Writes the Auto Sync cue rows into the persistent Slint model and returns
/// `true` when the row set was replaced. When the rows keep the same id,
/// time and text, only a changed selection flag is written, so picking a
/// line keeps the list's scroll position and does not re-lay out up to 200
/// rows; the caller then scrolls the list to the top on a replacement.
fn update_cue_model(model: &VecModel<CueItem>, items: Vec<CueItem>) -> bool {
    let same_rows = model.row_count() == items.len()
        && items.iter().enumerate().all(|(i, it)| {
            model.row_data(i).is_some_and(|old| {
                old.id == it.id && old.time == it.time && old.text == it.text
            })
        });
    if !same_rows {
        model.set_vec(items);
        return true;
    }
    for (i, it) in items.into_iter().enumerate() {
        if model
            .row_data(i)
            .is_some_and(|old| old.selected != it.selected)
        {
            model.set_row_data(i, it);
        }
    }
    false
}

/// Syncs a persistent Slint model with `items` without replacing it: equal
/// rows at the start and end stay untouched and only the differing middle is
/// written (`set_row_data`, `insert`, `remove`). Lists that grow while the
/// user watches (Sources rows, stream cards) therefore keep the existing row
/// items and the scroll position instead of resetting the whole repeater.
fn profile_display_name(p: &crate::NuvioProfile, lang_en: bool) -> String {
    let name = p.name.trim();
    if name.is_empty() {
        if lang_en {
            format!("Profile {}", p.profile_index)
        } else {
            format!("Profil {}", p.profile_index)
        }
    } else {
        name.to_string()
    }
}

fn profile_initial(name: &str) -> String {
    name.chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".to_string())
}

fn profile_tint(hex: &str) -> slint::Color {
    let fallback = slint::Color::from_rgb_u8(0x1E, 0x88, 0xE5);
    let h = hex.trim().trim_start_matches('#');
    if !h.is_ascii() {
        return fallback;
    }
    let parse = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        6 => match (parse(&h[0..2]), parse(&h[2..4]), parse(&h[4..6])) {
            (Some(r), Some(g), Some(b)) => slint::Color::from_rgb_u8(r, g, b),
            _ => fallback,
        },
        3 => match (parse(&h[0..1]), parse(&h[1..2]), parse(&h[2..3])) {
            (Some(r), Some(g), Some(b)) => slint::Color::from_rgb_u8(r * 17, g * 17, b * 17),
            _ => fallback,
        },
        _ => fallback,
    }
}

fn sync_model<T: Clone + PartialEq + 'static>(model: &VecModel<T>, items: Vec<T>) {
    let old_len = model.row_count();
    let new_len = items.len();
    let mut pre = 0;
    while pre < old_len && pre < new_len && model.row_data(pre).as_ref() == Some(&items[pre]) {
        pre += 1;
    }
    if pre == old_len && pre == new_len {
        return;
    }
    let mut suf = 0;
    while suf < old_len - pre
        && suf < new_len - pre
        && model.row_data(old_len - 1 - suf).as_ref() == Some(&items[new_len - 1 - suf])
    {
        suf += 1;
    }
    let old_mid = old_len - pre - suf;
    let new_mid = new_len - pre - suf;
    let common = old_mid.min(new_mid);
    for (idx, item) in items.iter().enumerate().skip(pre).take(common) {
        if model.row_data(idx).as_ref() != Some(item) {
            model.set_row_data(idx, item.clone());
        }
    }
    if new_mid > old_mid {
        for (idx, item) in items.iter().enumerate().take(new_len - suf).skip(pre + common) {
            model.insert(idx, item.clone());
        }
    } else if old_mid > new_mid {
        for _ in (pre + new_mid)..(old_len - suf) {
            model.remove(pre + new_mid);
        }
    }
}

/// Delay that moves the picked subtitle line to the captured video time: a
/// line that starts at `cue_start_ms` must appear later by the difference
/// (positive delay = later subtitles, matching mpv's `sub-delay`).
fn auto_sync_delay_ms(captured_ms: i64, cue_start_ms: i64) -> i64 {
    (captured_ms - cue_start_ms).clamp(-SUB_DELAY_LIMIT_MS, SUB_DELAY_LIMIT_MS)
}

/// Language a subtitle is grouped under in the subtitle menu: the English
/// language name in lowercase (`dan`, `da` and `dansk` all become `danish`),
/// or `__unknown__` when the track has no usable language tag.
fn subtitle_group_key(raw: &str) -> String {
    let label = subtitle_language_label(raw, true);
    let lower = label.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "unknown" {
        "__unknown__".to_string()
    } else {
        lower
    }
}

/// Sort order of the language rows: Danish first and English second (the app
/// targets Danish users), the rest alphabetically, unknown languages last.
fn subtitle_group_rank(key: &str, label: &str) -> (u8, String) {
    match key {
        "danish" => (0, String::new()),
        "english" => (1, String::new()),
        "__unknown__" => (3, String::new()),
        _ => (2, label.to_lowercase()),
    }
}

/// All playback language choices as `(canonical code, English name, Danish
/// name)`. Covers every language `subtitle_language_label` knows; the
/// pickers sort the list by the shown name.
const PLAYBACK_LANGUAGES: &[(&str, &str, &str)] = &[
    ("dan", "Danish", "Dansk"),
    ("eng", "English", "Engelsk"),
    ("nor", "Norwegian", "Norsk"),
    ("swe", "Swedish", "Svensk"),
    ("fin", "Finnish", "Finsk"),
    ("isl", "Icelandic", "Islandsk"),
    ("deu", "German", "Tysk"),
    ("nld", "Dutch", "Hollandsk"),
    ("fra", "French", "Fransk"),
    ("spa", "Spanish", "Spansk"),
    ("es-la", "Spanish (Latin America)", "Spansk (Latinamerika)"),
    ("ita", "Italian", "Italiensk"),
    ("pol", "Polish", "Polsk"),
    ("ces", "Czech", "Tjekkisk"),
    ("slk", "Slovak", "Slovakisk"),
    ("hun", "Hungarian", "Ungarsk"),
    ("ron", "Romanian", "Rumænsk"),
    ("bul", "Bulgarian", "Bulgarsk"),
    ("hrv", "Croatian", "Kroatisk"),
    ("srp", "Serbian", "Serbisk"),
    ("slv", "Slovenian", "Slovensk"),
    ("bos", "Bosnian", "Bosnisk"),
    ("mkd", "Macedonian", "Makedonsk"),
    ("sqi", "Albanian", "Albansk"),
    ("ell", "Greek", "Græsk"),
    ("tur", "Turkish", "Tyrkisk"),
    ("rus", "Russian", "Russisk"),
    ("ukr", "Ukrainian", "Ukrainsk"),
    ("bel", "Belarusian", "Hviderussisk"),
    ("est", "Estonian", "Estisk"),
    ("lav", "Latvian", "Lettisk"),
    ("lit", "Lithuanian", "Litauisk"),
    ("ara", "Arabic", "Arabisk"),
    ("heb", "Hebrew", "Hebraisk"),
    ("fas", "Persian", "Persisk"),
    ("kur", "Kurdish", "Kurdisk"),
    ("aze", "Azerbaijani", "Aserbajdsjansk"),
    ("azb", "South Azerbaijani", "Sydaserbajdsjansk"),
    ("hin", "Hindi", "Hindi"),
    ("ben", "Bengali", "Bengalsk"),
    ("tam", "Tamil", "Tamil"),
    ("tel", "Telugu", "Telugu"),
    ("mal", "Malayalam", "Malayalam"),
    ("kan", "Kannada", "Kannada"),
    ("mar", "Marathi", "Marathi"),
    ("guj", "Gujarati", "Gujarati"),
    ("pan", "Punjabi", "Punjabi"),
    ("urd", "Urdu", "Urdu"),
    ("ind", "Indonesian", "Indonesisk"),
    ("msa", "Malay", "Malajisk"),
    ("tha", "Thai", "Thai"),
    ("vie", "Vietnamese", "Vietnamesisk"),
    ("jpn", "Japanese", "Japansk"),
    ("kor", "Korean", "Koreansk"),
    ("zho", "Chinese (Simplified)", "Kinesisk (forenklet)"),
    ("zh-tw", "Chinese (Traditional)", "Kinesisk (traditionelt)"),
    ("zhc", "Chinese (Cantonese)", "Kinesisk (kantonesisk)"),
    ("cat", "Catalan", "Catalansk"),
    ("eus", "Basque", "Baskisk"),
    ("glg", "Galician", "Galicisk"),
    ("cym", "Welsh", "Walisisk"),
    ("gle", "Irish", "Irsk"),
    ("afr", "Afrikaans", "Afrikaans"),
    ("swa", "Swahili", "Swahili"),
    ("zul", "Zulu", "Zulu"),
    ("hye", "Armenian", "Armensk"),
    ("kat", "Georgian", "Georgisk"),
    ("kaz", "Kazakh", "Kasakhisk"),
    ("uzb", "Uzbek", "Usbekisk"),
    ("kir", "Kyrgyz", "Kirgisisk"),
    ("tgk", "Tajik", "Tadsjikisk"),
    ("tuk", "Turkmen", "Turkmensk"),
    ("khm", "Khmer", "Khmer"),
    ("lao", "Lao", "Lao"),
    ("mya", "Burmese", "Burmesisk"),
    ("nep", "Nepali", "Nepalesisk"),
    ("sin", "Sinhala", "Singalesisk"),
];

/// Languages shown in a picker before the user types a search: the languages
/// most viewers pick from. Every other language is found by searching for its
/// name or code.
const PLAYBACK_COMMON_CODES: &[&str] = &[
    "dan", "eng", "nor", "swe", "deu", "nld", "fra", "spa", "ita", "pol", "ces", "ell", "tur",
    "rus", "ara", "hin", "jpn", "kor", "zho", "zh-tw", "vie", "tha",
];

/// Maps language table entries to picker options with localized names, sorted
/// by the shown name.
fn playback_lang_options_sorted(
    en: bool,
    mut langs: Vec<&'static (&'static str, &'static str, &'static str)>,
) -> Vec<LangOption> {
    langs.sort_by_key(|lang| pick(en, lang.1, lang.2).to_lowercase());
    langs
        .into_iter()
        .map(|lang| LangOption {
            code: shared(lang.0),
            name: shared(pick(en, lang.1, lang.2)),
        })
        .collect()
}

/// Options for the playback language pickers with localized names, sorted by
/// the shown name. Covers every language; the open picker uses the searchable
/// filter below to keep its chip list short.
fn playback_lang_options(en: bool) -> Vec<LangOption> {
    playback_lang_options_sorted(en, PLAYBACK_LANGUAGES.iter().collect())
}

/// Turns lowercase text into a forgiving search key: Danish and a few common
/// accented letters are spelled out so "graesk" matches "Græsk".
fn lang_search_fold(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'æ' => out.push_str("ae"),
            'ø' | 'ö' | 'ó' => out.push('o'),
            'å' | 'ä' | 'á' => out.push('a'),
            'ü' | 'ú' => out.push('u'),
            'é' | 'è' | 'ê' => out.push('e'),
            'í' => out.push('i'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            _ => out.push(c),
        }
    }
    out
}

/// Playback languages shown in a picker for a search query. An empty query
/// lists the common languages (see `PLAYBACK_COMMON_CODES`) plus the currently
/// selected language, so opening a picker stays short while every language is
/// one search away; with `all` set (the "show all languages" chip) and an
/// empty query every language is listed. Otherwise every word must appear in
/// the code, the English name or the Danish name (so both "tysk" and
/// "german" work), or be an alias of the language ("he", "hr").
/// The result is sorted by the shown name.
fn filter_playback_lang_options(
    en: bool,
    query: &str,
    selected_code: &str,
    all: bool,
) -> Vec<LangOption> {
    let words: Vec<String> = lang_search_fold(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if words.is_empty() && all {
        return playback_lang_options(en);
    }
    let selected_key = playback_lang_selected(selected_code);
    let matched: Vec<(&str, String)> = words
        .iter()
        .map(|w| (w.as_str(), playback_lang_selected(w)))
        .collect();
    let langs: Vec<&'static (&'static str, &'static str, &'static str)> = PLAYBACK_LANGUAGES
        .iter()
        .filter(|lang| {
            if matched.is_empty() {
                return PLAYBACK_COMMON_CODES.contains(&lang.0)
                    || lang.0 == selected_key.as_str();
            }
            let hay = lang_search_fold(&format!("{} {} {}", lang.0, lang.1, lang.2));
            matched
                .iter()
                .all(|(word, code)| hay.contains(*word) || code.as_str() == lang.0)
        })
        .collect();
    playback_lang_options_sorted(en, langs)
}

/// Maps a stored language preference (including older aliases such as `en` and
/// 2-letter codes such as `hr`) to the matching picker code, so the right row
/// is marked active. Unknown codes are returned normalized.
pub(crate) fn playback_lang_selected(raw: &str) -> String {
    let key = raw.trim().to_lowercase().replace('_', "-");
    if key.is_empty() {
        return String::new();
    }
    let key = match key.as_str() {
        "iw" => "heb",
        "zh-hant" => "zh-tw",
        _ => key.as_str(),
    };
    // `subtitle_language_label` knows the aliases and 2-letter codes, so its
    // English label leads to the table entry; Danish names work as typed text.
    let label = subtitle_language_label(key, true).to_lowercase();
    if let Some(lang) = PLAYBACK_LANGUAGES
        .iter()
        .find(|l| l.1.to_lowercase() == label)
    {
        return lang.0.to_string();
    }
    let trimmed = raw.trim().to_lowercase();
    if let Some(lang) = PLAYBACK_LANGUAGES.iter().find(|l| {
        l.2.to_lowercase() == trimmed || l.1.to_lowercase() == trimmed
    }) {
        return lang.0.to_string();
    }
    key.to_string()
}

/// True when `code` is one of the languages in the playback picker.
pub(crate) fn playback_lang_supported(code: &str) -> bool {
    PLAYBACK_LANGUAGES.iter().any(|l| l.0 == code)
}

/// Human-readable text for a playback language preference. Handles empty
/// values and older comma-separated lists.
fn playback_lang_display(raw: &str, en: bool, empty_label: &str) -> String {
    let mut names: Vec<String> = Vec::new();
    for part in raw.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let name = subtitle_language_label(&playback_lang_selected(part), en);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        empty_label.to_string()
    } else {
        names.join(", ")
    }
}

/// Human-readable language name for subtitle rows. Accepts ISO 639-1/2 codes
/// and the 3-letter codes OpenSubtitles returns (`eng`, `deu`, ...).
fn subtitle_language_label(raw: &str, en: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut key = trimmed.to_lowercase().replace('_', "-");
    // Region subtags (en-US, da-DK, es-MX, es-419) name the same language as
    // their base code. Regional variants with their own label (Spanish (Latin
    // America), Chinese Simplified/Traditional) and script subtags such as
    // zh-Hant keep their key.
    let region_specific = matches!(
        key.as_str(),
        "es-419"
            | "es-la"
            | "es-lat"
            | "zh-cn"
            | "zh-tw"
            | "zh-hk"
            | "chi-cn"
            | "chi-tw"
    );
    if !region_specific
        && let Some((base, region)) = key.split_once('-')
        && !base.is_empty()
        && ((region.len() == 2 && region.bytes().all(|b| b.is_ascii_alphabetic()))
            || (region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit())))
    {
        key = base.to_string();
    }
    let name = match key.as_str() {
        "da" | "dan" | "dansk" | "danish" => pick(en, "Danish", "Dansk"),
        "en" | "eng" | "english" | "engelsk" => pick(en, "English", "Engelsk"),
        "nb" | "nob" | "nor" | "no" | "norsk" => pick(en, "Norwegian", "Norsk"),
        "sv" | "swe" | "svensk" => pick(en, "Swedish", "Svensk"),
        "fi" | "fin" => pick(en, "Finnish", "Finsk"),
        "is" | "isl" | "ice" => pick(en, "Icelandic", "Islandsk"),
        "de" | "deu" | "ger" => pick(en, "German", "Tysk"),
        "nl" | "nld" | "dut" => pick(en, "Dutch", "Hollandsk"),
        "fr" | "fra" | "fre" => pick(en, "French", "Fransk"),
        "es" | "spa" => pick(en, "Spanish", "Spansk"),
        "es-419" | "es-la" | "es-lat" | "spl" => {
            pick(en, "Spanish (Latin America)", "Spansk (Latinamerika)")
        }
        "it" | "ita" => pick(en, "Italian", "Italiensk"),
        "pl" | "pol" => pick(en, "Polish", "Polsk"),
        "cs" | "ces" | "cze" => pick(en, "Czech", "Tjekkisk"),
        "sk" | "slk" | "slo" => pick(en, "Slovak", "Slovakisk"),
        "hu" | "hun" => pick(en, "Hungarian", "Ungarsk"),
        "ro" | "ron" | "rum" => pick(en, "Romanian", "Rumænsk"),
        "bg" | "bul" => pick(en, "Bulgarian", "Bulgarsk"),
        "hr" | "hrv" => pick(en, "Croatian", "Kroatisk"),
        "sr" | "srp" => pick(en, "Serbian", "Serbisk"),
        "sl" | "slv" => pick(en, "Slovenian", "Slovensk"),
        "bs" | "bos" => pick(en, "Bosnian", "Bosnisk"),
        "mk" | "mkd" | "mac" => pick(en, "Macedonian", "Makedonsk"),
        "sq" | "sqi" | "alb" => pick(en, "Albanian", "Albansk"),
        "el" | "ell" | "gre" => pick(en, "Greek", "Græsk"),
        "tr" | "tur" => pick(en, "Turkish", "Tyrkisk"),
        "ru" | "rus" => pick(en, "Russian", "Russisk"),
        "uk" | "ukr" => pick(en, "Ukrainian", "Ukrainsk"),
        "be" | "bel" => pick(en, "Belarusian", "Hviderussisk"),
        "et" | "est" => pick(en, "Estonian", "Estisk"),
        "lv" | "lav" => pick(en, "Latvian", "Lettisk"),
        "lt" | "lit" => pick(en, "Lithuanian", "Litauisk"),
        "ar" | "ara" => pick(en, "Arabic", "Arabisk"),
        "he" | "heb" => pick(en, "Hebrew", "Hebraisk"),
        "fa" | "fas" | "per" => pick(en, "Persian", "Persisk"),
        "ku" | "kur" => pick(en, "Kurdish", "Kurdisk"),
        "az" | "aze" => pick(en, "Azerbaijani", "Aserbajdsjansk"),
        "azb" => pick(en, "South Azerbaijani", "Sydaserbajdsjansk"),
        "hi" | "hin" => pick(en, "Hindi", "Hindi"),
        "bn" | "ben" => pick(en, "Bengali", "Bengalsk"),
        "ta" | "tam" => pick(en, "Tamil", "Tamil"),
        "te" | "tel" => pick(en, "Telugu", "Telugu"),
        "ml" | "mal" => pick(en, "Malayalam", "Malayalam"),
        "kn" | "kan" => pick(en, "Kannada", "Kannada"),
        "mr" | "mar" => pick(en, "Marathi", "Marathi"),
        "gu" | "guj" => pick(en, "Gujarati", "Gujarati"),
        "pa" | "pan" => pick(en, "Punjabi", "Punjabi"),
        "ur" | "urd" => pick(en, "Urdu", "Urdu"),
        "id" | "ind" => pick(en, "Indonesian", "Indonesisk"),
        "ms" | "msa" | "may" => pick(en, "Malay", "Malajisk"),
        "th" | "tha" => pick(en, "Thai", "Thai"),
        "vi" | "vie" => pick(en, "Vietnamese", "Vietnamesisk"),
        "ja" | "jpn" => pick(en, "Japanese", "Japansk"),
        "ko" | "kor" => pick(en, "Korean", "Koreansk"),
        "zh" | "zho" | "chi" | "zh-cn" | "zhs" | "chi-cn" | "zh-hans" => {
            pick(en, "Chinese (Simplified)", "Kinesisk (forenklet)")
        }
        "zh-tw" | "zh-hk" | "zht" | "chi-tw" | "zh-hant" => {
            pick(en, "Chinese (Traditional)", "Kinesisk (traditionelt)")
        }
        "zhc" | "yue" => pick(en, "Chinese (Cantonese)", "Kinesisk (kantonesisk)"),
        "ca" | "cat" => pick(en, "Catalan", "Catalansk"),
        "eu" | "eus" | "baq" => pick(en, "Basque", "Baskisk"),
        "gl" | "glg" => pick(en, "Galician", "Galicisk"),
        "cy" | "cym" | "wel" => pick(en, "Welsh", "Walisisk"),
        "ga" | "gle" => pick(en, "Irish", "Irsk"),
        "af" | "afr" => pick(en, "Afrikaans", "Afrikaans"),
        "sw" | "swa" => pick(en, "Swahili", "Swahili"),
        "zu" | "zul" => pick(en, "Zulu", "Zulu"),
        "hy" | "hye" | "arm" => pick(en, "Armenian", "Armensk"),
        "ka" | "kat" | "geo" => pick(en, "Georgian", "Georgisk"),
        "kk" | "kaz" => pick(en, "Kazakh", "Kasakhisk"),
        "uz" | "uzb" => pick(en, "Uzbek", "Usbekisk"),
        "ky" | "kir" => pick(en, "Kyrgyz", "Kirgisisk"),
        "tg" | "tgk" => pick(en, "Tajik", "Tadsjikisk"),
        "tk" | "tuk" => pick(en, "Turkmen", "Turkmensk"),
        "km" | "khm" => pick(en, "Khmer", "Khmer"),
        "lo" | "lao" => pick(en, "Lao", "Lao"),
        "my" | "mya" | "bur" => pick(en, "Burmese", "Burmesisk"),
        "ne" | "nep" => pick(en, "Nepali", "Nepalesisk"),
        "si" | "sin" => pick(en, "Sinhala", "Singalesisk"),
        "und" | "unknown" => pick(en, "Unknown", "Ukendt"),
        _ => {
            // Full language names from addon metadata ("Spanish", "Spansk").
            if let Some(&(_, english, danish)) = PLAYBACK_LANGUAGES.iter().find(|(_, en_name, da_name)| {
                key == en_name.to_lowercase() || key == da_name.to_lowercase()
            }) {
                return pick(en, english, danish).to_string();
            }
            return trimmed.to_uppercase();
        }
    };
    name.to_string()
}

fn pick(en: bool, english: &'static str, danish: &'static str) -> &'static str {
    if en { english } else { danish }
}

/// FNV-1a step for the cheap content signatures of the player menu models.
fn fnv1a(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

/// Content signature of the Audio menu's output chips: the device list and
/// the device mpv uses now.
fn audio_output_snapshot_sig(outputs: &[(String, String)], device: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for (name, label) in outputs {
        fnv1a(&mut h, name.as_bytes());
        fnv1a(&mut h, &[0]);
        fnv1a(&mut h, label.as_bytes());
        fnv1a(&mut h, &[0]);
    }
    fnv1a(&mut h, device.as_bytes());
    h
}

/// Hashes the track fields that the player menu shows.
fn fnv_tracks(h: &mut u64, tracks: &[TrackDto]) {
    for t in tracks {
        fnv1a(h, &t.id.to_le_bytes());
        fnv1a(h, t.title.as_bytes());
        fnv1a(h, t.lang.as_bytes());
        fnv1a(h, t.codec.as_bytes());
        fnv1a(h, &[t.selected as u8, t.external as u8, t.forced as u8]);
    }
}

fn progress_key_for(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}_s{s}e{e}"),
        _ => content_id.to_string(),
    }
}

/// Goal of a poster-card context menu action. Explicit goals ("watch" vs
/// "unwatch") keep a stale menu from toggling the wrong way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CardContextGoal {
    SetWatched(bool),
    SetLibrary(bool),
}

fn card_context_goal(action: &str) -> Option<CardContextGoal> {
    match action {
        "watch" => Some(CardContextGoal::SetWatched(true)),
        "unwatch" => Some(CardContextGoal::SetWatched(false)),
        "library" => Some(CardContextGoal::SetLibrary(true)),
        "unlibrary" => Some(CardContextGoal::SetLibrary(false)),
        _ => None,
    }
}

fn watched_goal(action: &str) -> Option<bool> {
    match action {
        "watch" => Some(true),
        "unwatch" => Some(false),
        _ => None,
    }
}

/// Content type stored in watched/library records ("tv" is kept as "series").
fn card_content_type(mt: &str) -> &'static str {
    if mt.eq_ignore_ascii_case("series") || mt.eq_ignore_ascii_case("tv") {
        "series"
    } else {
        "movie"
    }
}

/// Quality buckets, best first. "other" holds streams with no quality tag.
const STREAM_QUALITIES: [&str; 6] = [
    "4K", "1440p", "1080p", "720p", "SD", "other",
];

/// Quality bucket of a stream, read from its name, title and description.
/// Returns "4K", "1440p", "1080p", "720p", "SD" or "other" when the text has
/// no quality tag. The best tag wins when a text holds more than one.
fn stream_quality(text: &str) -> &'static str {
    let mut best = 9u8;
    let mut out = "other";
    for tok in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let (rank, label) = match tok.to_ascii_lowercase().as_str() {
            "2160p" | "4k" | "uhd" => (0u8, "4K"),
            "1440p" => (1, "1440p"),
            "1080p" | "fhd" => (2, "1080p"),
            "720p" => (3, "720p"),
            "480p" | "360p" | "sd" => (4, "SD"),
            _ => continue,
        };
        if rank < best {
            best = rank;
            out = label;
        }
    }
    out
}

/// True when a character is an emoji (or an emoji control) that add-ons put
/// in front of short info lines, such as "📦 2.74 GB" or "🇬🇧 English".
fn is_stream_emoji(c: char) -> bool {
    matches!(
        c,
        '\u{1F000}'..='\u{1FAFF}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2B00}'..='\u{2BFF}'
            | '\u{FE0F}'
            | '\u{200D}'
            | '\u{20E3}'
    )
}

/// Splits an emoji-led info line at its emojis: "🇬🇧 English" -> ["English"],
/// "📦 2.74 GB ⚡ 12 Mbps" -> ["2.74 GB", "12 Mbps"].
fn stream_emoji_segments(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, parts: &mut Vec<String>| {
        let part = cur.split_whitespace().collect::<Vec<_>>().join(" ");
        if !part.is_empty() {
            parts.push(part);
        }
        cur.clear();
    };
    for c in text.chars() {
        if is_stream_emoji(c) {
            flush(&mut cur, &mut parts);
        } else {
            cur.push(c);
        }
    }
    flush(&mut cur, &mut parts);
    parts
}

/// Splits the raw stream lines into the long text lines (title, file name)
/// and the short info lines marked with an emoji (size, language). Emojis are
/// stripped from the info lines and repeated info is left out. An emoji-led
/// line with several emoji-separated facts counts as info too, even when it
/// is longer than 32 characters (for example "📦 2.74 GB ⚡ 12 Mbps 🎞️ HEVC").
fn split_stream_detail(parts: &[String]) -> (String, String) {
    let is_meta = |l: &str| {
        l.chars()
            .next()
            .is_some_and(|c| !c.is_ascii() && !c.is_alphanumeric())
            && (l.chars().count() <= 32 || stream_emoji_segments(l).len() >= 2)
    };
    let lines: Vec<&str> = parts
        .iter()
        .flat_map(|p| p.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let body: Vec<&str> = lines.iter().copied().filter(|l| !is_meta(l)).collect();
    let mut meta: Vec<String> = Vec::new();
    for line in lines.iter().copied().filter(|l| is_meta(l)) {
        for part in stream_emoji_segments(line) {
            if !meta.iter().any(|m| m.eq_ignore_ascii_case(&part)) {
                meta.push(part);
            }
        }
    }
    (body.join("\n"), meta.join(" · "))
}

/// Maximum number of technical tags shown on a stream card.
const STREAM_TAGS_MAX: usize = 6;
/// Maximum number of free-text notes shown on a stream card.
const STREAM_NOTES_MAX: usize = 2;
/// File extensions that mark a line as a file name, not a note.
const VIDEO_FILE_EXTS: [&str; 10] = [
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "wmv", "mpg",
];

/// Lowercase words of a text (letters and digits only).
fn stream_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// True when the words hold an episode code such as "s02e08" or "2x08".
fn has_episode_marker(words: &[String]) -> bool {
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    words.iter().any(|w| {
        if let Some(rest) = w.strip_prefix('s')
            && let Some((season, episode)) = rest.split_once('e')
            && numeric(season)
            && numeric(episode)
        {
            return true;
        }
        w.split_once('x')
            .is_some_and(|(season, episode)| season.len() <= 2 && numeric(season) && numeric(episode))
    })
}

/// True when the last word is a video file extension.
fn has_video_extension(words: &[String]) -> bool {
    words
        .last()
        .is_some_and(|w| VIDEO_FILE_EXTS.contains(&w.as_str()))
}

/// Technical tag for one lowercase word: `(key, label)`. The key removes
/// duplicates, the label is what the card shows.
fn stream_word_tag(word: &str) -> Option<(&'static str, &'static str)> {
    // Audio tags often carry a channel suffix without a space ("DDP5.1", "AAC2.0").
    if let Some(rest) = word.strip_prefix("ddp")
        && (rest.is_empty() || rest.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(("ddp", "DD+"));
    }
    if let Some(rest) = word.strip_prefix("aac")
        && (rest.is_empty() || rest.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(("aac", "AAC"));
    }
    match word {
        "hevc" | "h265" | "x265" => Some(("hevc", "HEVC")),
        "avc" | "h264" | "x264" => Some(("h264", "H.264")),
        "av1" | "av01" => Some(("av1", "AV1")),
        "vp9" => Some(("vp9", "VP9")),
        "dv" => Some(("dv", "Dolby Vision")),
        "remux" | "bdremux" => Some(("remux", "REMUX")),
        "bluray" | "bdrip" | "brrip" => Some(("bluray", "Blu-ray")),
        "webdl" => Some(("webdl", "WEB-DL")),
        "webrip" => Some(("webrip", "WEBRip")),
        "hdtv" => Some(("hdtv", "HDTV")),
        "dvdrip" | "dvd" => Some(("dvd", "DVD")),
        "hdr10" => Some(("hdr10", "HDR10")),
        "hdr" => Some(("hdr", "HDR")),
        "hlg" => Some(("hlg", "HLG")),
        "atmos" => Some(("atmos", "Atmos")),
        "truehd" => Some(("truehd", "TrueHD")),
        "dtshd" | "dtsx" => Some(("dtshd", "DTS-HD")),
        "dts" => Some(("dts", "DTS")),
        "eac3" => Some(("ddp", "DD+")),
        "ac3" => Some(("ac3", "AC3")),
        "flac" => Some(("flac", "FLAC")),
        "opus" => Some(("opus", "OPUS")),
        "extended" => Some(("extended", "Extended")),
        "unrated" => Some(("unrated", "Unrated")),
        "remastered" => Some(("remastered", "Remastered")),
        "proper" => Some(("proper", "PROPER")),
        "repack" => Some(("repack", "REPACK")),
        "3d" => Some(("3d", "3D")),
        _ => None,
    }
}

/// Technical tag written as two words ("Dolby Vision", "Blu-ray", "WEB-DL",
/// "H.265", "DTS-HD", "TrueHD", "HDR 10"). Returns the tag and whether the
/// next word belongs to it.
fn stream_pair_tag(word: &str, next: Option<&str>) -> Option<((&'static str, &'static str), bool)> {
    let pair = match (word, next) {
        ("dolby", Some("vision")) => (("dv", "Dolby Vision"), true),
        ("dovi", _) => (("dv", "Dolby Vision"), false),
        ("blu", Some("ray")) => (("bluray", "Blu-ray"), true),
        ("web", Some("dl")) => (("webdl", "WEB-DL"), true),
        ("dts", Some("hd")) => (("dtshd", "DTS-HD"), true),
        ("true", Some("hd")) => (("truehd", "TrueHD"), true),
        ("h", Some("265")) => (("hevc", "HEVC"), true),
        ("h", Some("264")) => (("h264", "H.264"), true),
        ("hdr", Some("10")) => (("hdr10", "HDR10"), true),
        _ => return None,
    };
    Some(pair)
}

/// Technical tags found in the words of one line, in reading order. The raw
/// line lets "HDR10+" keep its plus sign (the words alone read "hdr10").
fn stream_line_tags(line: &str, words: &[String]) -> Vec<(&'static str, &'static str)> {
    let hdr10_plus = line.to_ascii_lowercase().contains("hdr10+");
    let label = |tag: (&'static str, &'static str)| {
        if hdr10_plus && tag.0 == "hdr10" {
            ("hdr10", "HDR10+")
        } else {
            tag
        }
    };
    let mut tags = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        let next = words.get(i + 1).map(String::as_str);
        if let Some((tag, consumed_next)) = stream_pair_tag(word, next) {
            tags.push(label(tag));
            i += if consumed_next { 2 } else { 1 };
            continue;
        }
        if let Some(tag) = stream_word_tag(word) {
            tags.push(label(tag));
        }
        i += 1;
    }
    tags
}

/// Shortens a text to at most `max` characters, with an ellipsis when cut.
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Makes a stream description short and useful for the stream cards. Add-ons
/// often repeat the title, the episode and the file name in several lines;
/// those release-style lines are reduced to their technical tags (codec,
/// source, HDR, audio). Short notes with other information are kept.
fn display_stream_detail(
    detail: &str,
    name: &str,
    provider: &str,
    title: &str,
    episode_title: &str,
) -> String {
    let lines: Vec<&str> = detail
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let title_words = stream_words(title);
    let episode_words = stream_words(episode_title);
    let name_words = stream_words(name);
    let provider_words = stream_words(provider);
    let line_words: Vec<Vec<String>> = lines.iter().map(|l| stream_words(l)).collect();

    let title_match = |words: &[String]| {
        title_words.len() >= 2 && title_words.iter().all(|t| words.contains(t))
    };
    let episode_only = |words: &[String]| {
        !words.is_empty()
            && episode_words.len() >= 2
            && words.iter().all(|w| episode_words.contains(w))
    };
    let year_title = |line: &str, words: &[String]| {
        words.len() <= 9
            && line.contains('(')
            && words.last().is_some_and(|w| {
                w.len() == 4
                    && w.bytes().all(|b| b.is_ascii_digit())
                    && matches!(w.parse::<u32>(), Ok(1900..=2099))
            })
    };
    let same_as_identity = |words: &[String]| {
        !words.is_empty() && (words == name_words.as_slice() || words == provider_words.as_slice())
    };

    let mut release: Vec<bool> = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        let words = &line_words[idx];
        let mut is_release = words.is_empty()
            || has_video_extension(words)
            || has_episode_marker(words)
            || title_match(words)
            || episode_only(words)
            || year_title(line, words)
            || same_as_identity(words)
            || (line.matches('.').count() >= 4 && !line.contains(char::is_whitespace));
        // A line whose words all appear in a longer line adds nothing new.
        if !is_release {
            is_release = line_words.iter().enumerate().any(|(j, other)| {
                j != idx && other.len() > words.len() && words.iter().all(|w| other.contains(w))
            });
        }
        release.push(is_release);
    }

    let mut known: Vec<&'static str> = stream_line_tags(name, &name_words)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    known.extend(
        stream_line_tags(provider, &provider_words)
            .into_iter()
            .map(|(key, _)| key),
    );
    let mut tags: Vec<(&'static str, &'static str)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if release[idx] {
            for tag in stream_line_tags(line, &line_words[idx]) {
                if !known.contains(&tag.0) && !tags.iter().any(|t| t.0 == tag.0) {
                    tags.push(tag);
                }
            }
            continue;
        }
        let note = truncate_chars(&line.split_whitespace().collect::<Vec<_>>().join(" "), 96);
        if !notes.iter().any(|n| n.eq_ignore_ascii_case(&note)) {
            notes.push(note);
        }
    }
    // Plain HDR is implied by HDR10 and DTS by DTS-HD.
    if tags.iter().any(|t| t.0 == "hdr10") {
        tags.retain(|t| t.0 != "hdr");
    }
    if tags.iter().any(|t| t.0 == "dtshd") {
        tags.retain(|t| t.0 != "dts");
    }
    tags.truncate(STREAM_TAGS_MAX);
    notes.truncate(STREAM_NOTES_MAX);
    let mut parts: Vec<String> = Vec::new();
    if !tags.is_empty() {
        parts.push(
            tags.iter()
                .map(|t| t.1)
                .collect::<Vec<_>>()
                .join(" · "),
        );
    }
    if !notes.is_empty() {
        parts.push(notes.join(" · "));
    }
    parts.join(" · ")
}

/// Groups meta `videos` into seasons with sorted, de-duplicated episodes.
/// Used by the detail page and by the next-episode lookup.
fn parse_episode_groups(id: &str, videos: &[Value]) -> Vec<SeasonGroup> {
    let mut eps_by_season: BTreeMap<i32, Vec<EpisodeData>> = BTreeMap::new();
    for v in videos {
        let season = v
            .get("season")
            .or_else(|| v.get("season_number"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0) as i32;
        let episode = v
            .get("episode")
            .or_else(|| v.get("number"))
            .or_else(|| v.get("episode_number"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0) as i32;
        let vid = vstr(v, &["id"]).unwrap_or_default();
        let entry = EpisodeData {
            id: if vid.is_empty() {
                format!("{}:{}:{}", id, season, episode)
            } else {
                vid
            },
            season,
            episode,
            title: vstr(v, &["title", "name"]).unwrap_or_default(),
            overview: vstr(v, &["overview", "description"]).unwrap_or_default(),
            thumb: url_opt(&vstr(v, &["thumbnail"])),
            released: vstr(v, &["released", "air_date"]),
        };
        let list = eps_by_season.entry(season).or_default();
        if let Some(existing) = list.iter_mut().find(|e| e.episode == entry.episode) {
            *existing = entry;
        } else {
            list.push(entry);
        }
    }
    for list in eps_by_season.values_mut() {
        list.sort_by_key(|e| e.episode);
    }
    eps_by_season
        .into_iter()
        .map(|(number, episodes)| SeasonGroup { number, episodes })
        .filter(|s| !s.episodes.is_empty())
        .collect()
}

/// Seasons shown on the detail page. Season 0 ("Ekstra"/"Specials") is left
/// out unless the user has turned on "Vis Ekstra-sæson" in Settings.
fn detail_visible_seasons(seasons: Vec<SeasonGroup>, show_specials: bool) -> Vec<SeasonGroup> {
    seasons
        .into_iter()
        .filter(|s| show_specials || s.number != 0)
        .collect()
}

/// Index of the season to select on the detail page: the season with number
/// `wanted` when it is shown, otherwise the first shown season (0 when the
/// list is empty).
fn detail_season_index(seasons: &[SeasonGroup], wanted: Option<i32>) -> i32 {
    wanted
        .and_then(|n| seasons.iter().position(|s| s.number == n))
        .unwrap_or(0) as i32
}

/// All episodes of all seasons, sorted like the official player's
/// `computeNextEpisode`: by season number, then episode number.
fn flatten_episodes(seasons: &[SeasonGroup]) -> Vec<EpisodeData> {
    let mut all: Vec<EpisodeData> = seasons
        .iter()
        .flat_map(|s| s.episodes.iter().cloned())
        .collect();
    all.sort_by_key(|e| (e.season, e.episode));
    all
}

/// The episode right after `(season, episode)` in the flattened list.
fn next_episode_after(
    all: &[EpisodeData],
    season: i32,
    episode: i32,
) -> Option<EpisodeData> {
    let idx = all
        .iter()
        .position(|e| e.season == season && e.episode == episode)?;
    all.get(idx + 1).cloned()
}

/// Turns one addon's stream group into list choices (shared by the streams
/// page and the next-episode source search).
fn stream_choices(group: &StreamGroupDto) -> Vec<StreamChoice> {
    let mut out = Vec::with_capacity(group.streams.len());
    for s in &group.streams {
        let url = match (&s.url, &s.info_hash) {
            (Some(u), _) if !u.trim().is_empty() => u.trim().to_string(),
            (_, Some(h)) if !h.trim().is_empty() => {
                format!("magnet:?xt=urn:btih:{}", h.trim())
            }
            _ => String::new(),
        };
        // A magnet link is not a file the player can open; a stream with only
        // an info hash stays visible but cannot be played.
        let playable = !url.is_empty() && !url.starts_with("magnet:");
        let name = s
            .name
            .clone()
            .or_else(|| s.title.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Stream".to_string());
        let mut detail_parts: Vec<String> = Vec::new();
        if let Some(t) = s
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != name)
        {
            detail_parts.push(t.to_string());
        }
        if let Some(d) = s
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            detail_parts.push(d.to_string());
        }
        let (detail, meta) = split_stream_detail(&detail_parts);
        let mut qtext = name.clone();
        for extra in [&s.title, &s.description].into_iter().flatten() {
            qtext.push(' ');
            qtext.push_str(extra);
        }
        let quality = stream_quality(&qtext);
        let hints = s.behavior_hints.as_ref();
        let headers: Option<HashMap<String, String>> = hints
            .and_then(|h| h.get("proxyHeaders"))
            .and_then(|p| p.get("request"))
            .and_then(|r| r.as_object())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        v.as_str().map(|sv| (k.clone(), sv.to_string()))
                    })
                    .collect::<HashMap<_, _>>()
            })
            .filter(|m| !m.is_empty());
        let binge_group = hints
            .and_then(|h| h.get("bingeGroup"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(str::to_string);
        let sub_hash = hints
            .and_then(|h| h.get("videoHash"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_string);
        let sub_size = hints.and_then(|h| h.get("videoSize")).and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        });
        let sub_filename = hints
            .and_then(|h| h.get("filename"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(str::to_string);
        let addon_id = if group.addon_id.trim().is_empty() {
            group.addon_name.clone()
        } else {
            group.addon_id.clone()
        };
        out.push(StreamChoice {
            addon_id,
            addon_order: group.order,
            provider: group.addon_name.clone(),
            name,
            detail,
            meta,
            quality,
            playable,
            url,
            headers,
            binge_group,
            sub_hash,
            sub_size,
            sub_filename,
        });
    }
    out
}

/// Order of a quality bucket in `STREAM_QUALITIES`; unknown buckets sort last.
fn stream_quality_rank(quality: &str) -> usize {
    STREAM_QUALITIES
        .into_iter()
        .position(|q| q == quality)
        .unwrap_or(STREAM_QUALITIES.len() - 1)
}

/// Info hash from a magnet link (`xt=urn:btih:...`).
fn magnet_info_hash(url: &str) -> Option<&str> {
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("magnet:") {
        return None;
    }
    let start = lower.find("btih:")? + "btih:".len();
    let rest = &url[start..];
    let hash = rest.split('&').next().unwrap_or(rest).trim();
    (!hash.is_empty()).then_some(hash)
}

/// Identity of a stream for duplicate removal: the torrent info hash for
/// magnets, else the link, else provider and name for unplayable entries.
fn stream_dedup_key(c: &StreamChoice) -> String {
    let url = c.url.trim();
    if url.is_empty() {
        return format!(
            "name:{}|{}",
            c.provider.trim().to_lowercase(),
            c.name.trim().to_lowercase()
        );
    }
    if let Some(hash) = magnet_info_hash(url) {
        return format!("btih:{}", hash.to_lowercase());
    }
    format!("url:{}", url.to_ascii_lowercase())
}

/// Size in GB from the first "<number> GB/MB" text on the stream; 0 when no
/// size is shown.
fn stream_size_gb(text: &str) -> f64 {
    let words: Vec<String> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    for pair in words.windows(2) {
        let factor = match pair[1].as_str() {
            "gb" | "gib" => 1.0,
            "mb" | "mib" => 1.0 / 1024.0,
            _ => continue,
        };
        if let Ok(value) = pair[0].parse::<f64>()
            && value > 0.0
            && value < 1000.0
        {
            return value * factor;
        }
    }
    0.0
}

/// Ranking score inside one quality bucket (higher is better): a stream from
/// the release group now playing, then cached/debrid, Danish or dual audio, a
/// direct link and a larger file.
fn stream_score(c: &StreamChoice, prefer_binge: Option<&str>) -> i32 {
    let mut score = 0;
    if let Some(group) = prefer_binge.map(str::trim).filter(|g| !g.is_empty())
        && c.binge_group.as_deref().map(str::trim) == Some(group)
    {
        score += 1000;
    }
    let text = format!("{} {} {}", c.name, c.detail, c.meta).to_ascii_lowercase();
    if ["cached", "instant", "debrid", "realdebrid", "alldebrid", "premiumize", "torbox"]
        .iter()
        .any(|w| text.contains(w))
    {
        score += 300;
    }
    // Whole words only, so "individual" does not count as "dual" audio.
    if text
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "dansk" | "danish" | "dual" | "dubleret"))
    {
        score += 200;
    }
    let url = c.url.trim().to_ascii_lowercase();
    if !url.is_empty() && !url.starts_with("magnet:") {
        score += 100;
    }
    let size = stream_size_gb(&text);
    score += ((size * 10.0).round() as i32).clamp(0, 100);
    score
}

/// Sorts streams best first: quality bucket, then score, then the addon's own
/// order. Equal streams keep the order they arrived in.
fn sort_stream_choices(streams: &mut [StreamChoice], prefer_binge: Option<&str>) {
    streams.sort_by(|a, b| {
        stream_quality_rank(a.quality)
            .cmp(&stream_quality_rank(b.quality))
            .then_with(|| stream_score(b, prefer_binge).cmp(&stream_score(a, prefer_binge)))
            .then_with(|| a.addon_order.cmp(&b.addon_order))
    });
}

/// Adds streams that are not in the list yet (same info hash or link), then
/// sorts the list best first.
fn extend_stream_choices(
    list: &mut Vec<StreamChoice>,
    incoming: Vec<StreamChoice>,
    prefer_binge: Option<&str>,
) {
    let mut seen: HashSet<String> = list.iter().map(stream_dedup_key).collect();
    for c in incoming {
        if seen.insert(stream_dedup_key(&c)) {
            list.push(c);
        }
    }
    sort_stream_choices(list, prefer_binge);
}

/// Provider key for a source row (the addon id, falling back to its name).
fn source_provider_key(choice: &StreamChoice) -> &str {
    let id = choice.addon_id.trim();
    if id.is_empty() {
        choice.provider.trim()
    } else {
        id
    }
}

/// Distinct provider filters in list order: `(key, display name)`.
fn source_provider_options(streams: &[StreamChoice]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for s in streams {
        let key = source_provider_key(s);
        if key.is_empty() || out.iter().any(|(k, _)| k == key) {
            continue;
        }
        let name = s.provider.trim();
        out.push((
            key.to_string(),
            if name.is_empty() {
                key.to_string()
            } else {
                name.to_string()
            },
        ));
    }
    out
}

/// Index of the source now playing. Exact URL first; addons may issue a new
/// URL per request, so a unique provider + name + description match is the
/// fallback (mirrors the official player's current-source lookup). Both the
/// detail and the meta lines count as description, so sources that differ
/// only in size or language stay distinct even when `detail` is empty.
fn current_source_index(
    streams: &[StreamChoice],
    active: Option<&StreamChoice>,
) -> Option<usize> {
    let active = active?;
    let active_url = active.url.trim();
    if !active_url.is_empty()
        && let Some(i) = streams
            .iter()
            .position(|s| s.url.trim() == active_url)
    {
        return Some(i);
    }
    let active_name = active.name.trim();
    if active_name.is_empty() {
        return None;
    }
    let mut matches = streams.iter().enumerate().filter_map(|(i, s)| {
        let same_addon = active.addon_id.trim().is_empty()
            || s.addon_id.trim().is_empty()
            || s.addon_id == active.addon_id;
        let same_provider = active.provider.trim().is_empty()
            || s.provider
                .trim()
                .eq_ignore_ascii_case(active.provider.trim());
        (same_addon
            && same_provider
            && s.name.trim().eq_ignore_ascii_case(active_name)
            && s.detail.trim() == active.detail.trim()
            && s.meta.trim() == active.meta.trim())
            .then_some(i)
    });
    let first = matches.next()?;
    if matches.next().is_none() {
        Some(first)
    } else {
        None
    }
}

/// Collapses a multi-line stream description into one line for the compact
/// Sources row (the full text stays on the stream page).
fn source_row_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Context line at the top of the Sources menu: "S1 E2 • title" for an
/// episode, otherwise the title (same content as the official panel).
fn source_context_label(target: &PlayTarget) -> String {
    let code = match (target.season, target.episode) {
        (Some(s), Some(e)) => format!("S{s}E{e}"),
        _ => String::new(),
    };
    let ep_title = target.episode_title.trim();
    match (code.is_empty(), ep_title.is_empty()) {
        (false, false) => format!("{code} • {ep_title}"),
        (false, true) => code,
        _ => target.title.clone(),
    }
}

/// Start position for playback. An explicit "start from the beginning"
/// target (<= 1 s) wins over a saved resume point; a forced start is used
/// when switching source so the current position is kept.
fn resolved_play_start(
    target_start: Option<f64>,
    resume: Option<f64>,
    forced: Option<f64>,
) -> Option<f64> {
    let start = match forced {
        Some(v) => Some(v),
        None => match target_start {
            Some(v) if v <= 1.0 => None,
            _ => resume,
        },
    };
    start.filter(|v| *v > 1.0)
}

/// Position to apply from an mpv state payload. Until the new file has its
/// first frame, `time-pos` is missing or still a pre-seek value. While
/// `loading` is on the position must not move backward, or the bar would
/// drop to 0:00 while a source loads and a new source switch would restart
/// the episode from the beginning.
fn next_play_position(current: f64, reported: f64, loading: bool) -> f64 {
    let reported = reported.max(0.0);
    if loading {
        current.max(reported)
    } else {
        reported
    }
}

/// Official `hasEpisodeAired`: a missing or unreadable date counts as aired;
/// otherwise YYYY-MM-DD must not be after today (local date).
fn has_episode_aired(released: Option<&str>) -> bool {
    let Some(raw) = released.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let Some(head) = raw.get(..10) else {
        return true;
    };
    let mut parts = head.split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next())
    else {
        return true;
    };
    let (Ok(y), Ok(m), Ok(d)) =
        (y.parse::<i32>(), m.parse::<i32>(), d.parse::<i32>())
    else {
        return true;
    };
    let Some(today) = win::local_date() else {
        return true;
    };
    (y, m, d) <= today
}

/// Logical height of the player bar at `bar-k` 1.0 (must match `bar-h` in
/// `app.slint`: 14 px seek band + 40 px single controls row + 6 px bottom
/// padding = 60 px).
const PLAYER_BAR_H: f32 = 60.0;

/// Transparency percentages the Settings chips offer (0 = solid, 80 = faint).
const CONTROLS_TRANSPARENCY_PRESETS: [u32; 9] = [0, 10, 20, 30, 40, 50, 60, 70, 80];

/// Mouse auto-hide times in seconds the Settings chips offer (0 = off).
const HIDE_MOUSE_SECS_PRESETS: [u32; 7] = [0, 1, 2, 3, 4, 5, 10];

/// Control bar sizes in percent of the standard bar that the Settings chips
/// offer (80 = compact, 100 = standard, 120 = large).
const BAR_SCALE_PRESETS: [u32; 3] = [80, 100, 120];

/// Transparency percent for the player control bar from settings, snapped to
/// the chips Settings offers.
fn controls_transparency_value(raw: u32) -> u32 {
    crate::video_options::snap_to_preset(raw, &CONTROLS_TRANSPARENCY_PRESETS)
}

/// Control bar size in percent from settings, snapped to the chips Settings
/// offers.
fn bar_scale_value(raw: u32) -> u32 {
    crate::video_options::snap_to_preset(raw, &BAR_SCALE_PRESETS)
}

/// Mouse auto-hide seconds from settings, snapped to the chips Settings offers.
fn hide_mouse_secs_value(raw: u32) -> u32 {
    crate::video_options::snap_to_preset(raw, &HIDE_MOUSE_SECS_PRESETS)
}

/// Responsive bar scale: `(k, pad, compact)` from the logical client width.
/// The single-row bar switches to round icon-only menu buttons below 1160 px
/// so the title keeps room next to the fixed controls.
fn bar_tier(log_cw: f32) -> (f32, f32, bool) {
    if log_cw >= 1440.0 {
        (1.12, 28.0, false)
    } else if log_cw >= 1160.0 {
        (1.0, 24.0, false)
    } else if log_cw >= 900.0 {
        (0.92, 20.0, true)
    } else {
        (0.86, 14.0, true)
    }
}

/// Bar tier with the user's control bar size applied. The bar is scaled as a
/// whole, including the compact breakpoints: the width is divided by the
/// chosen scale first, so a large bar switches to icon-only buttons at the
/// same point where a standard bar would on a narrower window, and never
/// overflows the row.
fn bar_tier_for(log_cw: f32, scale_pct: u32) -> (f32, f32, bool) {
    let factor = scale_pct.max(1) as f32 / 100.0;
    let (k, pad, compact) = bar_tier(log_cw / factor);
    (k * factor, pad * factor, compact)
}

/// Width of the left-docked subtitle menu panel (logical pixels): wide
/// enough for the language and option rails and the Auto Sync controls,
/// scaled with the bar tier and capped at 52 % of the window width so the
/// right 48 % stays video (see `video_area` and `win::apply_bar_region`).
fn subtitle_panel_w(log_cw: f32, k: f32) -> f32 {
    (640.0 * k).min(log_cw.max(0.0) * 0.52)
}

/// Video surface rectangle `(x, y, w, h)` in physical client pixels. With no
/// subtitle panel it is the whole client area; with the panel (Subtitle menu
/// open) it is the area right of the panel and above the bottom controls, so
/// mpv scales the picture and its centred subtitles into the visible part
/// next to the menu instead of hiding them behind the panel. `tick_player`
/// moves the video host and mpv's child with `win::place_video`; `sync_player`
/// in `ui_native_win.rs` uses the same rule while the window is dragged or
/// resized.
fn video_area(cw: i32, ch: i32, panel_px: i32, strip_px: i32) -> (i32, i32, u32, u32) {
    if panel_px <= 0 || strip_px <= 0 || cw <= 16 || ch <= 16 {
        return (0, 0, cw.max(16) as u32, ch.max(16) as u32);
    }
    let pw = panel_px.min(cw - 16);
    let sh = strip_px.min(ch - 16);
    let w = (cw - pw).max(16);
    let h = (ch - sh).max(16);
    (cw - w, 0, w as u32, h as u32)
}

/// Only mouse movement over the visible player counts as player activity;
/// motion on another monitor or over the desktop must not show the bar.
fn player_cursor_activity(cursor_moved: bool, pointer_on_player: bool) -> bool {
    cursor_moved && pointer_on_player
}

/// Auto-hide rule for the player bar. The bar hides at once when the pointer
/// leaves the player after hovering it (`pointer_left_player`), or after 4 s
/// without activity (`idle_ms > 4000`), unless the pointer is over the bar,
/// a menu or the "Still watching?" prompt is open, something loads, or the
/// bar is dragged (seek bar, or a window resize drag). Resting over the
/// video and a paused video do not keep it up.
fn player_bar_should_hide(
    idle_ms: u64,
    cursor_over_bar: bool,
    pointer_left_player: bool,
    menu_open: bool,
    loading: bool,
    dragging: bool,
) -> bool {
    if menu_open || loading || dragging {
        return false;
    }
    pointer_left_player || (idle_ms > 4000 && !cursor_over_bar)
}

/// Auto-hide rule for the mouse pointer over the video. The pointer hides once
/// it has rested over the video for `hide_secs` seconds without activity
/// (0 = off), unless a menu or the "Still watching?" prompt is open, something
/// loads or the bar is dragged. The bar and the next-episode card are not the
/// video, so the pointer stays visible there.
fn mouse_should_hide(
    idle_ms: u64,
    hide_secs: u32,
    pointer_on_video: bool,
    menu_open: bool,
    loading: bool,
    dragging: bool,
) -> bool {
    if hide_secs == 0 || !pointer_on_video || menu_open || loading || dragging {
        return false;
    }
    idle_ms >= hide_secs as u64 * 1000
}

fn vstr(v: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = v.get(*key) {
            if let Some(s) = val.as_str() {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            } else if let Some(n) = val.as_i64() {
                return Some(n.to_string());
            } else if let Some(f) = val.as_f64() && f > 0.0 {
                return Some(format!("{}", f as i64));
            }
        }
    }
    None
}

fn tmdb_from_id(id: &str) -> Option<String> {
    id.strip_prefix("tmdb:")
        .map(|rest| rest.split(':').next().unwrap_or(rest).to_string())
        .filter(|s| !s.is_empty())
}

fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn image_cache_file(url: &str, max_w: u32, ext: &str) -> std::path::PathBuf {
    let dir = crate::bridge::state_ref().paths.cache_dir.join("img_cache");
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    dir.join(format!("{:016x}_{}.{}", fnv1a64(url), max_w, ext))
}

/// True when the fetched bytes look like an SVG document (addon logos often are).
fn is_svg_data(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(600)];
    let Ok(text) = std::str::from_utf8(head) else {
        return false;
    };
    let t = text.trim_start().to_ascii_lowercase();
    t.starts_with("<svg")
        || ((t.starts_with("<?xml") || t.starts_with("<!--") || t.starts_with("<!doctype svg"))
            && t.contains("<svg"))
}

/// Keeps the poster/backdrop disk cache bounded: above 4000 files or 200 MB the
/// oldest files are removed. The directory scan runs on every 40th new image only.
fn prune_image_cache() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static WRITES: AtomicU64 = AtomicU64::new(0);
    if !WRITES.fetch_add(1, Ordering::Relaxed).is_multiple_of(40) {
        return;
    }
    let dir = crate::bridge::state_ref().paths.cache_dir.join("img_cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() && meta.is_file() {
            files.push((
                meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                entry.path(),
                meta.len(),
            ));
        }
    }
    const MAX_FILES: usize = 4000;
    const MAX_BYTES: u64 = 200 * 1024 * 1024;
    let total: u64 = files.iter().map(|(_, _, len)| *len).sum();
    if files.len() <= MAX_FILES && total <= MAX_BYTES {
        return;
    }
    files.sort_by_key(|(t, _, _)| *t);
    let mut count = files.len();
    let mut bytes = total;
    for (_, path, len) in files {
        if count <= MAX_FILES && bytes <= MAX_BYTES {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            count = count.saturating_sub(1);
            bytes = bytes.saturating_sub(len);
        }
    }
}

fn decode_scaled_rgba(bytes: &[u8], max_w: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let max_h = max_w.saturating_mul(3);
    let scaled = if w > max_w || h > max_h {
        img.thumbnail(max_w, max_h)
    } else {
        img
    };
    let rgba = scaled.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((rgba.into_raw(), w, h))
}

async fn fetch_image(
    client: &reqwest::Client,
    url: &str,
    max_w: u32,
) -> Result<ImgPayload, String> {
    // Disk cache: scaled JPEG (or raw SVG) keyed by URL + width, so posters,
    // backdrops and addon logos are decoded once and then load from disk on
    // later runs.
    let svg_file = image_cache_file(url, max_w, "svg");
    if let Ok(bytes) = tokio::fs::read(&svg_file).await
        && is_svg_data(&bytes)
    {
        return Ok(ImgPayload::Svg(bytes));
    }
    let cache_file = image_cache_file(url, max_w, "jpg");
    if let Ok(bytes) = tokio::fs::read(&cache_file).await {
        let max = max_w;
        if let Ok(Ok(decoded)) =
            tokio::task::spawn_blocking(move || decode_scaled_rgba(&bytes, max)).await
        {
            return Ok(ImgPayload::Rgba(decoded.0, decoded.1, decoded.2));
        }
    }
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        if is_svg_data(&bytes) {
            let _ = std::fs::write(&svg_file, &bytes);
            prune_image_cache();
            return Ok(ImgPayload::Svg(bytes.to_vec()));
        }
        let decoded = decode_scaled_rgba(&bytes, max_w)?;
        if let Some(img) = image::RgbaImage::from_raw(decoded.1, decoded.2, decoded.0.clone()) {
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
            let mut buf = Vec::new();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 82);
            if enc.encode_image(&rgb).is_ok() {
                let _ = std::fs::write(&cache_file, &buf);
                prune_image_cache();
            }
        }
        Ok(ImgPayload::Rgba(decoded.0, decoded.1, decoded.2))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------------------
// Labels (Danish / English)
// ---------------------------------------------------------------------------

/// Pushes theme colours to the Slint `Theme` global (main window and the
/// player bar share the app instance; the bar keeps its own fixed colours).
fn apply_theme_global(app: &AppWindow, theme: &str, amoled: bool) {
    let p = crate::theme_palette(theme, amoled);
    let g = app.global::<Theme>();
    g.set_bg(slint::Color::from_rgb_u8(p.bg.0, p.bg.1, p.bg.2));
    g.set_sidebar(slint::Color::from_rgb_u8(
        p.sidebar.0, p.sidebar.1, p.sidebar.2,
    ));
    g.set_surface(slint::Color::from_rgb_u8(
        p.surface.0, p.surface.1, p.surface.2,
    ));
    g.set_surface_alt(slint::Color::from_rgb_u8(
        p.surface_alt.0,
        p.surface_alt.1,
        p.surface_alt.2,
    ));
    g.set_accent(slint::Color::from_rgb_u8(
        p.accent.0, p.accent.1, p.accent.2,
    ));
}

fn apply_labels(app: &AppWindow, en: bool) {
    let l = app.global::<L>();
    let t = |da: &str, en_txt: &str| -> SharedString {
        SharedString::from(if en { en_txt } else { da }.to_string())
    };
    l.set_sign_in_title(t("Log ind", "Sign in"));
    l.set_sign_in_sub(t(
        "Log ind med din Nuvio-konto, eller fortsæt som gæst.",
        "Sign in with your Nuvio account, or continue as a guest.",
    ));
    l.set_email_placeholder(t("E-mail", "Email"));
    l.set_password_placeholder(t("Adgangskode", "Password"));
    l.set_btn_sign_in(t("Log ind", "Sign in"));
    l.set_btn_sign_up(t("Opret konto", "Sign up"));
    l.set_btn_guest(t("Fortsæt som gæst", "Continue as guest"));
    l.set_server_label(t("Server", "Server"));
    l.set_server_placeholder(t(
        "https://... (tom = officiel server)",
        "https://... (empty = official server)",
    ));
    l.set_btn_save_server(t("Gem", "Save"));
    l.set_btn_reset_server(t("Nulstil", "Reset"));
    l.set_lang_switch(t("English", "Dansk"));
    l.set_nav_home(t("Hjem", "Home"));
    l.set_nav_continue(t("Fortsæt", "Continue"));
    l.set_nav_calendar(t("Kalender", "Calendar"));
    l.set_nav_search(t("Søg", "Search"));
    l.set_nav_library(t("Bibliotek", "Library"));
    l.set_nav_settings(t("Indstillinger", "Settings"));
    l.set_sign_out(t("Log ud", "Sign out"));
    l.set_sign_out_confirm(t(
        "Er du sikker på, at du vil logge ud?",
        "Are you sure you want to sign out?",
    ));
    l.set_signing_out(t("Logger ud…", "Signing out…"));
    l.set_switch_profile(t("Skift profil", "Switch profile"));
    l.set_account_settings(t("Kontoindstillinger", "Account settings"));
    l.set_profile_active(t("Aktiv", "Active"));
    l.set_profile_refresh(t("Opdater profiler", "Refresh profiles"));
    l.set_profile_refreshing(t("Henter profiler…", "Loading profiles…"));
    l.set_settings_profile(t("Profil", "Profile"));
    l.set_home_title(t("Hjem", "Home"));
    l.set_refresh(t("Opdater", "Refresh"));
    l.set_home_continue(t("Fortsæt", "Continue watching"));
    l.set_continue_empty(t(
        "Du er ikke i gang med noget endnu.",
        "You are not watching anything right now.",
    ));
    l.set_calendar_today(t("I dag", "Today"));
    l.set_calendar_day_empty(t("Ingen afsnit denne dag.", "No episodes on this day."));
    l.set_home_loading(t("Indlæser…", "Loading…"));
    l.set_home_empty_title(t("Intet indhold endnu", "No content yet"));
    l.set_home_empty_body(t(
        "Tilføj en addon for at få kataloger.",
        "Add an addon to get catalogs.",
    ));
    l.set_open_addons(t("Åbn addons", "Open addons"));
    l.set_search_placeholder(t(
        "Søg efter film og serier…",
        "Search for movies and series…",
    ));
    l.set_btn_search(t("Søg", "Search"));
    l.set_search_recent(t("Seneste søgninger", "Recent searches"));
    l.set_search_clear(t("Ryd", "Clear"));
    l.set_library_empty(t("Dit bibliotek er tomt.", "Your library is empty."));
    l.set_library_search_placeholder(t("Søg i bibliotek…", "Search library…"));
    l.set_library_no_results(t(
        "Ingen titler matcher søgningen.",
        "No titles match the search.",
    ));
    l.set_library_sort_default(t("Standard", "Default"));
    l.set_library_sort_title(t("A-Å", "A-Z"));
    l.set_library_sort_year(t("År", "Year"));
    l.set_library_sort_rating(t("Rating", "Rating"));
    l.set_back(t("Tilbage", "Back"));
    l.set_loading(t("Indlæser…", "Loading…"));
    l.set_cancel(t("Annuller", "Cancel"));
    l.set_episodes(t("Afsnit", "Episodes"));
    l.set_no_episodes(t("Ingen afsnit fundet.", "No episodes found."));
    l.set_detail_tab_overview(t("Overblik", "Overview"));
    l.set_detail_cast(t("Medvirkende", "Cast"));
    l.set_detail_trailers(t("Trailere", "Trailers"));
    l.set_ctx_mark_watched(t("Markér som set", "Mark as watched"));
    l.set_ctx_mark_unwatched(t("Markér som uset", "Mark as unwatched"));
    l.set_ctx_add_library(t("Tilføj til bibliotek", "Add to library"));
    l.set_ctx_remove_library(t("Fjern fra bibliotek", "Remove from library"));
    l.set_ctx_cw_remove(t("Fjern fra Fortsæt", "Remove from Continue"));
    l.set_streams_loading(t("Søger efter streams…", "Searching for streams…"));
    l.set_streams_none(t("Ingen streams fundet.", "No streams found."));
    l.set_streams_not_playable(t("Kan ikke afspilles", "Not playable"));
    l.set_settings_language(t("Sprog", "Language"));
    l.set_settings_descriptions(t("Beskrivelser", "Descriptions"));
    l.set_descriptions_note(t(
        "Dansk bruger først den danske beskrivelse fra dansk Wikipedia, når der findes en artikel. Ellers bliver den engelske beskrivelse oversat automatisk til dansk. Det gælder også afsnitsbeskrivelser, når en sæson vises.",
        "Danish first uses the Danish description from Danish Wikipedia when an article exists. Otherwise the English description is translated to Danish automatically. This also applies to episode descriptions when a season is shown.",
    ));
    l.set_settings_gpu(t("GPU til video", "Video GPU"));
    l.set_gpu_auto(t("Automatisk", "Automatic"));
    l.set_settings_buffer(t("Buffer", "Buffer"));
    l.set_buffer_size(t("Størrelse", "Size"));
    l.set_buffer_readahead(t("Forudlæsning", "Read-ahead"));
    l.set_buffer_live(t("Live TV-buffer", "Live TV buffer"));
    l.set_buffer_live_off(t("Fra", "Off"));
    l.set_buffer_live_note(t(
        "Kun for Live TV: hvor mange sekunder afspilningen starter bagud i forhold til live, så udsving i netværket ikke giver hak. Værdien er samtidig forudlæsningen for live-kanalen. «Fra» spiller ved live-kanten med den almindelige forudlæsning. Gælder den indbyggede afspiller og næste kanal.",
        "Live TV only: how many seconds playback starts behind live so network jitter does not cause stutter. The value is also the read-ahead for the live channel. \"Off\" plays at the live edge with the normal read-ahead. Applies to the built-in player and the next channel.",
    ));
    l.set_buffer_note(t(
        "Hvor meget video afspilleren henter på forhånd. En større buffer giver mere ro på ustabilt netværk, men bruger mere hukommelse. Til 4K med høj datatakt (remux) anbefales 384 MB eller 768 MB. Gælder næste afspilning.",
        "How much video the player fetches ahead. A larger buffer is steadier on unstable networks but uses more memory. For high-bitrate 4K (remux), 384 MB or 768 MB is recommended. Applies to the next playback.",
    ));
    l.set_settings_tray(t("Systembakke", "System tray"));
    l.set_settings_tray_note(t(
        "Hold appen kørende i systembakken ved proceslinjen.",
        "Keep the app running in the system tray by the taskbar.",
    ));
    l.set_tray_icon_label(t("Ikon i systembakken", "Tray icon"));
    l.set_tray_icon_note(t(
        "Minimér lægger appen i systembakken i stedet for på proceslinjen.",
        "Minimize hides the app in the system tray instead of the taskbar.",
    ));
    l.set_tray_close_label(t("Luk til systembakken", "Close to tray"));
    l.set_tray_close_note(t(
        "Luk skjuler vinduet, så appen kører videre. Højreklik på ikonet for at åbne eller afslutte.",
        "Close hides the window and keeps the app running. Right-click the icon to open or exit.",
    ));
    l.set_settings_server(t("Server", "Server"));
    l.set_settings_server_note(t(
        "Skift server og log ind igen. Nulstil bruger den officielle server.",
        "Change server and sign in again. Reset uses the official server.",
    ));
    l.set_settings_services(t("Tjenester", "Services"));
    l.set_settings_services_note(t(
        "Hent ekstra data fra TMDB (cast, trailere og lignende titler) og MDBList (eksterne vurderinger). Indtast dine egne API-nøgler; de gemmes kun lokalt. Tøm et felt og tryk Gem for at slå det fra.",
        "Fetch extra data from TMDB (cast, trailers and similar titles) and MDBList (external ratings). Enter your own API keys; they are stored locally only. Clear a field and press Save to turn it off.",
    ));
    l.set_services_tmdb_key_label(t("TMDB API-nøgle (v3)", "TMDB API key (v3)"));
    l.set_services_tmdb_key_placeholder(t("TMDB v3 API-nøgle", "TMDB v3 API key"));
    l.set_services_mdblist_key_label(t("MDBList API-nøgle", "MDBList API key"));
    l.set_services_mdblist_key_placeholder(t("MDBList API-nøgle", "MDBList API key"));
    l.set_settings_playback(t("Afspilning", "Playback"));
    l.set_playback_note(t(
        "Vælg sprog til lyd og undertekster. De gemmes straks og gælder næste afspilning.",
        "Choose languages for audio and subtitles. They save at once and apply to the next playback.",
    ));
    l.set_pref_audio_label(t("Lydsprog (første valg)", "Audio language (first choice)"));
    l.set_pref_sub_label(t("Undertekstsprog (første valg)", "Subtitle language (first choice)"));
    l.set_pref_audio_2_label(t("Lydsprog (andet valg)", "Audio language (second choice)"));
    l.set_pref_sub_2_label(t("Undertekstsprog (andet valg)", "Subtitle language (second choice)"));
    l.set_pref_auto_label(t("Automatisk", "Automatic"));
    l.set_pref_none_label(t("Ingen", "None"));
    l.set_pref_lang_search_placeholder(t("Søg sprog…", "Search languages…"));
    l.set_pref_lang_no_results(t("Ingen sprog fundet", "No languages found"));
    l.set_pref_lang_search_hint(t(
        "Skriv for at søge blandt alle sprog",
        "Type to search all languages",
    ));
    l.set_pref_lang_show_all(t("Vis alle sprog", "Show all languages"));
    l.set_sub_style_label(t("Undertekststil", "Subtitle style"));
    l.set_sub_style_note(t(
        "Størrelse, farver, placering og skrifttype på undertekster i den indbyggede afspiller. Ændringer gemmes og slår igennem med det samme.",
        "Size, colors, position and font of subtitles in the built-in player. Changes are saved and apply immediately.",
    ));
    l.set_sub_size_label(t("Tekststørrelse", "Text size"));
    l.set_sub_bold_label(t("Fed tekst", "Bold text"));
    l.set_sub_outline_label(t("Kant om teksten", "Text outline"));
    l.set_sub_shadow_label(t("Skygge", "Shadow"));
    l.set_sub_bg_label(t("Baggrundsboks", "Background box"));
    l.set_sub_color_label(t("Tekstfarve", "Text color"));
    l.set_sub_outline_color_label(t("Kantfarve", "Outline color"));
    l.set_sub_pos_label(t("Lodret placering", "Vertical position"));
    l.set_sub_font_label(t("Skrifttype", "Font"));
    l.set_sub_pos_low(t("Lav", "Low"));
    l.set_sub_pos_mid(t("Mellem", "Middle"));
    l.set_sub_pos_high(t("Høj", "High"));
    l.set_sub_color_white(t("Hvid", "White"));
    l.set_sub_color_yellow(t("Gul", "Yellow"));
    l.set_sub_color_green(t("Grøn", "Green"));
    l.set_sub_color_cyan(t("Lyseblå", "Light blue"));
    l.set_sub_color_black(t("Sort", "Black"));
    l.set_sub_font_default(t("Standard", "Default"));
    l.set_sub_font_segoe(t("Segoe UI", "Segoe UI"));
    l.set_sub_font_arial(t("Arial", "Arial"));
    l.set_sub_font_verdana(t("Verdana", "Verdana"));
    l.set_settings_appearance(t("Udseende og sprog", "Appearance & language"));
    // Settings sub-pages: card titles and rail labels.
    l.set_settings_theme_title(t("Tema", "Theme"));
    l.set_settings_lang_tracks(t("Sprog og spor", "Languages & tracks"));
    l.set_settings_player(t("Afspiller", "Player"));
    l.set_settings_sub_options(t("Undertekstvalg", "Subtitle options"));
    l.set_settings_next_card(t("Næste afsnit", "Next episode"));
    l.set_settings_skip_card(t("Spring over", "Skip"));
    l.set_settings_detail_card(t("Afsnit på detaljesiden", "Episodes on the detail page"));
    l.set_show_specials_label(t("Vis »Ekstra«-sæson", "Show the “Specials” season"));
    l.set_show_specials_note(t(
        "Vis specials og bonusafsnit som sæsonen »Ekstra« under Afsnit på en series side.",
        "Show specials and bonus episodes as the “Specials” season under Episodes on a series page.",
    ));
    l.set_settings_api_keys(t("TMDB og MDBList", "TMDB and MDBList"));
    l.set_settings_sec_subtitles(t("Undertekster", "Subtitles"));
    l.set_settings_sec_episodes(t("Afsnit og spring", "Episodes & skip"));
    l.set_settings_sec_home(t("Hjem og kalender", "Home & calendar"));
    l.set_settings_sec_system(t("System", "System"));
    l.set_settings_theme_note(t(
        "Tema til baggrund og accentfarve. AMOLED gør baggrunden helt sort.",
        "Theme for background and accent color. AMOLED makes the background pure black.",
    ));
    l.set_theme_gold(t("Gold", "Gold"));
    l.set_theme_jade(t("Jade", "Jade"));
    l.set_theme_arcticblue(t("ArcticBlue", "ArcticBlue"));
    l.set_amoled_label(t("AMOLED-sort", "AMOLED black"));
    l.set_amoled_note(t(
        "Helt sort baggrund til OLED-skærme.",
        "Pure black background for OLED screens.",
    ));
    l.set_settings_video(t("Video", "Video"));
    l.set_video_hwdec_label(t("Hardwaredekoding", "Hardware decoding"));
    l.set_video_hwdec_auto(t("Automatisk", "Automatic"));
    l.set_video_hwdec_safe(t("Sikker", "Safe"));
    l.set_video_hwdec_off(t("Fra", "Off"));
    l.set_video_hwdec_note(t(
        "Automatisk vælger den bedste metode. Sikker bruger kun kendte, sikre metoder. Fra afspiller alt i software.",
        "Automatic picks the best method. Safe uses only known, safe methods. Off plays everything in software.",
    ));
    l.set_video_output_label(t("Videoudgang", "Video output"));
    l.set_video_output_gpu_next(t("gpu-next", "gpu-next"));
    l.set_video_output_gpu(t("gpu", "gpu"));
    l.set_video_output_note(t(
        "gpu-next er nyere og giver bedst HDR og farver. gpu er ældre og virker på flere grafikkort. Automatisk prøver gpu-next først og bruger gpu som reserve.",
        "gpu-next is newer and gives the best HDR and colors. gpu is older and works on more graphics cards. Automatic tries gpu-next first and falls back to gpu.",
    ));
    l.set_video_downmix_label(t("Nedmix til stereo", "Downmix to stereo"));
    l.set_video_downmix_note(t(
        "Mixer alle lydspor ned til to kanaler (stereo). Gælder næste afspilning.",
        "Mixes all audio tracks down to two channels (stereo). Applies to the next playback.",
    ));
    l.set_video_note(t(
        "Gælder næste afspilning.",
        "Applies to the next playback.",
    ));
    l.set_gpu_note(t(
        "Gælder næste afspilning.",
        "Applies to the next playback.",
    ));
    l.set_sub_options_note(t(
        "Gælder næste afspilning.",
        "Applies to the next playback.",
    ));
    l.set_skip_playback_note(t(
        "Tænder også «Spring over»-knappen i afspilleren. Gælder intro, recap og outro.",
        "Also turns on the Skip button in the player. Covers intro, recap and outro.",
    ));
    l.set_video_hdr_label(t("HDR til skærmen", "HDR passthrough"));
    l.set_video_hdr_note(t(
        "Sender HDR-metadata til en HDR-skærm. Kræver understøttet videoudgang og skærm.",
        "Sends HDR metadata to an HDR display. Needs a supported video output and screen.",
    ));
    l.set_hold_speed_label(t("Hold for hastighed", "Hold to speed up"));
    l.set_hold_speed_note(t(
        "Hold museknappen nede på videoen for at afspille i 2x, mens du holder.",
        "Hold the mouse button on the video to play at 2x while you hold.",
    ));
    l.set_hide_mouse_label(t("Skjul musen over video", "Hide mouse over video"));
    l.set_hide_mouse_note(t(
        "Skjuler musen, når den hviler over videoen. Den vises igen, når du flytter musen.",
        "Hides the mouse when it rests over the video. It shows again when you move the mouse.",
    ));
    l.set_hide_mouse_off(t("Fra", "Off"));
    l.set_controls_transparency_label(t(
        "Gennemsigtighed på kontrolbaren",
        "Control bar transparency",
    ));
    l.set_controls_transparency_note(t(
        "Gør kontrolbaren over videoen mere eller mindre gennemsigtig. 0 % er helt solid, og 80 % er mest gennemsigtig.",
        "Makes the control bar over the video more or less see-through. 0% is fully solid and 80% is the most transparent.",
    ));
    l.set_bar_scale_label(t("Størrelse på kontrolbaren", "Control bar size"));
    l.set_bar_scale_note(t(
        "Vælg hvor stor kontrolbaren nederst i afspilleren er. Størrelsen følger med, når vinduet skifter størrelse. Ved Stor bliver menuknapperne runde ikoner, når pladsen bliver trang.",
        "Choose how big the control bar at the bottom of the player is. It still follows the window size. With Large, the menu buttons turn into round icons when space gets tight.",
    ));
    l.set_bar_scale_compact(t("Kompakt", "Compact"));
    l.set_bar_scale_normal(t("Standard", "Standard"));
    l.set_bar_scale_large(t("Stor", "Large"));
    l.set_mpv_path_label(t("Sti til mpv (valgfri)", "mpv path (optional)"));
    l.set_mpv_path_placeholder(t(
        "Tom = find mpv automatisk på PATH",
        "Empty = find mpv automatically on PATH",
    ));
    l.set_auto_subtitle_label(t("Vælg undertekst automatisk", "Auto-select subtitles"));
    l.set_auto_subtitle_note(t(
        "Vælg en undertekst ud fra det valgte sprog, når videoen starter. Sproget vælges under Afspilning → Sprog og spor.",
        "Choose a subtitle from the selected language when the video starts. Pick the language under Playback → Languages & tracks.",
    ));
    l.set_strip_sdh_label(t("Fjern SDH-markeringer", "Strip SDH markers"));
    l.set_strip_sdh_note(t(
        "Fjerner fx [lydeffekter] og (musik) fra undertekster.",
        "Removes e.g. [sound effects] and (music) from subtitles.",
    ));
    l.set_next_episode_label(t("Foreslå næste afsnit", "Suggest next episode"));
    l.set_next_episode_note(t(
        "Vis kort og knap til næste afsnit sidst i et afsnit.",
        "Show the next-episode card and button at the end of an episode.",
    ));
    l.set_auto_play_next_label(t(
        "Afspil næste afsnit automatisk",
        "Auto-play next episode",
    ));
    l.set_next_threshold_label(t("Start næste afsnit", "Start next episode"));
    l.set_threshold_p99(t("Ved 99 %", "At 99%"));
    l.set_threshold_min1(t("1 min før slut", "1 min before end"));
    l.set_threshold_min2(t("2 min før slut", "2 min before end"));
    l.set_threshold_min3(t("3 min før slut", "3 min before end"));
    l.set_still_watching_label(t("Ser du stadig?", "Still watching?"));
    l.set_still_watching_note(t(
        "Spørg efter flere automatisk afspillede afsnit og stop, hvis du ikke svarer.",
        "Ask after several auto-played episodes and stop if you do not answer.",
    ));
    l.set_still_watching_after(t("Efter antal afsnit", "After this many episodes"));
    l.set_skip_playback_label(t(
        "Spring intro og outro over",
        "Skip intro and outro",
    ));
    l.set_skip_auto_intro_label(t(
        "Spring intro over automatisk",
        "Auto-skip intro",
    ));
    l.set_skip_auto_recap_label(t(
        "Spring recap over automatisk",
        "Auto-skip recap",
    ));
    l.set_skip_auto_outro_label(t(
        "Spring outro over automatisk",
        "Auto-skip outro",
    ));
    l.set_remember_audio_delay_label(t("Husk lydforsinkelse", "Remember audio delay"));
    l.set_external_player_label(t("Brug ekstern mpv", "Use external mpv"));
    l.set_external_player_note(t(
        "Åbn streams i mpv på computeren i stedet for den indbyggede afspiller.",
        "Open streams in mpv on the computer instead of the built-in player.",
    ));
    l.set_night_mode_label(t("Nattilstand (lydniveau)", "Night mode (volume)"));
    l.set_night_mode_note(t(
        "Jævner forskelle i lydstyrke, så tale og effekter bliver mere lige. Gælder næste afspilning.",
        "Evens out volume differences so speech and effects sound more even. Applies to the next playback.",
    ));
    l.set_night_off(t("Fra", "Off"));
    l.set_night_low(t("Lav", "Low"));
    l.set_night_medium(t("Mellem", "Medium"));
    l.set_night_high(t("Høj", "High"));
    l.set_settings_account(t("Konto", "Account"));
    l.set_account_connected(t("Forbundet", "Connected"));
    l.set_account_not_connected(t("Ikke forbundet", "Not connected"));
    l.set_settings_about(t("Om", "About"));
    l.set_settings_addons(t("Addons", "Addons"));
    l.set_settings_addons_open(t("Administrer addons", "Manage addons"));
    l.set_settings_home(t("Hjem", "Home"));
    l.set_settings_home_note(t(
        "Vælg hvilke sektioner der skal vises på Hjem, og i hvilken rækkefølge. Slå en sektion fra for at skjule den.",
        "Choose which sections to show on Home, and in what order. Turn a section off to hide it.",
    ));
    l.set_settings_home_empty(t(
        "Ingen kataloger fundet. Tilføj eller slå en addon til.",
        "No catalogs found. Add or enable an addon.",
    ));
    l.set_settings_home_reset(t("Nulstil", "Reset"));
    l.set_settings_calendar(t("Kalender", "Calendar"));
    l.set_settings_calendar_note(t(
        "Vælg hvilke serier kalenderen skal vise. Ændringer slår igennem næste gang, du åbner Kalender.",
        "Choose which series the calendar shows. Changes apply next time you open Calendar.",
    ));
    l.set_calendar_include_watching_label(t("Igangværende serier", "In-progress series"));
    l.set_calendar_include_watching_note(t(
        "Serier, du er i gang med eller følger med i. Samme som Fortsæt.",
        "Series you are watching or following. Same as Continue.",
    ));
    l.set_calendar_include_library_label(t("Bibliotek", "Library"));
    l.set_calendar_include_library_note(t(
        "Vis også kommende afsnit for serier i dit bibliotek.",
        "Also show upcoming episodes for series in your library.",
    ));
    l.set_home_layout_on(t("Vist", "Shown"));
    l.set_home_layout_off(t("Skjult", "Hidden"));
    l.set_home_layout_limit(t("Vises ikke (maks. 18)", "Not shown (max 18)"));
    l.set_update_now(t("Opdater", "Update"));
    l.set_update_later(t("Senere", "Later"));
    l.set_update_check(t("Tjek for opdatering", "Check for updates"));
    l.set_addons_title(t("Addons", "Addons"));
    l.set_addons_placeholder(t("https://.../manifest.json", "https://.../manifest.json"));
    l.set_addons_add(t("Tilføj", "Add"));
    l.set_addons_empty(t("Ingen addons installeret.", "No addons installed."));
    l.set_addons_remove(t("Fjern", "Remove"));
    l.set_addons_active(t("Aktiv", "Active"));
    l.set_addons_disabled(t("Slået fra", "Disabled"));
    l.set_addons_refresh(t("Opdater", "Refresh"));
    l.set_addons_stat_total(t("Addons", "Addons"));
    l.set_addons_stat_active(t("Aktive", "Active"));
    l.set_addons_stat_catalogs(t("Kataloger", "Catalogs"));
    l.set_addons_add_title(t("Tilføj addon", "Add addon"));
    l.set_addons_installed(t("Installerede", "Installed"));
    l.set_addons_configurable(t("Kan konfigureres", "Configurable"));
    l.set_settings_floppy(t("Floppy", "Floppy"));
    l.set_settings_floppy_note(t(
        "Synkroniser set-status og positioner i Fortsæt med din Floppy-server. Brug et app-token fra din Floppy-server.",
        "Sync watched state and resume positions with your Floppy server. Use an app token from your Floppy server.",
    ));
    l.set_floppy_url_placeholder(t("https://floppy.eksempel.dk", "https://floppy.example.com"));
    l.set_floppy_token_placeholder(t("App-token (flp_…)", "App token (flp_…)"));
    l.set_floppy_connect(t("Forbind", "Connect"));
    l.set_floppy_sync(t("Synkroniser nu", "Sync now"));
    l.set_floppy_disconnect(t("Afbryd", "Disconnect"));
    l.set_floppy_connected(t("Forbundet", "Connected"));
    l.set_floppy_not_connected(t("Ikke forbundet", "Not connected"));
    l.set_floppy_connecting(t("Forbinder…", "Connecting…"));
    l.set_floppy_connection_error(t("Forbindelsesfejl", "Connection error"));
    l.set_floppy_server(t("Server", "Server"));
    l.set_floppy_token_saved(t(
        "Token er gemt og skjult",
        "Token is saved and hidden",
    ));
    // Trakt and Simkl
    l.set_settings_trakt(t("Trakt", "Trakt"));
    l.set_settings_trakt_note(t(
        "Synkroniser set-status, positioner i Fortsæt og scrobble til Trakt. Opret en API-app på trakt.tv/oauth/applications og indsæt Client ID og Client Secret her. Client Secret vises ikke igen efter forbindelsen.",
        "Sync watched state, resume positions and scrobbles with Trakt. Create an API app on trakt.tv/oauth/applications and paste the Client ID and Client Secret here. The Client Secret is not shown again after connecting.",
    ));
    l.set_settings_simkl(t("Simkl", "Simkl"));
    l.set_settings_simkl_note(t(
        "Synkroniser set-status, positioner i Fortsæt og scrobble til Simkl. Opret en app på simkl.com og indsæt Client ID her.",
        "Sync watched state, resume positions and scrobbles with Simkl. Create an app on simkl.com and paste the Client ID here.",
    ));
    l.set_trakt_client_id_placeholder(t("Client ID", "Client ID"));
    l.set_trakt_client_secret_placeholder(t("Client Secret", "Client Secret"));
    l.set_trakt_redirect_placeholder(t("Redirect URI (valgfri)", "Redirect URI (optional)"));
    l.set_simkl_client_id_placeholder(t("Client ID", "Client ID"));
    l.set_trakt_connect(t("Forbind", "Connect"));
    l.set_simkl_connect(t("Forbind", "Connect"));
    l.set_tracking_sync(t("Synkroniser nu", "Sync now"));
    l.set_tracking_disconnect(t("Afbryd", "Disconnect"));
    l.set_tracking_connected(t("Forbundet", "Connected"));
    l.set_tracking_not_connected(t("Ikke forbundet", "Not connected"));
    l.set_tracking_connecting(t("Forbinder…", "Connecting…"));
    l.set_tracking_connection_error(t("Forbindelsesfejl", "Connection error"));
    l.set_tracking_code_label(t(
        "Indtast denne kode i browseren for at forbinde:",
        "Enter this code in the browser to connect:",
    ));
    l.set_tracking_open_browser(t("Åbn browser", "Open browser"));
    l.set_tracking_cancel(t("Annuller", "Cancel"));
    l.set_tracking_account_label(t("Konto", "Account"));
    l.set_tracking_scrobble_label(t("Scrobble under afspilning", "Scrobble while playing"));
    l.set_tracking_scrobble_note(t(
        "Sender start, pause og stop til tjenesten, så det du ser, bliver registreret.",
        "Sends start, pause and stop to the service so what you watch is recorded.",
    ));
    l.set_tracking_watched_label(t("Synkroniser set-historik", "Sync watched history"));
    l.set_tracking_watched_note(t(
        "Henter set-status fra tjenesten og sender dine markeringer og automatiske markeringer tilbage.",
        "Pulls watched state from the service and pushes your marks and automatic marks back.",
    ));
    l.set_tracking_progress_label(t("Synkroniser positioner i Fortsæt", "Sync resume positions"));
    l.set_tracking_progress_note(t(
        "Henter afspilningspositioner fra tjenesten ind i Fortsæt.",
        "Pulls playback positions from the service into Continue watching.",
    ));
    // Live TV
    l.set_nav_live(t("Live TV", "Live TV"));
    l.set_live_source_m3u(t("M3U", "M3U"));
    l.set_live_source_xtream(t("Xtream", "Xtream"));
    l.set_live_source_stalker(t("Stalker Portal", "Stalker Portal"));
    l.set_live_m3u_title(t("M3U-playliste", "M3U playlist"));
    l.set_live_m3u_desc(t(
        "Indtast en M3U-URL for at hente dine live-kanaler. Du kan også vælge en lokal M3U-fil.",
        "Enter an M3U URL to load your live channels. You can also choose a local M3U file.",
    ));
    l.set_live_m3u_hint(t(
        "https://eksempel.dk/playliste.m3u",
        "https://example.com/playlist.m3u",
    ));
    l.set_live_guide_hint(t("XMLTV-guide-URL (valgfri)", "XMLTV guide URL (optional)"));
    l.set_live_xtream_url_label(t("Server-URL", "Server URL"));
    l.set_live_xtream_url_hint(t("http://server.dk:8080", "http://server.example:8080"));
    l.set_live_xtream_user_label(t("Brugernavn", "Username"));
    l.set_live_xtream_pass_label(t("Adgangskode", "Password"));
    l.set_live_stalker_url_label(t("Portal-URL", "Portal URL"));
    l.set_live_stalker_url_hint(t("http://portal.dk:8080/c/", "http://portal.example:8080/c/"));
    l.set_live_stalker_mac_label(t("MAC-adresse", "MAC address"));
    l.set_live_stalker_mac_hint(t("00:1A:79:00:00:00", "00:1A:79:00:00:00"));
    l.set_live_stalker_user_label(t("Brugernavn (valgfrit)", "Username (optional)"));
    l.set_live_stalker_pass_label(t("Adgangskode (valgfrit)", "Password (optional)"));
    l.set_live_load(t("Indlæs kanaler", "Load channels"));
    l.set_live_choose_file(t("Vælg M3U-fil…", "Choose M3U file…"));
    l.set_live_loading(t("Indlæser kanaler…", "Loading channels…"));
    l.set_live_loading_guide(t("Indlæser TV-guide…", "Loading TV guide…"));
    l.set_live_edit_source(t("Skift kilde", "Change source"));
    l.set_live_cancel_edit(t("Annuller", "Cancel"));
    l.set_live_disconnect(t("Afbryd", "Disconnect"));
    l.set_live_guide(t("TV-guide", "TV guide"));
    l.set_live_channels(t("Kanaler", "Channels"));
    l.set_live_search_placeholder(t("Søg kanal…", "Search channels…"));
    l.set_live_no_guide(t(
        "Ingen programdata. Tilføj en XMLTV-guide-URL under kilden.",
        "No programme data. Add an XMLTV guide URL in the source settings.",
    ));
    l.set_live_no_info(t("Ingen programinformation", "No programme information"));
    l.set_live_now(t("Nu", "Now"));
    l.set_live_next(t("Derefter", "Next"));
    l.set_live_playing(t("Spiller", "Playing"));
    l.set_live_play(t("Afspil", "Play"));
}

/// Window title of the player bar (shown in Alt+Tab and the taskbar).
fn player_window_title(en: bool) -> SharedString {
    shared(if en {
        "Nuvio Player Controls"
    } else {
        "Nuvio-afspiller"
    })
}

/// Picture fit modes for menu 6: (mode id, Danish label, English label).
/// The ids match `player::normalize_resize_mode`.
const RESIZE_MODES: [(&str, &str, &str); 4] = [
    ("fit", "Tilpas", "Fit"),
    ("fill", "Fyld", "Fill"),
    ("zoom", "Zoom", "Zoom"),
    ("stretch", "Stræk", "Stretch"),
];

/// Label for a canonical picture fit mode id in the active language.
fn resize_mode_label(mode: &str, en: bool) -> &'static str {
    RESIZE_MODES
        .iter()
        .find(|(id, _, _)| *id == mode)
        .map(|(_, da, en_txt)| if en { *en_txt } else { *da })
        .unwrap_or(if en { "Fit" } else { "Tilpas" })
}

fn player_labels(en: bool) -> PlayerLabels {
    let t = |da: &str, en_txt: &str| -> SharedString {
        SharedString::from(if en { en_txt } else { da }.to_string())
    };
    PlayerLabels {
        audio: t("Lyd", "Audio"),
        subtitles: t("Tekst", "Subs"),
        audio_title: t("Lydspor", "Audio tracks"),
        audio_output_title: t("Lydudgang", "Audio output"),
        subtitles_title: t("Undertekster", "Subtitles"),
        subtitle_languages: t("Sprog", "Languages"),
        speed_title: t("Afspilningshastighed", "Playback speed"),
        aspect_title: t("Billedformat", "Aspect"),
        aspect_hint: t(
            "Fyld og Zoom beskærer kanterne. Stræk fylder hele vinduet.",
            "Fill and Zoom crop the edges. Stretch fills the whole window.",
        ),
        sources: t("Kilder", "Sources"),
        sources_title: t("Kilder", "Sources"),
        sources_loading: t("Henter kilder…", "Loading sources…"),
        no_sources: t("Ingen kilder fundet.", "No sources found."),
        playing: t("Spiller", "Playing"),
        all: t("Alle", "All"),
        fullscreen: t("Fuldskærm", "Fullscreen"),
        exit_fullscreen: t("Forlad fuldskærm", "Exit fullscreen"),
        next_episode: t("Næste afsnit", "Next episode"),
        watch: t("Se", "Watch"),
        no_tracks: t("Ingen spor fundet.", "No tracks found."),
        delay: t("Forsinkelse", "Delay"),
        reset: t("Nulstil", "Reset"),
        auto_sync: t("Auto-synk", "Auto Sync"),
        reload: t("Genindlæs", "Reload"),
        capture: t("Fang linje", "Capture"),
        chapters: t("Kapitler", "Chapters"),
        chapters_title: t("Kapitler", "Chapters"),
        still_watching_title: t("Ser du stadig?", "Are you still watching?"),
        still_watching_text: t("Afspilningen stopper om", "Playback stops in"),
        still_watching_continue: t("Fortsæt", "Continue"),
        still_watching_exit: t("Afslut", "Exit"),
        live: t("LIVE", "LIVE"),
    }
}

// ---------------------------------------------------------------------------
// Controller
// ---------------------------------------------------------------------------

struct Ctl {
    app: Rc<AppWindow>,
    bar: Rc<PlayerBar>,
    banner: Rc<NextBanner>,
    rt: tokio::runtime::Handle,
    tx: UiSender,
    rx_msg: Receiver<Msg>,
    rx_ui: Receiver<bridge::UiEvent>,
    img_client: reqwest::Client,
    lang_en: bool,
    page: i32,
    detail_return_page: i32,
    // auth / account
    account_email: Option<String>,
    /// True while the backend session is a guest session
    /// (`AuthStatusResponse::is_guest`), not derived from the email.
    account_is_guest: bool,
    /// True while signed in to a Nuvio account on the configured server
    /// (`AuthStatusResponse::signed_in`), not for guests.
    account_connected: bool,
    account_profile: String,
    account_label: String,
    account_text: String,
    profiles: Vec<crate::NuvioProfile>,
    active_profile_index: i32,
    /// Increases on every profile switch or sign-out. Async results from an
    /// older profile are dropped so they cannot overwrite the new profile.
    profile_epoch: u64,
    // "Opdater profiler" row in the quick profile picker.
    profile_refreshing: bool,
    profile_refresh_error: String,
    // login page messages (re-rendered when the language changes)
    login_error_src: Option<LoginErr>,
    login_status_src: Option<LoginStatus>,
    // home
    home_sections: HashMap<String, SectionDto>,
    home_loading: bool,
    home_loaded: bool,
    home_status: String,
    /// Resolved Home layout (Settings → Home & calendar), from the backend payload.
    home_continue_visible: bool,
    home_continue_index: i32,
    home_all_hidden: bool,
    home_grid: CardGrid,
    /// Poster columns in the Home catalog grid: the value reported by
    /// SectionView (0 before the first report), plus a pending update from
    /// the Slint callback that `tick` applies before rebuilding Home.
    home_cols: usize,
    home_cols_pending: Option<usize>,
    has_enabled_addons: bool,
    previews: HashMap<String, MetaDto>,
    cw_cards: BTreeMap<usize, CwCardDto>,
    /// Cards of the initial Continue snapshot. They stay staged until
    /// `home:continue-watching-done`, so the visible grid is never rebuilt
    /// from a partial list (which reflows the cards while they load); later
    /// metadata updates patch the existing rows in place.
    cw_stage: BTreeMap<usize, CwCardDto>,
    cw_by_key: HashMap<String, usize>,
    cw_model: Rc<VecModel<ContinueItem>>,
    cw_items: Vec<ContinueItem>,
    cw_urls: Vec<Option<String>>,
    /// Generation of the newest Continue-watching refresh.
    cw_gen: u64,
    /// True while the newest refresh is in flight.
    cw_pending: bool,
    /// True while finished-series seeds of the shown snapshot still resolve.
    cw_seeds_pending: bool,
    /// First HOME_CONTINUE_LIMIT tiles, shown in the Home Continue section
    /// (the Continue page uses the full cw_model).
    home_cw_model: Rc<VecModel<ContinueItem>>,
    home_cw_items: Vec<ContinueItem>,
    home_cw_urls: Vec<Option<String>>,
    // calendar
    calendar_series: Vec<crate::CalendarSeriesSchedule>,
    calendar_entries: Vec<CalendarEntry>,
    calendar_loading: bool,
    calendar_loaded: bool,
    calendar_gen: u64,
    calendar_sig: Option<u64>,
    calendar_month: (i32, i32),
    calendar_selected_day: i64,
    calendar_fetched_at: Instant,
    calendar_error: String,
    calendar_target_count: usize,
    calendar_unresolved: usize,
    calendar_episode_model: Rc<VecModel<CalendarEpisodeItem>>,
    calendar_items: Vec<CalendarEpisodeItem>,
    calendar_urls: Vec<Option<String>>,
    /// Indstillinger → Hjem og kalender: include in-progress/Continue series and
    /// Library series. Saved in `DesktopSettings`.
    calendar_include_watching: bool,
    calendar_include_library: bool,
    /// Indstillinger → Afsnit og spring: show season 0 ("Ekstra") under
    /// Afsnit on the detail page. Off by default.
    show_specials: bool,
    /// Watched timestamp map signature to refresh Continue after the
    /// one-time timestamp backfill or any timestamp change.
    watched_times_sig: (usize, u64),
    // search
    search_seq: u64,
    search_status: String,
    search_sections_seen: usize,
    search_live: Vec<SectionDto>,
    search_grid: CardGrid,
    search_query_active: String,
    // Best (lowest section order) poster seen for the current search.
    search_poster_best: Option<(usize, String)>,
    history_cards: Vec<HistoryCardItem>,
    history_urls: Vec<Option<String>>,
    history_rows: Vec<Rc<VecModel<HistoryCardItem>>>,
    // Poster lookup for stored searches that have no picture yet.
    backfill_active: Option<(u64, String)>,
    backfill_poster: Option<(usize, String)>,
    backfill_queue: Vec<String>,
    backfill_tried: HashSet<String>,
    // library
    library_grid: CardGrid,
    library_items: Vec<Value>,
    library_loading: bool,
    library_status: String,
    library_query: String,
    library_sort: String,
    // watched / library / progress
    watched: HashSet<String>,
    library_ids: HashSet<String>,
    progress: HashMap<String, crate::WatchProgressSyncEntry>,
    // Floppy tracker
    floppy_play: Option<FloppyPlaySession>,
    floppy_syncing: bool,
    floppy_last_auto_ms: u64,
    floppy_status_src: Option<FloppyStatus>,
    floppy_conn_diag: Option<FloppyConnectionSummary>,
    floppy_diag_gen: u64,
    trakt_status_src: Option<ProviderStatus>,
    simkl_status_src: Option<ProviderStatus>,
    tracking_syncing: bool,
    tracking_last_auto_ms: u64,
    tracking_gen: u64,
    tracking_cancel: std::sync::Arc<std::sync::atomic::AtomicU64>,
    tracking_tasks: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    track_play: Option<TrackPlaySession>,
    // app update (GitHub releases)
    update_info: Option<crate::updater::AppUpdateInfo>,
    update_checking: bool,
    update_busy: bool,
    update_progress: f32,
    update_error: Option<String>,
    update_dismissed: bool,
    // Epoch ms of the next automatic retry after a failed check (0 = none).
    update_retry_at_ms: u64,
    // detail
    detail: Option<DetailData>,
    detail_req: Option<(String, String)>,
    detail_busy: bool,
    detail_status: String,
    detail_season: usize,
    // Detail page tab: 0 = details, 1.. = detail_grid.sections index + 1.
    detail_tab: usize,
    detail_episodes: Vec<EpisodeData>,
    episodes_model: Rc<VecModel<EpisodeItem>>,
    episodes_items: Vec<EpisodeItem>,
    detail_backdrop_url: Option<String>,
    detail_grid: CardGrid,
    detail_cast_model: Rc<VecModel<PersonItem>>,
    detail_cast_entries: Vec<(Option<String>, PersonItem)>,
    detail_meta: Option<Value>,
    // streams
    streams: Vec<StreamChoice>,
    streams_model: Rc<VecModel<StreamItem>>,
    streams_cats_model: Rc<VecModel<StreamCat>>,
    streams_filter: &'static str,
    streams_ctx: Option<PlayTarget>,
    streams_gen: u64,
    streams_loading: bool,
    streams_status: String,
    streams_dirty: bool,
    // in-player sources menu (same idea as the official player's Sources panel)
    play_target: Option<PlayTarget>,
    active_source: Option<StreamChoice>,
    sources_streams: Vec<StreamChoice>,
    sources_filter: String,
    sources_gen: u64,
    sources_loading: bool,
    sources_status: String,
    sources_scroll_row: i32,
    sources_scroll_tick: i32,
    /// Persistent Slint models for the Sources menu rows and provider chips,
    /// synced in place so addon replies do not reset the repeater and scroll.
    sources_model: Rc<VecModel<SourceItem>>,
    source_filters_model: Rc<VecModel<StreamCat>>,
    // live tv
    live_catalog: crate::LiveCatalog,
    live_loaded: bool,
    live_loading: bool,
    live_guide_loading: bool,
    live_show_guide: bool,
    live_editing: bool,
    live_status: String,
    live_status_error: bool,
    /// Active filter key: "" = all, "fav:", "rec:" or "grp:<group>".
    live_filter: String,
    live_query: String,
    live_gen: u64,
    live_link_gen: u64,
    live_model: Rc<VecModel<LiveChannelItem>>,
    live_urls: Vec<Option<String>>,
    live_filters_model: Rc<VecModel<LiveFilterItem>>,
    live_guide_model: Rc<VecModel<LiveGuideRow>>,
    live_guide_urls: Vec<Option<String>>,
    live_ruler_model: Rc<VecModel<LiveRulerTick>>,
    /// Local midnight (unix ms) that the current guide grid starts from;
    /// 0 before the first build.
    live_guide_origin: i64,
    /// Bumped after every guide rebuild so the Slint grid applies the scroll
    /// jump or origin shift once.
    live_guide_rev: i32,
    /// Minute (unix ms / 60000) of the last minute-based Live TV rebuild;
    /// 0 before the first one.
    live_minute: i64,
    /// Channel ids of the rows currently shown (filter + search order);
    /// channel up/down in the player zaps through this list.
    live_visible_ids: Vec<String>,
    live_play: Option<LivePlayInfo>,
    // player
    play: Option<PlayInfo>,
    player_active: bool,
    player_paused: bool,
    player_buffering: bool,
    player_loading: bool,
    player_ended: bool,
    player_pos: f64,
    player_dur: f64,
    player_buffered: f64,
    player_volume: f64,
    player_speed: f64,
    // Picture fit mode shown in the bar and menu: "fit", "fill",
    // "zoom" or "stretch" (see player::normalize_resize_mode).
    player_resize_mode: String,
    player_audio: Vec<TrackDto>,
    player_subs: Vec<TrackDto>,
    /// Audio output chips of the Audio menu: `(mpv device name, label)`
    /// from the running player and the device mpv uses now (`auto` or a
    /// name). Refreshed when the Audio menu opens and after a pick.
    audio_outputs: Vec<(String, String)>,
    audio_output_device: String,
    audio_output_sig: u64,
    external_sub_selected: Option<usize>,
    addon_subs: Vec<AddonSubDto>,
    /// True while the addon subtitle lookup for the current playback runs.
    addon_subs_loading: bool,
    /// Language row picked in the subtitle menu; empty follows the selected
    /// subtitle's language, `__off__` is the "Off" row.
    sub_lang_key: String,
    active_play_headers: Option<HashMap<String, String>>,
    subs_gen: u64,
    player_menu: i32,
    sub_delay_ms: i64,
    audio_delay_ms: i64,
    // IntroDB skip segments (intro/recap/outro) and the manual skip pill text
    skip_gen: u64,
    skip_segments: Vec<crate::skip::SkipSegment>,
    skip_auto_done: Vec<bool>,
    skip_text: String,
    // Chapters of the video being played (from mpv's chapter-list)
    player_chapters: Vec<crate::skip::SkipChapter>,
    // Next-episode autoplay + still-watching prompt
    next_auto_triggered: bool,
    next_auto_pending: bool,
    consecutive_auto_plays: u32,
    still_watching_left: Option<u8>,
    still_watching_at: u64,
    // Cached playback settings used on the tick/bar hot path (see
    // sync_playback_prefs), so DesktopSettings is not parsed every tick.
    pref_skip_intro: bool,
    pref_auto_skip_intro: bool,
    pref_auto_skip_recap: bool,
    pref_auto_skip_outro: bool,
    pref_auto_play_next: bool,
    pref_next_threshold_secs: u32,
    pref_still_watching: bool,
    pref_still_watching_threshold: u32,
    pref_remember_audio_delay: bool,
    pref_hold_to_speed: bool,
    pref_hold_speed_value: f64,
    pref_hide_mouse_secs: u32,
    pref_controls_transparency: u32,
    pref_bar_scale: u32,
    hold_speed_active: bool,
    hold_prev_speed: Option<f64>,
    search_focus_tick: i32,
    search_focus_pending: bool,
    // Signatures of the player menu models (see sync_bar_models)
    audio_sig: u64,
    subs_sig: u64,
    speed_sig: u64,
    resize_sig: u64,
    // Auto Sync state for the subtitle menu
    sync_gen: u64,
    sync_for: Option<usize>,
    sync_loading: bool,
    sync_error: bool,
    sync_captured_ms: Option<i64>,
    sync_applied_ms: Option<i64>,
    sync_selected_cue: Option<usize>,
    sync_cues: Vec<crate::player_assets::SubtitleCueItem>,
    /// Persistent Slint model for the Auto Sync cue rows: updated in place so
    /// picking a line keeps the list's scroll position.
    sync_cues_model: Rc<VecModel<CueItem>>,
    /// Bumped when the cue row set is replaced (not on a pick); the Slint
    /// cue list watches it and jumps back to the top.
    sync_cues_reset_tick: i32,
    bar_visible: bool,
    /// The bar was revealed by hovering the player while another app is active.
    inactive_bar: bool,
    /// True once the pointer was over the player while this bar is visible;
    /// only then does leaving the player hide the bar at once.
    bar_hover_seen: bool,
    last_activity_seen: u64,
    last_cursor_pos: (i32, i32),
    /// Start of the current still rest of the pointer over the video (0 =
    /// no rest). Drives the mouse auto-hide independently of the bar timer.
    mouse_rest_since: u64,
    last_bar_geom: (i32, i32, u32, u32),
    last_pos_secs: u64,
    last_dur_secs: u64,
    // next episode button + card
    next_ep: Option<PlayTarget>,
    /// True once the next episode's streams were pre-fetched for this
    /// episode (one background search per next-episode target).
    next_prefetched: bool,
    next_thumb_url: Option<String>,
    next_released: Option<String>,
    next_aired: bool,
    current_binge_group: Option<String>,
    next_search_gen: u64,
    next_searching: bool,
    next_search_deadline: u64,
    next_candidates: Vec<StreamChoice>,
    next_picked: Option<StreamChoice>,
    next_countdown: Option<u8>,
    next_countdown_at: u64,
    next_dismissed: bool,
    banner_visible: bool,
    banner_enabled: bool,
    last_banner_geom: (i32, i32, u32, u32),
    main_hwnd: isize,
    last_main_size: (u32, u32),
    // Last video surface rectangle sent to mpv (physical client pixels).
    last_video_rect: (i32, i32, u32, u32),
    // page history for the mouse back/forward buttons
    nav_hist: Vec<i32>,
    nav_idx: usize,
    nav_silent: bool,
    video_host_hwnd: isize,
    last_child_scan_ms: u64,
    streams_from_detail: bool,
    streams_from_page: i32,
    addon_logos: Vec<Option<String>>,
    auto_marked: bool,
    last_progress_sync: Instant,
    // settings / addons
    gpu_adapters: Vec<String>,
    addons: Vec<crate::StoredAddon>,
    addons_busy: bool,
    addons_status: String,
    addons_sig: Option<Vec<String>>,
    // images
    images: HashMap<String, ImgEntry>,
    pending_images: VecDeque<(String, u32)>,
    loading_images: usize,
    frame: u64,
    /// The page whose images are currently loaded in the views (see
    /// `sync_page_images`).
    images_page: i32,
}

/// Minimum interval between UI ticks while nothing is animating or loading.
const TICK_FAST_MS: u64 = 33;
const TICK_IDLE_MS: u64 = 200;

thread_local! {
    static UI_TIMER: RefCell<Option<Rc<Timer>>> = const { RefCell::new(None) };
}

fn set_fast_tick_interval() {
    UI_TIMER.with(|slot| {
        let Some(timer) = slot.borrow().as_ref().cloned() else {
            return;
        };
        let fast = Duration::from_millis(TICK_FAST_MS);
        if timer.interval() != fast {
            timer.set_interval(fast);
        }
    });
}

/// Switches the UI timer back to the fast interval. Safe to call from any
/// thread; background-to-UI messages call it so an idle UI wakes immediately.
pub(crate) fn wake_ui_from_any_thread() {
    let on_ui_thread = UI_TIMER
        .try_with(|slot| slot.try_borrow().map(|s| s.is_some()).unwrap_or(false))
        .unwrap_or(false);
    if on_ui_thread {
        set_fast_tick_interval();
    } else {
        let _ = slint::invoke_from_event_loop(set_fast_tick_interval);
    }
}

/// Channel sender that also wakes the UI timer when a message is queued.
#[derive(Clone)]
struct UiSender {
    inner: Sender<Msg>,
}

impl UiSender {
    fn channel() -> (Self, Receiver<Msg>) {
        let (inner, rx) = mpsc::channel();
        (Self { inner }, rx)
    }

    fn send(&self, msg: Msg) -> Result<(), ()> {
        let result = self.inner.send(msg).map_err(|_| ());
        if result.is_ok() {
            wake_ui_from_any_thread();
        }
        result
    }
}

fn url_opt(url: &Option<String>) -> Option<String> {
    url.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// First poster in a search section, used for the recent-search card.
fn section_poster(sec: &SectionDto) -> Option<String> {
    sec.items.iter().find_map(|it| url_opt(&it.poster))
}

fn cw_key(card: &CwCardDto) -> String {
    crate::continue_key(&card.content_id, &card.video_id, card.season, card.episode)
}

/// Detail page target for a Continue card: the addon media type
/// (`card_content_type`: series/tv -> `series`, else `movie`) and the meta id
/// (the resolved `detail_id`, else `content_id`), so `tmdb:` cards open a
/// page the addons know.
fn cw_detail_target(card: &CwCardDto) -> (&'static str, &str) {
    (card_content_type(&card.content_type), cw_detail_id(card))
}

/// Meta id for a detail page: the resolved detail id when it is set, else the
/// raw content id (so `tmdb:` content ids open the page the addons know).
fn detail_meta_id<'a>(detail_id: &'a str, content_id: &'a str) -> &'a str {
    let id = detail_id.trim();
    if id.is_empty() { content_id } else { id }
}

/// Meta id for a Continue card's detail page: the resolved `detail_id`, else
/// its `content_id`.
fn cw_detail_id(card: &CwCardDto) -> &str {
    detail_meta_id(&card.detail_id, &card.content_id)
}

/// Detail page target for the title in the streams header: the addon media
/// type (`card_content_type`) and the meta id (the resolved `detail_id`, else
/// `content_id`), the same rule as Continue cards.
fn streams_detail_target(target: &PlayTarget) -> (&'static str, &str) {
    (
        card_content_type(&target.media_type),
        detail_meta_id(&target.detail_id, &target.content_id),
    )
}

/// Artwork candidates for one Continue card, best first: the landscape
/// episode still, then the backdrop, then the poster.
fn cw_image_candidates(card: &CwCardDto) -> Vec<String> {
    let mut out = Vec::new();
    for url in [&card.artwork, &card.background, &card.poster] {
        if let Some(u) = url_opt(url)
            && !out.contains(&u)
        {
            out.push(u);
        }
    }
    out
}

/// Badge tones for Continue cards; the colors live on `ContinueCard` in
/// `app.slint` and match the official Nuvio cards.
const CW_BADGE_DARK: i32 = 0;
const CW_BADGE_NEW_EPISODE: i32 = 1;
const CW_BADGE_NEW_SEASON: i32 = 2;
/// New episodes released within this window after the finished seed get the
/// release alert badge (official 60 days).
const CW_RELEASE_ALERT_WINDOW_MS: i64 = 60 * 24 * 3600 * 1000;

const MONTHS_SHORT_DA: [&str; 12] = [
    "jan.", "feb.", "mar.", "apr.", "maj", "jun.", "jul.", "aug.", "sep.", "okt.", "nov.",
    "dec.",
];
const MONTHS_SHORT_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "37 min tilbage" / "1 t 39 min tilbage" ("37m left" / "1h 39m left") for
/// in-progress Continue cards. Whole hours keep the minutes ("1h 0m left" /
/// "1 t 0 min tilbage") like the official strings.
fn cw_time_left_label(minutes: i64, en: bool) -> String {
    let minutes = minutes.max(1);
    let hours = minutes / 60;
    let mins = minutes % 60;
    if hours == 0 {
        if en {
            format!("{minutes}m left")
        } else {
            format!("{minutes} min tilbage")
        }
    } else if en {
        format!("{hours}h {mins}m left")
    } else {
        format!("{hours} t {mins} min tilbage")
    }
}

/// UTC calendar day of a release timestamp. Catalog air dates are date-only
/// values stored as midnight UTC, so converting through the local time zone
/// would move them to the previous day west of UTC.
fn utc_day_of(ms: i64) -> i64 {
    ms.div_euclid(86_400_000)
}

/// Short air date: "21. jan. 2027" / "21 Jan 2027", without the year when it
/// matches today's year (official Nuvio `formatShortReleaseDate`).
fn format_short_date(en: bool, day: i64, today: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    let (ty, _, _) = civil_from_days(today);
    let mi = (m - 1).clamp(0, 11) as usize;
    if en {
        if y == ty {
            format!("{d} {}", MONTHS_SHORT_EN[mi])
        } else {
            format!("{d} {} {y}", MONTHS_SHORT_EN[mi])
        }
    } else if y == ty {
        format!("{d}. {}", MONTHS_SHORT_DA[mi])
    } else {
        format!("{d}. {} {y}", MONTHS_SHORT_DA[mi])
    }
}

/// "Sendes 21. jan. 2027" ("Airs 21 Jan 2027") style label for an upcoming
/// episode; None when the air date is already past.
fn cw_airs_label(en: bool, release_day: i64, today: i64) -> Option<String> {
    let days = release_day - today;
    let text = match days {
        ..0 => return None,
        0 => pick(en, "Airs today", "Sendes i dag").to_string(),
        1 => pick(en, "Airs tomorrow", "Sendes i morgen").to_string(),
        2..=7 => {
            if en {
                format!("Airs in {days} days")
            } else {
                format!("Sendes om {days} dage")
            }
        }
        _ => {
            let date = format_short_date(en, release_day, today);
            if en {
                format!("Airs {date}")
            } else {
                format!("Sendes {date}")
            }
        }
    };
    Some(text)
}

/// Top-right badge for a Continue card: text and tone. Progress cards show
/// the time left (no badge when the duration is unknown, never a watched
/// percentage), Next Up cards show "Nyt afsnit"/"Ny sæson" for a release
/// alert, "Sendes ..." for an upcoming air date or "Næste"/"Next Up", and
/// finished cards show "Set"/"Watched". `release_day` is the next episode's
/// UTC calendar day (see `utc_day_of`).
fn cw_badge(
    card: &CwCardDto,
    en: bool,
    now_ms: i64,
    today: i64,
    release_day: Option<i64>,
) -> (String, i32) {
    let t = |english: &'static str, danish: &'static str| pick(en, english, danish).to_string();
    match card.kind.as_str() {
        "next" => {
            // Computed at display time (official 60-day window), so a cached
            // card shows "Nyt afsnit" as soon as the episode airs.
            let release_alert = card.released_ms.is_some_and(|rel| {
                rel <= now_ms
                    && rel > card.seed_at
                    && now_ms.saturating_sub(rel) < CW_RELEASE_ALERT_WINDOW_MS
            });
            if release_alert {
                let new_season = card
                    .seed_season
                    .is_some_and(|seed_season| card.season != Some(seed_season));
                if new_season {
                    (t("New Season", "Ny sæson"), CW_BADGE_NEW_SEASON)
                } else {
                    (t("New Episode", "Nyt afsnit"), CW_BADGE_NEW_EPISODE)
                }
            } else if let Some(ms) = card.released_ms
                && ms > now_ms
                && let Some(label) = release_day.and_then(|day| cw_airs_label(en, day, today))
            {
                (label, CW_BADGE_DARK)
            } else {
                (t("Next Up", "Næste"), CW_BADGE_DARK)
            }
        }
        "done" => (t("Watched", "Set"), CW_BADGE_DARK),
        _ => {
            // Progress cards only show the time left. When the duration is
            // unknown there is no time to show, so the badge stays empty
            // instead of falling back to a watched percentage.
            match card.remaining_minutes.filter(|m| *m > 0) {
                Some(minutes) => (cw_time_left_label(minutes, en), CW_BADGE_DARK),
                None => (String::new(), CW_BADGE_DARK),
            }
        }
    }
}

impl Ctl {
    fn t(&self, da: &str, en_txt: &str) -> String {
        if self.lang_en { en_txt } else { da }.to_string()
    }

    /// Shows the stored login page error in the selected language.
    fn render_login_error(&self) {
        let txt = match &self.login_error_src {
            None => String::new(),
            Some(LoginErr::Backend(e)) => self.err(e),
            Some(LoginErr::MissingFields) => {
                self.t("Skriv e-mail og adgangskode.", "Enter email and password.")
            }
        };
        self.app.set_login_error(shared(&txt));
    }

    /// Shows the stored login page status line in the selected language.
    fn render_login_status(&self) {
        let txt = match self.login_status_src {
            None => String::new(),
            Some(LoginStatus::SigningIn) => self.t("Logger ind…", "Signing in…"),
            Some(LoginStatus::SavingServer) => self.t("Gemmer server…", "Saving server…"),
            Some(LoginStatus::ServerSaved) => {
                self.t("Server gemt. Log ind igen.", "Server saved. Sign in again.")
            }
        };
        self.app.set_login_status(shared(&txt));
    }

    /// Backend errors in the selected language.
    fn err(&self, msg: &str) -> String {
        if self.lang_en {
            msg.to_string()
        } else {
            translate_error_da(msg)
        }
    }

    /// Server address shown on the Account card: drops the discovery path so
    /// the user sees the server base URL.
    fn server_display_url(raw: &str) -> String {
        let trimmed = raw.trim().trim_end_matches('/');
        trimmed
            .strip_suffix("/.well-known/nuvio")
            .unwrap_or(trimmed)
            .trim_end_matches('/')
            .to_string()
    }

    /// Sidebar and settings account card. The guest name follows the language
    /// and `is-guest` comes from the backend auth status, not from the email.
    /// Safe to call at any time.
    fn update_account_label(&mut self) {
        self.app.set_is_guest(self.account_is_guest);
        self.app.set_account_connected(self.account_connected);
        let who = if self.account_is_guest {
            self.t("Gæst", "Guest")
        } else if let Some(email) = &self.account_email {
            email.clone()
        } else {
            self.t("Konto", "Account")
        };
        let label = if self.account_profile.is_empty() {
            who.clone()
        } else {
            format!("{} · {}", who, self.account_profile)
        };
        self.account_label = label.clone();
        self.app.set_account_label(shared(&label));
        self.account_text = if self.account_profile.is_empty() {
            who
        } else {
            format!("{}\n{}", who, self.account_profile)
        };
        self.app.set_account_text(shared(&self.account_text));
    }

    /// Publishes the profile list to the sidebar menu and the account card.
    fn publish_profiles(&mut self) {
        let lang_en = self.lang_en;
        let active = self.active_profile_index;
        let items: Vec<ProfileItem> = self
            .profiles
            .iter()
            .map(|p| {
                let name = profile_display_name(p, lang_en);
                ProfileItem {
                    index: p.profile_index,
                    name: shared(&name),
                    initial: shared(&profile_initial(&name)),
                    tint: profile_tint(&p.avatar_color_hex),
                    active: p.profile_index == active,
                }
            })
            .collect();
        self.app.set_profiles(model_rc(items));
    }

    /// Switches profile and reloads every per-profile part of the UI. The
    /// player is closed first so progress is saved to the old profile.
    fn pick_profile(&mut self, index: i32) {
        self.app.set_profile_menu_open(false);
        if index == self.active_profile_index {
            return;
        }
        if !self.profiles.iter().any(|p| p.profile_index == index) {
            let msg = self.t("Profilen findes ikke.", "The profile does not exist.");
            self.app.set_settings_status(shared(&msg));
            return;
        }
        if self.player_active {
            self.close_player();
        }
        match crate::select_profile(crate::bridge::app_state(), index) {
            Ok(st) => {
                self.apply_profile_login(&st, true);
                let msg = self.t("Profil skiftet.", "Profile switched.");
                self.app.set_settings_status(shared(&msg));
            }
            Err(e) => {
                let msg = self.err(&e);
                self.app.set_settings_status(shared(&msg));
            }
        }
    }

    /// Pulls the profile list from the server again without switching profile
    /// or restarting the app ("Opdater profiler" in the quick profile picker).
    fn refresh_profiles_now(&mut self) {
        if self.profile_refreshing {
            return;
        }
        self.profile_refreshing = true;
        self.profile_refresh_error.clear();
        self.push_profile_refresh_state();
        let epoch = self.profile_epoch;
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::refresh_profiles(state).await;
            let _ = tx.send(Msg::ProfilesRefreshed(epoch, res));
        });
    }

    fn push_profile_refresh_state(&mut self) {
        self.app.set_profile_refreshing(self.profile_refreshing);
        self.app
            .set_profile_refresh_error(shared(&self.profile_refresh_error));
    }

    fn on_profiles_refreshed(
        &mut self,
        epoch: u64,
        res: Result<crate::AuthStatusResponse, String>,
    ) {
        if epoch != self.profile_epoch {
            return;
        }
        self.profile_refreshing = false;
        match res {
            Ok(st) => {
                self.profile_refresh_error.clear();
                if st.signed_in || st.is_guest {
                    if st.active_profile_index != self.active_profile_index {
                        // The active profile no longer exists on the server.
                        // Follow the backend fallback and reload the new profile.
                        self.app.set_profile_menu_open(false);
                        self.apply_profile_login(&st, true);
                        let msg = self.t("Profilen blev skiftet.", "The profile was switched.");
                        self.app.set_settings_status(shared(&msg));
                    } else {
                        self.profiles = st.profiles.clone();
                        self.active_profile_index = st.active_profile_index;
                        self.publish_profiles();
                        self.account_email = st.email.clone();
                        self.account_is_guest = st.is_guest;
                        self.account_connected = st.signed_in;
                        let profile_name = st
                            .profiles
                            .iter()
                            .find(|p| p.profile_index == st.active_profile_index)
                            .map(|p| p.name.trim().to_string())
                            .unwrap_or_default();
                        self.account_profile = profile_name;
                        self.update_account_label();
                    }
                }
            }
            Err(_) => {
                self.profile_refresh_error = self.t(
                    "Kunne ikke hente profilerne. Prøv igen.",
                    "Could not refresh the profiles. Try again.",
                );
            }
        }
        self.push_profile_refresh_state();
    }

    /// Applies the signed-in or guest profile state: account card, profile
    /// list, per-profile settings and services, then reloads Home, Continue,
    /// watched keys, library and addons. `reset_first` clears all old profile
    /// data first (used by a profile switch).
    fn apply_profile_login(&mut self, st: &crate::AuthStatusResponse, reset_first: bool) {
        if reset_first {
            self.reset_session_data();
        }
        self.profiles = st.profiles.clone();
        self.active_profile_index = st.active_profile_index;
        self.publish_profiles();
        let profile_name = st
            .profiles
            .iter()
            .find(|p| p.profile_index == st.active_profile_index)
            .map(|p| p.name.trim().to_string())
            .unwrap_or_default();
        self.account_email = st.email.clone();
        self.account_is_guest = st.is_guest;
        self.account_connected = st.signed_in;
        self.account_profile = profile_name;
        // The active profile may use another language, theme or playback setup.
        let settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        let lang_en = settings.app_language.eq_ignore_ascii_case("en");
        if lang_en != self.lang_en {
            self.lang_en = lang_en;
            self.apply_all_labels();
        }
        self.update_account_label();
        self.app.set_account_lang(shared(if self.lang_en { "en" } else { "da" }));
        self.fill_settings();
        // The active profile may have its own Floppy settings.
        self.floppy_last_auto_ms = 0;
        self.floppy_syncing = false;
        self.app.set_floppy_busy(false);
        let floppy_ok = crate::floppy::floppy_enabled(&crate::bridge::state_ref().kv);
        self.app.set_floppy_connected(floppy_ok);
        self.floppy_status_src = None;
        self.floppy_conn_diag = None;
        self.floppy_diag_gen = self.floppy_diag_gen.wrapping_add(1);
        self.render_floppy_status();
        // The active profile may have its own Trakt/Simkl login.
        self.tracking_cancel
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.tracking_gen = self
            .tracking_cancel
            .load(std::sync::atomic::Ordering::Relaxed);
        self.tracking_syncing = false;
        self.track_play = None;
        self.tracking_last_auto_ms = 0;
        self.trakt_status_src = None;
        self.simkl_status_src = None;
        self.render_tracking_status();
        if st.signed_in
            && let Some(uid) = st.user_id.as_deref()
        {
            let state = crate::bridge::state_ref();
            crate::ensure_sync_account(&state.kv, uid);
        }
        // The active profile has its own Kalender sources, progress, Live TV,
        // watched keys, library and addons.
        let cal_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        self.apply_calendar_settings(&cal_settings);
        self.apply_specials_setting(&cal_settings);
        self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
        self.clear_calendar();
        self.reset_live_state();
        self.enter_page(PAGE_HOME);
        if !self.home_loading {
            self.load_home(false);
        }
        self.spawn_load_watched();
        self.load_library();
        if let Ok(list) = crate::list_addons(crate::bridge::app_state()) {
            self.set_addons(list);
        }
        if st.signed_in {
            self.spawn_cloud_addons_pull();
        }
        self.reload_search_history();
    }

    fn apply_all_labels(&mut self) {
        apply_labels(&self.app, self.lang_en);
        win::set_tray_lang(self.lang_en);
        self.bar.set_labels(player_labels(self.lang_en));
        self.banner.set_labels(player_labels(self.lang_en));
        self.bar.set_win_title(player_window_title(self.lang_en));
        self.refresh_banner_status();
        self.push_sync_state();
        self.app
            .set_account_lang(shared(if self.lang_en { "en" } else { "da" }));
        if self.home_loaded && !self.home_loading && self.home_sections.is_empty() && self.cw_cards.is_empty() {
            let body = if self.has_enabled_addons {
                self.t("Ingen indhold fundet. Tjek dine addons.", "No content found. Check your addons.")
            } else {
                self.t("Tilføj en addon for at få kataloger.", "Add an addon to get catalogs.")
            };
            self.app.global::<L>().set_home_empty_body(shared(&body));
        }
        if !self.live_catalog.channels.is_empty() {
            self.rebuild_live_channels();
            if self.live_show_guide {
                self.rebuild_live_guide(false);
            }
        }
        self.render_floppy_status();
        self.refresh_update_ui();
    }

    // ----- images -----

    // ----- page image lifetime -----

    /// Clears the search result grid and drops its images from the cache
    /// (used when a new search replaces the old results on the same page).
    fn drop_search_results(&mut self) {
        drop_grid_cache(&mut self.search_grid, &mut self.images);
        self.search_live.clear();
        self.restore_history_images();
    }

    fn drop_cw_images(&mut self, removed: &mut Vec<String>) {
        for (i, item) in self.cw_items.iter_mut().enumerate() {
            item.image = Image::default();
            self.cw_model.set_row_data(i, item.clone());
        }
        for (i, item) in self.home_cw_items.iter_mut().enumerate() {
            item.image = Image::default();
            self.home_cw_model.set_row_data(i, item.clone());
        }
        removed.extend(self.cw_urls.iter().filter_map(image_url_opt));
        removed.extend(self.home_cw_urls.iter().filter_map(image_url_opt));
    }

    fn drop_detail_images(&mut self, removed: &mut Vec<String>) {
        self.detail_grid.clear_images(removed);
        for ep in &self.detail_episodes {
            if let Some(u) = image_url_opt(&ep.thumb) {
                removed.push(u);
            }
        }
        for (i, item) in self.episodes_items.iter_mut().enumerate() {
            item.image = Image::default();
            self.episodes_model.set_row_data(i, item.clone());
        }
        for (i, (u, item)) in self.detail_cast_entries.iter_mut().enumerate() {
            if let Some(url) = image_url_opt(u) {
                removed.push(url);
            }
            item.image = Image::default();
            item.has_image = false;
            self.detail_cast_model.set_row_data(i, item.clone());
        }
        if let Some(u) = image_url_opt(&self.detail_backdrop_url) {
            removed.push(u);
        }
        self.app.set_detail_backdrop(Image::default());
    }

    fn clear_detail_images(&mut self) {
        let mut removed: Vec<String> = Vec::new();
        self.drop_detail_images(&mut removed);
        for url in removed {
            self.images.remove(&url);
        }
    }

    /// Releases the decoded posters held by `page` (the page that was just
    /// left) while keeping the card data and URLs in place.
    fn clear_page_images(&mut self, page: i32) {
        let mut removed: Vec<String> = Vec::new();
        match page {
            PAGE_HOME => {
                self.home_grid.clear_images(&mut removed);
                self.drop_cw_images(&mut removed);
            }
            PAGE_CONTINUE => self.drop_cw_images(&mut removed),
            PAGE_SEARCH => self.search_grid.clear_images(&mut removed),
            PAGE_LIBRARY => self.library_grid.clear_images(&mut removed),
            PAGE_DETAIL => self.drop_detail_images(&mut removed),
            _ => {}
        }
        // The player's next-episode thumbnail can share a URL with the page
        // being left; keep that one entry alive so the thumbnail still loads.
        let keep_thumb = self.next_thumb_url.clone();
        for url in removed {
            if keep_thumb.as_deref() == Some(url.as_str()) {
                continue;
            }
            self.images.remove(&url);
        }
    }

    fn restore_cw_images(&mut self, home_only: bool) {
        let urls: Vec<Option<String>> = if home_only {
            self.home_cw_urls.clone()
        } else {
            self.cw_urls.clone()
        };
        let frame = self.frame;
        for (i, url) in urls.iter().enumerate() {
            let Some(u) = image_url_opt(url) else {
                continue;
            };
            let image = image_lookup(
                &mut self.images,
                &mut self.pending_images,
                Some(u.as_str()),
                500,
                frame,
            );
            if image.size().width == 0 {
                continue;
            }
            if !home_only && let Some(item) = self.cw_items.get_mut(i) {
                item.image = image.clone();
                self.cw_model.set_row_data(i, item.clone());
            }
            if i < self.home_cw_items.len()
                && let Some(item) = self.home_cw_items.get_mut(i)
            {
                item.image = image;
                self.home_cw_model.set_row_data(i, item.clone());
            }
        }
    }

    fn restore_detail_images(&mut self) {
        let frame = self.frame;
        if let Some(u) = image_url_opt(&self.detail_backdrop_url) {
            let image = image_lookup(
                &mut self.images,
                &mut self.pending_images,
                Some(u.as_str()),
                1000,
                frame,
            );
            if image.size().width > 0 {
                self.app.set_detail_backdrop(image);
            }
        }
        let thumbs: Vec<Option<String>> = self
            .detail_episodes
            .iter()
            .map(|ep| ep.thumb.clone())
            .collect();
        for (i, thumb) in thumbs.iter().enumerate() {
            let Some(u) = image_url_opt(thumb) else {
                continue;
            };
            let image = image_lookup(
                &mut self.images,
                &mut self.pending_images,
                Some(u.as_str()),
                300,
                frame,
            );
            if image.size().width == 0 {
                continue;
            }
            if let Some(item) = self.episodes_items.get_mut(i) {
                item.image = image;
                self.episodes_model.set_row_data(i, item.clone());
            }
        }
        let photos: Vec<Option<String>> = self
            .detail_cast_entries
            .iter()
            .map(|(u, _)| u.clone())
            .collect();
        for (i, photo) in photos.iter().enumerate() {
            let Some(u) = image_url_opt(photo) else {
                continue;
            };
            let image = image_lookup(
                &mut self.images,
                &mut self.pending_images,
                Some(u.as_str()),
                160,
                frame,
            );
            if image.size().width == 0 {
                continue;
            }
            if let Some((_, item)) = self.detail_cast_entries.get_mut(i) {
                item.image = image;
                item.has_image = true;
                self.detail_cast_model.set_row_data(i, item.clone());
            }
        }
        restore_grid_images(
            &mut self.detail_grid,
            &mut self.images,
            &mut self.pending_images,
            frame,
        );
    }

    /// Re-requests the images the newly shown page needs. Cached images are
    /// applied at once; the others arrive through `on_image`.
    fn restore_page_images(&mut self, page: i32) {
        let frame = self.frame;
        match page {
            PAGE_HOME => {
                restore_grid_images(
                    &mut self.home_grid,
                    &mut self.images,
                    &mut self.pending_images,
                    frame,
                );
                self.restore_cw_images(true);
            }
            PAGE_CONTINUE => self.restore_cw_images(false),
            PAGE_SEARCH => {
                restore_grid_images(
                    &mut self.search_grid,
                    &mut self.images,
                    &mut self.pending_images,
                    frame,
                );
                self.restore_history_images();
            }
            PAGE_LIBRARY => {
                restore_grid_images(
                    &mut self.library_grid,
                    &mut self.images,
                    &mut self.pending_images,
                    frame,
                );
            }
            PAGE_DETAIL => self.restore_detail_images(),
            _ => {}
        }
    }

    /// Drops the cached next-episode thumbnail (the banner keeps its own
    /// reference while it is visible).
    fn clear_next_thumb(&mut self) {
        if let Some(url) = image_url_opt(&self.next_thumb_url) {
            self.images.remove(&url);
        }
        self.next_thumb_url = None;
    }

    /// Re-requests recent-search thumbnails after a page switch. A late image
    /// that arrived while another page was showing was not patched into the
    /// history cards (see `on_image`), so reload it here.
    fn restore_history_images(&mut self) {
        let frame = self.frame;
        let urls = self.history_urls.clone();
        for (i, url) in urls.iter().enumerate() {
            let Some(u) = image_url_opt(url) else {
                continue;
            };
            let image = image_lookup(
                &mut self.images,
                &mut self.pending_images,
                Some(u.as_str()),
                300,
                frame,
            );
            if image.size().width == 0 {
                continue;
            }
            if let Some(card) = self.history_cards.get_mut(i)
                && !card.has_image
            {
                card.image = image;
                card.has_image = true;
                let row = i / HISTORY_COLS.max(1);
                let col = i % HISTORY_COLS.max(1);
                if let Some(m) = self.history_rows.get(row) {
                    m.set_row_data(col, card.clone());
                }
            }
        }
    }

    /// Called from `tick`: when the page changed, release the posters of the
    /// old page and load the ones the new page needs.
    fn sync_page_images(&mut self) {
        let page = self.page;
        if page == self.images_page {
            return;
        }
        let old = self.images_page;
        self.images_page = page;
        self.clear_page_images(old);
        self.restore_page_images(page);
    }

    fn image_for(&mut self, url: Option<&str>, max_w: u32) -> Image {
        image_lookup(
            &mut self.images,
            &mut self.pending_images,
            url,
            max_w,
            self.frame,
        )
    }

    fn pump_images(&mut self) {
        while self.loading_images < 6 && !self.pending_images.is_empty() {
            let (url, max_w) = self.pending_images.pop_front().expect("pending image");
            let Some(entry) = self.images.get(&url) else {
                // The page was left before the image was fetched.
                continue;
            };
            if entry.state != 0 {
                continue;
            }
            if let Some(e) = self.images.get_mut(&url) {
                e.state = 1;
            }
            self.loading_images += 1;
            let client = self.img_client.clone();
            let tx = self.tx.clone();
            let url_clone = url.clone();
            self.rt.spawn(async move {
                let result = fetch_image(&client, &url_clone, max_w).await;
                let _ = tx.send(Msg::Image {
                    url: url_clone,
                    result,
                });
            });
        }
    }

    fn on_image(&mut self, url: &str, result: Result<ImgPayload, String>) {
        self.loading_images = self.loading_images.saturating_sub(1);
        // The page that requested the image was left and released it; drop
        // the late result instead of keeping it alive in hidden views.
        if !self.images.contains_key(url) {
            return;
        }
        let built: Option<Image> = match result {
            Ok(ImgPayload::Rgba(rgba, w, h)) if w > 0 && h > 0 && rgba.len() == (w as usize) * (h as usize) * 4 => {
                let buffer = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, w, h);
                Some(Image::from_rgba8(buffer))
            }
            Ok(ImgPayload::Svg(data)) => slint::Image::load_from_svg_data(&data).ok(),
            _ => None,
        };
        match built {
            Some(image) => {
                let frame = self.frame;
                if let Some(entry) = self.images.get_mut(url) {
                    entry.state = 2;
                    entry.image = image.clone();
                    entry.last_used = frame;
                }
                // next-episode card thumbnail
                if self.next_thumb_url.as_deref() == Some(url) {
                    self.banner.set_thumb(image.clone());
                }
                // Patch only the views of the page that is showing. The other
                // pages released their bitmaps when they were left (see
                // sync_page_images), so patching them here would keep hidden
                // images alive.
                match self.page {
                    PAGE_HOME => {
                        self.home_grid.apply_image(url, &image);
                        for (i, u) in self.home_cw_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(item) = self.home_cw_items.get_mut(i)
                            {
                                item.image = image.clone();
                                self.home_cw_model.set_row_data(i, item.clone());
                            }
                        }
                    }
                    PAGE_CONTINUE => {
                        for (i, u) in self.cw_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(item) = self.cw_items.get_mut(i)
                            {
                                item.image = image.clone();
                                self.cw_model.set_row_data(i, item.clone());
                            }
                        }
                    }
                    PAGE_SEARCH => {
                        self.search_grid.apply_image(url, &image);
                        // recent search cards
                        for (i, u) in self.history_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(card) = self.history_cards.get_mut(i)
                                && !card.has_image
                            {
                                card.image = image.clone();
                                card.has_image = true;
                                let row = i / HISTORY_COLS.max(1);
                                let col = i % HISTORY_COLS.max(1);
                                if let Some(m) = self.history_rows.get(row) {
                                    m.set_row_data(col, card.clone());
                                }
                            }
                        }
                    }
                    PAGE_LIBRARY => {
                        self.library_grid.apply_image(url, &image);
                    }
                    PAGE_DETAIL => {
                        self.detail_grid.apply_image(url, &image);
                        if self.detail_backdrop_url.as_deref() == Some(url) {
                            self.app.set_detail_backdrop(image.clone());
                        }
                        for (i, (u, item)) in self.detail_cast_entries.iter_mut().enumerate() {
                            if u.as_deref() == Some(url) && !item.has_image {
                                item.image = image.clone();
                                item.has_image = true;
                                self.detail_cast_model.set_row_data(i, item.clone());
                            }
                        }
                        for (i, ep) in self.detail_episodes.iter().enumerate() {
                            if ep.thumb.as_deref() == Some(url)
                                && let Some(item) = self.episodes_items.get_mut(i)
                            {
                                item.image = image.clone();
                                self.episodes_model.set_row_data(i, item.clone());
                            }
                        }
                    }
                    PAGE_CALENDAR => {
                        for (i, u) in self.calendar_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(item) = self.calendar_items.get_mut(i)
                            {
                                item.image = image.clone();
                                item.has_image = true;
                                self.calendar_episode_model.set_row_data(i, item.clone());
                            }
                        }
                    }
                    PAGE_LIVE => {
                        // live tv channel logos: patch the rows in place in both
                        // the channel list and the guide (keeps the ListView
                        // scroll positions and the visible programme blocks).
                        for (i, u) in self.live_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(mut item) = self.live_model.row_data(i)
                                && !item.has_image
                            {
                                item.image = image.clone();
                                item.has_image = true;
                                self.live_model.set_row_data(i, item);
                            }
                        }
                        for (i, u) in self.live_guide_urls.iter().enumerate() {
                            if u.as_deref() == Some(url)
                                && let Some(mut item) = self.live_guide_model.row_data(i)
                                && !item.has_image
                            {
                                item.image = image.clone();
                                item.has_image = true;
                                self.live_guide_model.set_row_data(i, item);
                            }
                        }
                    }
                    PAGE_ADDONS => {
                        // addon logos: rebuild the row once the logo is ready
                        if self.addon_logos.iter().any(|u| u.as_deref() == Some(url)) {
                            self.rebuild_addons();
                        }
                    }
                    _ => {}
                }
            }
            None => {
                if let Some(entry) = self.images.get_mut(url) {
                    entry.state = 3;
                }
                if matches!(self.page, PAGE_HOME | PAGE_CONTINUE) {
                    self.retry_cw_image(url);
                }
            }
        }
    }

    /// A Continue image URL failed to load (for example an episode still from
    /// Cinemeta that 404s for an unreleased/TBA episode). Switch the affected
    /// tiles to the next candidate (backdrop, then poster) so the card never
    /// stays blank while the show has artwork.
    fn retry_cw_image(&mut self, failed_url: &str) {
        let mut updates: Vec<(usize, String)> = Vec::new();
        for (pos, order) in self.cw_cards.keys().copied().enumerate() {
            if self.page == PAGE_HOME && pos >= crate::HOME_CONTINUE_LIMIT {
                continue;
            }
            if self.cw_urls.get(pos).and_then(|u| u.as_deref()) != Some(failed_url) {
                continue;
            }
            let Some(card) = self.cw_cards.get(&order) else {
                continue;
            };
            let next = cw_image_candidates(card).into_iter().find(|u| {
                u != failed_url && self.images.get(u).is_none_or(|entry| entry.state != 3)
            });
            if let Some(next) = next {
                updates.push((pos, next));
            }
        }
        for (pos, next) in updates {
            let image = self.image_for(Some(next.as_str()), 500);
            let Some(item) = self.cw_items.get_mut(pos) else {
                continue;
            };
            item.image = image;
            self.cw_model.set_row_data(pos, item.clone());
            if pos < crate::HOME_CONTINUE_LIMIT && pos < self.home_cw_items.len() {
                self.home_cw_items[pos] = item.clone();
                self.home_cw_model.set_row_data(pos, item.clone());
            }
            self.cw_urls[pos] = Some(next.clone());
            if pos < self.home_cw_urls.len() {
                self.home_cw_urls[pos] = Some(next);
            }
        }
    }

    // ----- home -----

    fn insert_previews(&mut self, sec: &SectionDto) {
        for item in &sec.items {
            let mt = if item.media_type.is_empty() {
                sec.media_type.clone()
            } else {
                item.media_type.clone()
            };
            self.previews
                .insert(format!("{}|{}", mt, item.id), item.clone());
        }
    }

    /// Catalog name in the selected UI language. Cinemeta ships English names
    /// only, so its headings are Danish in the Danish UI; other addons keep
    /// the names from their manifest.
    fn catalog_name_text(&self, key: &str, addon_name: &str, raw_name: &str) -> String {
        let (addon_id, catalog_id) = crate::catalog_key_ids(key);
        crate::localized_catalog_name(self.lang_en, addon_id, addon_name, catalog_id, raw_name)
    }

    /// Home section heading. Translated Cinemeta catalogs get the media type
    /// appended ("Populært · Film") so the movie and series rows differ.
    fn home_section_title(&self, sec: &SectionDto) -> String {
        let base = self.catalog_name_text(&sec.key, &sec.addon_name, &sec.title);
        if self.lang_en || base == sec.title.trim() {
            return sec.title.clone();
        }
        let type_label = match sec.media_type.as_str() {
            "movie" => self.t("Film", "Movie"),
            "series" => self.t("Serie", "Series"),
            _ => String::new(),
        };
        if type_label.is_empty() {
            base
        } else {
            format!("{base} · {type_label}")
        }
    }

    /// Poster columns in the Home catalog grid, from SectionView's
    /// `cols-changed` callback or an estimate from the window size until the
    /// first report arrives.
    fn home_cols_now(&self) -> usize {
        if self.home_cols > 0 {
            return self.home_cols;
        }
        let s = self.app.window().size();
        let scale = self.app.window().scale_factor().max(0.5);
        home_cols_for_window(s.width as f32 / scale)
    }

    /// `SectionView.cols` changed (for example after a resize). Only stores
    /// the value; `tick` applies it and rebuilds Home, so no model changes
    /// happen inside Slint's own layout pass.
    fn on_home_cols_changed(&mut self, cols: i32) {
        // A new SectionView can report 0 before its first layout pass.
        if cols < 1 {
            return;
        }
        let cols = cols as usize;
        if cols != self.home_cols {
            self.home_cols_pending = Some(cols);
        } else {
            self.home_cols_pending = None;
        }
    }

    fn rebuild_home(&mut self) {
        let load_images = self.page == PAGE_HOME;
        let mut sections: Vec<SectionDto> = self.home_sections.values().cloned().collect();
        sections.sort_by_key(|s| s.order);
        let cols = self.home_cols_now();
        let mut list = Vec::new();
        for sec in &sections {
            self.insert_previews(sec);
            // Fill the last grid row with extra titles from the same catalog,
            // so no empty slots appear at the right on wide windows.
            let shown = home_section_show_count(sec.items.len(), cols);
            let mut items = Vec::new();
            let mut urls = Vec::new();
            for item in sec.items.iter().take(shown) {
                let mt = if item.media_type.is_empty() {
                    sec.media_type.clone()
                } else {
                    item.media_type.clone()
                };
                let poster = url_opt(&item.poster);
                let image = if load_images {
                    self.image_for(poster.as_deref(), 300)
                } else {
                    Image::default()
                };
                let mut caption_parts: Vec<String> = Vec::new();
                if let Some(rel) = item.release_info.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    caption_parts.push(rel.to_string());
                }
                if let Some(rating) = item.imdb_rating.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    caption_parts.push(format!("★ {rating}"));
                }
                let badge = if mt == "series" {
                    self.t("Serie", "Series")
                } else {
                    String::new()
                };
                let watched = self.card_watched(&item.id);
                items.push(CardItem {
                    key: shared(&format!("m|{}|{}", mt, item.id)),
                    title: shared(&item.name),
                    caption: shared(&caption_parts.join(" · ")),
                    image,
                    progress: 0.0,
                    badge: shared(&badge),
                    watched,
                    in_library: self.library_ids.contains(&item.id),
                });
                urls.push(poster);
            }
            list.push((self.home_section_title(sec), sec.addon_name.clone(), items, urls));
        }
        let old_urls = self.home_grid.urls();
        self.home_grid.set_sections(list);
        if load_images {
            let new_urls: HashSet<String> = self.home_grid.urls().into_iter().collect();
            for url in old_urls {
                if !new_urls.contains(&url) {
                    self.images.remove(&url);
                }
            }
        }
        self.refresh_home_order();
    }

    /// Builds one Slint Continue card row from the card data and returns it
    /// with the chosen artwork URL.
    fn cw_row(&mut self, card: &CwCardDto, load_image: bool) -> (ContinueItem, Option<String>) {
        let key = cw_key(card);
        // Landscape artwork first: episode thumb and backdrop are 16:9,
        // the poster is only a last resort for the landscape card. A URL that
        // already failed (for example an episode still that 404s) is skipped
        // so the next candidate shows instead of an empty tile.
        let img_url = cw_image_candidates(card)
            .into_iter()
            .find(|u| self.images.get(u).is_none_or(|entry| entry.state != 3));
        let image = if load_image {
            self.image_for(img_url.as_deref(), 500)
        } else {
            Image::default()
        };
        let code = match (card.season, card.episode) {
            (Some(s), Some(e)) => format!("S{s}E{e}"),
            _ => String::new(),
        };
        let episode = card.episode_title.as_deref().map(str::trim).unwrap_or("");
        // An empty title marks a progress card whose metadata is still
        // loading; the tile fills in place when the update arrives.
        let title_raw = card.title.trim();
        let loading_title;
        let title = if title_raw.is_empty() {
            loading_title = self.t("Indlæser…", "Loading…");
            loading_title.as_str()
        } else {
            title_raw
        };
        let progress = match card.kind.as_str() {
            "next" | "done" => 0.0,
            _ => card.progress_percent as f32 / 100.0,
        };
        let (badge, badge_tone) = cw_badge(
            card,
            self.lang_en,
            unix_ms(),
            calendar_today(),
            card.released_ms.map(utc_day_of),
        );
        (
            ContinueItem {
                key: shared(&key),
                kind: shared(&card.kind),
                code: shared(&code),
                title: shared(title),
                episode: shared(episode),
                image,
                progress,
                badge: shared(&badge),
                badge_tone,
            },
            img_url,
        )
    }

    fn rebuild_cw(&mut self) {
        let orders: Vec<usize> = self.cw_cards.keys().copied().collect();
        let cards: Vec<CwCardDto> = self.cw_cards.values().cloned().collect();
        let mut items = Vec::new();
        let mut urls = Vec::new();
        // Only the Continue page shows all cards; Home shows the first
        // HOME_CONTINUE_LIMIT tiles. Loading 500 px artwork for all (up to
        // 300) cards while Home is showing wasted a lot of memory.
        let load_all_images = self.page == PAGE_CONTINUE;
        let load_home_images = self.page == PAGE_HOME;
        self.cw_by_key.clear();
        for (idx, card) in cards.iter().enumerate() {
            let key = cw_key(card);
            self.cw_by_key.insert(key, *orders.get(idx).unwrap_or(&idx));
            let (item, img_url) = self.cw_row(
                card,
                load_all_images || (load_home_images && idx < crate::HOME_CONTINUE_LIMIT),
            );
            items.push(item);
            urls.push(img_url);
        }
        let home_count = items.len().min(crate::HOME_CONTINUE_LIMIT);
        let home_items: Vec<ContinueItem> = items[..home_count].to_vec();
        let home_urls: Vec<Option<String>> = urls[..home_count].to_vec();
        self.cw_items = items.clone();
        self.cw_urls = urls;
        self.home_cw_items = home_items.clone();
        self.home_cw_urls = home_urls;
        self.cw_model.set_vec(items);
        self.home_cw_model.set_vec(home_items);
        self.update_continue_flags();
    }

    /// Replaces the content of one Continue slot in place (`set_row_data` on
    /// the existing row), so a late metadata update never reflows the grid.
    fn patch_cw_row(&mut self, order: usize, card: &CwCardDto) {
        let Some(pos) = self.cw_cards.keys().position(|k| *k == order) else {
            return;
        };
        if pos >= self.cw_items.len() || pos >= self.cw_urls.len() {
            return;
        }
        let old_url = self.cw_urls[pos].clone();
        let old_image = self.cw_items.get(pos).map(|item| item.image.clone());
        let load_image = self.page == PAGE_CONTINUE
            || (self.page == PAGE_HOME && pos < crate::HOME_CONTINUE_LIMIT);
        let (mut item, new_url) = self.cw_row(card, load_image);
        // Keep the previous artwork while a new URL loads, so the tile does
        // not blink to an empty background. `on_image` patches the row as
        // soon as the new image is ready.
        if let (Some(old), Some(new)) = (old_url.as_deref(), new_url.as_deref())
            && old != new
            && !self.images.get(new).is_some_and(|entry| entry.state == 2)
            && let Some(old_image) = old_image
        {
            item.image = old_image;
        }
        self.cw_items[pos] = item.clone();
        self.cw_urls[pos] = new_url.clone();
        self.cw_model.set_row_data(pos, item.clone());
        if pos < crate::HOME_CONTINUE_LIMIT && pos < self.home_cw_items.len() {
            self.home_cw_items[pos] = item.clone();
            if pos < self.home_cw_urls.len() {
                self.home_cw_urls[pos] = new_url;
            }
            self.home_cw_model.set_row_data(pos, item);
        }
    }

    /// Pulls fresh Nuvio progress (and newer official-app progress) without
    /// rebuilding Continue Watching. Called when the detail page or the
    /// streams page opens, so a position saved by another player is used
    /// before playback starts.
    fn refresh_progress_silently(&mut self) {
        let state = crate::bridge::app_state();
        self.rt.spawn(async move {
            crate::sync_progress_for_playback(state).await;
        });
    }

    fn refresh_cw(&mut self) {
        // Each refresh gets its own generation. The backend sends the list
        // layout as one snapshot (staged here and swapped in on
        // `home:continue-watching-done`) built from local data and cached
        // metadata, so slow `/meta` lookups never hold the list back. Items
        // from older refreshes are ignored.
        self.cw_gen = self.cw_gen.wrapping_add(1);
        self.cw_pending = true;
        self.cw_seeds_pending = false;
        self.cw_stage.clear();
        self.update_continue_flags();
        self.update_home_flags();
        let run_id = self.cw_gen;
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        self.rt.spawn(async move {
            let _ = crate::start_continue_watching(app, state, run_id).await;
        });
    }

    /// Clears the Continue-watching cards and cancels any in-flight refresh.
    fn clear_cw(&mut self) {
        for url in self
            .cw_urls
            .iter()
            .chain(self.home_cw_urls.iter())
            .filter_map(image_url_opt)
        {
            self.images.remove(&url);
        }
        self.cw_gen = self.cw_gen.wrapping_add(1);
        self.cw_pending = false;
        self.cw_seeds_pending = false;
        self.cw_stage.clear();
        self.cw_cards.clear();
        self.rebuild_cw();
    }

    /// Loading/empty state for the dedicated Continue page. Old cards stay
    /// visible during a refresh, so the spinner only shows when there are none.
    fn update_continue_flags(&mut self) {
        let empty = self.cw_cards.is_empty();
        let waiting = self.cw_pending || self.cw_seeds_pending;
        self.app.set_continue_loading(waiting && empty);
        self.app.set_continue_empty(!waiting && empty);
    }

    fn update_home_flags(&mut self) {
        // A staged Continue refresh or pending seed lookup counts as content
        // while it runs, so Home does not flash its empty state early.
        let cw_shown = self.home_continue_visible
            && (!self.cw_cards.is_empty() || self.cw_pending || self.cw_seeds_pending);
        let empty = self.home_loaded
            && !self.home_loading
            && self.home_sections.is_empty()
            && !cw_shown;
        self.app.set_home_loading(self.home_loading);
        self.app.set_home_empty(empty);
        self.app.set_home_status(shared(&self.home_status));
        if empty {
            let body = if self.home_all_hidden {
                self.t(
                    "Alt på Hjem er skjult. Slå sektioner til under Indstillinger → Hjem og kalender.",
                    "Everything on Home is hidden. Turn sections on in Settings → Home & calendar.",
                )
            } else if self.has_enabled_addons {
                self.t("Ingen indhold fundet. Tjek dine addons.", "No content found. Check your addons.")
            } else {
                self.t("Tilføj en addon for at få kataloger.", "Add an addon to get catalogs.")
            };
            self.app.global::<L>().set_home_empty_body(shared(&body));
        }
    }

    /// Pushes the resolved Home layout to HomeView (the backend payload
    /// owns the order, visibility and Fortsæt position).
    fn refresh_home_order(&mut self) {
        self.app.set_home_continue_visible(self.home_continue_visible);
        self.app.set_home_continue_index(self.home_continue_index);
    }

    fn load_home(&mut self, force: bool) {
        let state = crate::bridge::app_state();
        self.has_enabled_addons = crate::load_addons_inner(&state.kv)
            .unwrap_or_default()
            .iter()
            .any(|a| a.enabled);
        self.home_loading = true;
        self.home_status.clear();
        if force {
            self.home_sections.clear();
            drop_grid_cache(&mut self.home_grid, &mut self.images);
        }
        self.refresh_home_layout_settings();
        self.refresh_home_order();
        self.update_home_flags();
        self.refresh_cw();
        {
            let app = crate::bridge::app_handle();
            let state = crate::bridge::app_state();
            let tx = self.tx.clone();
            let force_arg = if force { Some(true) } else { Some(false) };
            let epoch = self.profile_epoch;
            self.rt.spawn(async move {
                let res = crate::start_home_catalogs(app, state, force_arg).await;
                let _ = tx.send(Msg::HomeAck(epoch, res));
            });
        }
    }

    fn on_home_ack(&mut self, res: Result<crate::HomeCatalogStartAck, String>) {
        match res {
            Ok(ack) => {
                let mut changed = false;
                for sec in &ack.cached_sections {
                    if let Ok(v) = serde_json::to_value(sec)
                        && let Ok(dto) = serde_json::from_value::<SectionDto>(v)
                        && !self.home_sections.contains_key(&dto.key)
                    {
                        self.home_sections.insert(dto.key.clone(), dto);
                        changed = true;
                    }
                }
                if changed {
                    self.rebuild_home();
                }
                if ack.total == 0 {
                    self.home_loading = false;
                    self.home_loaded = true;
                } else if !changed {
                    // nothing cached: keep loading state until home:done
                }
                // Cached sections may arrive after home:done (events are drained
                // before messages), so refresh the empty flag after inserting them.
                self.update_home_flags();
            }
            Err(e) => {
                self.home_loading = false;
                self.home_loaded = true;
                self.home_status = self.err(&e);
                self.update_home_flags();
            }
        }
    }

    fn on_home_section(&mut self, payload: Value) {
        let Ok(dto) = serde_json::from_value::<SectionDto>(payload) else {
            return;
        };
        self.home_sections.insert(dto.key.clone(), dto);
        self.rebuild_home();
    }

    fn on_cw_item(&mut self, payload: Value) {
        if let Ok(item) = serde_json::from_value::<CwItemDto>(payload)
            && self.cw_pending
            && item.run_id == self.cw_gen
        {
            self.cw_stage.insert(item.order, item.card);
        }
    }

    fn on_cw_done(&mut self, payload: Value) {
        let Ok(done) = serde_json::from_value::<CwDoneDto>(payload) else {
            return;
        };
        if done.run_id != self.cw_gen || !self.cw_pending {
            return;
        }
        // Swap the complete list in one step (empty when the refresh found no
        // cards). Rebuilding after every arriving card would make the grid
        // reflow and the artwork jump while the list loads. An unchanged list
        // skips the rebuild entirely, so pressing Fortsæt again never redraws
        // the cards.
        self.cw_pending = false;
        self.cw_seeds_pending = done.seeds_pending;
        let next = std::mem::take(&mut self.cw_stage);
        let changed = next != self.cw_cards;
        self.cw_cards = next;
        if changed {
            self.rebuild_cw();
        } else {
            self.update_continue_flags();
        }
        self.update_home_flags();
        if self.page == PAGE_CALENDAR {
            self.refresh_calendar(false);
        }
    }

    /// Background `/meta` result for one Continue card: patch the existing
    /// slot in place (the card key is the same; no reflow).
    fn on_cw_update(&mut self, payload: Value) {
        let Ok(upd) = serde_json::from_value::<CwUpdateDto>(payload) else {
            return;
        };
        if upd.run_id != self.cw_gen || self.cw_pending {
            return;
        }
        let key = cw_key(&upd.card);
        let Some(&order) = self.cw_by_key.get(&key) else {
            return;
        };
        let Some(old) = self.cw_cards.get(&order) else {
            return;
        };
        if old == &upd.card {
            return;
        }
        self.cw_cards.insert(order, upd.card.clone());
        self.patch_cw_row(order, &upd.card);
    }

    /// Full Continue list after background seed resolution changed it. The
    /// same slots in the same order are patched row by row; only a real
    /// membership or order change rebuilds the grid.
    fn on_cw_plan(&mut self, payload: Value) {
        let Ok(plan) = serde_json::from_value::<CwPlanDto>(payload) else {
            return;
        };
        if plan.run_id != self.cw_gen || self.cw_pending {
            return;
        }
        self.cw_seeds_pending = plan.seeds_pending;
        let mut next = BTreeMap::new();
        for item in plan.items {
            next.insert(item.order, item.card);
        }
        if next == self.cw_cards {
            self.update_continue_flags();
            self.update_home_flags();
            return;
        }
        let same_slots = self.cw_cards.len() == next.len()
            && self.cw_cards.keys().eq(next.keys())
            && self
                .cw_cards
                .values()
                .zip(next.values())
                .all(|(a, b)| cw_key(a) == cw_key(b));
        if same_slots {
            let changed: Vec<(usize, CwCardDto)> = next
                .iter()
                .filter(|(order, card)| self.cw_cards.get(order).is_none_or(|old| old != *card))
                .map(|(order, card)| (*order, card.clone()))
                .collect();
            self.cw_cards = next;
            for (order, card) in changed {
                self.patch_cw_row(order, &card);
            }
        } else {
            self.cw_cards = next;
            self.rebuild_cw();
        }
        self.update_continue_flags();
        self.update_home_flags();
        if self.page == PAGE_CALENDAR {
            self.refresh_calendar(false);
        }
    }

    /// All background seed lookups for the current snapshot are done.
    fn on_cw_settled(&mut self, payload: Value) {
        let Ok(settled) = serde_json::from_value::<CwSettledDto>(payload) else {
            return;
        };
        if settled.run_id != self.cw_gen || self.cw_pending || !self.cw_seeds_pending {
            return;
        }
        self.cw_seeds_pending = false;
        self.update_continue_flags();
        self.update_home_flags();
    }

    fn on_home_done(&mut self) {
        self.home_loading = false;
        self.home_loaded = true;
        self.update_home_flags();
    }

    // ----- calendar -----

    /// Series the user is watching: in-progress playback plus Continue cards
    /// (Next Up and caught-up series from watched history), newest first.
    fn calendar_targets(&self) -> Vec<crate::CalendarTarget> {
        fn is_series(ct: &str, season: Option<i32>, episode: Option<i32>) -> bool {
            ct.eq_ignore_ascii_case("series")
                || ct.eq_ignore_ascii_case("tv")
                || (season.is_some() && episode.is_some())
        }
        let mut watching: Vec<(i64, crate::CalendarTarget)> = Vec::new();
        for card in self.cw_cards.values() {
            if !is_series(&card.content_type, card.season, card.episode) {
                continue;
            }
            let id = card.content_id.trim();
            if id.is_empty() {
                continue;
            }
            watching.push((
                card.last_watched,
                crate::CalendarTarget {
                    content_id: id.to_string(),
                    title: card.title.clone(),
                    poster: card.poster.clone().or_else(|| card.background.clone()),
                },
            ));
        }
        for p in self.progress.values() {
            if p.position <= 0 || !is_series(&p.content_type, p.season, p.episode) {
                continue;
            }
            let id = p.content_id.trim();
            if id.is_empty() {
                continue;
            }
            watching.push((
                p.last_watched,
                crate::CalendarTarget {
                    content_id: id.to_string(),
                    title: String::new(),
                    poster: None,
                },
            ));
        }
        let library = if self.calendar_include_library {
            let state = crate::bridge::state_ref();
            crate::load_local_library_inner(&state.kv)
        } else {
            Vec::new()
        };
        build_calendar_targets(
            watching,
            &library,
            self.calendar_include_watching,
            self.calendar_include_library,
        )
    }

    /// Fetches episode schedules for the calendar. Entering the page refreshes
    /// when the series list changed or the data is older than 5 minutes; the
    /// refresh button forces a fetch. Old entries stay visible meanwhile.
    fn refresh_calendar(&mut self, force: bool) {
        let targets = self.calendar_targets();
        self.calendar_target_count = targets.len();
        let mut sig = 0xcbf2_9ce4_8422_2325u64;
        for t in &targets {
            fnv1a(&mut sig, t.content_id.as_bytes());
            fnv1a(&mut sig, &[0]);
        }
        let same_sig = self.calendar_sig == Some(sig);
        if !force {
            if self.calendar_loading && same_sig {
                return;
            }
            if self.calendar_loaded
                && same_sig
                && self.calendar_fetched_at.elapsed() < CALENDAR_REFRESH_TTL
            {
                self.rebuild_calendar();
                return;
            }
        }
        self.calendar_sig = Some(sig);
        self.calendar_gen = self.calendar_gen.wrapping_add(1);
        let run_id = self.calendar_gen;
        self.calendar_error.clear();
        if targets.is_empty() {
            self.calendar_series.clear();
            self.calendar_entries.clear();
            self.calendar_unresolved = 0;
            self.calendar_loading = false;
            self.calendar_loaded = true;
            self.calendar_fetched_at = Instant::now();
            self.rebuild_calendar();
            return;
        }
        self.calendar_loading = true;
        self.rebuild_calendar();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let result = crate::start_calendar(state, targets, force).await;
            let _ = tx.send(Msg::Calendar { run_id, result });
        });
    }

    fn on_calendar(
        &mut self,
        run_id: u64,
        result: Result<crate::CalendarPayload, String>,
    ) {
        if run_id != self.calendar_gen {
            return;
        }
        self.calendar_loading = false;
        self.calendar_loaded = true;
        self.calendar_fetched_at = Instant::now();
        match result {
            Ok(payload) => {
                self.calendar_series = payload.series;
                self.calendar_unresolved = payload.unresolved;
                self.calendar_error.clear();
            }
            Err(e) => {
                self.calendar_series.clear();
                self.calendar_unresolved = 0;
                self.calendar_error = self.err(&e);
            }
        }
        self.rebuild_calendar();
    }

    fn clear_calendar(&mut self) {
        self.calendar_gen = self.calendar_gen.wrapping_add(1);
        self.calendar_series.clear();
        self.calendar_entries.clear();
        self.calendar_loading = false;
        self.calendar_loaded = false;
        self.calendar_sig = None;
        self.calendar_target_count = 0;
        self.calendar_unresolved = 0;
        self.calendar_selected_day = 0;
        self.calendar_month = (0, 0);
        self.calendar_error.clear();
        self.calendar_items.clear();
        self.calendar_urls.clear();
        self.calendar_episode_model.set_vec(Vec::new());
        self.app
            .set_calendar_weeks(model_rc(Vec::<CalendarWeek>::new()));
        self.app.set_calendar_empty(true);
        self.app.set_calendar_loading(false);
        self.app.set_calendar_empty_text(shared(""));
        self.app.set_calendar_summary(shared(""));
        self.app.set_calendar_day_title(shared(""));
        self.app.set_calendar_day_count(shared(""));
        self.app.set_calendar_next_label(shared(""));
        self.app.set_calendar_month_label(shared(""));
    }

    fn calendar_month_bounds(&self, today: i64) -> (i32, i32) {
        let today_idx = calendar_month_of_day(today);
        let last = self
            .calendar_entries
            .iter()
            .map(|e| e.day)
            .max()
            .unwrap_or(today);
        let max_idx = (today_idx + 1).max(calendar_month_of_day(last));
        (today_idx - 1, max_idx)
    }

    fn calendar_summary(&self, today: i64) -> String {
        if self.calendar_entries.is_empty() {
            return String::new();
        }
        let series = self
            .calendar_entries
            .iter()
            .map(|e| e.content_id.as_str())
            .collect::<HashSet<_>>()
            .len();
        let upcoming = self.calendar_entries.iter().filter(|e| e.day >= today).count();
        if self.lang_en {
            let s = if series == 1 {
                "1 series".to_string()
            } else {
                format!("{series} series")
            };
            let e = if upcoming == 1 {
                "1 upcoming episode".to_string()
            } else {
                format!("{upcoming} upcoming episodes")
            };
            format!("{s} · {e}")
        } else {
            let s = if series == 1 {
                "1 serie".to_string()
            } else {
                format!("{series} serier")
            };
            let e = if upcoming == 1 {
                "1 kommende afsnit".to_string()
            } else {
                format!("{upcoming} kommende afsnit")
            };
            format!("{s} · {e}")
        }
    }

    fn rebuild_calendar(&mut self) {
        let today = calendar_today();
        let entries = build_calendar_entries(&self.calendar_series, today);
        self.calendar_entries = entries;
        if self.calendar_selected_day == 0
            || self.calendar_selected_day < today - CALENDAR_PAST_DAYS
            || self.calendar_selected_day > today + CALENDAR_FUTURE_DAYS
        {
            self.calendar_selected_day = today;
        }
        let (min_idx, max_idx) = self.calendar_month_bounds(today);
        let mut idx = calendar_month_index(self.calendar_month.0, self.calendar_month.1);
        if self.calendar_month.0 == 0 || idx < min_idx || idx > max_idx {
            idx = calendar_month_of_day(self.calendar_selected_day);
        }
        idx = idx.clamp(min_idx, max_idx);
        let (year, month) = calendar_month_from_index(idx);
        self.calendar_month = (year, month);
        let selected = self.calendar_selected_day;

        let cells = build_calendar_cells(year, month, today, selected, &self.calendar_entries);
        let weeks: Vec<CalendarWeek> = cells
            .chunks(7)
            .map(|chunk| CalendarWeek {
                cells: model_rc(chunk.to_vec()),
            })
            .collect();
        self.app.set_calendar_weeks(model_rc(weeks));
        let weekday_names: &[&str; 7] = if self.lang_en {
            &WEEKDAYS_SHORT_EN
        } else {
            &WEEKDAYS_SHORT_DA
        };
        let weekdays: Vec<SharedString> = weekday_names.iter().map(|s| shared(s)).collect();
        self.app.set_calendar_weekdays(model_rc(weekdays));
        self.app
            .set_calendar_month_label(shared(&format_month(self.lang_en, year, month)));
        self.app.set_calendar_can_prev(idx > min_idx);
        self.app.set_calendar_can_next(idx < max_idx);

        // Episodes on the selected day.
        let day_entries: Vec<CalendarEntry> = self
            .calendar_entries
            .iter()
            .filter(|e| e.day == selected)
            .cloned()
            .collect();
        let mut items = Vec::new();
        let mut urls = Vec::new();
        for e in &day_entries {
            let image = self.image_for(e.poster.as_deref(), 160);
            items.push(CalendarEpisodeItem {
                id: shared(&e.detail_id),
                series: shared(&e.series),
                code: shared(&format!("S{}E{}", e.season, e.episode)),
                episode: shared(&e.episode_title),
                image,
                has_image: e.poster.is_some(),
            });
            urls.push(e.poster.clone());
        }
        self.calendar_items = items.clone();
        self.calendar_urls = urls;
        self.calendar_episode_model.set_vec(items);

        let count = day_entries.len();
        self.app
            .set_calendar_day_title(shared(&calendar_day_title(self.lang_en, selected, today)));
        let count_text = if count > 0 {
            if self.lang_en {
                if count == 1 {
                    "1 episode".to_string()
                } else {
                    format!("{count} episodes")
                }
            } else {
                format!("{count} afsnit")
            }
        } else {
            String::new()
        };
        self.app.set_calendar_day_count(shared(&count_text));
        let next_label = if count == 0 {
            next_calendar_day(&self.calendar_entries, selected)
                .map(|d| {
                    let date = format_day_sentence(self.lang_en, d, today);
                    if self.lang_en {
                        format!("Next episode: {date}")
                    } else {
                        format!("Næste afsnit: {date}")
                    }
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.app.set_calendar_next_label(shared(&next_label));

        let empty = self.calendar_entries.is_empty();
        let empty_text = if !self.calendar_error.is_empty() {
            self.calendar_error.clone()
        } else if !self.calendar_include_watching && !self.calendar_include_library {
            self.t(
                "Både Igangværende og Bibliotek er slået fra. Slå mindst én til under Indstillinger → Hjem og kalender.",
                "Both In progress and Library are turned off. Turn at least one on in Settings → Home & calendar.",
            )
        } else if self.calendar_target_count == 0 {
            match (self.calendar_include_watching, self.calendar_include_library) {
                (true, true) => self.t(
                    "Der er ingen serier at vise endnu. Afspil et afsnit, eller tilføj serier til dit bibliotek.",
                    "There are no series to show yet. Play an episode or add series to your library.",
                ),
                (true, false) => self.t(
                    "Du er ikke i gang med nogen serier endnu. Afspil et afsnit, så vises serien her.",
                    "You are not watching any series yet. Play an episode and the series will appear here.",
                ),
                _ => self.t(
                    "Dit bibliotek har ingen serier endnu. Tilføj en serie til biblioteket.",
                    "Your library has no series yet. Add a series to your library.",
                ),
            }
        } else if self.calendar_loading {
            String::new()
        } else if self.calendar_series.is_empty() && self.calendar_unresolved > 0 {
            self.t(
                "Kunne ikke hente datoer for kommende afsnit. Tjek internetforbindelsen og dine addons, og prøv igen.",
                "Could not load air dates for your series. Check your internet connection and addons, then try again.",
            )
        } else {
            self.t(
                "Ingen kommende afsnit fundet for dine serier.",
                "No upcoming episodes found for your series.",
            )
        };
        self.app.set_calendar_empty(empty);
        self.app.set_calendar_loading(self.calendar_loading);
        self.app.set_calendar_empty_text(shared(&empty_text));
        let mut summary_text = self.calendar_summary(today);
        if self.calendar_unresolved > 0 && !self.calendar_loading {
            let note = if self.lang_en {
                if self.calendar_unresolved == 1 {
                    "1 series unavailable".to_string()
                } else {
                    format!("{} series unavailable", self.calendar_unresolved)
                }
            } else if self.calendar_unresolved == 1 {
                "1 serie kunne ikke hentes".to_string()
            } else {
                format!("{} serier kunne ikke hentes", self.calendar_unresolved)
            };
            summary_text = if summary_text.is_empty() {
                note
            } else {
                format!("{summary_text} · {note}")
            };
        }
        self.app.set_calendar_summary(shared(&summary_text));
    }

    fn calendar_step_month(&mut self, delta: i32) {
        if self.calendar_month.0 == 0 {
            return;
        }
        let today = calendar_today();
        let (min_idx, max_idx) = self.calendar_month_bounds(today);
        let current = calendar_month_index(self.calendar_month.0, self.calendar_month.1);
        let next = (current + delta).clamp(min_idx, max_idx);
        if next == current {
            return;
        }
        let (year, month) = calendar_month_from_index(next);
        self.calendar_month = (year, month);
        let today_idx = calendar_month_of_day(today);
        let first = days_from_civil(year as i64, month as i64, 1);
        self.calendar_selected_day = if next == today_idx {
            today
        } else {
            let end = first + days_in_month(year, month);
            (first..end)
                .find(|d| self.calendar_entries.iter().any(|e| e.day == *d))
                .unwrap_or(first)
        };
        self.rebuild_calendar();
    }

    fn calendar_go_today(&mut self) {
        let today = calendar_today();
        let (y, m, _) = civil_from_days(today);
        self.calendar_selected_day = today;
        self.calendar_month = (y, m);
        self.rebuild_calendar();
    }

    fn calendar_pick_day(&mut self, epoch_day: i32) {
        let today = calendar_today();
        let day = epoch_day as i64;
        if day < today - CALENDAR_PAST_DAYS || day > today + CALENDAR_FUTURE_DAYS {
            return;
        }
        let idx = calendar_month_of_day(day);
        let (min_idx, max_idx) = self.calendar_month_bounds(today);
        if idx < min_idx || idx > max_idx {
            return;
        }
        let (y, m, _) = civil_from_days(day);
        self.calendar_selected_day = day;
        self.calendar_month = (y, m);
        self.rebuild_calendar();
    }

    fn calendar_next_airing(&mut self) {
        let Some(day) = next_calendar_day(&self.calendar_entries, self.calendar_selected_day)
        else {
            return;
        };
        let (y, m, _) = civil_from_days(day);
        self.calendar_selected_day = day;
        self.calendar_month = (y, m);
        self.rebuild_calendar();
    }

    fn calendar_open(&mut self, id: &str) {
        let id = id.trim();
        if !id.is_empty() {
            self.open_detail("series", id);
        }
    }

    /// Saves one of the two Kalender source switches. The next visit to the
    /// Kalender page sees a new target signature and refetches automatically.
    fn toggle_calendar_setting(&mut self, library: bool) {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        if library {
            settings.calendar_include_library = !settings.calendar_include_library;
        } else {
            settings.calendar_include_watching = !settings.calendar_include_watching;
        }
        let watching = settings.calendar_include_watching;
        let include_library = settings.calendar_include_library;
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.calendar_include_watching = watching;
                self.calendar_include_library = include_library;
                self.app.set_calendar_include_watching(watching);
                self.app.set_calendar_include_library(include_library);
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
    }

    fn toggle_calendar_include_watching(&mut self) {
        self.toggle_calendar_setting(false);
    }

    fn toggle_calendar_include_library(&mut self) {
        self.toggle_calendar_setting(true);
    }

    /// Mirrors the active profile's Kalender source switches into `Ctl` and
    /// Slint. Called from `fill_settings`, on auth/profile changes and on
    /// sign-out so a different profile's settings never stay stale.
    fn apply_calendar_settings(&mut self, settings: &crate::DesktopSettings) {
        self.calendar_include_watching = settings.calendar_include_watching;
        self.calendar_include_library = settings.calendar_include_library;
        self.app.set_calendar_include_watching(self.calendar_include_watching);
        self.app.set_calendar_include_library(self.calendar_include_library);
    }

    /// Saves the "Vis Ekstra-sæson" switch and refreshes an open detail page.
    fn toggle_show_specials(&mut self) {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        settings.show_specials = !settings.show_specials;
        let show = settings.show_specials;
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.show_specials = show;
                self.app.set_show_specials(show);
                self.rebuild_detail_seasons();
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
    }

    /// Mirrors the profile's "Vis Ekstra-sæson" switch into `Ctl` and Slint.
    fn apply_specials_setting(&mut self, settings: &crate::DesktopSettings) {
        self.show_specials = settings.show_specials;
        self.app.set_show_specials(self.show_specials);
    }

    // ----- live tv -----

    /// Called when the Live TV page opens. Loads the saved catalog for the
    /// active profile once per session/profile and shows the channel list or
    /// the source form (when no source is saved yet).
    fn enter_live_page(&mut self) {
        if !self.live_loaded {
            self.load_live_from_store();
        } else {
            self.update_live_page();
        }
    }

    /// Loads the saved Live TV catalog and fills the source form from it.
    /// Does not start any network work.
    fn load_live_from_store(&mut self) {
        let state = crate::bridge::state_ref();
        self.live_catalog = crate::load_live_catalog(&state.kv);
        self.live_loaded = true;
        self.live_filter.clear();
        self.live_query.clear();
        self.live_show_guide = false;
        self.live_editing = false;
        self.live_loading = false;
        self.live_guide_loading = false;
        self.live_status.clear();
        self.live_status_error = false;
        self.fill_live_form();
        self.update_live_page();
    }

    /// Clears the per-profile Live TV state (sign-out / profile switch).
    fn reset_live_state(&mut self) {
        self.live_gen = self.live_gen.wrapping_add(1);
        self.live_link_gen = self.live_link_gen.wrapping_add(1);
        self.live_catalog = crate::LiveCatalog::default();
        self.live_loaded = false;
        self.live_loading = false;
        self.live_guide_loading = false;
        self.live_show_guide = false;
        self.live_editing = false;
        self.live_filter.clear();
        self.live_query.clear();
        self.live_status.clear();
        self.live_status_error = false;
        if !self.player_active {
            self.live_play = None;
        }
        self.live_urls.clear();
        self.live_visible_ids.clear();
        self.live_guide_urls.clear();
        self.live_model.set_vec(Vec::new());
        self.live_filters_model.set_vec(Vec::new());
        self.live_guide_model.set_vec(Vec::new());
        self.live_ruler_model.set_vec(Vec::new());
        self.live_guide_origin = 0;
        self.live_minute = 0;
        self.app.set_live_guide_total_w(0.0);
        self.app.set_live_guide_now_x(0.0);
        self.app.set_live_guide_now_label(shared(""));
        self.app.set_live_guide_jump(-1.0);
        self.app.set_live_guide_shift(0.0);
        self.app.set_live_has_source(false);
        self.app.set_live_show_form(false);
        self.app.set_live_loading(false);
        self.app.set_live_guide_loading(false);
        self.app.set_live_show_guide(false);
        self.app.set_live_status(shared(""));
        self.app.set_live_status_error(false);
        self.app.set_live_count_text(shared(""));
        self.app.set_live_source_badge(shared(""));
        self.app.set_live_file_name(shared(""));
        self.app.set_live_empty_text(shared(""));
        self.app.set_live_guide_empty(shared(""));
    }

    /// Mirrors the saved source fields into the source form properties.
    fn fill_live_form(&mut self) {
        let provider = match self.live_catalog.source_type.as_str() {
            "xtream" => "xtream",
            "stalker" => "stalker",
            _ => "m3u",
        };
        let file_name = if self.live_catalog.source_type == "m3u"
            && !self.live_catalog.m3u_local_name.is_empty()
            && self.live_catalog.m3u_url.is_empty()
        {
            format!(
                "{} {}",
                self.t("Fil:", "File:"),
                self.live_catalog.m3u_local_name
            )
        } else {
            String::new()
        };
        let cat = &self.live_catalog;
        self.app.set_live_url(shared(&cat.m3u_url));
        self.app.set_live_guide_url(shared(&cat.m3u_guide));
        self.app.set_live_xtream_url(shared(&cat.xtream_url));
        self.app.set_live_xtream_user(shared(&cat.xtream_user));
        self.app.set_live_xtream_pass(shared(&cat.xtream_pass));
        self.app.set_live_stalker_url(shared(&cat.stalker_url));
        self.app.set_live_stalker_mac(shared(&cat.stalker_mac));
        self.app.set_live_stalker_user(shared(&cat.stalker_user));
        self.app.set_live_stalker_pass(shared(&cat.stalker_pass));
        self.app.set_live_provider(shared(provider));
        self.app.set_live_file_name(shared(&file_name));
    }

    /// Pushes the catalog-derived state (source badge, form/list/guide switch,
    /// loading and status) to Slint and rebuilds the visible channel list.
    fn update_live_page(&mut self) {
        let has_source = !self.live_catalog.channels.is_empty();
        let badge = match self.live_catalog.source_type.as_str() {
            "m3u" => "M3U",
            "xtream" => "Xtream",
            "stalker" => "Stalker",
            _ => "",
        };
        self.app.set_live_has_source(has_source);
        self.app.set_live_source_badge(shared(badge));
        self.app.set_live_show_form(self.live_editing && has_source);
        self.app.set_live_loading(self.live_loading);
        self.app.set_live_guide_loading(self.live_guide_loading);
        self.app.set_live_show_guide(self.live_show_guide && has_source);
        self.app.set_live_status(shared(&self.live_status));
        self.app.set_live_status_error(self.live_status_error);
        self.app.set_live_search(shared(&self.live_query));
        self.rebuild_live_channels();
        if self.live_show_guide && has_source {
            self.rebuild_live_guide(true);
        }
    }

    fn set_live_status(&mut self, text: String, error: bool) {
        self.live_status = text;
        self.live_status_error = error;
        self.app.set_live_status(shared(&self.live_status));
        self.app.set_live_status_error(error);
    }

    fn save_live(&mut self) {
        let state = crate::bridge::state_ref();
        if let Err(e) = crate::save_live_catalog(&state.kv, &self.live_catalog) {
            self.set_live_status(self.err(&e), true);
        }
    }

    fn live_count_label(&self, shown: usize, total: usize) -> String {
        if shown == total {
            if total == 1 {
                self.t("1 kanal", "1 channel")
            } else {
                self.t(&format!("{total} kanaler"), &format!("{total} channels"))
            }
        } else {
            self.t(
                &format!("{shown} af {total} kanaler"),
                &format!("{shown} of {total} channels"),
            )
        }
    }

    /// "HH:MM" in local time for a unix ms timestamp (UTC fallback).
    fn live_local_hhmm(ms: i64) -> String {
        let (h, m) = win::local_clock_at(ms).unwrap_or_else(|| {
            let secs = ms.div_euclid(1000);
            let rem = secs.rem_euclid(86_400);
            ((rem / 3600) as u32, ((rem % 3600) / 60) as u32)
        });
        format!("{h:02}:{m:02}")
    }

    /// Guide programmes for a channel: matched by tvg-id/EPG id first, then
    /// by the channel name alias that XMLTV `display-name` entries provide.
    fn live_programmes_for<'a>(guide: &'a LiveGuide, ch: &LiveChannel) -> &'a [LiveProgramme] {
        let epg = ch.epg.trim();
        guide
            .get(epg)
            .filter(|l| !l.is_empty())
            .or_else(|| guide.get(ch.name.trim()).filter(|l| !l.is_empty()))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Channels shown for the active filter and search text, in playlist
    /// order (newest first for the recents filter). Shared by the channel
    /// list and the TV guide grid.
    fn live_visible_channels<'a>(
        catalog: &'a crate::LiveCatalog,
        fav_set: &HashSet<&str>,
        recent_set: &HashSet<&str>,
        filter: &str,
        query: &str,
    ) -> Vec<&'a LiveChannel> {
        let matches = |c: &LiveChannel| -> bool {
            if filter == "fav:" && !fav_set.contains(c.id.as_str()) {
                return false;
            }
            if filter == "rec:" && !recent_set.contains(c.id.as_str()) {
                return false;
            }
            if let Some(g) = filter.strip_prefix("grp:")
                && c.group.trim() != g
            {
                return false;
            }
            if !query.is_empty() {
                let name = c.name.to_lowercase();
                let group = c.group.to_lowercase();
                if !name.contains(query) && !group.contains(query) {
                    return false;
                }
            }
            true
        };
        if filter == "rec:" {
            let mut out: Vec<&LiveChannel> = Vec::new();
            for id in &catalog.recent {
                if let Some(c) = catalog.channels.iter().find(|c| &c.id == id)
                    && matches(c)
                {
                    out.push(c);
                }
            }
            out
        } else {
            catalog.channels.iter().filter(|c| matches(c)).collect()
        }
    }

    /// Elapsed fraction (0..1) of a programme at `now_ms`.
    fn live_progress(p: &LiveProgramme, now_ms: i64) -> f32 {
        let span = (p.stop - p.start).max(1) as f32;
        ((now_ms - p.start) as f32 / span).clamp(0.0, 1.0)
    }

    /// The programme on now (with a title) and the next upcoming programme
    /// with a title for a channel.
    fn live_now_next<'a>(
        guide: &'a LiveGuide,
        ch: &LiveChannel,
        now_ms: i64,
    ) -> (Option<&'a LiveProgramme>, Option<&'a LiveProgramme>) {
        let entries = Self::live_programmes_for(guide, ch);
        let now = entries
            .iter()
            .find(|p| p.start <= now_ms && now_ms < p.stop)
            .filter(|p| !p.title.trim().is_empty());
        let next = entries
            .iter()
            .find(|p| p.start > now_ms && !p.title.trim().is_empty());
        (now, next)
    }

    /// Local midnight (unix ms) of the local day that contains `ms`.
    fn live_local_midnight(ms: i64) -> i64 {
        let (h, m) = win::local_clock_at(ms).unwrap_or((0, 0));
        let mut midnight =
            ms - ((h as i64) * 3600 + (m as i64) * 60) * 1000 - ms.rem_euclid(60_000);
        // A DST change between the instant and midnight moves the local clock
        // away from 00:00; correct it once or twice.
        for _ in 0..2 {
            let (h, m) = win::local_clock_at(midnight).unwrap_or((0, 0));
            let off = ((h as i64) * 3600 + (m as i64) * 60) * 1000;
            if off == 0 {
                break;
            }
            midnight -= off;
        }
        midnight
    }

    /// Pixel position of `ms` on the guide time axis that starts at `origin`.
    fn live_guide_px(ms: i64, origin: i64) -> f32 {
        ((ms - origin) as f64 / 60_000.0 * GUIDE_PX_PER_MIN as f64) as f32
    }

    /// Block left position and width in pixels for a programme clipped to the
    /// guide span `[origin, end)`; None when it does not overlap the span or
    /// would be thinner than 4 px.
    fn live_guide_block_span(
        start: i64,
        stop: i64,
        origin: i64,
        end: i64,
    ) -> Option<(f32, f32)> {
        if stop <= start || stop <= origin || start >= end {
            return None;
        }
        let x = Self::live_guide_px(start.max(origin), origin);
        let w = Self::live_guide_px(stop.min(end), origin) - x;
        (w >= 4.0).then_some((x, w))
    }

    /// Queues a channel logo (96 px) and returns the image plus whether it is
    /// already loaded from the image cache.
    fn live_logo(&mut self, logo: &str) -> (Image, bool) {
        if logo.is_empty() {
            return (Image::default(), false);
        }
        let image = self.image_for(Some(logo), 96);
        let ready = self.images.get(logo).is_some_and(|e| e.state == 2);
        (image, ready)
    }

    /// Rebuilds the filter chips and the visible channel rows from the saved
    /// catalog plus the active filter and search text. Rows keep the playlist
    /// order (recents filter: newest first). Logos are fetched only for the
    /// first `LIVE_LOGO_LIMIT` rows and for favorites.
    fn rebuild_live_channels(&mut self) {
        let catalog = std::mem::take(&mut self.live_catalog);
        let has_source = !catalog.channels.is_empty();
        if !has_source {
            self.live_urls.clear();
            self.live_visible_ids.clear();
            self.live_model.set_vec(Vec::new());
            self.live_filters_model.set_vec(Vec::new());
            self.app.set_live_count_text(shared(""));
            self.app.set_live_empty_text(shared(""));
            self.live_catalog = catalog;
            return;
        }
        let now_ms = win::epoch_ms() as i64;
        let fav_set: HashSet<&str> = catalog.favorites.iter().map(String::as_str).collect();
        let recent_set: HashSet<&str> = catalog.recent.iter().map(String::as_str).collect();
        let query = self.live_query.trim().to_lowercase();
        let mut filter = self.live_filter.clone();

        // Filter chips: All, Favorites, Recent, then every group in the list.
        let mut filters: Vec<LiveFilterItem> = Vec::new();
        let all_label = self.t("Alle", "All");
        filters.push(LiveFilterItem {
            key: shared(""),
            label: shared(&all_label),
            active: filter.is_empty(),
        });
        if !catalog.favorites.is_empty() {
            let label = format!(
                "{} ({})",
                self.t("Favoritter", "Favorites"),
                catalog.favorites.len()
            );
            filters.push(LiveFilterItem {
                key: shared("fav:"),
                label: shared(&label),
                active: filter == "fav:",
            });
        }
        if !catalog.recent.is_empty() {
            let label = self.t("Seneste", "Recent");
            filters.push(LiveFilterItem {
                key: shared("rec:"),
                label: shared(&label),
                active: filter == "rec:",
            });
        }
        let group_set: HashSet<&str> = catalog
            .channels
            .iter()
            .map(|c| c.group.trim())
            .filter(|g| !g.is_empty())
            .collect();
        let mut groups: Vec<&str> = group_set.into_iter().collect();
        groups.sort_by_key(|g| g.to_lowercase());
        for g in groups {
            let key = format!("grp:{g}");
            filters.push(LiveFilterItem {
                key: shared(&key),
                label: shared(g),
                active: filter == key,
            });
        }
        // A filter whose chip no longer exists falls back to All.
        if !filters.iter().any(|f| f.active) {
            self.live_filter.clear();
            filter.clear();
            if let Some(first) = filters.first_mut() {
                first.active = true;
            }
        }
        self.live_filters_model.set_vec(filters);

        // Visible channels: filter, then search (name or group).
        let visible = Self::live_visible_channels(&catalog, &fav_set, &recent_set, &filter, &query);
        let numbers: HashMap<&str, usize> = catalog
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.as_str(), i + 1))
            .collect();

        let total = catalog.channels.len();
        let shown = visible.len();
        let current_id = self
            .live_play
            .as_ref()
            .filter(|_| self.player_active)
            .map(|p| p.channel_id.clone());
        let mut items: Vec<LiveChannelItem> = Vec::with_capacity(shown);
        let mut urls: Vec<Option<String>> = Vec::with_capacity(shown);
        let mut ids: Vec<String> = Vec::with_capacity(shown);
        for (i, ch) in visible.iter().enumerate() {
            let (now, next) = Self::live_now_next(&catalog.guide, ch, now_ms);
            let now_title = now.map(|p| p.title.trim()).unwrap_or("");
            let now_time = now
                .map(|p| {
                    format!(
                        "{} – {}",
                        Self::live_local_hhmm(p.start),
                        Self::live_local_hhmm(p.stop)
                    )
                })
                .unwrap_or_default();
            let progress = now.map(|p| Self::live_progress(p, now_ms)).unwrap_or(-1.0);
            let next_text = next
                .map(|p| {
                    format!(
                        "{} {}",
                        Self::live_local_hhmm(p.start),
                        p.title.trim()
                    )
                })
                .unwrap_or_default();
            let favorite = fav_set.contains(ch.id.as_str());
            let logo = ch.logo.trim();
            let want_logo = !logo.is_empty() && (favorite || i < LIVE_LOGO_LIMIT);
            let (image, has_image) = if want_logo {
                self.live_logo(logo)
            } else {
                (Image::default(), false)
            };
            let number = numbers.get(ch.id.as_str()).copied().unwrap_or(i + 1);
            items.push(LiveChannelItem {
                id: shared(&ch.id),
                name: shared(ch.name.trim()),
                number: shared(&number.to_string()),
                now_title: shared(now_title),
                now_time: shared(&now_time),
                progress,
                next: shared(&next_text),
                image,
                has_image,
                favorite,
                playing: current_id.as_deref() == Some(ch.id.as_str()),
            });
            urls.push(if want_logo {
                Some(logo.to_string())
            } else {
                None
            });
            ids.push(ch.id.clone());
        }
        self.live_urls = urls;
        self.live_visible_ids = ids;
        self.live_model.set_vec(items);
        let count = self.live_count_label(shown, total);
        self.app.set_live_count_text(shared(&count));
        let empty = self.t(
            "Ingen kanaler matcher.",
            "No channels match.",
        );
        self.app.set_live_empty_text(shared(&empty));
        self.live_minute = now_ms / 60_000;
        self.live_catalog = catalog;
    }

    /// Rebuilds the TiviMate-style TV guide grid for the channels shown by the
    /// active filter and search: a time axis from the local midnight of the
    /// current day to the end of the guide data (at least 24 hours ahead),
    /// one row per channel with a block per programme in that span.
    /// `reset` jumps the grid back to "now" (guide opened, source or guide
    /// reloaded); otherwise the visible time window stays where it is.
    fn rebuild_live_guide(&mut self, reset: bool) {
        let catalog = std::mem::take(&mut self.live_catalog);
        let now_ms = win::epoch_ms() as i64;
        let fav_set: HashSet<&str> = catalog.favorites.iter().map(String::as_str).collect();
        let recent_set: HashSet<&str> = catalog.recent.iter().map(String::as_str).collect();
        let query = self.live_query.trim().to_lowercase();
        let filter = self.live_filter.clone();
        let visible = Self::live_visible_channels(&catalog, &fav_set, &recent_set, &filter, &query);
        let numbers: HashMap<&str, usize> = catalog
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.as_str(), i + 1))
            .collect();

        // Time axis: local midnight of the current day to the end of the
        // guide data, and at least 24 hours ahead.
        let origin = Self::live_local_midnight(now_ms);
        let guide_end = catalog
            .guide
            .values()
            .flat_map(|programmes| programmes.iter())
            .map(|p| p.stop)
            .max()
            .unwrap_or(0);
        let span_end = guide_end.max(now_ms + GUIDE_MIN_FUTURE_MS);
        let span = (span_end - origin).max(GUIDE_TICK_MS);
        let end = origin + (span + GUIDE_TICK_MS - 1) / GUIDE_TICK_MS * GUIDE_TICK_MS;
        let total_w = Self::live_guide_px(end, origin);
        let now_x = Self::live_guide_px(now_ms, origin);

        // Half-hour ticks on the time ruler; full hours are emphasized.
        let mut ticks: Vec<LiveRulerTick> = Vec::new();
        let mut tick = origin;
        while tick <= end {
            let hour = win::local_clock_at(tick).is_some_and(|(_, m)| m == 0);
            ticks.push(LiveRulerTick {
                x: Self::live_guide_px(tick, origin),
                label: shared(&Self::live_local_hhmm(tick)),
                hour,
            });
            tick += GUIDE_TICK_MS;
        }
        self.live_ruler_model.set_vec(ticks);

        let current_id = self
            .live_play
            .as_ref()
            .filter(|_| self.player_active)
            .map(|p| p.channel_id.clone());
        let mut rows: Vec<LiveGuideRow> = Vec::with_capacity(visible.len());
        let mut urls: Vec<Option<String>> = Vec::with_capacity(visible.len());
        for (i, ch) in visible.iter().enumerate() {
            let mut blocks: Vec<LiveGuideBlock> = Vec::new();
            for p in Self::live_programmes_for(&catalog.guide, ch) {
                let title = p.title.trim();
                let Some((x, w)) = Self::live_guide_block_span(p.start, p.stop, origin, end) else {
                    continue;
                };
                if title.is_empty() {
                    continue;
                }
                let live = p.start <= now_ms && now_ms < p.stop;
                let desc = if !p.subtitle.trim().is_empty() {
                    p.subtitle.trim()
                } else {
                    p.desc.trim()
                };
                blocks.push(LiveGuideBlock {
                    x,
                    w,
                    title: shared(title),
                    desc: shared(desc),
                    live,
                    past: p.stop <= now_ms,
                    progress: if live {
                        Self::live_progress(p, now_ms)
                    } else {
                        -1.0
                    },
                });
            }
            let favorite = fav_set.contains(ch.id.as_str());
            let logo = ch.logo.trim();
            let want_logo = !logo.is_empty() && (favorite || i < LIVE_LOGO_LIMIT);
            let (image, has_image) = if want_logo {
                self.live_logo(logo)
            } else {
                (Image::default(), false)
            };
            let number = numbers.get(ch.id.as_str()).copied().unwrap_or(i + 1);
            rows.push(LiveGuideRow {
                key: shared(&ch.id),
                number: shared(&number.to_string()),
                channel: shared(ch.name.trim()),
                image,
                has_image,
                favorite,
                playing: current_id.as_deref() == Some(ch.id.as_str()),
                blocks: model_rc(blocks),
            });
            urls.push(if want_logo {
                Some(logo.to_string())
            } else {
                None
            });
        }
        self.live_guide_urls = urls;
        self.live_guide_model.set_vec(rows);

        let empty = if catalog.guide.is_empty() {
            self.app.global::<L>().get_live_no_guide()
        } else {
            SharedString::new()
        };
        self.app.set_live_guide_empty(empty);

        // Scroll: "Nu" and the first open put the current time near the left
        // edge; otherwise keep the visible time window when the origin moved
        // to the next day (every block moved by the same number of pixels).
        let jump = if reset { (now_x - 60.0).max(0.0) } else { -1.0 };
        let shift = if !reset && self.live_guide_origin != 0 && self.live_guide_origin != origin
        {
            Self::live_guide_px(self.live_guide_origin, origin)
        } else {
            0.0
        };
        self.live_guide_origin = origin;
        self.live_minute = now_ms / 60_000;
        self.app.set_live_guide_total_w(total_w);
        self.app.set_live_guide_now_x(now_x);
        self.app.set_live_guide_now_label(shared(&Self::live_local_hhmm(now_ms)));
        self.app.set_live_guide_jump(jump);
        self.app.set_live_guide_shift(shift);
        self.live_guide_rev = self.live_guide_rev.wrapping_add(1);
        self.app.set_live_guide_rev(self.live_guide_rev);
        self.live_catalog = catalog;
    }

    fn on_live_provider_picked(&mut self, provider: &str) {
        let provider = match provider {
            "xtream" => "xtream",
            "stalker" => "stalker",
            _ => "m3u",
        };
        self.app.set_live_provider(shared(provider));
        self.set_live_status(String::new(), false);
    }

    fn on_live_load_m3u(&mut self) {
        if self.live_loading {
            return;
        }
        let url = self.app.get_live_url().to_string();
        let guide = self.app.get_live_guide_url().to_string();
        if url.trim().is_empty() {
            self.set_live_status(
                self.t(
                    "Skriv en M3U-URL, eller vælg en M3U-fil.",
                    "Enter an M3U URL, or choose an M3U file.",
                ),
                true,
            );
            return;
        }
        self.spawn_live_load(crate::LiveSourceRequest::M3u { url, guide });
    }

    fn on_live_pick_file(&mut self) {
        if self.live_loading {
            return;
        }
        let title = self.t("Vælg M3U-fil", "Choose M3U file");
        let all = self.t("Alle filer", "All files");
        let Some(path) = win::pick_playlist_file(&title, &all) else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                self.set_live_status(
                    self.t("Kunne ikke læse filen.", "Could not read the file."),
                    true,
                );
                return;
            }
        };
        let name = std::path::Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("playlist.m3u")
            .to_string();
        let guide = self.app.get_live_guide_url().to_string();
        self.app.set_live_file_name(shared(&format!(
            "{} {name}",
            self.t("Fil:", "File:")
        )));
        self.spawn_live_load(crate::LiveSourceRequest::M3uLocal {
            name,
            text,
            guide,
        });
    }

    fn on_live_load_xtream(&mut self) {
        if self.live_loading {
            return;
        }
        let url = self.app.get_live_xtream_url().to_string();
        let user = self.app.get_live_xtream_user().to_string();
        let pass = self.app.get_live_xtream_pass().to_string();
        if url.trim().is_empty() || user.trim().is_empty() || pass.trim().is_empty() {
            self.set_live_status(
                self.t(
                    "Skriv server-URL, brugernavn og adgangskode.",
                    "Enter server URL, username and password.",
                ),
                true,
            );
            return;
        }
        let guide = if self.live_catalog.source_type == "xtream" {
            self.live_catalog.xtream_guide.clone()
        } else {
            String::new()
        };
        self.spawn_live_load(crate::LiveSourceRequest::Xtream {
            url,
            user,
            pass,
            guide,
        });
    }

    fn on_live_load_stalker(&mut self) {
        if self.live_loading {
            return;
        }
        let url = self.app.get_live_stalker_url().to_string();
        let mac = self.app.get_live_stalker_mac().to_string();
        let user = self.app.get_live_stalker_user().to_string();
        let pass = self.app.get_live_stalker_pass().to_string();
        if url.trim().is_empty() || mac.trim().is_empty() {
            self.set_live_status(
                self.t(
                    "Skriv portalens URL og MAC-adressen.",
                    "Enter the portal URL and the MAC address.",
                ),
                true,
            );
            return;
        }
        self.spawn_live_load(crate::LiveSourceRequest::Stalker {
            url,
            mac,
            user,
            pass,
        });
    }

    fn spawn_live_load(&mut self, request: crate::LiveSourceRequest) {
        self.live_gen = self.live_gen.wrapping_add(1);
        let run_id = self.live_gen;
        self.live_loading = true;
        self.live_guide_loading = false;
        self.set_live_status(String::new(), false);
        self.app.set_live_loading(true);
        self.app.set_live_guide_loading(false);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let result = crate::load_live_source(&state.kv, request).await;
            let _ = tx.send(Msg::LiveLoaded { run_id, result });
        });
    }

    fn on_live_loaded(&mut self, run_id: u64, result: Result<crate::LiveLoadResult, String>) {
        if run_id != self.live_gen {
            return;
        }
        self.live_loading = false;
        self.live_guide_loading = false;
        self.app.set_live_loading(false);
        self.app.set_live_guide_loading(false);
        match result {
            Ok(res) => {
                let guide_error = res.guide_error;
                let mut catalog = res.catalog;
                if self.live_loaded {
                    // Favorites/recents may have been toggled while the
                    // source was loading (the old list stayed usable); the UI
                    // copy wins, limited to channels that still exist.
                    let ids: HashSet<&str> =
                        catalog.channels.iter().map(|c| c.id.as_str()).collect();
                    catalog.favorites = self
                        .live_catalog
                        .favorites
                        .iter()
                        .filter(|id| ids.contains(id.as_str()))
                        .cloned()
                        .collect();
                    catalog.recent = self
                        .live_catalog
                        .recent
                        .iter()
                        .filter(|id| ids.contains(id.as_str()))
                        .cloned()
                        .collect();
                }
                self.live_catalog = catalog;
                self.live_loaded = true;
                self.live_editing = false;
                self.save_live();
                self.fill_live_form();
                let n = self.live_catalog.channels.len();
                let count = if n == 1 {
                    self.t("1 kanal indlæst.", "1 channel loaded.")
                } else {
                    self.t(
                        &format!("{n} kanaler indlæst."),
                        &format!("{n} channels loaded."),
                    )
                };
                let msg = if guide_error {
                    format!(
                        "{} {}",
                        count,
                        self.t(
                            "TV-guiden kunne ikke hentes.",
                            "The TV guide could not be fetched."
                        )
                    )
                } else {
                    count
                };
                self.set_live_status(msg, false);
                self.update_live_page();
            }
            Err(e) => {
                // Keep the previous channel list on screen.
                let msg = self.err(&e);
                self.set_live_status(msg, true);
                self.update_live_page();
            }
        }
    }

    fn on_live_refresh(&mut self) {
        if self.live_loading || self.live_catalog.channels.is_empty() {
            return;
        }
        self.live_gen = self.live_gen.wrapping_add(1);
        let run_id = self.live_gen;
        self.live_loading = true;
        self.live_guide_loading = self.live_show_guide;
        self.set_live_status(String::new(), false);
        self.app.set_live_loading(true);
        self.app.set_live_guide_loading(self.live_show_guide);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let result = crate::refresh_live_source(&state.kv).await;
            let _ = tx.send(Msg::LiveLoaded { run_id, result });
        });
    }

    fn on_live_edit_source(&mut self) {
        if self.live_catalog.channels.is_empty() {
            return;
        }
        self.live_editing = true;
        self.set_live_status(String::new(), false);
        self.fill_live_form();
        self.app.set_live_show_form(true);
    }

    fn on_live_cancel_edit(&mut self) {
        self.live_editing = false;
        self.set_live_status(String::new(), false);
        self.fill_live_form();
        self.app.set_live_show_form(false);
    }

    fn on_live_disconnect(&mut self) {
        if self.live_play.is_some() && self.player_active {
            self.close_player();
        }
        self.live_gen = self.live_gen.wrapping_add(1);
        self.live_link_gen = self.live_link_gen.wrapping_add(1);
        self.live_catalog = crate::LiveCatalog::default();
        self.live_loaded = true;
        self.live_loading = false;
        self.live_guide_loading = false;
        self.live_show_guide = false;
        self.live_editing = false;
        self.live_filter.clear();
        self.live_query.clear();
        self.set_live_status(String::new(), false);
        self.fill_live_form();
        self.save_live();
        self.update_live_page();
    }

    fn on_live_search_changed(&mut self, text: &str) {
        self.live_query = text.to_string();
        self.rebuild_live_channels();
        if self.live_show_guide {
            self.rebuild_live_guide(false);
        }
    }

    fn on_live_filter_picked(&mut self, key: &str) {
        self.live_filter = key.to_string();
        self.rebuild_live_channels();
        if self.live_show_guide {
            self.rebuild_live_guide(false);
        }
    }

    fn on_live_favorite_toggle(&mut self, id: &str) {
        if !self.live_catalog.channels.iter().any(|c| c.id == id) {
            return;
        }
        if let Some(pos) = self.live_catalog.favorites.iter().position(|f| f == id) {
            self.live_catalog.favorites.remove(pos);
        } else {
            self.live_catalog.favorites.push(id.to_string());
        }
        self.save_live();
        self.rebuild_live_channels();
        if self.live_show_guide {
            self.rebuild_live_guide(false);
            self.spawn_live_guide_if_needed();
        }
    }

    fn on_live_guide_toggle(&mut self) {
        if self.live_catalog.channels.is_empty() {
            return;
        }
        self.live_show_guide = !self.live_show_guide;
        self.app.set_live_show_guide(self.live_show_guide);
        self.set_live_status(String::new(), false);
        if self.live_show_guide {
            self.rebuild_live_guide(true);
            self.spawn_live_guide_if_needed();
        } else {
            self.rebuild_live_channels();
        }
    }

    /// Fetches the guide when a guide URL is known and no guide data is
    /// cached yet. A manual Refresh refetches source and guide together.
    fn spawn_live_guide_if_needed(&mut self) {
        if self.live_guide_loading || self.live_loading {
            return;
        }
        if self.live_catalog.guide_url.trim().is_empty() || !self.live_catalog.guide.is_empty() {
            return;
        }
        self.live_gen = self.live_gen.wrapping_add(1);
        let run_id = self.live_gen;
        self.live_guide_loading = true;
        self.app.set_live_guide_loading(true);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let result = crate::load_live_guide(&state.kv).await;
            let _ = tx.send(Msg::LiveGuide { run_id, result });
        });
    }

    fn on_live_guide(&mut self, run_id: u64, result: Result<crate::LiveCatalog, String>) {
        if run_id != self.live_gen {
            return;
        }
        self.live_guide_loading = false;
        self.app.set_live_guide_loading(false);
        match result {
            Ok(catalog) => {
                // Only the guide changed; favorites/recents/recent playback in
                // the UI stay untouched.
                self.live_catalog.guide = catalog.guide;
                self.live_catalog.guide_url = catalog.guide_url;
                self.set_live_status(String::new(), false);
            }
            Err(e) => {
                let msg = self.err(&e);
                self.set_live_status(msg, true);
            }
        }
        self.rebuild_live_channels();
        if self.live_show_guide {
            self.rebuild_live_guide(true);
        }
    }

    /// Plays a Live TV channel by id. Stalker channels ask the portal for a
    /// fresh link (`create_link`) in the background first; other channels
    /// start at once with their saved URL and headers.
    fn play_live_channel(&mut self, id: &str) {
        let Some(ch) = self
            .live_catalog
            .channels
            .iter()
            .find(|c| c.id == id)
            .cloned()
        else {
            return;
        };
        // Every play click invalidates a pending Stalker link reply, so a
        // slow reply for an earlier channel cannot hijack playback.
        self.live_link_gen = self.live_link_gen.wrapping_add(1);
        let run_id = self.live_link_gen;
        let is_stalker =
            self.live_catalog.source_type == "stalker" && !ch.stalker_command.trim().is_empty();
        if is_stalker {
            let channel_id = ch.id.clone();
            let state = crate::bridge::app_state();
            let tx = self.tx.clone();
            self.rt.spawn(async move {
                let result = crate::live_play_link(&state.kv, &channel_id).await;
                let _ = tx.send(Msg::LiveLink {
                    run_id,
                    channel_id,
                    result,
                });
            });
            return;
        }
        let headers = ch.headers.clone();
        let url = ch.url.clone();
        self.begin_live_play(ch, url, headers);
    }

    fn on_live_link(
        &mut self,
        run_id: u64,
        channel_id: String,
        result: Result<(String, HashMap<String, String>), String>,
    ) {
        if run_id != self.live_link_gen {
            return;
        }
        let Some(ch) = self
            .live_catalog
            .channels
            .iter()
            .find(|c| c.id == channel_id)
            .cloned()
        else {
            return;
        };
        match result {
            Ok((url, headers)) => self.begin_live_play(ch, url, headers),
            Err(e) => {
                let msg = self.err(&e);
                self.set_live_status(msg, true);
            }
        }
    }

    /// Starts live playback in the embedded player. Closes a movie/series
    /// playback first; switching between live channels keeps the bar open.
    /// Live playback never saves progress, looks up subtitles or IntroDB and
    /// never shows the next-episode card. `Ctl::play` stays `None`.
    fn begin_live_play(
        &mut self,
        channel: LiveChannel,
        url: String,
        headers: HashMap<String, String>,
    ) {
        if url.trim().is_empty() {
            self.set_live_status(
                self.t(
                    "Kanalen har ingen stream-URL.",
                    "The channel has no stream URL.",
                ),
                true,
            );
            return;
        }
        if self.player_active && self.live_play.is_none() {
            self.close_player();
        }
        let switching_live = self.player_active;
        if switching_live {
            self.floppy_finish_playback();
            self.tracking_finish_playback();
            self.player_menu = 0;
            self.bar.set_menu(0);
            win::set_bar_menu_open(false);
            win::release_subclass();
        }
        if self.main_hwnd == 0 {
            self.main_hwnd = win::hwnd_from_window(self.app.window());
            if self.main_hwnd != 0 {
                MAIN_HWND.store(self.main_hwnd, std::sync::atomic::Ordering::SeqCst);
                win::install_shell_hook(self.main_hwnd, self.tx.clone());
            }
        }
        let (video_w, video_h) = win::client_geometry(self.main_hwnd)
            .map(|(_, _, w, h)| (w.max(16), h.max(16)))
            .unwrap_or_else(|| {
                let s = self.app.window().size();
                (s.width.max(16), s.height.max(16))
            });
        self.last_main_size = (video_w, video_h);
        self.last_video_rect = (0, 0, video_w, video_h);
        let headers_opt = if headers.is_empty() {
            None
        } else {
            Some(headers)
        };
        let res = crate::player_play_native(
            url,
            headers_opt.clone(),
            None,
            false,
            true,
            None,
            self.main_hwnd,
            video_w,
            video_h,
        );
        match res {
            Ok(mode) if mode.starts_with("embedded") => {
                let delay_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
                // No episode/series state during live playback.
                self.play = None;
                self.play_target = None;
                self.active_source = None;
                self.next_ep = None;
                self.clear_next_thumb();
                self.next_released = None;
                self.next_aired = true;
                self.next_dismissed = false;
                self.current_binge_group = None;
                self.cancel_next_flow(true);
                self.hide_banner();
                self.clear_still_watching();
                self.bar.set_has_next(false);
                self.reset_sources_state();
                self.floppy_play = None;
                self.track_play = None;
                self.streams_from_page = PAGE_LIVE;
                self.streams_from_detail = false;
                self.live_play = Some(LivePlayInfo {
                    channel_id: channel.id.clone(),
                });
                self.player_active = true;
                self.player_paused = false;
                self.player_buffering = false;
                self.player_loading = true;
                self.player_ended = false;
                self.player_pos = 0.0;
                self.player_dur = 0.0;
                self.player_buffered = 0.0;
                self.player_volume = 100.0;
                self.player_speed = 1.0;
                self.player_audio.clear();
                self.player_subs.clear();
                self.addon_subs.clear();
                self.addon_subs_loading = false;
                self.external_sub_selected = None;
                self.sub_lang_key.clear();
                self.active_play_headers = headers_opt;
                self.subs_gen = self.subs_gen.wrapping_add(1);
                self.sub_delay_ms = 0;
                let _ = crate::player_set_subtitle_delay(crate::bridge::app_state(), 0);
                self.bar.set_sub_delay_text(shared("0.0 s"));
                self.reset_sub_sync();
                // Audio delay follows the same "remember" setting as VOD.
                self.audio_delay_ms = if delay_settings.remember_audio_delay {
                    delay_settings.audio_delay_ms.clamp(-60_000, 60_000)
                } else {
                    0
                };
                let _ = crate::player_set_audio_delay(
                    crate::bridge::app_state(),
                    self.audio_delay_ms,
                );
                self.bar
                    .set_audio_delay_text(shared(&format_sub_delay(self.audio_delay_ms)));
                self.skip_segments.clear();
                self.skip_auto_done.clear();
                self.skip_gen = self.skip_gen.wrapping_add(1);
                self.skip_text.clear();
                self.bar.set_skip_text(shared(""));
                self.player_chapters.clear();
                self.bar.set_chapters(model_rc(Vec::<ChapterItem>::new()));
                self.next_auto_triggered = false;
                self.next_auto_pending = false;
                self.player_menu = 0;
                self.bar_visible = false;
                self.inactive_bar = false;
                self.bar_hover_seen = false;
                self.last_bar_geom = (0, 0, 0, 0);
                self.last_progress_sync = Instant::now();
                let title = channel.name.trim().to_string();
                let group = channel.group.trim().to_string();
                let line2 = if group.is_empty() {
                    self.t("Live TV", "Live TV")
                } else {
                    group
                };
                crate::media_set_metadata(
                    crate::bridge::app_state(),
                    title.clone(),
                    line2.clone(),
                );
                self.bar.set_live(true);
                self.bar.set_title_text(shared(&title));
                self.bar.set_line2_text(shared(&line2));
                self.bar
                    .set_status_text(shared(&self.t("Indlæser…", "Loading…")));
                self.bar.set_paused(false);
                self.bar.set_position(0.0);
                self.bar.set_duration(0.0);
                self.bar.set_pos_text(shared(""));
                self.bar.set_dur_text(shared(""));
                self.bar.set_volume(1.0);
                self.bar.set_vol_text(shared("100%"));
                self.player_resize_mode =
                    crate::player::normalize_resize_mode(&delay_settings.resize_mode).to_string();
                self.bar.set_speed_text(shared("1x"));
                self.sync_bar_models();
                self.bar.set_menu(0);
                self.bar.set_dragging(false);
                self.bar.set_drag_fraction(0.0);
                self.last_pos_secs = 0;
                self.last_dur_secs = 0;
                // Hold-to-speed is a VOD gesture: in live mode a click on the
                // video is a plain pause toggle.
                win::set_hold_to_speed(false);
                if let Some(child) = crate::player_child_hwnd() {
                    self.video_host_hwnd = child;
                    self.last_child_scan_ms = 0;
                    win::install_subclass(child, self.tx.clone());
                }
                let _ = self.bar.window().show();
                self.bar_visible = true;
                let bar_h = win::hwnd_from_window(self.bar.window());
                win::hook_bar_window(bar_h, self.tx.clone());
                win::set_player_active(true);
                self.layout_bar(true, None);
                crate::player_focus_video();
                win::touch();
                self.last_activity_seen = win::last_activity_ms();
                // Remember this channel under Recents (newest first).
                let id = channel.id.clone();
                self.live_catalog.recent.retain(|r| r != &id);
                self.live_catalog.recent.insert(0, id);
                self.live_catalog.recent.truncate(LIVE_RECENT_MAX);
                self.save_live();
                if self.page == PAGE_LIVE {
                    self.rebuild_live_channels();
                    if self.live_show_guide {
                        self.rebuild_live_guide(false);
                    }
                }
                self.set_live_status(String::new(), false);
            }
            Ok(_) => {
                let msg = self.t(
                    "Åbnet i ekstern afspiller.",
                    "Opened in external player.",
                );
                self.set_live_status(msg, false);
            }
            Err(e) => {
                if switching_live {
                    // The channel switch failed: close the dead live session.
                    self.close_player();
                }
                let msg = self.err(&e);
                self.set_live_status(msg, true);
            }
        }
    }

    /// Channel up/down in the live player: zaps through the currently visible
    /// channel list (filter + search order), wrapping at the ends.
    fn zap_live_channel(&mut self, delta: i32) {
        let Some(cur) = self
            .live_play
            .as_ref()
            .map(|p| p.channel_id.clone())
        else {
            return;
        };
        let list: Vec<String> = if self.live_visible_ids.contains(&cur) {
            self.live_visible_ids.clone()
        } else {
            self.live_catalog.channels.iter().map(|c| c.id.clone()).collect()
        };
        if list.len() < 2 {
            return;
        }
        let Some(pos) = list.iter().position(|id| id == &cur) else {
            return;
        };
        let n = list.len() as i32;
        let next = list[((pos as i32 + delta).rem_euclid(n)) as usize].clone();
        if next != cur {
            self.play_live_channel(&next);
        }
    }

    // ----- app update (GitHub releases) -----

    fn spawn_update_check(&mut self) {
        if self.update_checking || self.update_busy {
            return;
        }
        self.update_checking = true;
        self.update_retry_at_ms = 0;
        self.update_error = None;
        self.update_dismissed = false;
        self.refresh_update_ui();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::check_app_update().await;
            let _ = tx.send(Msg::UpdateChecked(res));
        });
    }

    fn on_update_checked(&mut self, res: Result<crate::updater::AppUpdateInfo, String>) {
        self.update_checking = false;
        match res {
            Ok(info) => {
                self.update_error = None;
                self.update_info = Some(info);
            }
            Err(e) => {
                self.update_error = Some(e);
                // Try again later while the login page is showing (tick): a
                // launch without network must not hide the update bar forever.
                self.update_retry_at_ms = win::epoch_ms().saturating_add(UPDATE_RETRY_MS);
            }
        }
        self.refresh_update_ui();
    }

    fn install_update(&mut self) {
        if self.update_busy || self.update_checking {
            return;
        }
        let Some(info) = self.update_info.as_ref() else {
            return;
        };
        if !info.update_available || !info.can_self_install {
            return;
        }
        let Some(asset_url) = info.asset_url.clone() else {
            return;
        };
        let asset_size = info.asset_size;
        self.update_busy = true;
        self.update_progress = 0.0;
        self.update_error = None;
        self.update_dismissed = false;
        self.refresh_update_ui();
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::install_app_update(app, state, asset_url, asset_size).await;
            let _ = tx.send(Msg::UpdateInstalled(res));
        });
    }

    fn on_update_installed(&mut self, res: Result<(), String>) {
        match res {
            Ok(()) => {
                self.update_progress = 100.0;
                self.update_error = None;
            }
            Err(e) => {
                self.update_busy = false;
                self.update_error = Some(e);
            }
        }
        self.refresh_update_ui();
    }

    fn on_update_progress(&mut self, payload: Value) {
        if !self.update_busy {
            return;
        }
        if let Some(percent) = payload.get("percent").and_then(Value::as_f64) {
            self.update_progress = percent.clamp(0.0, 100.0) as f32;
            self.refresh_update_ui();
        }
    }

    fn dismiss_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_dismissed = true;
        self.refresh_update_ui();
    }

    fn refresh_update_ui(&mut self) {
        let updates_enabled = crate::updater::app_updates_enabled();
        let info = self.update_info.as_ref();
        let available = updates_enabled && info.is_some_and(|i| i.update_available);
        let latest = info
            .map(|i| i.latest_version.clone())
            .unwrap_or_default();
        let can_install = available
            && info.is_some_and(|i| i.can_self_install)
            && !self.update_busy
            && !self.update_checking;
        let visible = (available && !self.update_dismissed) || self.update_busy;
        let pct = self.update_progress.round().clamp(0.0, 100.0) as i32;
        let download_status = if self.update_progress > 0.0 {
            self.t(
                &format!("Henter opdatering… {pct} %"),
                &format!("Downloading update… {pct} %"),
            )
        } else {
            self.t("Henter opdatering…", "Downloading update…")
        };
        let title = if available {
            self.t(
                &format!("Ny version {latest} er klar"),
                &format!("Version {latest} is ready"),
            )
        } else {
            String::new()
        };
        let banner_status = if self.update_busy {
            download_status.clone()
        } else if available && self.update_error.is_some() {
            self.t(
                "Opdateringen kunne ikke hentes. Prøv igen.",
                "The update could not be downloaded. Try again.",
            )
        } else if available && !info.is_some_and(|i| i.can_self_install) {
            self.t(
                &format!("Hent version {latest} på GitHub."),
                &format!("Download version {latest} on GitHub."),
            )
        } else {
            String::new()
        };
        let settings_status = if !updates_enabled {
            self.t(
                "Automatiske opdateringer er slået fra.",
                "Automatic updates are disabled.",
            )
        } else if self.update_busy {
            download_status
        } else if self.update_error.is_some() {
            if available {
                self.t(
                    "Opdateringen kunne ikke hentes. Prøv igen.",
                    "The update could not be downloaded. Try again.",
                )
            } else {
                self.t(
                    "Kunne ikke tjekke for opdateringer.",
                    "Could not check for updates.",
                )
            }
        } else if available {
            if info.is_some_and(|i| i.can_self_install) {
                self.t(
                    &format!("Ny version {latest} er klar."),
                    &format!("Version {latest} is ready."),
                )
            } else {
                self.t(
                    &format!("Ny version {latest} er klar. Hent den på GitHub."),
                    &format!("Version {latest} is ready. Download it on GitHub."),
                )
            }
        } else if self.update_checking {
            self.t("Tjekker for opdatering…", "Checking for updates…")
        } else if self.update_info.is_some() {
            self.t(
                "Du har den nyeste version.",
                "You have the latest version.",
            )
        } else {
            String::new()
        };
        self.app.set_update_banner_visible(visible);
        self.app.set_update_enabled(updates_enabled);
        self.app.set_update_busy(self.update_busy);
        self.app.set_update_progress(self.update_progress);
        self.app.set_update_can_install(can_install);
        self.app.set_update_title_text(shared(&title));
        self.app.set_update_banner_status(shared(&banner_status));
        self.app.set_update_status(shared(&settings_status));
    }

    // ----- auth / account -----

    fn spawn_auth_status(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::get_auth_status(state).await;
            let _ = tx.send(Msg::Auth(res));
        });
    }

    fn reset_session_data(&mut self) {
        self.profile_epoch = self.profile_epoch.wrapping_add(1);
        self.profile_refreshing = false;
        self.profile_refresh_error.clear();
        self.app.set_profile_refreshing(false);
        self.app.set_profile_refresh_error(shared(""));
        crate::bridge::state_ref()
            .home_catalog_gen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.stop_history_backfill();
        self.search_seq = self.search_seq.wrapping_add(1);
        self.search_query_active.clear();
        self.search_sections_seen = 0;
        self.search_status.clear();
        self.app.set_search_status(shared(""));
        self.home_sections.clear();
        self.home_loading = false;
        self.home_loaded = false;
        self.home_status.clear();
        self.home_grid.clear();
        self.images.clear();
        self.pending_images.clear();
        self.loading_images = 0;
        self.images_page = PAGE_LOGIN;
        self.app.set_detail_backdrop(Image::default());
        self.clear_cw();
        self.clear_calendar();
        self.reset_live_state();
        let cal_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        self.apply_calendar_settings(&cal_settings);
        self.apply_specials_setting(&cal_settings);
        self.search_grid.clear();
        self.search_live.clear();
        self.library_items.clear();
        self.library_ids.clear();
        self.library_grid.clear();
        self.library_query.clear();
        self.library_sort = "added".to_string();
        self.app.set_library_query(shared(""));
        self.app.set_library_sort(shared("added"));
        self.app.set_library_searching(false);
        self.app.set_library_summary(shared(""));
        self.watched.clear();
        self.progress.clear();
        self.previews.clear();
        self.detail = None;
        self.detail_req = None;
        self.cancel_active_streams_search();
        self.streams.clear();
        self.streams_model.set_vec(Vec::new());
        self.streams_cats_model.set_vec(Vec::new());
        self.streams_filter = "";
        self.streams_ctx = None;
        self.streams_dirty = false;
        self.nav_hist.clear();
        self.nav_idx = 0;
        self.nav_silent = false;
        // Signed out (or no valid session): drop the account card state.
        self.account_email = None;
        self.account_is_guest = false;
        self.account_connected = false;
        self.account_profile.clear();
        self.account_label.clear();
        self.account_text.clear();
        self.app.set_is_guest(false);
        self.app.set_sign_out_busy(false);
        self.app.set_account_connected(false);
        self.app.set_account_server(shared(""));
        self.app.set_account_label(shared(""));
        self.app.set_account_text(shared(""));
        self.profiles.clear();
        self.active_profile_index = 0;
        self.publish_profiles();
        self.app.set_profile_menu_open(false);
        self.floppy_play = None;
        self.track_play = None;
        self.tracking_cancel
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.tracking_gen = self
            .tracking_cancel
            .load(std::sync::atomic::Ordering::Relaxed);
        self.tracking_syncing = false;
        self.tracking_last_auto_ms = 0;
        self.trakt_status_src = None;
        self.simkl_status_src = None;
        self.floppy_syncing = false;
        self.floppy_status_src = None;
        self.floppy_conn_diag = None;
        self.floppy_diag_gen = self.floppy_diag_gen.wrapping_add(1);
        self.app.set_floppy_busy(false);
        self.app.set_floppy_connected(false);
        self.render_floppy_status();
    }

    fn on_auth(&mut self, res: Result<crate::AuthStatusResponse, String>) {
        self.app.set_login_busy(false);
        match res {
            Ok(st) => {
                if st.signed_in || st.is_guest {
                    self.login_error_src = None;
                    self.app.set_login_error(shared(""));
                    self.apply_profile_login(&st, false);
                } else {
                    self.reset_session_data();
                    self.page = PAGE_LOGIN;
                    self.app.set_page(PAGE_LOGIN);
                    self.login_status_src = None;
                    self.app.set_login_status(shared(""));
                }
            }
            Err(e) => {
                self.account_connected = false;
                self.app.set_account_connected(false);
                self.app.set_account_server(shared(""));
                self.login_status_src = None;
                self.login_error_src = Some(LoginErr::Backend(e));
                self.render_login_status();
                self.render_login_error();
            }
        }
    }

    fn enter_page(&mut self, page: i32) {
        let silent = std::mem::take(&mut self.nav_silent);
        if !silent {
            self.nav_push(page);
        }
        self.apply_page(page);
    }

    fn cancel_active_streams_search(&mut self) {
        let old_gen = self.streams_gen;
        self.streams_gen = self.streams_gen.wrapping_add(1);
        crate::cancel_stream_search(old_gen);
    }

    fn apply_page(&mut self, page: i32) {
        if self.page == PAGE_STREAMS && page != PAGE_STREAMS {
            self.cancel_active_streams_search();
        }
        self.page = page;
        self.app.set_page(page);
        match page {
            PAGE_HOME => {
                if !self.home_loaded && !self.home_loading {
                    self.load_home(false);
                } else if !self.home_loading {
                    self.refresh_cw();
                }
            }
            PAGE_CONTINUE => self.refresh_cw(),
            PAGE_CALENDAR => self.refresh_calendar(false),
            PAGE_LIVE => self.enter_live_page(),
            PAGE_SEARCH => self.start_history_backfill(),
            PAGE_LIBRARY => self.load_library(),
            PAGE_SETTINGS => self.fill_settings(),
            PAGE_ADDONS => self.load_addons(),
            _ => {}
        }
    }

    // ----- page history (mouse back/forward buttons) -----

    fn nav_push(&mut self, page: i32) {
        if self.nav_hist.get(self.nav_idx).copied() == Some(page) {
            return;
        }
        if self.nav_idx + 1 < self.nav_hist.len() {
            self.nav_hist.truncate(self.nav_idx + 1);
        }
        self.nav_hist.push(page);
        if self.nav_hist.len() > 50 {
            let drop = self.nav_hist.len() - 50;
            self.nav_hist.drain(0..drop);
        }
        self.nav_idx = self.nav_hist.len().saturating_sub(1);
    }

    fn nav_can_show(&self, page: i32) -> bool {
        match page {
            PAGE_DETAIL => self.detail.is_some() || self.detail_req.is_some(),
            PAGE_STREAMS => self.streams_ctx.is_some(),
            _ => true,
        }
    }

    fn nav_show(&mut self, page: i32) {
        match page {
            PAGE_DETAIL => {
                if self.page == PAGE_STREAMS {
                    self.cancel_active_streams_search();
                }
                self.page = PAGE_DETAIL;
                self.app.set_page(PAGE_DETAIL);
                self.apply_detail_season();
                self.refresh_detail_flags();
            }
            PAGE_STREAMS => {
                self.page = PAGE_STREAMS;
                self.app.set_page(PAGE_STREAMS);
                self.app.set_streams_status(shared(&self.streams_status));
                self.app.set_streams_loading(self.streams_loading);
                if self.streams_loading {
                    // Leaving the page cancels a running search; start it
                    // again so the list cannot stay on a dead spinner.
                    self.restart_streams_search();
                }
            }
            _ => {
                self.nav_silent = true;
                self.enter_page(page);
            }
        }
    }

    fn nav_go(&mut self, delta: i32) {
        let len = self.nav_hist.len() as i32;
        if len == 0 {
            return;
        }
        let mut idx = self.nav_idx as i32 + delta;
        while idx >= 0 && idx < len {
            let page = self.nav_hist[idx as usize];
            if self.nav_can_show(page) {
                self.nav_idx = idx as usize;
                self.nav_show(page);
                return;
            }
            idx += delta;
        }
    }

    fn nav_back(&mut self) {
        if self.player_active {
            self.close_player();
            return;
        }
        self.nav_go(-1);
    }

    fn nav_forward(&mut self) {
        if self.player_active {
            return;
        }
        self.nav_go(1);
    }

    fn nav_back_or(&mut self, fallback: i32) {
        if self.nav_idx > 0 {
            self.nav_back();
        } else {
            self.enter_page(fallback);
        }
    }

    fn on_nav(&mut self, action: NavAction) {
        match action {
            NavAction::Back => self.nav_back(),
            NavAction::Forward => self.nav_forward(),
            NavAction::Shortcut(n) => self.shortcut(n),
        }
    }

    /// Asks the next tick to focus the search field. The tick runs after Slint
    /// has created the SearchView, so the focus also works when Ctrl+F comes
    /// from another page.
    fn focus_search(&mut self) {
        self.search_focus_pending = true;
    }

    /// Keyboard shortcuts from the main window: Ctrl+1..6 switch page
    /// (Hjem, Søg, Bibliotek, Fortsæt, Kalender, Indstillinger) and Ctrl+F
    /// opens Search with the field focused.
    fn shortcut(&mut self, n: u8) {
        if self.player_active || self.page == PAGE_LOGIN {
            return;
        }
        let (page, focus_search) = match n {
            1 => (PAGE_HOME, false),
            2 => (PAGE_SEARCH, true),
            3 => (PAGE_LIBRARY, false),
            4 => (PAGE_CONTINUE, false),
            5 => (PAGE_CALENDAR, false),
            6 => (PAGE_SETTINGS, false),
            _ => return,
        };
        self.enter_page(page);
        if focus_search {
            self.focus_search();
        }
    }

    fn spawn_load_watched(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let epoch = self.profile_epoch;
        self.rt.spawn(async move {
            let res = crate::list_watched_keys(state).await;
            let _ = tx.send(Msg::WatchedKeys(epoch, res));
        });
    }

    fn spawn_cloud_addons_pull(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let epoch = self.profile_epoch;
        self.rt.spawn(async move {
            if let Ok(Some(list)) = crate::sync_addons_from_cloud(state).await {
                let _ = tx.send(Msg::Addons(epoch, Ok(list)));
            }
        });
    }

    fn on_watched_keys(&mut self, res: Result<Vec<String>, String>) {
        if let Ok(keys) = res {
            let next: HashSet<String> = keys.into_iter().collect();
            let changed = next != self.watched;
            self.watched = next;
            let times =
                crate::load_watched_times_inner(&crate::bridge::state_ref().kv).unwrap_or_default();
            let times_sig = crate::watched_times_sig(&times);
            let times_changed = times_sig != self.watched_times_sig;
            self.watched_times_sig = times_sig;
            self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
            self.refresh_detail_flags();
            if self.detail.is_some() {
                self.refresh_detail_episode_watched();
            }
            if changed {
                self.refresh_watched_cards();
            }
            // Watched history feeds Next Up / finished cards: rebuild Continue
            // when the keys or their timestamps changed.
            if changed || times_changed {
                self.refresh_cw();
            }
        }
    }

    /// Updates the watched check on the open season's episode rows in place,
    /// so the episode list keeps its scroll position.
    fn refresh_detail_episode_watched(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        for (i, ep) in self.detail_episodes.iter().enumerate() {
            let watched = self.watched.contains(&crate::watched_key(
                &d.content_id,
                Some(ep.season),
                Some(ep.episode),
            ));
            if let Some(item) = self.episodes_items.get_mut(i)
                && item.watched != watched
            {
                item.watched = watched;
                self.episodes_model.set_row_data(i, item.clone());
            }
        }
    }

    fn card_watched(&self, content_id: &str) -> bool {
        self.watched
            .contains(&crate::watched_key(content_id, None, None))
    }

    /// Updates the watched check on the card grids in place (keeps scroll).
    fn refresh_watched_cards(&mut self) {
        self.home_grid.set_watched(&self.watched);
        self.library_grid.set_watched(&self.watched);
        self.search_grid.set_watched(&self.watched);
    }

    /// Updates the library flag on the card grids in place, so the context
    /// menus stay right after a title is added or removed.
    fn refresh_library_cards(&mut self) {
        self.home_grid.set_in_library(&self.library_ids);
        self.search_grid.set_in_library(&self.library_ids);
        self.library_grid.set_in_library(&self.library_ids);
        self.detail_grid.set_in_library(&self.library_ids);
    }

    // ----- search -----

    fn load_search_history(&self) -> Vec<HistoryEntry> {
        let raw = crate::bridge::state_ref()
            .kv
            .namespace("search_history")
            .get_string("queries_json")
            .ok()
            .flatten()
            .unwrap_or_default();
        // Current format: [{"q": "...", "img": "poster url"}]. Older installs
        // stored a plain list of query strings.
        if let Ok(list) = serde_json::from_str::<Vec<HistoryEntry>>(&raw) {
            return list
                .into_iter()
                .filter(|e| !e.query.trim().is_empty())
                .collect();
        }
        serde_json::from_str::<Vec<String>>(&raw)
            .unwrap_or_default()
            .into_iter()
            .map(|query| HistoryEntry {
                query,
                image_url: None,
            })
            .collect()
    }

    fn save_search_history(&self, list: &[HistoryEntry]) {
        let json = serde_json::to_string(list).unwrap_or_else(|_| "[]".to_string());
        let _ = crate::bridge::state_ref()
            .kv
            .namespace("search_history")
            .put_string("queries_json", Some(&json));
    }

    /// Rebuilds the recent-search cards (newest first) from the stored list.
    fn reload_search_history(&mut self) {
        let entries = self.load_search_history();
        let cards: Vec<HistoryCardItem> = entries
            .iter()
            .map(|e| {
                let image = self.image_for(e.image_url.as_deref(), 300);
                let has_image = e
                    .image_url
                    .as_deref()
                    .and_then(|u| self.images.get(u))
                    .map(|im| im.state == 2)
                    .unwrap_or(false);
                HistoryCardItem {
                    query: shared(&e.query),
                    image,
                    has_image,
                }
            })
            .collect();
        self.history_urls = entries.iter().map(|e| e.image_url.clone()).collect();
        self.set_history_cards(cards);
    }

    fn set_history_cards(&mut self, cards: Vec<HistoryCardItem>) {
        let mut rows = Vec::new();
        self.history_rows.clear();
        for chunk in cards.chunks(HISTORY_COLS.max(1)) {
            let m = Rc::new(VecModel::from(chunk.to_vec()));
            rows.push(HistoryCardRow {
                cards: ModelRc::from(m.clone()),
            });
            self.history_rows.push(m);
        }
        self.history_cards = cards;
        self.app.set_search_history(model_rc(rows));
    }

    fn remember_search(&mut self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        let mut list = self.load_search_history();
        // Re-running a query keeps its poster so the card does not blank out.
        let mut image_url = None;
        if let Some(pos) = list.iter().position(|x| x.query.eq_ignore_ascii_case(q)) {
            image_url = list.remove(pos).image_url;
        }
        list.insert(
            0,
            HistoryEntry {
                query: q.to_string(),
                image_url,
            },
        );
        list.truncate(HISTORY_MAX);
        self.save_search_history(&list);
        self.reload_search_history();
    }

    /// Stores the first poster of a finished search on its history entry, so
    /// the recent-search card gets a picture.
    fn set_history_image(&mut self, query: &str, url: &str) {
        let mut list = self.load_search_history();
        let Some(entry) = list.iter_mut().find(|e| e.query.eq_ignore_ascii_case(query)) else {
            return;
        };
        if entry.image_url.as_deref() == Some(url) {
            return;
        }
        entry.image_url = Some(url.to_string());
        self.save_search_history(&list);
        self.reload_search_history();
    }

    fn on_search_history_picked(&mut self, q: &str) {
        self.app.set_search_query(shared(q));
        self.submit_search();
    }

    fn on_search_history_clear(&mut self) {
        self.stop_history_backfill();
        self.save_search_history(&[]);
        self.reload_search_history();
    }

    fn on_search_history_removed(&mut self, q: &str) {
        let q = q.trim();
        let mut list = self.load_search_history();
        let before = list.len();
        list.retain(|e| !e.query.eq_ignore_ascii_case(q));
        if list.len() != before {
            self.save_search_history(&list);
            self.reload_search_history();
        }
    }

    /// Looks up a poster for stored searches that have none yet (entries saved
    /// before pictures existed). Runs one search at a time while the search
    /// page is idle.
    fn start_history_backfill(&mut self) {
        if self.backfill_active.is_some() || self.page != PAGE_SEARCH {
            return;
        }
        if !self.app.get_search_query().trim().is_empty() {
            return;
        }
        self.backfill_queue = self
            .load_search_history()
            .into_iter()
            .filter(|e| {
                e.image_url.is_none() && !self.backfill_tried.contains(&e.query.to_lowercase())
            })
            .map(|e| e.query)
            .collect();
        self.next_history_backfill();
    }

    fn next_history_backfill(&mut self) {
        if self.backfill_active.is_some() {
            return;
        }
        let Some(query) = self.backfill_queue.first().cloned() else {
            return;
        };
        self.backfill_queue.remove(0);
        if self.backfill_tried.contains(&query.to_lowercase()) {
            self.next_history_backfill();
            return;
        }
        self.search_seq += 1;
        let seq = self.search_seq;
        self.backfill_active = Some((seq, query.clone()));
        self.backfill_poster = None;
        let state = crate::bridge::app_state();
        let app = crate::bridge::app_handle();
        self.rt.spawn(async move {
            let _ = crate::start_addon_search(app, state, query, seq).await;
        });
    }

    /// Ends the running poster lookup and ignores the rest of its events, so
    /// they never reach the visible search results.
    fn finish_history_backfill(&mut self) {
        if self.backfill_active.take().is_some() {
            self.search_seq += 1;
        }
        self.backfill_poster = None;
    }

    fn stop_history_backfill(&mut self) {
        self.finish_history_backfill();
        self.backfill_queue.clear();
    }

    fn on_search_query_changed(&mut self, q: &str) {
        if !q.trim().is_empty() {
            return;
        }
        if self.search_seq == 0 && self.search_sections_seen == 0 {
            return;
        }
        // Query cleared: drop old results so the recent-search list shows.
        self.search_seq += 1;
        self.search_sections_seen = 0;
        self.drop_search_results();
        self.search_status.clear();
        self.app.set_search_status(shared(""));
        self.start_history_backfill();
    }

    fn submit_search(&mut self) {
        let query = self.app.get_search_query().to_string().trim().to_string();
        if query.is_empty() {
            return;
        }
        self.remember_search(&query);
        self.stop_history_backfill();
        self.search_query_active = query.clone();
        self.search_poster_best = None;
        self.search_seq += 1;
        self.search_sections_seen = 0;
        self.drop_search_results();
        self.search_status = self.t("Søger…", "Searching…");
        self.app.set_search_status(shared(&self.search_status));
        let state = crate::bridge::app_state();
        let app = crate::bridge::app_handle();
        let tx = self.tx.clone();
        let seq = self.search_seq;
        self.rt.spawn(async move {
            let res = crate::start_addon_search(app, state, query, seq)
                .await
                .map(|a| a.total);
            let _ = tx.send(Msg::SearchAck { seq, result: res });
        });
    }

    fn on_search_ack(&mut self, seq: u64, res: Result<usize, String>) {
        if seq != self.search_seq {
            return;
        }
        match res {
            Ok(total) => {
                if total == 0 {
                    self.search_status = self.t(
                        "Ingen addons understøtter søgning.",
                        "No addons support search.",
                    );
                    self.app.set_search_status(shared(&self.search_status));
                }
            }
            Err(e) => {
                self.search_status = self.err(&e);
                self.app.set_search_status(shared(&self.search_status));
            }
        }
    }

    /// Adds one search result section to the grid. Titles and badges follow the
    /// selected language, so this is also used when the language changes.
    fn push_search_section(&mut self, sec: &SectionDto) {
        let load_images = self.page == PAGE_SEARCH;
        let mut items = Vec::new();
        let mut urls = Vec::new();
        for item in &sec.items {
            let mt = if item.media_type.is_empty() {
                sec.media_type.clone()
            } else {
                item.media_type.clone()
            };
            let poster = url_opt(&item.poster);
            let image = if load_images {
                self.image_for(poster.as_deref(), 300)
            } else {
                Image::default()
            };
            let mut caption_parts: Vec<String> = Vec::new();
            if let Some(rel) = item.release_info.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                caption_parts.push(rel.to_string());
            }
            if let Some(r) = item.imdb_rating.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                caption_parts.push(format!("★ {r}"));
            }
            let badge = if mt == "series" {
                self.t("Serie", "Series")
            } else {
                String::new()
            };
            let watched = self.card_watched(&item.id);
            items.push(CardItem {
                key: shared(&format!("m|{}|{}", mt, item.id)),
                title: shared(&item.name),
                caption: shared(&caption_parts.join(" · ")),
                image,
                progress: 0.0,
                badge: shared(&badge),
                watched,
                in_library: self.library_ids.contains(&item.id),
            });
            urls.push(poster);
        }
        let subtitle = sec.addon_name.clone();
        let raw_title = sec.title.clone();
        let (base_raw, type_label) = if let Some(base) = raw_title.strip_suffix(" - Movies") {
            (base, Some(self.t("Film", "Movies")))
        } else if let Some(base) = raw_title.strip_suffix(" - Series") {
            (base, Some(self.t("Serier", "Series")))
        } else {
            (raw_title.as_str(), None)
        };
        let base = self.catalog_name_text(&sec.key, &sec.addon_name, base_raw);
        let title = match type_label {
            Some(label) => format!("{base} - {label}"),
            None => base,
        };
        self.search_grid.push_section(title, subtitle, items, urls);
    }

    /// Rebuilds the shown search results after a language change.
    fn rebuild_search(&mut self) {
        if self.search_live.is_empty() {
            return;
        }
        drop_grid_cache(&mut self.search_grid, &mut self.images);
        let live = self.search_live.clone();
        for sec in &live {
            self.push_search_section(sec);
        }
    }

    fn on_search_section(&mut self, payload: Value) {
        let Ok(ev) = serde_json::from_value::<SearchSectionDto>(payload) else {
            return;
        };
        if let Some((bseq, bquery)) = self.backfill_active.clone()
            && ev.seq == bseq
        {
            if let Some(poster) = section_poster(&ev.section) {
                let order = ev.section.order;
                if self
                    .backfill_poster
                    .as_ref()
                    .is_none_or(|(best, _)| order < *best)
                {
                    self.backfill_poster = Some((order, poster));
                }
                if order == 0 {
                    // First catalog of the first addon answered.
                    let poster = self.backfill_poster.take().map(|(_, u)| u);
                    self.finish_history_backfill();
                    self.backfill_tried.insert(bquery.to_lowercase());
                    if let Some(poster) = poster {
                        self.set_history_image(&bquery, &poster);
                    }
                    self.next_history_backfill();
                }
            }
            return;
        }
        if ev.seq != self.search_seq {
            return;
        }
        if let Some(poster) = section_poster(&ev.section) {
            let order = ev.section.order;
            if self
                .search_poster_best
                .as_ref()
                .is_none_or(|(best, _)| order < *best)
            {
                self.search_poster_best = Some((order, poster.clone()));
                let query = self.search_query_active.clone();
                self.set_history_image(&query, &poster);
            }
        }
        self.insert_previews(&ev.section);
        self.push_search_section(&ev.section);
        self.search_live.push(ev.section);
        self.search_sections_seen += 1;
        self.search_status.clear();
        self.app.set_search_status(shared(""));
    }

    fn on_search_done(&mut self, payload: Value) {
        let Ok(ev) = serde_json::from_value::<SearchDoneDto>(payload) else {
            return;
        };
        if let Some((bseq, bquery)) = self.backfill_active.clone()
            && ev.seq == bseq
        {
            let poster = self.backfill_poster.take().map(|(_, u)| u);
            self.finish_history_backfill();
            self.backfill_tried.insert(bquery.to_lowercase());
            if let Some(poster) = poster {
                self.set_history_image(&bquery, &poster);
            }
            self.next_history_backfill();
            return;
        }
        if ev.seq != self.search_seq {
            return;
        }
        if self.search_sections_seen == 0 && ev.total > 0 {
            self.search_status = self.t("Ingen resultater.", "No results.");
            self.app.set_search_status(shared(&self.search_status));
        }
    }

    // ----- library -----

    fn load_library_local(&mut self) {
        let state = crate::bridge::app_state();
        self.library_items = crate::load_local_library_inner(&state.kv);
        self.library_ids.clear();
        for item in &self.library_items {
            if let Some(id) = item
                .get("content_id")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())
            {
                self.library_ids.insert(id.to_string());
            }
        }
        self.rebuild_library();
        self.refresh_library_cards();
    }

    fn load_library(&mut self) {
        self.load_library_local();
        self.library_loading = true;
        self.library_status.clear();
        self.app.set_library_loading(true);
        self.app.set_library_status(shared(""));
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let epoch = self.profile_epoch;
        self.rt.spawn(async move {
            let res = crate::pull_account_library(state).await;
            let _ = tx.send(Msg::LibraryPulled(epoch, res));
        });
    }

    fn on_library_pulled(&mut self, res: Result<Vec<Value>, String>) {
        self.library_loading = false;
        self.app.set_library_loading(false);
        match res {
            Ok(items) => {
                self.library_items = items;
                self.library_ids.clear();
                for item in &self.library_items {
                    if let Some(id) = item
                        .get("content_id")
                        .or_else(|| item.get("id"))
                        .and_then(|v| v.as_str())
                    {
                        self.library_ids.insert(id.to_string());
                    }
                }
                self.rebuild_library();
                self.refresh_library_cards();
                self.refresh_detail_flags();
                // New library series may change the Kalender targets.
                if self.calendar_include_library {
                    if self.page == PAGE_CALENDAR {
                        self.refresh_calendar(false);
                    } else {
                        self.calendar_sig = None;
                    }
                }
            }
            Err(e) => {
                self.library_status = self.err(&e);
                self.app.set_library_status(shared(&self.library_status));
            }
        }
    }

    fn on_library_query_changed(&mut self, q: &str) {
        self.library_query = q.to_string();
        self.app.set_library_searching(!q.trim().is_empty());
        if !self.library_status.is_empty() {
            self.library_status.clear();
            self.app.set_library_status(shared(""));
        }
        self.rebuild_library();
    }

    fn pick_library_sort(&mut self, key: &str) {
        let sort = normalize_library_sort(key);
        self.library_sort = sort.to_string();
        self.app.set_library_sort(shared(sort));
        self.rebuild_library();
    }

    fn rebuild_library(&mut self) {
        let load_images = self.page == PAGE_LIBRARY;
        let items = self.library_items.clone();
        let query = self.library_query.trim().to_lowercase();
        let sort_key = normalize_library_sort(&self.library_sort);
        type LibEntry = (String, CardItem, Option<String>, Option<i32>, Option<f64>);
        let mut movies: Vec<LibEntry> = Vec::new();
        let mut series: Vec<LibEntry> = Vec::new();
        for item in &items {
            let id = item
                .get("content_id")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() {
                continue;
            }
            let ctype = item
                .get("content_type")
                .or_else(|| item.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("movie")
                .to_string();
            let title = item
                .get("title")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_string();
            let title_lower = title.to_lowercase();
            if !library_matches_query(&title_lower, &query) {
                continue;
            }
            let year = item
                .get("release_info")
                .or_else(|| item.get("releaseInfo"))
                .or_else(|| item.get("year"))
                .and_then(|v| {
                    v.as_i64()
                        .map(|y| y as i32)
                        .or_else(|| v.as_str().and_then(parse_year))
                });
            let rating = parse_rating(
                item.get("imdb_rating")
                    .or_else(|| item.get("imdbRating"))
                    .or_else(|| item.get("rating")),
            );
            let poster = item
                .get("poster")
                .or_else(|| item.get("poster_url"))
                .or_else(|| item.get("image"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty());
            let image = if load_images {
                self.image_for(poster.as_deref(), 300)
            } else {
                Image::default()
            };
            let is_series = ctype == "series" || ctype == "tv";
            let watched = self.card_watched(&id);
            let card = CardItem {
                key: shared(&format!(
                    "m|{}|{}",
                    if is_series { "series" } else { "movie" },
                    id
                )),
                title: shared(&title),
                caption: shared(&library_card_caption(rating, year)),
                image,
                progress: 0.0,
                badge: SharedString::default(),
                watched,
                in_library: true,
            };
            let entry = (danish_sort_key(&title_lower), card, poster, year, rating);
            if is_series {
                series.push(entry);
            } else {
                movies.push(entry);
            }
        }
        let sort_entries = |entries: &mut Vec<LibEntry>| match sort_key {
            "title" => entries.sort_by(|a, b| a.0.cmp(&b.0)),
            "year" => entries.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0))),
            "rating" => entries.sort_by(|a, b| {
                b.4.partial_cmp(&a.4)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            }),
            _ => {}
        };
        sort_entries(&mut movies);
        sort_entries(&mut series);
        let total = items.len();
        let shown = movies.len() + series.len();
        let summary = if total == 0 {
            String::new()
        } else if query.is_empty() {
            let noun = if total == 1 {
                self.t("titel", "title")
            } else {
                self.t("titler", "titles")
            };
            format!("{total} {noun}")
        } else {
            format!(
                "{} {} {} {total}",
                self.t("Viser", "Showing"),
                shown,
                self.t("af", "of")
            )
        };
        self.app.set_library_summary(shared(&summary));
        let mut list = Vec::new();
        for (label_da, label_en, mut entries) in [
            ("Film", "Movies", movies),
            ("Serier", "Series", series),
        ] {
            if entries.is_empty() {
                continue;
            }
            let urls = entries.iter().map(|(_, _, u, _, _)| u.clone()).collect();
            let cards = entries.drain(..).map(|(_, c, _, _, _)| c).collect();
            list.push((self.t(label_da, label_en), String::new(), cards, urls));
        }
        let old_urls = self.library_grid.urls();
        self.library_grid.set_sections(list);
        if load_images {
            let new_urls: HashSet<String> = self.library_grid.urls().into_iter().collect();
            for url in old_urls {
                if !new_urls.contains(&url) {
                    self.images.remove(&url);
                }
            }
        }
    }

    // ----- detail -----

    fn resume_secs(&self, content_id: &str, season: Option<i32>, episode: Option<i32>) -> Option<f64> {
        let key = progress_key_for(content_id, season, episode);
        let entry = self.progress.get(&key)?;
        if entry.position <= 5000 || entry.duration <= 0 {
            return None;
        }
        let ratio = entry.position as f64 / entry.duration as f64;
        if ratio >= crate::CONTINUE_COMPLETE_FRACTION {
            return None;
        }
        Some(entry.position as f64 / 1000.0)
    }

    fn series_resume(&self, d: &DetailData) -> Option<f64> {
        let mut best: Option<(i64, f64)> = None;
        for season in &d.seasons {
            for ep in &season.episodes {
                if self.watched.contains(&crate::watched_key(
                    &d.content_id,
                    Some(ep.season),
                    Some(ep.episode),
                )) {
                    continue;
                }
                let key = progress_key_for(&d.content_id, Some(ep.season), Some(ep.episode));
                if let Some(entry) = self.progress.get(&key)
                    && entry.position > 5000
                    && entry.duration > 0
                {
                    let ratio = entry.position as f64 / entry.duration as f64;
                    if ratio < crate::CONTINUE_COMPLETE_FRACTION {
                        let secs = entry.position as f64 / 1000.0;
                        if best.map(|(t, _)| entry.last_watched > t).unwrap_or(true) {
                            best = Some((entry.last_watched, secs));
                        }
                    }
                }
            }
        }
        best.map(|(_, secs)| secs)
    }

    /// Where playback continues on the detail page: the episode (if series)
    /// and the seconds left of the saved entry.
    fn detail_resume_target(&self, d: &DetailData) -> Option<(Option<(i32, i32)>, f64)> {
        if d.is_series {
            let mut best: Option<(i64, i32, i32, f64)> = None;
            for season in &d.seasons {
                for ep in &season.episodes {
                    if self.watched.contains(&crate::watched_key(
                        &d.content_id,
                        Some(ep.season),
                        Some(ep.episode),
                    )) {
                        continue;
                    }
                    let key = progress_key_for(&d.content_id, Some(ep.season), Some(ep.episode));
                    if let Some(entry) = self.progress.get(&key)
                        && entry.position > 5000
                        && entry.duration > 0
                    {
                        let ratio = entry.position as f64 / entry.duration as f64;
                        if ratio < crate::CONTINUE_COMPLETE_FRACTION
                            && best.map(|(t, ..)| entry.last_watched > t).unwrap_or(true)
                        {
                            let remaining = (entry.duration - entry.position).max(0) as f64 / 1000.0;
                            best = Some((entry.last_watched, ep.season, ep.episode, remaining));
                        }
                    }
                }
            }
            best.map(|(_, s, e, rem)| (Some((s, e)), rem))
        } else {
            let key = progress_key_for(&d.content_id, None, None);
            let entry = self.progress.get(&key)?;
            if entry.position <= 5000 || entry.duration <= 0 {
                return None;
            }
            let ratio = entry.position as f64 / entry.duration as f64;
            if ratio >= crate::CONTINUE_COMPLETE_FRACTION {
                return None;
            }
            let remaining = (entry.duration - entry.position).max(0) as f64 / 1000.0;
            Some((None, remaining))
        }
    }

    fn refresh_detail_flags(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let in_lib = self.library_ids.contains(&d.content_id);
        let wk = crate::watched_key(&d.content_id, None, None);
        let is_watched = self.watched.contains(&wk);
        let play_label = if d.is_series {
            let has_eps = d.seasons.iter().any(|s| !s.episodes.is_empty());
            if !has_eps {
                String::new()
            } else if let Some(secs) = self.series_resume(&d) {
                format!("{} {}", self.t("Fortsæt", "Resume"), fmt_time(secs))
            } else {
                self.t("Afspil", "Play")
            }
        } else if let Some(secs) = self.resume_secs(&d.content_id, None, None) {
            format!("{} {}", self.t("Fortsæt", "Resume"), fmt_time(secs))
        } else {
            self.t("Afspil", "Play")
        };
        self.app.set_detail_play_text(shared(&play_label));
        self.app.set_detail_library_text(shared(&if in_lib {
            self.t("I bibliotek", "In library")
        } else {
            self.t("Tilføj til bibliotek", "Add to library")
        }));
        self.app.set_detail_watched_text(shared(&if is_watched {
            self.t("Markér uset", "Mark unwatched")
        } else {
            self.t("Markér set", "Mark watched")
        }));
        self.app.set_detail_in_library(in_lib);
        self.app.set_detail_is_watched(is_watched);
        let progress_text = self
            .detail_resume_target(&d)
            .map(|(ep, remaining_secs)| {
                let left = cw_time_left_label((remaining_secs / 60.0).ceil() as i64, self.lang_en);
                match ep {
                    Some((s, e)) => format!("{} S{s}E{e} · {left}", self.t("Fortsæt", "Resume")),
                    None => format!("{} · {left}", self.t("Fortsæt", "Resume")),
                }
            })
            .unwrap_or_default();
        self.app.set_detail_progress_text(shared(&progress_text));
    }

    fn open_detail(&mut self, media_type: &str, id: &str) {
        let media_type = if media_type.is_empty() {
            "movie".to_string()
        } else {
            media_type.to_string()
        };
        let id = id.to_string();
        self.detail = None;
        self.detail_meta = None;
        self.detail_req = Some((media_type.clone(), id.clone()));
        self.detail_busy = true;
        self.detail_status.clear();
        self.detail_return_page = match self.page {
            PAGE_HOME | PAGE_SEARCH | PAGE_LIBRARY | PAGE_CONTINUE | PAGE_CALENDAR => self.page,
            _ => PAGE_HOME,
        };
        self.app.set_detail_busy(true);
        self.app.set_detail_status(shared(""));
        self.app.set_detail_episodes_loading(false);
        // Drop the previous title's images (also when moving from one detail
        // page to another) before the new ones load.
        self.clear_detail_images();
        self.clear_detail_extras();
        self.app.set_detail_seasons(model_rc(Vec::<SharedString>::new()));
        self.app.set_detail_season_index(0);
        self.detail_season = 0;
        self.detail_episodes.clear();
        self.episodes_items.clear();
        self.episodes_model.set_vec(Vec::new());
        self.detail_backdrop_url = None;
        let preview = self
            .previews
            .get(&format!("{}|{}", media_type, id))
            .cloned();
        if let Some(p) = &preview {
            self.app.set_detail_title(shared(&p.name));
            let mut meta_parts: Vec<String> = Vec::new();
            if let Some(rel) = p.release_info.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                meta_parts.push(rel.to_string());
            }
            if let Some(r) = p.imdb_rating.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                meta_parts.push(format!("★ {r}"));
            }
            if !p.genres.is_empty() {
                meta_parts.push(p.genres.join(", "));
            }
            self.app.set_detail_meta(shared(&meta_parts.join(" · ")));
            self.app
                .set_detail_overview(shared(p.description.as_deref().unwrap_or("")));
            let bg = url_opt(&p.banner).or_else(|| url_opt(&p.poster));
            let image = self.image_for(bg.as_deref(), 1000);
            self.detail_backdrop_url = bg;
            self.app.set_detail_backdrop(image);
            self.app
                .set_detail_is_series(media_type == "series" || media_type == "tv");
        } else {
            self.app.set_detail_title(shared(&id));
            self.app.set_detail_meta(shared(""));
            self.app.set_detail_overview(shared(""));
            self.app.set_detail_backdrop(Image::default());
            self.app.set_detail_is_series(false);
        }
        self.refresh_detail_flags();
        if self.page == PAGE_STREAMS {
            self.cancel_active_streams_search();
        }
        self.nav_push(PAGE_DETAIL);
        self.page = PAGE_DETAIL;
        self.app.set_page(PAGE_DETAIL);
        self.refresh_progress_silently();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let (mt, idv) = (media_type.clone(), id.clone());
        self.rt.spawn(async move {
            let res = crate::fetch_meta_details(state, mt.clone(), idv.clone()).await;
            let _ = tx.send(Msg::Detail(mt, idv, res));
        });
    }

    fn on_detail(&mut self, mt: String, id: String, res: Result<Value, String>) {
        if self.detail_req.as_ref() != Some(&(mt.clone(), id.clone())) {
            return;
        }
        self.detail_busy = false;
        self.app.set_detail_busy(false);
        match res {
            Ok(meta) => self.apply_detail(&mt, &id, &meta),
            Err(e) => {
                self.detail_status = self.err(&e);
                self.app.set_detail_status(shared(&self.detail_status));
            }
        }
    }

    fn apply_detail(&mut self, mt: &str, id: &str, meta: &Value) {
        let preview = self
            .previews
            .get(&format!("{}|{}", mt, id))
            .cloned();
        let title = vstr(meta, &["name", "title"])
            .or_else(|| preview.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| id.to_string());
        let bg = vstr(meta, &["background", "banner"])
            .or_else(|| preview.as_ref().and_then(|p| p.banner.clone()));
        let backdrop_url = url_opt(&bg);
        let image = if self.page == PAGE_DETAIL {
            self.image_for(backdrop_url.as_deref(), 1000)
        } else {
            Image::default()
        };
        self.detail_backdrop_url = backdrop_url;
        self.app.set_detail_backdrop(image);
        let overview = vstr(meta, &["description", "overview"])
            .or_else(|| preview.as_ref().and_then(|p| p.description.clone()))
            .unwrap_or_default();
        let release_info = vstr(meta, &["releaseInfo", "release_info"])
            .or_else(|| preview.as_ref().and_then(|p| p.release_info.clone()));
        let rating = vstr(meta, &["imdbRating", "imdb_rating"])
            .or_else(|| preview.as_ref().and_then(|p| p.imdb_rating.clone()));
        let runtime = vstr(meta, &["runtime"]);
        let genres: Vec<String> = meta
            .get("genres")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|g| {
                        g.as_str().map(str::to_string).or_else(|| {
                            g.get("name")
                                .and_then(|n| n.as_str())
                                .map(str::to_string)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let meta_type = meta
            .get("type")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(mt)
            .to_string();
        let videos = meta
            .get("videos")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let parsed_seasons = parse_episode_groups(id, &videos);
        let is_series = meta_type != "movie" || !parsed_seasons.is_empty();
        let seasons = detail_visible_seasons(parsed_seasons, self.show_specials);
        let imdb = vstr(meta, &["imdb_id", "imdbId"]);
        let tmdb = tmdb_from_id(id).or_else(|| vstr(meta, &["tmdb_id", "tmdbId"]));
        let play_id = if id.starts_with("tmdb:") {
            imdb.clone().unwrap_or_else(|| id.to_string())
        } else {
            id.to_string()
        };
        let mut meta_parts: Vec<String> = Vec::new();
        if let Some(r) = release_info {
            meta_parts.push(r);
        }
        if let Some(r) = rating {
            meta_parts.push(format!("★ {r}"));
        }
        if !genres.is_empty() {
            meta_parts.push(genres.join(", "));
        }
        if let Some(r) = runtime {
            meta_parts.push(r);
        }
        let meta_line = meta_parts.join(" · ");
        self.app.set_detail_title(shared(&title));
        self.app.set_detail_meta(shared(&meta_line));
        self.app.set_detail_overview(shared(&overview));
        self.app.set_detail_is_series(is_series);
        let data = DetailData {
            content_id: id.to_string(),
            media_type: meta_type,
            play_id,
            tmdb_id: tmdb,
            is_series,
            title,
            backdrop_url: self.detail_backdrop_url.clone(),
            seasons,
        };
        self.detail = Some(data);
        self.detail_meta = Some(meta.clone());
        self.show_detail_seasons(None);
        self.apply_detail_extras(id, meta, is_series);
        self.prefetch_detail_play_target();
    }

    /// Pre-fetches the streams the Play button would start on the open detail
    /// page (the movie, or the episode Play would pick), so the stream list
    /// opens at once. The backend skips it when the result is already cached.
    fn prefetch_detail_play_target(&self) {
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        if d.is_series {
            if let Some(ep) = self.detail_play_episode(d) {
                self.prefetch_streams(
                    &d.media_type,
                    &ep.id,
                    d.tmdb_id.as_deref(),
                    Some(ep.season),
                    Some(ep.episode),
                );
            }
        } else {
            self.prefetch_streams(
                &d.media_type,
                &d.play_id,
                d.tmdb_id.as_deref(),
                None,
                None,
            );
        }
    }

    /// Resets the extra detail sections (facts, ratings, cast, trailers,
    /// similar titles) when another title is opened.
    fn clear_detail_extras(&mut self) {
        self.detail_tab = 0;
        self.app.set_detail_tab(0);
        for (u, _) in &self.detail_cast_entries {
            if let Some(url) = image_url_opt(u) {
                self.images.remove(&url);
            }
        }
        self.detail_cast_entries.clear();
        self.detail_cast_model.set_vec(Vec::new());
        drop_grid_cache(&mut self.detail_grid, &mut self.images);
        let empty = shared("");
        self.app.set_detail_facts(empty.clone());
        self.app.set_detail_crew(empty);
        self.app.set_detail_progress_text(shared(""));
        self.app.set_detail_ratings(model_rc(Vec::<RatingItem>::new()));
        self.app.set_detail_cast(ModelRc::from(self.detail_cast_model.clone()));
        self.detail_meta = None;
        self.app.set_detail_trailers(model_rc(Vec::<TrailerItem>::new()));
        self.app.set_detail_extra_sections(self.detail_grid.model());
    }

    /// Fills the detail page from the TMDB/MDBList enrichment that
    /// `fetch_meta_details` already adds to the metadata.
    fn apply_detail_extras(&mut self, id: &str, meta: &Value, is_series: bool) {
        let load_images = self.page == PAGE_DETAIL;
        self.app.set_detail_facts(shared(&detail_facts_line(
            meta,
            is_series,
            self.lang_en,
        )));
        self.app.set_detail_crew(shared(&detail_crew_line(
            meta,
            is_series,
            self.lang_en,
        )));

        let mut ratings: Vec<RatingItem> = Vec::new();
        let mut has_tmdb_pill = false;
        for row in meta
            .get("externalRatings")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let src = row.get("source").and_then(|v| v.as_str()).unwrap_or("");
            let Some(value) = row.get("value").and_then(|v| v.as_f64()) else {
                continue;
            };
            let maximum = row
                .get("maximum")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0);
            if let Some((label, shown)) = detail_rating_pill(src, value, maximum, self.lang_en) {
                if src.trim().eq_ignore_ascii_case("tmdb") {
                    has_tmdb_pill = true;
                }
                ratings.push(RatingItem {
                    label: shared(&label),
                    value: shared(&shown),
                });
            }
        }
        // TMDB's own score is not in MDBList's list; add it from the TMDB
        // details response when MDBList did not already supply a TMDB pill.
        if !has_tmdb_pill
            && let Some(value) = meta.get("tmdbRating").and_then(|v| v.as_f64())
            && let Some((label, shown)) = detail_rating_pill("tmdb", value, 10.0, self.lang_en)
        {
            ratings.push(RatingItem {
                label: shared(&label),
                value: shared(&shown),
            });
        }
        self.app.set_detail_ratings(model_rc(ratings));

        let mut entries: Vec<(Option<String>, PersonItem)> = Vec::new();
        for p in meta
            .get("castMembers")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let name = p
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let raw_role = p
                .get("character")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let role = match raw_role {
                "Creator" => self.t("Skaber", "Creator"),
                "Director" => self.t("Instruktør", "Director"),
                "Writer" => self.t("Forfatter", "Writer"),
                "Producer" => self.t("Producent", "Producer"),
                "Executive Producer" => self.t("Udførende producer", "Executive Producer"),
                other => other.to_string(),
            };
            let photo = p
                .get("photo")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .map(str::to_string);
            let image = if load_images {
                self.image_for(photo.as_deref(), 160)
            } else {
                Image::default()
            };
            let has_image = photo
                .as_deref()
                .is_some_and(|u| self.images.get(u).is_some_and(|e| e.state == 2));
            let initial = name
                .chars()
                .next()
                .and_then(|c| c.to_uppercase().next())
                .map(|c| c.to_string())
                .unwrap_or_default();
            let item = PersonItem {
                name: shared(name),
                role: shared(&role),
                initial: shared(&initial),
                image,
                has_image,
            };
            entries.push((photo, item));
            if entries.len() >= 12 {
                break;
            }
        }
        if entries.is_empty() {
            // Cinemeta gives a plain list of cast names; show them without roles.
            for name in json_names(meta.get("cast")).into_iter().take(12) {
                let initial = name
                    .chars()
                    .next()
                    .and_then(|c| c.to_uppercase().next())
                    .map(|c| c.to_string())
                    .unwrap_or_default();
                entries.push((
                    None,
                    PersonItem {
                        name: shared(&name),
                        role: SharedString::default(),
                        initial: shared(&initial),
                        image: Image::default(),
                        has_image: false,
                    },
                ));
            }
        }
        let old_cast_urls: Vec<String> = self
            .detail_cast_entries
            .iter()
            .filter_map(|(u, _)| image_url_opt(u))
            .collect();
        let new_cast_urls: HashSet<String> = entries
            .iter()
            .filter_map(|(u, _)| image_url_opt(u))
            .collect();
        for url in old_cast_urls {
            if !new_cast_urls.contains(&url) {
                self.images.remove(&url);
            }
        }
        self.detail_cast_entries = entries;
        let items: Vec<PersonItem> = self
            .detail_cast_entries
            .iter()
            .map(|(_, item)| item.clone())
            .collect();
        self.detail_cast_model.set_vec(items);
        self.app
            .set_detail_cast(ModelRc::from(self.detail_cast_model.clone()));

        let mut trailers: Vec<TrailerItem> = Vec::new();
        for tr in meta
            .get("trailers")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let key = tr
                .get("key")
                .or_else(|| tr.get("source"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if key.is_empty()
                || !key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                continue;
            }
            let kind = tr.get("type").and_then(|v| v.as_str()).unwrap_or("").trim();
            let raw_name = tr.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            let kind_label = if kind.eq_ignore_ascii_case("teaser") {
                self.t("Teaser", "Teaser")
            } else {
                self.t("Trailer", "Trailer")
            };
            let mut label = if raw_name.is_empty() {
                kind_label.clone()
            } else if kind.eq_ignore_ascii_case("teaser") {
                format!("{kind_label} · {raw_name}")
            } else {
                raw_name.to_string()
            };
            if raw_name.is_empty() {
                // Cinemeta trailers have no name; number the buttons instead.
                let count = trailers
                    .iter()
                    .filter(|t| t.label.starts_with(&kind_label))
                    .count()
                    + 1;
                if count > 1 {
                    label = format!("{label} {count}");
                }
            }
            if label.chars().count() > 44 {
                label = label.chars().take(44).collect::<String>().trim_end().to_string() + "…";
            }
            trailers.push(TrailerItem {
                key: shared(key),
                label: shared(&label),
            });
            if trailers.len() >= 8 {
                break;
            }
        }
        self.app.set_detail_trailers(model_rc(trailers));

        drop_grid_cache(&mut self.detail_grid, &mut self.images);
        let current_tmdb = meta
            .get("tmdb_id")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(str::to_string))
            });
        let (cards, urls) =
            self.detail_meta_cards(meta.get("tmdbSimilar"), id, current_tmdb.as_deref());
        self.detail_grid.push_section(
            self.t("Mere som dette", "More Like This"),
            String::new(),
            cards,
            urls,
        );
        let (coll_cards, coll_urls) =
            self.detail_meta_cards(meta.get("tmdbCollection"), id, current_tmdb.as_deref());
        let collection_title =
            vstr(meta, &["collectionName"]).unwrap_or_else(|| self.t("Samling", "Collection"));
        self.detail_grid.push_section(
            collection_title,
            String::new(),
            coll_cards,
            coll_urls,
        );
        self.detail_tab = detail_tab_for(self.detail_tab as i32, self.detail_grid.sections.len());
        self.app.set_detail_extra_sections(self.detail_grid.model());
        self.app.set_detail_tab(self.detail_tab as i32);
    }

    /// Converts TMDB recommendation/collection entries into poster cards.
    fn detail_meta_cards(
        &mut self,
        items: Option<&Value>,
        current_id: &str,
        current_tmdb: Option<&str>,
    ) -> (Vec<CardItem>, Vec<Option<String>>) {
        let mut cards = Vec::new();
        let mut urls = Vec::new();
        for v in items.and_then(|v| v.as_array()).into_iter().flatten() {
            let id = v
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let title = v
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let same_tmdb = current_tmdb
                .is_some_and(|n| id.strip_prefix("tmdb:") == Some(n.trim()));
            if id.is_empty() || title.is_empty() || id == current_id || same_tmdb {
                continue;
            }
            let ctype = v.get("type").and_then(|v| v.as_str()).unwrap_or("movie");
            let mt = if ctype == "series" || ctype == "tv" {
                "series"
            } else {
                "movie"
            };
            let poster = v
                .get("poster")
                .or_else(|| v.get("banner"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .map(str::to_string);
            let image = if self.page == PAGE_DETAIL {
                self.image_for(poster.as_deref(), 300)
            } else {
                Image::default()
            };
            // Keep the preview so the card context menu can add the title to
            // the library with its poster and the detail page opens at once.
            if let Ok(meta) = serde_json::from_value::<MetaDto>(v.clone()) {
                self.previews.insert(format!("{mt}|{id}"), meta);
            }
            cards.push(CardItem {
                key: shared(&format!("m|{mt}|{id}")),
                title: shared(title),
                caption: SharedString::default(),
                image,
                progress: 0.0,
                badge: SharedString::default(),
                watched: self.card_watched(id),
                in_library: self.library_ids.contains(id),
            });
            urls.push(poster);
        }
        (cards, urls)
    }

    /// Opens a YouTube trailer in the default browser.
    fn on_detail_trailer(&mut self, key: &str) {
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return;
        }
        let url = format!("https://www.youtube.com/watch?v={key}");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &url])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
        }
    }

    fn season_label(&self, number: i32) -> String {
        if number == 0 {
            self.t("Ekstra", "Specials")
        } else {
            format!("{} {}", self.t("Sæson", "Season"), number)
        }
    }

    fn detail_season_labels(&self, seasons: &[SeasonGroup]) -> Vec<SharedString> {
        seasons
            .iter()
            .map(|s| shared(&self.season_label(s.number)))
            .collect()
    }

    /// Refreshes the season chips, the episode list and the play/resume line
    /// from `DetailData.seasons`. Selects the season with number `wanted`
    /// when it is shown; otherwise the first shown season.
    fn show_detail_seasons(&mut self, wanted: Option<i32>) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let labels = self.detail_season_labels(&d.seasons);
        self.app.set_detail_seasons(model_rc(labels));
        let index = detail_season_index(&d.seasons, wanted);
        self.detail_season = index as usize;
        self.app.set_detail_season_index(index);
        self.apply_detail_season();
        self.refresh_detail_flags();
    }

    /// Rebuilds the season list after the "Vis Ekstra-sæson" switch changes,
    /// keeping the selected season when it is still shown.
    fn rebuild_detail_seasons(&mut self) {
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        let Some(meta) = self.detail_meta.as_ref() else {
            return;
        };
        let videos = meta
            .get("videos")
            .and_then(|v| v.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let selected = d.seasons.get(self.detail_season).map(|s| s.number);
        let seasons = detail_visible_seasons(
            parse_episode_groups(&d.content_id, videos),
            self.show_specials,
        );
        if let Some(d) = self.detail.as_mut() {
            d.seasons = seasons;
        }
        self.show_detail_seasons(selected);
    }

    fn apply_detail_season(&mut self) {
        self.render_detail_season();
        self.spawn_season_overview_translations();
    }

    /// Builds the episode list for the selected season.
    fn render_detail_season(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let season = d.seasons.get(self.detail_season).cloned();
        let old_thumbs: Vec<String> = self
            .detail_episodes
            .iter()
            .filter_map(|ep| image_url_opt(&ep.thumb))
            .collect();
        let Some(season) = season else {
            for url in old_thumbs {
                self.images.remove(&url);
            }
            self.detail_episodes.clear();
            self.episodes_items.clear();
            self.episodes_model.set_vec(Vec::new());
            self.app.set_detail_episodes_loading(false);
            return;
        };
        let new_thumbs: HashSet<String> = season
            .episodes
            .iter()
            .filter_map(|ep| image_url_opt(&ep.thumb))
            .collect();
        for url in old_thumbs {
            if !new_thumbs.contains(&url) {
                self.images.remove(&url);
            }
        }
        let load_images = self.page == PAGE_DETAIL;
        let mut items = Vec::new();
        for ep in &season.episodes {
            let image = if load_images {
                self.image_for(ep.thumb.as_deref(), 300)
            } else {
                Image::default()
            };
            let watched = self
                .watched
                .contains(&crate::watched_key(&d.content_id, Some(ep.season), Some(ep.episode)));
            items.push(EpisodeItem {
                key: shared(&ep.id),
                label: shared(&format!("S{}E{}", ep.season, ep.episode)),
                title: shared(&ep.title),
                overview: shared(&ep.overview),
                image,
                watched,
            });
        }
        self.detail_episodes = season.episodes.clone();
        self.episodes_items = items.clone();
        self.episodes_model.set_vec(items);
        self.app.set_detail_episodes_loading(false);
    }

    /// When descriptions are Danish, translates the shown season's episode
    /// overviews in the background. Cached texts return at once; the rows
    /// update in place through `on_episode_overviews`.
    fn spawn_season_overview_translations(&mut self) {
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        let Some(season) = d.seasons.get(self.detail_season) else {
            return;
        };
        let episodes: Vec<(i32, String)> = season
            .episodes
            .iter()
            .filter(|ep| !ep.overview.trim().is_empty())
            .map(|ep| (ep.episode, ep.overview.clone()))
            .collect();
        if episodes.is_empty() {
            return;
        }
        let content_id = d.content_id.clone();
        let season_number = season.number;
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        if crate::effective_description_lang(&settings) != "da" {
            return;
        }
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let texts =
                crate::translate_episode_overviews(state, &content_id, season_number, episodes)
                    .await;
            let _ = tx.send(Msg::EpisodeOverviews {
                content_id,
                season: season_number,
                texts,
            });
        });
    }

    fn on_episode_overviews(&mut self, content_id: String, season_number: i32, texts: Vec<String>) {
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        if crate::effective_description_lang(&settings) != "da" {
            return;
        }
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        if d.content_id != content_id {
            return;
        }
        let Some(season) = d.seasons.iter_mut().find(|s| s.number == season_number) else {
            return;
        };
        let mut changed = false;
        for (ep, text) in season.episodes.iter_mut().zip(texts) {
            if !text.trim().is_empty() && ep.overview != text {
                ep.overview = text;
                changed = true;
            }
        }
        let shown = self
            .detail
            .as_ref()
            .and_then(|d| d.seasons.get(self.detail_season))
            .is_some_and(|s| s.number == season_number);
        if changed && shown {
            self.render_detail_season();
        }
    }

    /// Switches the detail page tab (`0` = the details tab, `1..` = one extra
    /// section tab). Out-of-range picks clamp to the nearest valid tab.
    fn pick_detail_tab(&mut self, index: i32) {
        let tab = detail_tab_for(index, self.detail_grid.sections.len());
        if tab == self.detail_tab {
            return;
        }
        self.detail_tab = tab;
        self.app.set_detail_tab(tab as i32);
    }

    fn pick_season(&mut self, index: i32) {
        let Some(d) = &self.detail else {
            return;
        };
        if index < 0 || index as usize >= d.seasons.len() {
            return;
        }
        self.detail_season = index as usize;
        self.app.set_detail_season_index(index);
        self.apply_detail_season();
        self.refresh_detail_flags();
    }

    fn start_episode(&mut self, ep: &EpisodeData) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let start = self.resume_secs(&d.content_id, Some(ep.season), Some(ep.episode));
        let target = PlayTarget {
            content_id: d.content_id.clone(),
            detail_id: d.content_id.clone(),
            media_type: d.media_type.clone(),
            video_id: ep.id.clone(),
            play_id: ep.id.clone(),
            tmdb_id: d.tmdb_id.clone(),
            season: Some(ep.season),
            episode: Some(ep.episode),
            title: d.title.clone(),
            episode_title: ep.title.clone(),
            start_secs: start,
        };
        self.open_streams(target);
    }

    /// Episode the Play button starts: the newest in-progress episode first
    /// (so the button agrees with the "Fortsæt …" line), else the first
    /// unwatched episode from the shown season, else the first episode.
    fn detail_play_episode(&self, d: &DetailData) -> Option<EpisodeData> {
        if let Some((Some((s, e)), _)) = self.detail_resume_target(d)
            && let Some(ep) = d
                .seasons
                .iter()
                .flat_map(|season| season.episodes.iter())
                .find(|ep| ep.season == s && ep.episode == e)
                .cloned()
        {
            return Some(ep);
        }
        let mut chosen: Option<EpisodeData> = None;
        let start_idx = self.detail_season.min(d.seasons.len().saturating_sub(1));
        let order: Vec<usize> = (0..d.seasons.len())
            .map(|i| (start_idx + i) % d.seasons.len().max(1))
            .collect();
        'outer: for si in order {
            if let Some(season) = d.seasons.get(si) {
                for ep in &season.episodes {
                    let wk = crate::watched_key(&d.content_id, Some(ep.season), Some(ep.episode));
                    if !self.watched.contains(&wk) {
                        chosen = Some(ep.clone());
                        break 'outer;
                    }
                }
            }
        }
        chosen.or_else(|| {
            d.seasons
                .iter()
                .flat_map(|s| s.episodes.iter())
                .next()
                .cloned()
        })
    }

    fn detail_play(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        if d.is_series {
            match self.detail_play_episode(&d) {
                Some(ep) => self.start_episode(&ep),
                None => {
                    self.detail_status = self.t("Ingen afsnit fundet.", "No episodes found.");
                    self.app.set_detail_status(shared(&self.detail_status));
                }
            }
        } else {
            let start = self.resume_secs(&d.content_id, None, None);
            let target = PlayTarget {
                content_id: d.content_id.clone(),
                detail_id: d.content_id.clone(),
                media_type: d.media_type.clone(),
                video_id: d.play_id.clone(),
                play_id: d.play_id.clone(),
                tmdb_id: d.tmdb_id.clone(),
                season: None,
                episode: None,
                title: d.title.clone(),
                episode_title: String::new(),
                start_secs: start,
            };
            self.open_streams(target);
        }
    }

    fn pick_episode(&mut self, key: &str) {
        if let Some(ep) = self
            .detail_episodes
            .iter()
            .find(|e| e.id == key)
            .cloned()
        {
            self.start_episode(&ep);
        }
    }

    /// Library item payload for a title, built from the catalog preview when
    /// it is known (poster, description, ratings) and from the title otherwise.
    fn library_payload_for(&self, preview_key: &str, id: &str, ctype: &str, title: &str) -> Value {
        let preview = self.previews.get(preview_key);
        let mut item = serde_json::json!({
            "content_id": id,
            "content_type": ctype,
            "title": title,
            "name": title,
            "poster": preview.as_ref().and_then(|p| p.poster.clone()),
        });
        if let Some(p) = preview
            && let Some(obj) = item.as_object_mut()
        {
            obj.insert("background".into(), serde_json::json!(p.banner));
            obj.insert("logo".into(), serde_json::json!(p.logo));
            obj.insert("description".into(), serde_json::json!(p.description));
            obj.insert("release_info".into(), serde_json::json!(p.release_info));
            obj.insert("imdb_rating".into(), serde_json::json!(p.imdb_rating));
            obj.insert("genres".into(), serde_json::json!(p.genres));
        }
        item
    }

    fn toggle_detail_library(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let preview_key = format!("{}|{}", d.media_type, d.content_id);
        let item = self.library_payload_for(&preview_key, &d.content_id, &d.media_type, &d.title);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let id = d.content_id.clone();
        self.rt.spawn(async move {
            let res = crate::toggle_library_item(state, item).await;
            let _ = tx.send(Msg::LibraryToggled(id, res));
        });
    }

    fn on_library_toggled(&mut self, id: String, res: Result<bool, String>) {
        match res {
            Ok(added) => {
                if added {
                    self.library_ids.insert(id);
                } else {
                    self.library_ids.remove(&id);
                }
                self.load_library_local();
                self.refresh_detail_flags();
            }
            Err(e) => {
                let msg = self.err(&e);
                if self.detail.is_some() {
                    self.detail_status = msg.clone();
                    self.app.set_detail_status(shared(&self.detail_status));
                }
                if self.page == PAGE_LIBRARY {
                    self.library_status = msg;
                    self.app.set_library_status(shared(&self.library_status));
                }
            }
        }
    }

    fn toggle_detail_watched(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let (cid, ctype, title) = (d.content_id.clone(), d.media_type.clone(), d.title.clone());
        self.rt.spawn(async move {
            let res = crate::toggle_watched_item(state, cid, ctype, title, None, None, true).await;
            let _ = tx.send(Msg::WatchedToggled(res));
        });
    }

    /// Marks one episode watched/unwatched from the episode list.
    fn toggle_detail_episode_watched(&mut self, key: &str) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let Some(ep) = self.detail_episodes.iter().find(|e| e.id == key).cloned() else {
            return;
        };
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let (cid, ctype, title) = (d.content_id.clone(), d.media_type.clone(), d.title.clone());
        let (season, episode) = (ep.season, ep.episode);
        self.rt.spawn(async move {
            let res = crate::toggle_watched_item(
                state,
                cid,
                ctype,
                title,
                Some(season),
                Some(episode),
                true,
            )
            .await;
            let _ = tx.send(Msg::WatchedToggled(res));
        });
    }

    fn on_watched_toggled(&mut self, res: Result<bool, String>) {
        match res {
            Ok(_watched) => {
                // Re-sync from storage so local and remote state stay aligned.
                self.spawn_load_watched();
            }
            Err(e) => {
                self.detail_status = self.err(&e);
                self.app.set_detail_status(shared(&self.detail_status));
            }
        }
    }

    /// Right-click menu on a poster card: explicit "watch"/"unwatch" and
    /// "library"/"unlibrary" actions. The action is compared with the current
    /// state, so a menu that went stale before the click never toggles the
    /// wrong way.
    fn card_context_action(&mut self, key: &str, action: &str) {
        if key.starts_with("cw|") {
            self.continue_context_action(key, action);
            return;
        }
        let Some(rest) = key.strip_prefix("m|") else {
            return;
        };
        let Some((mt, id)) = rest.split_once('|') else {
            return;
        };
        let id = id.trim();
        if id.is_empty() {
            return;
        }
        let ctype = card_content_type(mt);
        match card_context_goal(action) {
            Some(CardContextGoal::SetWatched(want)) => {
                if self.card_watched(id) == want {
                    return;
                }
                let title = self.card_title_for(id, mt);
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                let (cid, ctype, title) = (id.to_string(), ctype.to_string(), title);
                self.rt.spawn(async move {
                    let res =
                        crate::toggle_watched_item(state, cid, ctype, title, None, None, true)
                            .await;
                    let _ = tx.send(Msg::WatchedToggled(res));
                });
            }
            Some(CardContextGoal::SetLibrary(want)) => {
                if self.library_ids.contains(id) == want {
                    return;
                }
                let item = if want {
                    let preview_key = format!("{mt}|{id}");
                    let title = self.card_title_for(id, mt);
                    self.library_payload_for(&preview_key, id, ctype, &title)
                } else {
                    let Some(item) = self
                        .library_items
                        .iter()
                        .find(|item| {
                            item.get("content_id").and_then(|v| v.as_str()) == Some(id)
                        })
                        .cloned()
                    else {
                        return;
                    };
                    item
                };
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                let id = id.to_string();
                self.rt.spawn(async move {
                    let res = crate::toggle_library_item(state, item).await;
                    let _ = tx.send(Msg::LibraryToggled(id, res));
                });
            }
            None => {}
        }
    }

    /// Title for a card action: catalog preview first, then the library entry,
    /// then the id as a last resort.
    fn card_title_for(&self, id: &str, mt: &str) -> String {
        if let Some(name) = self
            .previews
            .get(&format!("{mt}|{id}"))
            .map(|p| p.name.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            return name;
        }
        if let Some(name) = self
            .library_items
            .iter()
            .find(|item| item.get("content_id").and_then(|v| v.as_str()) == Some(id))
            .and_then(|item| item.get("title").or_else(|| item.get("name")))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return name.to_string();
        }
        id.to_string()
    }

    /// Right-click menu on an episode row: explicit "watch"/"unwatch".
    fn episode_context_action(&mut self, key: &str, action: &str) {
        let Some(want) = watched_goal(action) else {
            return;
        };
        let Some(d) = self.detail.clone() else {
            return;
        };
        let Some(ep) = self.detail_episodes.iter().find(|e| e.id == key) else {
            return;
        };
        let wk = crate::watched_key(&d.content_id, Some(ep.season), Some(ep.episode));
        if self.watched.contains(&wk) == want {
            return;
        }
        self.toggle_detail_episode_watched(key);
    }

    /// Right-click menu on a Continue-watching card: "Markér som set" marks
    /// the card's movie/episode watched and clears its resume point, while
    /// "Fjern fra Fortsæt" only clears the resume point.
    fn continue_context_action(&mut self, key: &str, action: &str) {
        let Some(card) = self.cw_card(key) else {
            return;
        };
        if card.kind == "done" {
            return;
        }
        let content_id = card.content_id.clone();
        match action {
            "watch" => {
                let ctype = card_content_type(&card.content_type);
                let (season, episode) = if ctype == "series" {
                    (card.season, card.episode)
                } else {
                    (None, None)
                };
                let wk = crate::watched_key(&content_id, season, episode);
                let already = self.watched.contains(&wk);
                let title = card
                    .episode_title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| card.title.clone());
                let tx = self.tx.clone();
                let cid = content_id.clone();
                self.rt.spawn(async move {
                    let res = async {
                        if !already {
                            let state = crate::bridge::app_state();
                            crate::toggle_watched_item(
                                state,
                                cid.clone(),
                                ctype.to_string(),
                                title,
                                season,
                                episode,
                                true,
                            )
                            .await?;
                        }
                        let state = crate::bridge::app_state();
                        crate::clear_watch_progress_for_content(state, &cid).await?;
                        Ok::<(), String>(())
                    }
                    .await;
                    let _ = tx.send(Msg::ContinueAction(res));
                });
            }
            "remove" => {
                if card.kind != "progress" {
                    return;
                }
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                self.rt.spawn(async move {
                    let res = crate::clear_watch_progress_for_content(state, &content_id)
                        .await
                        .map(|_| ());
                    let _ = tx.send(Msg::ContinueAction(res));
                });
            }
            _ => {}
        }
    }

    fn on_continue_action(&mut self, res: Result<(), String>) {
        // Reload even on error: "watch" may have marked the title watched
        // before clearing its progress failed.
        self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
        self.refresh_detail_flags();
        if self.detail.is_some() {
            self.refresh_detail_episode_watched();
        }
        self.spawn_load_watched();
        self.refresh_cw();
        if let Err(e) = res {
            let msg = self.err(&e);
            if self.detail.is_some() {
                self.detail_status = msg.clone();
                self.app.set_detail_status(shared(&self.detail_status));
            }
        }
    }

    fn detail_back(&mut self) {
        self.detail_req = None;
        if self.nav_idx > 0 {
            self.nav_back();
            return;
        }
        let page = self.detail_return_page;
        self.nav_silent = true;
        self.enter_page(page);
    }

    // ----- streams -----

    fn enter_streams_page(
        &mut self,
        target: &PlayTarget,
        search_gen: u64,
        streams: Vec<StreamChoice>,
        loading: bool,
    ) {
        self.streams_gen = search_gen;
        self.streams = streams;
        self.streams_filter = "";
        self.streams_dirty = false;
        self.streams_loading = loading;
        self.streams_status.clear();
        self.streams_from_detail = self.page == PAGE_DETAIL;
        self.streams_from_page = self.page;
        // The context is set before the rows are built: display_stream_detail
        // strips the new title and episode from the cards, so building with
        // the previous target would show the full release lines first.
        self.streams_ctx = Some(target.clone());
        self.rebuild_streams_model();
        self.nav_push(PAGE_STREAMS);
        self.page = PAGE_STREAMS;
        self.app.set_page(PAGE_STREAMS);
        self.app.set_streams_heading(shared(&target.title));
        let ep_label = match (target.season, target.episode) {
            (Some(s), Some(e)) => format!("S{s}E{e}"),
            _ => String::new(),
        };
        let sub = [ep_label.as_str(), target.episode_title.as_str()]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        self.app.set_streams_sub(shared(&sub));
        self.app.set_streams_status(shared(""));
        self.app.set_streams_loading(loading);
    }

    fn open_streams(&mut self, target: PlayTarget) {
        self.streams_gen = self.streams_gen.wrapping_add(1);
        let search_gen = self.streams_gen;
        crate::begin_stream_search(search_gen);
        self.enter_streams_page(&target, search_gen, Vec::new(), true);
        self.refresh_progress_silently();
        self.spawn_streams_search(target, search_gen);
    }

    /// Starts a background stream search for the title/episode the user is
    /// likely to play, so the stream cache holds the answer. No UI events are
    /// sent; the backend skips it when the result is cached or already coming.
    fn prefetch_streams(
        &self,
        media_type: &str,
        id: &str,
        tmdb_id: Option<&str>,
        season: Option<i32>,
        episode: Option<i32>,
    ) {
        let state = crate::bridge::state_ref();
        let (media_type, id) = (media_type.to_string(), id.to_string());
        let tmdb_id = tmdb_id.map(str::to_string);
        self.rt.spawn(async move {
            crate::prefetch_stream_search(state, media_type, id, tmdb_id, season, episode);
        });
    }

    /// Starts the backend stream search for `target` under `search_gen`.
    fn spawn_streams_search(&mut self, target: PlayTarget, search_gen: u64) {
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::start_stream_search(
                app,
                state,
                crate::StreamSearchRequest {
                    media_type: target.media_type.clone(),
                    id: target.play_id.clone(),
                    tmdb_id: target.tmdb_id.clone(),
                    season: target.season,
                    episode: target.episode,
                    search_gen,
                    refresh: false,
                },
            )
            .await
            .map(|a| a.total);
            let _ = tx.send(Msg::StreamAck { search_gen, result: res });
        });
    }

    /// Runs the stream search again when the streams page is shown with a
    /// search that was cancelled on the way out (leaving the page cancels it).
    /// Loaded rows are dropped so the fresh results are not added twice.
    fn restart_streams_search(&mut self) {
        let Some(target) = self.streams_ctx.clone() else {
            return;
        };
        self.streams_gen = self.streams_gen.wrapping_add(1);
        let search_gen = self.streams_gen;
        crate::begin_stream_search(search_gen);
        self.streams.clear();
        self.streams_filter = "";
        self.streams_dirty = false;
        self.streams_loading = true;
        self.streams_status.clear();
        self.rebuild_streams_model();
        self.app.set_streams_status(shared(""));
        self.app.set_streams_loading(true);
        self.spawn_streams_search(target, search_gen);
    }

    /// `streams-title-picked`: the title in the streams header opens the
    /// title's detail page (the series or movie), so another episode or a
    /// rewatch can be picked. When the detail page for the same title is the
    /// previous history entry, go back to it instead of opening a second
    /// copy.
    fn streams_open_detail(&mut self) {
        let Some(ctx) = self.streams_ctx.clone() else {
            return;
        };
        let (mt, id) = streams_detail_target(&ctx);
        let id = id.to_string();
        let prev_is_detail =
            self.nav_idx > 0 && self.nav_hist.get(self.nav_idx - 1).copied() == Some(PAGE_DETAIL);
        let same_detail = self
            .detail
            .as_ref()
            .is_some_and(|d| d.content_id == id || d.content_id == ctx.content_id);
        if prev_is_detail && same_detail {
            self.nav_back();
            return;
        }
        self.open_detail(mt, &id);
    }

    fn on_stream_ack(&mut self, search_gen: u64, res: Result<usize, String>) {
        if search_gen != self.streams_gen {
            return;
        }
        match res {
            Ok(total) => {
                if total == 0 {
                    self.streams_loading = false;
                    self.app.set_streams_loading(false);
                }
            }
            Err(e) => {
                self.streams_loading = false;
                self.app.set_streams_loading(false);
                self.streams_status = self.err(&e);
                self.app.set_streams_status(shared(&self.streams_status));
            }
        }
    }

    fn rebuild_streams_model(&mut self) {
        let other = self.t("Andet", "Other");
        let label = |q: &str| -> String {
            if q == "other" { other.clone() } else { q.to_string() }
        };
        let active = self.streams_filter;
        let ctx = self.streams_ctx.clone();
        let mut cats = vec![StreamCat {
            key: shared(""),
            text: shared(&self.t("Alle", "All")),
            count: shared(&self.streams.len().to_string()),
            active: active.is_empty(),
        }];
        let mut items: Vec<StreamItem> = Vec::new();
        for q in STREAM_QUALITIES {
            let pill = if q == "other" { "" } else { q };
            let mut rows: Vec<StreamItem> = Vec::new();
            for (i, s) in self.streams.iter().enumerate() {
                if s.quality != q {
                    continue;
                }
                let detail = display_stream_detail(
                    &s.detail,
                    &s.name,
                    &s.provider,
                    ctx.as_ref().map(|t| t.title.as_str()).unwrap_or(""),
                    ctx.as_ref()
                        .map(|t| t.episode_title.as_str())
                        .unwrap_or(""),
                );
                rows.push(StreamItem {
                    index: i as i32,
                    provider: shared(&s.provider),
                    name: shared(&s.name),
                    detail: shared(&detail),
                    meta: shared(&s.meta),
                    quality: shared(pill),
                    header: shared(""),
                    count_text: shared(""),
                    playable: s.playable,
                });
            }
            let n = rows.len();
            if n == 0 {
                continue;
            }
            let q_label = label(q);
            cats.push(StreamCat {
                key: shared(q),
                text: shared(&q_label),
                count: shared(&n.to_string()),
                active: active == q,
            });
            if !active.is_empty() && active != q {
                continue;
            }
            // A header row, then the cards of the category.
            items.push(StreamItem {
                index: -1,
                provider: shared(""),
                name: shared(""),
                detail: shared(""),
                meta: shared(""),
                quality: shared(""),
                header: shared(&q_label),
                count_text: shared(&format!("· {n}")),
                playable: false,
            });
            items.extend(rows);
        }
        // Addon replies arrive one by one while the page loads: syncing in
        // place keeps the cards alive instead of rebuilding the whole list.
        sync_model(&self.streams_cats_model, cats);
        sync_model(&self.streams_model, items);
    }

    /// Picks a quality filter chip (key "" = all). Unknown keys reset to all.
    fn pick_stream_quality(&mut self, key: &str) {
        self.streams_filter = STREAM_QUALITIES
            .into_iter()
            .find(|q| *q == key)
            .unwrap_or("");
        self.rebuild_streams_model();
    }

    fn on_streams_addon(&mut self, payload: Value) {
        let Ok(group) = serde_json::from_value::<StreamGroupDto>(payload) else {
            return;
        };
        // Next-episode search: collect candidates for the card flow.
        if group.search_gen == self.next_search_gen && self.next_searching {
            extend_stream_choices(
                &mut self.next_candidates,
                stream_choices(&group),
                self.current_binge_group.as_deref(),
            );
            if self.pick_next_stream().is_some() {
                self.decide_next_episode(false);
            }
            return;
        }
        // In-player Sources search (the menu can be closed while it runs; the
        // results stay ready in the models until the player closes).
        if group.search_gen == self.sources_gen && self.player_active {
            extend_stream_choices(
                &mut self.sources_streams,
                stream_choices(&group),
                self.current_binge_group.as_deref(),
            );
            self.sources_status.clear();
            // Rows are patched in place; the scroll position is left alone
            // while addons still answer, so the list stays still and a user
            // scrolling through the results is not pulled away.
            self.rebuild_sources_model();
            return;
        }
        if group.search_gen != self.streams_gen || self.page != PAGE_STREAMS {
            return;
        }
        extend_stream_choices(
            &mut self.streams,
            stream_choices(&group),
            self.current_binge_group.as_deref(),
        );
        self.streams_dirty = true;
    }

    fn on_active_scrapers(&mut self, payload: Value) {
        let search_gen = payload.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
        if search_gen != self.streams_gen || self.page != PAGE_STREAMS {
            return;
        }
        let names: Vec<String> = payload
            .get("names")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let count = |key: &str| payload.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
        let (total, answered, failed) = (count("total"), count("answered"), count("failed"));
        let mut parts: Vec<String> = Vec::new();
        if !names.is_empty() {
            parts.push(format!(
                "{}: {}",
                self.t("Scrapere", "Scrapers"),
                names.join(", ")
            ));
        }
        if total > 0 {
            parts.push(if self.lang_en {
                format!("{answered} of {total} replies")
            } else {
                format!("{answered} af {total} svar")
            });
            if failed > 0 {
                parts.push(if self.lang_en {
                    format!("{failed} failed")
                } else {
                    format!("{failed} fejl")
                });
            }
        }
        self.streams_status = parts.join(" · ");
        self.app.set_streams_status(shared(&self.streams_status));
    }

    fn pick_stream(&mut self, index: i32) {
        let Some(choice) = self.streams.get(index.max(0) as usize).cloned() else {
            return;
        };
        if !choice.playable {
            return;
        }
        let Some(target) = self.streams_ctx.clone() else {
            return;
        };
        self.start_play(target, choice);
    }

    // ----- in-player sources -----

    /// Rebuilds the Sources menu models: provider filter chips, source rows
    /// with the current source marked, loading state and error/empty text.
    fn rebuild_sources_model(&mut self) {
        let providers = source_provider_options(&self.sources_streams);
        if !self.sources_filter.is_empty()
            && !providers.iter().any(|(k, _)| k == &self.sources_filter)
        {
            self.sources_filter.clear();
        }
        let active_index =
            current_source_index(&self.sources_streams, self.active_source.as_ref());
        let filters: Vec<StreamCat> = if providers.len() > 1 {
            let mut out = Vec::with_capacity(providers.len() + 1);
            out.push(StreamCat {
                key: shared(""),
                text: shared(&self.t("Alle", "All")),
                count: shared(""),
                active: self.sources_filter.is_empty(),
            });
            for (key, name) in providers {
                out.push(StreamCat {
                    key: shared(&key),
                    text: shared(&name),
                    count: shared(""),
                    active: self.sources_filter == key,
                });
            }
            out
        } else {
            Vec::new()
        };
        let items: Vec<SourceItem> = self
            .sources_streams
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                self.sources_filter.is_empty() || source_provider_key(s) == self.sources_filter
            })
            .map(|(i, s)| {
                let provider = source_row_text(&s.provider);
                let name = source_row_text(&s.name);
                let target = self.play_target.as_ref();
                let cleaned = display_stream_detail(
                    &s.detail,
                    &s.name,
                    &s.provider,
                    target.map(|t| t.title.as_str()).unwrap_or(""),
                    target
                        .map(|t| t.episode_title.as_str())
                        .unwrap_or(""),
                );
                let detail = source_row_text(&cleaned);
                let meta = source_row_text(&s.meta);
                SourceItem {
                    index: i as i32,
                    provider: shared(&provider),
                    name: shared(&name),
                    detail: shared(&detail),
                    meta: shared(&meta),
                    quality: shared(if s.quality == "other" { "" } else { s.quality }),
                    current: Some(i) == active_index,
                    playable: s.playable,
                }
            })
            .collect();
        // -1 means the playing source is not in the list yet; the Slint
        // side then keeps the current scroll position instead of jumping to
        // the top.
        let scroll_row = items
            .iter()
            .position(|it| it.current)
            .map(|p| p as i32)
            .unwrap_or(-1);
        if self.sources_scroll_row != scroll_row {
            self.sources_scroll_row = scroll_row;
            self.bar.set_sources_scroll_row(scroll_row);
        }
        sync_model(&self.source_filters_model, filters);
        sync_model(&self.sources_model, items);
        self.bar.set_sources_loading(self.sources_loading);
        self.bar.set_sources_status(shared(&self.sources_status));
    }

    /// Asks the Slint side to scroll the Sources list to the row that is
    /// playing (official `PlayerStreamList` scrolls to `currentStreamIndex`).
    fn request_sources_scroll(&mut self) {
        self.sources_scroll_tick = self.sources_scroll_tick.wrapping_add(1);
        self.bar.set_sources_scroll_tick(self.sources_scroll_tick);
    }

    /// Opens the Sources menu. An already loaded list is shown again without a
    /// new search (official `openSourcesPanel` -> `loadSources` without forced
    /// refresh); only an empty list or Genindlæs queries the addons.
    fn open_sources_menu(&mut self) {
        let Some(target) = self.play_target.clone() else {
            return;
        };
        self.bar
            .set_sources_context(shared(&source_context_label(&target)));
        if self.sources_streams.is_empty() && !self.sources_loading {
            self.start_sources_search(false);
        } else {
            self.rebuild_sources_model();
            // `changed menu` places the list in the open frame. The delayed
            // scroll is only a fallback when the rows changed while the bar
            // was hidden; while results are still arriving the playing row
            // can move, and the list must stay still.
            if !self.sources_loading {
                self.request_sources_scroll();
            }
        }
    }

    /// Keeps the stream list already loaded for this episode as the in-player
    /// Sources list when playback starts from the stream page, so the Sources
    /// menu opens at once. Any other list is cleared as before.
    fn adopt_streams_as_sources(&mut self, target: &PlayTarget) {
        let same_target = self.streams_ctx.as_ref().is_some_and(|ctx| {
            ctx.play_id == target.play_id
                && ctx.season == target.season
                && ctx.episode == target.episode
        });
        if !same_target || self.streams.is_empty() {
            self.reset_sources_state();
            return;
        }
        let old_gen = self.sources_gen;
        self.sources_gen = self.sources_gen.wrapping_add(1);
        crate::cancel_stream_search(old_gen);
        self.sources_streams = self.streams.clone();
        self.sources_filter.clear();
        self.sources_loading = false;
        self.sources_status.clear();
        self.sources_scroll_row = -1;
        self.bar.set_sources_loading(false);
        self.bar.set_sources_status(shared(""));
        self.bar.set_sources_scroll_row(-1);
        self.rebuild_sources_model();
    }

    /// Stops a running Sources search and clears its list (when closing the
    /// player or starting another episode/source).
    fn reset_sources_state(&mut self) {
        let old_gen = self.sources_gen;
        self.sources_gen = self.sources_gen.wrapping_add(1);
        crate::cancel_stream_search(old_gen);
        self.sources_streams.clear();
        self.sources_filter.clear();
        self.sources_loading = false;
        self.sources_status.clear();
        self.source_filters_model.set_vec(Vec::<StreamCat>::new());
        self.sources_model.set_vec(Vec::<SourceItem>::new());
        self.bar.set_sources_loading(false);
        self.bar.set_sources_status(shared(""));
        self.sources_scroll_row = -1;
        self.bar.set_sources_scroll_row(-1);
    }

    /// Asks every supporting addon/scraper for sources for the episode or
    /// movie now playing (official `openSourcesPanel` -> `loadSources`).
    /// `refresh` (Genindlæs) ignores the cache and queries the providers again.
    fn start_sources_search(&mut self, refresh: bool) {
        let Some(target) = self.play_target.clone() else {
            return;
        };
        if self.next_searching {
            self.cancel_next_flow(true);
        }
        let old_gen = self.sources_gen;
        self.sources_gen = self.sources_gen.wrapping_add(1);
        crate::cancel_stream_search(old_gen);
        let search_gen = self.sources_gen;
        crate::begin_stream_search(search_gen);
        self.sources_streams.clear();
        self.sources_filter.clear();
        self.sources_loading = true;
        self.sources_status.clear();
        self.bar
            .set_sources_context(shared(&source_context_label(&target)));
        self.rebuild_sources_model();
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::start_stream_search(
                app,
                state,
                crate::StreamSearchRequest {
                    media_type: target.media_type.clone(),
                    id: target.play_id.clone(),
                    tmdb_id: target.tmdb_id.clone(),
                    season: target.season,
                    episode: target.episode,
                    search_gen,
                    refresh,
                },
            )
            .await
            .map(|a| a.total);
            let _ = tx.send(Msg::SourcesAck {
                search_gen,
                result: res,
            });
        });
    }

    fn on_sources_ack(&mut self, search_gen: u64, res: Result<usize, String>) {
        if !self.player_active || search_gen != self.sources_gen {
            return;
        }
        match res {
            Ok(0) => self.sources_loading = false,
            // Providers are still answering; `streams:done` ends the loading.
            Ok(_) => {}
            Err(e) => {
                self.sources_loading = false;
                let msg = self.err(&e);
                self.sources_status = msg;
            }
        }
        self.rebuild_sources_model();
    }

    fn close_player_menu(&mut self) {
        self.player_menu = 0;
        self.bar.set_menu(0);
        win::set_bar_menu_open(false);
        self.layout_bar(true, None);
        self.show_bar();
    }

    /// Switches the current episode/movie to another source (official
    /// `switchToSource`): saves progress, keeps the current playback position
    /// (and volume, speed and pause state) and restarts mpv with the new URL.
    fn switch_source(&mut self, choice: StreamChoice) {
        let Some(target) = self.play_target.clone() else {
            return;
        };
        if !choice.playable {
            return;
        }
        let active_url = self
            .active_source
            .as_ref()
            .map(|s| s.url.trim().to_string())
            .unwrap_or_default();
        if !choice.url.trim().is_empty() && choice.url.trim() == active_url {
            self.close_player_menu();
            return;
        }
        let pos = self.player_pos.max(0.0);
        let was_paused = self.player_paused;
        let prev_volume = self.player_volume;
        let prev_speed = self.player_speed;
        self.save_progress(true);
        self.player_menu = 0;
        self.bar.set_menu(0);
        win::set_bar_menu_open(false);
        self.start_play_at(target, choice, Some(pos));
        if self.player_active {
            if (self.player_volume - prev_volume).abs() > 0.01 {
                let _ = crate::player_set_volume(crate::bridge::app_state(), prev_volume);
                self.player_volume = prev_volume;
                self.bar
                    .set_vol_text(shared(&format!("{prev_volume:.0}%")));
            }
            if (self.player_speed - prev_speed).abs() > 0.001 {
                let _ = crate::player_set_speed(crate::bridge::app_state(), prev_speed);
                self.player_speed = prev_speed;
                self.bar.set_speed_text(shared(&fmt_speed(prev_speed)));
                self.sync_bar_models();
            }
            if was_paused {
                let _ = crate::player_set_paused(crate::bridge::app_state(), true);
                self.player_paused = true;
                self.bar.set_paused(true);
            }
            self.push_bar_state();
            self.show_bar();
        }
    }

    // ----- player -----

    fn track_label(&self, t: &TrackDto, idx: usize) -> String {
        let title = t.title.trim();
        let lang = t.lang.trim();
        let lang_up = if lang.is_empty() {
            String::new()
        } else if lang.len() <= 3 {
            lang.to_uppercase()
        } else {
            lang.to_string()
        };
        if !title.is_empty() && !lang.is_empty() && !title.eq_ignore_ascii_case(lang) {
            format!("{} ({})", title, lang_up)
        } else if !title.is_empty() {
            title.to_string()
        } else if !lang.is_empty() {
            lang_up
        } else {
            format!("{} {}", self.t("Spor", "Track"), idx + 1)
        }
    }

    fn build_audio_model(&self) -> ModelRc<TrackItem> {
        let items: Vec<TrackItem> = self
            .player_audio
            .iter()
            .enumerate()
            .map(|(i, t)| TrackItem {
                id: shared(&t.id.to_string()),
                label: shared(&self.track_label(t, i)),
                selected: t.selected,
            })
            .collect();
        model_rc(items)
    }

    /// Audio output chips for the Audio menu: "Standard (Windows)" for mpv's
    /// `auto`, then each playback device the running player reports. The
    /// device mpv uses now is marked. Empty without a player session.
    fn build_audio_output_model(&self) -> ModelRc<TrackItem> {
        let current = if self.audio_output_device.is_empty() {
            "auto"
        } else {
            self.audio_output_device.as_str()
        };
        let items: Vec<TrackItem> = self
            .audio_outputs
            .iter()
            .map(|(name, label)| TrackItem {
                id: shared(name),
                label: if name == "auto" {
                    shared(&self.t("Standard (Windows)", "Default (Windows)"))
                } else {
                    shared(label)
                },
                selected: name == current,
            })
            .collect();
        model_rc(items)
    }

    /// Stores a fresh `(outputs, current device)` snapshot and pushes the
    /// chips to the bar.
    fn apply_audio_outputs(&mut self, outputs: Vec<(String, String)>, device: String) {
        self.audio_output_sig = audio_output_snapshot_sig(&outputs, &device);
        self.audio_outputs = outputs;
        self.audio_output_device = device;
        self.bar
            .set_audio_outputs(self.build_audio_output_model());
    }

    /// Re-reads the audio outputs and the device in use from the running
    /// player. Called when the Audio menu opens.
    fn refresh_audio_outputs(&mut self) {
        let outputs = crate::player_audio_outputs();
        let device = crate::player_audio_device();
        self.apply_audio_outputs(outputs, device);
    }

    /// Builds the subtitle menu: language rows (Off first, then each language
    /// that has subtitle options, with counts) and the options of the active
    /// language. The legacy player's language-first subtitle picker.
    fn build_subtitle_menu(&self) -> (Vec<SubtitleLangItem>, Vec<SubtitleOptionItem>, String) {
        struct Entry {
            id: String,
            lang_key: String,
            lang_label: String,
            source: String,
            title: String,
            meta: String,
            selected: bool,
        }
        let group_label = |raw: &str| -> String {
            let label = subtitle_language_label(raw, self.lang_en);
            if label.trim().is_empty() {
                self.t("Ukendt", "Unknown")
            } else {
                label
            }
        };
        let any_builtin_selected = self.player_subs.iter().any(|t| t.selected && !t.external);
        let mut entries: Vec<Entry> = Vec::new();
        let mut builtin_n = 0usize;
        for t in &self.player_subs {
            if t.external {
                continue;
            }
            builtin_n += 1;
            let raw_lang = t.lang.trim();
            let lang_label = group_label(raw_lang);
            let title = {
                let title = t.title.trim();
                if !title.is_empty() && !title.eq_ignore_ascii_case(raw_lang) {
                    title.to_string()
                } else if subtitle_language_label(raw_lang, self.lang_en).is_empty() {
                    format!("{} {builtin_n}", self.t("Spor", "Track"))
                } else {
                    lang_label.clone()
                }
            };
            let mut meta: Vec<String> = Vec::new();
            if t.forced {
                meta.push(self.t("Tvunget", "Forced"));
            }
            let codec = t.codec.trim();
            if !codec.is_empty() {
                meta.push(codec.to_uppercase());
            }
            entries.push(Entry {
                id: t.id.to_string(),
                lang_key: subtitle_group_key(raw_lang),
                lang_label,
                source: self.t("Indbygget", "Embedded"),
                title,
                meta: meta.join(" · "),
                selected: t.selected,
            });
        }
        for (i, s) in self.addon_subs.iter().enumerate() {
            let raw_lang = s.lang.trim();
            let name = s
                .addon_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("Addon");
            let release = s.label.as_deref().map(str::trim).filter(|l| {
                !l.is_empty()
                    && !l.eq_ignore_ascii_case(raw_lang)
                    && !l.eq_ignore_ascii_case(name)
            });
            entries.push(Entry {
                id: format!("addon:{i}"),
                lang_key: subtitle_group_key(raw_lang),
                lang_label: group_label(raw_lang),
                source: name.to_string(),
                title: release.unwrap_or(name).to_string(),
                meta: String::new(),
                selected: self.external_sub_selected == Some(i) && !any_builtin_selected,
            });
        }
        // Groups in menu order: key, label, count.
        let mut groups: Vec<(String, String, usize)> = Vec::new();
        for e in &entries {
            if let Some(g) = groups.iter_mut().find(|(k, _, _)| *k == e.lang_key) {
                g.2 += 1;
            } else {
                groups.push((e.lang_key.clone(), e.lang_label.clone(), 1));
            }
        }
        groups.sort_by_key(|a| subtitle_group_rank(&a.0, &a.1));
        let selected_key = entries
            .iter()
            .find(|e| e.selected)
            .map(|e| e.lang_key.clone())
            .unwrap_or_else(|| "__off__".to_string());
        let known_key = self.sub_lang_key == "__off__"
            || groups.iter().any(|(k, _, _)| *k == self.sub_lang_key);
        let active = if !self.sub_lang_key.is_empty() && known_key {
            self.sub_lang_key.clone()
        } else {
            selected_key
        };
        let mut langs: Vec<SubtitleLangItem> = Vec::with_capacity(groups.len() + 1);
        langs.push(SubtitleLangItem {
            key: shared("__off__"),
            label: shared(&self.t("Fra", "Off")),
            count: SharedString::default(),
            selected: active == "__off__",
        });
        for (key, label, count) in &groups {
            langs.push(SubtitleLangItem {
                key: shared(key),
                label: shared(label),
                count: shared(&count.to_string()),
                selected: *key == active,
            });
        }
        let mut options: Vec<SubtitleOptionItem> = Vec::new();
        let empty = if active == "__off__" {
            if entries.is_empty() {
                if self.addon_subs_loading {
                    self.t("Henter undertekster…", "Loading subtitles…")
                } else {
                    self.t("Ingen undertekster fundet.", "No subtitles found.")
                }
            } else {
                self.t("Undertekster er slået fra.", "Subtitles are off.")
            }
        } else {
            for e in entries.iter().filter(|e| e.lang_key == active) {
                options.push(SubtitleOptionItem {
                    id: shared(&e.id),
                    source: shared(&e.source),
                    title: shared(&e.title),
                    meta: shared(&e.meta),
                    selected: e.selected,
                });
            }
            // The active key is a known group, so it always has options.
            String::new()
        };
        (langs, options, empty)
    }

    fn build_speed_model(&self) -> ModelRc<TrackItem> {
        const SPEEDS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
        let items: Vec<TrackItem> = SPEEDS
            .iter()
            .map(|v| TrackItem {
                id: shared(&format!("{v}")),
                label: shared(&fmt_speed(*v)),
                selected: (self.player_speed - *v).abs() < 0.02,
            })
            .collect();
        model_rc(items)
    }

    fn build_resize_model(&self) -> ModelRc<TrackItem> {
        let items: Vec<TrackItem> = RESIZE_MODES
            .iter()
            .map(|(id, _, _)| TrackItem {
                id: shared(id),
                label: shared(resize_mode_label(id, self.lang_en)),
                selected: *id == self.player_resize_mode,
            })
            .collect();
        model_rc(items)
    }

    /// Label for the picture fit button in the control row.
    fn resize_mode_text(&self) -> String {
        resize_mode_label(&self.player_resize_mode, self.lang_en).to_string()
    }

    /// Content signatures for the player menu models. `push_bar_state` runs on
    /// every player update (five times a second while playing); a fresh model
    /// each time made Slint re-lay out the open menu (and could reset its
    /// scroll position), so a model is rebuilt only when its content changed.
    fn audio_model_sig(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325 ^ u64::from(self.lang_en);
        fnv_tracks(&mut h, &self.player_audio);
        h
    }

    fn subs_model_sig(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325 ^ u64::from(self.lang_en);
        let ext = self.external_sub_selected.map_or(0, |i| i as u64 + 1);
        fnv1a(&mut h, &ext.to_le_bytes());
        fnv1a(&mut h, self.sub_lang_key.as_bytes());
        fnv1a(&mut h, &[self.addon_subs_loading as u8]);
        fnv_tracks(&mut h, &self.player_subs);
        for s in &self.addon_subs {
            fnv1a(&mut h, s.url.as_bytes());
            fnv1a(&mut h, s.lang.as_bytes());
            if let Some(name) = s.addon_name.as_deref() {
                fnv1a(&mut h, name.as_bytes());
            }
            if let Some(label) = s.label.as_deref() {
                fnv1a(&mut h, label.as_bytes());
            }
        }
        h
    }

    fn speed_model_sig(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let speed = (self.player_speed * 100.0).round();
        fnv1a(&mut h, &speed.to_bits().to_le_bytes());
        h
    }

    fn resize_model_sig(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325 ^ u64::from(self.lang_en);
        fnv1a(&mut h, self.player_resize_mode.as_bytes());
        h
    }

    fn sync_bar_models(&mut self) {
        let sig = self.audio_model_sig();
        if sig != self.audio_sig {
            self.audio_sig = sig;
            self.bar.set_audio_tracks(self.build_audio_model());
        }
        let sig = self.subs_model_sig();
        if sig != self.subs_sig {
            self.subs_sig = sig;
            let (langs, options, empty) = self.build_subtitle_menu();
            self.bar.set_subtitle_langs(model_rc(langs));
            self.bar.set_subtitle_options(model_rc(options));
            self.bar.set_subtitle_options_empty(shared(&empty));
        }
        let sig = self.speed_model_sig();
        if sig != self.speed_sig {
            self.speed_sig = sig;
            self.bar.set_speed_options(self.build_speed_model());
        }
        let sig = self.resize_model_sig();
        if sig != self.resize_sig {
            self.resize_sig = sig;
            self.bar.set_resize_options(self.build_resize_model());
            self.bar.set_resize_text(shared(&self.resize_mode_text()));
        }
        // While the Audio menu is open, keep the output chips in step with
        // mpv: a device plugged in or removed shows up without reopening the
        // menu.
        if self.player_menu == 1 {
            let outputs = crate::player_audio_outputs();
            let device = crate::player_audio_device();
            if audio_output_snapshot_sig(&outputs, &device) != self.audio_output_sig {
                self.apply_audio_outputs(outputs, device);
            }
        }
    }

    fn start_play(&mut self, target: PlayTarget, choice: StreamChoice) {
        self.start_play_at(target, choice, None);
    }

    /// Starts playback. `forced_start` keeps an exact position (used when
    /// switching source in the player); otherwise the newest saved resume
    /// position is used, except an explicit start-at-0 target.
    fn start_play_at(
        &mut self,
        target: PlayTarget,
        choice: StreamChoice,
        forced_start: Option<f64>,
    ) {
        let switching = self.player_active;
        // Episode/series playback replaces any live session (and drops a
        // pending Stalker link reply).
        self.live_play = None;
        self.live_link_gen = self.live_link_gen.wrapping_add(1);
        self.bar.set_live(false);
        win::set_hold_to_speed(self.pref_hold_to_speed);
        // Settings read before the player switches (audio delay + next episode).
        let delay_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        // Switching episodes while the player is open: finish the old Floppy
        // playback session and drop the old mpv child hooks before
        // `player_play_native` destroys that child window.
        if switching {
            self.floppy_finish_playback();
            self.tracking_finish_playback();
            win::release_subclass();
        }
        if self.main_hwnd == 0 {
            self.main_hwnd = win::hwnd_from_window(self.app.window());
            if self.main_hwnd != 0 {
                MAIN_HWND.store(self.main_hwnd, std::sync::atomic::Ordering::SeqCst);
                win::install_shell_hook(self.main_hwnd, self.tx.clone());
            }
        }
        // Use the real client size (physical pixels) for the video surface and
        // the bounds tracking, not Slint's logical window size.
        let (video_w, video_h) = win::client_geometry(self.main_hwnd)
            .map(|(_, _, w, h)| (w.max(16), h.max(16)))
            .unwrap_or_else(|| {
                let s = self.app.window().size();
                (s.width.max(16), s.height.max(16))
            });
        self.last_main_size = (video_w, video_h);
        self.last_video_rect = (0, 0, video_w, video_h);
        // Use the newest known progress for the episode (the detail and
        // streams pages refresh it from the Nuvio server), but keep an
        // explicit "start from the beginning" target at 0.
        let resume = self.resume_secs(&target.content_id, target.season, target.episode);
        let start = resolved_play_start(target.start_secs, resume, forced_start);
        let res = crate::player_play_native(
            choice.url.clone(),
            choice.headers.clone(),
            start,
            false,
            false,
            None,
            self.main_hwnd,
            video_w,
            video_h,
        );
        match res {
            Ok(mode) if mode.starts_with("embedded") => {
                // The Sources menu is rebuilt for the new episode/source. The
                // stream list just used stays as the sources when it is for
                // this same episode; otherwise the old list is cleared.
                self.adopt_streams_as_sources(&target);
                self.play_target = Some(target.clone());
                self.active_source = Some(choice.clone());
                self.bar
                    .set_sources_context(shared(&source_context_label(&target)));
                let progress_key =
                    progress_key_for(&target.content_id, target.season, target.episode);
                self.play = Some(PlayInfo {
                    content_id: target.content_id.clone(),
                    content_type: target.media_type.clone(),
                    video_id: target.video_id.clone(),
                    season: target.season,
                    episode: target.episode,
                    title: target.title.clone(),
                    progress_key,
                });
                self.floppy_play = crate::floppy::floppy_enabled(&crate::bridge::state_ref().kv)
                    .then(|| {
                        crate::floppy::target_for_play(
                            &target.content_id,
                            &target.media_type,
                            &target.title,
                            &target.episode_title,
                            target.season,
                            target.episode,
                            target.tmdb_id.as_deref(),
                        )
                    })
                    .flatten()
                    .map(|target| FloppyPlaySession {
                        target,
                        started: false,
                        paused: false,
                    });
                self.track_play = crate::tracking::has_scrobble(&crate::bridge::state_ref().kv)
                    .then(|| TrackPlaySession {
                        content_id: target.content_id.clone(),
                        content_type: target.media_type.clone(),
                        title: target.title.clone(),
                        season: target.season,
                        episode: target.episode,
                        started: false,
                        paused: false,
                    });
                self.auto_marked = false;
                self.player_active = true;
                self.player_paused = false;
                self.player_buffering = false;
                self.player_loading = true;
                self.player_ended = false;
                self.player_pos = start.unwrap_or(0.0);
                self.player_dur = 0.0;
                self.player_buffered = self.player_pos;
                self.player_volume = 100.0;
                self.player_speed = 1.0;
                self.player_audio.clear();
                self.player_subs.clear();
                self.addon_subs.clear();
                self.addon_subs_loading = true;
                self.external_sub_selected = None;
                self.sub_lang_key.clear();
                self.active_play_headers = choice.headers.clone();
                self.subs_gen = self.subs_gen.wrapping_add(1);
                let subs_gen = self.subs_gen;
                // A new video starts at 0.0 s: reset the bar text and make
                // sure mpv's `sub-delay` is 0 too (each play creates a fresh
                // mpv, so this only guards against a reused handle).
                self.sub_delay_ms = 0;
                let _ = crate::player_set_subtitle_delay(crate::bridge::app_state(), 0);
                self.bar.set_sub_delay_text(shared("0.0 s"));
                self.reset_sub_sync();
                // Audio delay is restored from settings when "remember audio
                // delay" is on; otherwise every playback starts at 0.
                self.audio_delay_ms = if delay_settings.remember_audio_delay {
                    delay_settings.audio_delay_ms.clamp(-60_000, 60_000)
                } else {
                    0
                };
                let _ = crate::player_set_audio_delay(
                    crate::bridge::app_state(),
                    self.audio_delay_ms,
                );
                self.bar
                    .set_audio_delay_text(shared(&format_sub_delay(self.audio_delay_ms)));
                // Fresh IntroDB lookup and chapter list for the new video.
                self.skip_segments.clear();
                self.skip_auto_done.clear();
                self.skip_gen = self.skip_gen.wrapping_add(1);
                self.skip_text.clear();
                self.bar.set_skip_text(shared(""));
                self.player_chapters.clear();
                self.bar.set_chapters(model_rc(Vec::<ChapterItem>::new()));
                self.next_auto_triggered = false;
                self.next_auto_pending = false;
                self.clear_still_watching();
                self.player_menu = 0;
                win::set_bar_menu_open(false);
                self.bar_visible = false;
                self.inactive_bar = false;
                self.bar_hover_seen = false;
                self.last_bar_geom = (0, 0, 0, 0);
                self.last_progress_sync = Instant::now();
                let ep_label = match (target.season, target.episode) {
                    (Some(s), Some(e)) => format!("S{s}E{e}"),
                    _ => String::new(),
                };
                let artist_parts: Vec<&str> = [ep_label.as_str(), target.episode_title.as_str()]
                    .into_iter()
                    .filter(|s| !s.trim().is_empty())
                    .collect();
                let artist = if artist_parts.is_empty() {
                    "Nuvio-rust".to_string()
                } else {
                    artist_parts.join(" · ")
                };
                crate::media_set_metadata(
                    crate::bridge::app_state(),
                    target.title.clone(),
                    artist.clone(),
                );
                self.bar.set_title_text(shared(&target.title));
                self.bar.set_line2_text(shared(&artist));
                self.bar.set_status_text(shared(&self.t("Indlæser…", "Loading…")));
                self.bar.set_paused(false);
                self.bar.set_position(self.player_pos as f32);
                self.bar.set_duration(0.0);
                self.bar.set_pos_text(shared(&fmt_time(self.player_pos)));
                self.bar.set_dur_text(shared("0:00"));
                self.bar.set_volume(1.0);
                self.bar.set_vol_text(shared("100%"));
                self.player_resize_mode =
                    crate::player::normalize_resize_mode(&delay_settings.resize_mode).to_string();
                self.bar.set_speed_text(shared("1x"));
                self.sync_bar_models();
                self.bar.set_menu(0);
                self.bar.set_dragging(false);
                self.bar.set_drag_fraction(0.0);
                self.last_pos_secs = self.player_pos.max(0.0) as u64;
                self.last_dur_secs = 0;
                self.current_binge_group = choice.binge_group.clone();
                self.init_next_episode(&target);
                self.spawn_skip_segments(&target);
                if let Some(child) = crate::player_child_hwnd() {
                    self.video_host_hwnd = child;
                    self.last_child_scan_ms = 0;
                    win::install_subclass(child, self.tx.clone());
                }
                let _ = self.bar.window().show();
                self.bar_visible = true;
                let bar_h = win::hwnd_from_window(self.bar.window());
                win::hook_bar_window(bar_h, self.tx.clone());
                win::set_player_active(true);
                self.layout_bar(true, None);
                crate::player_focus_video();
                win::touch();
                self.last_activity_seen = win::last_activity_ms();
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                let (mt, id, source) = (
                    target.media_type.clone(),
                    target.video_id.clone(),
                    crate::SubtitleSource {
                        url: Some(choice.url.clone()),
                        headers: choice.headers.clone(),
                        video_hash: choice.sub_hash.clone(),
                        video_size: choice.sub_size,
                        filename: choice.sub_filename.clone(),
                    },
                );
                self.rt.spawn(async move {
                    let res = crate::player_fetch_addon_subtitles(state, mt, id, source)
                        .await
                        .map(|list| {
                            list.into_iter()
                                .map(|s| AddonSubDto {
                                    url: s.url,
                                    lang: s.lang,
                                    addon_name: s.addon_name,
                                    label: s.label,
                                })
                                .collect::<Vec<_>>()
                        });
                    let _ = tx.send(Msg::AddonSubs {
                        generation: subs_gen,
                        result: res,
                    });
                });
            }
            Ok(_) => {
                self.streams_status = self.t(
                    "Åbnet i ekstern afspiller.",
                    "Opened in external player.",
                );
                self.app.set_streams_status(shared(&self.streams_status));
            }
            Err(e) => {
                self.streams_status = self.err(&e);
                self.app.set_streams_status(shared(&self.streams_status));
                if switching {
                    // The next-episode switch failed: do not leave the old
                    // bar/card with no video behind them. Open the stream
                    // list for the target instead.
                    self.open_next_streams(target);
                }
            }
        }
    }

    fn push_bar_state(&mut self) {
        let status = if self.player_loading {
            self.t("Indlæser…", "Loading…")
        } else if self.player_buffering {
            self.t("Bufferer…", "Buffering…")
        } else {
            String::new()
        };
        if self.bar.get_status_text().as_str() != status.as_str() {
            self.bar.set_status_text(shared(&status));
        }
        // Slint's setters skip equal values, so only the guards that avoid a
        // format! allocation are worth having here.
        self.bar.set_paused(self.player_paused);
        self.bar.set_buffered(self.player_buffered as f32);
        if !self.bar.get_dragging() {
            self.bar.set_position(self.player_pos as f32);
            self.bar.set_duration(self.player_dur as f32);
            // The time labels change once per second, not on every update.
            let pos_secs = self.player_pos.max(0.0) as u64;
            let dur_secs = self.player_dur.max(0.0) as u64;
            if pos_secs != self.last_pos_secs {
                self.last_pos_secs = pos_secs;
                self.bar.set_pos_text(shared(&fmt_time(self.player_pos)));
            }
            if dur_secs != self.last_dur_secs {
                self.last_dur_secs = dur_secs;
                self.bar.set_dur_text(shared(&fmt_time(self.player_dur)));
            }
        }
        let vol = ((self.player_volume / 100.0) as f32).clamp(0.0, 2.0);
        if (self.bar.get_volume() - vol).abs() > 0.005 {
            self.bar.set_volume(vol);
        }
        let vol_text = format!("{:.0}%", self.player_volume);
        if self.bar.get_vol_text().as_str() != vol_text.as_str() {
            self.bar.set_vol_text(shared(&vol_text));
        }
        let shown_speed = if self.hold_speed_active {
            crate::video_options::normalize_hold_speed(self.pref_hold_speed_value)
        } else {
            self.player_speed
        };
        let speed_text = fmt_speed(shown_speed);
        if self.bar.get_speed_text().as_str() != speed_text.as_str() {
            self.bar.set_speed_text(shared(&speed_text));
        }
        self.update_skip();
        self.sync_bar_models();
        self.update_banner();
    }

    fn apply_player_state(&mut self, st: crate::player::PlayerStatePayload) {
        if !self.player_active {
            return;
        }
        self.player_paused = st.paused;
        self.player_buffering = st.buffering;
        self.player_loading = st.loading;
        self.player_ended = st.ended;
        self.player_pos = next_play_position(self.player_pos, st.position_secs, st.loading);
        self.player_buffered = st.buffered_secs.max(self.player_pos);
        if st.duration_secs > 0.0 {
            self.player_dur = st.duration_secs;
        }
        if st.volume > 0.0 {
            self.player_volume = st.volume.clamp(0.0, 200.0);
        }
        // Mens hold-for-hastighed er aktiv, maa mpv's 2x ikke overskrive
        // den gemte normale hastighed.
        if st.speed > 0.0 && !self.hold_speed_active {
            self.player_speed = st.speed;
        }
        let to_dto = |t: &crate::player::MediaTrack| TrackDto {
            id: t.id,
            title: t.title.clone(),
            lang: t.lang.clone(),
            selected: t.selected,
            codec: t.codec.clone(),
            forced: t.forced,
            external: t.external,
        };
        self.player_audio = st.audio_tracks.iter().map(to_dto).collect();
        self.player_subs = st.subtitle_tracks.iter().map(to_dto).collect();
        if self.player_subs.iter().any(|t| t.selected && !t.external) {
            self.external_sub_selected = None;
        }
        if st.chapters != self.player_chapters {
            self.player_chapters = st.chapters.clone();
            self.push_chapters_model();
        }
        self.floppy_on_state();
        self.tracking_on_state();
        self.push_bar_state();
    }

    /// Pushes the mpv chapters as "time · title" rows for the Chapters menu.
    fn push_chapters_model(&mut self) {
        let items: Vec<ChapterItem> = self
            .player_chapters
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let secs = (c.start_ms.max(0) as f64) / 1000.0;
                let title = c.title.trim();
                let label = if title.is_empty() {
                    fmt_time(secs)
                } else {
                    format!("{} · {}", fmt_time(secs), title)
                };
                ChapterItem {
                    id: shared(&i.to_string()),
                    label: shared(&label),
                }
            })
            .collect();
        self.bar.set_chapters(model_rc(items));
    }

    fn tick_player(&mut self) {
        if self.main_hwnd == 0 {
            let h = win::hwnd_from_window(self.app.window());
            if h != 0 {
                self.main_hwnd = h;
                MAIN_HWND.store(h, std::sync::atomic::Ordering::SeqCst);
                win::install_shell_hook(h, self.tx.clone());
                let s = crate::load_settings_inner(&crate::bridge::state_ref().kv);
                self.apply_tray_settings(s.tray_enabled, s.close_to_tray);
            }
        }
        if !self.player_active {
            self.mouse_rest_since = 0;
            win::set_cursor_hidden(false);
            return;
        }
        // Search timeout and countdown keep running while another window is
        // in front (the official player's countdown is not paused by focus).
        self.tick_next_episode();
        // mpv creates its own child window for drawing: hook it for wheel and
        // back/forward as soon as it appears (it can be recreated per stream).
        let now_ms = win::epoch_ms();
        if self.video_host_hwnd != 0 && now_ms.saturating_sub(self.last_child_scan_ms) >= 300 {
            self.last_child_scan_ms = now_ms;
            win::hook_child_windows(self.video_host_hwnd, self.tx.clone());
        }
        // Follow the real client size (physical pixels) of the main window so
        // the video surface keeps filling the window while it is resized. Other
        // platforms have no client_geometry and use Slint's window size instead.
        // Geometry and cursor are read once per tick and reused for the hover
        // check and the bar layout.
        let geom = win::client_geometry(self.main_hwnd);
        let has_geom = geom.is_some();
        let (ox, oy, cw, ch) = geom
            .map(|(ox, oy, cw, ch)| (ox, oy, cw.max(16), ch.max(16)))
            .unwrap_or_else(|| {
                let s = self.app.window().size();
                (0, 0, s.width.max(16), s.height.max(16))
            });
        if (cw, ch) != self.last_main_size {
            self.last_main_size = (cw, ch);
            self.last_bar_geom = (0, 0, 0, 0);
        }
        // Video surface: the whole client area, or while the Subtitle menu
        // is open the area right of the left-docked panel and above the
        // bottom controls (`video_rect`), so the picture stays visible next
        // to the menu while subtitle lines are captured.
        let video_rect = self.video_rect(cw, ch);
        if video_rect != self.last_video_rect {
            self.last_video_rect = video_rect;
            crate::player_set_bounds_native(
                video_rect.0,
                video_rect.1,
                video_rect.2,
                video_rect.3,
            );
            win::place_video(video_rect.0, video_rect.1, video_rect.2, video_rect.3);
        }
        if self.banner_visible {
            self.position_banner(Some((ox, oy, cw, ch)));
        }
        // Hide the bar when the main window is minimized or hidden. When
        // another app is the foreground window, controls from an active
        // session disappear at once, but moving the mouse over the visible
        // player still reveals the bar for a moment without activating the
        // app (`inactive_bar`), like a normal desktop player.
        if !win::main_visible(self.main_hwnd) {
            self.hide_player_bar();
            self.hide_banner();
            self.mouse_rest_since = 0;
            win::set_cursor_hidden(false);
            return;
        }
        let active = win::app_is_active(self.main_hwnd);
        if active {
            self.inactive_bar = false;
        } else if self.bar_visible
            && !self.inactive_bar
            && self.still_watching_left.is_none()
        {
            self.hide_player_bar();
            self.hide_banner();
            self.mouse_rest_since = 0;
            win::set_cursor_hidden(false);
            return;
        }
        // Real mouse movement over the player counts as activity: sample the
        // cursor once per tick (Windows sends synthetic WM_MOUSEMOVE when the
        // bar hides under a stationary cursor, so that message is not used).
        // Without a real client geometry (non-Windows stubs) there is no hover
        // tracking.
        let cursor = win::cursor_pos();
        let cursor_moved = cursor != self.last_cursor_pos;
        if cursor_moved {
            self.last_cursor_pos = cursor;
        }
        let in_client = has_geom
            && cursor.0 >= ox
            && cursor.0 < ox + cw as i32
            && cursor.1 >= oy
            && cursor.1 < oy + ch as i32;
        let pointer_on_player = in_client && win::cursor_on_player(self.main_hwnd, cursor);
        let pointer_on_video = in_client && win::cursor_on_video(self.main_hwnd, cursor);
        let cursor_activity = player_cursor_activity(cursor_moved, pointer_on_player);
        if active {
            self.update_banner();
        } else {
            self.hide_banner();
            // The "Still watching?" prompt stays up and keeps counting even
            // when another app is in front.
            if self.bar_visible
                && self.inactive_bar
                && !pointer_on_player
                && self.still_watching_left.is_none()
            {
                self.hide_player_bar();
                self.mouse_rest_since = 0;
                win::set_cursor_hidden(false);
                return;
            }
            if !self.bar_visible
                && !cursor_activity
                && self.still_watching_left.is_none()
            {
                self.mouse_rest_since = 0;
                win::set_cursor_hidden(false);
                return;
            }
        }
        // Mouse movement over the player reveals the bar in windowed and
        // fullscreen mode, also while paused. Movement outside the player
        // (another monitor, the desktop) is ignored. The bar stays up while
        // the pointer is over the bar, a menu is open, something is loading,
        // or the bar is dragged. After the pointer has been over the player,
        // leaving it hides the bar at once (player_bar_should_hide); resting
        // over the video hides it after 4 s without movement, also while
        // paused, and a bar shown while the pointer is already away keeps the
        // 4 s rule too.
        if cursor_activity {
            win::touch();
        }
        let activity = win::last_activity_ms();
        if activity != self.last_activity_seen {
            self.last_activity_seen = activity;
            if !self.bar_visible {
                self.show_bar();
            }
        }
        if self.bar_visible {
            self.layout_bar(false, Some((ox, oy, cw, ch)));
            let cursor_over = {
                let (x, y, w, h) = self.last_bar_geom;
                pointer_on_player
                    && cursor.0 >= x
                    && cursor.0 < x + w as i32
                    && cursor.1 >= y
                    && cursor.1 < y + h as i32
            };
            if cursor_over {
                win::touch();
                self.last_activity_seen = win::last_activity_ms();
            }
            if pointer_on_player {
                self.bar_hover_seen = true;
            }
            let menu_open =
                self.player_menu != 0 || self.still_watching_left.is_some();
            // A window resize drag leaves the client area, so the pointer
            // is not on the player; treat it like a timeline drag so the
            // bar stays up and reflows with the window.
            let dragging = self.bar.get_dragging() || win::size_drag_active();
            let idle_ms = win::epoch_ms().saturating_sub(self.last_activity_seen);
            // On Windows the bar hides as soon as the pointer leaves the
            // player after hovering it. A bar shown while the pointer is
            // already away (keyboard shortcuts, right-click, title-bar
            // move) and a pointer resting over the video keep the 4 s idle
            // rule. Stubs have no hover tracking (has_geom false).
            let pointer_left_player =
                has_geom && self.bar_hover_seen && !pointer_on_player;
            if player_bar_should_hide(
                idle_ms,
                cursor_over,
                pointer_left_player,
                menu_open,
                self.player_loading,
                dragging,
            ) {
                self.hide_player_bar();
            }
        } else if ((self.player_loading || self.player_menu != 0) && active)
            || self.still_watching_left.is_some()
        {
            // Come back to a loading spinner or an open menu after Alt+Tab;
            // the "Still watching?" prompt is shown regardless of focus.
            self.show_bar();
        }
        // Hide the mouse pointer after it has rested still over the video for
        // the configured number of seconds (`hide_mouse_secs`).
        // `mouse_rest_since` counts only while the pointer really rests over
        // the active picture: moving the mouse, leaving the video, an open
        // menu, loading or a drag resets it, so a slow start or a closed menu
        // never makes the pointer vanish at once. Key presses do not count as
        // pointer movement; the bar shows on them while the pointer stays
        // hidden.
        let menu_open = self.player_menu != 0 || self.still_watching_left.is_some();
        let dragging = self.bar.get_dragging() || win::size_drag_active();
        let now_ms = win::epoch_ms();
        let can_rest = active
            && has_geom
            && pointer_on_video
            && !menu_open
            && !self.player_loading
            && !dragging;
        if can_rest {
            if self.mouse_rest_since == 0 || cursor_moved {
                self.mouse_rest_since = now_ms;
            }
        } else {
            self.mouse_rest_since = 0;
        }
        let rest_ms = if self.mouse_rest_since == 0 {
            0
        } else {
            now_ms.saturating_sub(self.mouse_rest_since)
        };
        let hide_cursor = mouse_should_hide(
            rest_ms,
            self.pref_hide_mouse_secs,
            pointer_on_video,
            menu_open,
            self.player_loading,
            dragging,
        );
        win::set_cursor_hidden(hide_cursor);
        let pos_secs = self.player_pos.max(0.0) as u64;
        let dur_secs = self.player_dur.max(0.0) as u64;
        if pos_secs != self.last_pos_secs || dur_secs != self.last_dur_secs {
            self.last_pos_secs = pos_secs;
            self.last_dur_secs = dur_secs;
            if !self.bar.get_dragging() {
                self.bar.set_pos_text(shared(&fmt_time(self.player_pos)));
                self.bar.set_dur_text(shared(&fmt_time(self.player_dur)));
                self.bar.set_position(self.player_pos as f32);
                self.bar.set_duration(self.player_dur as f32);
            }
        }
    }

    fn show_bar(&mut self) {
        if !self.player_active {
            return;
        }
        win::touch();
        self.last_activity_seen = win::last_activity_ms();
        self.inactive_bar = !win::app_is_active(self.main_hwnd);
        if !self.bar_visible {
            let _ = self.bar.window().show();
            self.bar_visible = true;
            let bar_h = win::hwnd_from_window(self.bar.window());
            win::hook_bar_window(bar_h, self.tx.clone());
        }
        self.layout_bar(true, None);
        self.bar.set_paused(self.player_paused);
    }

    /// Hides the player controls and clears the hover flags.
    fn hide_player_bar(&mut self) {
        if self.bar_visible {
            let _ = self.bar.window().hide();
            self.bar_visible = false;
        }
        self.inactive_bar = false;
        self.bar_hover_seen = false;
    }

    /// Places the bar on the bottom edge of the client area. `geom` carries the
    /// client geometry `tick_player` already read this tick; other callers
    /// pass `None`.
    /// Video surface rectangle `(x, y, w, h)` in physical client pixels: the
    /// whole client area, except while the Subtitle menu is open (menu 2,
    /// without the "Still watching?" prompt): then the area right of the
    /// left-docked panel and above the bottom controls (see `video_area`).
    fn video_rect(&self, cw: u32, ch: u32) -> (i32, i32, u32, u32) {
        let scale = self.app.window().scale_factor().max(0.5);
        let (k, _, _) = bar_tier_for(cw as f32 / scale, self.pref_bar_scale);
        let panel = self.player_menu == 2 && self.still_watching_left.is_none();
        let panel_px = if panel {
            (subtitle_panel_w(cw.max(200) as f32 / scale, k) * scale).round() as u32
        } else {
            0
        };
        let strip_px = (PLAYER_BAR_H * k * scale).round() as u32;
        video_area(cw as i32, ch as i32, panel_px as i32, strip_px as i32)
    }

    fn layout_bar(&mut self, force: bool, geom: Option<(i32, i32, u32, u32)>) {
        if !self.player_active || self.main_hwnd == 0 {
            return;
        }
        let Some((ox, oy, cw, ch)) = geom.or_else(|| win::client_geometry(self.main_hwnd))
        else {
            return;
        };
        if cw < 64 || ch < 64 {
            return;
        }
        let scale = self.app.window().scale_factor().max(0.5);
        let menu_open = self.player_menu != 0 || self.still_watching_left.is_some();
        // Responsive bar like the official player's layout breakpoints: the bar
        // spans the video width, controls grow on big windows and shrink (with
        // icon-only menu buttons) on narrow windows so the single-row layout
        // keeps room for the title and nothing gets clipped. The compact tier
        // starts below 1160 logical px.
        let (k, pad, compact) = bar_tier_for(cw as f32 / scale, self.pref_bar_scale);
        let w = cw.max(200);
        let panel_w = subtitle_panel_w(w as f32 / scale, k);
        let base_h = if self.still_watching_left.is_some() {
            360.0
        } else if menu_open {
            if self.player_menu == 4 { 660.0 } else { 600.0 }
        } else {
            PLAYER_BAR_H
        };
        // The subtitle menu window covers the player from the top edge so the
        // language and subtitle lists get all the room above the bar. Only
        // its left panel is shown: win::set_bar_shape cuts the video area
        // right of the panel out of the window region and `video_rect` moves
        // the video surface into that cut-out, so the picture and its
        // subtitles stay fully visible while lines are captured (docked next
        // to the panel like the official player's subtitle rails).
        let h = if self.player_menu == 2 && self.still_watching_left.is_none() {
            ch
        } else {
            (((base_h * k) * scale).round() as u32).min(ch.max(80))
        };
        let x = ox;
        let y = oy + ch as i32 - h as i32;
        let geom = (x, y, w, h);
        // Stored in the Win32 layer too, so the bar window can follow the main
        // window while it is moved or resized (see win::sync_player).
        win::set_bar_height(h);
        // Left-docked subtitle panel shape for the Win32 layer: the bar
        // window stays full-size (full-width bottom controls), only the
        // panel and the bottom controls are part of its window region and
        // the video surface moves into the cut-out (`video_rect`). Panel
        // width 0 restores the plain rectangular window. 60 px is the
        // normal bar height (bar-h = 60px * bar-k in app.slint). Applied on
        // every call, not only when the physical geometry changes: a DPI
        // move can change k/scale (and with them the panel and strip pixels)
        // while the physical size stays the same.
        let subtitle_panel = self.player_menu == 2 && self.still_watching_left.is_none();
        let panel_px = if subtitle_panel {
            (panel_w * scale).round() as u32
        } else {
            0
        };
        win::set_bar_shape(
            w as i32,
            h as i32,
            panel_px,
            (PLAYER_BAR_H * k * scale).round() as u32,
        );
        // Bar window transparency (see `bar_transparency_percent`): menus
        // and the "Still watching?" prompt stay opaque so they are easy to
        // read; the plain control bar blends with the video behind it.
        win::set_bar_transparency(self.bar_transparency_percent());
        if force || geom != self.last_bar_geom {
            self.last_bar_geom = geom;
            self.bar.window().set_size(PhysicalSize::new(w, h));
            self.bar.window().set_position(PhysicalPosition::new(x, y));
            // The bar layout uses these logical sizes instead of the window root
            // item, which does not follow programmatic resizes on Windows.
            let log_w = (w as f32 / scale).round();
            let log_h = (h as f32 / scale).round();
            if (self.bar.get_win_w() - log_w).abs() > 0.5 {
                self.bar.set_win_w(log_w);
            }
            if (self.bar.get_win_h() - log_h).abs() > 0.5 {
                self.bar.set_win_h(log_h);
            }
        }
        // Tier props are refreshed on every call too: a DPI move can change the
        // logical width (and so the tier) without changing the physical size.
        if (self.bar.get_bar_k() - k).abs() > 0.001 {
            self.bar.set_bar_k(k);
        }
        if (self.bar.get_bar_pad() - pad).abs() > 0.5 {
            self.bar.set_bar_pad(pad);
        }
        if self.bar.get_bar_compact() != compact {
            self.bar.set_bar_compact(compact);
        }
        if (self.bar.get_menu_panel_w() - panel_w).abs() > 0.5 {
            self.bar.set_menu_panel_w(panel_w);
        }
        let fullscreen = self.app.window().is_fullscreen();
        if self.bar.get_fullscreen() != fullscreen {
            self.bar.set_fullscreen(fullscreen);
        }
    }

    /// Sets up the "next episode" button and card for the series being played.
    /// The episode list comes from the open detail page when it is the same
    /// series (started from the detail page); otherwise the meta addon is
    /// asked in the background (e.g. playback started from "Fortsæt").
    fn init_next_episode(&mut self, target: &PlayTarget) {
        self.next_ep = None;
        self.next_prefetched = false;
        self.clear_next_thumb();
        self.next_released = None;
        self.next_aired = true;
        self.next_dismissed = false;
        self.cancel_next_flow(true);
        self.bar.set_has_next(false);
        self.hide_banner();
        let (Some(season), Some(episode)) = (target.season, target.episode) else {
            return;
        };
        let state = crate::bridge::app_state();
        self.banner_enabled =
            crate::load_settings_inner(&state.kv).next_episode_enabled;
        if let Some(d) = self
            .detail
            .clone()
            .filter(|d| d.is_series && d.content_id == target.content_id)
        {
            let all = flatten_episodes(&d.seasons);
            if let Some(next) = next_episode_after(&all, season, episode) {
                let nt = PlayTarget {
                    content_id: d.content_id.clone(),
                    detail_id: d.content_id.clone(),
                    media_type: d.media_type.clone(),
                    video_id: next.id.clone(),
                    play_id: next.id.clone(),
                    tmdb_id: d.tmdb_id.clone(),
                    season: Some(next.season),
                    episode: Some(next.episode),
                    title: d.title.clone(),
                    episode_title: next.title.clone(),
                    start_secs: None,
                };
                let thumb = next.thumb.or_else(|| d.backdrop_url.clone());
                self.set_next_episode(nt, thumb, next.released.clone());
            }
            return;
        }
        let tx = self.tx.clone();
        let (mt, id) = (target.media_type.clone(), target.content_id.clone());
        self.rt.spawn(async move {
            let res = crate::fetch_meta_details(state, mt, id.clone()).await;
            let _ = tx.send(Msg::NextEp {
                content_id: id,
                season,
                episode,
                result: res,
            });
        });
    }

    /// Stores the next episode: shows the bar button when it has aired and
    /// fills the card (title "S1 E2 • title", episode still or series
    /// backdrop, aired status).
    fn set_next_episode(
        &mut self,
        target: PlayTarget,
        thumb: Option<String>,
        released: Option<String>,
    ) {
        let (Some(season), Some(episode)) = (target.season, target.episode) else {
            return;
        };
        let code = format!("S{season} E{episode}");
        let ep_title = target.episode_title.trim();
        let title = if ep_title.is_empty() {
            code
        } else {
            format!("{code} • {ep_title}")
        };
        self.banner.set_title_text(shared(&title));
        let thumb = thumb.filter(|u| !u.trim().is_empty());
        if self.next_thumb_url != thumb
            && let Some(old) = image_url_opt(&self.next_thumb_url)
        {
            self.images.remove(&old);
        }
        let img = self.image_for(thumb.as_deref(), 360);
        self.banner.set_has_thumb(thumb.is_some());
        self.banner.set_thumb(img);
        self.next_thumb_url = thumb;
        self.next_ep = Some(target);
        self.next_prefetched = false;
        self.next_aired = has_episode_aired(released.as_deref());
        self.next_released = released;
        self.next_dismissed = false;
        self.cancel_next_flow(true);
        self.bar
            .set_has_next(self.banner_enabled && self.next_aired);
        self.update_banner();
    }

    /// Meta arrived for a series started outside the detail page. Ignored when
    /// the user has closed the player or moved to another episode.
    fn on_next_ep_meta(
        &mut self,
        content_id: String,
        season: i32,
        episode: i32,
        res: Result<Value, String>,
    ) {
        let Some(play) = self.play.as_ref() else {
            return;
        };
        if !self.player_active
            || play.content_id != content_id
            || play.season != Some(season)
            || play.episode != Some(episode)
            || self.next_ep.is_some()
        {
            return;
        }
        let Ok(meta) = res else {
            return;
        };
        let videos: Vec<Value> = meta
            .get("videos")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let groups = detail_visible_seasons(
            parse_episode_groups(&content_id, &videos),
            self.show_specials,
        );
        let all = flatten_episodes(&groups);
        let Some(next) = next_episode_after(&all, season, episode) else {
            return;
        };
        let series_title =
            vstr(&meta, &["name", "title"]).unwrap_or_else(|| play.title.clone());
        let media_type = play.content_type.clone();
        let tmdb = tmdb_from_id(&content_id)
            .or_else(|| vstr(&meta, &["tmdb_id", "tmdbId"]));
        let backdrop = vstr(&meta, &["background", "banner"]);
        let nt = PlayTarget {
            detail_id: content_id.clone(),
            content_id,
            media_type,
            video_id: next.id.clone(),
            play_id: next.id.clone(),
            tmdb_id: tmdb,
            season: Some(next.season),
            episode: Some(next.episode),
            title: series_title,
            episode_title: next.title.clone(),
            start_secs: None,
        };
        let thumb = next.thumb.or(backdrop);
        self.set_next_episode(nt, thumb, next.released.clone());
    }

    /// Pushes the card's status line and action pill from the current state:
    /// "Finding source…" while searching, "Playing via X in 3s…" during the
    /// countdown, "Airs date" for an unaired episode, and "Watch"/"Unaired"
    /// as the pill text. The card grows by one line while a status is shown.
    fn refresh_banner_status(&mut self) {
        let mut status = String::new();
        if self.next_searching {
            status = self.t("Finder kilde…", "Finding source…");
        } else if let (Some(left), Some(picked)) =
            (self.next_countdown, self.next_picked.as_ref())
        {
            let raw = picked.name.trim();
            let name = if raw.is_empty() {
                picked.provider.trim()
            } else {
                raw
            };
            status = if self.lang_en {
                format!("Playing via {name} in {left}s…")
            } else {
                format!("Afspiller via {name} om {left}s…")
            };
        } else if !self.next_aired {
            let date = self
                .next_released
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("TBA");
            status = if self.lang_en {
                format!("Airs {date}")
            } else {
                format!("Sendes {date}")
            };
        }
        let action = if self.next_aired {
            self.t("Se", "Watch")
        } else {
            self.t("Ikke sendt endnu", "Unaired")
        };
        self.banner.set_status_text(shared(&status));
        self.banner.set_action_text(shared(&action));
        self.banner.set_playable(self.next_aired);
        let has_status = !status.is_empty();
        if self.banner.get_has_status() != has_status {
            self.banner.set_has_status(has_status);
            self.last_banner_geom = (0, 0, 0, 0);
            self.position_banner(None);
        }
    }

    /// Stops a running next-episode search or countdown and bumps the search
    /// generation so late stream events from it are ignored. Pass `true` to
    /// also stop the backend search; pass `false` when its search keeps running
    /// for the stream list.
    fn cancel_next_flow(&mut self, cancel_search: bool) {
        let old_gen = self.next_search_gen;
        self.next_search_gen = self.next_search_gen.wrapping_add(1);
        if cancel_search {
            crate::cancel_stream_search(old_gen);
        }
        self.next_searching = false;
        self.next_search_deadline = 0;
        self.next_candidates.clear();
        self.next_picked = None;
        self.next_countdown = None;
        self.next_countdown_at = 0;
        self.refresh_banner_status();
    }

    /// Swipe right on the card (official `dismissNextEpisode`): cancels any
    /// search or countdown and keeps the card hidden for this episode. The bar
    /// pill (or N) starts the next-episode flow again.
    fn dismiss_next_banner(&mut self) {
        self.cancel_next_flow(true);
        self.next_auto_pending = false;
        self.next_auto_triggered = true;
        self.next_dismissed = true;
        self.update_banner();
    }

    /// Picks the stream to auto-play: official manual-mode default (prefer
    /// binge group) accepts only a playable stream from the same release
    /// group as the stream now playing.
    fn pick_next_stream(&self) -> Option<StreamChoice> {
        let group = self.current_binge_group.as_deref()?.trim();
        if group.is_empty() {
            return None;
        }
        self.next_candidates
            .iter()
            .find(|c| {
                c.playable
                    && !c.url.trim().starts_with("magnet:")
                    && c.binge_group.as_deref().map(str::trim) == Some(group)
            })
            .cloned()
    }

    /// Settles a running next-episode search: a stream from the current
    /// binge group starts the 3 s countdown; otherwise the player closes and
    /// the stream list for the next episode opens (official manual selection).
    fn decide_next_episode(&mut self, search_done: bool) {
        if !self.next_searching {
            return;
        }
        self.next_searching = false;
        self.next_search_deadline = 0;
        let search_gen = self.next_search_gen;
        if let Some(picked) = self.pick_next_stream() {
            self.next_picked = Some(picked);
            self.next_countdown = Some(NEXT_EPISODE_COUNTDOWN_SECS);
            self.next_countdown_at = win::epoch_ms() + 1000;
            self.refresh_banner_status();
            // The remaining providers are not needed once the stream is picked.
            crate::cancel_stream_search(search_gen);
            return;
        }
        let Some(target) = self.next_ep.clone() else {
            self.next_auto_pending = false;
            self.cancel_next_flow(true);
            return;
        };
        let was_auto = self.next_auto_pending;
        self.next_auto_pending = false;
        let candidates = std::mem::take(&mut self.next_candidates);
        if was_auto {
            // Autoplay found no stream from the same binge group: keep the
            // episode playing and leave the up-next card for a manual pick.
            self.cancel_next_flow(true);
            self.update_banner();
            return;
        }
        self.cancel_next_flow(false);
        self.open_next_streams_from_search(target, search_gen, candidates, search_done);
    }

    /// Advances the next-episode search timeout and countdown. Runs every
    /// tick while the player is active, also when another window is in front.
    fn tick_next_episode(&mut self) {
        let now = win::epoch_ms();
        if let Some(left) = self.still_watching_left {
            if now >= self.still_watching_at {
                if left <= 1 {
                    // No answer: stop playback and return to the app.
                    self.clear_still_watching();
                    self.close_player();
                    return;
                }
                self.still_watching_left = Some(left - 1);
                self.still_watching_at = now + 1000;
                self.push_still_watching_text();
            }
            return;
        }
        if self.next_searching && now >= self.next_search_deadline {
            self.decide_next_episode(false);
            return;
        }
        let Some(left) = self.next_countdown else {
            return;
        };
        if now < self.next_countdown_at {
            return;
        }
        if left <= 1 {
            if let Some(picked) = self.next_picked.clone() {
                self.start_next_episode(picked);
            }
            return;
        }
        self.next_countdown = Some(left - 1);
        self.next_countdown_at = now + 1000;
        self.refresh_banner_status();
    }

    /// Countdown finished: saves progress (which marks the episode watched),
    /// keeps the player open and starts the next episode with the picked
    /// stream (official `switchToEpisodeStream`).
    fn start_next_episode(&mut self, picked: StreamChoice) {
        let Some(mut target) = self.next_ep.clone() else {
            self.cancel_next_flow(true);
            return;
        };
        let is_auto = self.next_auto_pending;
        self.next_auto_pending = false;
        target.start_secs =
            self.resume_secs(&target.content_id, target.season, target.episode);
        self.next_searching = false;
        self.next_search_deadline = 0;
        self.next_picked = None;
        self.next_countdown = None;
        self.next_countdown_at = 0;
        self.next_candidates.clear();
        let old_search_gen = self.next_search_gen;
        self.next_search_gen = self.next_search_gen.wrapping_add(1);
        crate::cancel_stream_search(old_search_gen);
        self.save_progress(true);
        self.start_play(target, picked);
        // Count episodes that started on their own; any manual switch resets
        // the streak. The "Still watching?" prompt pauses the new episode.
        self.consecutive_auto_plays = if is_auto {
            self.consecutive_auto_plays.saturating_add(1)
        } else {
            0
        };
        if is_auto && self.player_active && self.should_prompt_still_watching() {
            self.enter_still_watching_prompt();
        }
    }

    /// Next-episode button/card (official `playNextEpisode`): the current
    /// episode keeps playing while the card shows "Finding source…". A stream
    /// from the same binge group plays after a 3 s countdown; otherwise the
    /// stream list for the next episode opens. Ignored while a search or
    /// countdown runs and for an episode that has not aired.
    fn request_next_episode(&mut self) {
        if !self.player_active || !self.next_aired || self.still_watching_left.is_some() {
            return;
        }
        if self.next_searching || self.next_countdown.is_some() {
            return;
        }
        let Some(target) = self.next_ep.clone() else {
            return;
        };
        if !self.banner_enabled {
            self.open_next_streams(target);
            return;
        }
        self.cancel_next_flow(true);
        self.next_dismissed = false;
        self.next_searching = true;
        self.next_search_gen = self.next_search_gen.wrapping_add(1);
        let search_gen = self.next_search_gen;
        // Keep an in-flight Sources search alive: the next-episode card must
        // not leave the Sources menu loading forever.
        crate::begin_stream_search_keeping(search_gen, &[self.sources_gen]);
        self.next_search_deadline = win::epoch_ms() + NEXT_EPISODE_SEARCH_MS;
        self.refresh_banner_status();
        self.update_banner();
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::start_stream_search(
                app,
                state,
                crate::StreamSearchRequest {
                    media_type: target.media_type.clone(),
                    id: target.play_id.clone(),
                    tmdb_id: target.tmdb_id.clone(),
                    season: target.season,
                    episode: target.episode,
                    search_gen,
                    refresh: false,
                },
            )
            .await
            .map(|a| a.total);
            let _ = tx.send(Msg::NextStreamAck {
                search_gen,
                result: res,
            });
        });
    }

    /// Result of starting the next-episode search: an error settles the
    /// search at once (the streams page then reports the error).
    fn on_next_stream_ack(
        &mut self,
        search_gen: u64,
        res: Result<usize, String>,
    ) {
        if search_gen != self.next_search_gen || !self.next_searching {
            return;
        }
        if res.is_err() {
            let was_auto = self.next_auto_pending;
            self.next_auto_pending = false;
            self.cancel_next_flow(true);
            if was_auto {
                self.update_banner();
                return;
            }
            if let Some(target) = self.next_ep.clone() {
                self.open_next_streams(target);
            }
        }
    }

    /// Saves progress, closes the player and opens the stream list for the
    /// next episode (resumes it when partly watched).
    fn open_next_streams(&mut self, mut target: PlayTarget) {
        target.start_secs =
            self.resume_secs(&target.content_id, target.season, target.episode);
        self.close_player();
        self.open_streams(target);
    }

    /// Opens the stream list for the next episode from a search that already
    /// started. Existing results show at once and the same search keeps feeding
    /// the list until `streams:done`, so no second search is needed.
    fn open_next_streams_from_search(
        &mut self,
        mut target: PlayTarget,
        search_gen: u64,
        candidates: Vec<StreamChoice>,
        search_done: bool,
    ) {
        target.start_secs =
            self.resume_secs(&target.content_id, target.season, target.episode);
        self.close_player_preserving_next_search();
        self.enter_streams_page(&target, search_gen, candidates, !search_done);
    }

    /// Shows the next-episode card when the video is in its last 1 % (official
    /// default threshold 99 %; also when the video ended), and while a search
    /// or countdown runs. A dismissed card stays hidden at the threshold until
    /// the next episode. Hidden while a menu is open or the player is not the
    /// active window.
    fn update_banner(&mut self) {
        let threshold_secs = self.pref_next_threshold_secs;
        let at_end = self.player_dur > 60.0
            && (self.player_ended
                || if threshold_secs == 0 {
                    self.player_pos / self.player_dur >= NEXT_EPISODE_THRESHOLD
                } else {
                    self.player_pos >= self.player_dur - threshold_secs as f64
                });
        let flow = self.next_searching || self.next_countdown.is_some();
        // Warm the next episode's streams near the end, so the next-episode
        // search (card or stream list) finds them in the cache.
        if self.player_active
            && !self.next_prefetched
            && !self.player_paused
            && self.next_aired
            && self.player_dur > 60.0
            && self.player_pos / self.player_dur >= NEXT_EPISODE_PREFETCH_THRESHOLD
            && let Some(next) = self.next_ep.clone()
        {
            self.next_prefetched = true;
            self.prefetch_streams(
                &next.media_type,
                &next.play_id,
                next.tmdb_id.as_deref(),
                next.season,
                next.episode,
            );
        }
        // Auto-play: start the next-episode flow once when the threshold is
        // reached. Without a stream from the same binge group the flow stops
        // and the card stays up for a manual choice (see decide_next_episode).
        if self.player_active
            && at_end
            && !self.player_paused
            && !flow
            && !self.next_auto_triggered
            && self.pref_auto_play_next
            && self.banner_enabled
            && self.next_ep.is_some()
            && self.next_aired
            && !self.next_dismissed
            && self.still_watching_left.is_none()
        {
            self.next_auto_triggered = true;
            self.next_auto_pending = true;
            self.request_next_episode();
            return;
        }
        let show = self.player_active
            && self.main_hwnd != 0
            && self.next_ep.is_some()
            && self.banner_enabled
            && (flow || (at_end && !self.next_dismissed))
            && self.player_menu == 0
            && win::main_visible(self.main_hwnd)
            && win::app_is_active(self.main_hwnd);
        if show == self.banner_visible {
            return;
        }
        if !show {
            self.hide_banner();
            return;
        }
        self.banner_visible = true;
        self.last_banner_geom = (0, 0, 0, 0);
        let _ = self.banner.window().show();
        let bh = win::hwnd_from_window(self.banner.window());
        win::hook_banner_window(bh, self.tx.clone());
        self.position_banner(None);
    }

    fn hide_banner(&mut self) {
        if self.banner_visible {
            self.banner_visible = false;
            let _ = self.banner.window().hide();
            self.last_banner_geom = (0, 0, 0, 0);
        }
    }

    /// Places the card above the bar's area in the bottom-right corner of the
    /// video, with the same right padding as the bar. `geom` carries the client
    /// geometry `tick_player` already read this tick.
    fn position_banner(&mut self, geom: Option<(i32, i32, u32, u32)>) {
        if !self.banner_visible || self.main_hwnd == 0 {
            return;
        }
        let Some((ox, oy, cw, ch)) = geom.or_else(|| win::client_geometry(self.main_hwnd))
        else {
            return;
        };
        if cw < 64 || ch < 64 {
            return;
        }
        let scale = self.app.window().scale_factor().max(0.5);
        let (k, pad, _compact) = bar_tier_for(cw as f32 / scale, self.pref_bar_scale);
        let bh_log = if self.banner.get_has_status() {
            BANNER_H_STATUS
        } else {
            BANNER_H
        };
        let bw = (BANNER_W * k * scale).round() as u32;
        let bh = (bh_log * k * scale).round() as u32;
        let gap = (12.0 * k * scale).round() as i32;
        let bar_h = (PLAYER_BAR_H * k * scale).round() as i32;
        let x = ox + cw as i32 - bw as i32 - (pad * scale).round() as i32;
        let y = oy + ch as i32 - bar_h - bh as i32 - gap;
        let rect = (x, y, bw, bh);
        if rect == self.last_banner_geom {
            return;
        }
        self.last_banner_geom = rect;
        win::set_banner_rect(x - ox, y - oy, bw, bh);
        win::set_banner_region(bw, bh, (16.0 * k * scale).round() as u32);
        let log_w = (bw as f32 / scale).round();
        let log_h = (bh as f32 / scale).round();
        if (self.banner.get_win_w() - log_w).abs() > 0.5 {
            self.banner.set_win_w(log_w);
        }
        if (self.banner.get_win_h() - log_h).abs() > 0.5 {
            self.banner.set_win_h(log_h);
        }
        if (self.banner.get_k() - k).abs() > 0.001 {
            self.banner.set_k(k);
        }
        self.banner.window().set_size(PhysicalSize::new(bw, bh));
        self.banner.window().set_position(PhysicalPosition::new(x, y));
    }

    fn toggle_fullscreen(&mut self) {
        let fs = self.app.window().is_fullscreen();
        self.app.window().set_fullscreen(!fs);
        self.show_bar();
    }

    /// Maximizes or restores the video window (double-click on the free area
    /// of the player bar's control row, `row-ta`). Leaves fullscreen first
    /// when needed.
    fn toggle_maximize(&mut self) {
        let maximized = self.app.window().is_maximized();
        if self.app.window().is_fullscreen() {
            self.app.window().set_fullscreen(false);
        }
        self.app.window().set_maximized(!maximized);
        self.show_bar();
    }

    fn toggle_pause(&mut self) {
        if !self.player_active {
            return;
        }
        let state = crate::bridge::app_state();
        if self.player_ended && self.live_play.is_none() {
            let _ = crate::player_seek(state, 0.0);
            let _ = crate::player_set_paused(crate::bridge::app_state(), false);
            self.player_paused = false;
            self.player_ended = false;
            self.player_pos = 0.0;
            self.player_buffered = 0.0;
        } else {
            let target = !self.player_paused;
            if !target && self.still_watching_left.is_some() {
                self.clear_still_watching();
                self.consecutive_auto_plays = 0;
            }
            let _ = crate::player_set_paused(state, target);
            self.player_paused = target;
            if !target && self.live_play.is_none() {
                // Check the Nuvio server again when playback resumes: another
                // player may have watched further while this one was paused.
                self.refresh_progress_silently();
            }
        }
        self.push_bar_state();
        self.show_bar();
    }

    fn change_volume(&mut self, delta: f64) {
        let state = crate::bridge::app_state();
        let target = (self.player_volume + delta).clamp(0.0, 200.0);
        let _ = crate::player_set_volume(state, target);
        self.player_volume = target;
        self.bar.set_volume(((target / 100.0) as f32).clamp(0.0, 2.0));
        self.bar.set_vol_text(shared(&format!("{:.0}%", target)));
        self.show_bar();
    }

    fn pick_subtitle(&mut self, id: &str) {
        let state = crate::bridge::app_state();
        if id == "-1" {
            self.external_sub_selected = None;
            self.sub_lang_key = "__off__".to_string();
            let _ = crate::player_set_subtitle(state, "no".to_string());
            for t in &mut self.player_subs {
                t.selected = false;
            }
        } else if let Some(rest) = id.strip_prefix("addon:") {
            if let Ok(idx) = rest.parse::<usize>()
                && let Some(sub) = self.addon_subs.get(idx).cloned()
            {
                self.external_sub_selected = Some(idx);
                self.sub_lang_key = subtitle_group_key(&sub.lang);
                let _ = crate::player_clear_external_subtitles(crate::bridge::app_state());
                let _ = crate::player_add_subtitle_url(crate::bridge::app_state(), sub.url.clone());
                let _ = crate::player_set_subtitle_visible(crate::bridge::app_state(), true);
                for t in &mut self.player_subs {
                    t.selected = false;
                }
            }
        } else if let Ok(tid) = id.parse::<i64>() {
            self.external_sub_selected = None;
            if let Some(t) = self.player_subs.iter().find(|t| t.id == tid && !t.external) {
                self.sub_lang_key = subtitle_group_key(&t.lang);
            }
            let _ = crate::player_set_subtitle(state, tid.to_string());
            for t in &mut self.player_subs {
                t.selected = t.id == tid && !t.external;
            }
        }
        self.reset_sub_sync();
        self.sync_bar_models();
        self.show_bar();
    }

    /// Picks a language row in the subtitle menu. "Off" turns subtitles off;
    /// any other row only changes which language's options are listed.
    fn pick_subtitle_lang(&mut self, key: &str) {
        if key == "__off__" {
            self.pick_subtitle("-1");
            return;
        }
        let known = self
            .player_subs
            .iter()
            .any(|t| !t.external && subtitle_group_key(&t.lang) == key)
            || self
                .addon_subs
                .iter()
                .any(|s| subtitle_group_key(&s.lang) == key);
        if !known {
            return;
        }
        self.sub_lang_key = key.to_string();
        self.sync_bar_models();
        self.show_bar();
    }

    fn on_video_action(&mut self, action: VideoAction) {
        if !self.player_active {
            return;
        }
        let state = crate::bridge::app_state();
        match action {
            VideoAction::TogglePause => self.toggle_pause(),
            VideoAction::SeekRelative(d) => {
                if self.live_play.is_some() {
                    return;
                }
                let mut target = (self.player_pos + d).max(0.0);
                if self.player_dur > 0.0 {
                    target = target.min((self.player_dur - 0.5).max(0.0));
                }
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.push_bar_state();
                self.show_bar();
            }
            VideoAction::VolumeDelta(d) => self.change_volume(d),
            VideoAction::ToggleFullscreen => self.toggle_fullscreen(),
            VideoAction::ShowBar => self.show_bar(),
            VideoAction::Mute => {
                let target = if self.player_volume > 0.5 { 0.0 } else { 100.0 };
                let _ = crate::player_set_volume(state, target);
                self.player_volume = target;
                self.bar.set_volume(((target / 100.0) as f32).clamp(0.0, 2.0));
                self.bar.set_vol_text(shared(&format!("{:.0}%", target)));
                self.show_bar();
            }
            VideoAction::NextEpisode => {
                if self.live_play.is_some() {
                    return;
                }
                self.next_auto_pending = false;
                self.next_auto_triggered = true;
                self.request_next_episode();
            }
            VideoAction::HoldSpeedStart => {
                if self.live_play.is_none()
                    && self.pref_hold_to_speed
                    && !self.hold_speed_active
                {
                    let speed =
                        crate::video_options::normalize_hold_speed(self.pref_hold_speed_value);
                    self.hold_prev_speed = Some(self.player_speed);
                    let _ = crate::player_set_speed(state, speed);
                    self.hold_speed_active = true;
                    self.bar.set_speed_text(shared(&fmt_speed(speed)));
                }
            }
            VideoAction::HoldSpeedEnd => {
                if self.hold_speed_active {
                    self.hold_speed_active = false;
                    let restore = self.hold_prev_speed.take().unwrap_or(self.player_speed);
                    self.player_speed = restore;
                    let _ = crate::player_set_speed(state, restore);
                    self.bar.set_speed_text(shared(&fmt_speed(restore)));
                }
            }
            VideoAction::DismissNext => self.dismiss_next_banner(),
            VideoAction::PrevChannel => {
                if self.live_play.is_some() {
                    self.zap_live_channel(-1);
                }
            }
            VideoAction::NextChannel => {
                if self.live_play.is_some() {
                    self.zap_live_channel(1);
                }
            }
            VideoAction::Close => self.close_player(),
        }
    }

    /// Sets the audio delay (mpv `audio-delay`) and stores it when "remember
    /// audio delay" is on.
    fn set_audio_delay(&mut self, ms: i64) {
        self.audio_delay_ms = ms.clamp(-60_000, 60_000);
        let state = crate::bridge::app_state();
        let _ = crate::player_set_audio_delay(state, self.audio_delay_ms);
        self.bar
            .set_audio_delay_text(shared(&format_sub_delay(self.audio_delay_ms)));
        if self.pref_remember_audio_delay {
            let ms = self.audio_delay_ms;
            let _ = self.save_playback_pref_edit(|s| s.audio_delay_ms = ms);
        }
    }

    /// Shows the manual skip pill for an active IntroDB segment and seeks past
    /// it at once when the segment kind's auto-skip flag is on. Each segment
    /// is auto-skipped at most once per playback, and a manual skip hides the
    /// pill for that segment.
    fn update_skip(&mut self) {
        if !self.player_active {
            return;
        }
        let mut pill = String::new();
        if self.player_dur > 0.0 && !self.skip_segments.is_empty() && self.pref_skip_intro {
            {
                let mut pos = self.player_pos;
                for _ in 0..2 {
                    let Some((idx, seg)) = crate::skip::active_skip(&self.skip_segments, pos)
                    else {
                        break;
                    };
                    let seg = seg.clone();
                    if self.skip_auto_done.get(idx).copied().unwrap_or(true) {
                        break;
                    }
                    let auto = seg.kind.auto_enabled(
                        self.pref_auto_skip_intro,
                        self.pref_auto_skip_recap,
                        self.pref_auto_skip_outro,
                    );
                    if !auto {
                        pill = self.t(seg.kind.label_da(), seg.kind.label_en());
                        break;
                    }
                    if let Some(slot) = self.skip_auto_done.get_mut(idx) {
                        *slot = true;
                    }
                    let target = (seg.end + 0.05).min(self.player_dur);
                    let _ = crate::player_seek(crate::bridge::app_state(), target);
                    self.player_pos = target;
                    self.last_pos_secs = target.max(0.0) as u64;
                    if !self.bar.get_dragging() {
                        self.bar.set_position(target as f32);
                        self.bar.set_pos_text(shared(&fmt_time(target)));
                    }
                    pos = target;
                }
            }
        }
        if self.skip_text != pill {
            self.skip_text = pill;
            self.bar.set_skip_text(shared(&self.skip_text));
        }
    }

    /// Manual skip: jumps to the end of the segment under the playhead and
    /// hides the pill for the rest of this playback.
    fn skip_active_segment(&mut self) {
        let Some((idx, seg)) = crate::skip::active_skip(&self.skip_segments, self.player_pos)
        else {
            return;
        };
        let seg = seg.clone();
        if let Some(slot) = self.skip_auto_done.get_mut(idx) {
            *slot = true;
        }
        let end = seg.end + 0.05;
        let target = if self.player_dur > 0.0 {
            end.min(self.player_dur)
        } else {
            end
        };
        let _ = crate::player_seek(crate::bridge::app_state(), target);
        self.player_pos = target;
        self.push_bar_state();
    }

    /// Starts the IntroDB segments lookup for the title being played. Only
    /// IMDb ids (tt...) can be looked up; other ids skip the request.
    fn spawn_skip_segments(&mut self, target: &PlayTarget) {
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        if !settings.skip_intro_enabled {
            return;
        }
        let Some(imdb) = [target.content_id.as_str(), target.play_id.as_str()]
            .iter()
            .map(|s| s.trim())
            .find(|s| s.starts_with("tt") && s.len() > 2)
            .map(str::to_string)
        else {
            return;
        };
        // Episodes use the series lookup; titles without a season/episode
        // (movies) use the movie lookup.
        let (season, episode) = match (target.season, target.episode) {
            (Some(s), Some(e)) => (Some(s), Some(e)),
            _ => (None, None),
        };
        let base_url = settings.introdb_url.clone();
        let generation = self.skip_gen;
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(result) =
                crate::skip::fetch_introdb_segments(&base_url, &imdb, season, episode).await
            {
                let _ = tx.send(Msg::SkipSegments {
                    generation,
                    result: Ok(result),
                });
            }
        });
    }

    fn push_still_watching_text(&mut self) {
        let left = self.still_watching_left.unwrap_or(0);
        self.bar
            .set_still_watching_left(shared(&format!("{left}s")));
    }

    fn clear_still_watching(&mut self) {
        if self.still_watching_left.take().is_some() {
            self.bar.set_still_watching(false);
            self.layout_bar(true, None);
        }
    }

    /// Official `shouldEnterStillWatchingPrompt`: only after several
    /// auto-played episodes in a row.
    fn should_prompt_still_watching(&self) -> bool {
        let threshold = self.pref_still_watching_threshold.clamp(2, 6);
        self.pref_still_watching && self.consecutive_auto_plays >= threshold
    }

    /// Refreshes the cached playback settings after Settings → Playback saved
    /// a change (and when the settings page is (re)filled).
    fn sync_playback_prefs(&mut self) {
        let state = crate::bridge::app_state();
        let s = crate::load_settings_inner(&state.kv);
        self.pref_skip_intro = s.skip_intro_enabled;
        self.pref_auto_skip_intro = s.auto_skip_intro;
        self.pref_auto_skip_recap = s.auto_skip_recap;
        self.pref_auto_skip_outro = s.auto_skip_outro;
        self.pref_auto_play_next = s.auto_play_next_episode;
        self.pref_next_threshold_secs = s.next_episode_threshold_secs;
        self.pref_still_watching = s.still_watching_enabled;
        self.pref_still_watching_threshold = s.still_watching_threshold;
        self.pref_remember_audio_delay = s.remember_audio_delay;
        self.pref_hold_to_speed = s.hold_to_speed_enabled;
        self.pref_hold_speed_value = s.hold_to_speed_value;
        self.pref_hide_mouse_secs = hide_mouse_secs_value(s.hide_mouse_secs);
        self.pref_controls_transparency = controls_transparency_value(s.controls_transparency);
        self.pref_bar_scale = bar_scale_value(s.bar_scale);
        win::set_bar_transparency(self.bar_transparency_percent());
        win::set_hold_to_speed(s.hold_to_speed_enabled && self.live_play.is_none());
    }

    /// Pauses the new episode and asks "Still watching?" with a 60 s
    /// countdown; no answer closes the player (official behaviour).
    fn enter_still_watching_prompt(&mut self) {
        if self.still_watching_left.is_some() {
            return;
        }
        let _ = crate::player_set_paused(crate::bridge::app_state(), true);
        self.player_paused = true;
        self.bar.set_paused(true);
        self.cancel_next_flow(true);
        self.player_menu = 0;
        self.bar.set_menu(0);
        win::set_bar_menu_open(false);
        self.still_watching_left = Some(STILL_WATCHING_COUNTDOWN_SECS);
        self.still_watching_at = win::epoch_ms() + 1000;
        self.bar.set_still_watching(true);
        self.push_still_watching_text();
        self.show_bar();
    }

    fn still_watching_continue(&mut self) {
        if self.still_watching_left.is_none() {
            return;
        }
        self.clear_still_watching();
        self.consecutive_auto_plays = 0;
        let _ = crate::player_set_paused(crate::bridge::app_state(), false);
        self.player_paused = false;
        self.push_bar_state();
        self.show_bar();
    }

    fn set_sub_delay(&mut self, ms: i64) {
        self.sub_delay_ms = ms;
        let state = crate::bridge::app_state();
        let _ = crate::player_set_subtitle_delay(state, ms);
        let txt = format_sub_delay(ms);
        self.bar.set_sub_delay_text(shared(&txt));
    }

    /// A manual delay edit invalidates the picked Auto Sync line, so the check
    /// mark and the delay in the status line do not contradict the new value.
    fn clear_sync_pick(&mut self) {
        let had_applied = self.sync_applied_ms.take().is_some();
        let had_selected = self.sync_selected_cue.take().is_some();
        if had_applied || had_selected {
            self.push_sync_state();
        }
    }

    fn active_addon_sub(&self) -> Option<usize> {
        let idx = self.external_sub_selected?;
        if idx < self.addon_subs.len() {
            Some(idx)
        } else {
            None
        }
    }

    /// Pushes the Auto Sync block in the subtitle menu: button state, status
    /// text and the subtitle lines around the captured time.
    fn push_sync_state(&mut self) {
        let enabled = self.active_addon_sub().is_some();
        let status = if !enabled {
            self.t(
                "Vælg en addon-undertekst først.",
                "Select an addon subtitle first.",
            )
        } else if self.sync_loading {
            self.t("Henter tekstlinjer…", "Loading subtitle lines…")
        } else if self.sync_error {
            self.t(
                "Kunne ikke hente tekstlinjer.",
                "Unable to load subtitle lines.",
            )
        } else if self.sync_captured_ms.is_some() && self.sync_cues.is_empty() {
            self.t("Ingen tekstlinjer fundet.", "No subtitle lines found.")
        } else if self.sync_captured_ms.is_none() {
            self.t(
                "Pause ved en kendt replik og tryk Fang linje.",
                "Pause at a known line and press Capture.",
            )
        } else if let Some(cap) = self.sync_captured_ms {
            if let Some(delay) = self.sync_applied_ms {
                format!(
                    "{} {} - {} {}",
                    self.t("Fanget ved", "Captured at"),
                    crate::player_assets::format_cue_clock(cap),
                    self.t("forsinkelse", "delay"),
                    format_sub_delay(delay),
                )
            } else {
                format!(
                    "{} {} - {}",
                    self.t("Fanget ved", "Captured at"),
                    crate::player_assets::format_cue_clock(cap),
                    self.t("vælg den linje, der passer.", "pick the matching line.")
                )
            }
        } else {
            String::new()
        };
        let mut items: Vec<CueItem> = Vec::new();
        if enabled
            && !self.sync_loading
            && !self.sync_error
            && let Some(cap) = self.sync_captured_ms
        {
            for i in nearby_cue_indices(&self.sync_cues, cap, SUB_SYNC_WINDOW_MS, SUB_SYNC_CUE_MAX)
            {
                let cue = &self.sync_cues[i];
                items.push(CueItem {
                    id: shared(&i.to_string()),
                    time: shared(&cue.time_label),
                    text: shared(&cue.text),
                    selected: self.sync_selected_cue == Some(i),
                });
            }
        }
        self.bar.set_sync_enabled(enabled);
        self.bar
            .set_sync_error(enabled && self.sync_error && !self.sync_loading);
        self.bar.set_sync_status(shared(&status));
        if update_cue_model(&self.sync_cues_model, items) {
            self.sync_cues_reset_tick = self.sync_cues_reset_tick.wrapping_add(1);
            self.bar.set_sync_cues_reset_tick(self.sync_cues_reset_tick);
        }
    }

    /// Clears Auto Sync data, e.g. when the subtitle or the video changes.
    fn reset_sub_sync(&mut self) {
        self.sync_gen = self.sync_gen.wrapping_add(1);
        self.sync_for = None;
        self.sync_loading = false;
        self.sync_error = false;
        self.sync_captured_ms = None;
        self.sync_applied_ms = None;
        self.sync_selected_cue = None;
        self.sync_cues.clear();
        self.push_sync_state();
        self.layout_bar(true, None);
    }

    /// Capture: remembers the current video time and shows the subtitle lines
    /// around it so the user can pick the matching line.
    fn sub_sync_capture(&mut self) {
        if self.active_addon_sub().is_none() {
            return;
        }
        self.sync_captured_ms = Some((self.player_pos * 1000.0).round().max(0.0) as i64);
        self.sync_applied_ms = None;
        self.sync_selected_cue = None;
        self.sync_error = false;
        self.sub_sync_load(false);
    }

    /// Reload: downloads the selected addon subtitle and parses its lines.
    /// Without `force` already loaded lines are reused.
    fn sub_sync_load(&mut self, force: bool) {
        let Some(idx) = self.active_addon_sub() else {
            return;
        };
        if !force && (self.sync_for == Some(idx) || self.sync_loading) {
            self.push_sync_state();
            return;
        }
        let url = self.addon_subs[idx].url.trim().to_string();
        let headers = self.active_play_headers.clone();
        self.sync_gen = self.sync_gen.wrapping_add(1);
        let gen_id = self.sync_gen;
        self.sync_loading = true;
        self.sync_error = false;
        self.sync_applied_ms = None;
        self.sync_selected_cue = None;
        self.sync_for = None;
        self.sync_cues.clear();
        self.push_sync_state();
        self.layout_bar(true, None);
        let tx = self.tx.clone();
        let state = crate::bridge::app_state();
        self.rt.spawn(async move {
            let res = match tokio::time::timeout(
                Duration::from_secs(20),
                crate::player_load_subtitle_cues(state, url, headers),
            )
            .await
            {
                Ok(r) => r,
                Err(_) => Err("Subtitle download timed out".to_string()),
            };
            let _ = tx.send(Msg::SubtitleCues {
                generation: gen_id,
                result: res,
            });
        });
    }

    /// Aligns the chosen subtitle line to the captured video time by setting
    /// the subtitle delay.
    fn sub_sync_apply_cue(&mut self, id: &str) {
        let Some(cap) = self.sync_captured_ms else {
            return;
        };
        let Ok(idx) = id.parse::<usize>() else {
            return;
        };
        let Some(cue) = self.sync_cues.get(idx) else {
            return;
        };
        if self.active_addon_sub().is_none() {
            return;
        }
        let delay = auto_sync_delay_ms(cap, cue.time_ms);
        self.set_sub_delay(delay);
        self.sync_applied_ms = Some(delay);
        self.sync_selected_cue = Some(idx);
        self.push_sync_state();
    }

    fn on_bar(&mut self, act: BarAct) {
        if !self.player_active {
            return;
        }
        // The "Still watching?" prompt owns the controls: no menus or next
        // episode flow may open on top of it.
        if self.still_watching_left.is_some()
            && !matches!(
                act,
                BarAct::PlayPause
                    | BarAct::StillWatchingContinue
                    | BarAct::StillWatchingExit
                    | BarAct::Close
            )
        {
            return;
        }
        // Live TV: seek, chapters, skip segments and next episode do not apply
        // to a live stream (the bar hides those controls in live mode too).
        if self.live_play.is_some()
            && matches!(
                act,
                BarAct::SeekBack
                    | BarAct::SeekForward
                    | BarAct::SeekTo(_)
                    | BarAct::SeekPreview(_)
                    | BarAct::SkipSegment
                    | BarAct::ChapterPicked(_)
                    | BarAct::NextEpisode
            )
        {
            return;
        }
        let state = crate::bridge::app_state();
        let refocus = !matches!(
            &act,
            BarAct::Volume(_)
                | BarAct::SeekPreview(_)
                | BarAct::NextEpisode
                | BarAct::Close
                | BarAct::AudioDelay(_)
                | BarAct::AudioDelayReset
                | BarAct::SkipSegment
                | BarAct::ChapterPicked(_)
                | BarAct::StillWatchingContinue
                | BarAct::StillWatchingExit
                | BarAct::SyncReload
                | BarAct::SyncCapture
                | BarAct::SyncCuePicked(_)
                | BarAct::SubtitleLangPicked(_)
                | BarAct::SourcesReload
                | BarAct::SourcesFilterPicked(_)
        );
        match act {
            BarAct::PlayPause => self.toggle_pause(),
            BarAct::SeekBack => {
                let target = (self.player_pos - 10.0).max(0.0);
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.push_bar_state();
                self.show_bar();
            }
            BarAct::SeekForward => {
                let mut target = self.player_pos + 10.0;
                if self.player_dur > 0.0 {
                    target = target.min((self.player_dur - 0.5).max(0.0));
                }
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.push_bar_state();
                self.show_bar();
            }
            BarAct::SeekTo(f) => {
                let frac = f.clamp(0.0, 1.0);
                let target = frac * self.player_dur;
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.push_bar_state();
                self.show_bar();
            }
            BarAct::SeekPreview(f) => {
                let frac = f.clamp(0.0, 1.0);
                self.bar
                    .set_pos_text(shared(&fmt_time(frac * self.player_dur)));
            }
            BarAct::Volume(v) => {
                let pct = (v * 100.0).clamp(0.0, 200.0);
                let _ = crate::player_set_volume(state, pct);
                self.player_volume = pct;
                self.bar.set_vol_text(shared(&format!("{:.0}%", pct)));
                win::touch();
                self.last_activity_seen = win::last_activity_ms();
            }
            BarAct::ToggleMenu(n) => {
                self.player_menu = if self.player_menu == n { 0 } else { n };
                self.bar.set_menu(self.player_menu);
                win::set_bar_menu_open(self.player_menu != 0);
                if self.player_menu == 4 {
                    self.open_sources_menu();
                }
                if self.player_menu == 1 {
                    self.refresh_audio_outputs();
                }
                self.show_bar();
                self.layout_bar(true, None);
            }
            BarAct::SourcesPicked(index) => {
                if let Some(choice) = self.sources_streams.get(index.max(0) as usize).cloned() {
                    self.switch_source(choice);
                }
            }
            BarAct::SourcesFilterPicked(key) => {
                let valid = key.is_empty()
                    || source_provider_options(&self.sources_streams)
                        .iter()
                        .any(|(k, _)| k == &key);
                self.sources_filter = if valid { key } else { String::new() };
                self.rebuild_sources_model();
                self.request_sources_scroll();
                self.show_bar();
            }
            BarAct::SourcesReload => {
                self.start_sources_search(true);
                self.show_bar();
            }
            BarAct::AudioPicked(id) => {
                let _ = crate::player_set_audio(state, id.clone());
                for t in &mut self.player_audio {
                    t.selected = t.id.to_string() == id;
                }
                self.sync_bar_models();
                self.show_bar();
            }
            BarAct::AudioOutputPicked(name) => {
                // Check the pick against a fresh device list: a device that
                // vanished after the menu was filled must not be saved or
                // selected (mpv would accept the name and then fail to open
                // audio).
                let outputs = crate::player_audio_outputs();
                let device = crate::player_audio_device();
                if name == device {
                    self.apply_audio_outputs(outputs, device);
                } else if !name.is_empty() && outputs.iter().any(|(n, _)| n == &name) {
                    match crate::player_set_audio_device(state, name.clone()) {
                        Ok(()) => {
                            // Remember the pick for the next playback: empty
                            // means "auto", which follows the Windows default
                            // device.
                            let stored = if name == "auto" { String::new() } else { name.clone() };
                            let _ = self.save_playback_pref_edit(|s| s.audio_output = stored);
                            self.apply_audio_outputs(outputs, name);
                        }
                        Err(error) => {
                            crate::crash_log::note(&format!(
                                "player: audio-device={name} afvist: {error}"
                            ));
                            self.apply_audio_outputs(outputs, device);
                        }
                    }
                } else {
                    crate::crash_log::note(&format!(
                        "player: audio-device={name} findes ikke - beholder {device}"
                    ));
                    self.apply_audio_outputs(outputs, device);
                }
                self.show_bar();
            }
            BarAct::SubtitlePicked(id) => self.pick_subtitle(&id),
            BarAct::SubtitleLangPicked(key) => self.pick_subtitle_lang(&key),
            BarAct::SpeedPicked(id) => {
                if let Ok(v) = id.parse::<f64>() {
                    let _ = crate::player_set_speed(state, v);
                    self.player_speed = v;
                    self.bar.set_speed_text(shared(&fmt_speed(v)));
                    self.sync_bar_models();
                }
                self.show_bar();
            }
            BarAct::ResizePicked(id) => {
                let mode = crate::player::normalize_resize_mode(&id);
                match crate::player_set_resize_mode(state, mode.to_string()) {
                    Ok(()) => {
                        self.player_resize_mode = mode.to_string();
                        let _ = self
                            .save_playback_pref_edit(|s| s.resize_mode = mode.to_string());
                        self.sync_bar_models();
                    }
                    Err(error) => {
                        crate::crash_log::note(&format!(
                            "player: billedformat={mode} afvist: {error}"
                        ));
                    }
                }
                self.show_bar();
            }
            BarAct::SubDelay(delta) => {
                let v = (self.sub_delay_ms + delta).clamp(-SUB_DELAY_LIMIT_MS, SUB_DELAY_LIMIT_MS);
                self.set_sub_delay(v);
                self.clear_sync_pick();
                self.show_bar();
            }
            BarAct::SubDelayReset => {
                self.set_sub_delay(0);
                self.clear_sync_pick();
                self.show_bar();
            }
            BarAct::AudioDelay(delta) => {
                let v = (self.audio_delay_ms + delta).clamp(-60_000, 60_000);
                self.set_audio_delay(v);
                self.show_bar();
            }
            BarAct::AudioDelayReset => {
                self.set_audio_delay(0);
                self.show_bar();
            }
            BarAct::SkipSegment => {
                self.skip_active_segment();
                self.show_bar();
            }
            BarAct::ChapterPicked(id) => {
                if let Ok(idx) = id.parse::<usize>()
                    && let Some(ch) = self.player_chapters.get(idx)
                {
                    let target = (ch.start_ms.max(0) as f64) / 1000.0;
                    let _ = crate::player_seek(state, target);
                    self.player_pos = target;
                    self.push_bar_state();
                }
                self.show_bar();
            }
            BarAct::StillWatchingContinue => self.still_watching_continue(),
            BarAct::StillWatchingExit => {
                self.clear_still_watching();
                self.close_player_inner(true);
            }
            BarAct::SyncReload => {
                self.sub_sync_load(true);
                self.show_bar();
            }
            BarAct::SyncCapture => {
                self.sub_sync_capture();
                self.show_bar();
            }
            BarAct::SyncCuePicked(id) => {
                self.sub_sync_apply_cue(&id);
                self.show_bar();
            }
            BarAct::ToggleFullscreen => self.toggle_fullscreen(),
            BarAct::ToggleMaximize => self.toggle_maximize(),
            BarAct::NextEpisode => {
                self.next_auto_pending = false;
                self.next_auto_triggered = true;
                self.request_next_episode();
            }
            BarAct::PrevChannel => self.zap_live_channel(-1),
            BarAct::NextChannel => self.zap_live_channel(1),
            BarAct::Close => self.close_player(),
        }
        if self.player_active {
            self.update_banner();
            if refocus {
                crate::player_focus_video();
            }
        }
    }

    fn save_progress(&mut self, force: bool) {
        let Some(play) = &self.play else {
            return;
        };
        if self.player_dur <= 10.0 || self.player_pos <= 0.5 {
            return;
        }
        if !force && self.last_progress_sync.elapsed() < Duration::from_secs(25) {
            return;
        }
        self.last_progress_sync = Instant::now();
        let pos_ms = (self.player_pos * 1000.0).round() as i64;
        let dur_ms = (self.player_dur * 1000.0).round() as i64;
        if pos_ms < 5000 {
            return;
        }
        let entry = crate::WatchProgressSyncEntry {
            content_id: play.content_id.clone(),
            content_type: play.content_type.clone(),
            video_id: play.video_id.clone(),
            season: play.season,
            episode: play.episode,
            position: pos_ms,
            duration: dur_ms,
            last_watched: unix_ms(),
            progress_key: play.progress_key.clone(),
        };
        if !progress_snapshot_changed(self.progress.get(&entry.progress_key), &entry) {
            return;
        }
        let state = crate::bridge::app_state();
        let _ = crate::upsert_watch_progress(state, entry.clone(), true);
        self.progress.insert(entry.progress_key.clone(), entry);
        let mut marked = false;
        if dur_ms > 0
            && (pos_ms as f64 / dur_ms as f64) >= crate::CONTINUE_COMPLETE_FRACTION
            && !self.auto_marked
        {
            self.auto_marked = true;
            let wk = crate::watched_key(&play.content_id, play.season, play.episode);
            if !self.watched.contains(&wk) {
                self.watched.insert(wk);
                // Only a movie key changes a poster badge; episode keys
                // do not (series posters use the content-id key).
                marked = play.season.is_none() && play.episode.is_none();
                let (cid, ctype, title, season, episode) = (
                    play.content_id.clone(),
                    play.content_type.clone(),
                    play.title.clone(),
                    play.season,
                    play.episode,
                );
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                self.rt.spawn(async move {
                    let res = crate::toggle_watched_item(state, cid, ctype, title, season, episode, false)
                        .await;
                    let _ = tx.send(Msg::WatchedToggled(res));
                });
            }
        }
        if marked {
            self.refresh_watched_cards();
        }
    }

    fn close_player(&mut self) {
        self.close_player_inner(true);
    }

    fn close_player_preserving_next_search(&mut self) {
        self.close_player_inner(false);
    }

    fn close_player_inner(&mut self, cancel_next_search: bool) {
        if !self.player_active {
            return;
        }
        self.save_progress(true);
        self.floppy_finish_playback();
        self.tracking_finish_playback();
        let _ = crate::player_stop_native();
        win::set_cursor_hidden(false);
        win::release_subclass();
        win::release_bar();
        win::set_player_active(false);
        win::set_bar_menu_open(false);
        self.video_host_hwnd = 0;
        self.player_active = false;
        self.live_play = None;
        self.bar.set_live(false);
        win::set_hold_to_speed(self.pref_hold_to_speed);
        self.hold_speed_active = false;
        self.hold_prev_speed = None;
        self.hide_player_bar();
        self.player_menu = 0;
        self.bar.set_menu(0);
        self.bar.set_dragging(false);
        self.hide_banner();
        self.clear_still_watching();
        self.skip_segments.clear();
        self.skip_auto_done.clear();
        self.skip_gen = self.skip_gen.wrapping_add(1);
        self.skip_text.clear();
        self.bar.set_skip_text(shared(""));
        self.player_chapters.clear();
        self.bar.set_chapters(model_rc(Vec::<ChapterItem>::new()));
        self.next_auto_triggered = false;
        self.next_auto_pending = false;
        self.consecutive_auto_plays = 0;
        self.next_ep = None;
        self.clear_next_thumb();
        self.next_released = None;
        self.next_aired = true;
        self.next_dismissed = false;
        self.current_binge_group = None;
        self.cancel_next_flow(cancel_next_search);
        self.bar.set_has_next(false);
        win::release_banner();
        self.addon_subs.clear();
        self.addon_subs_loading = false;
        self.external_sub_selected = None;
        self.sub_lang_key.clear();
        self.active_play_headers = None;
        self.reset_sub_sync();
        self.play = None;
        self.play_target = None;
        self.active_source = None;
        self.reset_sources_state();
        self.app.window().set_fullscreen(false);
        self.last_bar_geom = (0, 0, 0, 0);
        // Back to the detail page only when streams was opened from it;
        // playback started from the Continue page returns there; otherwise Home
        // (a stale detail page must not capture the return).
        let page = if self.streams_from_detail && self.detail.is_some() {
            PAGE_DETAIL
        } else if self.streams_from_page == PAGE_CONTINUE {
            PAGE_CONTINUE
        } else if self.streams_from_page == PAGE_LIVE {
            PAGE_LIVE
        } else {
            PAGE_HOME
        };
        // Playback started from the streams page: drop that entry from the
        // history so Back from the landing page does not reopen streams.
        if self.nav_hist.get(self.nav_idx).copied() == Some(PAGE_STREAMS) {
            self.nav_hist.truncate(self.nav_idx);
            self.nav_idx = self.nav_idx.saturating_sub(1);
        }
        if self.nav_hist.is_empty() {
            self.nav_hist.push(page);
            self.nav_idx = 0;
        } else if self.nav_hist.get(self.nav_idx).copied() != Some(page) {
            if let Some(pos) = self.nav_hist.iter().rposition(|p| *p == page) {
                self.nav_idx = pos;
            } else {
                self.nav_push(page);
            }
        }
        self.nav_silent = false;
        if self.page == PAGE_STREAMS && page != PAGE_STREAMS {
            self.cancel_active_streams_search();
        }
        self.page = page;
        self.app.set_page(page);
        if page == PAGE_LIVE {
            // Clears the "Spiller" mark on the channel that just stopped.
            self.update_live_page();
        }
        win::focus(self.main_hwnd);
        self.spawn_load_watched();
        self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
        if page == PAGE_DETAIL {
            self.apply_detail_season();
            self.refresh_detail_flags();
        } else {
            self.refresh_cw();
        }
    }

    // ----- settings -----

    fn fill_settings(&mut self) {
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        if self.gpu_adapters.is_empty() {
            self.gpu_adapters = crate::list_gpu_adapters();
        }
        let options: Vec<SharedString> = self.gpu_adapters.iter().map(|s| shared(s)).collect();
        self.app.set_gpu_options(model_rc(options));
        let adapter = settings.playback.gpu_adapter.trim();
        let idx = if adapter.is_empty() {
            0
        } else {
            self.gpu_adapters
                .iter()
                .position(|a| a == adapter)
                .map(|i| i as i32 + 1)
                .unwrap_or(0)
        };
        self.app.set_gpu_index(idx);
        self.app.set_buffer_mb(crate::video_options::snap_cache_mb(settings.playback.cache_mb) as i32);
        self.app.set_readahead_secs(
            crate::video_options::snap_readahead_secs(settings.playback.readahead_secs) as i32,
        );
        self.app.set_live_buffer_secs(
            crate::video_options::snap_live_buffer_secs(settings.playback.live_buffer_secs) as i32,
        );
        let desc_lang = crate::effective_description_lang(&settings);
        self.app.set_description_lang(shared(desc_lang));
        self.apply_pref_lang_props(&settings);
        self.app.set_settings_mpv_path(shared(&settings.mpv_path));
        self.app.set_auto_subtitle_select(settings.auto_subtitle_select);
        self.app.set_subtitle_strip_sdh(settings.subtitle_strip_sdh);
        self.app.set_next_episode_enabled(settings.next_episode_enabled);
        self.app.set_skip_intro_enabled(settings.skip_intro_enabled);
        self.app.set_auto_skip_intro(settings.auto_skip_intro);
        self.app.set_auto_skip_recap(settings.auto_skip_recap);
        self.app.set_auto_skip_outro(settings.auto_skip_outro);
        self.app
            .set_auto_play_next_episode(settings.auto_play_next_episode);
        self.app
            .set_episode_threshold(shared(&settings.next_episode_threshold_secs.to_string()));
        self.app.set_still_watching_enabled(settings.still_watching_enabled);
        self.app
            .set_still_watching_threshold(shared(&settings.still_watching_threshold.to_string()));
        self.app
            .set_remember_audio_delay(settings.remember_audio_delay);
        self.pref_skip_intro = settings.skip_intro_enabled;
        self.pref_auto_skip_intro = settings.auto_skip_intro;
        self.pref_auto_skip_recap = settings.auto_skip_recap;
        self.pref_auto_skip_outro = settings.auto_skip_outro;
        self.pref_auto_play_next = settings.auto_play_next_episode;
        self.pref_next_threshold_secs = settings.next_episode_threshold_secs;
        self.pref_still_watching = settings.still_watching_enabled;
        self.pref_still_watching_threshold = settings.still_watching_threshold;
        self.pref_remember_audio_delay = settings.remember_audio_delay;
        self.app.set_external_player_enabled(settings.external_player_enabled);
        let night = match settings.night_mode.trim().to_lowercase().as_str() {
            "low" => "low",
            "medium" => "medium",
            "high" => "high",
            _ => "",
        };
        self.app.set_night_mode(shared(night));
        let sub_size = normalize_subtitle_size(settings.subtitle_style.font_size_sp);
        self.app.set_subtitle_size(shared(sub_size));
        self.app.set_subtitle_bold(settings.subtitle_style.bold);
        self.app.set_subtitle_outline(settings.subtitle_style.outline_enabled);
        self.app.set_subtitle_shadow(settings.subtitle_style.shadow_enabled);
        let style = &settings.subtitle_style;
        self.app.set_subtitle_bg(
            !style
                .background_color
                .trim()
                .to_ascii_lowercase()
                .starts_with("#00"),
        );
        self.app
            .set_subtitle_color(shared(crate::subtitle_text_color_key(&style.text_color)));
        self.app.set_subtitle_outline_color(shared(
            crate::subtitle_outline_color_key(&style.outline_color),
        ));
        self.app
            .set_subtitle_pos(shared(crate::subtitle_position_key(style.bottom_offset)));
        self.app.set_subtitle_font(shared(crate::subtitle_font_key(
            style.font_name.as_deref(),
        )));
        let playback = &settings.playback;
        self.app.set_video_hwdec(shared(
            crate::video_options::normalize_hwdec(&playback.hwdec),
        ));
        self.app.set_video_output(shared(
            crate::video_options::normalize_video_output(&playback.video_output),
        ));
        self.app.set_video_downmix(playback.downmix);
        self.app.set_video_hdr(playback.hdr_passthrough);
        self.app.set_hold_to_speed(settings.hold_to_speed_enabled);
        win::set_hold_to_speed(settings.hold_to_speed_enabled);
        self.pref_hold_to_speed = settings.hold_to_speed_enabled;
        self.pref_hold_speed_value = settings.hold_to_speed_value;
        let hide_mouse = hide_mouse_secs_value(settings.hide_mouse_secs);
        self.app.set_hide_mouse_secs(shared(&hide_mouse.to_string()));
        self.pref_hide_mouse_secs = hide_mouse;
        let transparency = controls_transparency_value(settings.controls_transparency);
        self.app
            .set_controls_transparency(shared(&transparency.to_string()));
        self.pref_controls_transparency = transparency;
        let bar_scale = bar_scale_value(settings.bar_scale);
        self.app.set_bar_scale(shared(&bar_scale.to_string()));
        self.pref_bar_scale = bar_scale;
        if self.player_active {
            self.layout_bar(true, None);
        }
        win::set_bar_transparency(self.bar_transparency_percent());
        let theme = crate::normalize_ui_theme(&settings.theme);
        self.app.set_ui_theme(shared(theme));
        self.app.set_amoled_black(settings.amoled_black);
        self.apply_ui_theme(theme, settings.amoled_black);
        let server_cfg = crate::load_server_config_inner(&state.kv);
        let server_url = server_cfg
            .as_ref()
            .and_then(|c| c.discovery_url.clone())
            .unwrap_or_default();
        self.app.set_settings_server_url(shared(&server_url));
        self.app.set_settings_tmdb_key(shared(&settings.tmdb_api_key));
        self.app.set_settings_mdblist_key(shared(&settings.services.mdblist_key));
        let account_server = match server_cfg.as_ref() {
            Some(c) => {
                let raw = c
                    .discovery_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(c.backend_url.as_str());
                Self::server_display_url(raw)
            }
            // No saved server config (older session): the default is the
            // official Nuvio server.
            None => nuvio_core::supabase::OFFICIAL_NUVIO_SERVER_URL.to_string(),
        };
        self.app.set_account_server(shared(&account_server));
        self.app.set_account_connected(self.account_connected);
        self.app.set_settings_status(shared(""));
        self.app.set_tray_enabled(settings.tray_enabled);
        self.app.set_close_to_tray(settings.close_to_tray);
        self.apply_tray_settings(settings.tray_enabled, settings.close_to_tray);
        self.apply_calendar_settings(&settings);
        self.apply_specials_setting(&settings);
        self.refresh_home_layout_settings();
        self.fill_floppy_settings(&settings);
        self.fill_tracking_settings(&settings);
        let version = format!("Nuvio-rust {}", env!("CARGO_PKG_VERSION"));
        self.app.set_version_text(shared(&version));
        self.refresh_update_ui();
    }

    fn fill_floppy_settings(&mut self, settings: &crate::DesktopSettings) {
        self.app.set_floppy_url(shared(&settings.floppy.server_url));
        self.app.set_floppy_token(shared(""));
        let connected = settings.floppy.is_configured();
        self.app.set_floppy_connected(connected);
        self.app.set_floppy_busy(self.floppy_syncing);
        if !connected {
            self.floppy_status_src = None;
        }
        self.render_floppy_status();
        if connected && self.floppy_conn_diag.is_none() {
            self.spawn_floppy_diag();
        }
    }

        fn append_floppy_diag(
        &self,
        s: &mut String,
        failed_deliveries: u64,
        behind_by: u64,
        last_error: Option<String>,
    ) {
        if failed_deliveries > 0 {
            s.push_str(&if self.lang_en {
                format!(" · {failed_deliveries} failed deliveries")
            } else {
                format!(" · {failed_deliveries} fejlede leveringer")
            });
        }
        if behind_by > 0 {
            s.push_str(&if self.lang_en {
                format!(" · {behind_by} behind")
            } else {
                format!(" · {behind_by} bagud")
            });
        }
        if let Some(err) = last_error.filter(|e| !e.trim().is_empty()) {
            let err = err.trim();
            let short: String = if err.chars().count() > 80 {
                let mut out: String = err.chars().take(77).collect();
                out.push('…');
                out
            } else {
                err.to_string()
            };
            s.push_str(&format!(" · {short}"));
        }
    }

    /// Adds the current connection diagnostics to a status text and returns
    /// the matching tone (green only when nothing is wrong).
    fn floppy_status_with_diag(&self, mut s: String) -> (String, &'static str) {
        let (failed_deliveries, behind_by, last_error) = self
            .floppy_conn_diag
            .as_ref()
            .map(|d| (d.failed_deliveries, d.behind_by, d.last_error.clone()))
            .unwrap_or((0, 0, None));
        let clean =
            floppy_diag_is_clean(failed_deliveries, behind_by, last_error.as_deref());
        self.append_floppy_diag(&mut s, failed_deliveries, behind_by, last_error);
        (s, if clean { "ok" } else { "warn" })
    }

    fn render_floppy_status(&mut self) {
        let connected = self.app.get_floppy_connected();
        let (text, tone) = match self.floppy_status_src.clone() {
            Some(FloppyStatus::Source) => (self.t("Forbinder…", "Connecting…"), "warn"),
            Some(FloppyStatus::Syncing) => (self.t("Synkroniserer…", "Syncing…"), "warn"),
            Some(FloppyStatus::Connected) => match self
                .floppy_conn_diag
                .as_ref()
                .map(|d| d.connections)
            {
                Some(connections) => {
                    let plural = if self.lang_en {
                        if connections == 1 {
                            "connection"
                        } else {
                            "connections"
                        }
                    } else if connections == 1 {
                        "forbindelse"
                    } else {
                        "forbindelser"
                    };
                    let s = if self.lang_en {
                        format!("Connected · {connections} {plural}")
                    } else {
                        format!("Forbundet · {connections} {plural}")
                    };
                    self.floppy_status_with_diag(s)
                }
                None => self.floppy_status_with_diag(self.t(
                    "Forbundet til Floppy.",
                    "Connected to Floppy.",
                )),
            },
            Some(FloppyStatus::Synced { watched, resume }) => {
                let s = if self.lang_en {
                    format!("Synced · {watched} watched · {resume} in progress")
                } else {
                    format!("Synkroniseret · {watched} set · {resume} i gang")
                };
                self.floppy_status_with_diag(s)
            }
            Some(FloppyStatus::Disconnected) => (
                self.t(
                    "Afbrudt. Floppy-data er ikke slettet.",
                    "Disconnected. Floppy data was not deleted.",
                ),
                "muted",
            ),
            Some(FloppyStatus::Error(e)) => (self.err(&e), "error"),
            None => {
                if connected {
                    (
                        self.t("Forbundet til Floppy.", "Connected to Floppy."),
                        "ok",
                    )
                } else {
                    (String::new(), "muted")
                }
            }
        };
        self.app.set_floppy_status(shared(&text));
        self.app.set_floppy_status_tone(shared(tone));
    }

    /// Fetches Floppy's connection diagnostics in the background. Replies that
    /// arrive after a sign-out, disconnect or newer request are ignored.
    fn spawn_floppy_diag(&mut self) {
        let kv = crate::bridge::state_ref().kv.clone();
        if !crate::floppy::floppy_enabled(&kv) {
            return;
        }
        let generation = self.floppy_diag_gen.wrapping_add(1);
        self.floppy_diag_gen = generation;
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::floppy::connection_summary(kv).await;
            let _ = tx.send(Msg::FloppyDiag(generation, res));
        });
    }

    fn on_floppy_diag(
        &mut self,
        generation: u64,
        res: Result<FloppyConnectionSummary, String>,
    ) {
        if generation != self.floppy_diag_gen || !self.app.get_floppy_connected() {
            return;
        }
        if let Ok(summary) = res {
            self.floppy_conn_diag = Some(summary);
            self.render_floppy_status();
        }
    }

    fn floppy_connect(&mut self, url: &str, token: &str) {
        if self.floppy_syncing {
            return;
        }
        let url = url.trim().to_string();
        let token = token.trim().to_string();
        if url.is_empty() || token.is_empty() {
            self.floppy_status_src = Some(FloppyStatus::Error(
                "Missing Floppy server URL or token.".into(),
            ));
            self.render_floppy_status();
            return;
        }
        self.floppy_syncing = true;
        self.app.set_floppy_busy(true);
        self.floppy_status_src = Some(FloppyStatus::Source);
        self.render_floppy_status();
        let kv = crate::bridge::state_ref().kv.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::floppy::connect(kv, &url, &token).await;
            let _ = tx.send(Msg::FloppyConnected(res));
        });
    }

    fn on_floppy_connected(&mut self, res: Result<FloppyConnectionSummary, String>) {
        self.floppy_syncing = false;
        match res {
            Ok(summary) => {
                let kv = &crate::bridge::state_ref().kv;
                let settings = crate::load_settings_inner(kv);
                self.app.set_floppy_url(shared(&settings.floppy.server_url));
                self.app.set_floppy_token(shared(""));
                self.app.set_floppy_connected(settings.floppy.is_configured());
                self.floppy_diag_gen = self.floppy_diag_gen.wrapping_add(1);
                self.floppy_conn_diag = Some(summary);
                self.floppy_status_src = Some(FloppyStatus::Connected);
                self.render_floppy_status();
                self.floppy_sync_now(false);
            }
            Err(e) => {
                self.app.set_floppy_busy(false);
                self.floppy_status_src = Some(FloppyStatus::Error(e));
                self.render_floppy_status();
            }
        }
    }

    /// Starts a sync. `manual` is true only for the "Synkroniser nu" button;
    /// background syncs keep the current status line so a healthy green line
    /// does not flash yellow every minute.
    fn floppy_sync_now(&mut self, manual: bool) {
        if self.floppy_syncing {
            return;
        }
        let kv = crate::bridge::state_ref().kv.clone();
        if !crate::floppy::floppy_enabled(&kv) {
            return;
        }
        self.floppy_syncing = true;
        self.floppy_last_auto_ms = unix_ms().max(0) as u64;
        self.app.set_floppy_busy(true);
        if manual {
            self.floppy_status_src = Some(FloppyStatus::Syncing);
            self.render_floppy_status();
        }
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::floppy::sync_now(kv).await;
            let _ = tx.send(Msg::FloppySynced(res));
        });
    }

    fn on_floppy_synced(&mut self, res: Result<crate::floppy::FloppySyncSummary, String>) {
        self.floppy_syncing = false;
        self.app.set_floppy_busy(false);
        if !self.app.get_floppy_connected() {
            return;
        }
        match res {
            Ok(summary) => {
                self.floppy_status_src = Some(FloppyStatus::Synced {
                    watched: summary.watched,
                    resume: summary.resume,
                });
                self.render_floppy_status();
                self.spawn_floppy_diag();
                if summary.changed {
                    self.progress =
                        crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
                    self.spawn_load_watched();
                    self.refresh_cw();
                    if self.page == PAGE_DETAIL {
                        self.refresh_detail_flags();
                        self.apply_detail_season();
                    }
                }
            }
            Err(e) => {
                self.floppy_status_src = Some(FloppyStatus::Error(e));
                self.render_floppy_status();
            }
        }
    }

    fn floppy_disconnect(&mut self) {
        if self.floppy_syncing {
            return;
        }
        let res = crate::floppy::disconnect(&crate::bridge::state_ref().kv);
        match res {
            Ok(()) => {
                self.app.set_floppy_connected(false);
                self.app.set_floppy_token(shared(""));
                self.app.set_floppy_busy(false);
                self.floppy_conn_diag = None;
                self.floppy_diag_gen = self.floppy_diag_gen.wrapping_add(1);
                self.floppy_last_auto_ms = unix_ms().max(0) as u64;
                self.floppy_status_src = Some(FloppyStatus::Disconnected);
                self.render_floppy_status();
            }
            Err(e) => {
                self.floppy_status_src = Some(FloppyStatus::Error(e));
                self.render_floppy_status();
            }
        }
    }

    fn tick_floppy(&mut self) {
        let now = unix_ms().max(0) as u64;
        if now.saturating_sub(self.floppy_last_auto_ms) < 60_000 {
            return;
        }
        self.floppy_last_auto_ms = now;
        if self.floppy_syncing {
            return;
        }
        if crate::floppy::floppy_enabled(&crate::bridge::state_ref().kv) {
            self.floppy_sync_now(false);
        }
    }

    // -----------------------------------------------------------------
    // Trakt and Simkl (settings card, sign-in, sync and scrobbling)
    // -----------------------------------------------------------------

    fn fill_tracking_settings(&mut self, settings: &crate::DesktopSettings) {
        self.app.set_trakt_client_id(shared(&settings.trakt.client_id));
        self.app.set_trakt_client_secret(shared(""));
        self.app.set_trakt_redirect_uri(shared(&settings.trakt.redirect_uri));
        self.app.set_simkl_client_id(shared(&settings.simkl.client_id));
        self.app.set_trakt_scrobble(settings.trakt.scrobble);
        self.app.set_trakt_sync_watched(settings.trakt.sync_watched);
        self.app
            .set_trakt_sync_progress(settings.trakt.sync_progress);
        self.app.set_simkl_scrobble(settings.simkl.scrobble);
        self.app.set_simkl_sync_watched(settings.simkl.sync_watched);
        self.app
            .set_simkl_sync_progress(settings.simkl.sync_progress);
        self.render_tracking_status();
    }

    fn tracking_error_text(&self, code: &str) -> String {
        let code = code.trim();
        if let Some(rest) = code.strip_prefix("trakt_request_failed: ") {
            return format!(
                "{}{rest}",
                self.t("Kunne ikke kontakte Trakt: ", "Could not reach Trakt: ")
            );
        }
        if let Some(rest) = code.strip_prefix("simkl_request_failed: ") {
            return format!(
                "{}{rest}",
                self.t("Kunne ikke kontakte Simkl: ", "Could not reach Simkl: ")
            );
        }
        match code {
            "trakt_auth_expired" => self.t(
                "Trakt-forbindelsen er udløbet. Forbind igen.",
                "Trakt connection expired. Connect again.",
            ),
            "simkl_auth_expired" => self.t(
                "Simkl-forbindelsen er udløbet. Forbind igen.",
                "Simkl connection expired. Connect again.",
            ),
            "trakt_expired" | "simkl_expired" => {
                self.t("Koden udløb. Prøv igen.", "The code expired. Try again.")
            }
            "trakt_denied" => {
                self.t("Adgang blev afvist på Trakt.", "Access was denied on Trakt.")
            }
            "trakt_missing_credentials" => self.t(
                "Udfyld Client ID og Client Secret.",
                "Fill in the Client ID and Client Secret.",
            ),
            "simkl_missing_credentials" => {
                self.t("Udfyld Client ID.", "Fill in the Client ID.")
            }
            "trakt_refresh_failed" => self.t(
                "Kunne ikke forny Trakt-adgangen. Forbind igen.",
                "Could not refresh the Trakt access. Connect again.",
            ),
            "not_configured" => self.t(
                "Ingen tjeneste er forbundet.",
                "No service is connected.",
            ),
            "" => self.t("Ukendt fejl.", "Unknown error."),
            other => {
                if let Some(rest) = other.strip_prefix("trakt: ") {
                    format!("{}{rest}", self.t("Trakt-fejl: ", "Trakt error: "))
                } else if let Some(rest) = other.strip_prefix("simkl: ") {
                    format!("{}{rest}", self.t("Simkl-fejl: ", "Simkl error: "))
                } else {
                    other.to_string()
                }
            }
        }
    }

    fn tracking_synced_text(&self, watched: usize, resume: usize) -> String {
        if self.lang_en {
            format!("Synced · {watched} watched · {resume} in progress")
        } else {
            format!("Synkroniseret · {watched} sete · {resume} i gang")
        }
    }

    fn provider_status_parts(
        &self,
        simkl: bool,
        connected: bool,
        username: &str,
    ) -> (String, &'static str) {
        let src = if simkl {
            &self.simkl_status_src
        } else {
            &self.trakt_status_src
        };
        if connected {
            match src {
                Some(ProviderStatus::Error(e)) => (self.tracking_error_text(e), "error"),
                _ if self.tracking_syncing
                    || matches!(src, Some(ProviderStatus::Syncing)) =>
                {
                    (self.t("Synkroniserer…", "Syncing…"), "accent")
                }
                Some(ProviderStatus::Synced { watched, resume }) => {
                    (self.tracking_synced_text(*watched, *resume), "ok")
                }
                Some(ProviderStatus::Waiting { .. }) => (
                    self.t("Venter på godkendelse…", "Waiting for approval…"),
                    "accent",
                ),
                _ => {
                    let name = username.trim();
                    if name.is_empty() {
                        (self.t("Forbundet", "Connected"), "ok")
                    } else {
                        (
                            format!("{}{name}", self.t("Forbundet som ", "Connected as ")),
                            "ok",
                        )
                    }
                }
            }
        } else {
            match src {
                Some(ProviderStatus::Waiting { .. }) => (
                    self.t("Venter på godkendelse…", "Waiting for approval…"),
                    "accent",
                ),
                Some(ProviderStatus::Error(e)) => (self.tracking_error_text(e), "error"),
                Some(ProviderStatus::Disconnected) => {
                    (self.t("Afbrudt.", "Disconnected."), "muted")
                }
                _ => (self.t("Ikke forbundet", "Not connected"), "muted"),
            }
        }
    }

    fn render_tracking_status(&mut self) {
        let kv = crate::bridge::state_ref().kv.clone();
        let pid = crate::active_profile_idx(&kv);
        let trakt_conn = crate::tracking::trakt_connected(&kv, pid);
        let simkl_conn = crate::tracking::simkl_connected(&kv, pid);
        let trakt_user = crate::tracking::trakt_username(&kv, pid);
        let simkl_user = crate::tracking::simkl_username(&kv, pid);

        let (trakt_text, trakt_tone) =
            self.provider_status_parts(false, trakt_conn, &trakt_user);
        let (simkl_text, simkl_tone) =
            self.provider_status_parts(true, simkl_conn, &simkl_user);

        let (trakt_pending, trakt_code, trakt_url) = match &self.trakt_status_src {
            Some(ProviderStatus::Waiting { code, url }) => (true, code.clone(), url.clone()),
            _ => (false, String::new(), String::new()),
        };
        let (simkl_pending, simkl_code, simkl_url) = match &self.simkl_status_src {
            Some(ProviderStatus::Waiting { code, url }) => (true, code.clone(), url.clone()),
            _ => (false, String::new(), String::new()),
        };
        let trakt_busy = trakt_pending
            || matches!(self.trakt_status_src, Some(ProviderStatus::Syncing))
            || (self.tracking_syncing && trakt_conn);
        let simkl_busy = simkl_pending
            || matches!(self.simkl_status_src, Some(ProviderStatus::Syncing))
            || (self.tracking_syncing && simkl_conn);

        self.app.set_trakt_connected(trakt_conn);
        self.app.set_trakt_busy(trakt_busy);
        self.app.set_trakt_status(shared(&trakt_text));
        self.app.set_trakt_status_tone(shared(trakt_tone));
        self.app.set_trakt_pending(trakt_pending);
        self.app.set_trakt_pending_code(shared(&trakt_code));
        self.app.set_trakt_pending_url(shared(&trakt_url));
        self.app.set_trakt_account(shared(trakt_user.trim()));
        self.app.set_simkl_connected(simkl_conn);
        self.app.set_simkl_busy(simkl_busy);
        self.app.set_simkl_status(shared(&simkl_text));
        self.app.set_simkl_status_tone(shared(simkl_tone));
        self.app.set_simkl_pending(simkl_pending);
        self.app.set_simkl_pending_code(shared(&simkl_code));
        self.app.set_simkl_pending_url(shared(&simkl_url));
        self.app.set_simkl_account(shared(simkl_user.trim()));
    }

    fn tracking_toggle(&mut self, provider: &str, toggle: &str) {
        let provider = if provider == "simkl" { "simkl" } else { "trakt" };
        let kv = crate::bridge::state_ref().kv.clone();
        let settings = crate::load_settings_inner(&kv);
        use crate::tracking::TrackToggle;
        let (current, kind) = match (provider, toggle) {
            ("simkl", "scrobble") => (settings.simkl.scrobble, TrackToggle::Scrobble),
            ("simkl", "watched" | "sync-watched") => {
                (settings.simkl.sync_watched, TrackToggle::SyncWatched)
            }
            ("simkl", "progress" | "sync-progress") => {
                (settings.simkl.sync_progress, TrackToggle::SyncProgress)
            }
            ("trakt", "scrobble") => (settings.trakt.scrobble, TrackToggle::Scrobble),
            ("trakt", "watched" | "sync-watched") => {
                (settings.trakt.sync_watched, TrackToggle::SyncWatched)
            }
            ("trakt", "progress" | "sync-progress") => {
                (settings.trakt.sync_progress, TrackToggle::SyncProgress)
            }
            _ => return,
        };
        if crate::tracking::set_toggle(&kv, provider, kind, !current).is_err() {
            return;
        }
        // A watched-history change takes effect on the next sync.
        if matches!(kind, TrackToggle::SyncWatched) && !current {
            self.tracking_last_auto_ms = 0;
        }
        let settings = crate::load_settings_inner(&kv);
        self.fill_tracking_settings(&settings);
    }

    fn next_tracking_generation(&mut self) -> u64 {
        let generation = self
            .tracking_cancel
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        self.tracking_gen = generation;
        generation
    }

    fn trakt_begin_auth(&mut self, client_id: &str, client_secret: &str, redirect_uri: &str) {
        let generation = self.next_tracking_generation();
        self.trakt_status_src = None;
        self.simkl_status_src = None;
        self.app.set_trakt_client_secret(shared(""));
        self.render_tracking_status();
        let kv = crate::bridge::state_ref().kv.clone();
        let tx = self.tx.clone();
        let client_id = client_id.to_string();
        let client_secret = client_secret.to_string();
        let redirect_uri = redirect_uri.to_string();
        self.rt.spawn(async move {
            let res = crate::tracking::trakt_begin_device_auth(
                kv,
                &client_id,
                &client_secret,
                &redirect_uri,
            )
            .await;
            let _ = tx.send(Msg::TraktAuthStarted(generation, res));
        });
    }

    fn on_trakt_auth_started(
        &mut self,
        generation: u64,
        res: Result<crate::tracking::TraktDeviceStart, String>,
    ) {
        if generation != self.tracking_gen {
            return;
        }
        match res {
            Ok(start) => {
                self.trakt_status_src = Some(ProviderStatus::Waiting {
                    code: start.user_code.clone(),
                    url: start.verification_url.clone(),
                });
                self.render_tracking_status();
                let _ = win::open_url(&start.verification_url);
                let kv = crate::bridge::state_ref().kv.clone();
                let tx = self.tx.clone();
                let cancel = self.tracking_cancel.clone();
                self.rt.spawn(async move {
                    let res = crate::tracking::trakt_wait_device_auth(
                        kv,
                        start.device_code,
                        start.interval_secs,
                        start.expires_in_secs,
                        cancel,
                        generation,
                    )
                    .await;
                    let _ = tx.send(Msg::TraktAuthDone(generation, res));
                });
            }
            Err(e) => {
                self.trakt_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn on_trakt_auth_done(&mut self, generation: u64, res: Result<String, String>) {
        if generation != self.tracking_gen {
            return;
        }
        match res {
            Ok(_username) => {
                self.trakt_status_src = Some(ProviderStatus::Connected);
                self.render_tracking_status();
                self.tracking_sync_now(false);
            }
            Err(e) if e == "cancelled" => {}
            Err(e) => {
                self.trakt_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn trakt_disconnect(&mut self) {
        self.next_tracking_generation();
        let kv = crate::bridge::state_ref().kv.clone();
        match crate::tracking::disconnect_trakt(&kv) {
            Ok(revoke) => {
                if let Some((creds, token)) = revoke {
                    self.rt.spawn(async move {
                        crate::tracking::revoke_trakt(creds, token).await;
                    });
                }
                self.trakt_status_src = Some(ProviderStatus::Disconnected);
                self.app.set_trakt_client_secret(shared(""));
                self.render_tracking_status();
            }
            Err(e) => {
                self.trakt_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn simkl_begin_pin(&mut self, client_id: &str) {
        let generation = self.next_tracking_generation();
        self.simkl_status_src = None;
        self.trakt_status_src = None;
        self.render_tracking_status();
        let kv = crate::bridge::state_ref().kv.clone();
        let tx = self.tx.clone();
        let client_id = client_id.to_string();
        self.rt.spawn(async move {
            let res = crate::tracking::simkl_begin_pin(kv, &client_id).await;
            let _ = tx.send(Msg::SimklAuthStarted(generation, res));
        });
    }

    fn on_simkl_auth_started(
        &mut self,
        generation: u64,
        res: Result<crate::tracking::SimklPinStart, String>,
    ) {
        if generation != self.tracking_gen {
            return;
        }
        match res {
            Ok(start) => {
                self.simkl_status_src = Some(ProviderStatus::Waiting {
                    code: start.user_code.clone(),
                    url: start.verification_url.clone(),
                });
                self.render_tracking_status();
                let _ = win::open_url(&start.verification_url);
                let kv = crate::bridge::state_ref().kv.clone();
                let tx = self.tx.clone();
                let cancel = self.tracking_cancel.clone();
                self.rt.spawn(async move {
                    let res = crate::tracking::simkl_wait_pin(
                        kv,
                        start.user_code,
                        start.interval_secs,
                        start.expires_in_secs,
                        cancel,
                        generation,
                    )
                    .await;
                    let _ = tx.send(Msg::SimklAuthDone(generation, res));
                });
            }
            Err(e) => {
                self.simkl_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn on_simkl_auth_done(&mut self, generation: u64, res: Result<String, String>) {
        if generation != self.tracking_gen {
            return;
        }
        match res {
            Ok(_username) => {
                self.simkl_status_src = Some(ProviderStatus::Connected);
                self.render_tracking_status();
                self.tracking_sync_now(false);
            }
            Err(e) if e == "cancelled" => {}
            Err(e) => {
                self.simkl_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn simkl_disconnect(&mut self) {
        self.next_tracking_generation();
        let kv = crate::bridge::state_ref().kv.clone();
        match crate::tracking::disconnect_simkl(&kv) {
            Ok(()) => {
                self.simkl_status_src = Some(ProviderStatus::Disconnected);
                self.render_tracking_status();
            }
            Err(e) => {
                self.simkl_status_src = Some(ProviderStatus::Error(e));
                self.render_tracking_status();
            }
        }
    }

    fn tracking_cancel(&mut self) {
        self.next_tracking_generation();
        if matches!(self.trakt_status_src, Some(ProviderStatus::Waiting { .. })) {
            self.trakt_status_src = None;
        }
        if matches!(self.simkl_status_src, Some(ProviderStatus::Waiting { .. })) {
            self.simkl_status_src = None;
        }
        self.render_tracking_status();
    }

    fn tracking_open_url(&mut self) {
        let trakt = match &self.trakt_status_src {
            Some(ProviderStatus::Waiting { url, .. }) if !url.is_empty() => Some(url.clone()),
            _ => None,
        };
        let simkl = match &self.simkl_status_src {
            Some(ProviderStatus::Waiting { url, .. }) if !url.is_empty() => Some(url.clone()),
            _ => None,
        };
        if let Some(url) = trakt.or(simkl) {
            let _ = win::open_url(&url);
        }
    }

    fn tracking_sync_now(&mut self, manual: bool) {
        if self.tracking_syncing {
            return;
        }
        let kv = crate::bridge::state_ref().kv.clone();
        if !crate::tracking::enabled(&kv) {
            return;
        }
        self.tracking_syncing = true;
        self.tracking_last_auto_ms = unix_ms().max(0) as u64;
        if manual {
            let pid = crate::active_profile_idx(&kv);
            if crate::tracking::trakt_connected(&kv, pid) {
                self.trakt_status_src = Some(ProviderStatus::Syncing);
            }
            if crate::tracking::simkl_connected(&kv, pid) {
                self.simkl_status_src = Some(ProviderStatus::Syncing);
            }
            self.render_tracking_status();
        }
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::tracking::sync_now(kv).await;
            let _ = tx.send(Msg::TrackingSynced(res));
        });
    }

    fn on_tracking_synced(&mut self, res: Result<crate::tracking::TrackingSyncSummary, String>) {
        self.tracking_syncing = false;
        let kv = crate::bridge::state_ref().kv.clone();
        let pid = crate::active_profile_idx(&kv);
        let settings = crate::load_settings_inner(&kv);
        let trakt_conn = crate::tracking::trakt_connected(&kv, pid);
        let simkl_conn = crate::tracking::simkl_connected(&kv, pid);
        match res {
            Ok(summary) => {
                let warning = summary.warning.clone();
                if trakt_conn || settings.trakt.enabled {
                    self.trakt_status_src = Some(match &warning {
                        Some(w) if w.starts_with("trakt") => ProviderStatus::Error(w.clone()),
                        _ if trakt_conn => ProviderStatus::Synced {
                            watched: summary.watched,
                            resume: summary.resume,
                        },
                        _ => ProviderStatus::Disconnected,
                    });
                }
                if simkl_conn || settings.simkl.enabled {
                    self.simkl_status_src = Some(match &warning {
                        Some(w) if w.starts_with("simkl") => ProviderStatus::Error(w.clone()),
                        _ if simkl_conn => ProviderStatus::Synced {
                            watched: summary.watched,
                            resume: summary.resume,
                        },
                        _ => ProviderStatus::Disconnected,
                    });
                }
                if summary.changed {
                    self.progress = crate::load_local_progress_inner(&kv);
                    self.spawn_load_watched();
                    self.refresh_cw();
                    if self.page == PAGE_DETAIL {
                        self.refresh_detail_flags();
                        self.apply_detail_season();
                    }
                }
            }
            Err(e) => {
                if trakt_conn || settings.trakt.enabled {
                    self.trakt_status_src = Some(ProviderStatus::Error(e.clone()));
                }
                if simkl_conn || settings.simkl.enabled {
                    self.simkl_status_src = Some(ProviderStatus::Error(e));
                }
            }
        }
        self.render_tracking_status();
    }

    fn tick_tracking(&mut self) {
        let now = unix_ms().max(0) as u64;
        if now.saturating_sub(self.tracking_last_auto_ms) < 60_000 {
            return;
        }
        self.tracking_last_auto_ms = now;
        if self.tracking_syncing {
            return;
        }
        let kv = crate::bridge::state_ref().kv.clone();
        if crate::tracking::enabled(&kv) {
            self.tracking_sync_now(false);
        }
    }

    fn tracking_on_state(&mut self) {
        let Some(session) = self.track_play.as_mut() else {
            return;
        };
        // Natural end of playback: no pause event. Close or the next-episode
        // switch sends the completed stop instead.
        if self.player_ended {
            return;
        }
        let mut event: Option<crate::tracking::ScrobbleAction> = None;
        if !session.started {
            if !self.player_loading {
                session.started = true;
                session.paused = self.player_paused;
                event = Some(crate::tracking::ScrobbleAction::Start);
            }
        } else if self.player_paused && !session.paused {
            session.paused = true;
            event = Some(crate::tracking::ScrobbleAction::Pause);
        } else if !self.player_paused && session.paused {
            session.paused = false;
            event = Some(crate::tracking::ScrobbleAction::Start);
        }
        if let Some(action) = event {
            self.track_scrobble(action, self.player_pos, self.player_dur, false);
        }
    }

    fn tracking_finish_playback(&mut self) {
        let Some(session) = self.track_play.take() else {
            return;
        };
        if !session.started {
            return;
        }
        let pos = self.player_pos;
        let dur = self.player_dur;
        let completed = self.player_ended
            || (dur > 0.0 && pos / dur >= crate::CONTINUE_COMPLETE_FRACTION);
        // Under 1 % watched and not completed: send pause, not stop, so an
        // earlier resume point at the service is kept.
        let action = if !completed && (dur <= 0.0 || pos / dur < 0.01) {
            crate::tracking::ScrobbleAction::Pause
        } else {
            crate::tracking::ScrobbleAction::Stop
        };
        self.send_track_scrobble(
            action,
            session.content_id,
            session.content_type,
            session.title,
            session.season,
            session.episode,
            pos,
            dur,
            completed,
        );
    }

    fn track_scrobble(
        &mut self,
        action: crate::tracking::ScrobbleAction,
        position: f64,
        duration: f64,
        completed: bool,
    ) {
        let Some(session) = self.track_play.as_ref() else {
            return;
        };
        let (content_id, content_type, title) = (
            session.content_id.clone(),
            session.content_type.clone(),
            session.title.clone(),
        );
        let (season, episode) = (session.season, session.episode);
        self.send_track_scrobble(
            action, content_id, content_type, title, season, episode, position, duration,
            completed,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn send_track_scrobble(
        &mut self,
        action: crate::tracking::ScrobbleAction,
        content_id: String,
        content_type: String,
        title: String,
        season: Option<i32>,
        episode: Option<i32>,
        position: f64,
        duration: f64,
        completed: bool,
    ) {
        let kv = crate::bridge::state_ref().kv.clone();
        let tasks = self.tracking_tasks.clone();
        tasks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.rt.spawn(async move {
            crate::tracking::scrobble(
                kv, action, content_id, content_type, title, season, episode, position,
                duration, completed,
            )
            .await;
            tasks.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        });
    }

    fn floppy_send(
        &mut self,
        target: &FloppyTarget,
        action: FloppyAction,
        position: f64,
        duration: f64,
        completed: bool,
    ) {
        let kv = crate::bridge::state_ref().kv.clone();
        if !crate::floppy::floppy_enabled(&kv) {
            return;
        }
        if crate::floppy::enqueue_playback(
            &kv, target, action, position, duration, completed,
        ) {
            self.rt.spawn(async move {
                crate::floppy::flush_pending(kv).await;
            });
        }
    }

    fn floppy_on_state(&mut self) {
        let Some(session) = self.floppy_play.as_mut() else {
            return;
        };
        // Natural end of playback: no pause event. Close or the next-episode
        // switch sends the completed stop instead.
        if self.player_ended {
            return;
        }
        let mut event: Option<(FloppyTarget, FloppyAction)> = None;
        if !session.started {
            if !self.player_loading {
                session.started = true;
                session.paused = self.player_paused;
                event = Some((session.target.clone(), FloppyAction::Start));
            }
        } else if self.player_paused && !session.paused {
            session.paused = true;
            event = Some((session.target.clone(), FloppyAction::Pause));
        } else if !self.player_paused && session.paused {
            session.paused = false;
            event = Some((session.target.clone(), FloppyAction::Start));
        }
        if let Some((target, action)) = event {
            self.floppy_send(&target, action, self.player_pos, self.player_dur, false);
        }
    }

    fn floppy_finish_playback(&mut self) {
        let Some(session) = self.floppy_play.take() else {
            return;
        };
        if !session.started {
            return;
        }
        let pos = self.player_pos;
        let dur = self.player_dur;
        let completed = self.player_ended
            || (dur > 0.0 && pos / dur >= crate::CONTINUE_COMPLETE_FRACTION);
        self.floppy_send(
            &session.target,
            FloppyAction::Stop,
            pos,
            dur,
            completed,
        );
    }

    fn pick_lang(&mut self, code: &str) {
        let en = code == "en";
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        settings.app_language = if en { "en".to_string() } else { "da".to_string() };
        if let Err(e) = crate::save_settings(state, settings, None) {
            // Keep the current language when the new one could not be saved.
            let msg = self.err(&e);
            self.app.set_settings_status(shared(&msg));
            return;
        }
        self.lang_en = en;
        self.apply_all_labels();
        self.rebuild_home();
        self.rebuild_cw();
        self.rebuild_calendar();
        self.rebuild_library();
        self.rebuild_streams_model();
        self.rebuild_search();
        if !self.addons.is_empty() {
            self.rebuild_addons();
        }
        if let Some(d) = self.detail.clone() {
            let selected = d.seasons.get(self.detail_season).map(|s| s.number);
            self.show_detail_seasons(selected);
            let (cid, is_series) = (d.content_id.clone(), d.is_series);
            if let Some(meta) = self.detail_meta.clone() {
                self.apply_detail_extras(&cid, &meta, is_series);
            }
        }
        self.update_account_label();
        self.render_login_error();
        self.render_login_status();
        self.fill_settings();
        // fill_settings clears the status line, so show the save result after it.
        let status = self.t("Gemt.", "Saved.");
        self.app.set_settings_status(shared(&status));
        if self.detail.is_some() {
            self.refresh_detail_flags();
        }
        self.update_home_flags();
    }

    fn pick_description_lang(&mut self, code: &str) {
        let lang = if code == "en" { "en" } else { "da" };
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        settings.description_lang = lang.to_string();
        let mut saved = false;
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                saved = true;
                self.app.set_description_lang(shared(lang));
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
        if saved {
            self.reload_detail_meta();
        }
    }

    /// Re-fetches the open detail page after a description language change, so
    /// its overview and episode overviews switch language without reopening.
    fn reload_detail_meta(&mut self) {
        let Some((mt, id)) = self.detail_req.clone() else {
            return;
        };
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::fetch_meta_details(state, mt.clone(), id.clone()).await;
            let _ = tx.send(Msg::Detail(mt, id, res));
        });
    }

    fn pick_gpu(&mut self, index: i32) {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        settings.playback.gpu_adapter = if index <= 0 {
            String::new()
        } else {
            self.gpu_adapters
                .get((index - 1) as usize)
                .cloned()
                .unwrap_or_default()
        };
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.app.set_gpu_index(index.max(0));
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
    }

    /// Gemmer en ændring i profilens afspiller-indstillinger og viser status.
    fn save_playback_edit(
        &mut self,
        edit: impl FnOnce(&mut crate::video_options::PlaybackOptions),
    ) -> bool {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        edit(&mut settings.playback);
        let (ok, status) = match crate::save_settings(state, settings, None) {
            Ok(()) => (true, self.t("Gemt.", "Saved.")),
            Err(e) => (false, self.err(&e)),
        };
        self.app.set_settings_status(shared(&status));
        ok
    }

    fn pick_buffer_mb(&mut self, mb: i32) {
        let mb = crate::video_options::snap_cache_mb(mb.max(0) as u32);
        if self.save_playback_edit(|playback| playback.cache_mb = mb) {
            self.app.set_buffer_mb(mb as i32);
        }
    }

    fn pick_readahead(&mut self, secs: i32) {
        let secs = crate::video_options::snap_readahead_secs(secs.max(0) as u32);
        if self.save_playback_edit(|playback| playback.readahead_secs = secs) {
            self.app.set_readahead_secs(secs as i32);
        }
    }

    fn pick_live_buffer(&mut self, secs: i32) {
        let secs = crate::video_options::snap_live_buffer_secs(secs.max(0) as u32);
        if self.save_playback_edit(|playback| playback.live_buffer_secs = secs) {
            self.app.set_live_buffer_secs(secs as i32);
        }
    }

    fn pick_video_hwdec(&mut self, key: &str) {
        let key = crate::video_options::normalize_hwdec(key).to_string();
        if self.save_playback_edit(|playback| playback.hwdec = key.clone()) {
            self.app.set_video_hwdec(shared(&key));
        }
    }

    fn pick_video_output(&mut self, key: &str) {
        let key = crate::video_options::normalize_video_output(key).to_string();
        if self.save_playback_edit(|playback| playback.video_output = key.clone()) {
            self.app.set_video_output(shared(&key));
        }
    }

    fn toggle_video_downmix(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).playback.downmix;
        if self.save_playback_edit(|playback| playback.downmix = value) {
            self.app.set_video_downmix(value);
        }
    }

    fn toggle_video_hdr(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv)
            .playback
            .hdr_passthrough;
        if self.save_playback_edit(|playback| playback.hdr_passthrough = value) {
            self.app.set_video_hdr(value);
        }
    }

    fn toggle_hold_to_speed(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).hold_to_speed_enabled;
        if self.save_playback_pref_edit(|s| s.hold_to_speed_enabled = value) {
            self.pref_hold_to_speed = value;
            win::set_hold_to_speed(value && self.live_play.is_none());
            self.app.set_hold_to_speed(value);
            self.mark_playback_saved();
        }
    }

    fn pick_hide_mouse_secs(&mut self, key: &str) {
        let raw: u32 = match key.trim() {
            "1" => 1,
            "2" => 2,
            "3" => 3,
            "4" => 4,
            "5" => 5,
            "10" => 10,
            _ => 0,
        };
        let secs = hide_mouse_secs_value(raw);
        if self.save_playback_pref_edit(|s| s.hide_mouse_secs = secs) {
            self.pref_hide_mouse_secs = secs;
            self.app.set_hide_mouse_secs(shared(&secs.to_string()));
            self.mark_playback_saved();
        }
    }

    /// Transparency percent the bar window should use right now: menus and
    /// the "Still watching?" prompt stay opaque so they are easy to read.
    fn bar_transparency_percent(&self) -> u32 {
        if self.player_menu != 0 || self.still_watching_left.is_some() {
            0
        } else {
            self.pref_controls_transparency
        }
    }

    fn pick_controls_transparency(&mut self, key: &str) {
        let pct = controls_transparency_value(match key.trim() {
            "10" => 10,
            "20" => 20,
            "30" => 30,
            "40" => 40,
            "50" => 50,
            "60" => 60,
            "70" => 70,
            "80" => 80,
            _ => 0,
        });
        if self.save_playback_pref_edit(|s| s.controls_transparency = pct) {
            self.pref_controls_transparency = pct;
            self.app.set_controls_transparency(shared(&pct.to_string()));
            win::set_bar_transparency(self.bar_transparency_percent());
            self.mark_playback_saved();
        }
    }

    fn pick_bar_scale(&mut self, key: &str) {
        let pct = bar_scale_value(match key.trim() {
            "80" => 80,
            "120" => 120,
            _ => 100,
        });
        if self.save_playback_pref_edit(|s| s.bar_scale = pct) {
            self.pref_bar_scale = pct;
            self.app.set_bar_scale(shared(&pct.to_string()));
            if self.player_active {
                self.layout_bar(true, None);
            }
            self.mark_playback_saved();
        }
    }

    /// Pushes the chosen theme colours to the Slint `Theme` global so every
    /// view that uses `Theme.*` switches at once.
    fn apply_ui_theme(&self, theme: &str, amoled: bool) {
        apply_theme_global(&self.app, theme, amoled);
    }

    fn pick_ui_theme(&mut self, key: &str) {
        let norm = crate::normalize_ui_theme(key).to_string();
        if self.save_playback_pref_edit(|s| s.theme = norm.clone()) {
            let state = crate::bridge::app_state();
            let amoled = crate::load_settings_inner(&state.kv).amoled_black;
            self.app.set_ui_theme(shared(&norm));
            self.apply_ui_theme(&norm, amoled);
            self.mark_playback_saved();
        }
    }

    fn toggle_amoled_black(&mut self) {
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        let value = !settings.amoled_black;
        if self.save_playback_pref_edit(|s| s.amoled_black = value) {
            let theme = crate::normalize_ui_theme(&settings.theme);
            self.app.set_amoled_black(value);
            self.apply_ui_theme(theme, value);
            self.mark_playback_saved();
        }
    }

    fn tray_hwnd(&self) -> isize {
        if self.main_hwnd != 0 {
            self.main_hwnd
        } else {
            MAIN_HWND.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    fn apply_tray_settings(&self, enabled: bool, close_to_tray: bool) -> bool {
        win::set_tray_lang(self.lang_en);
        let registered = win::set_tray_enabled(self.tray_hwnd(), enabled);
        let active = enabled && registered;
        let close = active && close_to_tray;
        win::set_close_to_tray(close);
        self.app.set_tray_enabled(active);
        self.app.set_close_to_tray(close);
        active
    }

    fn set_tray_enabled(&mut self, enabled: bool) {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        let prev_enabled = settings.tray_enabled;
        let prev_close = settings.close_to_tray;
        let hwnd = self.tray_hwnd();
        if enabled && !win::set_tray_enabled(hwnd, true) {
            win::set_close_to_tray(false);
            self.app.set_tray_enabled(false);
            self.app.set_close_to_tray(false);
            let status = self
                .t("Systembakken kunne ikke aktiveres.", "Could not enable the system tray.")
                .to_string();
            self.app.set_settings_status(shared(&status));
            return;
        }
        if !enabled {
            win::set_tray_enabled(hwnd, false);
        }
        let close = if enabled { prev_close } else { false };
        settings.tray_enabled = enabled;
        settings.close_to_tray = close;
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                win::set_tray_lang(self.lang_en);
                win::set_close_to_tray(enabled && close);
                self.app.set_tray_enabled(enabled);
                self.app.set_close_to_tray(close);
                self.t("Gemt.", "Saved.")
            }
            Err(e) => {
                win::set_tray_enabled(hwnd, prev_enabled);
                win::set_close_to_tray(prev_enabled && prev_close);
                self.app.set_tray_enabled(prev_enabled);
                self.app.set_close_to_tray(prev_close);
                self.err(&e)
            }
        };
        self.app.set_settings_status(shared(&status));
    }

    fn toggle_tray_enabled(&mut self) {
        let on = {
            let state = crate::bridge::app_state();
            !crate::load_settings_inner(&state.kv).tray_enabled
        };
        self.set_tray_enabled(on);
    }

    fn toggle_close_to_tray(&mut self) {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        if !settings.tray_enabled {
            return;
        }
        let close = !settings.close_to_tray;
        settings.close_to_tray = close;
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.apply_tray_settings(true, close);
                self.app.set_close_to_tray(close);
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
    }

    fn on_tray(&mut self, action: TrayAction) {
        match action {
            TrayAction::Show => self.restore_from_tray(),
            TrayAction::Hide => self.hide_to_tray(),
            TrayAction::Exit => self.exit_from_tray(),
        }
    }

    fn hide_to_tray(&mut self) {
        win::hide_main(self.tray_hwnd());
        self.hide_player_bar();
        self.hide_banner();
    }

    fn restore_from_tray(&mut self) {
        win::show_and_focus(self.tray_hwnd());
        win::touch();
        self.show_bar();
    }

    fn exit_from_tray(&mut self) {
        // Save the current position and deliver queued progress before the
        // event loop stops, so the Nuvio server gets the latest position.
        if self.player_active {
            self.save_progress(true);
            self.floppy_finish_playback();
            self.tracking_finish_playback();
        }
        let state = crate::bridge::app_state();
        let _ = self.rt.block_on(async {
            tokio::time::timeout(
                Duration::from_millis(1500),
                crate::flush_progress_pending_now(state),
            )
            .await
        });
        // Give an in-flight final Trakt/Simkl scrobble (and a token refresh
        // in front of it) a moment to finish before the process exits.
        let tasks = self.tracking_tasks.clone();
        self.rt.block_on(async move {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(1500);
            while tasks.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                if tokio::time::Instant::now() >= deadline {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        });
        win::tray_remove(self.tray_hwnd());
        request_exit(0);
    }

    fn apply_home_layout(&mut self, payload: crate::HomeLayoutPayload) {
        let len = payload.rows.len();
        let mut items = Vec::with_capacity(len);
        for (idx, row) in payload.rows.iter().enumerate() {
            let (title, subtitle) = if row.is_continue {
                (
                    self.t("Fortsæt", "Continue watching").to_string(),
                    self.t("Dine igangværende titler", "Your in-progress titles").to_string(),
                )
            } else {
                let type_label = match row.media_type.as_str() {
                    "series" => self.t("Serie", "Series"),
                    "movie" => self.t("Film", "Movie"),
                    _ => String::new(),
                };
                let subtitle = match (row.subtitle.is_empty(), type_label.is_empty()) {
                    (true, true) => String::new(),
                    (true, false) => type_label,
                    (false, true) => row.subtitle.clone(),
                    (false, false) => format!("{} · {}", row.subtitle, type_label),
                };
                (
                    self.catalog_name_text(&row.key, &row.subtitle, &row.title),
                    subtitle,
                )
            };
            items.push(HomeLayoutItem {
                key: shared(&row.key),
                title: shared(&title),
                subtitle: shared(&subtitle),
                visible: row.visible,
                over_limit: row.over_limit,
                first: idx == 0,
                last: idx + 1 == len,
            });
        }
        self.home_continue_visible = payload.continue_visible;
        self.home_continue_index = payload.continue_index;
        self.home_all_hidden = payload.all_hidden;
        self.app.set_home_layout(model_rc(items));
        self.refresh_home_order();
    }

    fn refresh_home_layout_settings(&mut self) {
        let state = crate::bridge::app_state();
        match crate::home_layout(state) {
            Ok(payload) => self.apply_home_layout(payload),
            Err(e) => {
                let msg = self.err(&e);
                self.app.set_settings_status(shared(&msg));
            }
        }
    }

    /// The backend saved the layout; refresh the list and drop the old Home
    /// rows so they load again with the new order/visibility.
    fn after_home_layout_changed(&mut self, payload: crate::HomeLayoutPayload) {
        self.apply_home_layout(payload);
        self.home_sections.clear();
        drop_grid_cache(&mut self.home_grid, &mut self.images);
        self.home_loaded = false;
        self.home_loading = false;
        self.home_status.clear();
        self.update_home_flags();
        if self.page == PAGE_HOME {
            self.load_home(false);
        }
        let status = self.t("Gemt.", "Saved.");
        self.app.set_settings_status(shared(&status));
    }

    fn run_home_layout_result(&mut self, res: Result<crate::HomeLayoutPayload, String>) {
        match res {
            Ok(payload) => self.after_home_layout_changed(payload),
            Err(e) => {
                let msg = self.err(&e);
                self.app.set_settings_status(shared(&msg));
            }
        }
    }

    fn home_layout_move(&mut self, key: &str, delta: i32) {
        let state = crate::bridge::app_state();
        let res = crate::home_layout_move(state, key.to_string(), delta);
        self.run_home_layout_result(res);
    }

    fn home_layout_toggle(&mut self, key: &str) {
        let state = crate::bridge::app_state();
        let res = crate::home_layout_toggle(state, key.to_string());
        self.run_home_layout_result(res);
    }

    fn home_layout_reset(&mut self) {
        let state = crate::bridge::app_state();
        let res = crate::home_layout_reset(state);
        self.run_home_layout_result(res);
    }

    /// Saves one playback-related setting and shows an error next to the
    /// Settings heading when saving fails.
    fn save_playback_pref_edit(&mut self, edit: impl FnOnce(&mut crate::DesktopSettings)) -> bool {
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        edit(&mut settings);
        match crate::save_settings(state, settings, None) {
            Ok(()) => true,
            Err(e) => {
                let msg = self.err(&e);
                self.app.set_settings_status(shared(&msg));
                false
            }
        }
    }

    fn mark_playback_saved(&mut self) {
        let msg = self.t("Gemt.", "Saved.");
        self.app.set_settings_status(shared(&msg));
    }

    /// Pushes the four playback language preferences with human-readable
    /// labels for the pickers.
    fn apply_pref_lang_props(&self, settings: &crate::DesktopSettings) {
        let en = self.lang_en;
        let auto = pick(en, "Automatic", "Automatisk");
        let none = pick(en, "None", "Ingen");
        let audio = settings.preferred_audio_lang.as_str();
        let sub = settings.preferred_sub_lang.as_str();
        let audio2 = settings.secondary_preferred_audio_lang.as_str();
        let sub2 = settings.secondary_preferred_sub_lang.as_str();
        self.app.set_settings_pref_audio_sel(shared(&playback_lang_selected(audio)));
        self.app.set_settings_pref_sub_sel(shared(&playback_lang_selected(sub)));
        self.app
            .set_settings_pref_audio_2_sel(shared(&playback_lang_selected(audio2)));
        self.app
            .set_settings_pref_sub_2_sel(shared(&playback_lang_selected(sub2)));
        self.app
            .set_settings_pref_audio_display(shared(&playback_lang_display(audio, en, auto)));
        self.app
            .set_settings_pref_sub_display(shared(&playback_lang_display(sub, en, auto)));
        self.app
            .set_settings_pref_audio_2_display(shared(&playback_lang_display(audio2, en, none)));
        self.app
            .set_settings_pref_sub_2_display(shared(&playback_lang_display(sub2, en, none)));
    }

    /// Saves one language picked in Settings → Playback right away. `kind` is
    /// "audio", "sub", "audio2" or "sub2"; an empty code means automatic/none.
    fn pick_pref_lang(&mut self, kind: &str, code: &str) {
        if !matches!(kind, "audio" | "sub" | "audio2" | "sub2") {
            return;
        }
        let code = code.trim().to_lowercase();
        if !code.is_empty() && !PLAYBACK_LANGUAGES.iter().any(|l| l.0 == code) {
            return;
        }
        if self.save_playback_pref_edit(|s| match kind {
            "audio" => s.preferred_audio_lang = code.clone(),
            "sub" => s.preferred_sub_lang = code.clone(),
            "audio2" => s.secondary_preferred_audio_lang = code.clone(),
            _ => s.secondary_preferred_sub_lang = code.clone(),
        }) {
            let state = crate::bridge::app_state();
            let settings = crate::load_settings_inner(&state.kv);
            self.apply_pref_lang_props(&settings);
            self.mark_playback_saved();
        }
    }

    /// Filters the open language picker as the user types in its search
    /// field. An empty query shows the common languages plus the selected one
    /// again, or every language when `all` is set.
    fn search_pref_langs(&mut self, query: &str, selected: &str, all: bool) {
        self.app.set_lang_options(model_rc(filter_playback_lang_options(
            self.lang_en,
            query,
            selected,
            all,
        )));
    }

    /// Saves the optional mpv path from Settings → Playback. Only shown (and
    /// used) when the external mpv player is enabled.
    fn save_mpv_path(&mut self, mpv_path: &str) {
        let path = mpv_path.trim().to_string();
        if self.save_playback_pref_edit(|s| s.mpv_path = path.clone()) {
            self.app.set_settings_mpv_path(shared(&path));
            self.mark_playback_saved();
        }
    }

    /// Pushes the saved subtitle style to the running player.
    fn apply_subtitle_style_now(&self) {
        let state = crate::bridge::app_state();
        let settings = crate::load_settings_inner(&state.kv);
        let _ = state.player.apply_subtitle_style(&settings.subtitle_style);
    }

    fn pick_subtitle_size(&mut self, key: &str) {
        let size: f64 = match key.trim() {
            "16" => 16.0,
            "24" => 24.0,
            "28" => 28.0,
            _ => 20.0,
        };
        let norm = normalize_subtitle_size(size).to_string();
        if self.save_playback_pref_edit(|s| s.subtitle_style.font_size_sp = size) {
            self.app.set_subtitle_size(shared(&norm));
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn toggle_subtitle_bold(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).subtitle_style.bold;
        if self.save_playback_pref_edit(|s| s.subtitle_style.bold = value) {
            self.app.set_subtitle_bold(value);
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn toggle_subtitle_outline(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).subtitle_style.outline_enabled;
        if self.save_playback_pref_edit(|s| s.subtitle_style.outline_enabled = value) {
            self.app.set_subtitle_outline(value);
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn toggle_subtitle_shadow(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).subtitle_style.shadow_enabled;
        if self.save_playback_pref_edit(|s| s.subtitle_style.shadow_enabled = value) {
            self.app.set_subtitle_shadow(value);
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn toggle_subtitle_bg(&mut self) {
        let state = crate::bridge::app_state();
        let current = crate::load_settings_inner(&state.kv)
            .subtitle_style
            .background_color;
        let on = current.trim().to_ascii_lowercase().starts_with("#00");
        let value = if on { "#B3000000" } else { "#00000000" };
        if self.save_playback_pref_edit(|s| {
            s.subtitle_style.background_color = value.to_string()
        }) {
            self.app.set_subtitle_bg(on);
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn pick_subtitle_color(&mut self, key: &str) {
        let hex = crate::subtitle_text_color_hex(key).to_string();
        let norm = crate::subtitle_text_color_key(&hex);
        if self.save_playback_pref_edit(|s| s.subtitle_style.text_color = hex) {
            self.app.set_subtitle_color(shared(norm));
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn pick_subtitle_outline_color(&mut self, key: &str) {
        let hex = crate::subtitle_outline_color_hex(key).to_string();
        let norm = crate::subtitle_outline_color_key(&hex);
        if self.save_playback_pref_edit(|s| s.subtitle_style.outline_color = hex) {
            self.app.set_subtitle_outline_color(shared(norm));
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn pick_subtitle_pos(&mut self, key: &str) {
        let offset = crate::subtitle_position_offset(key);
        if self
            .save_playback_pref_edit(|s| s.subtitle_style.bottom_offset = offset)
        {
            self.app
                .set_subtitle_pos(shared(crate::subtitle_position_key(offset)));
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn pick_subtitle_font(&mut self, key: &str) {
        let name = crate::subtitle_font_name(key);
        let norm = crate::subtitle_font_key(name.as_deref());
        if self.save_playback_pref_edit(|s| s.subtitle_style.font_name = name) {
            self.app.set_subtitle_font(shared(norm));
            self.apply_subtitle_style_now();
            self.mark_playback_saved();
        }
    }

    fn toggle_auto_subtitle(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).auto_subtitle_select;
        if self.save_playback_pref_edit(|s| s.auto_subtitle_select = value) {
            self.app.set_auto_subtitle_select(value);
            self.mark_playback_saved();
        }
    }

    fn toggle_subtitle_strip_sdh(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).subtitle_strip_sdh;
        if self.save_playback_pref_edit(|s| s.subtitle_strip_sdh = value) {
            self.app.set_subtitle_strip_sdh(value);
            self.mark_playback_saved();
        }
    }

    fn toggle_next_episode(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).next_episode_enabled;
        if self.save_playback_pref_edit(|s| s.next_episode_enabled = value) {
            self.app.set_next_episode_enabled(value);
            self.banner_enabled = value;
            if !value {
                self.cancel_next_flow(true);
                self.hide_banner();
                self.bar.set_has_next(false);
            } else {
                self.bar
                    .set_has_next(self.next_ep.is_some() && self.next_aired);
                self.update_banner();
            }
            self.mark_playback_saved();
        }
    }

    fn toggle_skip_playback(&mut self, which: &str) {
        let state = crate::bridge::app_state();
        let s = crate::load_settings_inner(&state.kv);
        let (value, apply): (bool, fn(&mut crate::DesktopSettings, bool)) = match which {
            "master" => (!s.skip_intro_enabled, |s, v| s.skip_intro_enabled = v),
            "intro" => (!s.auto_skip_intro, |s, v| s.auto_skip_intro = v),
            "recap" => (!s.auto_skip_recap, |s, v| s.auto_skip_recap = v),
            _ => (!s.auto_skip_outro, |s, v| s.auto_skip_outro = v),
        };
        if self.save_playback_pref_edit(|s| apply(s, value)) {
            let s = crate::load_settings_inner(&state.kv);
            self.app.set_skip_intro_enabled(s.skip_intro_enabled);
            self.app.set_auto_skip_intro(s.auto_skip_intro);
            self.app.set_auto_skip_recap(s.auto_skip_recap);
            self.app.set_auto_skip_outro(s.auto_skip_outro);
            self.sync_playback_prefs();
            if !s.skip_intro_enabled {
                self.skip_segments.clear();
                self.skip_auto_done.clear();
                self.skip_text.clear();
                self.bar.set_skip_text(shared(""));
            } else if self.player_active
                && self.skip_segments.is_empty()
                && let Some(target) = self.play_target.clone()
            {
                self.spawn_skip_segments(&target);
            }
            self.mark_playback_saved();
        }
    }

    fn toggle_auto_play_next(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).auto_play_next_episode;
        if self.save_playback_pref_edit(|s| s.auto_play_next_episode = value) {
            self.app.set_auto_play_next_episode(value);
            self.sync_playback_prefs();
            self.mark_playback_saved();
        }
    }

    fn pick_next_episode_threshold(&mut self, key: &str) {
        let secs: u32 = match key.trim() {
            "60" => 60,
            "120" => 120,
            "180" => 180,
            _ => 0,
        };
        if self.save_playback_pref_edit(|s| s.next_episode_threshold_secs = secs) {
            self.app.set_episode_threshold(shared(&secs.to_string()));
            self.sync_playback_prefs();
            self.mark_playback_saved();
        }
    }

    fn toggle_still_watching(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).still_watching_enabled;
        if self.save_playback_pref_edit(|s| s.still_watching_enabled = value) {
            self.app.set_still_watching_enabled(value);
            self.sync_playback_prefs();
            self.mark_playback_saved();
        }
    }

    fn pick_still_watching_threshold(&mut self, key: &str) {
        let threshold: u32 = match key.trim() {
            "2" => 2,
            "4" => 4,
            "6" => 6,
            _ => 3,
        };
        if self.save_playback_pref_edit(|s| s.still_watching_threshold = threshold) {
            self.app
                .set_still_watching_threshold(shared(&threshold.to_string()));
            self.sync_playback_prefs();
            self.mark_playback_saved();
        }
    }

    fn toggle_remember_audio_delay(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).remember_audio_delay;
        if self.save_playback_pref_edit(|s| {
            s.remember_audio_delay = value;
            if !value {
                s.audio_delay_ms = 0;
            }
        }) {
            self.app.set_remember_audio_delay(value);
            self.sync_playback_prefs();
            self.mark_playback_saved();
        }
    }

    fn toggle_external_player(&mut self) {
        let state = crate::bridge::app_state();
        let value = !crate::load_settings_inner(&state.kv).external_player_enabled;
        if self.save_playback_pref_edit(|s| s.external_player_enabled = value) {
            self.app.set_external_player_enabled(value);
            self.mark_playback_saved();
        }
    }

    fn pick_night_mode(&mut self, mode: &str) {
        let mode = match mode.trim().to_lowercase().as_str() {
            "low" => "low",
            "medium" => "medium",
            "high" => "high",
            _ => "",
        }
        .to_string();
        if self.save_playback_pref_edit(|s| s.night_mode = mode.clone()) {
            self.app.set_night_mode(shared(&mode));
            self.mark_playback_saved();
        }
    }

    /// Saves the TMDB and MDBList API keys from Settings -> Services and
    /// enables the matching enrichment when a key is present. Clearing a
    /// field disables that service and forgets the key.
    fn save_services(&mut self, tmdb_key: &str, mdblist_key: &str) {
        let tmdb = tmdb_key.trim().to_string();
        let mdblist = mdblist_key.trim().to_string();
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        let changed = tmdb != settings.tmdb_api_key.trim()
            || mdblist != settings.services.mdblist_key.trim()
            || settings.services.tmdb_enabled != !tmdb.is_empty()
            || settings.services.mdblist_enabled != !mdblist.is_empty();
        settings.tmdb_api_key = tmdb.clone();
        settings.services.tmdb_enabled = !tmdb.is_empty();
        settings.services.mdblist_key = mdblist.clone();
        settings.services.mdblist_enabled = !mdblist.is_empty();
        let cleared = tmdb.is_empty() && mdblist.is_empty();
        let msg = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.app.set_settings_tmdb_key(shared(&tmdb));
                self.app.set_settings_mdblist_key(shared(&mdblist));
                if cleared {
                    self.t("Tjenester slået fra.", "Services turned off.")
                } else if changed {
                    self.t(
                        "Gemt. Åbn en titel for at hente de nye data.",
                        "Saved. Open a title to load the new data.",
                    )
                } else {
                    self.t("Gemt.", "Saved.")
                }
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&msg));
        if changed && self.page == PAGE_DETAIL {
            self.reload_detail_meta();
        }
    }

    fn save_server(&mut self, url: &str) {
        let clean = url.trim().to_string();
        if clean.is_empty() {
            let msg = self.t(
                "Skriv en server-URL, eller tryk Nulstil.",
                "Enter a server URL, or press Reset.",
            );
            self.app.set_settings_status(shared(&msg));
            return;
        }
        let msg = self.t("Forbinder…", "Connecting…");
        self.app.set_settings_status(shared(&msg));
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::configure_server(state, Some(clean)).await.map(|_| ());
            let _ = tx.send(Msg::ServerSaved(res));
        });
    }

    fn reset_server(&mut self) {
        let msg = self.t("Forbinder…", "Connecting…");
        self.app.set_settings_status(shared(&msg));
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::configure_server(state, None).await.map(|_| ());
            let _ = tx.send(Msg::ServerSaved(res));
        });
    }

    /// Signs out, or for a guest ends the guest state and returns to the login
    /// page so the guest can sign in or create an account.
    fn do_sign_out(&mut self) {
        self.app.set_sign_out_busy(true);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::sign_out(state).await;
            let _ = tx.send(Msg::SignOut(res));
        });
    }

    fn do_sign_in(&mut self, sign_up: bool) {
        let email = self.app.get_email().to_string().trim().to_string();
        let password = self.app.get_password().to_string();
        if email.is_empty() || password.is_empty() {
            self.login_error_src = Some(LoginErr::MissingFields);
            self.render_login_error();
            return;
        }
        self.login_error_src = None;
        self.login_status_src = Some(LoginStatus::SigningIn);
        self.app.set_login_busy(true);
        self.render_login_error();
        self.render_login_status();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = if sign_up {
                crate::sign_up_email(state, email, password).await
            } else {
                crate::sign_in_email(state, email, password).await
            };
            let _ = tx.send(Msg::Auth(res));
        });
    }

    fn do_guest(&mut self) {
        self.login_error_src = None;
        self.app.set_login_error(shared(""));
        self.app.set_login_busy(true);
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::continue_as_guest(state).await;
            let _ = tx.send(Msg::Auth(res));
        });
    }

    fn login_save_server(&mut self) {
        let url = self.app.get_server_url().to_string();
        self.save_server(&url);
        self.login_status_src = Some(LoginStatus::SavingServer);
        self.render_login_status();
    }

    fn login_reset_server(&mut self) {
        self.reset_server();
        self.app.set_server_url(shared(""));
        self.login_status_src = Some(LoginStatus::SavingServer);
        self.render_login_status();
    }

    fn on_login_lang_toggle(&mut self) {
        let next = if self.lang_en { "da" } else { "en" };
        self.pick_lang(next);
    }

    // ----- addons -----

    fn load_addons(&mut self) {
        let state = crate::bridge::app_state();
        match crate::list_addons(state) {
            Ok(list) => self.set_addons(list),
            Err(e) => {
                self.addons_status = self.err(&e);
                self.app.set_addons_status(shared(&self.addons_status));
            }
        }
    }

    fn rebuild_addons(&mut self) {
        let mut total = 0usize;
        let mut active = 0usize;
        let mut catalogs = 0usize;
        let mut logos: Vec<Option<String>> = Vec::new();
        let mut items: Vec<AddonItem> = Vec::with_capacity(self.addons.len());
        for i in 0..self.addons.len() {
            let (enabled, url, name, version, description, configurable, p2p, logo_url, res_count, cat_count) = {
                let a = &self.addons[i];
                let hints = &a.manifest.behavior_hints;
                (
                    a.enabled,
                    a.manifest_url.clone(),
                    a.manifest.name.clone(),
                    a.manifest.version.clone(),
                    a.manifest.description.clone(),
                    hints.configurable || hints.configuration_required,
                    hints.p2p,
                    a.manifest
                        .logo_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    a.manifest.resources.len(),
                    a.manifest.catalogs.len(),
                )
            };
            total += 1;
            if enabled {
                active += 1;
                catalogs += cat_count;
            }
            let has_logo = logo_url.is_some();
            let logo = self.image_for(logo_url.as_deref(), 160);
            logos.push(logo_url);
            let initial = name
                .trim()
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            let info = if self.lang_en {
                format!(
                    "{} {}, {} {}",
                    cat_count,
                    if cat_count == 1 { "catalog" } else { "catalogs" },
                    res_count,
                    if res_count == 1 { "resource" } else { "resources" }
                )
            } else {
                format!(
                    "{} {}, {} {}",
                    cat_count,
                    if cat_count == 1 { "katalog" } else { "kataloger" },
                    res_count,
                    if res_count == 1 { "ressource" } else { "ressourcer" }
                )
            };
            items.push(AddonItem {
                url: shared(&url),
                name: shared(&name),
                version: shared(&version),
                description: shared(&description),
                enabled,
                logo,
                has_logo,
                initial: shared(&initial),
                info: shared(&info),
                configurable,
                p2p,
                first: i == 0,
                last: i + 1 == self.addons.len(),
            });
        }
        self.addon_logos = logos;
        self.app.set_addons(model_rc(items));
        self.app.set_addons_stat_total(shared(&total.to_string()));
        self.app.set_addons_stat_active(shared(&active.to_string()));
        self.app.set_addons_stat_catalogs(shared(&catalogs.to_string()));
    }

    fn set_addons(&mut self, list: Vec<crate::StoredAddon>) {
        let sig = |l: &[crate::StoredAddon]| -> Vec<String> {
            l.iter()
                .filter(|a| a.enabled)
                .map(|a| {
                    let cats: Vec<String> = a
                        .manifest
                        .catalogs
                        .iter()
                        .map(|c| format!("{}:{}:{}", c.r#type, c.id, c.name))
                        .collect();
                    format!("{}|{}|{}", a.manifest_url, a.manifest.version, cats.join(","))
                })
                .collect()
        };
        let new_sig = sig(&list);
        // The first list load only records the baseline, so simply visiting the
        // Addons page does not throw away the loaded Home content.
        let changed = match &self.addons_sig {
            Some(prev) => prev != &new_sig,
            None => false,
        };
        self.addons_sig = Some(new_sig);
        self.addons = list;
        self.rebuild_addons();
        self.app.set_addons_busy(self.addons_busy);
        self.app.set_addons_status(shared(&self.addons_status));
        if changed {
            self.invalidate_home();
        }
    }

    fn invalidate_home(&mut self) {
        self.has_enabled_addons = self.addons.iter().any(|a| a.enabled);
        self.home_loaded = false;
        self.home_loading = false;
        self.home_sections.clear();
        drop_grid_cache(&mut self.home_grid, &mut self.images);
        self.home_status.clear();
        self.clear_cw();
        self.update_home_flags();
        if self.page == PAGE_HOME {
            // Still on Home (e.g. addons changed in the background): reload so
            // the page and the Continue-watching row come straight back.
            self.load_home(false);
        } else if self.page == PAGE_CONTINUE {
            // The Continue page uses the same cleared list; rebuild its cards.
            self.refresh_cw();
        }
    }

    fn addon_add(&mut self, url: &str) {
        let clean = url.trim().to_string();
        if clean.is_empty() || self.addons_busy {
            return;
        }
        self.addons_busy = true;
        self.app.set_addons_busy(true);
        self.addons_status = self.t("Tilføjer…", "Adding…");
        self.app.set_addons_status(shared(&self.addons_status));
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = match crate::add_addon(state, clean).await {
                Ok(_) => crate::list_addons(crate::bridge::app_state()),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::AddonAdded(res));
        });
    }

    fn on_addons(&mut self, res: Result<Vec<crate::StoredAddon>, String>, clear_input: bool) {
        self.addons_busy = false;
        self.app.set_addons_busy(false);
        match res {
            Ok(list) => {
                self.addons_status.clear();
                if clear_input {
                    self.app.set_addon_url(shared(""));
                }
                self.set_addons(list);
            }
            Err(e) => {
                self.addons_status = self.err(&e);
                self.app.set_addons_status(shared(&self.addons_status));
            }
        }
    }

    fn addon_toggle(&mut self, url: &str) {
        let enabled = self
            .addons
            .iter()
            .find(|a| a.manifest_url == url)
            .map(|a| !a.enabled)
            .unwrap_or(true);
        let state = crate::bridge::app_state();
        match crate::toggle_addon(state, url.to_string(), enabled) {
            Ok(list) => self.set_addons(list),
            Err(e) => {
                self.addons_status = self.err(&e);
                self.app.set_addons_status(shared(&self.addons_status));
            }
        }
    }

    fn addon_remove(&mut self, url: &str) {
        let state = crate::bridge::app_state();
        match crate::remove_addon(state, url.to_string()) {
            Ok(list) => {
                self.addons_status.clear();
                self.set_addons(list);
            }
            Err(e) => {
                self.addons_status = self.err(&e);
                self.app.set_addons_status(shared(&self.addons_status));
            }
        }
    }

    fn addon_move(&mut self, url: &str, delta: i32) {
        let state = crate::bridge::app_state();
        match crate::move_addon(state, url.to_string(), delta) {
            Ok(list) => self.set_addons(list),
            Err(e) => {
                self.addons_status = self.err(&e);
                self.app.set_addons_status(shared(&self.addons_status));
            }
        }
    }

    fn addon_refresh(&mut self, url: &str) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let url = url.to_string();
        let epoch = self.profile_epoch;
        self.addons_status = self.t("Opdaterer…", "Refreshing…");
        self.app.set_addons_status(shared(&self.addons_status));
        self.rt.spawn(async move {
            let res = crate::refresh_addon(state, url).await;
            let _ = tx.send(Msg::Addons(epoch, res));
        });
    }

    // ----- cards / navigation -----

    fn on_card_picked(&mut self, key: &str) {
        if let Some(rest) = key.strip_prefix("m|") {
            if let Some((mt, id)) = rest.split_once('|') {
                self.open_detail(mt, id);
            }
        } else if key.starts_with("cw|") {
            let Some(card) = self.cw_card(key) else {
                return;
            };
            if card.kind == "done" {
                // Finished/caught-up series: open its detail page so an episode
                // or a rewatch can be picked.
                self.open_continue_detail(&card);
                return;
            }
            let tmdb_id =
                tmdb_from_id(&card.content_id).or_else(|| tmdb_from_id(&card.video_id));
            let start_secs = if card.kind == "next" {
                Some(0.0)
            } else {
                Some(card.position_ms as f64 / 1000.0)
            };
            let target = PlayTarget {
                content_id: card.content_id.clone(),
                detail_id: cw_detail_id(&card).to_string(),
                media_type: card.content_type.clone(),
                video_id: card.video_id.clone(),
                play_id: card.video_id.clone(),
                tmdb_id,
                season: card.season,
                episode: card.episode,
                title: card.title.clone(),
                episode_title: card.episode_title.clone().unwrap_or_default(),
                start_secs,
            };
            self.open_streams(target);
        }
    }

    /// Continue card behind a `cw|…` key, cloned out of the keyed list.
    fn cw_card(&self, key: &str) -> Option<CwCardDto> {
        let order = *self.cw_by_key.get(key)?;
        self.cw_cards.get(&order).cloned()
    }

    /// Opens the detail page of a Continue card's title (the series of an
    /// episode card, or the movie) through the resolved meta id.
    fn open_continue_detail(&mut self, card: &CwCardDto) {
        let (mt, id) = cw_detail_target(card);
        self.open_detail(mt, id);
    }

    /// `continue-title-picked`: the title text on a Continue card opens the
    /// title's page instead of the episode's sources, so the series or movie
    /// can be picked from its own page (episodes, info, rewatch).
    fn on_continue_title_picked(&mut self, key: &str) {
        if let Some(card) = self.cw_card(key) {
            self.open_continue_detail(&card);
        }
    }

    fn streams_back(&mut self) {
        if self.nav_idx > 0 {
            self.nav_back();
            return;
        }
        self.streams_ctx = None;
        if self.detail.is_some() {
            self.nav_silent = true;
            self.enter_page(PAGE_DETAIL);
        } else {
            self.enter_page(PAGE_HOME);
        }
    }

    fn on_escape(&mut self) {
        if self.player_active {
            self.close_player();
            return;
        }
        match self.page {
            PAGE_DETAIL => self.detail_back(),
            PAGE_STREAMS => self.streams_back(),
            PAGE_ADDONS => self.nav_back_or(PAGE_SETTINGS),
            PAGE_SEARCH | PAGE_LIBRARY | PAGE_CONTINUE | PAGE_CALENDAR | PAGE_SETTINGS => {
                self.nav_back_or(PAGE_HOME)
            }
            PAGE_LIVE => {
                if self.live_editing && !self.live_catalog.channels.is_empty() {
                    self.on_live_cancel_edit();
                } else if self.live_show_guide {
                    self.on_live_guide_toggle();
                } else {
                    self.nav_back_or(PAGE_HOME);
                }
            }
            _ => {}
        }
    }

    // ----- events from the backend -----

    fn on_ui_event(&mut self, ev: bridge::UiEvent) {
        let (event, payload) = match ev {
            bridge::UiEvent::PlayerState(st) => {
                if self.player_active {
                    self.apply_player_state(*st);
                }
                return;
            }
            bridge::UiEvent::Json { event, payload } => (event, payload),
        };
        match event.as_str() {
            "home:section" => self.on_home_section(payload),
            "home:continue-watching-item" => self.on_cw_item(payload),
            "home:continue-watching-update" => self.on_cw_update(payload),
            "home:continue-watching-plan" => self.on_cw_plan(payload),
            "home:continue-watching-settled" => self.on_cw_settled(payload),
            "home:continue-watching-done" => self.on_cw_done(payload),
            "progress:synced" => {
                let prev = self
                    .play
                    .as_ref()
                    .and_then(|p| self.progress.get(&p.progress_key))
                    .cloned();
                self.progress =
                    crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
                self.refresh_detail_flags();
                // When newer progress from another player is further ahead
                // (for example after this player was paused), move playback to
                // that position instead of later pushing the old position
                // with a fresh timestamp. An explicit "start from beginning"
                // target is kept because `start_play` checks it itself.
                if self.player_active && !self.player_ended
                    && let (Some(play), Some(prev)) = (&self.play, prev)
                    && let Some(cur) = self.progress.get(&play.progress_key)
                    && cur.last_watched > prev.last_watched
                {
                    let cur_ms = (self.player_pos * 1000.0).round() as i64;
                    if should_adopt_remote_progress(
                        prev.position,
                        cur_ms,
                        cur.position,
                        cur.duration,
                    ) {
                        let target = cur.position as f64 / 1000.0;
                        let state = crate::bridge::app_state();
                        let _ = crate::player_seek(state, target);
                        self.player_pos = target;
                        self.player_buffered = self.player_buffered.max(target);
                        self.push_bar_state();
                    }
                }
                if self.page == PAGE_CALENDAR {
                    self.refresh_calendar(false);
                }
            }
            "app:update_progress" => self.on_update_progress(payload),
            "home:done" => self.on_home_done(),
            "search:section" => self.on_search_section(payload),
            "search:done" => self.on_search_done(payload),
            "streams:addon" => self.on_streams_addon(payload),
            "streams:active_scrapers" => self.on_active_scrapers(payload),
            "streams:done" => {
                let search_gen = payload.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
                if search_gen == self.next_search_gen && self.next_searching {
                    self.decide_next_episode(true);
                } else if search_gen == self.sources_gen && self.player_active {
                    self.sources_loading = false;
                    self.rebuild_sources_model();
                } else if search_gen == self.streams_gen
                    && self.page == PAGE_STREAMS
                {
                    self.streams_loading = false;
                    self.app.set_streams_loading(false);
                }
            }
            "player:ui_event" => {
                let et = payload
                    .get("event_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if et == "back" {
                    self.close_player();
                }
            }
            _ => {}
        }
    }

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Auth(res) => self.on_auth(res),
            Msg::ProfilesRefreshed(epoch, res) => self.on_profiles_refreshed(epoch, res),
            Msg::SignOut(res) => match res {
                Ok(()) => {
                    self.app.set_sign_out_busy(false);
                    self.reset_session_data();
                    self.page = PAGE_LOGIN;
                    self.app.set_page(PAGE_LOGIN);
                    self.login_status_src = None;
                    self.login_error_src = None;
                    self.app.set_login_status(shared(""));
                    self.app.set_login_error(shared(""));
                    self.app.set_password(shared(""));
                    self.spawn_auth_status();
                }
                Err(e) => {
                    self.app.set_sign_out_busy(false);
                    let e = self.err(&e);
                    self.app.set_settings_status(shared(&e));
                }
            },
            Msg::ServerSaved(res) => match res {
                Ok(()) => {
                    self.reset_session_data();
                    self.page = PAGE_LOGIN;
                    self.app.set_page(PAGE_LOGIN);
                    self.login_status_src = Some(LoginStatus::ServerSaved);
                    self.login_error_src = None;
                    self.render_login_status();
                    self.render_login_error();
                    self.spawn_auth_status();
                }
                Err(e) => {
                    // The server fields are also on the login page: stop the
                    // "Saving server…" line and show the error there too.
                    let msg = self.err(&e);
                    self.app.set_settings_status(shared(&msg));
                    self.login_status_src = None;
                    self.login_error_src = Some(LoginErr::Backend(e));
                    self.render_login_status();
                    self.render_login_error();
                }
            },
            Msg::HomeAck(epoch, res) => {
                if epoch == self.profile_epoch {
                    self.on_home_ack(res);
                }
            }
            Msg::Calendar { run_id, result } => self.on_calendar(run_id, result),
            Msg::LiveLoaded { run_id, result } => self.on_live_loaded(run_id, result),
            Msg::LiveGuide { run_id, result } => self.on_live_guide(run_id, result),
            Msg::LiveLink {
                run_id,
                channel_id,
                result,
            } => self.on_live_link(run_id, channel_id, result),
            Msg::SearchAck { seq, result } => self.on_search_ack(seq, result),
            Msg::Detail(mt, id, res) => self.on_detail(mt, id, res),
            Msg::EpisodeOverviews {
                content_id,
                season,
                texts,
            } => self.on_episode_overviews(content_id, season, texts),
            Msg::StreamAck { search_gen, result } => self.on_stream_ack(search_gen, result),
            Msg::SourcesAck { search_gen, result } => self.on_sources_ack(search_gen, result),
            Msg::NextStreamAck { search_gen, result } => {
                self.on_next_stream_ack(search_gen, result)
            }
            Msg::NextEp {
                content_id,
                season,
                episode,
                result,
            } => self.on_next_ep_meta(content_id, season, episode, result),
            Msg::WatchedKeys(epoch, res) => {
                if epoch == self.profile_epoch {
                    self.on_watched_keys(res);
                }
            }
            Msg::WatchedToggled(res) => self.on_watched_toggled(res),
            Msg::FloppyConnected(res) => self.on_floppy_connected(res),
            Msg::FloppySynced(res) => self.on_floppy_synced(res),
            Msg::FloppyDiag(generation, res) => self.on_floppy_diag(generation, res),
            Msg::TraktAuthStarted(generation, res) => {
                self.on_trakt_auth_started(generation, res)
            }
            Msg::TraktAuthDone(generation, res) => self.on_trakt_auth_done(generation, res),
            Msg::SimklAuthStarted(generation, res) => {
                self.on_simkl_auth_started(generation, res)
            }
            Msg::SimklAuthDone(generation, res) => self.on_simkl_auth_done(generation, res),
            Msg::TrackingSynced(res) => self.on_tracking_synced(res),
            Msg::LibraryPulled(epoch, res) => {
                if epoch == self.profile_epoch {
                    self.on_library_pulled(res);
                }
            }
            Msg::LibraryToggled(id, res) => self.on_library_toggled(id, res),
            Msg::ContinueAction(res) => self.on_continue_action(res),
            Msg::Addons(epoch, res) => {
                if epoch == self.profile_epoch {
                    self.on_addons(res, false);
                }
            }
            Msg::AddonAdded(res) => self.on_addons(res, true),
            Msg::AddonSubs { generation, result } => {
                if generation == self.subs_gen && self.player_active {
                    self.addon_subs_loading = false;
                    if let Ok(list) = result {
                        self.addon_subs = list
                            .into_iter()
                            .filter(|s| !s.url.trim().is_empty())
                            .collect();
                    }
                    self.sync_bar_models();
                    self.push_sync_state();
                }
            }
            Msg::SubtitleCues { generation, result } => {
                if !self.player_active || generation != self.sync_gen {
                    return;
                }
                self.sync_loading = false;
                match result {
                    Ok(cues) => {
                        self.sync_cues = cues;
                        self.sync_for = self.active_addon_sub();
                        self.sync_error = false;
                    }
                    Err(_) => {
                        self.sync_cues.clear();
                        self.sync_for = None;
                        self.sync_error = true;
                    }
                }
                self.push_sync_state();
                self.layout_bar(true, None);
            }
            Msg::SkipSegments { generation, result } => {
                if self.player_active
                    && generation == self.skip_gen
                    && let Ok(segs) = result
                {
                    self.skip_auto_done = vec![false; segs.len()];
                    self.skip_segments = segs;
                    self.push_bar_state();
                }
            }
            Msg::UpdateChecked(res) => self.on_update_checked(res),
            Msg::UpdateInstalled(res) => self.on_update_installed(res),
            Msg::Image { url, result } => self.on_image(&url, result),
            Msg::Video(action) => self.on_video_action(action),
            Msg::Bar(action) => self.on_bar(action),
            Msg::Nav(action) => self.on_nav(action),
            Msg::Tray(action) => self.on_tray(action),
        }
    }

    /// True while something needs the 33 ms tick (player overlay, animations
    /// that follow the tick, loading spinners or queued work). When idle the
    /// timer slows down and wakes through `UiSender` or the bridge hooks.
    fn wants_fast_tick(&self) -> bool {
        self.player_active
            || self.player_loading
            || self.player_buffering
            || self.bar_visible
            || self.banner_visible
            || !self.pending_images.is_empty()
            || self.loading_images > 0
            || self.streams_dirty
            || self.home_loading
            || self.cw_pending
            || self.calendar_loading
            || self.live_loading
            || self.live_guide_loading
            || self.library_loading
            || self.detail_busy
            || self.streams_loading
            || self.floppy_syncing
            || self.update_checking
            || self.update_busy
            || self.addons_busy
            || self.next_searching
            || self.sync_loading
            || self.backfill_active.is_some()
            || matches!(
                self.login_status_src,
                Some(LoginStatus::SigningIn) | Some(LoginStatus::SavingServer)
            )
    }

    fn tick(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        bridge::drain_main_tasks();
        let mut count = 0;
        while count < 300 {
            match self.rx_ui.try_recv() {
                Ok(ev) => {
                    self.on_ui_event(ev);
                    count += 1;
                }
                Err(_) => break,
            }
        }
        let mut count = 0;
        while count < 500 {
            match self.rx_msg.try_recv() {
                Ok(msg) => {
                    self.on_msg(msg);
                    count += 1;
                }
                Err(_) => break,
            }
        }
        // Release the posters of the page just left and load the ones the
        // new page needs.
        self.sync_page_images();
        if self.search_focus_pending && self.page == PAGE_SEARCH {
            self.search_focus_pending = false;
            self.search_focus_tick = self.search_focus_tick.wrapping_add(1);
            self.app.set_search_focus_tick(self.search_focus_tick);
        }
        if self.streams_dirty {
            self.streams_dirty = false;
            self.rebuild_streams_model();
        }
        // Live TV keeps "now"/progress bars and the guide's now line current:
        // rebuild the visible live view once per minute while it is on screen.
        if self.page == PAGE_LIVE
            && !self.live_catalog.channels.is_empty()
            && !self.live_loading
            && !self.live_editing
            && !self.player_active
        {
            let minute = (win::epoch_ms() / 60_000) as i64;
            if minute != self.live_minute {
                self.live_minute = minute;
                if self.live_show_guide {
                    self.rebuild_live_guide(false);
                } else {
                    self.rebuild_live_channels();
                }
            }
        }
        if let Some(cols) = self.home_cols_pending.take()
            && cols != self.home_cols
        {
            let prev = self.home_cols_now();
            self.home_cols = cols;
            // Skip the rebuild when every section still shows the same number
            // of cards (for example the first report matching the estimate).
            let changed = home_show_counts_change(
                self.home_sections.values().map(|s| s.items.len()),
                prev,
                cols,
            );
            if changed {
                self.rebuild_home();
            }
        }
        // A failed update check is retried while the login page is showing:
        // without login there is no Settings card to start a new check from,
        // so an offline launch would otherwise never show the update bar.
        if self.page == PAGE_LOGIN
            && self.update_retry_at_ms != 0
            && !self.update_checking
            && !self.update_busy
            && win::epoch_ms() >= self.update_retry_at_ms
        {
            self.spawn_update_check();
        }
        self.tick_player();
        if self.player_active && self.player_dur > 10.0 && self.play.is_some() {
            self.save_progress(false);
        }
        self.tick_floppy();
        self.tick_tracking();
        self.pump_images();
    }

}

static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn focus_hwnd(hwnd: isize) {
    win::focus_raw(hwnd);
}

pub fn focus_main_window() {
    let hwnd = MAIN_HWND.load(std::sync::atomic::Ordering::SeqCst);
    if hwnd != 0 {
        win::focus(hwnd);
    }
}

pub fn request_exit(_code: i32) {
    let _ = slint::quit_event_loop();
}

pub fn run() {
    // Only one copy runs at a time. A second start (for example the pinned
    // taskbar link while the window is hidden in the system tray) asks the
    // running copy to show its window and exits before it opens the database.
    if !win::claim_single_instance() {
        win::signal_running_instance();
        return;
    }
    crate::crash_log::install();
    let _ = tracing_subscriber::fmt::try_init();
    // Dark native popup menus; must run before any window is created.
    win::enable_dark_menus();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to start Tokio runtime");
    let rt: &'static tokio::runtime::Runtime = Box::leak(Box::new(rt));
    let _runtime_guard = rt.enter();
    let rt_handle = rt.handle().clone();

    let paths = nuvio_core::storage::AppPaths::resolve().expect("Failed to resolve app paths");
    let kv = nuvio_core::storage::KvStore::open(paths.db_path())
        .expect("Failed to open SQLite KV store");
    let settings = crate::load_settings_inner(&kv);
    nuvio_core::storage::dns::configure(&settings.dns_provider, &settings.dns_custom);
    let cache = nuvio_core::storage::CacheStore::open(paths.cache_db_path())
        .expect("Failed to open Redb cache");
    let addons_http =
        nuvio_core::integrations::addons::AddonClient::new().expect("Failed to init HTTP client");
    crate::metrics::spawn_monitor();

    let state = std::sync::Arc::new(crate::AppState {
        paths,
        kv,
        cache,
        addons_http,
        home_catalog_gen: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        addon_search: std::sync::Mutex::default(),
        supabase: std::sync::Arc::new(std::sync::RwLock::new(None)),
        player: crate::player::EmbeddedPlayer::new(),
    });
    crate::bridge::set_state(state);
    let rx_ui = crate::bridge::init_ui_channel();

    let (tx, rx_msg) = UiSender::channel();
    let img_client = reqwest::Client::builder()
        .user_agent("NuvioDesktop/1.0 (Slint)")
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let app = Rc::new(AppWindow::new().expect("Failed to create Slint window"));
    app.set_app_icon(app_icon());
    let bar = Rc::new(PlayerBar::new().expect("Failed to create player bar window"));
    let banner = Rc::new(NextBanner::new().expect("Failed to create next episode window"));
    let lang_en = settings.app_language.eq_ignore_ascii_case("en");
    apply_labels(&app, lang_en);
    bar.set_labels(player_labels(lang_en));
    bar.set_win_title(player_window_title(lang_en));
    let sync_cues_model: Rc<VecModel<CueItem>> =
        Rc::new(VecModel::from(Vec::<CueItem>::new()));
    bar.set_sync_cues(ModelRc::from(sync_cues_model.clone()));
    let sources_model: Rc<VecModel<SourceItem>> =
        Rc::new(VecModel::from(Vec::<SourceItem>::new()));
    let source_filters_model: Rc<VecModel<StreamCat>> =
        Rc::new(VecModel::from(Vec::<StreamCat>::new()));
    bar.set_sources(ModelRc::from(sources_model.clone()));
    bar.set_source_filters(ModelRc::from(source_filters_model.clone()));
    banner.set_labels(player_labels(lang_en));
    banner.set_action_text(player_labels(lang_en).watch);
    banner.set_playable(true);
    load_icons(app.global::<Ico>());
    load_icons(bar.global::<Ico>());
    load_icons(banner.global::<Ico>());
    // Saved theme and AMOLED must show from the first frame, before (and
    // without) opening Settings.
    let start_theme = crate::normalize_ui_theme(&settings.theme);
    apply_theme_global(&app, start_theme, settings.amoled_black);
    app.set_ui_theme(shared(start_theme));
    app.set_amoled_black(settings.amoled_black);
    app.set_hide_mouse_secs(shared(&hide_mouse_secs_value(settings.hide_mouse_secs).to_string()));
    app.set_controls_transparency(shared(
        &controls_transparency_value(settings.controls_transparency).to_string(),
    ));
    app.set_bar_scale(shared(&bar_scale_value(settings.bar_scale).to_string()));
    win::set_hold_to_speed(settings.hold_to_speed_enabled);

    {
        let t = tx.clone();
        bar.on_play_pause(move || {
            let _ = t.send(Msg::Bar(BarAct::PlayPause));
        });
        let t = tx.clone();
        bar.on_seek_back(move || {
            let _ = t.send(Msg::Bar(BarAct::SeekBack));
        });
        let t = tx.clone();
        bar.on_seek_forward(move || {
            let _ = t.send(Msg::Bar(BarAct::SeekForward));
        });
        let t = tx.clone();
        bar.on_seek_to(move |f| {
            let _ = t.send(Msg::Bar(BarAct::SeekTo(f as f64)));
        });
        let t = tx.clone();
        bar.on_seek_preview(move |f| {
            let _ = t.send(Msg::Bar(BarAct::SeekPreview(f as f64)));
        });
        let t = tx.clone();
        bar.on_volume_changed(move |v| {
            let _ = t.send(Msg::Bar(BarAct::Volume(v as f64)));
        });
        let t = tx.clone();
        bar.on_toggle_menu(move |n| {
            let _ = t.send(Msg::Bar(BarAct::ToggleMenu(n)));
        });
        let t = tx.clone();
        bar.on_audio_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::AudioPicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_audio_output_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::AudioOutputPicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_subtitle_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::SubtitlePicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_subtitle_lang_picked(move |key| {
            let _ = t.send(Msg::Bar(BarAct::SubtitleLangPicked(key.to_string())));
        });
        let t = tx.clone();
        bar.on_speed_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::SpeedPicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_resize_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::ResizePicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_sources_picked(move |index| {
            let _ = t.send(Msg::Bar(BarAct::SourcesPicked(index)));
        });
        let t = tx.clone();
        bar.on_source_filter_picked(move |key| {
            let _ = t.send(Msg::Bar(BarAct::SourcesFilterPicked(key.to_string())));
        });
        let t = tx.clone();
        bar.on_sources_reload(move || {
            let _ = t.send(Msg::Bar(BarAct::SourcesReload));
        });
        let t = tx.clone();
        bar.on_subtitle_delay(move |delta| {
            let _ = t.send(Msg::Bar(BarAct::SubDelay(delta as i64)));
        });
        let t = tx.clone();
        bar.on_subtitle_delay_reset(move || {
            let _ = t.send(Msg::Bar(BarAct::SubDelayReset));
        });
        let t = tx.clone();
        bar.on_audio_delay(move |delta| {
            let _ = t.send(Msg::Bar(BarAct::AudioDelay(delta as i64)));
        });
        let t = tx.clone();
        bar.on_audio_delay_reset(move || {
            let _ = t.send(Msg::Bar(BarAct::AudioDelayReset));
        });
        let t = tx.clone();
        bar.on_skip_segment(move || {
            let _ = t.send(Msg::Bar(BarAct::SkipSegment));
        });
        let t = tx.clone();
        bar.on_chapter_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::ChapterPicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_still_watching_continue(move || {
            let _ = t.send(Msg::Bar(BarAct::StillWatchingContinue));
        });
        let t = tx.clone();
        bar.on_still_watching_exit(move || {
            let _ = t.send(Msg::Bar(BarAct::StillWatchingExit));
        });
        let t = tx.clone();
        bar.on_sync_reload(move || {
            let _ = t.send(Msg::Bar(BarAct::SyncReload));
        });
        let t = tx.clone();
        bar.on_sync_capture(move || {
            let _ = t.send(Msg::Bar(BarAct::SyncCapture));
        });
        let t = tx.clone();
        bar.on_sync_cue_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::SyncCuePicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_toggle_fullscreen(move || {
            let _ = t.send(Msg::Bar(BarAct::ToggleFullscreen));
        });
        let t = tx.clone();
        bar.on_close_requested(move || {
            let _ = t.send(Msg::Bar(BarAct::Close));
        });
        let t = tx.clone();
        bar.on_toggle_maximize(move || {
            let _ = t.send(Msg::Bar(BarAct::ToggleMaximize));
        });
        let t = tx.clone();
        bar.on_next_episode(move || {
            let _ = t.send(Msg::Bar(BarAct::NextEpisode));
        });
        let t = tx.clone();
        bar.on_prev_channel(move || {
            let _ = t.send(Msg::Bar(BarAct::PrevChannel));
        });
        let t = tx.clone();
        bar.on_next_channel(move || {
            let _ = t.send(Msg::Bar(BarAct::NextChannel));
        });
        let t = tx.clone();
        banner.on_watch(move || {
            let _ = t.send(Msg::Video(VideoAction::NextEpisode));
        });
        let t = tx.clone();
        banner.on_dismissed(move || {
            let _ = t.send(Msg::Video(VideoAction::DismissNext));
        });
    }

    let cw_model: Rc<VecModel<ContinueItem>> =
        Rc::new(VecModel::from(Vec::<ContinueItem>::new()));
    let home_cw_model: Rc<VecModel<ContinueItem>> =
        Rc::new(VecModel::from(Vec::<ContinueItem>::new()));
    let calendar_episode_model: Rc<VecModel<CalendarEpisodeItem>> =
        Rc::new(VecModel::from(Vec::<CalendarEpisodeItem>::new()));
    let live_model: Rc<VecModel<LiveChannelItem>> =
        Rc::new(VecModel::from(Vec::<LiveChannelItem>::new()));
    let live_filters_model: Rc<VecModel<LiveFilterItem>> =
        Rc::new(VecModel::from(Vec::<LiveFilterItem>::new()));
    let live_guide_model: Rc<VecModel<LiveGuideRow>> =
        Rc::new(VecModel::from(Vec::<LiveGuideRow>::new()));
    let live_ruler_model: Rc<VecModel<LiveRulerTick>> =
        Rc::new(VecModel::from(Vec::<LiveRulerTick>::new()));
    let episodes_model: Rc<VecModel<EpisodeItem>> =
        Rc::new(VecModel::from(Vec::<EpisodeItem>::new()));
    let detail_cast_model: Rc<VecModel<PersonItem>> =
        Rc::new(VecModel::from(Vec::<PersonItem>::new()));
    let streams_model: Rc<VecModel<StreamItem>> = Rc::new(VecModel::from(Vec::<StreamItem>::new()));
    let streams_cats_model: Rc<VecModel<StreamCat>> =
        Rc::new(VecModel::from(Vec::<StreamCat>::new()));
    let home_grid = CardGrid::new();
    let search_grid = CardGrid::new();
    let library_grid = CardGrid::new();
    let detail_grid = CardGrid::new();
    app.set_continue_cards(ModelRc::from(cw_model.clone()));
    app.set_home_continue_cards(ModelRc::from(home_cw_model.clone()));
    app.set_calendar_episodes(ModelRc::from(calendar_episode_model.clone()));
    app.set_live_channels(ModelRc::from(live_model.clone()));
    app.set_live_filters(ModelRc::from(live_filters_model.clone()));
    app.set_live_guide(ModelRc::from(live_guide_model.clone()));
    app.set_live_guide_ticks(ModelRc::from(live_ruler_model.clone()));
    app.set_detail_episodes(ModelRc::from(episodes_model.clone()));
    app.set_detail_cast(ModelRc::from(detail_cast_model.clone()));
    app.set_detail_extra_sections(detail_grid.model());
    app.set_detail_tab(0);
    app.set_stream_items(ModelRc::from(streams_model.clone()));
    app.set_streams_cats(ModelRc::from(streams_cats_model.clone()));
    app.set_home_sections(home_grid.model());
    app.set_search_sections(search_grid.model());
    app.set_library_sections(library_grid.model());
    app.set_account_lang(shared(if lang_en { "en" } else { "da" }));
    app.set_description_lang(shared(crate::effective_description_lang(&settings)));
    app.set_tray_enabled(settings.tray_enabled);
    app.set_close_to_tray(settings.close_to_tray);
    app.set_calendar_include_watching(settings.calendar_include_watching);
    app.set_calendar_include_library(settings.calendar_include_library);
    app.set_show_specials(settings.show_specials);
    app.set_login_busy(false);
    let login_server = crate::load_server_config_inner(&crate::bridge::state_ref().kv)
        .and_then(|c| c.discovery_url)
        .unwrap_or_default();
    app.set_server_url(shared(&login_server));
    let initial_times =
        crate::load_watched_times_inner(&crate::bridge::state_ref().kv).unwrap_or_default();
    let initial_times_sig = crate::watched_times_sig(&initial_times);

    let ctl = Rc::new(RefCell::new(Ctl {
        app: app.clone(),
        bar: bar.clone(),
        banner: banner.clone(),
        // (Rc handles: Slint components themselves are not Clone)
        rt: rt_handle,
        tx: tx.clone(),
        rx_msg,
        rx_ui,
        img_client,
        lang_en,
        page: PAGE_LOGIN,
        detail_return_page: PAGE_HOME,
        account_email: None,
        account_is_guest: true,
        account_connected: false,
        account_profile: String::new(),
        account_label: String::new(),
        account_text: String::new(),
        profiles: Vec::new(),
        active_profile_index: 0,
        profile_epoch: 0,
        profile_refreshing: false,
        profile_refresh_error: String::new(),
        login_error_src: None,
        login_status_src: None,
        update_info: None,
        update_checking: false,
        update_busy: false,
        update_progress: 0.0,
        update_error: None,
        update_dismissed: false,
        update_retry_at_ms: 0,
        home_sections: HashMap::new(),
        home_loading: false,
        home_loaded: false,
        home_status: String::new(),
        home_cols: 0,
        home_cols_pending: None,
        home_continue_visible: true,
        home_continue_index: 0,
        home_all_hidden: false,
        home_grid,
        has_enabled_addons: false,
        previews: HashMap::new(),
        cw_cards: BTreeMap::new(),
        cw_stage: BTreeMap::new(),
        cw_by_key: HashMap::new(),
        cw_model,
        cw_items: Vec::new(),
        cw_urls: Vec::new(),
        cw_gen: 0,
        cw_pending: false,
        cw_seeds_pending: false,
        home_cw_model,
        home_cw_items: Vec::new(),
        home_cw_urls: Vec::new(),
        calendar_series: Vec::new(),
        calendar_entries: Vec::new(),
        calendar_loading: false,
        calendar_loaded: false,
        calendar_gen: 0,
        calendar_sig: None,
        calendar_month: (0, 0),
        calendar_selected_day: 0,
        calendar_fetched_at: Instant::now(),
        calendar_error: String::new(),
        calendar_target_count: 0,
        calendar_unresolved: 0,
        calendar_episode_model,
        calendar_items: Vec::new(),
        calendar_urls: Vec::new(),
        calendar_include_watching: settings.calendar_include_watching,
        calendar_include_library: settings.calendar_include_library,
        show_specials: settings.show_specials,
        watched_times_sig: initial_times_sig,
        search_seq: 0,
        search_status: String::new(),
        search_sections_seen: 0,
        search_live: Vec::new(),
        search_grid,
        search_query_active: String::new(),
        search_poster_best: None,
        history_cards: Vec::new(),
        history_urls: Vec::new(),
        history_rows: Vec::new(),
        backfill_active: None,
        backfill_poster: None,
        backfill_queue: Vec::new(),
        backfill_tried: HashSet::new(),
        library_grid,
        library_items: Vec::new(),
        library_loading: false,
        library_status: String::new(),
        library_query: String::new(),
        library_sort: "added".to_string(),
        watched: HashSet::new(),
        library_ids: HashSet::new(),
        progress: HashMap::new(),
        floppy_play: None,
        floppy_syncing: false,
        floppy_last_auto_ms: 0,
        floppy_status_src: None,
        floppy_conn_diag: None,
        floppy_diag_gen: 0,
        trakt_status_src: None,
        simkl_status_src: None,
        tracking_syncing: false,
        tracking_last_auto_ms: 0,
        tracking_gen: 0,
        tracking_cancel: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        tracking_tasks: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        track_play: None,
        detail: None,
        detail_req: None,
        detail_busy: false,
        detail_status: String::new(),
        detail_season: 0,
        detail_tab: 0,
        detail_episodes: Vec::new(),
        episodes_model,
        episodes_items: Vec::new(),
        detail_backdrop_url: None,
        detail_grid,
        detail_cast_model,
        detail_cast_entries: Vec::new(),
        detail_meta: None,
        streams: Vec::new(),
        streams_model,
        streams_cats_model,
        streams_filter: "",
        streams_ctx: None,
        streams_gen: 0,
        streams_loading: false,
        streams_status: String::new(),
        streams_dirty: false,
        play_target: None,
        active_source: None,
        sources_streams: Vec::new(),
        sources_filter: String::new(),
        sources_gen: SOURCES_SEARCH_GEN_BASE,
        sources_loading: false,
        sources_status: String::new(),
        sources_scroll_row: -1,
        sources_scroll_tick: 0,
        sources_model,
        source_filters_model,
        live_catalog: crate::LiveCatalog::default(),
        live_loaded: false,
        live_loading: false,
        live_guide_loading: false,
        live_show_guide: false,
        live_editing: false,
        live_status: String::new(),
        live_status_error: false,
        live_filter: String::new(),
        live_query: String::new(),
        live_gen: 0,
        live_link_gen: 0,
        live_model,
        live_urls: Vec::new(),
        live_filters_model,
        live_guide_model,
        live_guide_urls: Vec::new(),
        live_ruler_model,
        live_guide_origin: 0,
        live_guide_rev: 0,
        live_minute: 0,
        live_visible_ids: Vec::new(),
        live_play: None,
        play: None,
        player_active: false,
        player_paused: false,
        player_buffering: false,
        player_loading: false,
        player_ended: false,
        player_pos: 0.0,
        player_dur: 0.0,
        player_buffered: 0.0,
        player_volume: 100.0,
        player_speed: 1.0,
        player_resize_mode: "fit".to_string(),
        player_audio: Vec::new(),
        player_subs: Vec::new(),
        audio_outputs: Vec::new(),
        audio_output_device: String::new(),
        audio_output_sig: u64::MAX,
        external_sub_selected: None,
        addon_subs: Vec::new(),
        addon_subs_loading: false,
        sub_lang_key: String::new(),
        active_play_headers: None,
        subs_gen: 0,
        player_menu: 0,
        sub_delay_ms: 0,
        audio_delay_ms: 0,
        skip_gen: 0,
        skip_segments: Vec::new(),
        skip_auto_done: Vec::new(),
        skip_text: String::new(),
        player_chapters: Vec::new(),
        next_auto_triggered: false,
        next_auto_pending: false,
        consecutive_auto_plays: 0,
        still_watching_left: None,
        still_watching_at: 0,
        pref_skip_intro: true,
        pref_auto_skip_intro: false,
        pref_auto_skip_recap: false,
        pref_auto_skip_outro: false,
        pref_auto_play_next: true,
        pref_next_threshold_secs: 0,
        pref_still_watching: false,
        pref_still_watching_threshold: 3,
        pref_remember_audio_delay: true,
        pref_hold_to_speed: true,
        pref_hold_speed_value: 2.0,
        pref_hide_mouse_secs: hide_mouse_secs_value(settings.hide_mouse_secs),
        pref_controls_transparency: controls_transparency_value(settings.controls_transparency),
        pref_bar_scale: bar_scale_value(settings.bar_scale),
        hold_speed_active: false,
        hold_prev_speed: None,
        search_focus_tick: 0,
        search_focus_pending: false,
        audio_sig: u64::MAX,
        subs_sig: u64::MAX,
        speed_sig: u64::MAX,
        resize_sig: u64::MAX,
        sync_gen: 0,
        sync_for: None,
        sync_loading: false,
        sync_error: false,
        sync_captured_ms: None,
        sync_applied_ms: None,
        sync_selected_cue: None,
        sync_cues: Vec::new(),
        sync_cues_model,
        sync_cues_reset_tick: 0,
        bar_visible: false,
        bar_hover_seen: false,
        inactive_bar: false,
        last_activity_seen: 0,
        last_cursor_pos: (0, 0),
        mouse_rest_since: 0,
        last_bar_geom: (0, 0, 0, 0),
        last_pos_secs: 0,
        last_dur_secs: 0,
        next_ep: None,
        next_prefetched: false,
        next_thumb_url: None,
        next_released: None,
        next_aired: true,
        current_binge_group: None,
        next_search_gen: NEXT_SEARCH_GEN_BASE,
        next_searching: false,
        next_search_deadline: 0,
        next_candidates: Vec::new(),
        next_picked: None,
        next_countdown: None,
        next_countdown_at: 0,
        next_dismissed: false,
        banner_visible: false,
        banner_enabled: true,
        last_banner_geom: (0, 0, 0, 0),
        main_hwnd: 0,
        last_main_size: (0, 0),
        last_video_rect: (0, 0, 0, 0),
        nav_hist: Vec::new(),
        nav_idx: 0,
        nav_silent: false,
        video_host_hwnd: 0,
        last_child_scan_ms: 0,
        streams_from_detail: false,
        streams_from_page: PAGE_HOME,
        addon_logos: Vec::new(),
        auto_marked: false,
        last_progress_sync: Instant::now(),
        gpu_adapters: Vec::new(),
        addons: Vec::new(),
        addons_busy: false,
        addons_status: String::new(),
        addons_sig: None,
        images: HashMap::new(),
        pending_images: VecDeque::new(),
        loading_images: 0,
        frame: 0,
        images_page: PAGE_LOGIN,
    }));

    ctl.borrow_mut().reload_search_history();

    {
        let c = ctl.clone();
        app.on_navigate(move |page| {
            guard(|| c.borrow_mut().enter_page(page));
        });
        let c = ctl.clone();
        app.on_sign_in(move || {
            guard(|| c.borrow_mut().do_sign_in(false));
        });
        let c = ctl.clone();
        app.on_sign_up(move || {
            guard(|| c.borrow_mut().do_sign_in(true));
        });
        let c = ctl.clone();
        app.on_guest(move || {
            guard(|| c.borrow_mut().do_guest());
        });
        let c = ctl.clone();
        app.on_save_server(move || {
            guard(|| c.borrow_mut().login_save_server());
        });
        let c = ctl.clone();
        app.on_reset_server(move || {
            guard(|| c.borrow_mut().login_reset_server());
        });
        let c = ctl.clone();
        app.on_lang_toggle(move || {
            guard(|| c.borrow_mut().on_login_lang_toggle());
        });
        let c = ctl.clone();
        app.on_sign_out(move || {
            guard(|| c.borrow_mut().do_sign_out());
        });
        let c = ctl.clone();
        app.on_profile_picked(move |index| {
            guard(|| c.borrow_mut().pick_profile(index));
        });
        let c = ctl.clone();
        app.on_profiles_refresh(move || {
            guard(|| c.borrow_mut().refresh_profiles_now());
        });
        let c = ctl.clone();
        app.on_home_refresh(move || {
            guard(|| c.borrow_mut().load_home(true));
        });
        let c = ctl.clone();
        app.on_home_cols_changed(move |cols| {
            guard(|| c.borrow_mut().on_home_cols_changed(cols));
        });
        let c = ctl.clone();
        app.on_continue_refresh(move || {
            guard(|| c.borrow_mut().refresh_cw());
        });
        let c = ctl.clone();
        app.on_calendar_refresh(move || {
            guard(|| c.borrow_mut().refresh_calendar(true));
        });
        let c = ctl.clone();
        app.on_calendar_prev_month(move || {
            guard(|| c.borrow_mut().calendar_step_month(-1));
        });
        let c = ctl.clone();
        app.on_calendar_next_month(move || {
            guard(|| c.borrow_mut().calendar_step_month(1));
        });
        let c = ctl.clone();
        app.on_calendar_today(move || {
            guard(|| c.borrow_mut().calendar_go_today());
        });
        let c = ctl.clone();
        app.on_calendar_day_picked(move |day| {
            guard(|| c.borrow_mut().calendar_pick_day(day));
        });
        let c = ctl.clone();
        app.on_calendar_next_airing(move || {
            guard(|| c.borrow_mut().calendar_next_airing());
        });
        let c = ctl.clone();
        app.on_calendar_open(move |id| {
            guard(|| c.borrow_mut().calendar_open(&id));
        });
        let c = ctl.clone();
        app.on_update_install(move || {
            guard(|| c.borrow_mut().install_update());
        });
        let c = ctl.clone();
        app.on_update_check(move || {
            guard(|| c.borrow_mut().spawn_update_check());
        });
        let c = ctl.clone();
        app.on_update_dismiss(move || {
            guard(|| c.borrow_mut().dismiss_update());
        });
        let c = ctl.clone();
        app.on_library_refresh(move || {
            guard(|| c.borrow_mut().load_library());
        });
        let c = ctl.clone();
        app.on_library_query_changed(move |q| {
            guard(|| c.borrow_mut().on_library_query_changed(&q));
        });
        let c = ctl.clone();
        app.on_library_sort_picked(move |key| {
            guard(|| c.borrow_mut().pick_library_sort(&key));
        });
        let c = ctl.clone();
        app.on_open_addons(move || {
            guard(|| c.borrow_mut().enter_page(PAGE_ADDONS));
        });
        let c = ctl.clone();
        app.on_card_picked(move |key| {
            guard(|| c.borrow_mut().on_card_picked(&key));
        });
        let c = ctl.clone();
        app.on_continue_title_picked(move |key| {
            guard(|| c.borrow_mut().on_continue_title_picked(&key));
        });
        let c = ctl.clone();
        app.on_search_submit(move || {
            guard(|| c.borrow_mut().submit_search());
        });
        let c = ctl.clone();
        app.on_search_history_picked(move |q| {
            guard(|| c.borrow_mut().on_search_history_picked(&q));
        });
        let c = ctl.clone();
        app.on_search_history_clear(move || {
            guard(|| c.borrow_mut().on_search_history_clear());
        });
        let c = ctl.clone();
        app.on_search_history_removed(move |q| {
            guard(|| c.borrow_mut().on_search_history_removed(&q));
        });
        let c = ctl.clone();
        app.on_search_query_changed(move |q| {
            guard(|| c.borrow_mut().on_search_query_changed(&q));
        });
        let c = ctl.clone();
        app.on_detail_back(move || {
            guard(|| c.borrow_mut().detail_back());
        });
        let c = ctl.clone();
        app.on_detail_play(move || {
            guard(|| c.borrow_mut().detail_play());
        });
        let c = ctl.clone();
        app.on_detail_toggle_library(move || {
            guard(|| c.borrow_mut().toggle_detail_library());
        });
        let c = ctl.clone();
        app.on_detail_toggle_watched(move || {
            guard(|| c.borrow_mut().toggle_detail_watched());
        });
        let c = ctl.clone();
        app.on_detail_season_picked(move |index| {
            guard(|| c.borrow_mut().pick_season(index));
        });
        let c = ctl.clone();
        app.on_detail_tab_picked(move |index| {
            guard(|| c.borrow_mut().pick_detail_tab(index));
        });
        let c = ctl.clone();
        app.on_detail_episode_picked(move |key| {
            guard(|| c.borrow_mut().pick_episode(&key));
        });
        let c = ctl.clone();
        app.on_detail_episode_watched(move |key| {
            guard(|| c.borrow_mut().toggle_detail_episode_watched(&key));
        });
        let c = ctl.clone();
        app.on_card_context_action(move |key, action| {
            guard(|| c.borrow_mut().card_context_action(&key, &action));
        });
        let c = ctl.clone();
        app.on_episode_context_action(move |key, action| {
            guard(|| c.borrow_mut().episode_context_action(&key, &action));
        });
        let c = ctl.clone();
        app.on_detail_trailer_picked(move |key| {
            guard(|| c.borrow_mut().on_detail_trailer(&key));
        });
        let c = ctl.clone();
        app.on_detail_card_picked(move |key| {
            guard(|| c.borrow_mut().on_card_picked(&key));
        });
        let c = ctl.clone();
        app.on_streams_back(move || {
            guard(|| c.borrow_mut().streams_back());
        });
        let c = ctl.clone();
        app.on_streams_title_picked(move || {
            guard(|| c.borrow_mut().streams_open_detail());
        });
        let c = ctl.clone();
        app.on_stream_picked(move |index| {
            guard(|| c.borrow_mut().pick_stream(index));
        });
        let c = ctl.clone();
        app.on_stream_quality_picked(move |key| {
            guard(|| c.borrow_mut().pick_stream_quality(&key));
        });
        let c = ctl.clone();
        app.on_lang_picked(move |code| {
            guard(|| c.borrow_mut().pick_lang(&code));
        });
        let c = ctl.clone();
        app.on_description_lang_picked(move |code| {
            guard(|| c.borrow_mut().pick_description_lang(&code));
        });
        let c = ctl.clone();
        app.on_gpu_picked(move |index| {
            guard(|| c.borrow_mut().pick_gpu(index));
        });
        let c = ctl.clone();
        app.on_buffer_mb_picked(move |mb| {
            guard(|| c.borrow_mut().pick_buffer_mb(mb));
        });
        let c = ctl.clone();
        app.on_readahead_picked(move |secs| {
            guard(|| c.borrow_mut().pick_readahead(secs));
        });
        let c = ctl.clone();
        app.on_live_buffer_picked(move |secs| {
            guard(|| c.borrow_mut().pick_live_buffer(secs));
        });
        let c = ctl.clone();
        app.on_tray_enabled_toggle(move || {
            guard(|| c.borrow_mut().toggle_tray_enabled());
        });
        let c = ctl.clone();
        app.on_close_to_tray_toggle(move || {
            guard(|| c.borrow_mut().toggle_close_to_tray());
        });
        let c = ctl.clone();
        app.on_calendar_include_watching_toggle(move || {
            guard(|| c.borrow_mut().toggle_calendar_include_watching());
        });
        let c = ctl.clone();
        app.on_calendar_include_library_toggle(move || {
            guard(|| c.borrow_mut().toggle_calendar_include_library());
        });
        let c = ctl.clone();
        app.on_show_specials_toggle(move || {
            guard(|| c.borrow_mut().toggle_show_specials());
        });
        let c = ctl.clone();
        app.on_settings_save_services(move |tmdb_key, mdblist_key| {
            guard(|| c.borrow_mut().save_services(&tmdb_key, &mdblist_key));
        });
        let c = ctl.clone();
        app.on_settings_save_playback(move |path| {
            guard(|| c.borrow_mut().save_mpv_path(&path));
        });
        let c = ctl.clone();
        app.on_settings_pref_picked(move |kind, code| {
            guard(|| c.borrow_mut().pick_pref_lang(&kind, &code));
        });
        let c = ctl.clone();
        app.on_settings_pref_search(move |query, selected, all| {
            guard(|| c.borrow_mut().search_pref_langs(&query, &selected, all));
        });
        let c = ctl.clone();
        app.on_subtitle_size_picked(move |size| {
            guard(|| c.borrow_mut().pick_subtitle_size(&size));
        });
        let c = ctl.clone();
        app.on_subtitle_bold_toggle(move || {
            guard(|| c.borrow_mut().toggle_subtitle_bold());
        });
        let c = ctl.clone();
        app.on_subtitle_outline_toggle(move || {
            guard(|| c.borrow_mut().toggle_subtitle_outline());
        });
        let c = ctl.clone();
        app.on_subtitle_shadow_toggle(move || {
            guard(|| c.borrow_mut().toggle_subtitle_shadow());
        });
        let c = ctl.clone();
        app.on_auto_subtitle_toggle(move || {
            guard(|| c.borrow_mut().toggle_auto_subtitle());
        });
        let c = ctl.clone();
        app.on_subtitle_sdh_toggle(move || {
            guard(|| c.borrow_mut().toggle_subtitle_strip_sdh());
        });
        let c = ctl.clone();
        app.on_next_episode_toggle(move || {
            guard(|| c.borrow_mut().toggle_next_episode());
        });
        let c = ctl.clone();
        app.on_auto_play_next_toggle(move || {
            guard(|| c.borrow_mut().toggle_auto_play_next());
        });
        let c = ctl.clone();
        app.on_episode_threshold_picked(move |key| {
            guard(|| c.borrow_mut().pick_next_episode_threshold(key.as_str()));
        });
        let c = ctl.clone();
        app.on_still_watching_toggle(move || {
            guard(|| c.borrow_mut().toggle_still_watching());
        });
        let c = ctl.clone();
        app.on_still_watching_threshold_picked(move |key| {
            guard(|| c.borrow_mut().pick_still_watching_threshold(key.as_str()));
        });
        let c = ctl.clone();
        app.on_skip_playback_toggle(move |which| {
            guard(|| c.borrow_mut().toggle_skip_playback(which.as_str()));
        });
        let c = ctl.clone();
        app.on_remember_audio_delay_toggle(move || {
            guard(|| c.borrow_mut().toggle_remember_audio_delay());
        });
        let c = ctl.clone();
        app.on_external_player_toggle(move || {
            guard(|| c.borrow_mut().toggle_external_player());
        });
        let c = ctl.clone();
        app.on_night_mode_picked(move |mode| {
            guard(|| c.borrow_mut().pick_night_mode(&mode));
        });
        let c = ctl.clone();
        app.on_subtitle_bg_toggle(move || {
            guard(|| c.borrow_mut().toggle_subtitle_bg());
        });
        let c = ctl.clone();
        app.on_subtitle_color_picked(move |key| {
            guard(|| c.borrow_mut().pick_subtitle_color(key.as_str()));
        });
        let c = ctl.clone();
        app.on_subtitle_outline_color_picked(move |key| {
            guard(|| c.borrow_mut().pick_subtitle_outline_color(key.as_str()));
        });
        let c = ctl.clone();
        app.on_subtitle_pos_picked(move |key| {
            guard(|| c.borrow_mut().pick_subtitle_pos(key.as_str()));
        });
        let c = ctl.clone();
        app.on_subtitle_font_picked(move |key| {
            guard(|| c.borrow_mut().pick_subtitle_font(key.as_str()));
        });
        let c = ctl.clone();
        app.on_video_hwdec_picked(move |key| {
            guard(|| c.borrow_mut().pick_video_hwdec(key.as_str()));
        });
        let c = ctl.clone();
        app.on_video_output_picked(move |key| {
            guard(|| c.borrow_mut().pick_video_output(key.as_str()));
        });
        let c = ctl.clone();
        app.on_video_downmix_toggle(move || {
            guard(|| c.borrow_mut().toggle_video_downmix());
        });
        let c = ctl.clone();
        app.on_video_hdr_toggle(move || {
            guard(|| c.borrow_mut().toggle_video_hdr());
        });
        let c = ctl.clone();
        app.on_hold_to_speed_toggle(move || {
            guard(|| c.borrow_mut().toggle_hold_to_speed());
        });
        let c = ctl.clone();
        app.on_hide_mouse_secs_picked(move |key| {
            guard(|| c.borrow_mut().pick_hide_mouse_secs(key.as_str()));
        });
        let c = ctl.clone();
        app.on_controls_transparency_picked(move |key| {
            guard(|| c.borrow_mut().pick_controls_transparency(key.as_str()));
        });
        let c = ctl.clone();
        app.on_bar_scale_picked(move |key| {
            guard(|| c.borrow_mut().pick_bar_scale(key.as_str()));
        });
        let c = ctl.clone();
        app.on_ui_theme_picked(move |key| {
            guard(|| c.borrow_mut().pick_ui_theme(key.as_str()));
        });
        let c = ctl.clone();
        app.on_amoled_black_toggle(move || {
            guard(|| c.borrow_mut().toggle_amoled_black());
        });
        let c = ctl.clone();
        app.on_home_layout_move(move |key, delta| {
            guard(|| c.borrow_mut().home_layout_move(&key, delta));
        });
        let c = ctl.clone();
        app.on_home_layout_toggle(move |key| {
            guard(|| c.borrow_mut().home_layout_toggle(&key));
        });
        let c = ctl.clone();
        app.on_home_layout_reset(move || {
            guard(|| c.borrow_mut().home_layout_reset());
        });
        let c = ctl.clone();
        app.on_settings_save_server(move |url| {
            guard(|| c.borrow_mut().save_server(&url));
        });
        let c = ctl.clone();
        app.on_settings_reset_server(move || {
            guard(|| c.borrow_mut().reset_server());
        });
        let c = ctl.clone();
        app.on_floppy_connect(move |url, token| {
            guard(|| c.borrow_mut().floppy_connect(&url, &token));
        });
        let c = ctl.clone();
        app.on_floppy_sync(move || {
            guard(|| c.borrow_mut().floppy_sync_now(true));
        });
        let c = ctl.clone();
        app.on_floppy_disconnect(move || {
            guard(|| c.borrow_mut().floppy_disconnect());
        });
        let c = ctl.clone();
        app.on_trakt_connect(move |client_id, client_secret, redirect_uri| {
            guard(|| {
                c.borrow_mut()
                    .trakt_begin_auth(&client_id, &client_secret, &redirect_uri)
            });
        });
        let c = ctl.clone();
        app.on_simkl_connect(move |client_id| {
            guard(|| c.borrow_mut().simkl_begin_pin(&client_id));
        });
        let c = ctl.clone();
        app.on_tracking_sync(move || {
            guard(|| c.borrow_mut().tracking_sync_now(true));
        });
        let c = ctl.clone();
        app.on_tracking_cancel(move || {
            guard(|| c.borrow_mut().tracking_cancel());
        });
        let c = ctl.clone();
        app.on_tracking_open_url(move || {
            guard(|| c.borrow_mut().tracking_open_url());
        });
        let c = ctl.clone();
        app.on_tracking_toggle(move |provider, toggle| {
            guard(|| c.borrow_mut().tracking_toggle(&provider, &toggle));
        });
        let c = ctl.clone();
        app.on_trakt_disconnect(move || {
            guard(|| c.borrow_mut().trakt_disconnect());
        });
        let c = ctl.clone();
        app.on_simkl_disconnect(move || {
            guard(|| c.borrow_mut().simkl_disconnect());
        });
        let c = ctl.clone();
        app.on_addons_back(move || {
            guard(|| c.borrow_mut().nav_back_or(PAGE_SETTINGS));
        });
        let c = ctl.clone();
        app.on_addon_add(move |url| {
            guard(|| c.borrow_mut().addon_add(&url));
        });
        let c = ctl.clone();
        app.on_addon_toggle(move |url| {
            guard(|| c.borrow_mut().addon_toggle(&url));
        });
        let c = ctl.clone();
        app.on_addon_remove(move |url| {
            guard(|| c.borrow_mut().addon_remove(&url));
        });
        let c = ctl.clone();
        app.on_addon_move(move |url, delta| {
            guard(|| c.borrow_mut().addon_move(&url, delta));
        });
        let c = ctl.clone();
        app.on_addon_refresh(move |url| {
            guard(|| c.borrow_mut().addon_refresh(&url));
        });
        let c = ctl.clone();
        app.on_live_provider_picked(move |provider| {
            guard(|| c.borrow_mut().on_live_provider_picked(&provider));
        });
        let c = ctl.clone();
        app.on_live_load_m3u(move || {
            guard(|| c.borrow_mut().on_live_load_m3u());
        });
        let c = ctl.clone();
        app.on_live_pick_file(move || {
            guard(|| c.borrow_mut().on_live_pick_file());
        });
        let c = ctl.clone();
        app.on_live_load_xtream(move || {
            guard(|| c.borrow_mut().on_live_load_xtream());
        });
        let c = ctl.clone();
        app.on_live_load_stalker(move || {
            guard(|| c.borrow_mut().on_live_load_stalker());
        });
        let c = ctl.clone();
        app.on_live_edit_source(move || {
            guard(|| c.borrow_mut().on_live_edit_source());
        });
        let c = ctl.clone();
        app.on_live_cancel_edit(move || {
            guard(|| c.borrow_mut().on_live_cancel_edit());
        });
        let c = ctl.clone();
        app.on_live_disconnect(move || {
            guard(|| c.borrow_mut().on_live_disconnect());
        });
        let c = ctl.clone();
        app.on_live_refresh(move || {
            guard(|| c.borrow_mut().on_live_refresh());
        });
        let c = ctl.clone();
        app.on_live_search_changed(move |text| {
            guard(|| c.borrow_mut().on_live_search_changed(&text));
        });
        let c = ctl.clone();
        app.on_live_filter_picked(move |key| {
            guard(|| c.borrow_mut().on_live_filter_picked(&key));
        });
        let c = ctl.clone();
        app.on_live_favorite_toggle(move |id| {
            guard(|| c.borrow_mut().on_live_favorite_toggle(&id));
        });
        let c = ctl.clone();
        app.on_live_channel_played(move |id| {
            guard(|| c.borrow_mut().play_live_channel(&id));
        });
        let c = ctl.clone();
        app.on_live_guide_toggle(move || {
            guard(|| c.borrow_mut().on_live_guide_toggle());
        });
        let c = ctl.clone();
        app.on_escape_pressed(move || {
            guard(|| c.borrow_mut().on_escape());
        });
    }

    let timer = Rc::new(Timer::default());
    UI_TIMER.with(|slot| {
        *slot.borrow_mut() = Some(timer.clone());
    });
    {
        let c = ctl.clone();
        let timer_weak = Rc::downgrade(&timer);
        timer.start(
            TimerMode::Repeated,
            Duration::from_millis(TICK_FAST_MS),
            move || {
                let mut fast = false;
                if let Ok(mut ctl) = c.try_borrow_mut() {
                    guard(|| ctl.tick());
                    fast = ctl.wants_fast_tick();
                }
                let wanted = Duration::from_millis(if fast { TICK_FAST_MS } else { TICK_IDLE_MS });
                if let Some(t) = timer_weak.upgrade()
                    && t.interval() != wanted
                {
                    t.set_interval(wanted);
                }
            },
        );
    }

    app.show().expect("Failed to show main window");
    let hwnd = win::hwnd_from_window(app.window());
    if hwnd != 0 {
        MAIN_HWND.store(hwnd, std::sync::atomic::Ordering::SeqCst);
        let tx = ctl.borrow().tx.clone();
        win::install_shell_hook(hwnd, tx);
        ctl.borrow_mut().main_hwnd = hwnd;
        let tray_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        ctl.borrow_mut()
            .apply_tray_settings(tray_settings.tray_enabled, tray_settings.close_to_tray);
    }
    ctl.borrow_mut().spawn_auth_status();
    ctl.borrow_mut().spawn_update_check();

    slint::run_event_loop().expect("Slint event loop failed");
    UI_TIMER.with(|slot| {
        slot.borrow_mut().take();
    });
    win::set_cursor_hidden(false);
    win::tray_remove(hwnd);
}

#[cfg(test)]
mod calendar_tests {
    use super::*;

    fn entry(content_id: &str, day: i64, season: i32, episode: i32) -> CalendarEntry {
        CalendarEntry {
            content_id: content_id.into(),
            detail_id: format!("{content_id}-detail"),
            series: format!("Show {content_id}"),
            poster: None,
            season,
            episode,
            episode_title: format!("Ep {episode}"),
            released_ms: day * CALENDAR_DAY_MS,
            day,
        }
    }

    #[test]
    fn civil_dates_roundtrip_and_weekdays() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        let d = days_from_civil(2026, 12, 23);
        assert_eq!(civil_from_days(d), (2026, 12, 23));
        assert_eq!(weekday_index(d), 2); // Wednesday, Monday = 0
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(
            calendar_month_from_index(calendar_month_index(2026, 12)),
            (2026, 12)
        );
        assert_eq!(format_month(false, 2026, 12), "December 2026");
        assert_eq!(format_month(true, 2026, 12), "December 2026");
        assert_eq!(format_full_date(false, d, d), "Onsdag 23. december");
        assert_eq!(format_full_date(true, d, d), "Wednesday, December 23");
        assert_eq!(format_day_sentence(false, d, d), "onsdag 23. december");
        assert_eq!(
            calendar_day_title(false, d, d),
            "I dag · onsdag 23. december"
        );
        assert_eq!(
            calendar_day_title(true, d, d),
            "Today · Wednesday, December 23"
        );
        assert_eq!(
            calendar_day_title(false, d + 1, d),
            "I morgen · torsdag 24. december"
        );
        assert_eq!(
            calendar_day_title(true, d + 1, d),
            "Tomorrow · Thursday, December 24"
        );
    }

    #[test]
    fn month_grid_starts_monday_and_marks_days() {
        let today = days_from_civil(2026, 12, 23);
        let selected = today + 2;
        let entries = vec![
            entry("a", today, 1, 2),
            entry("a", today + 2, 1, 3),
            entry("b", today + 2, 2, 1),
        ];
        let cells = build_calendar_cells(2026, 12, today, selected, &entries);
        assert_eq!(cells.len(), 42);
        // December 2026 starts on a Tuesday: first cell is Monday 30 November.
        assert_eq!(cells[0].day.as_str(), "30");
        assert!(!cells[0].in_month);
        assert_eq!(cells[1].day.as_str(), "1");
        assert!(cells[1].in_month);
        let today_cell = cells
            .iter()
            .find(|c| c.epoch_day == today as i32)
            .unwrap();
        assert!(today_cell.today && today_cell.in_month && !today_cell.selected);
        assert!(today_cell.has_episodes);
        assert_eq!(today_cell.count_text.as_str(), "1");
        let sel = cells
            .iter()
            .find(|c| c.epoch_day == selected as i32)
            .unwrap();
        assert!(sel.selected && sel.has_episodes);
        assert_eq!(sel.count_text.as_str(), "2");
        let jan = days_from_civil(2027, 1, 1) as i32;
        assert!(cells.iter().any(|c| c.epoch_day == jan && !c.in_month));
        assert_eq!(next_calendar_day(&entries, today), Some(today + 2));
        assert_eq!(next_calendar_day(&entries, today + 2), None);
    }

    #[test]
    fn entries_filter_window_and_dedupe() {
        let today = days_from_civil(2026, 12, 23);
        let mk = |season: i32, episode: i32, released_ms: i64| crate::CalendarEpisodeInfo {
            season,
            episode,
            title: "T".into(),
            released_ms,
        };
        let now_ms = today * CALENDAR_DAY_MS + 12 * 3600 * 1000;
        let series = vec![crate::CalendarSeriesSchedule {
            content_id: "tt1".into(),
            detail_id: "tt1".into(),
            name: "Show".into(),
            poster: None,
            background: None,
            episodes: vec![
                mk(1, 1, now_ms - 30 * CALENDAR_DAY_MS),
                mk(1, 2, now_ms - 2 * CALENDAR_DAY_MS),
                mk(1, 3, now_ms + 5 * CALENDAR_DAY_MS),
                mk(1, 3, now_ms + 5 * CALENDAR_DAY_MS),
                mk(1, 4, now_ms + 200 * CALENDAR_DAY_MS),
            ],
        }];
        let entries = build_calendar_entries(&series, today);
        let codes: Vec<(i32, i32)> = entries.iter().map(|e| (e.season, e.episode)).collect();
        assert!(codes.contains(&(1, 2)));
        assert!(codes.contains(&(1, 3)));
        assert_eq!(codes.iter().filter(|c| **c == (1, 3)).count(), 1);
        assert!(!codes.contains(&(1, 1)));
        assert!(!codes.contains(&(1, 4)));
    }

    #[test]
    fn calendar_targets_respect_sources_and_merge() {
        let w = |id: &str| crate::CalendarTarget {
            content_id: id.into(),
            title: String::new(),
            poster: None,
        };
        let watching = vec![(500, w("tt1")), (200, w("tt2"))];
        let library = vec![
            serde_json::json!({"content_id": "tt1", "content_type": "series", "name": "Show One", "poster": "p1", "added_at": 100}),
            serde_json::json!({"content_id": "tt3", "content_type": "series", "name": "Show Three", "added_at": 400}),
            serde_json::json!({"content_id": "tt4", "content_type": "movie", "name": "Film", "added_at": 900}),
            serde_json::json!({"id": "tt5", "type": "tv", "title": "Show Five", "poster_url": "p5"}),
        ];
        // In-progress only (the old default).
        let ids = |list: Vec<crate::CalendarTarget>| -> Vec<String> {
            list.into_iter().map(|t| t.content_id).collect()
        };
        assert_eq!(ids(build_calendar_targets(watching.clone(), &library, true, false)), vec!["tt1", "tt2"]);
        // Library only: series only, movies skipped, ordered by added_at.
        assert_eq!(ids(build_calendar_targets(watching.clone(), &library, false, true)), vec!["tt3", "tt1", "tt5"]);
        // Both: tt1 is merged once, and the library fills in title/poster.
        let both = build_calendar_targets(watching.clone(), &library, true, true);
        assert_eq!(ids(both.clone()), vec!["tt1", "tt3", "tt2", "tt5"]);
        let one = both.iter().find(|t| t.content_id == "tt1").unwrap();
        assert_eq!(one.title, "Show One");
        assert_eq!(one.poster.as_deref(), Some("p1"));
        // Both sources off: nothing.
        assert!(build_calendar_targets(watching.clone(), &library, false, false).is_empty());
        // The list stays capped at CALENDAR_MAX_SERIES.
        let many: Vec<(i64, crate::CalendarTarget)> = (0..70)
            .map(|i| (i as i64, w(&format!("tt{i}"))))
            .collect();
        assert_eq!(
            build_calendar_targets(many, &[], true, false).len(),
            crate::CALENDAR_MAX_SERIES
        );
    }
}

#[cfg(test)]
mod cw_badge_tests {
    use super::{
        CW_BADGE_DARK, CW_BADGE_NEW_EPISODE, CW_BADGE_NEW_SEASON, CW_RELEASE_ALERT_WINDOW_MS,
        CwCardDto, cw_airs_label, cw_badge, cw_detail_target, cw_time_left_label, days_from_civil,
        format_short_date, utc_day_of,
    };

    fn card(kind: &str, progress_percent: u8) -> CwCardDto {
        CwCardDto {
            content_id: "tt1".to_string(),
            content_type: "series".to_string(),
            video_id: "tt1:1:2".to_string(),
            season: Some(1),
            episode: Some(2),
            title: "Show".to_string(),
            episode_title: Some("Two".to_string()),
            artwork: None,
            poster: None,
            background: None,
            progress_percent,
            remaining_minutes: None,
            position_ms: 0,
            last_watched: 0,
            detail_id: "tt1".to_string(),
            kind: kind.to_string(),
            released_ms: None,
            seed_at: 0,
            seed_season: Some(1),
        }
    }

    #[test]
    fn continue_card_title_opens_the_series_or_movie_page() {
        let mut c = card("progress", 40);
        assert_eq!(cw_detail_target(&c), ("series", "tt1"));
        // A `tv` or upper-case content type maps to the addon's series type.
        c.content_type = "tv".to_string();
        assert_eq!(cw_detail_target(&c), ("series", "tt1"));
        c.content_type = "TV".to_string();
        assert_eq!(cw_detail_target(&c), ("series", "tt1"));
        // The resolved meta id wins over a `tmdb:` content id; surrounding
        // whitespace is dropped.
        c.content_id = "tmdb:12345".to_string();
        c.detail_id = " tt14176470 ".to_string();
        assert_eq!(cw_detail_target(&c), ("series", "tt14176470"));
        // A card without a resolved id falls back to its content id.
        c.detail_id = "  ".to_string();
        assert_eq!(cw_detail_target(&c), ("series", "tmdb:12345"));
        // Movies stay movies.
        c.content_type = "movie".to_string();
        c.content_id = "tt2".to_string();
        c.detail_id = String::new();
        assert_eq!(cw_detail_target(&c), ("movie", "tt2"));
    }

    #[test]
    fn progress_badges_show_time_left_in_danish_and_english() {
        assert_eq!(cw_time_left_label(37, false), "37 min tilbage");
        assert_eq!(cw_time_left_label(37, true), "37m left");
        assert_eq!(cw_time_left_label(99, false), "1 t 39 min tilbage");
        assert_eq!(cw_time_left_label(99, true), "1h 39m left");
        // Whole hours keep the minutes like the official strings.
        assert_eq!(cw_time_left_label(60, false), "1 t 0 min tilbage");
        assert_eq!(cw_time_left_label(60, true), "1h 0m left");
        assert_eq!(cw_time_left_label(0, false), "1 min tilbage");
        let mut c = card("progress", 42);
        c.remaining_minutes = Some(37);
        let today = days_from_civil(2026, 12, 24);
        assert_eq!(
            cw_badge(&c, false, 0, today, None),
            ("37 min tilbage".to_string(), CW_BADGE_DARK)
        );
        assert_eq!(
            cw_badge(&c, true, 0, today, None),
            ("37m left".to_string(), CW_BADGE_DARK)
        );
        // Unknown duration shows no badge (never a percentage).
        c.remaining_minutes = None;
        assert_eq!(cw_badge(&c, false, 0, today, None), (String::new(), CW_BADGE_DARK));
        assert_eq!(cw_badge(&c, true, 0, today, None), (String::new(), CW_BADGE_DARK));
        c.remaining_minutes = Some(0);
        assert_eq!(cw_badge(&c, false, 0, today, None), (String::new(), CW_BADGE_DARK));
    }

    #[test]
    fn next_up_badges_handle_release_alert_air_date_and_fallback() {
        let today = days_from_civil(2026, 12, 24);
        let now = today * 86_400_000 + 12 * 3_600_000;
        let mut c = card("next", 0);
        // Default: "Næste"/"Next Up".
        assert_eq!(
            cw_badge(&c, false, now, today, None),
            ("Næste".to_string(), CW_BADGE_DARK)
        );
        assert_eq!(
            cw_badge(&c, true, now, today, None),
            ("Next Up".to_string(), CW_BADGE_DARK)
        );
        // Release alert: blue "Nyt afsnit" / "New Episode" when the episode
        // aired after the seed was finished and less than 60 days ago.
        c.seed_at = now - 5 * 86_400_000;
        c.released_ms = Some(now - 86_400_000);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(today - 1)),
            ("Nyt afsnit".to_string(), CW_BADGE_NEW_EPISODE)
        );
        assert_eq!(
            cw_badge(&c, true, now, today, Some(today - 1)),
            ("New Episode".to_string(), CW_BADGE_NEW_EPISODE)
        );
        // A new-season next episode gets amber "Ny sæson" / "New Season".
        c.season = Some(2);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(today - 1)),
            ("Ny sæson".to_string(), CW_BADGE_NEW_SEASON)
        );
        assert_eq!(
            cw_badge(&c, true, now, today, Some(today - 1)),
            ("New Season".to_string(), CW_BADGE_NEW_SEASON)
        );
        c.season = Some(1);
        // Exactly 60 days after release the alert is gone (official window);
        // one millisecond inside it is still an alert. The seed was finished
        // before the release, as the release must follow the seed.
        c.seed_at = now - 70 * 86_400_000;
        c.released_ms = Some(now - CW_RELEASE_ALERT_WINDOW_MS);
        assert_eq!(
            cw_badge(&c, true, now, today, None),
            ("Next Up".to_string(), CW_BADGE_DARK)
        );
        c.released_ms = Some(now - CW_RELEASE_ALERT_WINDOW_MS + 1);
        assert_eq!(
            cw_badge(&c, true, now, today, None),
            ("New Episode".to_string(), CW_BADGE_NEW_EPISODE)
        );
        // Released before the seed was finished: no alert.
        c.seed_at = now - 86_400_000 + 1;
        c.released_ms = Some(now - 86_400_000);
        assert_eq!(
            cw_badge(&c, false, now, today, None),
            ("Næste".to_string(), CW_BADGE_DARK)
        );
        // The badge is computed from the air time at display time: the same
        // card switches from "Airs today" to "Nyt afsnit" when it airs.
        c.seed_at = now - 86_400_000;
        let airs_later = now + 3_600_000;
        c.released_ms = Some(airs_later);
        assert_eq!(
            cw_badge(&c, true, airs_later - 1, today, Some(today)).0,
            "Airs today"
        );
        assert_eq!(
            cw_badge(&c, true, airs_later, today, Some(today)),
            ("New Episode".to_string(), CW_BADGE_NEW_EPISODE)
        );
        // Upcoming air date: "Sendes 21. jan. 2027" / "Airs 21 Jan 2027".
        let release = days_from_civil(2027, 1, 21);
        c.released_ms = Some(release * 86_400_000);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(release)),
            ("Sendes 21. jan. 2027".to_string(), CW_BADGE_DARK)
        );
        assert_eq!(
            cw_badge(&c, true, now, today, Some(release)),
            ("Airs 21 Jan 2027".to_string(), CW_BADGE_DARK)
        );
        // Same-year dates more than a week away leave out the year.
        let mid_year = days_from_civil(2026, 6, 1);
        let mid_now = mid_year * 86_400_000 + 12 * 3_600_000;
        let same_year = days_from_civil(2026, 12, 31);
        c.released_ms = Some(same_year * 86_400_000);
        assert_eq!(
            cw_badge(&c, true, mid_now, mid_year, Some(same_year)).0,
            "Airs 31 Dec"
        );
        assert_eq!(
            cw_badge(&c, false, mid_now, mid_year, Some(same_year)).0,
            "Sendes 31. dec."
        );
        c.released_ms = Some(now + 3_600_000);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(today)).0,
            "Sendes i dag"
        );
        c.released_ms = Some((today + 1) * 86_400_000);
        assert_eq!(
            cw_badge(&c, true, now, today, Some(today + 1)).0,
            "Airs tomorrow"
        );
        c.released_ms = Some((today + 3) * 86_400_000);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(today + 3)).0,
            "Sendes om 3 dage"
        );
        assert_eq!(
            cw_badge(&c, true, now, today, Some(today + 3)).0,
            "Airs in 3 days"
        );
        // An aired date without a release alert falls back to "Næste".
        c.seed_at = now - 12 * 3_600_000;
        c.released_ms = Some(now - 86_400_000);
        assert_eq!(
            cw_badge(&c, false, now, today, Some(today - 1)),
            ("Næste".to_string(), CW_BADGE_DARK)
        );
        // Date-only air dates stay on their UTC calendar day in every zone.
        assert_eq!(utc_day_of(release * 86_400_000), release);
        // Direct helpers.
        assert_eq!(cw_airs_label(false, today - 1, today), None);
        assert_eq!(format_short_date(false, release, today), "21. jan. 2027");
    }

    #[test]
    fn done_badge_stays_watched() {
        let today = days_from_civil(2026, 12, 24);
        let c = card("done", 0);
        assert_eq!(
            cw_badge(&c, false, 0, today, None),
            ("Set".to_string(), CW_BADGE_DARK)
        );
        assert_eq!(
            cw_badge(&c, true, 0, today, None),
            ("Watched".to_string(), CW_BADGE_DARK)
        );
    }
}

#[cfg(test)]
mod home_grid_tests {
    use super::{home_cols_for_window, home_section_show_count, home_show_counts_change};

    #[test]
    fn show_count_completes_the_last_row_with_extra_titles() {
        // 20 base titles in 11 columns: 9 left over, so show 22 (two full rows).
        assert_eq!(home_section_show_count(50, 11), 22);
        assert_eq!(home_section_show_count(50, 12), 24);
        assert_eq!(home_section_show_count(50, 10), 20);
        assert_eq!(home_section_show_count(50, 9), 27);
        assert_eq!(home_section_show_count(50, 3), 21);
        assert_eq!(home_section_show_count(50, 2), 20);
        assert_eq!(home_section_show_count(50, 1), 20);
        assert_eq!(home_section_show_count(50, 18), 36);
        // Catalogs with fewer than 20 titles show all of them.
        assert_eq!(home_section_show_count(17, 11), 17);
        assert_eq!(home_section_show_count(7, 5), 7);
        // Not enough extra titles to complete the row: show all available.
        assert_eq!(home_section_show_count(21, 11), 21);
        assert_eq!(home_section_show_count(0, 11), 0);
    }

    #[test]
    fn window_width_estimate_matches_home_view_columns() {
        // 2560 logical px (3840 at 150 %): 68 rail, 64 padding, 16 gap.
        assert_eq!(home_cols_for_window(2560.0), 12);
        // 1280 px is the default window: 6 posters of 176 px fill the row.
        assert_eq!(home_cols_for_window(1280.0), 6);
        assert_eq!(home_cols_for_window(960.0), 4);
        // Never zero columns, even before the window has a size.
        assert_eq!(home_cols_for_window(0.0), 1);
        // card-w breakpoints: 900 px view = 176 px cards, 899 px = 160 px;
        // 700 px view = 160 px cards, 699 px = 140 px.
        assert_eq!(home_cols_for_window(68.0 + 900.0), 4);
        assert_eq!(home_cols_for_window(68.0 + 948.0), 4);
        assert_eq!(home_cols_for_window(68.0 + 700.0), 3);
        assert_eq!(home_cols_for_window(68.0 + 699.0), 4);
    }

    #[test]
    fn show_counts_change_only_when_a_section_count_differs() {
        // 11 → 12 columns: 22 → 24 cards in a 50-title section.
        assert!(home_show_counts_change([50usize].into_iter(), 11, 12));
        // 5 → 10 columns: both show 20 cards, so no rebuild is needed.
        assert!(!home_show_counts_change([50usize].into_iter(), 5, 10));
        // A catalog with 17 titles shows all 17 in both layouts.
        assert!(!home_show_counts_change([17usize].into_iter(), 5, 3));
        // One section needing a rebuild is enough.
        assert!(home_show_counts_change([50usize, 17].into_iter(), 11, 12));
        assert!(!home_show_counts_change([0usize].into_iter(), 5, 10));
        assert!(!home_show_counts_change(std::iter::empty(), 5, 10));
    }
}

#[cfg(test)]
mod account_tests {
    use super::Ctl;

    #[test]
    fn account_server_display_strips_discovery_path() {
        assert_eq!(
            Ctl::server_display_url("https://api.nuvio.tv/.well-known/nuvio"),
            "https://api.nuvio.tv"
        );
        assert_eq!(
            Ctl::server_display_url("https://floppy.home.koms.dk/"),
            "https://floppy.home.koms.dk"
        );
        assert_eq!(Ctl::server_display_url("  "), "");
    }
}

#[cfg(test)]
mod floppy_status_tests {
    use super::floppy_diag_is_clean;

    #[test]
    fn floppy_diag_is_clean_only_without_problems() {
        assert!(floppy_diag_is_clean(0, 0, None));
        assert!(floppy_diag_is_clean(0, 0, Some("  ")));
        assert!(!floppy_diag_is_clean(1, 0, None));
        assert!(!floppy_diag_is_clean(0, 2, None));
        assert!(!floppy_diag_is_clean(0, 0, Some("server error")));
    }
}

#[cfg(test)]
mod subtitle_label_tests {
    use super::{subtitle_group_key, subtitle_group_rank, subtitle_language_label};

    #[test]
    fn subtitle_group_keys_merge_codes_and_names() {
        assert_eq!(subtitle_group_key("dan"), "danish");
        assert_eq!(subtitle_group_key("da"), "danish");
        assert_eq!(subtitle_group_key("Danish"), "danish");
        assert_eq!(subtitle_group_key("dansk"), "danish");
        assert_eq!(subtitle_group_key("eng"), "english");
        assert_eq!(subtitle_group_key("en"), "english");
        assert_eq!(subtitle_group_key("fra"), "french");
        assert_eq!(subtitle_group_key("en-US"), "english");
        assert_eq!(subtitle_group_key("da-DK"), "danish");
        assert_eq!(subtitle_group_key("es-MX"), "spanish");
        assert_eq!(subtitle_group_key("Spanish"), "spanish");
        assert_eq!(subtitle_group_key("zh-Hant"), "chinese (traditional)");
        assert_eq!(subtitle_group_key("und"), "__unknown__");
        assert_eq!(subtitle_group_key("unknown"), "__unknown__");
        assert_eq!(subtitle_group_key("  "), "__unknown__");
    }

    #[test]
    fn subtitle_group_rank_puts_danish_english_first_and_unknown_last() {
        let mut keys = [
            ("german", "Tysk"),
            ("__unknown__", "Ukendt"),
            ("french", "Fransk"),
            ("english", "Engelsk"),
            ("danish", "Dansk"),
        ];
        keys.sort_by_key(|a| subtitle_group_rank(a.0, a.1));
        let order: Vec<&str> = keys.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            order,
            vec!["danish", "english", "french", "german", "__unknown__"]
        );
    }

    #[test]
    fn subtitle_language_labels_cover_codes_and_fallback() {
        assert_eq!(subtitle_language_label("eng", false), "Engelsk");
        assert_eq!(subtitle_language_label("eng", true), "English");
        assert_eq!(subtitle_language_label("dan", false), "Dansk");
        assert_eq!(subtitle_language_label("fra", false), "Fransk");
        assert_eq!(subtitle_language_label("spl", true), "Spanish (Latin America)");
        assert_eq!(subtitle_language_label("zht", false), "Kinesisk (traditionelt)");
        assert_eq!(subtitle_language_label("zhc", true), "Chinese (Cantonese)");
        assert_eq!(subtitle_language_label("est", false), "Estisk");
        assert_eq!(subtitle_language_label("azb", false), "Sydaserbajdsjansk");
        assert_eq!(subtitle_language_label("ger", true), "German");
        assert_eq!(
            subtitle_language_label("zh-hant", false),
            "Kinesisk (traditionelt)"
        );
        assert_eq!(
            subtitle_language_label("zh-hans", true),
            "Chinese (Simplified)"
        );
        assert_eq!(subtitle_language_label("en-US", true), "English");
        assert_eq!(subtitle_language_label("da-DK", false), "Dansk");
        assert_eq!(subtitle_language_label("es-MX", false), "Spansk");
        assert_eq!(subtitle_language_label("Spanish", false), "Spansk");
        assert_eq!(subtitle_language_label("GRÆSK", false), "Græsk");
        assert_eq!(subtitle_language_label("xyz", false), "XYZ");
        assert_eq!(subtitle_language_label("  ", false), "");
    }
}

#[cfg(test)]
mod playback_lang_tests {
    use super::{
        PLAYBACK_COMMON_CODES, PLAYBACK_LANGUAGES, filter_playback_lang_options,
        playback_lang_display, playback_lang_options, playback_lang_selected,
        subtitle_language_label,
    };

    #[test]
    fn lang_options_cover_all_languages_sorted_by_localized_name() {
        let options = playback_lang_options(false);
        assert_eq!(options.len(), PLAYBACK_LANGUAGES.len());
        assert_eq!(PLAYBACK_LANGUAGES.len(), 77);
        assert_eq!(options[0].name.as_str(), "Afrikaans");
        for pair in options.windows(2) {
            let a = pair[0].name.to_lowercase();
            let b = pair[1].name.to_lowercase();
            assert!(a <= b, "{a} should sort before {b}");
        }
        let hr = options.iter().find(|o| o.code.as_str() == "hrv").unwrap();
        assert_eq!(hr.name.as_str(), "Kroatisk");
        let es = options
            .iter()
            .find(|o| o.code.as_str() == "es-la")
            .unwrap();
        assert_eq!(es.name.as_str(), "Spansk (Latinamerika)");
        let en = playback_lang_options(true);
        let hr_en = en.iter().find(|o| o.code.as_str() == "hrv").unwrap();
        assert_eq!(hr_en.name.as_str(), "Croatian");
        let es_en = en.iter().find(|o| o.code.as_str() == "es-la").unwrap();
        assert_eq!(es_en.name.as_str(), "Spanish (Latin America)");
    }

    #[test]
    fn every_language_name_matches_the_subtitle_labels() {
        for lang in PLAYBACK_LANGUAGES {
            assert_eq!(subtitle_language_label(lang.0, true), lang.1);
            assert_eq!(subtitle_language_label(lang.0, false), lang.2);
            assert_eq!(playback_lang_selected(lang.0), lang.0.to_string());
        }
    }

    #[test]
    fn stored_aliases_select_the_matching_picker_code() {
        assert_eq!(playback_lang_selected(" zzz "), "zzz");
        assert_eq!(playback_lang_selected("en"), "eng");
        assert_eq!(playback_lang_selected("da"), "dan");
        assert_eq!(playback_lang_selected("nb"), "nor");
        assert_eq!(playback_lang_selected("zh-cn"), "zho");
        assert_eq!(playback_lang_selected("chi-tw"), "zh-tw");
        assert_eq!(playback_lang_selected("zh-hant"), "zh-tw");
        assert_eq!(playback_lang_selected("yue"), "zhc");
        assert_eq!(playback_lang_selected("hr"), "hrv");
        assert_eq!(playback_lang_selected("sk"), "slk");
        assert_eq!(playback_lang_selected("fa"), "fas");
        assert_eq!(playback_lang_selected("ms"), "msa");
        assert_eq!(playback_lang_selected("sl"), "slv");
        assert_eq!(playback_lang_selected("bs"), "bos");
        assert_eq!(playback_lang_selected("sq"), "sqi");
        assert_eq!(playback_lang_selected("iw"), "heb");
        assert_eq!(playback_lang_selected("Tysk"), "deu");
        assert_eq!(playback_lang_selected("Kroatisk"), "hrv");
        assert_eq!(playback_lang_selected("GRÆSK"), "ell");
        assert_eq!(playback_lang_selected("RUMÆNSK"), "ron");
        assert_eq!(playback_lang_selected("  "), "");
    }

    #[test]
    fn empty_search_lists_common_languages_and_the_selected_one() {
        let codes = |query: &str, selected: &str, all: bool| -> Vec<String> {
            filter_playback_lang_options(false, query, selected, all)
                .into_iter()
                .map(|o| o.code.to_string())
                .collect()
        };
        let common = codes("  ", "", false);
        assert_eq!(common.len(), PLAYBACK_COMMON_CODES.len());
        assert!(common.len() < PLAYBACK_LANGUAGES.len());
        for code in ["dan", "eng", "deu", "spa", "jpn"] {
            assert!(common.contains(&code.to_string()), "{code} should be common");
        }
        assert!(!common.contains(&"zul".to_string()));
        // A selected language outside the common set is still offered.
        let with_zulu = codes("", "zul", false);
        assert_eq!(with_zulu.len(), common.len() + 1);
        assert!(with_zulu.contains(&"zul".to_string()));
        // Stored aliases resolve before the check ("hr" is the Croatian row).
        let with_croatian = codes("", "hr", false);
        assert!(with_croatian.contains(&"hrv".to_string()));
        // Unknown selections add nothing.
        assert_eq!(codes("", "und", false).len(), common.len());
        // The "show all languages" chip lists every language.
        let every = codes("  ", "zul", true);
        assert_eq!(every.len(), PLAYBACK_LANGUAGES.len());
        assert!(every.contains(&"zul".to_string()));
    }

    #[test]
    fn search_matches_localized_and_english_names_codes_and_aliases() {
        let codes = |query: &str| -> Vec<String> {
            filter_playback_lang_options(false, query, "", false)
                .into_iter()
                .map(|o| o.code.to_string())
                .collect()
        };
        // Danish name, with æ typed as ae.
        assert_eq!(codes("graesk"), vec!["ell"]);
        // English name finds the Danish-named entry.
        assert_eq!(codes("german"), vec!["deu"]);
        // Older alias and 2-letter code find the same language.
        assert_eq!(codes("iw"), vec!["heb"]);
        assert_eq!(codes("hr"), vec!["hrv"]);
        // Every word must match: "kinesisk traditionelt" finds one Chinese row.
        assert_eq!(codes("kinesisk traditionelt"), vec!["zh-tw"]);
        assert!(codes("zzzz").is_empty());
    }

    #[test]
    fn display_names_cover_empty_lists_and_custom_codes() {
        assert_eq!(
            playback_lang_display("", false, "Automatisk"),
            "Automatisk"
        );
        assert_eq!(playback_lang_display("  ; ", false, "Ingen"), "Ingen");
        assert_eq!(
            playback_lang_display("es-la", false, "Automatisk"),
            "Spansk (Latinamerika)"
        );
        assert_eq!(
            playback_lang_display("zh-tw", true, "Automatic"),
            "Chinese (Traditional)"
        );
        assert_eq!(
            playback_lang_display("en, ja", false, "Automatisk"),
            "Engelsk, Japansk"
        );
        assert_eq!(
            playback_lang_display("zh-hant", false, "Automatisk"),
            "Kinesisk (traditionelt)"
        );
        assert_eq!(
            playback_lang_display("iw", false, "Automatisk"),
            "Hebraisk"
        );
        assert_eq!(
            playback_lang_display("spanish", false, "Automatisk"),
            "Spansk"
        );
        assert_eq!(playback_lang_display("xx", false, "Automatisk"), "XX");
    }
}

#[cfg(test)]
mod progress_tests {
    use super::{progress_snapshot_changed, should_adopt_remote_progress};
    use crate::WatchProgressSyncEntry;

    fn entry(pos: i64, dur: i64, last: i64) -> WatchProgressSyncEntry {
        WatchProgressSyncEntry {
            content_id: "tt1".into(),
            content_type: "series".into(),
            video_id: "tt1:1:2".into(),
            season: Some(1),
            episode: Some(2),
            position: pos,
            duration: dur,
            last_watched: last,
            progress_key: "tt1_s1e2".into(),
        }
    }

    #[test]
    fn remote_progress_is_adopted_only_when_further_and_unfinished() {
        // Paused at 60 s, another player reached 120 s.
        assert!(should_adopt_remote_progress(60_000, 60_000, 120_000, 600_000));
        // Same position or only tiny jitter is not adopted.
        assert!(!should_adopt_remote_progress(60_000, 60_000, 61_000, 600_000));
        // Completed progress is not adopted mid-playback.
        assert!(!should_adopt_remote_progress(60_000, 60_000, 560_000, 600_000));
        // Progress behind the current position is not adopted.
        assert!(!should_adopt_remote_progress(200_000, 200_000, 190_000, 600_000));
    }

    #[test]
    fn unchanged_snapshot_does_not_refresh_timestamp() {
        let base = entry(60_000, 600_000, 100);
        let same = entry(60_000, 600_000, 999);
        assert!(!progress_snapshot_changed(Some(&base), &same));
        let moved = entry(90_000, 600_000, 999);
        assert!(progress_snapshot_changed(Some(&base), &moved));
        let other_ep = WatchProgressSyncEntry {
            episode: Some(3),
            ..moved.clone()
        };
        assert!(progress_snapshot_changed(Some(&base), &other_ep));
        assert!(progress_snapshot_changed(None, &same));
    }
}

#[cfg(test)]
mod player_sources_tests {
    use super::{
        PlayTarget, SourceItem, StreamChoice, current_source_index, next_play_position,
        resolved_play_start, source_context_label, source_provider_options, source_row_text,
        streams_detail_target, sync_model,
    };
    use slint::{Model, VecModel};

    fn choice(addon: &str, provider: &str, name: &str, detail: &str, url: &str) -> StreamChoice {
        StreamChoice {
            addon_id: addon.to_string(),
            addon_order: 0,
            provider: provider.to_string(),
            name: name.to_string(),
            detail: detail.to_string(),
            meta: String::new(),
            quality: "1080p",
            playable: !url.is_empty(),
            url: url.to_string(),
            headers: None,
            binge_group: None,
            sub_hash: None,
            sub_size: None,
            sub_filename: None,
        }
    }

    #[test]
    fn current_source_matches_url_then_unique_identity() {
        let streams = vec![
            choice("a", "Alpha", "Release One", "detail one", "https://a/1"),
            choice("b", "Beta", "Release Two", "detail two", "https://b/2"),
        ];
        let by_url = choice("b", "Beta", "Release Two", "detail two", "https://b/2");
        assert_eq!(current_source_index(&streams, Some(&by_url)), Some(1));
        // The addon may issue a fresh URL; provider + name + detail still match.
        let fresh_url = choice("a", "Alpha", "Release One", "detail one", "https://a/1?new");
        assert_eq!(current_source_index(&streams, Some(&fresh_url)), Some(0));
        let other = choice("a", "Alpha", "Release One", "detail one", "https://a/other");
        assert_eq!(current_source_index(&streams, Some(&other)), Some(0));
        let unknown = choice("c", "Gamma", "Release Three", "detail three", "https://c/3");
        assert_eq!(current_source_index(&streams, Some(&unknown)), None);
        assert_eq!(current_source_index(&streams, None), None);

        let duplicated = vec![
            choice("a", "Alpha", "Same", "detail", "https://a/1"),
            choice("a", "Alpha", "Same", "detail", "https://a/2"),
        ];
        let renamed = choice("a", "Alpha", "Same", "detail", "https://a/new");
        assert_eq!(current_source_index(&duplicated, Some(&renamed)), None);
    }

    #[test]
    fn current_source_fallback_compares_meta_for_all_meta_descriptions() {
        // Sources whose description is only info lines (size, language) have
        // an empty detail; the meta line must still tell them apart.
        let mut first = choice("a", "Alpha", "Same", "", "https://a/1");
        first.meta = "2.74 GB · English".to_string();
        let mut second = choice("a", "Alpha", "Same", "", "https://a/2");
        second.meta = "3.35 GB · English".to_string();
        let streams = vec![first, second];
        let mut fresh = choice("a", "Alpha", "Same", "", "https://a/new");
        fresh.meta = "3.35 GB · English".to_string();
        assert_eq!(current_source_index(&streams, Some(&fresh)), Some(1));
        fresh.meta.clear();
        assert_eq!(current_source_index(&streams, Some(&fresh)), None);
    }

    #[test]
    fn source_provider_options_are_distinct_in_list_order() {
        let streams = vec![
            choice("p2", "Provider Two", "A", "", "u1"),
            choice("p1", "Provider One", "B", "", "u2"),
            choice("p2", "Provider Two", "C", "", "u3"),
            choice("", "Legacy Addon", "D", "", "u4"),
        ];
        assert_eq!(
            source_provider_options(&streams),
            vec![
                ("p2".to_string(), "Provider Two".to_string()),
                ("p1".to_string(), "Provider One".to_string()),
                ("Legacy Addon".to_string(), "Legacy Addon".to_string()),
            ]
        );
    }

    fn target(season: Option<i32>, episode: Option<i32>, ep_title: &str) -> PlayTarget {
        PlayTarget {
            content_id: "tt1".to_string(),
            detail_id: "tt1".to_string(),
            media_type: "series".to_string(),
            video_id: "tt1:1:2".to_string(),
            play_id: "tt1:1:2".to_string(),
            tmdb_id: None,
            season,
            episode,
            title: "Series Title".to_string(),
            episode_title: ep_title.to_string(),
            start_secs: None,
        }
    }

    #[test]
    fn streams_title_opens_the_series_or_movie_page() {
        let mut t = target(Some(2), Some(10), "Now You See Me");
        assert_eq!(streams_detail_target(&t), ("series", "tt1"));
        // `tv` media types map to the addon's series type; movies stay movies.
        t.media_type = "tv".to_string();
        assert_eq!(streams_detail_target(&t), ("series", "tt1"));
        t.media_type = "movie".to_string();
        t.season = None;
        t.episode = None;
        assert_eq!(streams_detail_target(&t), ("movie", "tt1"));
        // A resolved detail id (Continue cards with `tmdb:` ids) wins over the
        // content id; surrounding whitespace is dropped.
        t.media_type = "series".to_string();
        t.content_id = "tmdb:12345".to_string();
        t.detail_id = " tt14176470 ".to_string();
        assert_eq!(streams_detail_target(&t), ("series", "tt14176470"));
        // Without a resolved id the content id is used.
        t.detail_id = "  ".to_string();
        assert_eq!(streams_detail_target(&t), ("series", "tmdb:12345"));
    }

    #[test]
    fn source_row_text_collapses_multiline_details() {
        assert_eq!(
            source_row_text("Beta 1080p\nB-stream\n  Tredje   kilde "),
            "Beta 1080p B-stream Tredje kilde"
        );
        assert_eq!(source_row_text(""), "");
    }

    #[test]
    fn source_context_shows_episode_code_and_title_or_movie_title() {
        assert_eq!(
            source_context_label(&target(Some(1), Some(2), "Pilot")),
            "S1E2 • Pilot"
        );
        assert_eq!(source_context_label(&target(Some(1), Some(2), "")), "S1E2");
        assert_eq!(source_context_label(&target(None, None, "")), "Series Title");
    }

    #[test]
    fn play_start_respects_forced_start_and_explicit_zero() {
        assert_eq!(resolved_play_start(Some(0.0), Some(30.0), None), None);
        assert_eq!(resolved_play_start(None, Some(30.0), None), Some(30.0));
        assert_eq!(resolved_play_start(None, None, None), None);
        // Switching source keeps the exact current position, even near the end.
        assert_eq!(resolved_play_start(Some(0.0), Some(30.0), Some(120.0)), Some(120.0));
        assert_eq!(resolved_play_start(None, Some(30.0), Some(0.4)), None);
    }

    #[test]
    fn play_position_keeps_the_start_while_a_new_source_loads() {
        // A fresh mpv reports no time-pos (0.0) or a pre-seek value until the
        // start seek lands: keep the position playback began from, so the
        // bar does not drop to 0:00 and a source switch made while loading
        // continues from there.
        assert_eq!(next_play_position(2248.9, 0.0, true), 2248.9);
        assert_eq!(next_play_position(2248.9, 0.4, true), 2248.9);
        // A real position from mpv always wins, loading or not.
        assert_eq!(next_play_position(2248.9, 2249.4, true), 2249.4);
        assert_eq!(next_play_position(2248.9, 2250.0, false), 2250.0);
        // A seek to 0:00 after the first frame is a real position.
        assert_eq!(next_play_position(2248.9, 0.0, false), 0.0);
        // A normal start from 0:00 stays at 0:00.
        assert_eq!(next_play_position(0.0, 0.0, true), 0.0);
        // Buffering mid-playback keeps advancing with mpv.
        assert_eq!(next_play_position(1200.0, 1201.5, true), 1201.5);
        // Negative reports clamp to 0:00.
        assert_eq!(next_play_position(1200.0, -3.0, false), 0.0);
    }

    fn source(index: i32, name: &str, current: bool) -> SourceItem {
        SourceItem {
            index,
            provider: "Alpha".into(),
            name: name.into(),
            detail: "".into(),
            meta: "".into(),
            quality: "1080p".into(),
            current,
            playable: true,
        }
    }

    fn source_names(model: &VecModel<SourceItem>) -> Vec<String> {
        (0..model.row_count())
            .map(|i| {
                model
                    .row_data(i)
                    .map(|r| r.name.to_string())
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn sync_model_patches_rows_in_place() {
        let model = VecModel::from(vec![
            source(0, "a", false),
            source(1, "b", true),
            source(2, "c", false),
        ]);
        // Same rows with a new playing source: only the flag changes.
        sync_model(
            &model,
            vec![
                source(0, "a", true),
                source(1, "b", false),
                source(2, "c", false),
            ],
        );
        assert_eq!(source_names(&model), vec!["a", "b", "c"]);
        assert!(model.row_data(0).is_some_and(|r| r.current));
        assert!(model.row_data(1).is_some_and(|r| !r.current));
        // A later addon's rows sort in front: the existing rows stay and new
        // rows are inserted in order.
        sync_model(
            &model,
            vec![
                source(3, "x", false),
                source(0, "a", true),
                source(1, "b", false),
                source(2, "c", false),
            ],
        );
        assert_eq!(source_names(&model), vec!["x", "a", "b", "c"]);
        // A row inserted in the middle keeps the rows on both sides.
        sync_model(
            &model,
            vec![
                source(3, "x", false),
                source(0, "a", true),
                source(4, "m", false),
                source(1, "b", false),
                source(2, "c", false),
            ],
        );
        assert_eq!(source_names(&model), vec!["x", "a", "m", "b", "c"]);
        // A provider filter keeps a subset and drops the rest.
        sync_model(&model, vec![source(0, "a", true)]);
        assert_eq!(source_names(&model), vec!["a"]);
        assert_eq!(model.row_data(0).map(|r| r.index), Some(0));
        // Empty input clears every row; an unchanged list is left alone.
        sync_model(&model, Vec::new());
        assert_eq!(model.row_count(), 0);
        let same = VecModel::from(vec![source(0, "a", true)]);
        sync_model(&same, vec![source(0, "a", true)]);
        assert_eq!(source_names(&same), vec!["a"]);
    }
}

#[cfg(test)]
mod stream_display_tests {
    use super::{display_stream_detail, split_stream_detail};

    fn koms_parts() -> Vec<String> {
        vec![
            "Dexter - Resurrection (2025)\nDexter - Resurrection (2025) (US) - S02E08 - Règle numéro un\nDexter - Resurrection (2025).S02E08.2160p.mkv\n📦 2.74 GB\n🇬🇧 English".to_string(),
        ]
    }

    #[test]
    fn split_stream_detail_strips_emojis_and_keeps_clean_meta() {
        let (detail, meta) = split_stream_detail(&koms_parts());
        assert_eq!(
            detail,
            "Dexter - Resurrection (2025)\nDexter - Resurrection (2025) (US) - S02E08 - Règle numéro un\nDexter - Resurrection (2025).S02E08.2160p.mkv"
        );
        assert_eq!(meta, "2.74 GB · English");
    }

    #[test]
    fn split_stream_detail_puts_short_emoji_lines_in_meta_only() {
        let parts = vec!["📦 2.74 GB\n⚡ 12 Mbps\n📦 2.74 GB".to_string()];
        let (detail, meta) = split_stream_detail(&parts);
        assert_eq!(detail, "");
        assert_eq!(meta, "2.74 GB · 12 Mbps");
    }

    #[test]
    fn split_stream_detail_splits_one_line_emoji_facts() {
        // A single long description line with several emoji facts is info too.
        let parts = vec!["📦 2.74 GB ⚡ 12 Mbps 🎞️ HEVC 📺 HDR".to_string()];
        let (detail, meta) = split_stream_detail(&parts);
        assert_eq!(detail, "");
        assert_eq!(meta, "2.74 GB · 12 Mbps · HEVC · HDR");
        // A long warning with one leading emoji stays body text.
        let warning = vec![
            "⚠️ This torrent is not cached and may buffer on slow connections".to_string(),
        ];
        let (detail, meta) = split_stream_detail(&warning);
        assert_eq!(
            detail,
            "⚠️ This torrent is not cached and may buffer on slow connections"
        );
        assert_eq!(meta, "");
    }

    #[test]
    fn koms_streams_show_no_repeated_title_episode_or_file_name() {
        let (detail, _) = split_stream_detail(&koms_parts());
        assert_eq!(
            display_stream_detail(
                &detail,
                "Koms VOD · English · 4K / UHD",
                "Koms VOD",
                "Dexter: Resurrection",
                "Rule Number One"
            ),
            ""
        );
        let german = "Dexter - Wiedererwachen (2025)\nS02E08 - Rule Number One\nDexter - Wiedererwachen (2025).S02E08.2160p.mkv";
        assert_eq!(
            display_stream_detail(
                german,
                "Koms VOD · Tysk · 4K / UHD",
                "Koms VOD",
                "Dexter: Resurrection",
                "Rule Number One"
            ),
            ""
        );
    }

    #[test]
    fn release_names_become_short_technical_tags() {
        let detail = "Blade Runner 2049 (2017)\nBlade.Runner.2049.2017.2160p.UHD.BluRay.REMUX.HEVC.HDR.TrueHD.7.1.Atmos-GROUP.mkv";
        assert_eq!(
            display_stream_detail(
                detail,
                "Torrentio · 4K",
                "Torrentio",
                "Blade Runner 2049",
                ""
            ),
            "Blu-ray · REMUX · HEVC · HDR · TrueHD · Atmos"
        );
    }

    #[test]
    fn tags_already_in_the_stream_name_are_not_repeated() {
        let detail = "Movie.Name.2024.1080p.WEB-DL.x265.HDR10.DDP5.1-GROUP.mkv";
        assert_eq!(
            display_stream_detail(detail, "Addon · HEVC · 1080p", "Addon", "Movie Name", ""),
            "WEB-DL · HDR10 · DD+"
        );
        let pairs = "Some.Movie.2024.1080p.H.265.Dolby.Vision.DTS-HD.mkv";
        assert_eq!(
            display_stream_detail(pairs, "Addon · 1080p", "Addon", "Some Movie", ""),
            "HEVC · Dolby Vision · DTS-HD"
        );
        let short = "Some.Movie.2024.2160p.HDR10+.DV.HEVC.mkv";
        assert_eq!(
            display_stream_detail(short, "Addon · 4K", "Addon", "Some Movie", ""),
            "HDR10+ · Dolby Vision · HEVC"
        );
    }

    #[test]
    fn useful_notes_stay_and_duplicates_are_dropped() {
        let detail = "Multi audio: English and German\nMulti audio: English and German\nSingle link\nAlso on mobile";
        assert_eq!(
            display_stream_detail(
                detail,
                "Addon · 1080p",
                "Addon",
                "Dexter: Resurrection",
                "Rule Number One"
            ),
            "Multi audio: English and German · Single link"
        );
    }

    #[test]
    fn episode_title_and_identity_lines_are_dropped() {
        let detail = "Rule Number One\nKoms VOD · English · 1080p\nDirect stream";
        assert_eq!(
            display_stream_detail(
                detail,
                "Koms VOD · English · 1080p",
                "Koms VOD",
                "Dexter: Resurrection",
                "Rule Number One"
            ),
            "Direct stream"
        );
        assert_eq!(
            display_stream_detail("", "Addon · 1080p", "Addon", "Dexter: Resurrection", ""),
            ""
        );
    }
}

#[cfg(test)]
mod player_bar_tests {
    use super::{
        mouse_should_hide, player_bar_should_hide, player_cursor_activity, subtitle_panel_w,
        video_area,
    };

    #[test]
    fn cursor_activity_requires_movement_on_the_player() {
        assert!(player_cursor_activity(true, true));
        assert!(!player_cursor_activity(false, true));
        assert!(!player_cursor_activity(true, false));
        assert!(!player_cursor_activity(false, false));
    }

    #[test]
    fn bar_hides_after_idle_but_not_while_interacting() {
        // Args: idle_ms, cursor_over_bar, pointer_left_player, menu_open,
        // loading, dragging.
        assert!(!player_bar_should_hide(4000, false, false, false, false, false));
        assert!(player_bar_should_hide(4001, false, false, false, false, false));
        assert!(!player_bar_should_hide(9000, true, false, false, false, false));
        assert!(!player_bar_should_hide(9000, false, false, true, false, false));
        assert!(!player_bar_should_hide(9000, false, false, false, true, false));
        assert!(!player_bar_should_hide(9000, false, false, false, false, true));
    }

    #[test]
    fn bar_hides_at_once_when_pointer_leaves_the_player() {
        // The pointer just left the player: no idle time needed.
        assert!(player_bar_should_hide(0, false, true, false, false, false));
        // Never while interacting: menu/"Still watching?", loading, or a
        // drag (seek bar or a window resize drag).
        assert!(!player_bar_should_hide(0, false, true, true, false, false));
        assert!(!player_bar_should_hide(0, false, true, false, true, false));
        assert!(!player_bar_should_hide(0, false, true, false, false, true));
    }

    #[test]
    fn mouse_hides_after_the_configured_idle_time_over_the_video() {
        // Args: idle_ms, hide_secs, pointer_on_video, menu_open, loading,
        // dragging.
        assert!(!mouse_should_hide(3999, 4, true, false, false, false));
        assert!(mouse_should_hide(4000, 4, true, false, false, false));
        assert!(!mouse_should_hide(12000, 0, true, false, false, false));
        assert!(!mouse_should_hide(12000, 4, false, false, false, false));
        assert!(!mouse_should_hide(12000, 4, true, true, false, false));
        assert!(!mouse_should_hide(12000, 4, true, false, true, false));
        assert!(!mouse_should_hide(12000, 4, true, false, false, true));
        assert!(mouse_should_hide(1000, 1, true, false, false, false));
    }

    #[test]
    fn subtitle_panel_docks_left_and_never_exceeds_the_window() {
        // 640 px rail scaled like the bar tier and capped at 52 % of the
        // window width: at 1280 px (k = 1.0) the panel is 640 px and the
        // video keeps 640 px on the right; at the 960 px minimum window
        // (k = 0.92) the panel is 499 px.
        assert!((subtitle_panel_w(1280.0, 1.0) - 640.0).abs() < 0.01);
        assert!((subtitle_panel_w(960.0, 0.92) - 499.2).abs() < 0.01);
        assert!((subtitle_panel_w(1920.0, 1.12) - 716.8).abs() < 0.01);
        assert!((subtitle_panel_w(300.0, 1.0) - 156.0).abs() < 0.01);
    }

    #[test]
    fn video_area_fills_the_space_next_to_the_subtitle_panel() {
        let strip = super::PLAYER_BAR_H.round() as i32;
        // Menu closed: the video fills the client area.
        assert_eq!(video_area(1280, 800, 0, strip), (0, 0, 1280, 800));
        assert_eq!(video_area(1280, 800, 640, 0), (0, 0, 1280, 800));
        // Subtitle menu open: right of the 640 px panel and above the bottom
        // bar strip.
        assert_eq!(
            video_area(1280, 800, 640, strip),
            (640, 0, 640, 800 - strip as u32)
        );
        // Tiny windows keep a 16 px video area.
        assert_eq!(video_area(100, 80, 90, 70), (84, 0, 16, 16));
    }

    #[test]
    fn player_bar_height_matches_the_slint_bar() {
        // PLAYER_BAR_H drives the Win32 bar window, the video strip and the
        // banner position; the Slint PlayerBar must use the same logical
        // height or the bar and the strip stop lining up. The responsive tiers
        // scale it with bar-k.
        let h = super::PLAYER_BAR_H.round() as i32;
        let slint = include_str!("../ui-native/app.slint");
        for needle in [
            format!("height: {h}px;"),
            format!("win-h: {h}px;"),
            format!("bar-h: {h}px * root.bar-k;"),
        ] {
            assert!(slint.contains(&needle), "app.slint is missing `{needle}`");
        }
        assert_eq!(super::bar_tier(1280.0).0, 1.0);
        assert_eq!(super::bar_tier(1920.0).0, 1.12);
        assert!(super::bar_tier(1159.0).2);
        assert!(!super::bar_tier(1160.0).2);
        assert!(super::bar_tier(900.0).2);
    }

    #[test]
    fn controls_transparency_snaps_to_the_setting_chips() {
        assert_eq!(super::controls_transparency_value(0), 0);
        assert_eq!(super::controls_transparency_value(40), 40);
        assert_eq!(super::controls_transparency_value(37), 40);
        assert_eq!(super::controls_transparency_value(80), 80);
        assert_eq!(super::controls_transparency_value(100), 80);
    }

    #[test]
    fn bar_scale_snaps_to_the_setting_chips() {
        assert_eq!(super::bar_scale_value(80), 80);
        assert_eq!(super::bar_scale_value(100), 100);
        assert_eq!(super::bar_scale_value(120), 120);
        assert_eq!(super::bar_scale_value(95), 100);
        assert_eq!(super::bar_scale_value(200), 120);
    }

    #[test]
    fn bar_scale_scales_the_tier_and_its_breakpoints() {
        // Standard size is the plain responsive tier.
        assert_eq!(super::bar_tier_for(1280.0, 100), super::bar_tier(1280.0));
        // Large bar: a 1440 px window behaves like a 1200 px window scaled
        // up 1.2x (standard tier, k = 1.2) and stays out of the compact tier.
        let (k, pad, compact) = super::bar_tier_for(1440.0, 120);
        assert!((k - 1.2).abs() < 0.001);
        assert!((pad - 28.8).abs() < 0.001);
        assert!(!compact);
        // Large bar turns compact earlier than standard: 1350 px is compact
        // at 120 % (1125 px effective) but not at 100 %.
        assert!(super::bar_tier_for(1350.0, 120).2);
        assert!(!super::bar_tier_for(1350.0, 100).2);
        // Compact bar: 1280 px is treated like 1600 px (large tier) scaled
        // down 0.8x, so it keeps the labelled buttons.
        let (k, _pad, compact) = super::bar_tier_for(1280.0, 80);
        assert!((k - 0.896).abs() < 0.001);
        assert!(!compact);
    }

    #[test]
    fn hide_mouse_seconds_snap_to_the_setting_chips() {
        assert_eq!(super::hide_mouse_secs_value(0), 0);
        assert_eq!(super::hide_mouse_secs_value(4), 4);
        assert_eq!(super::hide_mouse_secs_value(6), 5);
        assert_eq!(super::hide_mouse_secs_value(8), 10);
        assert_eq!(super::hide_mouse_secs_value(99), 10);
    }
}

#[cfg(test)]
mod auto_sync_tests {
    use super::{
        CueItem, SUB_DELAY_LIMIT_MS, SUB_SYNC_CUE_MAX, SUB_SYNC_WINDOW_MS, auto_sync_delay_ms,
        nearby_cue_indices, update_cue_model,
    };
    use crate::player_assets::SubtitleCueItem;
    use slint::{Model, VecModel};

    fn cue(time_ms: i64) -> SubtitleCueItem {
        SubtitleCueItem {
            index: 0,
            time_ms,
            time_label: String::new(),
            text: String::new(),
        }
    }

    #[test]
    fn nearby_cues_are_windowed_and_in_playback_order() {
        let cues = vec![
            cue(1_000),
            cue(4_000),
            cue(8_000),
            cue(12_000),
            cue(16_000),
            cue(20_000),
        ];
        // Every line inside ±5 min is offered in playback order, not sorted
        // by distance to the captured time.
        assert_eq!(
            nearby_cue_indices(&cues, 5_000, SUB_SYNC_WINDOW_MS, SUB_SYNC_CUE_MAX),
            vec![0, 1, 2, 3, 4, 5]
        );
        // A line three minutes off is still inside the window; one more than
        // five minutes off is left out.
        let spread = vec![cue(1_000), cue(185_000), cue(400_000)];
        assert_eq!(
            nearby_cue_indices(&spread, 5_000, SUB_SYNC_WINDOW_MS, SUB_SYNC_CUE_MAX),
            vec![0, 1]
        );
        assert!(nearby_cue_indices(&[], 5_000, SUB_SYNC_WINDOW_MS, SUB_SYNC_CUE_MAX).is_empty());
    }

    #[test]
    fn nearby_cues_keep_the_closest_lines_when_capped() {
        let cues: Vec<SubtitleCueItem> = (1..=10).map(|i| cue(i * 10_000)).collect();
        // ±20 s of 55 s holds the 40, 50, 60 and 70 s lines; the closest three
        // are kept and shown in playback order.
        assert_eq!(nearby_cue_indices(&cues, 55_000, 20_000, 3), vec![3, 4, 5]);
        // Nothing inside the window: the closest lines are still offered.
        let far = vec![cue(1_000), cue(300_000)];
        assert_eq!(
            nearby_cue_indices(&far, 900_000, SUB_SYNC_WINDOW_MS, SUB_SYNC_CUE_MAX),
            vec![0, 1]
        );
    }

    #[test]
    fn auto_sync_delay_aligns_cue_with_captured_time() {
        // Captured at 6.6 s and picked the line that starts at 4.0 s: a
        // +2.6 s delay moves it to the captured time.
        assert_eq!(auto_sync_delay_ms(6_600, 4_000), 2_600);
        assert_eq!(auto_sync_delay_ms(4_000, 6_600), -2_600);
        assert_eq!(auto_sync_delay_ms(0, 0), 0);
        // A line three minutes off gives a three minute delay.
        assert_eq!(auto_sync_delay_ms(185_000, 5_000), 180_000);
        // Clamped to the delay range.
        assert_eq!(auto_sync_delay_ms(500_000, 0), SUB_DELAY_LIMIT_MS);
        assert_eq!(auto_sync_delay_ms(0, 500_000), -SUB_DELAY_LIMIT_MS);
    }

    #[test]
    fn cue_model_keeps_rows_and_updates_only_selection() {
        let row = |id: &str, text: &str, selected: bool| CueItem {
            id: id.into(),
            time: "0:01".into(),
            text: text.into(),
            selected,
        };
        let model = VecModel::from(vec![row("1", "a", true), row("2", "b", false)]);
        // Same rows, new pick: only the selection flags change in place, so
        // the list is not reset to the top.
        assert!(!update_cue_model(
            &model,
            vec![row("1", "a", false), row("2", "b", true)]
        ));
        assert_eq!(model.row_count(), 2);
        assert!(model.row_data(0).is_some_and(|r| !r.selected));
        assert!(model.row_data(1).is_some_and(|r| r.selected));
        // A different row set replaces the model and asks for a scroll reset.
        assert!(update_cue_model(&model, vec![row("3", "c", false)]));
        assert_eq!(model.row_count(), 1);
        assert_eq!(model.row_data(0).map(|r| r.id.to_string()).as_deref(), Some("3"));
    }
}


#[cfg(test)]
mod context_menu_tests {
    use super::{
        CardContextGoal, CardGrid, CardItem, card_content_type, card_context_goal, watched_goal,
    };
    use slint::SharedString;
    use std::collections::HashSet;

    #[test]
    fn card_context_actions_are_explicit_goals() {
        assert_eq!(
            card_context_goal("watch"),
            Some(CardContextGoal::SetWatched(true))
        );
        assert_eq!(
            card_context_goal("unwatch"),
            Some(CardContextGoal::SetWatched(false))
        );
        assert_eq!(
            card_context_goal("library"),
            Some(CardContextGoal::SetLibrary(true))
        );
        assert_eq!(
            card_context_goal("unlibrary"),
            Some(CardContextGoal::SetLibrary(false))
        );
        assert_eq!(card_context_goal("toggle"), None);
        assert_eq!(card_context_goal(""), None);
    }

    #[test]
    fn watched_goal_rejects_other_actions() {
        assert_eq!(watched_goal("watch"), Some(true));
        assert_eq!(watched_goal("unwatch"), Some(false));
        assert_eq!(watched_goal("remove"), None);
    }

    #[test]
    fn card_content_type_normalizes_tv_to_series() {
        assert_eq!(card_content_type("series"), "series");
        assert_eq!(card_content_type("tv"), "series");
        assert_eq!(card_content_type("TV"), "series");
        assert_eq!(card_content_type("movie"), "movie");
        assert_eq!(card_content_type(""), "movie");
    }

    #[test]
    fn card_grid_set_in_library_updates_only_library_cards() {
        let mut grid = CardGrid::new();
        let card = |key: &str| CardItem {
            key: SharedString::from(key.to_string()),
            title: SharedString::from("T"),
            caption: SharedString::default(),
            image: slint::Image::default(),
            progress: 0.0,
            badge: SharedString::default(),
            watched: false,
            in_library: false,
        };
        grid.push_section(
            "Film".into(),
            String::new(),
            vec![card("m|movie|tt1"), card("m|series|tt2")],
            vec![None, None],
        );
        let ids: HashSet<String> = ["tt2".to_string()].into_iter().collect();
        grid.set_in_library(&ids);
        assert!(!grid.sections[0].items[0].in_library);
        assert!(grid.sections[0].items[1].in_library);
    }
}

#[cfg(test)]
mod detail_seasons_tests {
    use super::*;
    use serde_json::json;

    fn videos() -> Vec<Value> {
        vec![
            json!({"id": "s0e1", "season": 0, "episode": 1, "title": "Behind the scenes"}),
            json!({"id": "s1e1", "season": 1, "episode": 1, "title": "Pilot"}),
            json!({"id": "s1e2", "season": 1, "episode": 2, "title": "Second"}),
            json!({"id": "s2e1", "season": 2, "episode": 1, "title": "Return"}),
        ]
    }

    #[test]
    fn specials_season_is_hidden_unless_switched_on() {
        let parsed = parse_episode_groups("tt1", &videos());
        assert_eq!(
            parsed.iter().map(|s| s.number).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        let hidden = detail_visible_seasons(parsed.clone(), false);
        assert_eq!(
            hidden.iter().map(|s| s.number).collect::<Vec<_>>(),
            vec![1, 2]
        );
        let shown = detail_visible_seasons(parsed, true);
        assert_eq!(
            shown.iter().map(|s| s.number).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn selected_season_keeps_its_number_when_the_list_changes() {
        let parsed = parse_episode_groups("tt1", &videos());
        let hidden = detail_visible_seasons(parsed.clone(), false);
        let shown = detail_visible_seasons(parsed, true);
        // Sæson 1 is index 1 with "Ekstra" shown and index 0 without it.
        assert_eq!(detail_season_index(&shown, Some(1)), 1);
        assert_eq!(detail_season_index(&hidden, Some(1)), 0);
        // A hidden or unknown season falls back to the first shown season.
        assert_eq!(detail_season_index(&hidden, Some(0)), 0);
        assert_eq!(detail_season_index(&shown, Some(0)), 0);
        assert_eq!(detail_season_index(&shown, Some(9)), 0);
        assert_eq!(detail_season_index(&[], Some(1)), 0);
    }

    #[test]
    fn hidden_specials_are_skipped_by_play_and_next_episode_order() {
        let seasons = detail_visible_seasons(parse_episode_groups("tt1", &videos()), false);
        let all = flatten_episodes(&seasons);
        assert_eq!(all.first().map(|e| (e.season, e.episode)), Some((1, 1)));
        assert_eq!(
            next_episode_after(&all, 1, 2).map(|e| (e.season, e.episode)),
            Some((2, 1))
        );
    }
}

#[cfg(test)]
mod detail_extras_tests {
    use super::{detail_crew_line, detail_facts_line, detail_rating_pill, detail_tab_for};
    use serde_json::json;

    #[test]
    fn facts_line_localizes_status_and_limits_studios() {
        let meta = json!({
            "country": "US",
            "ageRating": "TV-MA",
            "status": "Returning Series",
            "networks": "HBO, Max, Other"
        });
        assert_eq!(
            detail_facts_line(&meta, true, false),
            "US · TV-MA · Fortsætter · HBO, Max"
        );
        assert_eq!(
            detail_facts_line(&meta, true, true),
            "US · TV-MA · Returning Series · HBO, Max"
        );
        let movie = json!({"production": "Studio A, Studio B", "status": "Released"});
        assert_eq!(
            detail_facts_line(&movie, false, false),
            "Udgivet · Studio A, Studio B"
        );
    }

    #[test]
    fn crew_line_uses_creator_for_series_and_skips_duplicate_writers() {
        let series = json!({"director": ["Vince Gilligan"], "writers": ["Vince Gilligan"]});
        assert_eq!(detail_crew_line(&series, true, false), "Skabt af Vince Gilligan");
        assert_eq!(detail_crew_line(&series, true, true), "Created by Vince Gilligan");
        let movie = json!({"director": ["A"], "writers": ["B", "C"]});
        assert_eq!(
            detail_crew_line(&movie, false, false),
            "Instrueret af A · Skrevet af B, C"
        );
        // Cinemeta shape: a single director string and a comma separated writer list.
        let cinemeta = json!({"director": ["Denis Villeneuve"], "writer": "Jon Spaihts, Eric Roth"});
        assert_eq!(
            detail_crew_line(&cinemeta, false, false),
            "Instrueret af Denis Villeneuve · Skrevet af Jon Spaihts, Eric Roth"
        );
        assert_eq!(detail_crew_line(&json!({}), false, true), "");
    }

    #[test]
    fn rating_pills_format_sources_and_percentages() {
        assert_eq!(
            detail_rating_pill("imdb", 8.24, 10.0, false),
            Some(("IMDb".to_string(), "8.2".to_string()))
        );
        assert_eq!(
            detail_rating_pill("metacritic", 74.0, 100.0, false),
            Some(("Metacritic".to_string(), "74%".to_string()))
        );
        assert_eq!(
            detail_rating_pill("audience", 85.0, 100.0, true),
            Some(("Audience".to_string(), "85%".to_string()))
        );
        assert_eq!(
            detail_rating_pill("audience", 85.0, 100.0, false),
            Some(("Publikum".to_string(), "85%".to_string()))
        );
        assert_eq!(detail_rating_pill("imdb", 11.0, 10.0, false), None);
        assert_eq!(detail_rating_pill("", 5.0, 10.0, false), None);
    }

    #[test]
    fn detail_tab_clamps_to_existing_sections() {
        assert_eq!(detail_tab_for(-3, 2), 0);
        assert_eq!(detail_tab_for(0, 2), 0);
        assert_eq!(detail_tab_for(1, 2), 1);
        assert_eq!(detail_tab_for(2, 2), 2);
        assert_eq!(detail_tab_for(3, 2), 2);
        assert_eq!(detail_tab_for(1, 0), 0);
    }
}


#[cfg(test)]
mod playback_library_tests {
    use super::{
        danish_sort_key, library_card_caption, library_matches_query, normalize_library_sort,
        normalize_subtitle_size, parse_rating, parse_year,
    };
    use serde_json::json;

    fn matches(title: &str, query: &str) -> bool {
        library_matches_query(&title.to_lowercase(), &query.trim().to_lowercase())
    }

    #[test]
    fn library_search_matches_title_case_insensitively() {
        assert!(matches("Dune: Part Two", ""));
        assert!(matches("Dune: Part Two", "   "));
        assert!(matches("Dune: Part Two", "  part "));
        assert!(matches("Dune: Part Two", "DUNE"));
        assert!(!matches("Dune: Part Two", "avatar"));
    }

    #[test]
    fn danish_sort_places_ae_oe_aa_after_z() {
        let mut titles = vec!["År i skoven", "Æble", "Øje", "Zebra", "Alfa"];
        titles.sort_by_key(|t| danish_sort_key(&t.to_lowercase()));
        assert_eq!(
            titles,
            vec!["Alfa", "Zebra", "Æble", "Øje", "År i skoven"]
        );
    }

    #[test]
    fn library_sort_only_accepts_known_modes() {
        assert_eq!(normalize_library_sort("title"), "title");
        assert_eq!(normalize_library_sort(" title "), "title");
        assert_eq!(normalize_library_sort("year"), "year");
        assert_eq!(normalize_library_sort("rating"), "rating");
        assert_eq!(normalize_library_sort("added"), "added");
        assert_eq!(normalize_library_sort("something"), "added");
    }

    #[test]
    fn library_year_and_rating_parse_from_stored_fields() {
        assert_eq!(parse_year("2021–"), Some(2021));
        assert_eq!(parse_year("2023-05-01"), Some(2023));
        assert_eq!(parse_year("Blade Runner 2049 (2017)"), Some(2017));
        assert_eq!(parse_year("S1 E2"), None);
        assert_eq!(parse_year("999"), None);
        assert_eq!(library_card_caption(Some(7.9), Some(2021)), "★ 7.9 · 2021");
        assert_eq!(library_card_caption(Some(8.0), None), "★ 8.0");
        assert_eq!(library_card_caption(None, Some(2019)), "2019");
        assert_eq!(library_card_caption(None, None), "");
        let r = parse_rating(Some(&json!("8.2")));
        assert_eq!(r, Some(8.2));
        let r = parse_rating(Some(&json!("7,5")));
        assert_eq!(r, Some(7.5));
        let r = parse_rating(Some(&json!(0)));
        assert_eq!(r, None);
        assert_eq!(parse_rating(None), None);
    }

    #[test]
    fn subtitle_size_presets_snap_to_known_values() {
        assert_eq!(normalize_subtitle_size(16.0), "16");
        assert_eq!(normalize_subtitle_size(20.0), "20");
        assert_eq!(normalize_subtitle_size(24.0), "24");
        assert_eq!(normalize_subtitle_size(28.0), "28");
        assert_eq!(normalize_subtitle_size(21.0), "20");
        assert_eq!(normalize_subtitle_size(0.0), "20");
    }
}

#[cfg(test)]
mod live_guide_tests {
    use super::*;
    use nuvio_core::integrations::live_tv::{LiveChannel, LiveProgramme};

    fn prog(start: i64, stop: i64, title: &str) -> LiveProgramme {
        LiveProgramme {
            start,
            stop,
            title: title.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn guide_blocks_scale_with_time_and_clip_to_the_span() {
        let origin = 1_000_000_000_000i64;
        // 30 minutes = 90 px, one hour = 180 px.
        assert_eq!(Ctl::live_guide_px(origin + 30 * 60_000, origin), 90.0);
        assert_eq!(Ctl::live_guide_px(origin + 60 * 60_000, origin), 180.0);
        let end = origin + 24 * 60 * 60_000;
        // A programme that started before the origin keeps its end.
        assert_eq!(
            Ctl::live_guide_block_span(origin - 30 * 60_000, origin + 30 * 60_000, origin, end),
            Some((0.0, 90.0))
        );
        // ... and one that runs past the end is cut at the end.
        let (x, w) =
            Ctl::live_guide_block_span(end - 30 * 60_000, end + 3_600_000, origin, end).unwrap();
        assert_eq!((x, w), (Ctl::live_guide_px(end, origin) - 90.0, 90.0));
        // Outside the span, empty, or too thin for a block: no block.
        assert_eq!(
            Ctl::live_guide_block_span(origin - 3_600_000, origin, origin, end),
            None
        );
        assert_eq!(
            Ctl::live_guide_block_span(end, end + 3_600_000, origin, end),
            None
        );
        assert_eq!(
            Ctl::live_guide_block_span(origin, origin + 60_000, origin, end),
            None
        );
    }

    #[test]
    fn progress_is_clamped_to_the_programme() {
        let p = prog(10_000, 20_000, "A");
        assert_eq!(Ctl::live_progress(&p, 5_000), 0.0);
        assert_eq!(Ctl::live_progress(&p, 15_000), 0.5);
        assert_eq!(Ctl::live_progress(&p, 25_000), 1.0);
    }

    #[test]
    fn now_and_next_skip_untitled_programmes() {
        let ch = LiveChannel {
            id: "1".into(),
            name: "Kanal".into(),
            url: "http://x/1".into(),
            group: String::new(),
            logo: String::new(),
            epg: "kanal.dk".into(),
            headers: Default::default(),
            stalker_command: String::new(),
        };
        let mut guide = LiveGuide::new();
        guide.insert(
            "kanal.dk".into(),
            vec![
                prog(0, 3_600_000, "Morgen"),
                prog(3_600_000, 7_200_000, "  "),
                prog(7_200_000, 10_800_000, "Aften"),
            ],
        );
        let (now, next) = Ctl::live_now_next(&guide, &ch, 1000);
        assert_eq!(now.map(|p| p.title.as_str()), Some("Morgen"));
        assert_eq!(next.map(|p| p.title.as_str()), Some("Aften"));
        let (now, next) = Ctl::live_now_next(&guide, &ch, 3_600_000);
        assert!(now.is_none());
        assert_eq!(next.map(|p| p.title.as_str()), Some("Aften"));
    }

    #[test]
    fn guide_origin_is_local_midnight() {
        let now = win::epoch_ms() as i64;
        for ms in [now, now - 5 * 3_600_000, now + 30 * 3_600_000] {
            let midnight = Ctl::live_local_midnight(ms);
            assert!(midnight <= ms);
            assert!(ms - midnight < 25 * 3_600_000);
            assert_eq!(win::local_clock_at(midnight), Some((0, 0)));
            assert_eq!(Ctl::live_local_midnight(midnight + 3_600_000), midnight);
        }
    }
}

#[cfg(test)]
mod stream_rank_tests {
    use super::{
        StreamChoice, StreamDto, StreamGroupDto, extend_stream_choices, magnet_info_hash,
        sort_stream_choices, stream_choices, stream_dedup_key, stream_quality_rank, stream_score,
        stream_size_gb,
    };

    fn choice(
        addon: &str,
        quality: &'static str,
        name: &str,
        detail: &str,
        url: &str,
    ) -> StreamChoice {
        StreamChoice {
            addon_id: addon.to_string(),
            addon_order: 0,
            provider: "Alpha".to_string(),
            name: name.to_string(),
            detail: detail.to_string(),
            meta: String::new(),
            quality,
            playable: !url.is_empty() && !url.starts_with("magnet:"),
            url: url.to_string(),
            headers: None,
            binge_group: None,
            sub_hash: None,
            sub_size: None,
            sub_filename: None,
        }
    }

    #[test]
    fn magnet_only_stream_is_listed_but_not_playable() {
        let group = StreamGroupDto {
            search_gen: 1,
            order: 0,
            addon_id: "a".to_string(),
            addon_name: "Alpha".to_string(),
            streams: vec![
                StreamDto {
                    name: Some("Torrent".to_string()),
                    title: None,
                    description: None,
                    url: None,
                    info_hash: Some("ABCDEF".to_string()),
                    behavior_hints: None,
                },
                StreamDto {
                    name: Some("Direkte".to_string()),
                    title: None,
                    description: None,
                    url: Some("https://a/1".to_string()),
                    info_hash: None,
                    behavior_hints: None,
                },
            ],
        };
        let list = stream_choices(&group);
        assert_eq!(list.len(), 2);
        assert!(!list[0].playable);
        assert_eq!(list[0].url, "magnet:?xt=urn:btih:ABCDEF");
        assert!(list[1].playable);
    }

    #[test]
    fn sizes_are_read_from_gb_and_mb_text() {
        assert!((stream_size_gb("📦 2.74 GB · 🇬🇧 English") - 2.74).abs() < 1e-9);
        assert!((stream_size_gb("1.5 GiB") - 1.5).abs() < 1e-9);
        assert!((stream_size_gb("700 MB") - 700.0 / 1024.0).abs() < 1e-9);
        assert_eq!(stream_size_gb("1080p web-dl"), 0.0);
        assert_eq!(stream_size_gb("1500 GB"), 0.0);
    }

    #[test]
    fn dedup_key_uses_hash_then_url_then_name() {
        let m1 = choice("a", "1080p", "One", "", "magnet:?xt=urn:btih:AbCdEf&dn=one");
        let m2 = choice("b", "1080p", "Two", "", "magnet:?xt=urn:btih:abcdef");
        assert_eq!(magnet_info_hash(&m1.url), Some("AbCdEf"));
        assert_eq!(stream_dedup_key(&m1), "btih:abcdef");
        assert_eq!(stream_dedup_key(&m2), "btih:abcdef");
        let u1 = choice("a", "1080p", "One", "", "https://CDN/a");
        let u2 = choice("b", "1080p", "Two", "", "https://cdn/a");
        assert_eq!(stream_dedup_key(&u1), stream_dedup_key(&u2));
        let n1 = choice("a", "1080p", "Uden link", "", "");
        let n2 = choice("b", "1080p", "uden link", "", "");
        assert_eq!(stream_dedup_key(&n1), "name:alpha|uden link");
        assert_eq!(stream_dedup_key(&n1), stream_dedup_key(&n2));
    }

    #[test]
    fn score_prefers_binge_then_cached_danish_direct_and_size() {
        let plain = choice("a", "1080p", "Film", "", "https://a/1");
        let mut cached = choice("a", "1080p", "Film", "[Cached]", "https://a/2");
        cached.binge_group = Some("grp-1".to_string());
        let dansk = choice("a", "1080p", "Film", "Dansk tale", "https://a/3");
        assert!(stream_score(&cached, Some("grp-1")) > stream_score(&cached, Some("grp-2")));
        assert!(stream_score(&cached, Some("grp-1")) > stream_score(&dansk, Some("grp-1")));
        assert!(stream_score(&dansk, None) > stream_score(&plain, None));
        let big = choice("a", "1080p", "Film 20 GB", "", "https://a/4");
        let small = choice("a", "1080p", "Film 2 GB", "", "https://a/5");
        assert!(stream_score(&big, None) > stream_score(&small, None));
        let magnet = choice("a", "1080p", "Film", "", "magnet:?xt=urn:btih:aa");
        assert!(stream_score(&plain, None) > stream_score(&magnet, None));
        // Whole words only: "individual" must not count as "dual" audio.
        let individual = choice("a", "1080p", "Individual", "", "https://a/6");
        assert_eq!(stream_score(&individual, None), stream_score(&plain, None));
    }

    #[test]
    fn sorting_puts_best_quality_first_and_keeps_addon_order_on_ties() {
        let mut s0 = choice("a", "720p", "A", "", "https://a/1");
        let mut s1 = choice("a", "4K", "B", "", "https://a/2");
        let mut s2 = choice("a", "1080p", "C", "", "https://a/3");
        let mut s3 = choice("a", "1080p", "D", "", "https://a/4");
        s0.addon_order = 3;
        s1.addon_order = 0;
        s2.addon_order = 2;
        s3.addon_order = 1;
        let mut list = vec![s0, s1, s2, s3];
        sort_stream_choices(&mut list, None);
        assert_eq!(
            list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            vec!["B", "D", "C", "A"]
        );
        assert!(stream_quality_rank("4K") < stream_quality_rank("1080p"));
        assert_eq!(
            stream_quality_rank("ukendt"),
            stream_quality_rank("other")
        );
    }

    #[test]
    fn extend_skips_duplicates_and_sorts_new_streams_in() {
        let mut list = vec![choice("a", "1080p", "One", "", "https://a/1")];
        extend_stream_choices(
            &mut list,
            vec![
                choice("b", "1080p", "Kopi", "", "https://A/1"),
                choice("b", "720p", "Lavere", "", "https://b/2"),
                choice("b", "4K", "Bedste", "", "https://b/3"),
                choice("c", "1080p", "Magnet", "", "magnet:?xt=urn:btih:ff"),
                choice("c", "1080p", "Magnet kopi", "", "magnet:?xt=urn:btih:FF"),
            ],
            None,
        );
        assert_eq!(
            list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            vec!["Bedste", "One", "Magnet", "Lavere"]
        );
    }
}
