//! Native Slint front end (no WebView2 / Chromium).
//!
//! The UI is Slint. Video is drawn by libmpv in a child window of the main
//! window, and the player controls are a second Slint window on top.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    pub fn install_subclass(_hwnd: Hwnd, _tx: std::sync::mpsc::Sender<super::Msg>) {}
    pub fn install_shell_hook(_hwnd: Hwnd, _tx: std::sync::mpsc::Sender<super::Msg>) {}
    pub fn hook_bar_window(_hwnd: Hwnd, _tx: std::sync::mpsc::Sender<super::Msg>) {}
    pub fn hook_child_windows(_parent: Hwnd, _tx: std::sync::mpsc::Sender<super::Msg>) {}
    pub fn set_player_active(_on: bool) {}
    pub fn set_bar_menu_open(_on: bool) {}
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

const GRID_COLS: usize = 6;
const HISTORY_COLS: usize = GRID_COLS;
const HISTORY_MAX: usize = 8;

/// Auto Sync: the viewer reacts a little after the line starts, so the chosen
/// subtitle line is aligned 300 ms before the captured time (same as the
/// official Nuvio player).
const SUB_AUTO_SYNC_COMPENSATION_MS: i64 = 300;
const SUB_SYNC_NEAREST_MAX: usize = 5;

#[derive(Clone, Copy, Debug)]
pub(crate) enum VideoAction {
    TogglePause,
    SeekRelative(f64),
    VolumeDelta(f64),
    ToggleFullscreen,
    ShowBar,
    Mute,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum NavAction {
    Back,
    Forward,
}

#[derive(Clone, Debug)]
enum BarAct {
    PlayPause,
    SeekBack,
    SeekForward,
    SeekTo(f64),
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
    Close,
}

enum Msg {
    Auth(Result<crate::AuthStatusResponse, String>),
    SignOut(Result<(), String>),
    ServerSaved(Result<(), String>),
    HomeAck(Result<crate::HomeCatalogStartAck, String>),
    SearchAck { seq: u64, result: Result<usize, String> },
    Detail(String, String, Result<Value, String>),
    StreamAck { search_gen: u64, result: Result<usize, String> },
    WatchedKeys(Result<Vec<String>, String>),
    WatchedToggled(Result<bool, String>),
    LibraryPulled(Result<Vec<Value>, String>),
    LibraryToggled(Result<bool, String>),
    Addons(Result<Vec<crate::StoredAddon>, String>),
    AddonAdded(Result<Vec<crate::StoredAddon>, String>),
    AddonSubs(Result<Vec<AddonSubDto>, String>),
    SubtitleCues { generation: u64, result: Result<Vec<crate::player_assets::SubtitleCueItem>, String> },
    SettingsSaved(Result<(), String>),
    Image { url: String, result: Result<ImgPayload, String> },
    Video(VideoAction),
    Bar(BarAct),
    Nav(NavAction),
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
    #[serde(default)]
    runtime: Option<String>,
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
    duration_ms: i64,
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

#[derive(Deserialize, Default)]
struct PlayerStateDto {
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    buffering: bool,
    #[serde(default)]
    loading: bool,
    #[serde(default)]
    ended: bool,
    #[serde(default)]
    position_secs: f64,
    #[serde(default)]
    duration_secs: f64,
    #[serde(default)]
    buffered_secs: f64,
    #[serde(default)]
    volume: f64,
    #[serde(default)]
    speed: f64,
    #[serde(default)]
    audio_tracks: Vec<TrackDto>,
    #[serde(default)]
    subtitle_tracks: Vec<TrackDto>,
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
struct StreamChoice {
    provider: String,
    name: String,
    detail: String,
    playable: bool,
    url: String,
    headers: Option<HashMap<String, String>>,
}

#[derive(Clone)]
struct EpisodeData {
    id: String,
    season: i32,
    episode: i32,
    title: String,
    overview: String,
    thumb: Option<String>,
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
    meta_line: String,
    overview: String,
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

struct CardGrid {
    model: Rc<VecModel<Section>>,
    sections: Vec<GridSection>,
    cols: usize,
}

impl CardGrid {
    fn new(cols: usize) -> Self {
        Self {
            model: Rc::new(VecModel::from(Vec::<Section>::new())),
            sections: Vec::new(),
            cols,
        }
    }

    fn clear(&mut self) {
        self.sections.clear();
        self.model.set_vec(Vec::<Section>::new());
    }

    fn build_section(
        cols: usize,
        title: String,
        subtitle: String,
        items: Vec<CardItem>,
        urls: Vec<Option<String>>,
    ) -> (Section, GridSection) {
        let mut row_models = Vec::new();
        let mut rows = Vec::new();
        for chunk in items.chunks(cols.max(1)) {
            let m = Rc::new(VecModel::from(chunk.to_vec()));
            rows.push(CardRow {
                cards: ModelRc::from(m.clone()),
            });
            row_models.push(m);
        }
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
                row_models,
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
        let (section, grid) =
            Self::build_section(self.cols, title, subtitle, items, urls);
        self.model.push(section);
        self.sections.push(grid);
    }

    fn set_sections(&mut self, list: Vec<(String, String, Vec<CardItem>, Vec<Option<String>>)>) {
        self.sections.clear();
        let mut out = Vec::new();
        for (title, subtitle, items, urls) in list {
            if items.is_empty() {
                continue;
            }
            let (section, grid) =
                Self::build_section(self.cols, title, subtitle, items, urls);
            out.push(section);
            self.sections.push(grid);
        }
        self.model.set_vec(out);
    }

