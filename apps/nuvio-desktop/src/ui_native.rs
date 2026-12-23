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
    pub fn install_subclass(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn install_shell_hook(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn hook_bar_window(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn set_bar_height(_h: u32) {}
    pub fn release_bar() {}
    pub fn hook_banner_window(_hwnd: Hwnd, _tx: super::UiSender) {}
    pub fn set_banner_region(_w: u32, _h: u32, _radius: u32) {}
    pub fn set_banner_rect(_x: i32, _y: i32, _w: u32, _h: u32) {}
    pub fn release_banner() {}
    pub fn hook_child_windows(_parent: Hwnd, _tx: super::UiSender) {}
    pub fn set_player_active(_on: bool) {}
    pub fn set_bar_menu_open(_on: bool) {}
    pub fn set_tray_enabled(_hwnd: Hwnd, on: bool) -> bool { !on }
    pub fn set_close_to_tray(_on: bool) {}
    pub fn set_tray_lang(_en: bool) {}
    pub fn tray_remove(_hwnd: Hwnd) {}
    pub fn hide_main(_hwnd: Hwnd) {}
    pub fn show_and_focus(_hwnd: Hwnd) {}
    pub fn release_subclass() {}
    pub fn client_geometry(_hwnd: Hwnd) -> Option<(i32, i32, u32, u32)> {
        None
    }
    pub fn cursor_pos() -> (i32, i32) {
        (0, 0)
    }
    pub fn main_visible(_hwnd: Hwnd) -> bool {
        true
    }
    pub fn app_is_active(_hwnd: Hwnd) -> bool {
        true
    }
    pub fn local_date() -> Option<(i32, i32, i32)> {
        None
    }
    pub fn local_date_at(ms: i64) -> Option<(i32, i32, i32)> {
        Some(super::civil_from_days(
            ms.div_euclid(super::CALENDAR_DAY_MS),
        ))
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

/// Auto Sync: the viewer reacts a little after the line starts, so the chosen
/// subtitle line is aligned 300 ms before the captured time (same as the
/// official Nuvio player).
const SUB_AUTO_SYNC_COMPENSATION_MS: i64 = 300;
const SUB_SYNC_NEAREST_MAX: usize = 5;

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
// Next-episode stream events use their own generation range so they never
// collide with the streams page search (which counts from 0).
const NEXT_SEARCH_GEN_BASE: u64 = 1 << 40;

#[derive(Clone, Copy, Debug)]
pub(crate) enum VideoAction {
    TogglePause,
    SeekRelative(f64),
    VolumeDelta(f64),
    ToggleFullscreen,
    ShowBar,
    Mute,
    NextEpisode,
    DismissNext,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum NavAction {
    Back,
    Forward,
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
    SubtitlePicked(String),
    SpeedPicked(String),
    SubDelay(i64),
    SubDelayReset,
    SyncReload,
    SyncCapture,
    SyncCuePicked(String),
    ToggleFullscreen,
    ToggleMaximize,
    NextEpisode,
    Close,
}

enum Msg {
    Auth(Result<crate::AuthStatusResponse, String>),
    SignOut(Result<(), String>),
    ServerSaved(Result<(), String>),
    HomeAck(Result<crate::HomeCatalogStartAck, String>),
    Calendar {
        run_id: u64,
        result: Result<crate::CalendarPayload, String>,
    },
    SearchAck { seq: u64, result: Result<usize, String> },
    Detail(String, String, Result<Value, String>),
    EpisodeOverviews {
        content_id: String,
        season: i32,
        texts: Vec<String>,
    },
    StreamAck { search_gen: u64, result: Result<usize, String> },
    NextStreamAck { search_gen: u64, result: Result<usize, String> },
    NextEp {
        content_id: String,
        season: i32,
        episode: i32,
        result: Result<Value, String>,
    },
    WatchedKeys(Result<Vec<String>, String>),
    WatchedToggled(Result<bool, String>),
    FloppyConnected(Result<FloppyConnectionSummary, String>),
    FloppySynced(Result<crate::floppy::FloppySyncSummary, String>),
    FloppyDiag(u64, Result<FloppyConnectionSummary, String>),
    LibraryPulled(Result<Vec<Value>, String>),
    LibraryToggled(Result<bool, String>),
    Addons(Result<Vec<crate::StoredAddon>, String>),
    AddonAdded(Result<Vec<crate::StoredAddon>, String>),
    AddonSubs(Result<Vec<AddonSubDto>, String>),
    SubtitleCues { generation: u64, result: Result<Vec<crate::player_assets::SubtitleCueItem>, String> },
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

#[derive(Deserialize, Clone)]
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
}

// ---------------------------------------------------------------------------
// Controller data
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PlayTarget {
    content_id: String,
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

#[derive(Clone)]
struct FloppyPlaySession {
    target: FloppyTarget,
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
    provider: String,
    name: String,
    detail: String,
    meta: String,
    quality: &'static str,
    playable: bool,
    url: String,
    headers: Option<HashMap<String, String>>,
    binge_group: Option<String>,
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
        _ => None,
    };
    if let Some(da) = exact {
        return da.to_string();
    }
    if m.to_lowercase().starts_with("password is known to be weak") {
        return "Adgangskoden er for svag. Vælg en stærkere adgangskode.".to_string();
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
    ico.set_chevron_left(svg(include_bytes!("../ui-native/icons/chevron-left.svg")));
    ico.set_chevron_right(svg(include_bytes!("../ui-native/icons/chevron-right.svg")));
    ico.set_settings(svg(include_bytes!("../ui-native/icons/settings.svg")));
    ico.set_logout(svg(include_bytes!("../ui-native/icons/logout.svg")));
    ico.set_login(svg(include_bytes!("../ui-native/icons/login.svg")));
    ico.set_play(svg(include_bytes!("../ui-native/icons/play.svg")));
    ico.set_play_light(svg(include_bytes!("../ui-native/icons/play-light.svg")));
    ico.set_pause(svg(include_bytes!("../ui-native/icons/pause.svg")));
    ico.set_volume(svg(include_bytes!("../ui-native/icons/volume.svg")));
    ico.set_audio(svg(include_bytes!("../ui-native/icons/audio.svg")));
    ico.set_subtitles(svg(include_bytes!("../ui-native/icons/subtitles.svg")));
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

/// FNV-1a step for the cheap content signatures of the player menu models.
fn fnv1a(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

/// Hashes the track fields that the player menu shows.
fn fnv_tracks(h: &mut u64, tracks: &[TrackDto]) {
    for t in tracks {
        fnv1a(h, &t.id.to_le_bytes());
        fnv1a(h, t.title.as_bytes());
        fnv1a(h, t.lang.as_bytes());
        fnv1a(h, &[t.selected as u8, t.external as u8]);
    }
}

fn progress_key_for(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}_s{s}e{e}"),
        _ => content_id.to_string(),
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

/// Splits the raw stream lines into the long text lines (title, file name)
/// and the short info lines marked with an emoji (size, language).
fn split_stream_detail(parts: &[String]) -> (String, String) {
    let is_meta = |l: &str| {
        l.chars()
            .next()
            .is_some_and(|c| !c.is_ascii() && !c.is_alphanumeric())
            && l.chars().count() <= 32
    };
    let lines: Vec<&str> = parts
        .iter()
        .flat_map(|p| p.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let all_meta = lines.iter().all(|l| is_meta(l));
    let body: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| all_meta || !is_meta(l))
        .collect();
    let meta: Vec<&str> = if all_meta {
        Vec::new()
    } else {
        lines.iter().copied().filter(|l| is_meta(l)).collect()
    };
    (body.join("\n"), meta.join(" · "))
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
        let playable = !url.is_empty();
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
        out.push(StreamChoice {
            provider: group.addon_name.clone(),
            name,
            detail,
            meta,
            quality,
            playable,
            url,
            headers,
            binge_group,
        });
    }
    out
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

/// Responsive bar scale: `(k, pad, compact)` from the logical client width,
/// with the same breakpoints as the official player's layout tiers.
fn bar_tier(log_cw: f32) -> (f32, f32, bool) {
    if log_cw >= 1440.0 {
        (1.12, 28.0, false)
    } else if log_cw >= 1024.0 {
        (1.0, 24.0, false)
    } else if log_cw >= 900.0 {
        (0.92, 20.0, false)
    } else {
        (0.86, 14.0, true)
    }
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
    l.set_back(t("Tilbage", "Back"));
    l.set_loading(t("Indlæser…", "Loading…"));
    l.set_episodes(t("Afsnit", "Episodes"));
    l.set_no_episodes(t("Ingen afsnit fundet.", "No episodes found."));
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
    l.set_buffer_readahead(t("Forspring", "Read-ahead"));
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
        "Synkroniser set-status og fortsæt-positioner med din Floppy-server. Brug et app-token fra Floppy under Indstillinger → Integrationer.",
        "Sync watched state and resume positions with your Floppy server. Use an app token from Floppy under Settings → Integrations.",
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
}

/// Window title of the player bar (shown in Alt+Tab and the taskbar).
fn player_window_title(en: bool) -> SharedString {
    shared(if en {
        "Nuvio Player Controls"
    } else {
        "Nuvio-afspiller"
    })
}

fn player_labels(en: bool) -> PlayerLabels {
    let t = |da: &str, en_txt: &str| -> SharedString {
        SharedString::from(if en { en_txt } else { da }.to_string())
    };
    PlayerLabels {
        audio: t("Lyd", "Audio"),
        subtitles: t("Undertekster", "Subtitles"),
        audio_title: t("Lydspor", "Audio tracks"),
        subtitles_title: t("Undertekster", "Subtitles"),
        speed_title: t("Afspilningshastighed", "Playback speed"),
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
    // login page messages (re-rendered when the language changes)
    login_error_src: Option<LoginErr>,
    login_status_src: Option<LoginStatus>,
    // home
    home_sections: HashMap<String, SectionDto>,
    home_loading: bool,
    home_loaded: bool,
    home_status: String,
    /// Resolved Home layout (Settings → Home), from the backend payload.
    home_continue_visible: bool,
    home_continue_index: i32,
    home_all_hidden: bool,
    home_grid: CardGrid,
    has_enabled_addons: bool,
    previews: HashMap<String, MetaDto>,
    cw_cards: BTreeMap<usize, CwCardDto>,
    cw_by_key: HashMap<String, usize>,
    cw_model: Rc<VecModel<ContinueItem>>,
    cw_items: Vec<ContinueItem>,
    cw_urls: Vec<Option<String>>,
    /// Generation of the newest Continue-watching refresh.
    cw_gen: u64,
    /// True while the newest refresh has not delivered a card yet.
    cw_pending: bool,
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
    /// Indstillinger → Kalender: include in-progress/Continue series and
    /// Library series. Saved in `DesktopSettings`.
    calendar_include_watching: bool,
    calendar_include_library: bool,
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
    // app update (GitHub releases)
    update_info: Option<crate::updater::AppUpdateInfo>,
    update_checking: bool,
    update_busy: bool,
    update_progress: f32,
    update_error: Option<String>,
    update_dismissed: bool,
    // detail
    detail: Option<DetailData>,
    detail_req: Option<(String, String)>,
    detail_busy: bool,
    detail_status: String,
    detail_season: usize,
    detail_episodes: Vec<EpisodeData>,
    episodes_model: Rc<VecModel<EpisodeItem>>,
    episodes_items: Vec<EpisodeItem>,
    detail_backdrop_url: Option<String>,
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
    player_audio: Vec<TrackDto>,
    player_subs: Vec<TrackDto>,
    external_sub_selected: Option<usize>,
    addon_subs: Vec<AddonSubDto>,
    player_menu: i32,
    sub_delay_ms: i64,
    // Signatures of the player menu models (see sync_bar_models)
    audio_sig: u64,
    subs_sig: u64,
    speed_sig: u64,
    // Auto Sync state for the subtitle menu
    sync_gen: u64,
    sync_for: Option<usize>,
    sync_loading: bool,
    sync_error: bool,
    sync_captured_ms: Option<i64>,
    sync_cues: Vec<crate::player_assets::SubtitleCueItem>,
    bar_visible: bool,
    last_activity_seen: u64,
    last_cursor_pos: (i32, i32),
    last_bar_geom: (i32, i32, u32, u32),
    last_pos_secs: u64,
    last_dur_secs: u64,
    // next episode button + card
    next_ep: Option<PlayTarget>,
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

    fn send(&self, msg: Msg) -> Result<(), std::sync::mpsc::SendError<Msg>> {
        let result = self.inner.send(msg);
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
    format!(
        "cw|{}|{}|{}|{}",
        card.content_id,
        card.video_id,
        card.season.map(|v| v.to_string()).unwrap_or_default(),
        card.episode.map(|v| v.to_string()).unwrap_or_default()
    )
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
        self.render_floppy_status();
        self.refresh_update_ui();
    }

    // ----- images -----

    fn image_for(&mut self, url: Option<&str>, max_w: u32) -> Image {
        let Some(u) = url.map(str::trim).filter(|u| !u.is_empty()) else {
            return Image::default();
        };
        let frame = self.frame;
        if let Some(entry) = self.images.get_mut(u) {
            entry.last_used = frame;
            return entry.image.clone();
        }
        self.images.insert(
            u.to_string(),
            ImgEntry {
                state: 0,
                image: Image::default(),
                last_used: frame,
            },
        );
        self.pending_images.push_back((u.to_string(), max_w));
        Image::default()
    }

    fn pump_images(&mut self) {
        while self.loading_images < 6 && !self.pending_images.is_empty() {
            let (url, max_w) = self.pending_images.pop_front().expect("pending image");
            let already = self
                .images
                .get(&url)
                .map(|e| e.state != 0)
                .unwrap_or(false);
            if already {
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
                self.home_grid.apply_image(url, &image);
                self.search_grid.apply_image(url, &image);
                self.library_grid.apply_image(url, &image);
                // continue watching row
                for (i, u) in self.cw_urls.iter().enumerate() {
                    if u.as_deref() == Some(url)
                        && let Some(item) = self.cw_items.get_mut(i)
                    {
                        item.image = image.clone();
                        self.cw_model.set_row_data(i, item.clone());
                    }
                }
                for (i, u) in self.home_cw_urls.iter().enumerate() {
                    if u.as_deref() == Some(url)
                        && let Some(item) = self.home_cw_items.get_mut(i)
                    {
                        item.image = image.clone();
                        self.home_cw_model.set_row_data(i, item.clone());
                    }
                }
                // calendar episode posters
                for (i, u) in self.calendar_urls.iter().enumerate() {
                    if u.as_deref() == Some(url)
                        && let Some(item) = self.calendar_items.get_mut(i)
                    {
                        item.image = image.clone();
                        item.has_image = true;
                        self.calendar_episode_model.set_row_data(i, item.clone());
                    }
                }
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
                // detail backdrop
                if self.detail_backdrop_url.as_deref() == Some(url) {
                    self.app.set_detail_backdrop(image.clone());
                }
                // next-episode card thumbnail
                if self.next_thumb_url.as_deref() == Some(url) {
                    self.banner.set_thumb(image.clone());
                }
                // episode thumbnails
                for (i, ep) in self.detail_episodes.iter().enumerate() {
                    if ep.thumb.as_deref() == Some(url)
                        && let Some(item) = self.episodes_items.get_mut(i)
                    {
                        item.image = image.clone();
                        self.episodes_model.set_row_data(i, item.clone());
                    }
                }
                // addon logos: rebuild the row once the logo image is ready
                if self.addon_logos.iter().any(|u| u.as_deref() == Some(url)) {
                    self.rebuild_addons();
                }
                // evict least recently used images when the cache gets big
                if self.images.len() > 360 {
                    let mut ready: Vec<(String, u64)> = self
                        .images
                        .iter()
                        .filter(|(_, e)| e.state == 2 || e.state == 3)
                        .map(|(k, e)| (k.clone(), e.last_used))
                        .collect();
                    ready.sort_by_key(|(_, f)| *f);
                    let remove = self.images.len().saturating_sub(300);
                    for (k, _) in ready.into_iter().take(remove) {
                        self.images.remove(&k);
                    }
                }
            }
            None => {
                if let Some(entry) = self.images.get_mut(url) {
                    entry.state = 3;
                }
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

    fn rebuild_home(&mut self) {
        let mut sections: Vec<SectionDto> = self.home_sections.values().cloned().collect();
        sections.sort_by_key(|s| s.order);
        let mut list = Vec::new();
        for sec in &sections {
            self.insert_previews(sec);
            let mut items = Vec::new();
            let mut urls = Vec::new();
            for item in &sec.items {
                let mt = if item.media_type.is_empty() {
                    sec.media_type.clone()
                } else {
                    item.media_type.clone()
                };
                let poster = url_opt(&item.poster);
                let image = self.image_for(poster.as_deref(), 300);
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
                });
                urls.push(poster);
            }
            list.push((self.home_section_title(sec), sec.addon_name.clone(), items, urls));
        }
        self.home_grid.set_sections(list);
        self.refresh_home_order();
    }

    fn rebuild_cw(&mut self) {
        let cards: Vec<CwCardDto> = self.cw_cards.values().cloned().collect();
        let mut items = Vec::new();
        let mut urls = Vec::new();
        self.cw_by_key.clear();
        for (idx, card) in cards.iter().enumerate() {
            let key = cw_key(card);
            self.cw_by_key.insert(key.clone(), *self.cw_cards.keys().nth(idx).unwrap_or(&idx));
            // Landscape artwork first: episode thumb and backdrop are 16:9,
            // the poster is only a last resort for the landscape card.
            let img_url = url_opt(&card.artwork)
                .or_else(|| url_opt(&card.background))
                .or_else(|| url_opt(&card.poster));
            let image = self.image_for(img_url.as_deref(), 500);
            let code = match (card.season, card.episode) {
                (Some(s), Some(e)) => format!("S{s}E{e}"),
                _ => String::new(),
            };
            let episode = card.episode_title.as_deref().map(str::trim).unwrap_or("");
            let (progress, badge) = match card.kind.as_str() {
                "next" => (0.0, self.t("Næste", "Next")),
                "done" => (0.0, self.t("Set", "Watched")),
                _ => (
                    card.progress_percent as f32 / 100.0,
                    format!("{}%", card.progress_percent),
                ),
            };
            items.push(ContinueItem {
                key: shared(&key),
                code: shared(&code),
                title: shared(&card.title),
                episode: shared(episode),
                image,
                progress,
                badge: shared(&badge),
            });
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

    fn refresh_cw(&mut self) {
        // Each refresh gets its own generation. The old cards stay visible until
        // the first item of this generation arrives; items from older refreshes
        // that are still in flight are ignored, so they can never wipe or mix
        // into the fresh list.
        self.cw_gen = self.cw_gen.wrapping_add(1);
        self.cw_pending = true;
        self.update_continue_flags();
        let run_id = self.cw_gen;
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        self.rt.spawn(async move {
            let _ = crate::start_continue_watching(app, state, run_id).await;
        });
    }

    /// Clears the Continue-watching cards and cancels any in-flight refresh.
    fn clear_cw(&mut self) {
        self.cw_gen = self.cw_gen.wrapping_add(1);
        self.cw_pending = false;
        self.cw_cards.clear();
        self.rebuild_cw();
    }

    /// Loading/empty state for the dedicated Continue page. Old cards stay
    /// visible during a refresh, so the spinner only shows when there are none.
    fn update_continue_flags(&mut self) {
        let empty = self.cw_cards.is_empty();
        self.app.set_continue_loading(self.cw_pending && empty);
        self.app.set_continue_empty(!self.cw_pending && empty);
    }

    fn update_home_flags(&mut self) {
        let cw_shown = self.home_continue_visible && !self.cw_cards.is_empty();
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
                    "Alt på Hjem er skjult. Slå sektioner til under Indstillinger → Hjem.",
                    "Everything on Home is hidden. Turn sections on in Settings → Home.",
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
            self.home_grid.clear();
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
            self.rt.spawn(async move {
                let res = crate::start_home_catalogs(app, state, force_arg).await;
                let _ = tx.send(Msg::HomeAck(res));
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
        if let Ok(item) = serde_json::from_value::<CwItemDto>(payload) {
            if item.run_id != self.cw_gen {
                return;
            }
            if self.cw_pending {
                // First card of this refresh replaces the old list.
                self.cw_cards.clear();
                self.cw_pending = false;
            }
            self.cw_cards.insert(item.order, item.card);
            self.rebuild_cw();
            self.update_home_flags();
        }
    }

    fn on_cw_done(&mut self, payload: Value) {
        let Ok(done) = serde_json::from_value::<CwDoneDto>(payload) else {
            return;
        };
        if done.run_id != self.cw_gen || !self.cw_pending {
            return;
        }
        // The refresh finished without a single card (no unfinished entries).
        self.cw_pending = false;
        self.cw_cards.clear();
        self.rebuild_cw();
        self.update_home_flags();
        if self.page == PAGE_CALENDAR {
            self.refresh_calendar(false);
        }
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
                "Både Igangværende og Bibliotek er slået fra. Slå mindst én til under Indstillinger → Kalender.",
                "Both In progress and Library are turned off. Turn at least one on in Settings → Calendar.",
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
                "Kunne ikke hente udsendelsesdatoer for dine serier. Tjek internetforbindelsen og dine addons, og prøv igen.",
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

    // ----- app update (GitHub releases) -----

    fn spawn_update_check(&mut self) {
        if self.update_checking || self.update_busy {
            return;
        }
        self.update_checking = true;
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
            Err(e) => self.update_error = Some(e),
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
        self.home_sections.clear();
        self.home_loading = false;
        self.home_loaded = false;
        self.home_status.clear();
        self.home_grid.clear();
        self.clear_cw();
        self.clear_calendar();
        let cal_settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        self.apply_calendar_settings(&cal_settings);
        self.search_grid.clear();
        self.search_live.clear();
        self.library_items.clear();
        self.library_ids.clear();
        self.library_grid.clear();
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
        self.app.set_account_connected(false);
        self.app.set_account_server(shared(""));
        self.app.set_account_label(shared(""));
        self.app.set_account_text(shared(""));
        self.floppy_play = None;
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
                    self.update_account_label();
                    self.app.set_account_lang(shared(if self.lang_en { "en" } else { "da" }));
                    // The active profile may have its own Floppy settings.
                    self.floppy_last_auto_ms = 0;
                    self.floppy_syncing = false;
                    self.app.set_floppy_busy(false);
                    let floppy_ok =
                        crate::floppy::floppy_enabled(&crate::bridge::state_ref().kv);
                    self.app.set_floppy_connected(floppy_ok);
                    self.floppy_status_src = None;
                    self.floppy_conn_diag = None;
                    self.floppy_diag_gen = self.floppy_diag_gen.wrapping_add(1);
                    self.render_floppy_status();
                    if st.signed_in
                        && let Some(uid) = st.user_id.as_deref()
                    {
                        let state = crate::bridge::state_ref();
                        crate::ensure_sync_account(&state.kv, uid);
                    }
                    // The active profile may have its own Kalender sources.
                    let cal_settings =
                        crate::load_settings_inner(&crate::bridge::state_ref().kv);
                    self.apply_calendar_settings(&cal_settings);
                    self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
                    self.clear_calendar();
                    self.enter_page(PAGE_HOME);
                    if !self.home_loading {
                        self.load_home(false);
                    }
                    self.spawn_load_watched();
                    self.load_library();
                    if st.signed_in {
                        let state = crate::bridge::app_state();
                        if let Ok(list) = crate::list_addons(state) {
                            self.set_addons(list);
                        }
                        self.spawn_cloud_addons_pull();
                    }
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
        }
    }

    fn spawn_load_watched(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::list_watched_keys(state).await;
            let _ = tx.send(Msg::WatchedKeys(res));
        });
    }

    fn spawn_cloud_addons_pull(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(Some(list)) = crate::sync_addons_from_cloud(state).await {
                let _ = tx.send(Msg::Addons(Ok(list)));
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
                self.apply_detail_season();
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
        self.search_grid.clear();
        self.search_live.clear();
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
        self.search_grid.clear();
        self.search_live.clear();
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
        let mut items = Vec::new();
        let mut urls = Vec::new();
        for item in &sec.items {
            let mt = if item.media_type.is_empty() {
                sec.media_type.clone()
            } else {
                item.media_type.clone()
            };
            let poster = url_opt(&item.poster);
            let image = self.image_for(poster.as_deref(), 300);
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
            });
            urls.push(poster);
        }
        let subtitle = sec.addon_name.clone();
        let raw_title = sec.title.clone();
        let (base_raw, type_label) = if let Some(base) = raw_title
            .strip_suffix(" - Filmes")
            .or_else(|| raw_title.strip_suffix(" - Movies"))
        {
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
        self.search_grid.clear();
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
    }

    fn load_library(&mut self) {
        self.load_library_local();
        self.library_loading = true;
        self.library_status.clear();
        self.app.set_library_loading(true);
        self.app.set_library_status(shared(""));
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::pull_account_library(state).await;
            let _ = tx.send(Msg::LibraryPulled(res));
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

    fn rebuild_library(&mut self) {
        let items = self.library_items.clone();
        let mut movies = Vec::new();
        let mut movie_urls = Vec::new();
        let mut series = Vec::new();
        let mut series_urls = Vec::new();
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
            let poster = item
                .get("poster")
                .or_else(|| item.get("poster_url"))
                .or_else(|| item.get("image"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty());
            let image = self.image_for(poster.as_deref(), 300);
            let is_series = ctype == "series" || ctype == "tv";
            let watched = self.card_watched(&id);
            let card = CardItem {
                key: shared(&format!(
                    "m|{}|{}",
                    if is_series { "series" } else { "movie" },
                    id
                )),
                title: shared(&title),
                caption: SharedString::default(),
                image,
                progress: 0.0,
                badge: SharedString::default(),
                watched,
            };
            if is_series {
                series.push(card);
                series_urls.push(poster);
            } else {
                movies.push(card);
                movie_urls.push(poster);
            }
        }
        let mut list = Vec::new();
        if !movies.is_empty() {
            list.push((self.t("Film", "Movies"), String::new(), movies, movie_urls));
        }
        if !series.is_empty() {
            list.push((self.t("Serier", "Series"), String::new(), series, series_urls));
        }
        self.library_grid.set_sections(list);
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
    }

    fn open_detail(&mut self, media_type: &str, id: &str) {
        let media_type = if media_type.is_empty() {
            "movie".to_string()
        } else {
            media_type.to_string()
        };
        let id = id.to_string();
        self.detail = None;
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
        let image = self.image_for(backdrop_url.as_deref(), 1000);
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
        let seasons = parse_episode_groups(id, &videos);
        let is_series = meta_type != "movie" || !seasons.is_empty();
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
        let labels: Vec<SharedString> = data
            .seasons
            .iter()
            .map(|s| shared(&self.season_label(s.number)))
            .collect();
        self.app
            .set_detail_seasons(model_rc(labels));
        self.detail_season = 0;
        self.app.set_detail_season_index(0);
        self.detail = Some(data);
        self.apply_detail_season();
        self.refresh_detail_flags();
    }

    fn season_label(&self, number: i32) -> String {
        if number == 0 {
            self.t("Ekstra", "Specials")
        } else {
            format!("{} {}", self.t("Sæson", "Season"), number)
        }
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
        let Some(season) = season else {
            self.detail_episodes.clear();
            self.episodes_items.clear();
            self.episodes_model.set_vec(Vec::new());
            self.app.set_detail_episodes_loading(false);
            return;
        };
        let mut items = Vec::new();
        for ep in &season.episodes {
            let image = self.image_for(ep.thumb.as_deref(), 300);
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

    fn detail_play(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        if d.is_series {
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
            if chosen.is_none() {
                chosen = d
                    .seasons
                    .iter()
                    .flat_map(|s| s.episodes.iter())
                    .next()
                    .cloned();
            }
            match chosen {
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

    fn toggle_detail_library(&mut self) {
        let Some(d) = self.detail.clone() else {
            return;
        };
        let preview = self
            .previews
            .get(&format!("{}|{}", d.media_type, d.content_id))
            .cloned();
        let mut item = serde_json::json!({
            "content_id": d.content_id,
            "content_type": d.media_type,
            "title": d.title,
            "name": d.title,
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
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::toggle_library_item(state, item).await;
            let _ = tx.send(Msg::LibraryToggled(res));
        });
    }

    fn on_library_toggled(&mut self, res: Result<bool, String>) {
        match res {
            Ok(added) => {
                let id = self.detail.as_ref().map(|d| d.content_id.clone());
                if let Some(id) = id {
                    if added {
                        self.library_ids.insert(id);
                    } else {
                        self.library_ids.remove(&id);
                    }
                }
                self.load_library_local();
                self.refresh_detail_flags();
            }
            Err(e) => {
                self.detail_status = self.err(&e);
                self.app.set_detail_status(shared(&self.detail_status));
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
        self.rebuild_streams_model();
        self.streams_dirty = false;
        self.streams_loading = loading;
        self.streams_status.clear();
        self.streams_ctx = Some(target.clone());
        self.streams_from_detail = self.page == PAGE_DETAIL;
        self.streams_from_page = self.page;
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
                },
            )
            .await
            .map(|a| a.total);
            let _ = tx.send(Msg::StreamAck { search_gen, result: res });
        });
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
        let all = format!("{} {}", self.t("Alle", "All"), self.streams.len());
        let mut cats = vec![StreamCat {
            key: shared(""),
            text: shared(&all),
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
                rows.push(StreamItem {
                    index: i as i32,
                    provider: shared(&s.provider),
                    name: shared(&s.name),
                    detail: shared(&s.detail),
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
                text: shared(&format!("{} {}", q_label, n)),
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
        self.streams_cats_model.set_vec(cats);
        self.streams_model.set_vec(items);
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
            self.next_candidates.extend(stream_choices(&group));
            if self.pick_next_stream().is_some() {
                self.decide_next_episode(false);
            }
            return;
        }
        if group.search_gen != self.streams_gen || self.page != PAGE_STREAMS {
            return;
        }
        self.streams.extend(stream_choices(&group));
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
        if names.is_empty() {
            self.streams_status.clear();
        } else {
            self.streams_status = format!(
                "{}: {}",
                self.t("Scrapere", "Scrapers"),
                names.join(", ")
            );
        }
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

    fn build_sub_model(&self) -> ModelRc<TrackItem> {
        let mut items: Vec<TrackItem> = Vec::new();
        let any_builtin_selected = self.player_subs.iter().any(|t| t.selected && !t.external);
        items.push(TrackItem {
            id: shared("-1"),
            label: shared(&self.t("Fra", "Off")),
            selected: !any_builtin_selected && self.external_sub_selected.is_none(),
        });
        for (i, t) in self.player_subs.iter().enumerate() {
            if t.external {
                continue;
            }
            items.push(TrackItem {
                id: shared(&t.id.to_string()),
                label: shared(&self.track_label(t, i)),
                selected: t.selected,
            });
        }
        for (i, s) in self.addon_subs.iter().enumerate() {
            let lang = s.lang.trim();
            let name = s
                .addon_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("Addon");
            let label = if lang.is_empty() {
                name.to_string()
            } else {
                format!("{} · {}", lang.to_uppercase(), name)
            };
            items.push(TrackItem {
                id: shared(&format!("addon:{i}")),
                label: shared(&label),
                selected: self.external_sub_selected == Some(i) && !any_builtin_selected,
            });
        }
        model_rc(items)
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
        fnv_tracks(&mut h, &self.player_subs);
        for s in &self.addon_subs {
            fnv1a(&mut h, s.url.as_bytes());
            fnv1a(&mut h, s.lang.as_bytes());
            if let Some(name) = s.addon_name.as_deref() {
                fnv1a(&mut h, name.as_bytes());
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

    fn sync_bar_models(&mut self) {
        let sig = self.audio_model_sig();
        if sig != self.audio_sig {
            self.audio_sig = sig;
            self.bar.set_audio_tracks(self.build_audio_model());
        }
        let sig = self.subs_model_sig();
        if sig != self.subs_sig {
            self.subs_sig = sig;
            self.bar.set_subtitle_tracks(self.build_sub_model());
        }
        let sig = self.speed_model_sig();
        if sig != self.speed_sig {
            self.speed_sig = sig;
            self.bar.set_speed_options(self.build_speed_model());
        }
    }

    fn start_play(&mut self, target: PlayTarget, choice: StreamChoice) {
        let switching = self.player_active;
        // Switching episodes while the player is open: finish the old Floppy
        // playback session and drop the old mpv child hooks before
        // `player_play_native` destroys that child window.
        if switching {
            self.floppy_finish_playback();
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
        let start = target.start_secs.filter(|v| *v > 1.0);
        let res = crate::player_play_native(
            choice.url.clone(),
            choice.headers.clone(),
            start,
            false,
            None,
            self.main_hwnd,
            video_w,
            video_h,
        );
        match res {
            Ok(mode) if mode.starts_with("embedded") => {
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
                self.external_sub_selected = None;
                self.sub_delay_ms = 0;
                self.bar.set_sub_delay_text(shared("0.0 s"));
                self.reset_sub_sync();
                self.player_menu = 0;
                self.bar_visible = false;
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
                self.bar.set_speed_text(shared("1x"));
                self.sync_bar_models();
                self.bar.set_menu(0);
                self.bar.set_dragging(false);
                self.bar.set_drag_fraction(0.0);
                self.last_pos_secs = self.player_pos.max(0.0) as u64;
                self.last_dur_secs = 0;
                self.current_binge_group = choice.binge_group.clone();
                self.init_next_episode(&target);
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
                let (mt, id, url) = (
                    target.media_type.clone(),
                    target.video_id.clone(),
                    choice.url.clone(),
                );
                self.rt.spawn(async move {
                    let res = crate::player_fetch_addon_subtitles(state, mt, id, Some(url))
                        .await
                        .map(|list| {
                            list.into_iter()
                                .map(|s| AddonSubDto {
                                    url: s.url,
                                    lang: s.lang,
                                    addon_name: s.addon_name,
                                })
                                .collect::<Vec<_>>()
                        });
                    let _ = tx.send(Msg::AddonSubs(res));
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
        let speed_text = fmt_speed(self.player_speed);
        if self.bar.get_speed_text().as_str() != speed_text.as_str() {
            self.bar.set_speed_text(shared(&speed_text));
        }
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
        self.player_pos = st.position_secs.max(0.0);
        self.player_buffered = st.buffered_secs.max(self.player_pos);
        if st.duration_secs > 0.0 {
            self.player_dur = st.duration_secs;
        }
        if st.volume > 0.0 {
            self.player_volume = st.volume.clamp(0.0, 200.0);
        }
        if st.speed > 0.0 {
            self.player_speed = st.speed;
        }
        let to_dto = |t: &crate::player::MediaTrack| TrackDto {
            id: t.id,
            title: t.title.clone(),
            lang: t.lang.clone(),
            selected: t.selected,
            external: t.external,
        };
        self.player_audio = st.audio_tracks.iter().map(to_dto).collect();
        self.player_subs = st.subtitle_tracks.iter().map(to_dto).collect();
        if self.player_subs.iter().any(|t| t.selected && !t.external) {
            self.external_sub_selected = None;
        }
        self.floppy_on_state();
        self.push_bar_state();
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
            crate::player_set_bounds_native(0, 0, cw, ch);
            self.last_bar_geom = (0, 0, 0, 0);
        }
        if self.banner_visible {
            self.position_banner(Some((ox, oy, cw, ch)));
        }
        // Hide the bar when the main window is minimized or hidden, and when
        // another app is the active window: the controls belong to the active
        // player and must not sit over other windows while the player is not
        // the active window. `touch()` marks the return as new activity, so
        // the bar comes back when the player is active again (paused,
        // loading, open menu, or briefly while playing on any activity).
        if !win::main_visible(self.main_hwnd)
            || !win::app_is_active(self.main_hwnd)
        {
            if self.bar_visible {
                let _ = self.bar.window().hide();
                self.bar_visible = false;
            }
            self.hide_banner();
            win::touch();
            return;
        }
        self.update_banner();
        // Real mouse movement counts as activity: sample the cursor position
        // every tick (WM_MOUSEMOVE also fires synthetically when the bar
        // hides under a stationary cursor, see ui_native_win.rs).
        let cursor = win::cursor_pos();
        if cursor != self.last_cursor_pos {
            self.last_cursor_pos = cursor;
            win::touch();
        }
        // In a normal window the controls stay up while the mouse is over the
        // video (the client area). In fullscreen the whole screen is video, so
        // hover cannot keep the bar up there: it shows on mouse activity and
        // hides again after the idle check below.
        // Without a real client geometry (non-Windows stubs) there is no
        // hover tracking; the cursor position is a dummy (0, 0) there.
        let hover_video = has_geom
            && !self.app.window().is_fullscreen()
            && cursor.0 >= ox
            && cursor.0 < ox + cw as i32
            && cursor.1 >= oy
            && cursor.1 < oy + ch as i32;
        if hover_video {
            win::touch();
        }
        let activity = win::last_activity_ms();
        if activity != self.last_activity_seen {
            self.last_activity_seen = activity;
            // Any new activity (mouse move, click, resize, wheel) shows the bar
            // again, also while the video keeps playing.
            if !self.bar_visible {
                self.show_bar();
            }
        }
        if self.bar_visible {
            self.layout_bar(false, Some((ox, oy, cw, ch)));
            let cursor_over = {
                let (x, y, w, h) = self.last_bar_geom;
                cursor.0 >= x && cursor.0 < x + w as i32
                    && cursor.1 >= y && cursor.1 < y + h as i32
            };
            if cursor_over {
                win::touch();
                self.last_activity_seen = win::last_activity_ms();
            }
            let idle_ms = win::epoch_ms().saturating_sub(self.last_activity_seen);
            if idle_ms > 4000
                && !self.player_paused
                && !self.player_loading
                && self.player_menu == 0
                && !cursor_over
                && !hover_video
                && !self.bar.get_dragging()
            {
                let _ = self.bar.window().hide();
                self.bar_visible = false;
            }
        } else if self.player_paused || self.player_loading || self.player_menu != 0 {
            self.show_bar();
        }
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
        if !self.bar_visible {
            let _ = self.bar.window().show();
            self.bar_visible = true;
            let bar_h = win::hwnd_from_window(self.bar.window());
            win::hook_bar_window(bar_h, self.tx.clone());
        }
        self.layout_bar(true, None);
        self.bar.set_paused(self.player_paused);
    }

    /// Places the bar on the bottom edge of the client area. `geom` carries the
    /// client geometry `tick_player` already read this tick; other callers
    /// pass `None`.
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
        let menu_open = self.player_menu != 0;
        // Responsive bar like the official player's layout breakpoints: the bar
        // spans the video width, controls grow on big windows and shrink (with
        // icon-only buttons in a compact row) on narrow windows so nothing gets
        // clipped. The centered transport controls need room beside the volume
        // and menu groups, so the compact tier starts below 900 logical px.
        let (k, pad, compact) = bar_tier(cw as f32 / scale);
        let w = cw.max(200);
        let base_h = if menu_open { 600.0 } else { 148.0 };
        let h = ((base_h * k) * scale).round() as u32;
        let h = h.min(ch.max(80));
        let x = ox;
        let y = oy + ch as i32 - h as i32;
        let geom = (x, y, w, h);
        // Stored in the Win32 layer too, so the bar window can follow the main
        // window while it is moved or resized (see win::sync_player).
        win::set_bar_height(h);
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
        self.next_thumb_url = None;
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
        let img = self.image_for(thumb.as_deref(), 360);
        self.banner.set_has_thumb(thumb.is_some());
        self.banner.set_thumb(img);
        self.next_thumb_url = thumb;
        self.next_ep = Some(target);
        self.next_aired = has_episode_aired(released.as_deref());
        self.next_released = released;
        self.next_dismissed = false;
        self.cancel_next_flow(true);
        self.bar.set_has_next(self.next_aired);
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
        let groups = parse_episode_groups(&content_id, &videos);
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
            self.t("Ikke udsendt", "Unaired")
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
            self.cancel_next_flow(true);
            return;
        };
        let candidates = std::mem::take(&mut self.next_candidates);
        self.cancel_next_flow(false);
        self.open_next_streams_from_search(target, search_gen, candidates, search_done);
    }

    /// Advances the next-episode search timeout and countdown. Runs every
    /// tick while the player is active, also when another window is in front.
    fn tick_next_episode(&mut self) {
        let now = win::epoch_ms();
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
    }

    /// Next-episode button/card (official `playNextEpisode`): the current
    /// episode keeps playing while the card shows "Finding source…". A stream
    /// from the same binge group plays after a 3 s countdown; otherwise the
    /// stream list for the next episode opens. Ignored while a search or
    /// countdown runs and for an episode that has not aired.
    fn request_next_episode(&mut self) {
        if !self.player_active || !self.next_aired {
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
        crate::begin_stream_search(search_gen);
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
            self.cancel_next_flow(true);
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
        let at_end = self.player_dur > 60.0
            && (self.player_ended
                || self.player_pos / self.player_dur >= NEXT_EPISODE_THRESHOLD);
        let flow = self.next_searching || self.next_countdown.is_some();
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
        let (k, pad, _compact) = bar_tier(cw as f32 / scale);
        let bh_log = if self.banner.get_has_status() {
            BANNER_H_STATUS
        } else {
            BANNER_H
        };
        let bw = (BANNER_W * k * scale).round() as u32;
        let bh = (bh_log * k * scale).round() as u32;
        let gap = (12.0 * k * scale).round() as i32;
        let bar_h = (148.0 * k * scale).round() as i32;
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

    /// Maximizes or restores the video window (double-click on the player bar's
    /// title row). Leaves fullscreen first when needed.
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
        if self.player_ended {
            let _ = crate::player_seek(state, 0.0);
            let _ = crate::player_set_paused(crate::bridge::app_state(), false);
            self.player_paused = false;
            self.player_ended = false;
            self.player_pos = 0.0;
            self.player_buffered = 0.0;
        } else {
            let target = !self.player_paused;
            let _ = crate::player_set_paused(state, target);
            self.player_paused = target;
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
            let _ = crate::player_set_subtitle(state, "no".to_string());
            for t in &mut self.player_subs {
                t.selected = false;
            }
        } else if let Some(rest) = id.strip_prefix("addon:") {
            if let Ok(idx) = rest.parse::<usize>()
                && let Some(sub) = self.addon_subs.get(idx).cloned()
            {
                self.external_sub_selected = Some(idx);
                let _ = crate::player_clear_external_subtitles(crate::bridge::app_state());
                let _ = crate::player_add_subtitle_url(crate::bridge::app_state(), sub.url.clone());
                let _ = crate::player_set_subtitle_visible(crate::bridge::app_state(), true);
                for t in &mut self.player_subs {
                    t.selected = false;
                }
            }
        } else if let Ok(tid) = id.parse::<i64>() {
            self.external_sub_selected = None;
            let _ = crate::player_set_subtitle(state, tid.to_string());
            for t in &mut self.player_subs {
                t.selected = t.id == tid && !t.external;
            }
        }
        self.reset_sub_sync();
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
            VideoAction::NextEpisode => self.request_next_episode(),
            VideoAction::DismissNext => self.dismiss_next_banner(),
            VideoAction::Close => self.close_player(),
        }
    }

    fn set_sub_delay(&mut self, ms: i64) {
        self.sub_delay_ms = ms;
        let state = crate::bridge::app_state();
        let _ = crate::player_set_subtitle_delay(state, ms);
        let txt = if ms == 0 {
            "0.0 s".to_string()
        } else {
            format!("{:+.1} s", ms as f64 / 1000.0)
        };
        self.bar.set_sub_delay_text(shared(&txt));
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
    /// text and the nearest subtitle lines when a time has been captured.
    fn push_sync_state(&self) {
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
        } else if self.sync_captured_ms.is_none() && !self.sync_cues.is_empty() {
            self.t(
                "Pause ved en kendt replik og tryk Fang linje.",
                "Pause at a known line and press Capture.",
            )
        } else {
            String::new()
        };
        let mut items: Vec<CueItem> = Vec::new();
        if enabled
            && !self.sync_loading
            && !self.sync_error
            && let Some(cap) = self.sync_captured_ms
        {
            let mut order: Vec<usize> = (0..self.sync_cues.len()).collect();
            order.sort_by_key(|&i| (self.sync_cues[i].time_ms - cap).abs());
            for i in order.into_iter().take(SUB_SYNC_NEAREST_MAX) {
                let cue = &self.sync_cues[i];
                items.push(CueItem {
                    id: shared(&i.to_string()),
                    time: shared(&cue.time_label),
                    text: shared(&cue.text),
                });
            }
        }
        self.bar.set_sync_enabled(enabled);
        self.bar
            .set_sync_error(enabled && self.sync_error && !self.sync_loading);
        self.bar.set_sync_status(shared(&status));
        self.bar.set_sync_cues(model_rc(items));
    }

    /// Clears Auto Sync data, e.g. when the subtitle or the video changes.
    fn reset_sub_sync(&mut self) {
        self.sync_gen = self.sync_gen.wrapping_add(1);
        self.sync_for = None;
        self.sync_loading = false;
        self.sync_error = false;
        self.sync_captured_ms = None;
        self.sync_cues.clear();
        self.push_sync_state();
    }

    /// Capture: remembers the current video time and shows the subtitle lines
    /// nearest to it so the user can pick the matching line.
    fn sub_sync_capture(&mut self) {
        if self.active_addon_sub().is_none() {
            return;
        }
        self.sync_captured_ms = Some((self.player_pos * 1000.0).round().max(0.0) as i64);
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
        self.sync_gen = self.sync_gen.wrapping_add(1);
        let gen_id = self.sync_gen;
        self.sync_loading = true;
        self.sync_error = false;
        self.sync_for = None;
        self.sync_cues.clear();
        self.push_sync_state();
        let tx = self.tx.clone();
        let state = crate::bridge::app_state();
        self.rt.spawn(async move {
            let res = match tokio::time::timeout(
                Duration::from_secs(20),
                crate::player_load_subtitle_cues(state, url),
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
        let delay =
            (cap - cue.time_ms - SUB_AUTO_SYNC_COMPENSATION_MS).clamp(-60_000, 60_000);
        self.set_sub_delay(delay);
    }

    fn on_bar(&mut self, act: BarAct) {
        if !self.player_active {
            return;
        }
        let state = crate::bridge::app_state();
        let refocus = !matches!(
            &act,
            BarAct::Volume(_)
                | BarAct::SeekPreview(_)
                | BarAct::NextEpisode
                | BarAct::Close
                | BarAct::SyncReload
                | BarAct::SyncCapture
                | BarAct::SyncCuePicked(_)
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
                self.show_bar();
                self.layout_bar(true, None);
            }
            BarAct::AudioPicked(id) => {
                let _ = crate::player_set_audio(state, id.clone());
                for t in &mut self.player_audio {
                    t.selected = t.id.to_string() == id;
                }
                self.sync_bar_models();
                self.show_bar();
            }
            BarAct::SubtitlePicked(id) => self.pick_subtitle(&id),
            BarAct::SpeedPicked(id) => {
                if let Ok(v) = id.parse::<f64>() {
                    let _ = crate::player_set_speed(state, v);
                    self.player_speed = v;
                    self.bar.set_speed_text(shared(&fmt_speed(v)));
                    self.sync_bar_models();
                }
                self.show_bar();
            }
            BarAct::SubDelay(delta) => {
                let v = (self.sub_delay_ms + delta).clamp(-60_000, 60_000);
                self.set_sub_delay(v);
                self.show_bar();
            }
            BarAct::SubDelayReset => {
                self.set_sub_delay(0);
                self.show_bar();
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
            BarAct::NextEpisode => self.request_next_episode(),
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
        let _ = crate::player_stop_native();
        win::release_subclass();
        win::release_bar();
        win::set_player_active(false);
        win::set_bar_menu_open(false);
        self.video_host_hwnd = 0;
        self.player_active = false;
        self.bar_visible = false;
        let _ = self.bar.window().hide();
        self.player_menu = 0;
        self.bar.set_menu(0);
        self.bar.set_dragging(false);
        self.hide_banner();
        self.next_ep = None;
        self.next_thumb_url = None;
        self.next_released = None;
        self.next_aired = true;
        self.next_dismissed = false;
        self.current_binge_group = None;
        self.cancel_next_flow(cancel_next_search);
        self.bar.set_has_next(false);
        win::release_banner();
        self.addon_subs.clear();
        self.external_sub_selected = None;
        self.reset_sub_sync();
        self.play = None;
        self.app.window().set_fullscreen(false);
        self.last_bar_geom = (0, 0, 0, 0);
        // Back to the detail page only when streams was opened from it;
        // playback started from the Continue page returns there; otherwise Home
        // (a stale detail page must not capture the return).
        let page = if self.streams_from_detail && self.detail.is_some() {
            PAGE_DETAIL
        } else if self.streams_from_page == PAGE_CONTINUE {
            PAGE_CONTINUE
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
        let desc_lang = crate::effective_description_lang(&settings);
        self.app.set_description_lang(shared(desc_lang));
        let server_cfg = crate::load_server_config_inner(&state.kv);
        let server_url = server_cfg
            .as_ref()
            .and_then(|c| c.discovery_url.clone())
            .unwrap_or_default();
        self.app.set_settings_server_url(shared(&server_url));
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
        self.refresh_home_layout_settings();
        self.fill_floppy_settings(&settings);
        let version = format!("Nuvio-rust {} (Slint)", env!("CARGO_PKG_VERSION"));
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
        self.lang_en = en;
        self.apply_all_labels();
        let state = crate::bridge::app_state();
        let mut settings = crate::load_settings_inner(&state.kv);
        settings.app_language = if en { "en".to_string() } else { "da".to_string() };
        let _ = crate::save_settings(state, settings, None);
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
            let labels: Vec<SharedString> = d
                .seasons
                .iter()
                .map(|s| shared(&self.season_label(s.number)))
                .collect();
            self.app
                .set_detail_seasons(model_rc(labels));
            self.apply_detail_season();
            self.refresh_detail_flags();
        }
        self.update_account_label();
        self.render_login_error();
        self.render_login_status();
        self.fill_settings();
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
        if self.bar_visible {
            let _ = self.bar.window().hide();
            self.bar_visible = false;
        }
        self.hide_banner();
    }

    fn restore_from_tray(&mut self) {
        win::show_and_focus(self.tray_hwnd());
        win::touch();
        self.show_bar();
    }

    fn exit_from_tray(&mut self) {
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
        self.home_grid.clear();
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
        self.home_grid.clear();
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
        self.addons_status = self.t("Opdaterer…", "Refreshing…");
        self.app.set_addons_status(shared(&self.addons_status));
        self.rt.spawn(async move {
            let res = crate::refresh_addon(state, url).await;
            let _ = tx.send(Msg::Addons(res));
        });
    }

    // ----- cards / navigation -----

    fn on_card_picked(&mut self, key: &str) {
        if let Some(rest) = key.strip_prefix("m|") {
            if let Some((mt, id)) = rest.split_once('|') {
                self.open_detail(mt, id);
            }
        } else if key.starts_with("cw|") {
            let Some(order) = self.cw_by_key.get(key).copied() else {
                return;
            };
            let Some(card) = self.cw_cards.get(&order).cloned() else {
                return;
            };
            if card.kind == "done" {
                // Finished/caught-up series: open its detail page so an episode
                // or a rewatch can be picked. Use the resolved meta id so
                // `tmdb:` cards open a page the addons know.
                let mt = if card.content_type == "tv" {
                    "series"
                } else {
                    card.content_type.as_str()
                };
                let detail_id = if card.detail_id.trim().is_empty() {
                    card.content_id.as_str()
                } else {
                    card.detail_id.as_str()
                };
                self.open_detail(mt, detail_id);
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
            "home:continue-watching-done" => self.on_cw_done(payload),
            "progress:synced" => {
                self.progress =
                    crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
                self.refresh_detail_flags();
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
            Msg::SignOut(res) => match res {
                Ok(()) => {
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
            Msg::HomeAck(res) => self.on_home_ack(res),
            Msg::Calendar { run_id, result } => self.on_calendar(run_id, result),
            Msg::SearchAck { seq, result } => self.on_search_ack(seq, result),
            Msg::Detail(mt, id, res) => self.on_detail(mt, id, res),
            Msg::EpisodeOverviews {
                content_id,
                season,
                texts,
            } => self.on_episode_overviews(content_id, season, texts),
            Msg::StreamAck { search_gen, result } => self.on_stream_ack(search_gen, result),
            Msg::NextStreamAck { search_gen, result } => {
                self.on_next_stream_ack(search_gen, result)
            }
            Msg::NextEp {
                content_id,
                season,
                episode,
                result,
            } => self.on_next_ep_meta(content_id, season, episode, result),
            Msg::WatchedKeys(res) => self.on_watched_keys(res),
            Msg::WatchedToggled(res) => self.on_watched_toggled(res),
            Msg::FloppyConnected(res) => self.on_floppy_connected(res),
            Msg::FloppySynced(res) => self.on_floppy_synced(res),
            Msg::FloppyDiag(generation, res) => self.on_floppy_diag(generation, res),
            Msg::LibraryPulled(res) => self.on_library_pulled(res),
            Msg::LibraryToggled(res) => self.on_library_toggled(res),
            Msg::Addons(res) => self.on_addons(res, false),
            Msg::AddonAdded(res) => self.on_addons(res, true),
            Msg::AddonSubs(res) => {
                if let Ok(list) = res && self.player_active {
                    self.addon_subs = list
                        .into_iter()
                        .filter(|s| !s.url.trim().is_empty())
                        .collect();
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
        if self.streams_dirty {
            self.streams_dirty = false;
            self.rebuild_streams_model();
        }
        self.tick_player();
        if self.player_active && self.player_dur > 10.0 && self.play.is_some() {
            self.save_progress(false);
        }
        self.tick_floppy();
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
    crate::crash_log::install();
    let _ = tracing_subscriber::fmt::try_init();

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
    banner.set_labels(player_labels(lang_en));
    banner.set_action_text(player_labels(lang_en).watch);
    banner.set_playable(true);
    load_icons(app.global::<Ico>());
    load_icons(bar.global::<Ico>());
    load_icons(banner.global::<Ico>());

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
        bar.on_subtitle_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::SubtitlePicked(id.to_string())));
        });
        let t = tx.clone();
        bar.on_speed_picked(move |id| {
            let _ = t.send(Msg::Bar(BarAct::SpeedPicked(id.to_string())));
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
    let episodes_model: Rc<VecModel<EpisodeItem>> =
        Rc::new(VecModel::from(Vec::<EpisodeItem>::new()));
    let streams_model: Rc<VecModel<StreamItem>> = Rc::new(VecModel::from(Vec::<StreamItem>::new()));
    let streams_cats_model: Rc<VecModel<StreamCat>> =
        Rc::new(VecModel::from(Vec::<StreamCat>::new()));
    let home_grid = CardGrid::new();
    let search_grid = CardGrid::new();
    let library_grid = CardGrid::new();
    app.set_continue_cards(ModelRc::from(cw_model.clone()));
    app.set_home_continue_cards(ModelRc::from(home_cw_model.clone()));
    app.set_calendar_episodes(ModelRc::from(calendar_episode_model.clone()));
    app.set_detail_episodes(ModelRc::from(episodes_model.clone()));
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
        login_error_src: None,
        login_status_src: None,
        update_info: None,
        update_checking: false,
        update_busy: false,
        update_progress: 0.0,
        update_error: None,
        update_dismissed: false,
        home_sections: HashMap::new(),
        home_loading: false,
        home_loaded: false,
        home_status: String::new(),
        home_continue_visible: true,
        home_continue_index: 0,
        home_all_hidden: false,
        home_grid,
        has_enabled_addons: false,
        previews: HashMap::new(),
        cw_cards: BTreeMap::new(),
        cw_by_key: HashMap::new(),
        cw_model,
        cw_items: Vec::new(),
        cw_urls: Vec::new(),
        cw_gen: 0,
        cw_pending: false,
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
        watched: HashSet::new(),
        library_ids: HashSet::new(),
        progress: HashMap::new(),
        floppy_play: None,
        floppy_syncing: false,
        floppy_last_auto_ms: 0,
        floppy_status_src: None,
        floppy_conn_diag: None,
        floppy_diag_gen: 0,
        detail: None,
        detail_req: None,
        detail_busy: false,
        detail_status: String::new(),
        detail_season: 0,
        detail_episodes: Vec::new(),
        episodes_model,
        episodes_items: Vec::new(),
        detail_backdrop_url: None,
        streams: Vec::new(),
        streams_model,
        streams_cats_model,
        streams_filter: "",
        streams_ctx: None,
        streams_gen: 0,
        streams_loading: false,
        streams_status: String::new(),
        streams_dirty: false,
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
        player_audio: Vec::new(),
        player_subs: Vec::new(),
        external_sub_selected: None,
        addon_subs: Vec::new(),
        player_menu: 0,
        sub_delay_ms: 0,
        audio_sig: u64::MAX,
        subs_sig: u64::MAX,
        speed_sig: u64::MAX,
        sync_gen: 0,
        sync_for: None,
        sync_loading: false,
        sync_error: false,
        sync_captured_ms: None,
        sync_cues: Vec::new(),
        bar_visible: false,
        last_activity_seen: 0,
        last_cursor_pos: (0, 0),
        last_bar_geom: (0, 0, 0, 0),
        last_pos_secs: 0,
        last_dur_secs: 0,
        next_ep: None,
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
        app.on_home_refresh(move || {
            guard(|| c.borrow_mut().load_home(true));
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
        app.on_open_addons(move || {
            guard(|| c.borrow_mut().enter_page(PAGE_ADDONS));
        });
        let c = ctl.clone();
        app.on_card_picked(move |key| {
            guard(|| c.borrow_mut().on_card_picked(&key));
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
        app.on_detail_episode_picked(move |key| {
            guard(|| c.borrow_mut().pick_episode(&key));
        });
        let c = ctl.clone();
        app.on_streams_back(move || {
            guard(|| c.borrow_mut().streams_back());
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