    fn apply_image(&mut self, url: &str, image: &Image) {
        let cols = self.cols.max(1);
        for sec in &mut self.sections {
            for (i, u) in sec.urls.iter().enumerate() {
                if u.as_deref() == Some(url) {
                    if let Some(item) = sec.items.get_mut(i) {
                        item.image = image.clone();
                        let row = i / cols;
                        let col = i % cols;
                        if let Some(m) = sec.row_models.get(row) {
                            m.set_row_data(col, item.clone());
                        }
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
        _ => None,
    };
    if let Some(da) = exact {
        return da.to_string();
    }
    if m.to_lowercase().starts_with("password is known to be weak") {
        return "Adgangskoden er for svag. Vælg en stærkere adgangskode.".to_string();
    }
    if let Some(rest) = m.strip_prefix("Failed to open '") {
        if let Some((bin, err)) = rest.split_once("': ") {
            return format!(
                "Kunne ikke starte ekstern afspiller ({bin}): {}",
                translate_error_da(err)
            );
        }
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
    if let Some(rest) = m.strip_prefix("HTTP ") {
        if let Some((code, body)) = rest.split_once(": ") {
            if !code.is_empty() && code.chars().all(|c| c.is_ascii_digit()) {
                return format!("HTTP-fejl {code}: {body}");
            }
        }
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
    ico.set_settings(svg(include_bytes!("../ui-native/icons/settings.svg")));
    ico.set_logout(svg(include_bytes!("../ui-native/icons/logout.svg")));
    ico.set_play(svg(include_bytes!("../ui-native/icons/play.svg")));
    ico.set_play_light(svg(include_bytes!("../ui-native/icons/play-light.svg")));
    ico.set_pause(svg(include_bytes!("../ui-native/icons/pause.svg")));
    ico.set_volume(svg(include_bytes!("../ui-native/icons/volume.svg")));
    ico.set_audio(svg(include_bytes!("../ui-native/icons/audio.svg")));
    ico.set_subtitles(svg(include_bytes!("../ui-native/icons/subtitles.svg")));
    ico.set_fullscreen(svg(include_bytes!("../ui-native/icons/fullscreen.svg")));
    ico.set_close(svg(include_bytes!("../ui-native/icons/close.svg")));
    ico.set_refresh(svg(include_bytes!("../ui-native/icons/refresh.svg")));
    ico.set_trash(svg(include_bytes!("../ui-native/icons/trash.svg")));
    ico.set_back(svg(include_bytes!("../ui-native/icons/back.svg")));
    ico.set_add(svg(include_bytes!("../ui-native/icons/add.svg")));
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

fn progress_key_for(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}_s{s}e{e}"),
        _ => content_id.to_string(),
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
            } else if let Some(f) = val.as_f64() {
                if f > 0.0 {
                    return Some(format!("{}", f as i64));
                }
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
    if WRITES.fetch_add(1, Ordering::Relaxed) % 40 != 0 {
        return;
    }
    let dir = crate::bridge::state_ref().paths.cache_dir.join("img_cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                files.push((
                    meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                    entry.path(),
                    meta.len(),
                ));
            }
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
    if let Ok(bytes) = tokio::fs::read(&svg_file).await {
        if is_svg_data(&bytes) {
            return Ok(ImgPayload::Svg(bytes));
        }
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
    l.set_device_link(t("Tilknyt enhed", "Link device"));
    l.set_device_open(t("Åbn side", "Open page"));
    l.set_lang_switch(t("English", "Dansk"));
    l.set_nav_home(t("Hjem", "Home"));
    l.set_nav_search(t("Søg", "Search"));
    l.set_nav_library(t("Bibliotek", "Library"));
    l.set_nav_settings(t("Indstillinger", "Settings"));
    l.set_sign_out(t("Log ud", "Sign out"));
    l.set_home_title(t("Hjem", "Home"));
    l.set_refresh(t("Opdater", "Refresh"));
    l.set_home_continue(t("Fortsæt", "Continue watching"));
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
    l.set_search_hint(t(
        "Skriv mindst 2 tegn og tryk Enter.",
        "Type at least 2 characters and press Enter.",
    ));
    l.set_search_searching(t("Søger…", "Searching…"));
    l.set_search_nothing(t("Ingen resultater.", "No results."));
    l.set_search_no_addons(t(
        "Ingen addons understøtter søgning.",
        "No addons support search.",
    ));
    l.set_search_recent(t("Seneste søgninger", "Recent searches"));
    l.set_search_clear(t("Ryd", "Clear"));
    l.set_library_empty(t("Dit bibliotek er tomt.", "Your library is empty."));
    l.set_library_movies(t("Film", "Movies"));
    l.set_library_series(t("Serier", "Series"));
    l.set_back(t("Tilbage", "Back"));
    l.set_loading(t("Indlæser…", "Loading…"));
    l.set_play(t("Afspil", "Play"));
    l.set_resume(t("Fortsæt", "Resume"));
    l.set_add_library(t("Tilføj til bibliotek", "Add to library"));
    l.set_in_library(t("I bibliotek", "In library"));
    l.set_mark_watched(t("Markér set", "Mark watched"));
    l.set_mark_unwatched(t("Markér uset", "Mark unwatched"));
    l.set_watched_chip(t("Set", "Watched"));
    l.set_episodes(t("Afsnit", "Episodes"));
    l.set_season(t("Sæson", "Season"));
    l.set_specials(t("Ekstra", "Specials"));
    l.set_no_episodes(t("Ingen afsnit fundet.", "No episodes found."));
    l.set_overview(t("Handling", "Overview"));
    l.set_streams_title(t("Streams", "Streams"));
    l.set_streams_loading(t("Søger efter streams…", "Searching for streams…"));
    l.set_streams_none(t("Ingen streams fundet.", "No streams found."));
    l.set_streams_scrapers(t("Scrapere", "Scrapers"));
    l.set_streams_not_playable(t("Kan ikke afspilles", "Not playable"));
    l.set_streams_play(t("Afspil", "Play"));
    l.set_streams_resume(t("Fortsæt", "Resume"));
    l.set_settings_language(t("Sprog", "Language"));
    l.set_settings_descriptions(t("Beskrivelser", "Descriptions"));
    l.set_descriptions_note(t(
        "Dansk bruger danske beskrivelser fra dansk Wikipedia, når der findes en artikel; ellers vises den engelske tekst. Afsnitsbeskrivelser er stadig engelske.",
        "Danish uses descriptions from Danish Wikipedia when an article exists; otherwise the English text is shown. Episode descriptions stay in English.",
    ));
    l.set_settings_playback(t("Afspilning", "Playback"));
    l.set_settings_gpu(t("GPU til video", "Video GPU"));
    l.set_gpu_auto(t("Automatisk", "Automatic"));
    l.set_settings_buffer(t("Buffer", "Buffer"));
    l.set_buffer_size(t("Størrelse", "Size"));
    l.set_buffer_readahead(t("Forspring", "Read-ahead"));
    l.set_buffer_note(t(
        "Hvor meget video afspilleren henter på forhånd. En større buffer giver mere ro på ustabilt netværk, men bruger mere hukommelse. Til 4K med høj datatakt (remux) anbefales 384 MB eller 768 MB. Gælder næste afspilning.",
        "How much video the player fetches ahead. A larger buffer is steadier on unstable networks but uses more memory. For high-bitrate 4K (remux), 384 MB or 768 MB is recommended. Applies to the next playback.",
    ));
    l.set_settings_server(t("Server", "Server"));
    l.set_settings_server_note(t(
        "Skift server og log ind igen. Nulstil bruger den officielle server.",
        "Change server and sign in again. Reset uses the official server.",
    ));
    l.set_settings_account(t("Konto", "Account"));
    l.set_settings_about(t("Om", "About"));
    l.set_settings_addons(t("Addons", "Addons"));
    l.set_settings_addons_open(t("Administrer addons", "Manage addons"));
    l.set_settings_updates_off(t(
        "Opdateringer fra upstream er slået fra i denne udgave.",
        "Upstream updates are disabled in this build.",
    ));
    l.set_addons_title(t("Addons", "Addons"));
    l.set_addons_placeholder(t("https://.../manifest.json", "https://.../manifest.json"));
    l.set_addons_add(t("Tilføj", "Add"));
    l.set_addons_empty(t("Ingen addons installeret.", "No addons installed."));
    l.set_addons_remove(t("Fjern", "Remove"));
    l.set_addons_active(t("Aktiv", "Active"));
    l.set_addons_disabled(t("Slået fra", "Disabled"));
    l.set_addons_move_up(t("Op", "Up"));
    l.set_addons_move_down(t("Ned", "Down"));
    l.set_addons_refresh(t("Opdater", "Refresh"));
    l.set_addons_stat_total(t("Addons", "Addons"));
    l.set_addons_stat_active(t("Aktive", "Active"));
    l.set_addons_stat_catalogs(t("Kataloger", "Catalogs"));
    l.set_addons_add_title(t("Tilføj addon", "Add addon"));
    l.set_addons_installed(t("Installerede", "Installed"));
    l.set_addons_configurable(t("Kan konfigureres", "Configurable"));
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
        speed: t("Hastighed", "Speed"),
        audio_title: t("Lydspor", "Audio tracks"),
        subtitles_title: t("Undertekster", "Subtitles"),
        speed_title: t("Afspilningshastighed", "Playback speed"),
        loading: t("Indlæser…", "Loading…"),
        buffering: t("Bufferer…", "Buffering…"),
        fullscreen: t("Fuldskærm", "Fullscreen"),
        close: t("Luk", "Close"),
        play: t("Afspil", "Play"),
        pause: t("Pause", "Pause"),
        volume: t("Lyd", "Volume"),
        no_tracks: t("Ingen spor fundet.", "No tracks found."),
        close_menu: t("Luk", "Close"),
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
    rt: tokio::runtime::Handle,
    tx: Sender<Msg>,
    rx_msg: Receiver<Msg>,
    rx_ui: Receiver<bridge::UiEvent>,
    img_client: reqwest::Client,
    lang_en: bool,
    page: i32,
    detail_return_page: i32,
    // auth / account
    account_email: Option<String>,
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
    home_grid: CardGrid,
    has_enabled_addons: bool,
    previews: HashMap<String, MetaDto>,
    cw_cards: BTreeMap<usize, CwCardDto>,
    cw_by_key: HashMap<String, usize>,
    cw_model: Rc<VecModel<CardItem>>,
    cw_items: Vec<CardItem>,
    cw_urls: Vec<Option<String>>,
    /// Generation of the newest Continue-watching refresh.
    cw_gen: u64,
    /// True while the newest refresh has not delivered a card yet.
    cw_pending: bool,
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
    streams_ctx: Option<PlayTarget>,
    streams_gen: u64,
    streams_loading: bool,
    streams_status: String,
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
    // Auto Sync state for the subtitle menu
    sync_gen: u64,
    sync_for: Option<usize>,
    sync_loading: bool,
    sync_error: bool,
    sync_captured_ms: Option<i64>,
    sync_cues: Vec<crate::player_assets::SubtitleCueItem>,
    bar_visible: bool,
    last_activity_seen: u64,
    last_bar_geom: (i32, i32, u32, u32),
    last_pos_secs: u64,
    last_dur_secs: u64,
    main_hwnd: isize,
    last_main_size: (u32, u32),
    // page history for the mouse back/forward buttons
    nav_hist: Vec<i32>,
    nav_idx: usize,
    nav_silent: bool,
    video_host_hwnd: isize,
    last_child_scan_ms: u64,
    streams_from_detail: bool,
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
    pending_images: Vec<(String, u32)>,
    loading_images: usize,
    frame: u64,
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

    /// Sidebar and settings account label. The guest name follows the language.
    fn update_account_label(&mut self) {
        if self.account_email.is_none()
            && self.account_profile.is_empty()
            && self.account_label.is_empty()
        {
            return;
        }
        let who = match &self.account_email {
            Some(email) => email.clone(),
            None => self.t("Gæst", "Guest"),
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

    fn apply_all_labels(&self) {
        apply_labels(&self.app, self.lang_en);
        self.bar.set_labels(player_labels(self.lang_en));
        self.bar.set_win_title(player_window_title(self.lang_en));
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
        self.pending_images.push((u.to_string(), max_w));
        Image::default()
    }

    fn pump_images(&mut self) {
        while self.loading_images < 6 && !self.pending_images.is_empty() {
            let (url, max_w) = self.pending_images.remove(0);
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
                    if u.as_deref() == Some(url) {
                        if let Some(item) = self.cw_items.get_mut(i) {
                            item.image = image.clone();
                            self.cw_model.set_row_data(i, item.clone());
                        }
                    }
                }
                // recent search cards
                for (i, u) in self.history_urls.iter().enumerate() {
                    if u.as_deref() == Some(url) {
                        if let Some(card) = self.history_cards.get_mut(i) {
                            if !card.has_image {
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
                }
                // detail backdrop
                if self.detail_backdrop_url.as_deref() == Some(url) {
                    self.app.set_detail_backdrop(image.clone());
                }
                // episode thumbnails
                for (i, ep) in self.detail_episodes.iter().enumerate() {
                    if ep.thumb.as_deref() == Some(url) {
                        if let Some(item) = self.episodes_items.get_mut(i) {
                            item.image = image.clone();
                            self.episodes_model.set_row_data(i, item.clone());
                        }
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
                items.push(CardItem {
                    key: shared(&format!("m|{}|{}", mt, item.id)),
                    title: shared(&item.name),
                    caption: shared(&caption_parts.join(" · ")),
                    image,
                    progress: 0.0,
                    badge: shared(&badge),
                });
                urls.push(poster);
            }
            list.push((sec.title.clone(), sec.addon_name.clone(), items, urls));
        }
        self.home_grid.set_sections(list);
    }

    fn rebuild_cw(&mut self) {
        let cards: Vec<CwCardDto> = self.cw_cards.values().cloned().collect();
        let mut items = Vec::new();
        let mut urls = Vec::new();
        self.cw_by_key.clear();
        for (idx, card) in cards.iter().enumerate() {
            let key = cw_key(card);
            self.cw_by_key.insert(key.clone(), *self.cw_cards.keys().nth(idx).unwrap_or(&idx));
            let img_url = url_opt(&card.artwork)
                .or_else(|| url_opt(&card.poster))
                .or_else(|| url_opt(&card.background));
            let image = self.image_for(img_url.as_deref(), 500);
            let mut caption_parts: Vec<String> = Vec::new();
            if let (Some(s), Some(e)) = (card.season, card.episode) {
                caption_parts.push(format!("S{s}E{e}"));
            }
            if let Some(t) = card.episode_title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                caption_parts.push(t.to_string());
            }
            let pct = card.progress_percent as f32 / 100.0;
            items.push(CardItem {
                key: shared(&key),
                title: shared(&card.title),
                caption: shared(&caption_parts.join(" · ")),
                image,
                progress: pct,
                badge: shared(&format!("{}%", card.progress_percent)),
            });
            urls.push(img_url);
        }
        self.cw_items = items.clone();
        self.cw_urls = urls;
        self.cw_model.set_vec(items);
    }

    fn refresh_cw(&mut self) {
        // Each refresh gets its own generation. The old cards stay visible until
        // the first item of this generation arrives; items from older refreshes
        // that are still in flight are ignored, so they can never wipe or mix
        // into the fresh list.
        self.cw_gen = self.cw_gen.wrapping_add(1);
        self.cw_pending = true;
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

    fn update_home_flags(&mut self) {
        let empty = self.home_loaded
            && !self.home_loading
            && self.home_sections.is_empty()
            && self.cw_cards.is_empty();
        self.app.set_home_loading(self.home_loading);
        self.app.set_home_empty(empty);
        self.app.set_home_status(shared(&self.home_status));
        if empty {
            let body = if self.has_enabled_addons {
                self.t("Ingen indhold fundet. Tjek dine addons.", "No content found. Check your addons.")
            } else {
                self.t("Tilføj en addon for at få kataloger.", "Add an addon to get catalogs.")
            };
            self.app.global::<L>().set_home_empty_body(shared(&body));
        }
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
                    if let Ok(v) = serde_json::to_value(sec) {
                        if let Ok(dto) = serde_json::from_value::<SectionDto>(v) {
                            if !self.home_sections.contains_key(&dto.key) {
                                self.home_sections.insert(dto.key.clone(), dto);
                                changed = true;
                            }
                        }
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
    }

    fn on_home_done(&mut self) {
        self.home_loading = false;
        self.home_loaded = true;
        self.update_home_flags();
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
        self.streams.clear();
        self.streams_model.set_vec(Vec::new());
        self.streams_ctx = None;
        self.nav_hist.clear();
        self.nav_idx = 0;
        self.nav_silent = false;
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
                    self.account_profile = profile_name;
                    self.update_account_label();
                    self.app.set_account_lang(shared(if self.lang_en { "en" } else { "da" }));
                    self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
                    self.enter_page(PAGE_HOME);
                    if !self.home_loading {
                        self.load_home(false);
                    }
                    self.spawn_load_watched();
                    self.load_library_local();
                } else {
                    self.reset_session_data();
                    self.page = PAGE_LOGIN;
                    self.app.set_page(PAGE_LOGIN);
                    self.login_status_src = None;
                    self.app.set_login_status(shared(""));
                }
            }
            Err(e) => {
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

    fn apply_page(&mut self, page: i32) {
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

    fn on_watched_keys(&mut self, res: Result<Vec<String>, String>) {
        if let Ok(keys) = res {
            self.watched = keys.into_iter().collect();
            self.progress = crate::load_local_progress_inner(&crate::bridge::state_ref().kv);
            self.refresh_detail_flags();
            if self.detail.is_some() {
                self.apply_detail_season();
            }
        }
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
            items.push(CardItem {
                key: shared(&format!("m|{}|{}", mt, item.id)),
                title: shared(&item.name),
                caption: shared(&caption_parts.join(" · ")),
                image,
                progress: 0.0,
                badge: shared(&badge),
            });
            urls.push(poster);
        }
        let subtitle = sec.addon_name.clone();
        let raw_title = sec.title.clone();
        let title = if let Some(base) = raw_title
            .strip_suffix(" - Filmes")
            .or_else(|| raw_title.strip_suffix(" - Movies"))
        {
            format!("{} - {}", base, self.t("Film", "Movies"))
        } else if let Some(base) = raw_title.strip_suffix(" - Series") {
            format!("{} - {}", base, self.t("Serier", "Series"))
        } else {
            raw_title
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
        if let Some((bseq, bquery)) = self.backfill_active.clone() {
            if ev.seq == bseq {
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
        if let Some((bseq, bquery)) = self.backfill_active.clone() {
            if ev.seq == bseq {
                let poster = self.backfill_poster.take().map(|(_, u)| u);
                self.finish_history_backfill();
                self.backfill_tried.insert(bquery.to_lowercase());
                if let Some(poster) = poster {
                    self.set_history_image(&bquery, &poster);
                }
                self.next_history_backfill();
                return;
            }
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
                if !items.is_empty() {
                    self.library_items = items;
                }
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
        if ratio >= 0.95 {
            return None;
        }
        Some(entry.position as f64 / 1000.0)
    }

    fn series_resume(&self, d: &DetailData) -> Option<f64> {
        let mut best: Option<(i64, f64)> = None;
        for season in &d.seasons {
            for ep in &season.episodes {
                let key = progress_key_for(&d.content_id, Some(ep.season), Some(ep.episode));
                if let Some(entry) = self.progress.get(&key) {
                    if entry.position > 5000 && entry.duration > 0 {
                        let ratio = entry.position as f64 / entry.duration as f64;
                        if ratio < 0.95 {
                            let secs = entry.position as f64 / 1000.0;
                            if best.map(|(t, _)| entry.last_watched > t).unwrap_or(true) {
                                best = Some((entry.last_watched, secs));
                            }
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
            PAGE_HOME | PAGE_SEARCH | PAGE_LIBRARY => self.page,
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
        let mut eps_by_season: BTreeMap<i32, Vec<EpisodeData>> = BTreeMap::new();
        for v in &videos {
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
        let seasons: Vec<SeasonGroup> = eps_by_season
            .into_iter()
            .map(|(number, episodes)| SeasonGroup { number, episodes })
            .filter(|s| !s.episodes.is_empty())
            .collect();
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
            meta_line,
            overview,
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
        let item = serde_json::json!({
            "content_id": d.content_id,
            "content_type": d.media_type,
            "title": d.title,
            "poster": preview.as_ref().and_then(|p| p.poster.clone()),
        });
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
            let res = crate::toggle_watched_item(state, cid, ctype, title, None, None).await;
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

    fn open_streams(&mut self, target: PlayTarget) {
        self.streams_gen = self.streams_gen.wrapping_add(1);
        let search_gen = self.streams_gen;
        self.streams.clear();
        self.rebuild_streams_model();
        self.streams_loading = true;
        self.streams_status.clear();
        self.streams_ctx = Some(target.clone());
        self.streams_from_detail = self.page == PAGE_DETAIL;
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
        self.app.set_streams_loading(true);
        let app = crate::bridge::app_handle();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::start_stream_search(
                app,
                state,
                target.media_type.clone(),
                target.play_id.clone(),
                target.tmdb_id.clone(),
                target.season,
                target.episode,
                search_gen,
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
        let items: Vec<StreamItem> = self
            .streams
            .iter()
            .enumerate()
            .map(|(i, s)| StreamItem {
                index: i as i32,
                provider: shared(&s.provider),
                name: shared(&s.name),
                detail: shared(&s.detail),
                playable: s.playable,
            })
            .collect();
        self.streams_model.set_vec(items);
    }

    fn on_streams_addon(&mut self, payload: Value) {
        let Ok(group) = serde_json::from_value::<StreamGroupDto>(payload) else {
            return;
        };
        if group.search_gen != self.streams_gen || self.page != PAGE_STREAMS {
            return;
        }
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
            let detail = detail_parts.join(" · ");
            let headers: Option<HashMap<String, String>> = s
                .behavior_hints
                .as_ref()
                .and_then(|h| h.get("proxyHeaders"))
                .and_then(|p| p.get("request"))
                .and_then(|r| r.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|sv| (k.clone(), sv.to_string())))
                        .collect::<HashMap<_, _>>()
                })
                .filter(|m| !m.is_empty());
            self.streams.push(StreamChoice {
                provider: group.addon_name.clone(),
                name,
                detail,
                playable,
                url,
                headers,
            });
        }
        self.rebuild_streams_model();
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

    fn start_play(&mut self, target: PlayTarget, choice: StreamChoice) {
        let size = self.app.window().size();
        if self.main_hwnd == 0 {
            self.main_hwnd = win::hwnd_from_window(&self.app.window());
        }
        let start = target.start_secs.filter(|v| *v > 1.0);
        let res = crate::player_play_native(
            choice.url.clone(),
            choice.headers.clone(),
            start,
            false,
            None,
            self.main_hwnd,
            size.width.max(16),
            size.height.max(16),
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
                self.bar.set_speed_options(self.build_speed_model());
                self.bar.set_audio_tracks(self.build_audio_model());
                self.bar.set_subtitle_tracks(self.build_sub_model());
                self.bar.set_menu(0);
                self.bar.set_dragging(false);
                self.bar.set_drag_fraction(0.0);
                self.last_pos_secs = self.player_pos.max(0.0) as u64;
                self.last_dur_secs = 0;
                if let Some(child) = crate::player_child_hwnd() {
                    self.video_host_hwnd = child;
                    self.last_child_scan_ms = 0;
                    win::install_subclass(child, self.tx.clone());
                }
                let _ = self.bar.window().show();
                self.bar_visible = true;
                let bar_h = win::hwnd_from_window(&self.bar.window());
                win::hook_bar_window(bar_h, self.tx.clone());
                win::set_player_active(true);
                self.layout_bar(true);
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
        self.bar.set_status_text(shared(&status));
        self.bar.set_paused(self.player_paused);
        self.bar.set_buffered(self.player_buffered as f32);
        if !self.bar.get_dragging() {
            self.bar.set_position(self.player_pos as f32);
            self.bar.set_duration(self.player_dur as f32);
            self.bar.set_pos_text(shared(&fmt_time(self.player_pos)));
            self.bar.set_dur_text(shared(&fmt_time(self.player_dur)));
        }
                let vol = ((self.player_volume / 100.0) as f32).clamp(0.0, 2.0);
        if (self.bar.get_volume() - vol).abs() > 0.005 {
            self.bar.set_volume(vol);
        }
        self.bar
            .set_vol_text(shared(&format!("{:.0}%", self.player_volume)));
        self.bar
            .set_speed_text(shared(&fmt_speed(self.player_speed)));
        let audio = self.build_audio_model();
        let subs = self.build_sub_model();
        let speeds = self.build_speed_model();
        self.bar.set_audio_tracks(audio);
        self.bar.set_subtitle_tracks(subs);
        self.bar.set_speed_options(speeds);
        self.last_pos_secs = self.player_pos.max(0.0) as u64;
        self.last_dur_secs = self.player_dur.max(0.0) as u64;
    }

    fn apply_player_state(&mut self, st: PlayerStateDto) {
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
        self.player_audio = st.audio_tracks;
        self.player_subs = st.subtitle_tracks;
        if self.player_subs.iter().any(|t| t.selected && !t.external) {
            self.external_sub_selected = None;
        }
        self.push_bar_state();
    }

    fn tick_player(&mut self) {
        if self.main_hwnd == 0 {
            let h = win::hwnd_from_window(&self.app.window());
            if h != 0 {
                self.main_hwnd = h;
                MAIN_HWND.store(h, std::sync::atomic::Ordering::SeqCst);
                win::install_shell_hook(h, self.tx.clone());
            }
        }
        if !self.player_active {
            return;
        }
        // mpv creates its own child window for drawing: hook it for wheel and
        // back/forward as soon as it appears (it can be recreated per stream).
        let now_ms = win::epoch_ms();
        if self.video_host_hwnd != 0 && now_ms.saturating_sub(self.last_child_scan_ms) >= 300 {
            self.last_child_scan_ms = now_ms;
            win::hook_child_windows(self.video_host_hwnd, self.tx.clone());
        }
        let size = self.app.window().size();
        if (size.width, size.height) != self.last_main_size {
            self.last_main_size = (size.width, size.height);
            crate::player_set_bounds_native(0, 0, size.width.max(16), size.height.max(16));
            self.last_bar_geom = (0, 0, 0, 0);
        }
        if !win::main_visible(self.main_hwnd) {
            if self.bar_visible {
                let _ = self.bar.window().hide();
                self.bar_visible = false;
            }
            return;
        }
        let activity = win::last_activity_ms();
        if activity != self.last_activity_seen {
            self.last_activity_seen = activity;
            if !self.bar_visible && self.player_paused {
                self.show_bar();
            }
        }
        if self.bar_visible {
            self.layout_bar(false);
            let cursor_over = {
                let (x, y, w, h) = self.last_bar_geom;
                let (cx, cy) = win::cursor_pos();
                cx >= x && cx < x + w as i32 && cy >= y && cy < y + h as i32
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
            let bar_h = win::hwnd_from_window(&self.bar.window());
            win::hook_bar_window(bar_h, self.tx.clone());
        }
        self.layout_bar(true);
        self.bar.set_paused(self.player_paused);
    }

    fn layout_bar(&mut self, force: bool) {
        if !self.player_active || self.main_hwnd == 0 {
            return;
        }
        let Some((ox, oy, cw, ch)) = win::client_geometry(self.main_hwnd) else {
            return;
        };
        if cw < 64 || ch < 64 {
            return;
        }
        let scale = self.app.window().scale_factor().max(0.5);
        let menu_open = self.player_menu != 0;
        // Responsive bar like the official player's layout breakpoints: the bar
        // spans the video width, controls grow on big windows and shrink (with
        // a compact row) on narrow windows so nothing gets clipped. The full
        // row is ~870 logical px wide with English labels, so compact starts
        // below 860 to keep a margin.
        let log_cw = cw as f32 / scale;
        let (k, pad, compact) = if log_cw >= 1440.0 {
            (1.12f32, 28.0f32, false)
        } else if log_cw >= 1024.0 {
            (1.0, 24.0, false)
        } else if log_cw >= 860.0 {
            (0.92, 20.0, false)
        } else {
            (0.86, 14.0, true)
        };
        let w = cw.max(200);
        let base_h = if menu_open { 520.0 } else { 140.0 };
        let h = ((base_h * k) * scale).round() as u32;
        let h = h.min(ch.max(80));
        let x = ox;
        let y = oy + ch as i32 - h as i32;
        let geom = (x, y, w, h);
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
    }

    fn toggle_fullscreen(&mut self) {
        let fs = self.app.window().is_fullscreen();
        let _ = self.app.window().set_fullscreen(!fs);
        self.show_bar();
    }

    /// Maximizes or restores the video window (double-click on the player bar's
    /// title row). Leaves fullscreen first when needed.
    fn toggle_maximize(&mut self) {
        let maximized = self.app.window().is_maximized();
        if self.app.window().is_fullscreen() {
            let _ = self.app.window().set_fullscreen(false);
        }
        let _ = self.app.window().set_maximized(!maximized);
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
        } else {
            let target = !self.player_paused;
            let _ = crate::player_set_paused(state, target);
            self.player_paused = target;
        }
        self.bar.set_paused(self.player_paused);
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
            if let Ok(idx) = rest.parse::<usize>() {
                if let Some(sub) = self.addon_subs.get(idx).cloned() {
                    self.external_sub_selected = Some(idx);
                    let _ = crate::player_clear_external_subtitles(crate::bridge::app_state());
                    let _ = crate::player_add_subtitle_url(crate::bridge::app_state(), sub.url.clone());
                    let _ = crate::player_set_subtitle_visible(crate::bridge::app_state(), true);
                    for t in &mut self.player_subs {
                        t.selected = false;
                    }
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
        self.bar.set_subtitle_tracks(self.build_sub_model());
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
                self.show_bar();
            }
            BarAct::SeekForward => {
                let mut target = self.player_pos + 10.0;
                if self.player_dur > 0.0 {
                    target = target.min((self.player_dur - 0.5).max(0.0));
                }
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.show_bar();
            }
            BarAct::SeekTo(f) => {
                let frac = (f as f64).clamp(0.0, 1.0);
                let target = frac * self.player_dur;
                let _ = crate::player_seek(state, target);
                self.player_pos = target;
                self.push_bar_state();
                self.show_bar();
            }
            BarAct::Volume(v) => {
                let pct = ((v as f64) * 100.0).clamp(0.0, 200.0);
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
                self.layout_bar(true);
            }
            BarAct::AudioPicked(id) => {
                let _ = crate::player_set_audio(state, id.clone());
                for t in &mut self.player_audio {
                    t.selected = t.id.to_string() == id;
                }
                self.bar.set_audio_tracks(self.build_audio_model());
                self.show_bar();
            }
            BarAct::SubtitlePicked(id) => self.pick_subtitle(&id),
            BarAct::SpeedPicked(id) => {
                if let Ok(v) = id.parse::<f64>() {
                    let _ = crate::player_set_speed(state, v);
                    self.player_speed = v;
                    self.bar.set_speed_text(shared(&fmt_speed(v)));
                    self.bar.set_speed_options(self.build_speed_model());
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
            BarAct::Close => self.close_player(),
        }
        if refocus && self.player_active {
            crate::player_focus_video();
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
        if dur_ms > 0 && (pos_ms as f64 / dur_ms as f64) >= 0.92 && !self.auto_marked {
            self.auto_marked = true;
            let wk = crate::watched_key(&play.content_id, play.season, play.episode);
            if !self.watched.contains(&wk) {
                self.watched.insert(wk);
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
                    let res = crate::toggle_watched_item(state, cid, ctype, title, season, episode)
                        .await;
                    let _ = tx.send(Msg::WatchedToggled(res));
                });
            }
        }
    }

    fn close_player(&mut self) {
        if !self.player_active {
            return;
        }
        self.save_progress(true);
        let _ = crate::player_stop_native();
        win::release_subclass();
        win::set_player_active(false);
        win::set_bar_menu_open(false);
        self.video_host_hwnd = 0;
        self.player_active = false;
        self.bar_visible = false;
        let _ = self.bar.window().hide();
        self.player_menu = 0;
        self.bar.set_menu(0);
        self.bar.set_dragging(false);
        self.addon_subs.clear();
        self.external_sub_selected = None;
        self.reset_sub_sync();
        self.play = None;
        let _ = self.app.window().set_fullscreen(false);
        self.last_bar_geom = (0, 0, 0, 0);
        // Back to the detail page only when streams was opened from it;
        // otherwise to Home (a stale detail page must not capture the return).
        let page = if self.streams_from_detail && self.detail.is_some() {
            PAGE_DETAIL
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
        let server_url = crate::load_server_config_inner(&state.kv)
            .and_then(|c| c.discovery_url)
            .unwrap_or_default();
        self.app.set_settings_server_url(shared(&server_url));
        self.app.set_settings_status(shared(""));
        let version = format!("Nuvio-rust {} (Slint)", env!("CARGO_PKG_VERSION"));
        self.app.set_version_text(shared(&version));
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
        let status = match crate::save_settings(state, settings, None) {
            Ok(()) => {
                self.app.set_description_lang(shared(lang));
                self.t("Gemt.", "Saved.")
            }
            Err(e) => self.err(&e),
        };
        self.app.set_settings_status(shared(&status));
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

    fn do_sign_out(&mut self) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::sign_out(state).await;
            let _ = tx.send(Msg::SignOut(res));
        });
    }

    fn on_login_error(&mut self, msg: &str) {
        self.app.set_login_busy(false);
        self.login_status_src = None;
        self.login_error_src = Some(LoginErr::Backend(msg.to_string()));
        self.render_login_status();
        self.render_login_error();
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
            let tmdb_id =
                tmdb_from_id(&card.content_id).or_else(|| tmdb_from_id(&card.video_id));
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
                start_secs: Some(card.position_ms as f64 / 1000.0),
            };
            self.open_streams(target);
        }
    }

    fn streams_back(&mut self) {
        if self.nav_idx > 0 {
            self.nav_back();
            return;
        }
        self.streams_gen = self.streams_gen.wrapping_add(1);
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
            PAGE_SEARCH | PAGE_LIBRARY | PAGE_SETTINGS => self.nav_back_or(PAGE_HOME),
            _ => {}
        }
    }

    // ----- events from the backend -----

    fn on_ui_event(&mut self, ev: bridge::UiEvent) {
        match ev.event.as_str() {
            "home:section" => self.on_home_section(ev.payload),
            "home:continue-watching-item" => self.on_cw_item(ev.payload),
            "home:continue-watching-done" => self.on_cw_done(ev.payload),
            "home:done" => self.on_home_done(),
            "search:section" => self.on_search_section(ev.payload),
            "search:done" => self.on_search_done(ev.payload),
            "streams:addon" => self.on_streams_addon(ev.payload),
            "streams:active_scrapers" => self.on_active_scrapers(ev.payload),
            "streams:done" => {
                let search_gen = ev.payload.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
                if search_gen == self.streams_gen && self.page == PAGE_STREAMS {
                    self.streams_loading = false;
                    self.app.set_streams_loading(false);
                }
            }
            "player:state" => {
                if self.player_active {
                    if let Ok(st) = serde_json::from_value::<PlayerStateDto>(ev.payload) {
                        self.apply_player_state(st);
                    }
                }
            }
            "player:ui_event" => {
                let et = ev
                    .payload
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
            Msg::SearchAck { seq, result } => self.on_search_ack(seq, result),
            Msg::Detail(mt, id, res) => self.on_detail(mt, id, res),
            Msg::StreamAck { search_gen, result } => self.on_stream_ack(search_gen, result),
            Msg::WatchedKeys(res) => self.on_watched_keys(res),
            Msg::WatchedToggled(res) => self.on_watched_toggled(res),
            Msg::LibraryPulled(res) => self.on_library_pulled(res),
            Msg::LibraryToggled(res) => self.on_library_toggled(res),
            Msg::Addons(res) => self.on_addons(res, false),
            Msg::AddonAdded(res) => self.on_addons(res, true),
            Msg::AddonSubs(res) => {
                if let Ok(list) = res {
                    if self.player_active {
                        self.addon_subs = list
                            .into_iter()
                            .filter(|s| !s.url.trim().is_empty())
                            .collect();
                        let subs = self.build_sub_model();
                        self.bar.set_subtitle_tracks(subs);
                        self.push_sync_state();
                    }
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
            Msg::SettingsSaved(_) => {}
            Msg::Image { url, result } => self.on_image(&url, result),
            Msg::Video(action) => self.on_video_action(action),
            Msg::Bar(action) => self.on_bar(action),
            Msg::Nav(action) => self.on_nav(action),
        }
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
        self.tick_player();
        if self.player_active && self.player_dur > 10.0 && self.play.is_some() {
            self.save_progress(false);
        }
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
        party: std::sync::Arc::new(crate::party::PartyRuntime::new()),
    });
    crate::bridge::set_state(state);
    let rx_ui = crate::bridge::init_ui_channel();

    let (tx, rx_msg) = mpsc::channel::<Msg>();
    let img_client = reqwest::Client::builder()
        .user_agent("NuvioDesktop/1.0 (Slint)")
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let app = Rc::new(AppWindow::new().expect("Failed to create Slint window"));
    app.set_app_icon(app_icon());
    let bar = Rc::new(PlayerBar::new().expect("Failed to create player bar window"));
    let lang_en = settings.app_language.eq_ignore_ascii_case("en");
    apply_labels(&app, lang_en);
    bar.set_labels(player_labels(lang_en));
    bar.set_win_title(player_window_title(lang_en));
    load_icons(app.global::<Ico>());
    load_icons(bar.global::<Ico>());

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
    }

    let cw_model: Rc<VecModel<CardItem>> = Rc::new(VecModel::from(Vec::<CardItem>::new()));
    let episodes_model: Rc<VecModel<EpisodeItem>> =
        Rc::new(VecModel::from(Vec::<EpisodeItem>::new()));
    let streams_model: Rc<VecModel<StreamItem>> = Rc::new(VecModel::from(Vec::<StreamItem>::new()));
    let home_grid = CardGrid::new(GRID_COLS);
    let search_grid = CardGrid::new(GRID_COLS);
    let library_grid = CardGrid::new(GRID_COLS);
    app.set_continue_cards(ModelRc::from(cw_model.clone()));
    app.set_detail_episodes(ModelRc::from(episodes_model.clone()));
    app.set_stream_items(ModelRc::from(streams_model.clone()));
    app.set_home_sections(home_grid.model());
    app.set_search_sections(search_grid.model());
    app.set_library_sections(library_grid.model());
    app.set_account_lang(shared(if lang_en { "en" } else { "da" }));
    app.set_description_lang(shared(crate::effective_description_lang(&settings)));
    app.set_login_busy(false);
    let login_server = crate::load_server_config_inner(&crate::bridge::state_ref().kv)
        .and_then(|c| c.discovery_url)
        .unwrap_or_default();
    app.set_server_url(shared(&login_server));

    let ctl = Rc::new(RefCell::new(Ctl {
        app: app.clone(),
        bar: bar.clone(),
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
        account_profile: String::new(),
        account_label: String::new(),
        account_text: String::new(),
        login_error_src: None,
        login_status_src: None,
        home_sections: HashMap::new(),
        home_loading: false,
        home_loaded: false,
        home_status: String::new(),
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
        streams_ctx: None,
        streams_gen: 0,
        streams_loading: false,
        streams_status: String::new(),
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
        sync_gen: 0,
        sync_for: None,
        sync_loading: false,
        sync_error: false,
        sync_captured_ms: None,
        sync_cues: Vec::new(),
        bar_visible: false,
        last_activity_seen: 0,
        last_bar_geom: (0, 0, 0, 0),
        last_pos_secs: 0,
        last_dur_secs: 0,
        main_hwnd: 0,
        last_main_size: (0, 0),
        nav_hist: Vec::new(),
        nav_idx: 0,
        nav_silent: false,
        video_host_hwnd: 0,
        last_child_scan_ms: 0,
        streams_from_detail: false,
        addon_logos: Vec::new(),
        auto_marked: false,
        last_progress_sync: Instant::now(),
        gpu_adapters: Vec::new(),
        addons: Vec::new(),
        addons_busy: false,
        addons_status: String::new(),
        addons_sig: None,
        images: HashMap::new(),
        pending_images: Vec::new(),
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
        app.on_settings_save_server(move |url| {
            guard(|| c.borrow_mut().save_server(&url));
        });
        let c = ctl.clone();
        app.on_settings_reset_server(move || {
            guard(|| c.borrow_mut().reset_server());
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

    let timer = Timer::default();
    {
        let c = ctl.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
            if let Ok(mut ctl) = c.try_borrow_mut() {
                guard(|| ctl.tick());
            }
        });
    }
    std::mem::forget(timer);

    app.show().expect("Failed to show main window");
    let hwnd = win::hwnd_from_window(&app.window());
    if hwnd != 0 {
        MAIN_HWND.store(hwnd, std::sync::atomic::Ordering::SeqCst);
        let tx = ctl.borrow().tx.clone();
        win::install_shell_hook(hwnd, tx);
    }
    ctl.borrow_mut().spawn_auth_status();

    slint::run_event_loop().expect("Slint event loop failed");
}
