//! Nuvio TV (Android TV) brugerflade.
//!
//! TV-appen bruger den samme backend som desktop-appen (login, private
//! servere, indstillinger, kataloger, fortsæt, søgning, bibliotek, detaljer
//! og streams), men har sin egen Slint-UI bygget til fjernbetjening: venstre
//! navigation, fokusramme, D-pad og OK/Tilbage. Al tekst og alle modeller
//! kommer fra Rust. TV-UI'et kan også køres som et almindeligt Windows-vindue
//! med `cargo run --bin nuvio-tv` til test.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use slint::{
    ComponentHandle, Image, ModelRc, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel,
};

use nuvio_core::integrations::addons::{AddonClient, AddonManifest, MetaPreview};
use nuvio_core::storage::{AppPaths, CacheStore, KvStore};

use crate::tv_settings::{self, Kind, RowView};

include!(concat!(env!("OUT_DIR"), "/tv_ui.rs"));

const PAGE_LOGIN: i32 = 0;
const PAGE_HOME: i32 = 1;
const PAGE_CONTINUE: i32 = 2;
const PAGE_SEARCH: i32 = 3;
const PAGE_LIBRARY: i32 = 4;
const PAGE_SETTINGS: i32 = 5;
const PAGE_ADDONS: i32 = 6;
const PAGE_DETAIL: i32 = 7;
const PAGE_STREAMS: i32 = 8;
const PAGE_PROFILES: i32 = 9;

/// Siderne i venstre navigation, i samme rækkefølge som knapperne.
const NAV_PAGES: [i32; 6] = [
    PAGE_HOME,
    PAGE_CONTINUE,
    PAGE_SEARCH,
    PAGE_LIBRARY,
    PAGE_SETTINGS,
    PAGE_ADDONS,
];
const NAV_COUNT: usize = NAV_PAGES.len();

/// Højden af en poster-række inkl. mellemrum (matcher `PosterRowView`).
const ROW_H: f32 = 326.0;
/// Bredden af et kort inkl. mellemrum (matcher `PosterCard`).
const CARD_W: f32 = 188.0;
/// Højden af en indstillingsrække inkl. mellemrum (matcher `TvRowView`).
const SET_ROW_H: f32 = 118.0;
/// Antal kort pr. række i Fortsæt- og Bibliotek-visningen.
const CARDS_PER_GRID_ROW: usize = 7;
/// Synlige kort før rækken skubber sig selv.
const VISIBLE_CARDS: usize = 6;
/// Synlige rækker i en liste (indstillinger, afsnit, streams).
const VISIBLE_LIST_ROWS: usize = 7;

// ---------------------------------------------------------------------------
// Hændelser fra backend (samme form som desktop-UI'et læser).
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct CwItemEv {
    #[serde(rename = "gen", default)]
    run_id: u64,
    order: usize,
    card: crate::ContinueWatchingCard,
}

#[derive(Deserialize)]
struct CwDoneEv {
    #[serde(rename = "gen", default)]
    run_id: u64,
}

#[derive(Deserialize)]
struct CwUpdateEv {
    #[serde(rename = "gen", default)]
    run_id: u64,
    card: crate::ContinueWatchingCard,
}

#[derive(Deserialize)]
struct CwPlanItem {
    order: usize,
    card: crate::ContinueWatchingCard,
}

#[derive(Deserialize)]
struct CwPlanEv {
    #[serde(rename = "gen", default)]
    run_id: u64,
    #[serde(default)]
    items: Vec<CwPlanItem>,
}

#[derive(Deserialize)]
struct CwSettledEv {
    #[serde(rename = "gen", default)]
    run_id: u64,
}

#[derive(Deserialize)]
struct SearchSectionEv {
    seq: u64,
    section: crate::CatalogSection,
}

#[derive(Deserialize)]
struct SearchDoneEv {
    seq: u64,
}

#[derive(Deserialize)]
struct StreamsDoneEv {
    #[serde(rename = "gen", default)]
    generation: u64,
}

#[derive(Deserialize)]
struct StreamGroupEv {
    #[serde(default)]
    search_gen: u64,
    #[serde(default)]
    addon_name: String,
    #[serde(default)]
    streams: Vec<StreamEv>,
}

#[derive(Deserialize)]
struct StreamEv {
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
struct ActiveScrapersEv {
    #[serde(rename = "gen", default)]
    generation: u64,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    answered: u64,
    #[serde(default)]
    failed: u64,
}

// ---------------------------------------------------------------------------
// Modeller og tilstand.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct DetailTarget {
    media_type: String,
    id: String,
    title: String,
}

#[derive(Clone)]
struct CardData {
    key: String,
    title: String,
    subtitle: String,
    image_url: String,
    progress: f32,
    badge: String,
    open: Option<DetailTarget>,
}

struct RowData {
    key: String,
    title: String,
    subtitle: String,
    cards: Vec<CardData>,
}

struct LibraryItem {
    id: String,
    media_type: String,
    title: String,
    poster: Option<String>,
}

#[derive(Clone)]
struct Episode {
    season: i32,
    episode: i32,
    title: String,
    overview: String,
}

#[derive(Clone)]
struct DetailData {
    media_type: String,
    id: String,
    title: String,
    meta_line: String,
    overview: String,
    videos: Vec<Episode>,
}

struct StreamCtx {
    media_type: String,
    id: String,
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
    episode_title: Option<String>,
}

#[derive(Clone)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct StreamEntry {
    name: String,
    detail: String,
    addon_name: String,
    url: String,
    headers: Vec<(String, String)>,
    playable: bool,
}

#[derive(Clone)]
struct EditState {
    purpose: EditPurpose,
}

#[derive(Clone)]
enum EditPurpose {
    LoginServer,
    SettingsServer,
    Email,
    Password,
    Search,
    AddonUrl,
    SettingText { id: &'static str },
}

enum Msg {
    Auth(Result<crate::AuthStatusResponse, String>),
    ServerSaved(Result<(), String>),
    SignedOut(Result<(), String>),
    HomeStarted(u64, Result<crate::HomeCatalogStartAck, String>),
    ContinueStarted(u64, Result<(), String>),
    SearchStarted(Result<(), String>),
    Addons(Result<Vec<crate::StoredAddon>, String>, String),
    LibraryToggled(Result<bool, String>),
    Meta {
        generation: u64,
        result: Result<Value, String>,
    },
    StreamsStarted(Result<(), String>),
    ProfileLibrary(u64, Result<Vec<Value>, String>),
    ProfileAddons(u64, Result<Option<Vec<crate::StoredAddon>>, String>),
    ProfileWatched(u64, Result<Vec<String>, String>),
    ImageReady,
}

enum AddonAct {
    AddNew,
    Toggle(String, bool),
    Refresh(String),
    Remove(String),
}

enum DetailAct {
    Play {
        season: Option<i32>,
        episode: Option<i32>,
        episode_title: Option<String>,
    },
    ToggleLibrary,
}

struct NavIcons {
    home: Image,
    cont: Image,
    search: Image,
    library: Image,
    settings: Image,
    addons: Image,
}

fn load_icons() -> NavIcons {
    fn svg(data: &'static [u8]) -> Image {
        Image::load_from_svg_data(data).unwrap_or_default()
    }
    NavIcons {
        home: svg(include_bytes!("../ui-native/icons/home.svg")),
        cont: svg(include_bytes!("../ui-native/icons/continue.svg")),
        search: svg(include_bytes!("../ui-native/icons/search.svg")),
        library: svg(include_bytes!("../ui-native/icons/library.svg")),
        settings: svg(include_bytes!("../ui-native/icons/settings.svg")),
        addons: svg(include_bytes!("../ui-native/icons/add.svg")),
    }
}

fn model_rc<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

fn shared(s: &str) -> SharedString {
    SharedString::from(s.to_string())
}

fn decode_scaled_rgba(bytes: &[u8], max_w: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let max_h = max_w.saturating_mul(3);
    let img = if w > max_w || h > max_h {
        img.resize(max_w, max_h, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    Ok((rgba.into_raw(), w, h))
}

fn json_i64(v: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        match v.get(*k) {
            Some(Value::Number(n)) => {
                if let Some(i) = n.as_i64() {
                    return Some(i);
                }
            }
            Some(Value::String(s)) => {
                if let Ok(i) = s.trim().parse::<i64>() {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn json_text(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn parse_detail(
    media_type: &str,
    id: &str,
    fallback_title: &str,
    v: &Value,
) -> DetailData {
    let title = json_text(v, &["name", "title"]).unwrap_or_else(|| fallback_title.to_string());
    let overview = json_text(v, &["description", "overview"]).unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = json_text(v, &["releaseInfo", "release_info", "releaseinfo"]) {
        parts.push(s);
    }
    if let Some(s) = json_text(v, &["imdbRating", "imdb_rating"]) {
        parts.push(format!("★ {s}"));
    }
    if let Some(genres) = v.get("genres").and_then(|x| x.as_array()) {
        let list: Vec<&str> = genres.iter().filter_map(|g| g.as_str()).collect();
        if !list.is_empty() {
            parts.push(list.join(", "));
        }
    }
    let mut videos = Vec::new();
    if let Some(arr) = v.get("videos").and_then(|x| x.as_array()) {
        for item in arr {
            let season = json_i64(item, &["season"]).unwrap_or(0) as i32;
            let episode = json_i64(item, &["episode", "number"]).unwrap_or(0) as i32;
            if episode <= 0 && season <= 0 {
                continue;
            }
            let ep_title = json_text(item, &["title", "name"]).unwrap_or_default();
            let ep_overview = json_text(item, &["overview", "description"]).unwrap_or_default();
            videos.push(Episode {
                season,
                episode,
                title: ep_title,
                overview: ep_overview,
            });
        }
    }
    videos.sort_by_key(|e| (e.season, e.episode));
    DetailData {
        media_type: media_type.to_string(),
        id: id.to_string(),
        title,
        meta_line: parts.join(" · "),
        overview,
        videos,
    }
}

fn parse_library_item(v: &Value) -> Option<LibraryItem> {
    let id = json_text(v, &["content_id", "id"])?;
    let media_type =
        json_text(v, &["content_type", "type"]).unwrap_or_else(|| "movie".to_string());
    let title = json_text(v, &["title", "name"]).unwrap_or_default();
    let poster = json_text(v, &["poster", "image"]);
    Some(LibraryItem {
        id,
        media_type,
        title,
        poster,
    })
}

// ---------------------------------------------------------------------------
// Demotilstand (Windows-preview med `--demo`): eksempeldata uden login/server.
// ---------------------------------------------------------------------------

struct DemoTitle {
    id: &'static str,
    media_type: &'static str,
    title: &'static str,
    year: &'static str,
    rating: &'static str,
    genres: &'static str,
    overview: &'static str,
    seasons: u32,
    episodes: u32,
}

const DEMO_TITLES: &[DemoTitle] = &[
    DemoTitle {
        id: "demo:nordlys",
        media_type: "movie",
        title: "Nordlys over Island",
        year: "2024",
        rating: "7.8",
        genres: "Drama, Rejse",
        overview: "En ung fotograf rejser til Island for at fange nordlyset og finder mere, end hun søgte.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:station",
        media_type: "movie",
        title: "Den Sidste Station",
        year: "2023",
        rating: "7.1",
        genres: "Thriller, Krimi",
        overview: "Et nattog stopper på en station, der ikke findes på kortet. Ingen af passagererne kan blive enige om, hvornår de steg på.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:kbh2099",
        media_type: "movie",
        title: "København 2099",
        year: "2025",
        rating: "8.0",
        genres: "Sci-fi, Action",
        overview: "I en by af glas og regn jagter en tidligere betjent et signal, der kan slukke hele byen.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:havet",
        media_type: "movie",
        title: "Havets Dyb",
        year: "2022",
        rating: "6.9",
        genres: "Dokumentar, Natur",
        overview: "Følg livet i de mørke lag under overfladen, hvor lyset aldrig når ned.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:vinter",
        media_type: "movie",
        title: "Vinterhjerte",
        year: "2024",
        rating: "7.4",
        genres: "Romantik, Drama",
        overview: "To fremmede mødes på en sneklædt station juleaften, og et år senere står de samme steder igen.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:skoven",
        media_type: "movie",
        title: "Skyggerne i Skoven",
        year: "2021",
        rating: "6.5",
        genres: "Gyser, Mystik",
        overview: "En gruppe venner tager på sheltertur i en skov, hvor fuglene forstummer ved solnedgang.",
        seasons: 0,
        episodes: 0,
    },
    DemoTitle {
        id: "demo:nordvest",
        media_type: "series",
        title: "Nordvest",
        year: "2024",
        rating: "8.3",
        genres: "Krimi, Drama",
        overview: "En erfaren efterforsker og en ung betjent dækker et nabolag, hvor alle kender alle, men ingen fortæller sandheden.",
        seasons: 2,
        episodes: 4,
    },
    DemoTitle {
        id: "demo:faeroerne",
        media_type: "series",
        title: "Færøerne Nu",
        year: "2023",
        rating: "7.6",
        genres: "Dokumentar, Rejse",
        overview: "En rejse gennem øerne, hvor vejret skifter hurtigere end menneskene.",
        seasons: 1,
        episodes: 3,
    },
    DemoTitle {
        id: "demo:tidsskred",
        media_type: "series",
        title: "Tidsskred",
        year: "2025",
        rating: "8.1",
        genres: "Sci-fi, Thriller",
        overview: "En forsker opdager, at hendes nabolag gentager den samme eftermiddag med små forskelle.",
        seasons: 1,
        episodes: 5,
    },
    DemoTitle {
        id: "demo:bageren",
        media_type: "series",
        title: "Bageren på Nørrebro",
        year: "2022",
        rating: "7.0",
        genres: "Komedie, Drama",
        overview: "Et gammelt bageri får ny ejer, og naboerne har meninger om alt fra surdej til udstillingsvindue.",
        seasons: 2,
        episodes: 3,
    },
    DemoTitle {
        id: "demo:graenseland",
        media_type: "series",
        title: "Grænseland",
        year: "2024",
        rating: "7.9",
        genres: "Drama, Krig",
        overview: "En familie deles af en ny grænse, og et gammelt brev tvinger dem til at vælge side.",
        seasons: 1,
        episodes: 4,
    },
    DemoTitle {
        id: "demo:vega",
        media_type: "series",
        title: "Rumstation Vega",
        year: "2023",
        rating: "7.2",
        genres: "Sci-fi, Eventyr",
        overview: "Besætningen på den sidste bemandede station i Solsystemet modtager et signal fra sig selv.",
        seasons: 1,
        episodes: 3,
    },
];

const DEMO_EMAIL: &str = "demo@nuvio.dk";

fn demo_index(id: &str) -> Option<usize> {
    DEMO_TITLES.iter().position(|t| t.id == id)
}

fn demo_poster_url(idx: usize) -> String {
    format!("demo://poster/{idx}")
}

fn demo_preview(idx: usize) -> MetaPreview {
    let t = &DEMO_TITLES[idx];
    MetaPreview {
        id: t.id.to_string(),
        r#type: t.media_type.to_string(),
        name: t.title.to_string(),
        poster: Some(demo_poster_url(idx)),
        banner: None,
        logo: None,
        poster_shape: "poster".to_string(),
        description: Some(t.overview.to_string()),
        release_info: Some(t.year.to_string()),
        imdb_rating: Some(t.rating.to_string()),
        genres: t
            .genres
            .split(',')
            .map(|g| g.trim().to_string())
            .filter(|g| !g.is_empty())
            .collect(),
        runtime: None,
    }
}

fn demo_section(key: &str, title: &str, order: usize, indices: &[usize]) -> crate::CatalogSection {
    crate::CatalogSection {
        order,
        key: key.to_string(),
        title: title.to_string(),
        addon_name: "Nuvio Demo".to_string(),
        manifest_url: "demo://nuvio".to_string(),
        media_type: "mixed".to_string(),
        catalog_id: key.to_string(),
        items: indices.iter().map(|&i| demo_preview(i)).collect(),
    }
}

fn demo_home_sections() -> Vec<crate::CatalogSection> {
    vec![
        demo_section("demo:popular", "Populært", 0, &[2, 6, 0, 8, 4, 10, 1, 3]),
        demo_section(
            "demo:trending",
            "Trending nu",
            1,
            &[6, 8, 2, 10, 5, 11, 4, 7],
        ),
        demo_section(
            "demo:new",
            "Nyt i denne uge",
            2,
            &[8, 2, 11, 4, 9, 1, 0, 6],
        ),
    ]
}

fn demo_profiles() -> Vec<crate::NuvioProfile> {
    let mk = |profile_index: i32, name: &str, color: &str| crate::NuvioProfile {
        id: format!("demo-profil-{profile_index}"),
        user_id: "demo".to_string(),
        profile_index,
        name: name.to_string(),
        avatar_color_hex: color.to_string(),
        avatar_id: None,
        avatar_url: None,
        profile_background_id: None,
        profile_background_url: None,
        uses_primary_addons: false,
        uses_primary_plugins: false,
        pin_enabled: false,
    };
    vec![
        mk(1, "Cronner", "#E8A91C"),
        mk(2, "Børn", "#1E88E5"),
        mk(3, "Filmklub", "#43A047"),
    ]
}

fn demo_search_sections(query: &str) -> HashMap<String, crate::CatalogSection> {
    let q = query.to_lowercase();
    let matches = |t: &DemoTitle| {
        t.title.to_lowercase().contains(&q)
            || t.genres.to_lowercase().contains(&q)
            || t.overview.to_lowercase().contains(&q)
            || t.year.contains(&q)
    };
    let movies: Vec<usize> = DEMO_TITLES
        .iter()
        .enumerate()
        .filter(|(_, t)| t.media_type == "movie" && matches(t))
        .map(|(i, _)| i)
        .collect();
    let series: Vec<usize> = DEMO_TITLES
        .iter()
        .enumerate()
        .filter(|(_, t)| t.media_type == "series" && matches(t))
        .map(|(i, _)| i)
        .collect();
    let mut sections = HashMap::new();
    if !movies.is_empty() {
        sections.insert(
            "demo:search:movie".to_string(),
            demo_section("demo:search:movie", "Film", 0, &movies),
        );
    }
    if !series.is_empty() {
        sections.insert(
            "demo:search:series".to_string(),
            demo_section("demo:search:series", "Serier", 1, &series),
        );
    }
    sections
}

fn demo_library_items() -> Vec<LibraryItem> {
    [6usize, 2, 4, 7, 8]
        .into_iter()
        .map(|i| LibraryItem {
            id: DEMO_TITLES[i].id.to_string(),
            media_type: DEMO_TITLES[i].media_type.to_string(),
            title: DEMO_TITLES[i].title.to_string(),
            poster: Some(demo_poster_url(i)),
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn demo_cw_card(
    idx: usize,
    season: Option<i32>,
    episode: Option<i32>,
    episode_title: Option<&str>,
    progress_percent: u8,
    remaining_minutes: Option<i64>,
    kind: &str,
    video_id: &str,
) -> crate::ContinueWatchingCard {
    let t = &DEMO_TITLES[idx];
    crate::ContinueWatchingCard {
        content_id: t.id.to_string(),
        content_type: t.media_type.to_string(),
        video_id: video_id.to_string(),
        season,
        episode,
        title: t.title.to_string(),
        episode_title: episode_title.map(str::to_string),
        artwork: None,
        poster: Some(demo_poster_url(idx)),
        background: None,
        logo: None,
        progress_percent,
        remaining_minutes,
        position_ms: progress_percent as i64 * 1000,
        duration_ms: 100_000,
        last_watched: 0,
        detail_id: t.id.to_string(),
        kind: kind.to_string(),
        released_ms: None,
        seed_at: 0,
        seed_season: None,
    }
}

fn demo_continue_cards() -> BTreeMap<usize, crate::ContinueWatchingCard> {
    let mut cards = BTreeMap::new();
    cards.insert(
        0,
        demo_cw_card(
            6,
            Some(2),
            Some(2),
            Some("Hemmeligheden"),
            42,
            Some(28),
            "progress",
            "demo:nordvest:2:2",
        ),
    );
    cards.insert(
        1,
        demo_cw_card(
            2,
            None,
            None,
            None,
            67,
            Some(41),
            "progress",
            "demo:kbh2099:movie",
        ),
    );
    cards.insert(
        2,
        demo_cw_card(
            8,
            Some(1),
            Some(2),
            Some("Sporet"),
            0,
            None,
            "next",
            "demo:tidsskred:1:2",
        ),
    );
    cards.insert(
        3,
        demo_cw_card(
            9,
            Some(1),
            Some(3),
            Some("Nye tider"),
            100,
            None,
            "done",
            "demo:bageren:1:3",
        ),
    );
    cards
}

fn demo_addons() -> Vec<crate::StoredAddon> {
    let mk = |slug: &str,
              name: &str,
              description: &str,
              version: &str,
              enabled: bool| crate::StoredAddon {
        manifest_url: format!("https://demo.invalid/{slug}/manifest.json"),
        manifest: AddonManifest {
            id: format!("org.demo.{slug}"),
            name: name.to_string(),
            description: description.to_string(),
            version: version.to_string(),
            logo_url: None,
            resources: Vec::new(),
            types: vec!["movie".to_string(), "series".to_string()],
            id_prefixes: Vec::new(),
            catalogs: Vec::new(),
            behavior_hints: Default::default(),
            transport_url: format!("https://demo.invalid/{slug}"),
        },
        enabled,
    };
    vec![
        mk(
            "catalog",
            "Cinemeta (demo)",
            "Kataloger og metadata til film og serier.",
            "1.4.2",
            true,
        ),
        mk(
            "streams",
            "Nuvio Streams (demo)",
            "Finder streams fra flere udbydere.",
            "0.9.8",
            true,
        ),
        mk(
            "subs",
            "OpenSubtitles (demo)",
            "Undertekster på dansk og engelsk.",
            "1.1.0",
            false,
        ),
    ]
}

fn demo_episode_title(idx: usize, season: u32, episode: u32) -> &'static str {
    const TITLES: &[&str] = &[
        "Mørke skyer",
        "Sporet",
        "Hemmeligheden",
        "Nye tider",
        "Grænsen",
        "Efterspil",
        "Under overfladen",
        "Det sidste tog",
    ];
    TITLES[(idx * 3 + season as usize * 2 + episode as usize) % TITLES.len()]
}

fn demo_detail(target: &DetailTarget) -> DetailData {
    let Some(idx) = demo_index(&target.id) else {
        return DetailData {
            media_type: target.media_type.clone(),
            id: target.id.clone(),
            title: target.title.clone(),
            meta_line: "2025 · ★ 7.5 · Demo".to_string(),
            overview: "Eksempeltitel i demotilstand.".to_string(),
            videos: Vec::new(),
        };
    };
    let t = &DEMO_TITLES[idx];
    let mut videos = Vec::new();
    if t.media_type == "series" {
        for season in 1..=t.seasons {
            for episode in 1..=t.episodes {
                videos.push(Episode {
                    season: season as i32,
                    episode: episode as i32,
                    title: demo_episode_title(idx, season, episode).to_string(),
                    overview: format!(
                        "S{}E{}: {} fortsætter historien i afsnit {} af sæson {}.",
                        season, episode, t.title, episode, season
                    ),
                });
            }
        }
    }
    DetailData {
        media_type: t.media_type.to_string(),
        id: t.id.to_string(),
        title: t.title.to_string(),
        meta_line: format!("{} · ★ {} · {}", t.year, t.rating, t.genres),
        overview: t.overview.to_string(),
        videos,
    }
}

fn demo_streams() -> Vec<StreamEntry> {
    let mk = |name: &str, detail: &str, url: &str, playable: bool| StreamEntry {
        name: name.to_string(),
        detail: detail.to_string(),
        addon_name: "Nuvio Demo".to_string(),
        url: url.to_string(),
        headers: Vec::new(),
        playable,
    };
    vec![
        mk(
            "Demo 1080p",
            "H.264 · 5.1 lyd · 2,3 GB",
            "https://demo.invalid/1080p.m3u8",
            true,
        ),
        mk(
            "Demo 720p",
            "H.264 · Stereo · 1,1 GB",
            "https://demo.invalid/720p.m3u8",
            true,
        ),
        mk(
            "Demo 4K HDR",
            "HEVC · 5.1 lyd · 8,4 GB",
            "https://demo.invalid/4k.m3u8",
            true,
        ),
        mk(
            "Demo Magnet",
            "Magnetlink (kan ikke afspilles på TV)",
            "magnet:?xt=urn:btih:demo",
            false,
        ),
    ]
}

/// Tegner en lille plakat (360x540) med gradient, sol/måne og bakker.
/// Den bruges i demotilstanden i stedet for billeder fra nettet.
fn demo_poster(seed: usize) -> Image {
    const W: u32 = 360;
    const H: u32 = 540;
    const PALETTES: [((u8, u8, u8), (u8, u8, u8), (u8, u8, u8)); 8] = [
        ((28, 43, 94), (10, 18, 42), (255, 179, 71)),
        ((107, 39, 55), (30, 12, 24), (255, 138, 101)),
        ((16, 78, 82), (6, 30, 36), (94, 234, 212)),
        ((52, 38, 94), (18, 12, 40), (196, 181, 253)),
        ((35, 71, 45), (10, 28, 18), (134, 239, 172)),
        ((94, 62, 24), (38, 22, 8), (253, 224, 71)),
        ((78, 30, 60), (26, 10, 22), (244, 114, 182)),
        ((25, 60, 105), (8, 22, 45), (125, 211, 252)),
    ];
    let (top, bottom, accent) = PALETTES[seed % PALETTES.len()];
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    let cx = (0.25 + 0.5 * (((seed * 37) % 100) as f32 / 100.0)) * W as f32;
    let cy = (0.18 + 0.22 * (((seed * 53) % 100) as f32 / 100.0)) * H as f32;
    let radius = 68.0 + ((seed * 13) % 46) as f32;
    let hill_base = 0.66 + 0.06 * (((seed * 29) % 100) as f32 / 100.0);
    let phase = seed as f32 * 0.9;
    for y in 0..H {
        for x in 0..W {
            let xf = x as f32;
            let yf = y as f32;
            let gy = yf / (H - 1) as f32;
            let mut cr = top.0 as f32 + (bottom.0 as f32 - top.0 as f32) * gy;
            let mut cg = top.1 as f32 + (bottom.1 as f32 - top.1 as f32) * gy;
            let mut cb = top.2 as f32 + (bottom.2 as f32 - top.2 as f32) * gy;

            // Sol eller måne med blød glød.
            let dx = xf - cx;
            let dy = yf - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < radius * 1.9 {
                let glow =
                    (1.0 - (dist - radius * 0.55) / (radius * 0.9)).clamp(0.0, 1.0) * 0.35;
                cr += (accent.0 as f32 - cr) * glow;
                cg += (accent.1 as f32 - cg) * glow;
                cb += (accent.2 as f32 - cb) * glow;
            }
            if dist <= radius {
                let disc = (radius - dist + 1.5).clamp(0.0, 1.0);
                let a = 0.18 + 0.82 * disc;
                cr += (accent.0 as f32 - cr) * a;
                cg += (accent.1 as f32 - cg) * a;
                cb += (accent.2 as f32 - cb) * a;
            }

            // Bakker i bunden.
            let hline = (hill_base
                + 0.035 * (xf * 0.017 + phase).sin()
                + 0.018 * (xf * 0.04 + phase * 1.7).sin())
                * H as f32;
            if yf > hline {
                let d = ((yf - hline) / (H as f32 - hline)).clamp(0.0, 1.0);
                let shade = 0.35 - 0.25 * d;
                cr *= 1.0 - shade;
                cg *= 1.0 - shade;
                cb *= 1.0 - shade;
                cr += accent.0 as f32 * 0.06 * (1.0 - d);
                cg += accent.1 as f32 * 0.06 * (1.0 - d);
                cb += accent.2 as f32 * 0.06 * (1.0 - d);
            } else if seed % 2 == 0 && ((x * 13 + y * 7 + seed as u32 * 31) % 991) == 0 {
                // Stjerner i nattehimlen.
                cr = 235.0;
                cg = 238.0;
                cb = 247.0;
            }

            let idx = ((y * W + x) * 4) as usize;
            rgba[idx] = cr.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = cg.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = cb.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    let buffer = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, W, H);
    Image::from_rgba8(buffer)
}

// ---------------------------------------------------------------------------
// TV-tilstand.
// ---------------------------------------------------------------------------

struct Tvm {
    app: slint::Weak<TvApp>,
    rt: tokio::runtime::Handle,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    rx_ui: Receiver<crate::bridge::UiEvent>,
    img_client: reqwest::Client,
    img_ready: Arc<Mutex<HashMap<String, (Vec<u8>, u32, u32)>>>,
    images: HashMap<String, Image>,
    img_requested: HashSet<String>,
    icons: NavIcons,
    timer: Option<Timer>,
    #[cfg(target_os = "android")]
    android_app: slint::android::AndroidApp,
    dirty: bool,
    demo: bool,

    // Indstillinger og konto
    settings: crate::DesktopSettings,
    lang_en: bool,
    applied_theme: (String, bool),
    auth_email: Option<String>,
    is_guest: bool,
    profiles: Vec<crate::NuvioProfile>,
    active_profile_index: i32,
    /// Hvor profilvælgeren blev åbnet fra: 0 = opstart, ellers en side.
    profile_from: i32,
    /// Øges ved hvert profilskift, så svar fra den gamle profil ignoreres.
    profile_gen: u64,
    server_custom: bool,
    server_display: String,
    server_input: String,

    // Login-side
    login_focus: i32,
    login_email: String,
    login_password: String,
    login_status: String,
    login_error: String,
    login_busy: bool,

    // Navigation og sider
    page: i32,
    nav_focus: Option<usize>,

    // Poster-rækker (Hjem, Fortsæt, Bibliotek, søgeresultater)
    row_focus: (usize, usize),
    rows_scroll: f32,
    home_status: String,

    // Hjem
    previews: HashMap<String, MetaPreview>,
    home_sections: HashMap<String, crate::CatalogSection>,
    home_loading: bool,
    home_done: bool,

    // Fortsæt
    cw_gen: u64,
    cw_pending: bool,
    cw_cards: BTreeMap<usize, crate::ContinueWatchingCard>,
    cw_stage: BTreeMap<usize, crate::ContinueWatchingCard>,

    // Søgning
    search_query: String,
    search_seq: u64,
    search_on_query: bool,
    search_sections: HashMap<String, crate::CatalogSection>,
    search_loading: bool,
    search_status: String,

    // Bibliotek
    library_items: Vec<LibraryItem>,

    // Indstillinger
    set_sec: usize,
    set_focus_nav: bool,
    set_row: usize,
    set_scroll: f32,
    set_status: String,

    // Addons
    addons: Vec<crate::StoredAddon>,
    addons_status: String,

    // Detaljer
    detail: Option<DetailData>,
    detail_raw: Option<Value>,
    detail_from: i32,
    detail_status: String,
    detail_gen: u64,
    detail_loading: bool,

    // Streams
    streams_ctx: Option<StreamCtx>,
    streams_gen: u64,
    streams: Vec<StreamEntry>,
    streams_loading: bool,
    streams_status: String,
    streams_idle_status: String,

    // Fælles liste-fokus (addons, afsnit, streams)
    list_focus: usize,
    list_scroll: f32,

    // Skrivefelt
    edit: Option<EditState>,
    edit_tick: i32,
    focus_tick: i32,
}

impl Tvm {
    fn t(&self, da: &str, en: &str) -> String {
        if self.lang_en {
            en.to_string()
        } else {
            da.to_string()
        }
    }

    /// Slint-vinduet. `None` kun hvis vinduet er lukket.
    fn ui(&self) -> TvApp {
        self.app.upgrade().expect("TV-vinduet er lukket")
    }

    // ----- livscyklus -----

    fn startup(&mut self) {
        if self.demo {
            self.start_demo();
            return;
        }
        self.page = PAGE_LOGIN;
        self.nav_focus = None;
        let kv = &crate::bridge::state_ref().kv;
        if let Some(cfg) = crate::load_server_config_inner(kv) {
            self.set_server_info(&cfg);
        }
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::get_auth_status(state).await;
            let _ = tx.send(Msg::Auth(res));
        });
        self.dirty = true;
    }

    /// Fylder appen med eksempeldata, så hele TV-UI'et kan ses uden login,
    /// netværk og server (bruges af Windows-preview med `--demo`).
    fn start_demo(&mut self) {
        self.auth_email = Some(DEMO_EMAIL.to_string());
        self.is_guest = false;
        self.profiles = demo_profiles();
        self.active_profile_index = 1;
        self.profile_from = 0;
        self.login_busy = false;
        self.login_error.clear();
        self.login_status.clear();
        self.server_custom = false;
        self.server_display.clear();
        self.server_input.clear();
        self.reload_settings();
        for i in 0..DEMO_TITLES.len() {
            self.images.insert(demo_poster_url(i), demo_poster(i));
        }
        self.library_items = demo_library_items();
        self.addons = demo_addons();
        self.demo_reset_home();
        self.page = PAGE_HOME;
        self.nav_focus = None;
        self.row_focus = (0, 0);
        self.rows_scroll = 0.0;
        self.list_focus = 0;
        self.list_scroll = 0.0;
        self.search_query.clear();
        self.search_seq = 0;
        self.search_on_query = true;
        self.search_sections.clear();
        self.search_loading = false;
        self.search_status.clear();
        self.detail = None;
        self.detail_raw = None;
        self.detail_status.clear();
        self.streams_ctx = None;
        self.streams.clear();
        self.streams_loading = false;
        self.streams_status.clear();
        self.streams_idle_status.clear();
        self.set_status.clear();
        #[cfg(not(target_os = "android"))]
        if let Ok(start) = std::env::var("NUVIO_TV_DEMO_PAGE") {
            self.demo_goto(&start);
        }
        self.dirty = true;
    }

    /// Springer direkte til en side i demotilstanden. Bruges til skærmbilleder
    /// og visuel test: `NUVIO_TV_DEMO_PAGE=settings` (eller home, continue,
    /// search, library, addons, detail, streams).
    #[cfg(not(target_os = "android"))]
    fn demo_goto(&mut self, page: &str) {
        match page.trim().to_lowercase().as_str() {
            "continue" => self.page = PAGE_CONTINUE,
            "search" => {
                self.page = PAGE_SEARCH;
                self.search_query = "nord".to_string();
                self.search_sections = demo_search_sections(&self.search_query);
                self.search_on_query = false;
            }
            "library" => self.page = PAGE_LIBRARY,
            "profiles" => {
                self.page = PAGE_PROFILES;
                self.nav_focus = None;
                self.profile_from = PAGE_SETTINGS;
                self.list_focus = self.profile_focus_index();
                self.list_scroll = 0.0;
            }
            "settings" => {
                self.page = PAGE_SETTINGS;
                self.set_focus_nav = false;
                self.set_sec = 0;
                self.set_row = 0;
            }
            "addons" => self.page = PAGE_ADDONS,
            "detail" => {
                self.open_detail(DetailTarget {
                    media_type: "series".to_string(),
                    id: "demo:nordvest".to_string(),
                    title: "Nordvest".to_string(),
                });
            }
            "streams" => {
                // Åbn detaljesiden først, så Tilbage fra Streams viser Nordvest.
                self.open_detail(DetailTarget {
                    media_type: "series".to_string(),
                    id: "demo:nordvest".to_string(),
                    title: "Nordvest".to_string(),
                });
                self.open_streams(StreamCtx {
                    media_type: "series".to_string(),
                    id: "demo:nordvest".to_string(),
                    title: "Nordvest".to_string(),
                    season: Some(2),
                    episode: Some(2),
                    episode_title: Some("Hemmeligheden".to_string()),
                });
            }
            _ => self.page = PAGE_HOME,
        }
    }

    fn demo_reset_home(&mut self) {
        self.home_sections.clear();
        for sec in demo_home_sections() {
            self.insert_home_section(sec);
        }
        self.home_loading = false;
        self.home_done = true;
        self.home_status = self.t(
            "Demotilstand: eksempeldata uden server. Brug piletaster, OK og Tilbage.",
            "Demo mode: sample data without a server. Use arrow keys, OK and Back.",
        );
        self.cw_cards = demo_continue_cards();
        self.cw_stage.clear();
        self.cw_pending = false;
    }

    fn set_server_info(&mut self, cfg: &crate::ServerConfigState) {
        self.server_custom = cfg.is_custom;
        self.server_display = if cfg.is_custom {
            cfg.discovery_url
                .clone()
                .unwrap_or_else(|| cfg.backend_url.clone())
        } else {
            String::new()
        };
        self.server_input = self.server_display.clone();
    }

    fn reload_settings(&mut self) {
        self.settings = crate::load_settings_inner(&crate::bridge::state_ref().kv);
        self.lang_en = self.settings.app_language.eq_ignore_ascii_case("en");
    }

    fn apply_theme_if_needed(&mut self) {
        let key = crate::normalize_ui_theme(&self.settings.theme).to_string();
        let amoled = self.settings.amoled_black;
        if self.applied_theme.0 == key && self.applied_theme.1 == amoled {
            return;
        }
        let p = crate::theme_palette(&key, amoled);
        let app = self.ui();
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
        self.applied_theme = (key, amoled);
    }

    /// Går ind i selve appen efter login eller gæst. Når kontoen har flere
    /// profiler, vises profilvælgeren først, så profilen let kan vælges på TV'et.
    fn finish_login(&mut self, auth: crate::AuthStatusResponse) {
        self.login_busy = false;
        self.login_error.clear();
        self.login_status.clear();
        self.login_password.clear();
        self.auth_email = auth.email.clone();
        self.is_guest = auth.is_guest && !auth.signed_in;
        self.profiles = auth.profiles.clone();
        self.active_profile_index = auth.active_profile_index;
        if let Some(cfg) = &auth.server {
            self.set_server_info(cfg);
        }
        self.reload_settings();
        if self.profiles.len() > 1 {
            self.profile_from = 0;
            self.page = PAGE_PROFILES;
            self.nav_focus = None;
            self.list_focus = self.profile_focus_index();
            self.list_scroll = 0.0;
            self.set_focus_nav = false;
            self.set_status.clear();
            self.dirty = true;
        } else {
            self.enter_shell();
        }
    }

    /// Går ind i appen på Hjem og nulstiller alt profilbestemt indhold, så en
    /// ny profil aldrig viser den gamle profils data i et øjeblik.
    fn enter_shell(&mut self) {
        self.profile_gen = self.profile_gen.wrapping_add(1);
        let profile_gen = self.profile_gen;
        self.page = PAGE_HOME;
        self.nav_focus = None;
        self.row_focus = (0, 0);
        self.rows_scroll = 0.0;
        self.list_focus = 0;
        self.list_scroll = 0.0;
        self.home_sections.clear();
        self.home_status.clear();
        self.home_done = false;
        self.home_loading = true;
        self.cw_cards.clear();
        self.cw_stage.clear();
        self.cw_pending = false;
        self.previews.clear();
        self.search_seq += 1;
        self.search_query.clear();
        self.search_on_query = true;
        self.search_sections.clear();
        self.search_loading = false;
        self.search_status.clear();
        self.detail_gen += 1;
        self.detail = None;
        self.detail_raw = None;
        self.detail_status.clear();
        self.detail_loading = false;
        self.streams_gen += 1;
        self.streams_ctx = None;
        self.streams.clear();
        self.streams_loading = false;
        self.streams_status.clear();
        self.streams_idle_status.clear();
        self.addons_status.clear();
        self.set_status.clear();
        self.set_focus_nav = true;
        self.edit = None;
        if self.demo {
            self.library_items = demo_library_items();
            self.addons = demo_addons();
            self.start_home();
            self.start_continue();
        } else {
            // Stop the old profile's home batch and drop queued UI events from
            // it before the new profile starts loading.
            crate::bridge::state_ref()
                .home_catalog_gen
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            while self.rx_ui.try_recv().is_ok() {}
            self.library_items.clear();
            self.load_library();
            self.addons =
                crate::list_addons(crate::bridge::app_state()).unwrap_or_default();
            self.spawn_profile_sync(profile_gen);
            self.start_home();
        }
        self.dirty = true;
    }

    /// Henter den nye profils bibliotek, cloud-addons og set-historik. Fortsæt
    /// starter først, når set-historikken er hentet; Hjem genstartes, når
    /// cloud-addons er klar.
    fn spawn_profile_sync(&mut self, profile_gen: u64) {
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::pull_account_library(state).await;
            let _ = tx.send(Msg::ProfileLibrary(profile_gen, res));
        });
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::sync_addons_from_cloud(state).await;
            let _ = tx.send(Msg::ProfileAddons(profile_gen, res));
        });
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::list_watched_keys(state).await;
            let _ = tx.send(Msg::ProfileWatched(profile_gen, res));
        });
    }

    // ----- hjem og fortsæt -----

    fn start_home(&mut self) {
        if self.demo {
            self.demo_reset_home();
            self.dirty = true;
            return;
        }
        self.home_loading = true;
        self.home_done = false;
        let profile_gen = self.profile_gen;
        let app_handle = crate::bridge::app_handle();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res =
                crate::start_home_catalogs(app_handle, crate::bridge::app_state(), Some(false))
                    .await;
            let _ = tx.send(Msg::HomeStarted(profile_gen, res));
        });
    }

    fn start_continue(&mut self) {
        if self.demo {
            self.cw_cards = demo_continue_cards();
            self.cw_stage.clear();
            self.cw_pending = false;
            self.dirty = true;
            return;
        }
        self.cw_gen += 1;
        let generation = self.cw_gen;
        let profile_gen = self.profile_gen;
        self.cw_pending = true;
        self.cw_stage.clear();
        let app_handle = crate::bridge::app_handle();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res =
                crate::start_continue_watching(app_handle, crate::bridge::app_state(), generation).await;
            let _ = tx.send(Msg::ContinueStarted(profile_gen, res.map(|_| ())));
        });
    }

    fn remember_previews(&mut self, section: &crate::CatalogSection) {
        for it in &section.items {
            self.previews
                .insert(format!("{}|{}", it.r#type, it.id), it.clone());
        }
    }

    fn insert_home_section(&mut self, sec: crate::CatalogSection) {
        self.remember_previews(&sec);
        self.home_sections.insert(sec.key.clone(), sec);
    }

    fn cw_card_data(&self, c: &crate::ContinueWatchingCard) -> CardData {
        let code = match (c.season, c.episode) {
            (Some(s), Some(e)) => format!("S{s}E{e}"),
            _ => String::new(),
        };
        let badge = if c.kind == "next" {
            self.t("Næste", "Next")
        } else if c.kind == "done" {
            self.t("Set", "Watched")
        } else if let Some(m) = c.remaining_minutes {
            format!("{m} min")
        } else {
            code
        };
        let image = c
            .poster
            .clone()
            .or_else(|| c.background.clone())
            .or_else(|| c.artwork.clone())
            .unwrap_or_default();
        let detail_id = if c.detail_id.is_empty() {
            c.content_id.clone()
        } else {
            c.detail_id.clone()
        };
        CardData {
            key: format!("{}:{}", c.content_id, c.video_id),
            title: c.title.clone(),
            subtitle: c.episode_title.clone().unwrap_or_default(),
            image_url: image,
            progress: (c.progress_percent as f32 / 100.0).clamp(0.0, 1.0),
            badge,
            open: Some(DetailTarget {
                media_type: c.content_type.clone(),
                id: detail_id,
                title: c.title.clone(),
            }),
        }
    }

    fn catalog_rows(
        &self,
        sections: &HashMap<String, crate::CatalogSection>,
    ) -> Vec<RowData> {
        let mut list: Vec<&crate::CatalogSection> = sections.values().collect();
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.key.cmp(&b.key)));
        list.into_iter()
            .map(|s| RowData {
                key: s.key.clone(),
                title: s.title.clone(),
                subtitle: s.addon_name.clone(),
                cards: s
                    .items
                    .iter()
                    .map(|it| CardData {
                        key: format!("{}:{}", it.r#type, it.id),
                        title: it.name.clone(),
                        subtitle: String::new(),
                        image_url: it
                            .poster
                            .clone()
                            .or_else(|| it.banner.clone())
                            .unwrap_or_default(),
                        progress: 0.0,
                        badge: String::new(),
                        open: Some(DetailTarget {
                            media_type: it.r#type.clone(),
                            id: it.id.clone(),
                            title: it.name.clone(),
                        }),
                    })
                    .collect(),
            })
            .collect()
    }

    fn chunk_rows(&self, key: &str, title: &str, cards: Vec<CardData>) -> Vec<RowData> {
        cards
            .chunks(CARDS_PER_GRID_ROW)
            .enumerate()
            .map(|(i, chunk)| RowData {
                key: format!("{key}:{i}"),
                title: if i == 0 {
                    title.to_string()
                } else {
                    String::new()
                },
                subtitle: String::new(),
                cards: chunk.to_vec(),
            })
            .collect()
    }

    fn current_rows(&self) -> Vec<RowData> {
        match self.page {
            PAGE_HOME => {
                let mut rows = Vec::new();
                let cw: Vec<&crate::ContinueWatchingCard> = self
                    .cw_cards
                    .values()
                    .take(crate::HOME_CONTINUE_LIMIT)
                    .collect();
                if !cw.is_empty() {
                    rows.push(RowData {
                        key: "continue".to_string(),
                        title: self.t("Fortsæt", "Continue"),
                        subtitle: String::new(),
                        cards: cw.into_iter().map(|c| self.cw_card_data(c)).collect(),
                    });
                }
                rows.extend(self.catalog_rows(&self.home_sections));
                rows
            }
            PAGE_CONTINUE => {
                let cards: Vec<CardData> = self
                    .cw_cards
                    .values()
                    .map(|c| self.cw_card_data(c))
                    .collect();
                self.chunk_rows("continue", &self.t("Fortsæt", "Continue"), cards)
            }
            PAGE_LIBRARY => {
                let cards: Vec<CardData> = self
                    .library_items
                    .iter()
                    .map(|it| CardData {
                        key: it.id.clone(),
                        title: it.title.clone(),
                        subtitle: String::new(),
                        image_url: it.poster.clone().unwrap_or_default(),
                        progress: 0.0,
                        badge: String::new(),
                        open: Some(DetailTarget {
                            media_type: it.media_type.clone(),
                            id: it.id.clone(),
                            title: it.title.clone(),
                        }),
                    })
                    .collect();
                self.chunk_rows("library", &self.t("Bibliotek", "Library"), cards)
            }
            PAGE_SEARCH => self.catalog_rows(&self.search_sections),
            _ => Vec::new(),
        }
    }

    fn load_library(&mut self) {
        if self.demo {
            return;
        }
        let raw = crate::load_local_library_inner(&crate::bridge::state_ref().kv);
        self.library_items = raw.iter().filter_map(parse_library_item).collect();
    }

    // ----- billeder -----

    fn request_image(&mut self, url: &str) {
        if url.is_empty()
            || self.images.contains_key(url)
            || self.img_requested.contains(url)
        {
            return;
        }
        self.img_requested.insert(url.to_string());
        let client = self.img_client.clone();
        let tx = self.tx.clone();
        let ready = self.img_ready.clone();
        let url = url.to_string();
        self.rt.spawn(async move {
            let Ok(resp) = client.get(&url).send().await else {
                return;
            };
            if !resp.status().is_success() {
                return;
            }
            let Ok(bytes) = resp.bytes().await else {
                return;
            };
            let bytes = bytes.to_vec();
            let decoded = tokio::task::spawn_blocking(move || decode_scaled_rgba(&bytes, 360)).await;
            if let Ok(Ok((rgba, w, h))) = decoded {
                if let Ok(mut map) = ready.lock() {
                    map.insert(url, (rgba, w, h));
                }
                let _ = tx.send(Msg::ImageReady);
            }
        });
    }

    fn drain_images(&mut self) -> bool {
        let items: Vec<(String, (Vec<u8>, u32, u32))> = {
            let Ok(mut map) = self.img_ready.lock() else {
                return false;
            };
            map.drain().collect()
        };
        if items.is_empty() {
            return false;
        }
        for (url, (rgba, w, h)) in items {
            if w == 0 || h == 0 || rgba.len() != (w as usize) * (h as usize) * 4 {
                continue;
            }
            let buffer = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, w, h);
            self.images.insert(url, Image::from_rgba8(buffer));
        }
        true
    }

    // ----- navigation -----

    fn focus_nav(&mut self) {
        let idx = NAV_PAGES
            .iter()
            .position(|p| *p == self.page)
            .unwrap_or(0);
        self.nav_focus = Some(idx);
        self.dirty = true;
    }

    fn open_nav(&mut self, idx: usize) {
        let Some(&page) = NAV_PAGES.get(idx) else {
            return;
        };
        self.page = page;
        self.nav_focus = None;
        self.row_focus = (0, 0);
        self.rows_scroll = 0.0;
        self.list_focus = 0;
        self.list_scroll = 0.0;
        match page {
            PAGE_HOME => {
                if !self.home_done && !self.home_loading {
                    self.start_home();
                }
            }
            PAGE_CONTINUE => {
                self.start_continue();
            }
            PAGE_SEARCH => {
                self.search_on_query = true;
            }
            PAGE_LIBRARY => {
                self.load_library();
            }
            PAGE_SETTINGS => {
                self.set_focus_nav = true;
                self.set_row = 0;
                self.set_scroll = 0.0;
            }
            PAGE_ADDONS => {
                if !self.demo {
                    self.addons =
                        crate::list_addons(crate::bridge::app_state()).unwrap_or_default();
                }
                self.addons_status.clear();
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn go_back(&mut self) {
        match self.page {
            PAGE_LOGIN => {}
            PAGE_HOME => {
                if self.nav_focus.is_none() {
                    self.focus_nav();
                }
            }
            PAGE_DETAIL => {
                self.page = self.detail_from;
                self.nav_focus = None;
                self.list_focus = 0;
                self.list_scroll = 0.0;
            }
            PAGE_STREAMS => {
                self.page = PAGE_DETAIL;
                self.nav_focus = None;
                self.list_focus = 0;
                self.list_scroll = 0.0;
            }
            PAGE_SETTINGS => {
                if self.nav_focus.is_some() {
                    self.page = PAGE_HOME;
                    self.nav_focus = None;
                    self.row_focus = (0, 0);
                    self.rows_scroll = 0.0;
                } else if !self.set_focus_nav {
                    self.set_focus_nav = true;
                } else {
                    self.focus_nav();
                }
            }
            PAGE_PROFILES => {
                if self.profile_from == PAGE_SETTINGS {
                    self.page = PAGE_SETTINGS;
                    self.nav_focus = None;
                    self.set_focus_nav = false;
                    self.list_focus = 0;
                    self.list_scroll = 0.0;
                }
            }
            _ => {
                self.page = PAGE_HOME;
                self.nav_focus = None;
                self.row_focus = (0, 0);
                self.rows_scroll = 0.0;
            }
        }
        self.dirty = true;
    }

    // ----- login -----

    fn open_edit(
        &mut self,
        purpose: EditPurpose,
        title: &str,
        placeholder: &str,
        secret: bool,
        initial: &str,
    ) {
        self.edit = Some(EditState {
            purpose: purpose.clone(),
        });
        self.ui().set_edit_title(shared(title));
        self.ui().set_edit_placeholder(shared(placeholder));
        self.ui().set_edit_secret(secret);
        self.ui().set_edit_text(shared(initial));
        self.ui().set_edit_open(true);
        self.edit_tick += 1;
        self.ui().set_edit_tick(self.edit_tick);
    }

    fn close_edit(&mut self) {
        self.edit = None;
        self.ui().set_edit_open(false);
        self.focus_tick += 1;
        self.ui().set_focus_tick(self.focus_tick);
    }

    fn on_edit_accepted(&mut self) {
        if self.edit.is_none() {
            return;
        }
        let text = self.ui().get_edit_text().to_string();
        let Some(edit) = self.edit.clone() else {
            return;
        };
        self.close_edit();
        match edit.purpose {
            EditPurpose::LoginServer => {
                self.server_input = text.trim().to_string();
                if self.server_input.is_empty() {
                    self.login_error = self.t(
                        "Skriv en server-URL, eller tryk Nulstil.",
                        "Enter a server URL, or press Reset.",
                    );
                } else {
                    self.save_server(Some(self.server_input.clone()));
                }
            }
            EditPurpose::SettingsServer => {
                let url = text.trim().to_string();
                if url.is_empty() {
                    self.set_status = self.t(
                        "Skriv en server-URL, eller vælg Nulstil.",
                        "Enter a server URL, or pick Reset.",
                    );
                } else {
                    self.save_server(Some(url));
                }
            }
            EditPurpose::Email => {
                self.login_email = text.trim().to_string();
            }
            EditPurpose::Password => {
                self.login_password = text;
            }
            EditPurpose::Search => {
                self.search_query = text.trim().to_string();
                if !self.search_query.is_empty() {
                    self.start_search();
                    return;
                }
            }
            EditPurpose::AddonUrl => {
                let url = text.trim().to_string();
                if !url.is_empty() {
                    if self.demo {
                        self.addons_status = self.t(
                            "Addons kan ikke tilføjes i demotilstand.",
                            "Add-ons cannot be added in demo mode.",
                        );
                    } else {
                        self.addons_status = self.t("Tilføjer addon…", "Adding add-on…");
                        let state = crate::bridge::app_state();
                        let tx = self.tx.clone();
                        self.rt.spawn(async move {
                            let res = crate::add_addon(state, url).await;
                            let list = match res {
                                Ok(_) => crate::list_addons(crate::bridge::app_state()),
                                Err(e) => Err(e),
                            };
                            let _ = tx.send(Msg::Addons(list, String::new()));
                        });
                    }
                }
            }
            EditPurpose::SettingText { id } => {
                self.apply_setting_value(id, &text);
            }
        }
        self.dirty = true;
    }

    fn on_edit_cancelled(&mut self) {
        self.close_edit();
    }

    fn save_server(&mut self, url: Option<String>) {
        if self.demo {
            let msg = self.t(
                "Serveren kan ikke skiftes i demotilstand.",
                "The server cannot be changed in demo mode.",
            );
            self.login_error = msg.clone();
            self.set_status = msg;
            self.dirty = true;
            return;
        }
        self.login_busy = true;
        self.login_error.clear();
        self.login_status = self.t("Forbinder…", "Connecting…");
        self.addons_status.clear();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::configure_server(state, url).await.map(|_| ());
            let _ = tx.send(Msg::ServerSaved(res));
        });
        self.dirty = true;
    }

    fn do_auth(&mut self, sign_up: bool) {
        if self.demo {
            self.login_error = self.t(
                "Log ind virker ikke i demotilstand.",
                "Sign-in does not work in demo mode.",
            );
            self.dirty = true;
            return;
        }
        let email = self.login_email.trim().to_string();
        let password = self.login_password.clone();
        if email.is_empty() || password.is_empty() {
            self.login_error = self.t(
                "Skriv både e-mail og adgangskode.",
                "Enter both email and password.",
            );
            self.dirty = true;
            return;
        }
        self.login_error.clear();
        self.login_busy = true;
        self.login_status = self.t("Logger ind…", "Signing in…");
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
        self.dirty = true;
    }

    fn do_guest(&mut self) {
        if self.demo {
            self.login_error = self.t(
                "Log ind virker ikke i demotilstand.",
                "Sign-in does not work in demo mode.",
            );
            self.dirty = true;
            return;
        }
        self.login_error.clear();
        self.login_busy = true;
        self.login_status = self.t("Logger ind…", "Signing in…");
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::continue_as_guest(state).await;
            let _ = tx.send(Msg::Auth(res));
        });
        self.dirty = true;
    }

    fn do_sign_out(&mut self) {
        if self.demo {
            self.set_status = self.t(
                "Log ud er slået fra i demotilstand.",
                "Sign out is disabled in demo mode.",
            );
            self.dirty = true;
            return;
        }
        self.set_status = self.t("Logger ud…", "Signing out…");
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::sign_out(state).await;
            let _ = tx.send(Msg::SignedOut(res));
        });
        self.dirty = true;
    }

    // ----- søgning -----

    fn start_search(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        if self.demo {
            self.search_sections = demo_search_sections(&query);
            self.search_loading = false;
            self.search_status.clear();
            self.search_on_query = false;
            self.row_focus = (0, 0);
            self.rows_scroll = 0.0;
            self.dirty = true;
            return;
        }
        self.search_seq += 1;
        let seq = self.search_seq;
        self.search_sections.clear();
        self.search_loading = true;
        self.search_status.clear();
        self.search_on_query = false;
        self.row_focus = (0, 0);
        self.rows_scroll = 0.0;
        let app_handle = crate::bridge::app_handle();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res =
                crate::start_addon_search(app_handle, crate::bridge::app_state(), query, seq).await;
            let _ = tx.send(Msg::SearchStarted(res.map(|_| ())));
        });
        self.dirty = true;
    }

    // ----- indstillinger -----

    fn settings_rows(&self) -> Vec<RowView> {
        let sec = tv_settings::SECTIONS
            .get(self.set_sec)
            .map(|s| s.key)
            .unwrap_or("look");
        let mut rows = tv_settings::rows_for(sec, &self.settings, self.lang_en);
        // Uden flere profiler er der intet at skifte til.
        if self.profiles.len() <= 1 {
            rows.retain(|r| r.id != "switch_profile");
        }
        rows
    }

    fn apply_setting_value(&mut self, id: &'static str, value: &str) {
        match tv_settings::set_value(id, &mut self.settings, value) {
            Ok(()) => match crate::save_settings(
                crate::bridge::app_state(),
                self.settings.clone(),
                None,
            ) {
                Ok(()) => {
                    self.set_status = self.t("Gemt.", "Saved.");
                }
                Err(e) => {
                    self.set_status = e;
                }
            },
            Err(e) => {
                self.set_status = e;
            }
        }
        self.lang_en = self.settings.app_language.eq_ignore_ascii_case("en");
        self.apply_theme_if_needed();
        self.dirty = true;
    }

    fn cycle_row_value(&mut self, row: &RowView, dir: i32) {
        let id = row.id;
        let new_value = match row.kind {
            Kind::Toggle => {
                if row.value == "1" {
                    "0".to_string()
                } else {
                    "1".to_string()
                }
            }
            Kind::Chips | Kind::Select => {
                if row.choices.is_empty() {
                    return;
                }
                let n = row.choices.len() as i32;
                let idx = row
                    .choices
                    .iter()
                    .position(|(k, _)| *k == row.value)
                    .unwrap_or(0) as i32;
                let next = (idx + dir).rem_euclid(n) as usize;
                row.choices[next].0.clone()
            }
            _ => return,
        };
        self.apply_setting_value(id, &new_value);
    }

    fn activate_setting(&mut self) {
        let rows = self.settings_rows();
        let Some(row) = rows.get(self.set_row).cloned() else {
            return;
        };
        match row.kind {
            Kind::Toggle | Kind::Chips | Kind::Select => self.cycle_row_value(&row, 1),
            Kind::Text => {
                let def = tv_settings::row_def(row.id);
                let initial = if row.secret {
                    // Hemmelige felter (API-nøgler, tokens) vises og redigeres
                    // som de er gemt, så de kan rettes.
                    tv_settings::value(row.id, &self.settings)
                } else {
                    row.value.clone()
                };
                let title = row.label.clone();
                let placeholder = if row.numeric {
                    if def.is_some_and(|d| d.numeric) {
                        self.t("Skriv et tal", "Enter a number")
                    } else {
                        String::new()
                    }
                } else {
                    self.t("Skriv her", "Type here")
                };
                self.open_edit(
                    EditPurpose::SettingText { id: row.id },
                    &title,
                    &placeholder,
                    row.secret,
                    &initial,
                );
            }
            Kind::Action => self.run_setting_action(row.id),
            Kind::Info => {}
        }
    }

    fn run_setting_action(&mut self, id: &'static str) {
        match id {
            "server_change" => {
                let initial = self.server_input.clone();
                let title = self.t("Skift server", "Change server");
                let placeholder = self.t(
                    "https://... (tom = officiel server)",
                    "https://... (empty = official server)",
                );
                self.open_edit(
                    EditPurpose::SettingsServer,
                    &title,
                    &placeholder,
                    false,
                    &initial,
                );
            }
            "server_reset" => {
                self.set_status = self.t("Forbinder…", "Connecting…");
                self.save_server(None);
                self.dirty = true;
            }
            "switch_profile" => {
                if self.profiles.len() > 1 {
                    self.profile_from = PAGE_SETTINGS;
                    self.page = PAGE_PROFILES;
                    self.nav_focus = None;
                    self.list_focus = self.profile_focus_index();
                    self.list_scroll = 0.0;
                    self.set_status.clear();
                } else {
                    self.set_status = self.t(
                        "Der er kun én profil.",
                        "There is only one profile.",
                    );
                }
                self.dirty = true;
            }
            "sign_out" => self.do_sign_out(),
            _ => {}
        }
    }

    // ----- detaljer -----

    fn open_detail(&mut self, target: DetailTarget) {
        self.detail_from = self.page;
        self.page = PAGE_DETAIL;
        self.nav_focus = None;
        self.list_focus = 0;
        self.list_scroll = 0.0;
        if self.demo {
            self.detail = Some(demo_detail(&target));
            self.detail_raw = None;
            self.detail_loading = false;
            self.detail_status.clear();
            self.detail_gen += 1;
            self.dirty = true;
            return;
        }
        self.detail_loading = true;
        self.detail_raw = None;
        self.detail_status = self.t("Indlæser…", "Loading…");
        self.detail = Some(DetailData {
            media_type: target.media_type.clone(),
            id: target.id.clone(),
            title: target.title.clone(),
            meta_line: String::new(),
            overview: String::new(),
            videos: Vec::new(),
        });
        self.detail_gen += 1;
        let generation = self.detail_gen;
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        let media_type = target.media_type.clone();
        let id = target.id.clone();
        self.rt.spawn(async move {
            let res = crate::fetch_meta_details(state, media_type, id).await;
            let _ = tx.send(Msg::Meta { generation, result: res });
        });
        self.dirty = true;
    }

    fn detail_in_library(&self) -> bool {
        let Some(d) = &self.detail else {
            return false;
        };
        self.library_items.iter().any(|it| it.id == d.id)
    }

    fn detail_rows(&self) -> Vec<(TvRow, DetailAct)> {
        let mut rows: Vec<(TvRow, DetailAct)> = Vec::new();
        let Some(d) = &self.detail else {
            return rows;
        };
        let mk = |key: &str, label: String, note: String, focused: bool| TvRow {
            row_key: shared(key),
            row_kind: 3,
            label: shared(&label),
            value: shared(""),
            value_label: shared(""),
            note: shared(&note),
            choices: model_rc(Vec::<TvChoice>::new()),
            focused,
        };
        if d.media_type != "series" || d.videos.is_empty() {
            rows.push((
                mk(
                    "play",
                    self.t("Afspil", "Play"),
                    self.t("Start afspilning af filmen.", "Play the movie."),
                    false,
                ),
                DetailAct::Play {
                    season: None,
                    episode: None,
                    episode_title: None,
                },
            ));
        }
        for ep in &d.videos {
            if ep.season == 0 && !self.settings.show_specials {
                continue;
            }
            let label = if ep.title.is_empty() {
                format!("S{}E{}", ep.season, ep.episode)
            } else {
                format!("S{}E{} · {}", ep.season, ep.episode, ep.title)
            };
            rows.push((
                mk(
                    &format!("ep:{}:{}", ep.season, ep.episode),
                    label,
                    ep.overview.clone(),
                    false,
                ),
                DetailAct::Play {
                    season: Some(ep.season),
                    episode: Some(ep.episode),
                    episode_title: Some(ep.title.clone()),
                },
            ));
        }
        let in_lib = self.detail_in_library();
        rows.push((
            mk(
                "lib",
                if in_lib {
                    self.t("Fjern fra bibliotek", "Remove from library")
                } else {
                    self.t("Tilføj til bibliotek", "Add to library")
                },
                String::new(),
                false,
            ),
            DetailAct::ToggleLibrary,
        ));
        for (i, (row, _)) in rows.iter_mut().enumerate() {
            row.focused = self.nav_focus.is_none() && i == self.list_focus;
        }
        rows
    }

    fn library_payload(&self) -> Value {
        let Some(d) = &self.detail else {
            return serde_json::json!({});
        };
        let mut item = serde_json::json!({
            "content_id": d.id,
            "content_type": d.media_type,
            "title": d.title,
            "name": d.title,
        });
        if let Some(raw) = &self.detail_raw {
            if let Some(obj) = item.as_object_mut() {
                if let Some(poster) = json_text(raw, &["poster"]) {
                    obj.insert("poster".into(), serde_json::json!(poster));
                }
                if let Some(bg) = json_text(raw, &["background", "banner"]) {
                    obj.insert("background".into(), serde_json::json!(bg));
                }
                if let Some(logo) = json_text(raw, &["logo"]) {
                    obj.insert("logo".into(), serde_json::json!(logo));
                }
                if let Some(desc) = json_text(raw, &["description"]) {
                    obj.insert("description".into(), serde_json::json!(desc));
                }
                if let Some(ri) = json_text(raw, &["releaseInfo", "release_info"]) {
                    obj.insert("release_info".into(), serde_json::json!(ri));
                }
                if let Some(rating) = json_text(raw, &["imdbRating", "imdb_rating"]) {
                    obj.insert("imdb_rating".into(), serde_json::json!(rating));
                }
                if let Some(genres) = raw.get("genres") {
                    obj.insert("genres".into(), genres.clone());
                }
            }
        }
        item
    }

    fn toggle_detail_library(&mut self) {
        if self.demo {
            let Some(d) = self.detail.clone() else {
                return;
            };
            if let Some(pos) = self.library_items.iter().position(|it| it.id == d.id) {
                self.library_items.remove(pos);
                self.detail_status = self.t("Fjernet fra bibliotek", "Removed from library");
            } else {
                let poster = demo_index(&d.id).map(demo_poster_url);
                self.library_items.push(LibraryItem {
                    id: d.id.clone(),
                    media_type: d.media_type.clone(),
                    title: d.title.clone(),
                    poster,
                });
                self.detail_status = self.t("Tilføjet til bibliotek", "Added to library");
            }
            self.dirty = true;
            return;
        }
        let payload = self.library_payload();
        let state = crate::bridge::app_state();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = crate::toggle_library_item(state, payload).await;
            let _ = tx.send(Msg::LibraryToggled(res));
        });
        self.detail_status = self.t("Gemmer…", "Saving…");
        self.dirty = true;
    }

    // ----- streams -----

    fn open_streams(&mut self, ctx: StreamCtx) {
        self.page = PAGE_STREAMS;
        self.nav_focus = None;
        self.list_focus = 0;
        self.list_scroll = 0.0;
        self.streams.clear();
        self.streams_loading = true;
        self.streams_idle_status.clear();
        self.streams_status = self.t("Søger kilder…", "Searching for streams…");
        if self.demo {
            self.streams = demo_streams();
            self.streams_loading = false;
            self.streams_status = self.t("Vælg en kilde.", "Pick a stream.");
            self.streams_idle_status = self.t("Demo: 4 eksempelkilder.", "Demo: 4 sample streams.");
            self.streams_gen += 1;
            self.streams_ctx = Some(ctx);
            self.dirty = true;
            return;
        }
        self.streams_gen += 1;
        let generation = self.streams_gen;
        crate::begin_stream_search(generation);
        let req = crate::StreamSearchRequest {
            media_type: ctx.media_type.clone(),
            id: ctx.id.clone(),
            tmdb_id: None,
            season: ctx.season,
            episode: ctx.episode,
            search_gen: generation,
            refresh: false,
        };
        self.streams_ctx = Some(ctx);
        let app_handle = crate::bridge::app_handle();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res =
                crate::start_stream_search(app_handle, crate::bridge::app_state(), req).await;
            let _ = tx.send(Msg::StreamsStarted(res.map(|_| ())));
        });
        self.dirty = true;
    }

    fn on_streams_group(&mut self, payload: Value) {
        let Ok(ev) = serde_json::from_value::<StreamGroupEv>(payload) else {
            return;
        };
        if ev.search_gen != self.streams_gen || self.page != PAGE_STREAMS {
            return;
        }
        for s in ev.streams {
            let url = match (&s.url, &s.info_hash) {
                (Some(u), _) if !u.trim().is_empty() => u.trim().to_string(),
                (_, Some(h)) if !h.trim().is_empty() => {
                    format!("magnet:?xt=urn:btih:{}", h.trim())
                }
                _ => String::new(),
            };
            let playable = !url.is_empty() && !url.starts_with("magnet:");
            let name = s
                .name
                .clone()
                .or_else(|| s.title.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "Stream".to_string());
            let mut parts: Vec<String> = Vec::new();
            if let Some(t) = s
                .title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty() && *t != name)
            {
                parts.push(t.to_string());
            }
            if let Some(d) = s
                .description
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty())
            {
                parts.push(d.to_string());
            }
            let mut headers: Vec<(String, String)> = Vec::new();
            if let Some(req) = s
                .behavior_hints
                .as_ref()
                .and_then(|h| h.get("proxyHeaders"))
                .and_then(|p| p.get("request"))
                .and_then(|r| r.as_object())
            {
                for (k, v) in req {
                    if let Some(sv) = v.as_str() {
                        headers.push((k.clone(), sv.to_string()));
                    }
                }
            }
            self.streams.push(StreamEntry {
                name,
                detail: parts.join(" · "),
                addon_name: ev.addon_name.clone(),
                url,
                headers,
                playable,
            });
        }
        if self.streams.is_empty() {
            self.streams_status = self.t("Søger kilder…", "Searching for streams…");
        } else {
            self.streams_status = self.t("Vælg en kilde.", "Pick a stream.");
        }
        self.dirty = true;
    }

    fn stream_rows(&self) -> Vec<TvRow> {
        self.streams
            .iter()
            .enumerate()
            .map(|(i, s)| TvRow {
                row_key: shared(&format!("stream:{i}")),
                row_kind: 3,
                label: shared(&s.name),
                value: shared(if s.playable { "" } else { "0" }),
                value_label: shared(&s.addon_name),
                note: shared(&s.detail),
                choices: model_rc(Vec::<TvChoice>::new()),
                focused: self.nav_focus.is_none() && i == self.list_focus,
            })
            .collect()
    }

    fn play_stream(&mut self, entry: &StreamEntry) {
        if !entry.playable {
            self.streams_status = self.t(
                "Kilden kan ikke afspilles (magnet).",
                "This stream cannot be played (magnet).",
            );
            self.dirty = true;
            return;
        }
        #[cfg(target_os = "android")]
        {
            let title = self
                .streams_ctx
                .as_ref()
                .map(|c| c.title.clone())
                .unwrap_or_default();
            match launch_player(&self.android_app, &entry.url, &entry.headers, &title) {
                Ok(()) => {
                    self.streams_status = self.t("Åbner afspiller…", "Opening player…");
                }
                Err(e) => {
                    self.streams_status = e;
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.streams_status = if self.demo {
                self.t(
                    "Demotilstand: afspilning virker kun på Android TV.",
                    "Demo mode: playback works on Android TV only.",
                )
            } else {
                self.t(
                    "Afspilning virker kun på Android TV.",
                    "Playback works on Android TV only.",
                )
            };
        }
        self.dirty = true;
    }

    // ----- addons -----

    fn addon_rows(&self) -> Vec<(TvRow, AddonAct)> {
        let mut rows: Vec<(TvRow, AddonAct)> = Vec::new();
        let mk = |key: String, kind: i32, label: String, value: &str, value_label: String, note: String| TvRow {
            row_key: shared(&key),
            row_kind: kind,
            label: shared(&label),
            value: shared(value),
            value_label: shared(&value_label),
            note: shared(&note),
            choices: model_rc(Vec::<TvChoice>::new()),
            focused: false,
        };
        rows.push((
            mk(
                "add".into(),
                3,
                self.t("Tilføj addon (URL)…", "Add add-on (URL)…"),
                "",
                String::new(),
                self.t(
                    "Indtast adressen til addon'ens manifest.json.",
                    "Enter the address of the add-on's manifest.json.",
                ),
            ),
            AddonAct::AddNew,
        ));
        for a in &self.addons {
            let name = a.manifest.name.clone();
            let on = a.enabled;
            rows.push((
                mk(
                    format!("toggle:{}", a.manifest_url),
                    1,
                    name.clone(),
                    if on { "1" } else { "0" },
                    if on {
                        self.t("Til", "On")
                    } else {
                        self.t("Fra", "Off")
                    },
                    format!("v{} · {}", a.manifest.version, a.manifest.description),
                ),
                AddonAct::Toggle(a.manifest_url.clone(), a.enabled),
            ));
            rows.push((
                mk(
                    format!("refresh:{}", a.manifest_url),
                    3,
                    format!("{} {}", self.t("Opdater", "Refresh"), name),
                    "",
                    String::new(),
                    self.t(
                        "Hent addon'ens manifest igen.",
                        "Fetch the add-on's manifest again.",
                    ),
                ),
                AddonAct::Refresh(a.manifest_url.clone()),
            ));
            rows.push((
                mk(
                    format!("remove:{}", a.manifest_url),
                    3,
                    format!("{} {}", self.t("Fjern", "Remove"), name),
                    "",
                    String::new(),
                    self.t("Fjern addonen fra appen.", "Remove the add-on from the app."),
                ),
                AddonAct::Remove(a.manifest_url.clone()),
            ));
        }
        for (i, (row, _)) in rows.iter_mut().enumerate() {
            row.focused = self.nav_focus.is_none() && i == self.list_focus;
        }
        rows
    }

    // ----- tastatur / fjernbetjening -----

    fn on_key(&mut self, key: &str) {
        if self.edit.is_some() {
            if key == "\u{1b}" || key == "\u{F748}" {
                self.on_edit_cancelled();
            }
            return;
        }
        match key {
            "\u{F700}" => self.key_nav("up"),
            "\u{F701}" => self.key_nav("down"),
            "\u{F702}" => self.key_nav("left"),
            "\u{F703}" => self.key_nav("right"),
            "\n" | "\r" => self.key_nav("ok"),
            "\u{1b}" | "\u{F748}" => self.key_nav("back"),
            _ => {}
        }
    }

    fn key_nav(&mut self, key: &str) {
        if self.page == PAGE_LOGIN {
            self.login_key(key);
            return;
        }
        if let Some(idx) = self.nav_focus {
            match key {
                "up" => {
                    if idx > 0 {
                        self.nav_focus = Some(idx - 1);
                    }
                }
                "down" => {
                    if idx + 1 < NAV_COUNT {
                        self.nav_focus = Some(idx + 1);
                    }
                }
                "right" => {
                    self.nav_focus = None;
                }
                "ok" => {
                    self.open_nav(idx);
                }
                "back" => {
                    self.page = PAGE_HOME;
                    self.nav_focus = None;
                    self.row_focus = (0, 0);
                    self.rows_scroll = 0.0;
                }
                _ => {}
            }
            self.dirty = true;
            return;
        }
        match self.page {
            PAGE_HOME | PAGE_CONTINUE | PAGE_LIBRARY => self.rows_key(key),
            PAGE_SEARCH => self.search_key(key),
            PAGE_SETTINGS => self.settings_key(key),
            PAGE_PROFILES => self.profiles_key(key),
            PAGE_ADDONS => self.addons_key(key),
            PAGE_DETAIL => self.detail_key(key),
            PAGE_STREAMS => self.streams_key(key),
            _ => {}
        }
    }

    fn login_key(&mut self, key: &str) {
        match key {
            "up" => {
                self.login_focus = if self.login_focus > 0 {
                    self.login_focus - 1
                } else {
                    7
                };
            }
            "down" => {
                self.login_focus = if self.login_focus < 7 {
                    self.login_focus + 1
                } else {
                    0
                };
            }
            "ok" => match self.login_focus {
                0 => {
                    let initial = self.server_input.clone();
                    let title = self.t("Server", "Server");
                    let placeholder = self.t(
                        "https://... (tom = officiel server)",
                        "https://... (empty = official server)",
                    );
                    self.open_edit(EditPurpose::LoginServer, &title, &placeholder, false, &initial);
                }
                1 => {
                    self.server_input.clear();
                    self.save_server(None);
                }
                2 => {
                    let initial = self.login_email.clone();
                    let title = self.t("E-mail", "Email");
                    let placeholder = "name@example.com";
                    self.open_edit(EditPurpose::Email, &title, placeholder, false, &initial);
                }
                3 => {
                    let title = self.t("Adgangskode", "Password");
                    let placeholder = self.t("Skriv adgangskode", "Enter password");
                    self.open_edit(EditPurpose::Password, &title, &placeholder, true, "");
                }
                4 => self.do_auth(false),
                5 => self.do_auth(true),
                6 => self.do_guest(),
                7 => {
                    let next = if self.settings.app_language.eq_ignore_ascii_case("en") {
                        "da"
                    } else {
                        "en"
                    };
                    self.apply_setting_value("app_language", next);
                }
                _ => {}
            },
            _ => {}
        }
        self.dirty = true;
    }

    fn rows_key(&mut self, key: &str) {
        let rows = self.current_rows();
        if rows.is_empty() {
            match key {
                "left" => self.focus_nav(),
                "back" => self.go_back(),
                _ => {}
            }
            return;
        }
        let (mut r, mut c) = self.row_focus;
        r = r.min(rows.len() - 1);
        c = c.min(rows[r].cards.len().saturating_sub(1));
        match key {
            "up" => {
                if r > 0 {
                    r -= 1;
                    c = c.min(rows[r].cards.len().saturating_sub(1));
                }
            }
            "down" => {
                if r + 1 < rows.len() {
                    r += 1;
                    c = c.min(rows[r].cards.len().saturating_sub(1));
                }
            }
            "left" => {
                if c > 0 {
                    c -= 1;
                } else {
                    self.focus_nav();
                    return;
                }
            }
            "right" => {
                if c + 1 < rows[r].cards.len() {
                    c += 1;
                }
            }
            "ok" => {
                if let Some(target) = rows[r].cards[c].open.clone() {
                    self.open_detail(target);
                    return;
                }
            }
            "back" => {
                self.go_back();
                return;
            }
            _ => {}
        }
        self.row_focus = (r, c);
        self.rows_scroll = if r > 1 { (r as f32 - 1.0) * ROW_H } else { 0.0 };
        self.dirty = true;
    }

    fn search_key(&mut self, key: &str) {
        if self.search_on_query {
            match key {
                "up" | "left" => self.focus_nav(),
                "down" | "right" => {
                    if !self.current_rows().is_empty() {
                        self.search_on_query = false;
                        self.row_focus = (0, 0);
                        self.rows_scroll = 0.0;
                    }
                }
                "ok" => {
                    let title = self.t("Søg", "Search");
                    let placeholder = self.t(
                        "Skriv for at søge…",
                        "Type to search…",
                    );
                    let initial = self.search_query.clone();
                    self.open_edit(EditPurpose::Search, &title, &placeholder, false, &initial);
                }
                "back" => self.focus_nav(),
                _ => {}
            }
            self.dirty = true;
            return;
        }
        let rows = self.current_rows();
        if rows.is_empty() {
            match key {
                "up" | "left" => {
                    self.search_on_query = true;
                }
                "back" => {
                    self.search_on_query = true;
                }
                "ok" => {
                    self.search_on_query = true;
                    let title = self.t("Søg", "Search");
                    let placeholder = self.t("Skriv for at søge…", "Type to search…");
                    let initial = self.search_query.clone();
                    self.open_edit(EditPurpose::Search, &title, &placeholder, false, &initial);
                }
                _ => {}
            }
            self.dirty = true;
            return;
        }
        let (mut r, mut c) = self.row_focus;
        r = r.min(rows.len() - 1);
        c = c.min(rows[r].cards.len().saturating_sub(1));
        match key {
            "up" => {
                if r == 0 {
                    self.search_on_query = true;
                    self.dirty = true;
                    return;
                }
                r -= 1;
                c = c.min(rows[r].cards.len().saturating_sub(1));
            }
            "down" => {
                if r + 1 < rows.len() {
                    r += 1;
                    c = c.min(rows[r].cards.len().saturating_sub(1));
                }
            }
            "left" => {
                if c > 0 {
                    c -= 1;
                } else {
                    self.search_on_query = true;
                    self.dirty = true;
                    return;
                }
            }
            "right" => {
                if c + 1 < rows[r].cards.len() {
                    c += 1;
                }
            }
            "ok" => {
                if let Some(target) = rows[r].cards[c].open.clone() {
                    self.open_detail(target);
                    return;
                }
            }
            "back" => {
                self.search_on_query = true;
            }
            _ => {}
        }
        self.row_focus = (r, c);
        self.rows_scroll = if r > 1 { (r as f32 - 1.0) * ROW_H } else { 0.0 };
        self.dirty = true;
    }

    fn settings_key(&mut self, key: &str) {
        if self.set_focus_nav {
            match key {
                "up" => {
                    if self.set_sec > 0 {
                        self.set_sec -= 1;
                        self.set_row = 0;
                        self.set_scroll = 0.0;
                    }
                }
                "down" => {
                    if self.set_sec + 1 < tv_settings::SECTIONS.len() {
                        self.set_sec += 1;
                        self.set_row = 0;
                        self.set_scroll = 0.0;
                    }
                }
                "left" => {
                    self.focus_nav();
                    return;
                }
                "right" | "ok" => {
                    self.set_focus_nav = false;
                    let len = self.settings_rows().len();
                    self.set_row = self.set_row.min(len.saturating_sub(1));
                }
                "back" => {
                    self.go_back();
                    return;
                }
                _ => {}
            }
            self.dirty = true;
            return;
        }
        let rows = self.settings_rows();
        if rows.is_empty() {
            self.set_focus_nav = true;
            self.dirty = true;
            return;
        }
        self.set_row = self.set_row.min(rows.len() - 1);
        let row = rows[self.set_row].clone();
        match key {
            "up" => {
                if self.set_row > 0 {
                    self.set_row -= 1;
                }
            }
            "down" => {
                if self.set_row + 1 < rows.len() {
                    self.set_row += 1;
                }
            }
            "left" => match row.kind {
                Kind::Chips | Kind::Select => self.cycle_row_value(&row, -1),
                Kind::Toggle => self.cycle_row_value(&row, 1),
                _ => {
                    self.set_focus_nav = true;
                    self.dirty = true;
                    return;
                }
            },
            "right" => match row.kind {
                Kind::Chips | Kind::Select | Kind::Toggle => self.cycle_row_value(&row, 1),
                _ => {}
            },
            "ok" => {
                self.activate_setting();
            }
            "back" => {
                self.set_focus_nav = true;
            }
            _ => {}
        }
        let rows = self.settings_rows();
        self.set_row = self.set_row.min(rows.len().saturating_sub(1));
        self.set_scroll = if self.set_row >= VISIBLE_LIST_ROWS {
            (self.set_row + 1 - VISIBLE_LIST_ROWS) as f32 * SET_ROW_H
        } else {
            0.0
        };
        self.dirty = true;
    }

    fn list_move(&mut self, len: usize, key: &str) -> bool {
        // Returnerer true når OK blev trykket på en gyldig række.
        if len == 0 {
            match key {
                "left" => self.focus_nav(),
                "back" => self.go_back(),
                _ => {}
            }
            return false;
        }
        self.list_focus = self.list_focus.min(len - 1);
        match key {
            "up" => {
                if self.list_focus > 0 {
                    self.list_focus -= 1;
                }
            }
            "down" => {
                if self.list_focus + 1 < len {
                    self.list_focus += 1;
                }
            }
            "left" => {
                self.focus_nav();
                return false;
            }
            "right" => {}
            "ok" => return true,
            "back" => {
                self.go_back();
                return false;
            }
            _ => {}
        }
        self.list_scroll = if self.list_focus >= VISIBLE_LIST_ROWS {
            (self.list_focus + 1 - VISIBLE_LIST_ROWS) as f32 * SET_ROW_H
        } else {
            0.0
        };
        self.dirty = true;
        false
    }

    fn addons_key(&mut self, key: &str) {
        let rows = self.addon_rows();
        if !self.list_move(rows.len(), key) {
            return;
        }
        let Some((_, act)) = rows.get(self.list_focus) else {
            return;
        };
        match act {
            AddonAct::AddNew => {
                let title = self.t("Tilføj addon", "Add add-on");
                let placeholder = "https://.../manifest.json";
                self.open_edit(EditPurpose::AddonUrl, &title, placeholder, false, "");
            }
            AddonAct::Toggle(url, enabled) => {
                if self.demo {
                    if let Some(a) = self.addons.iter_mut().find(|a| &a.manifest_url == url) {
                        a.enabled = !*enabled;
                    }
                    self.addons_status.clear();
                } else {
                    match crate::toggle_addon(crate::bridge::app_state(), url.clone(), !*enabled) {
                        Ok(list) => {
                            self.addons = list;
                            self.addons_status.clear();
                        }
                        Err(e) => self.addons_status = e,
                    }
                }
                self.dirty = true;
            }
            AddonAct::Refresh(url) => {
                if self.demo {
                    self.addons_status = self.t(
                        "Addons kan ikke opdateres i demotilstand.",
                        "Add-ons cannot be refreshed in demo mode.",
                    );
                    self.dirty = true;
                    return;
                }
                self.addons_status = self.t("Opdaterer…", "Refreshing…");
                let state = crate::bridge::app_state();
                let tx = self.tx.clone();
                let url = url.clone();
                self.rt.spawn(async move {
                    let res = crate::refresh_addon(state, url).await;
                    let _ = tx.send(Msg::Addons(
                        res,
                        String::new(),
                    ));
                });
                self.dirty = true;
            }
            AddonAct::Remove(url) => {
                if self.demo {
                    self.addons.retain(|a| &a.manifest_url != url);
                    self.addons_status.clear();
                } else {
                    match crate::remove_addon(crate::bridge::app_state(), url.clone()) {
                        Ok(list) => {
                            self.addons = list;
                            self.addons_status.clear();
                        }
                        Err(e) => self.addons_status = e,
                    }
                }
                let rows = self.addon_rows().len();
                self.list_focus = self.list_focus.min(rows.saturating_sub(1));
                self.dirty = true;
            }
        }
    }

    fn detail_key(&mut self, key: &str) {
        let rows = self.detail_rows();
        if !self.list_move(rows.len(), key) {
            return;
        }
        let Some((_, act)) = rows.get(self.list_focus) else {
            return;
        };
        let Some(d) = self.detail.clone() else {
            return;
        };
        match act {
            DetailAct::Play {
                season,
                episode,
                episode_title,
            } => {
                let ctx = StreamCtx {
                    media_type: d.media_type.clone(),
                    id: d.id.clone(),
                    title: d.title.clone(),
                    season: *season,
                    episode: *episode,
                    episode_title: episode_title.clone(),
                };
                self.open_streams(ctx);
            }
            DetailAct::ToggleLibrary => self.toggle_detail_library(),
        }
    }

    fn streams_key(&mut self, key: &str) {
        let len = self.streams.len();
        if len == 0 {
            // Ingen kilder endnu: Tilbage går til detaljesiden.
            if key == "back" || key == "left" {
                self.go_back();
            }
            return;
        }
        if !self.list_move(len, key) {
            return;
        }
        if let Some(entry) = self.streams.get(self.list_focus).cloned() {
            self.play_stream(&entry);
        }
    }

    // ----- beskeder fra baggrunden -----

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Auth(res) => {
                self.login_busy = false;
                match res {
                    Ok(auth) => {
                        self.login_error.clear();
                        if auth.signed_in || auth.is_guest {
                            self.finish_login(auth);
                        } else {
                            if let Some(cfg) = &auth.server {
                                self.set_server_info(cfg);
                            }
                            self.login_status.clear();
                        }
                    }
                    Err(e) => {
                        self.login_status.clear();
                        if self.page == PAGE_LOGIN {
                            self.login_error = e;
                        } else {
                            self.set_status = e;
                        }
                    }
                }
            }
            Msg::ServerSaved(res) => {
                self.login_busy = false;
                match res {
                    Ok(()) => {
                        if let Some(cfg) =
                            crate::load_server_config_inner(&crate::bridge::state_ref().kv)
                        {
                            self.set_server_info(&cfg);
                        }
                        // Serveren rydder den lokale session, så log ind igen.
                        self.auth_email = None;
                        self.is_guest = false;
                        self.profiles.clear();
                        self.active_profile_index = 0;
                        self.profile_from = 0;
                        self.login_password.clear();
                        self.login_error.clear();
                        self.login_status = self.t(
                            "Serveren er gemt. Log ind igen.",
                            "Server saved. Sign in again.",
                        );
                        self.page = PAGE_LOGIN;
                        self.nav_focus = None;
                        self.login_focus = 2;
                    }
                    Err(e) => {
                        if self.page == PAGE_LOGIN {
                            self.login_status.clear();
                            self.login_error = e;
                        } else {
                            self.set_status = e;
                        }
                    }
                }
            }
            Msg::SignedOut(res) => match res {
                Ok(()) => {
                    self.auth_email = None;
                    self.is_guest = false;
                    self.profiles.clear();
                    self.active_profile_index = 0;
                    self.profile_from = 0;
                    self.page = PAGE_LOGIN;
                    self.nav_focus = None;
                    self.login_focus = 0;
                    self.login_error.clear();
                    self.login_status.clear();
                    self.edit = None;
                }
                Err(e) => self.set_status = e,
            },
            Msg::HomeStarted(gen_id, res) => {
                if gen_id != self.profile_gen {
                    return;
                }
                match res {
                    Ok(ack) => {
                        for sec in ack.cached_sections {
                            self.insert_home_section(sec);
                        }
                        if ack.total == 0 {
                            self.home_loading = false;
                            self.home_done = true;
                        }
                    }
                    Err(e) => {
                        self.home_loading = false;
                        self.home_status = e;
                    }
                }
            }
            Msg::ContinueStarted(gen_id, res) => {
                if gen_id != self.profile_gen {
                    return;
                }
                if let Err(e) = res {
                    self.cw_pending = false;
                    self.home_status = e;
                }
            }
            Msg::ProfileLibrary(gen_id, res) => {
                if gen_id != self.profile_gen {
                    return;
                }
                if let Ok(items) = res {
                    self.library_items =
                        items.iter().filter_map(parse_library_item).collect();
                }
            }
            Msg::ProfileAddons(gen_id, res) => {
                if gen_id != self.profile_gen {
                    return;
                }
                if let Ok(Some(list)) = res {
                    self.addons = list;
                    self.home_sections.clear();
                    self.previews.clear();
                    self.home_done = false;
                    self.home_loading = true;
                    self.start_home();
                }
            }
            Msg::ProfileWatched(gen_id, _res) => {
                if gen_id != self.profile_gen {
                    return;
                }
                self.start_continue();
            }
            Msg::SearchStarted(res) => {
                if let Err(e) = res {
                    self.search_loading = false;
                    self.search_status = e;
                }
            }
            Msg::Addons(res, ok_msg) => match res {
                Ok(list) => {
                    self.addons = list;
                    self.addons_status = ok_msg;
                    let rows_len = self.addon_rows().len();
                    self.list_focus = self.list_focus.min(rows_len.saturating_sub(1));
                }
                Err(e) => self.addons_status = e,
            },
            Msg::LibraryToggled(res) => match res {
                Ok(added) => {
                    self.load_library();
                    self.detail_status = if added {
                        self.t("Tilføjet til bibliotek", "Added to library")
                    } else {
                        self.t("Fjernet fra bibliotek", "Removed from library")
                    };
                }
                Err(e) => self.detail_status = e,
            },
            Msg::Meta { generation, result } => {
                if generation != self.detail_gen {
                    return;
                }
                self.detail_loading = false;
                match result {
                    Ok(v) => {
                        let Some(d) = self.detail.clone() else {
                            return;
                        };
                        let parsed = parse_detail(&d.media_type, &d.id, &d.title, &v);
                        self.detail = Some(parsed);
                        self.detail_raw = Some(v);
                        self.detail_status.clear();
                        let rows_len = self.detail_rows().len();
                        self.list_focus = self.list_focus.min(rows_len.saturating_sub(1));
                    }
                    Err(e) => {
                        self.detail_status = e;
                    }
                }
            }
            Msg::StreamsStarted(res) => {
                if let Err(e) = res {
                    self.streams_loading = false;
                    self.streams_status = e;
                }
            }
            Msg::ImageReady => {}
        }
        self.dirty = true;
    }

    fn on_bridge_event(&mut self, event: &str, payload: Value) {
        match event {
            "home:section" => {
                if let Ok(sec) = serde_json::from_value::<crate::CatalogSection>(payload) {
                    self.insert_home_section(sec);
                    self.dirty = true;
                }
            }
            "home:done" => {
                self.home_loading = false;
                self.home_done = true;
                self.dirty = true;
            }
            "home:continue-watching-item" => {
                if let Ok(ev) = serde_json::from_value::<CwItemEv>(payload)
                    && ev.run_id == self.cw_gen
                    && self.cw_pending
                {
                    self.cw_stage.insert(ev.order, ev.card);
                }
            }
            "home:continue-watching-done" => {
                if let Ok(ev) = serde_json::from_value::<CwDoneEv>(payload)
                    && ev.run_id == self.cw_gen
                    && self.cw_pending
                {
                    self.cw_pending = false;
                    self.cw_cards = std::mem::take(&mut self.cw_stage);
                    self.dirty = true;
                }
            }
            "home:continue-watching-update" => {
                if let Ok(ev) = serde_json::from_value::<CwUpdateEv>(payload)
                    && ev.run_id == self.cw_gen
                    && !self.cw_pending
                {
                    if let Some((&order, _)) = self.cw_cards.iter().find(|(_, c)| {
                        c.content_id == ev.card.content_id && c.video_id == ev.card.video_id
                    }) {
                        self.cw_cards.insert(order, ev.card);
                        self.dirty = true;
                    }
                }
            }
            "home:continue-watching-plan" => {
                if let Ok(ev) = serde_json::from_value::<CwPlanEv>(payload)
                    && ev.run_id == self.cw_gen
                    && !self.cw_pending
                {
                    self.cw_cards = ev
                        .items
                        .into_iter()
                        .map(|it| (it.order, it.card))
                        .collect();
                    self.dirty = true;
                }
            }
            "home:continue-watching-settled" => {
                if let Ok(ev) = serde_json::from_value::<CwSettledEv>(payload)
                    && ev.run_id == self.cw_gen
                {
                    self.dirty = true;
                }
            }
            "search:section" => {
                if let Ok(ev) = serde_json::from_value::<SearchSectionEv>(payload)
                    && ev.seq == self.search_seq
                {
                    self.remember_previews(&ev.section);
                    self.search_sections.insert(ev.section.key.clone(), ev.section);
                    self.dirty = true;
                }
            }
            "search:done" => {
                if let Ok(ev) = serde_json::from_value::<SearchDoneEv>(payload)
                    && ev.seq == self.search_seq
                {
                    self.search_loading = false;
                    self.dirty = true;
                }
            }
            "streams:addon" => self.on_streams_group(payload),
            "streams:active_scrapers" => {
                if let Ok(ev) = serde_json::from_value::<ActiveScrapersEv>(payload)
                    && ev.generation == self.streams_gen
                    && self.page == PAGE_STREAMS
                {
                    let mut parts: Vec<String> = Vec::new();
                    if !ev.names.is_empty() {
                        parts.push(format!(
                            "{}: {}",
                            self.t("Scrapere", "Scrapers"),
                            ev.names.join(", ")
                        ));
                    }
                    if ev.total > 0 {
                        parts.push(if self.lang_en {
                            format!("{} of {} replies", ev.answered, ev.total)
                        } else {
                            format!("{} af {} svar", ev.answered, ev.total)
                        });
                        if ev.failed > 0 {
                            parts.push(if self.lang_en {
                                format!("{} failed", ev.failed)
                            } else {
                                format!("{} fejl", ev.failed)
                            });
                        }
                    }
                    self.streams_idle_status = parts.join(" · ");
                }
            }
            "streams:done" => {
                if let Ok(ev) = serde_json::from_value::<StreamsDoneEv>(payload)
                    && ev.generation == self.streams_gen
                {
                    self.streams_loading = false;
                    if self.streams.is_empty() {
                        self.streams_status = self.t("Ingen kilder fundet.", "No streams found.");
                    } else if self.streams_status == self.t("Søger kilder…", "Searching for streams…") {
                        self.streams_status = self.t("Vælg en kilde.", "Pick a stream.");
                    }
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    // ----- tegn alt på skærmen -----

    fn rebuild(&mut self) {
        self.dirty = false;
        self.lang_en = self.settings.app_language.eq_ignore_ascii_case("en");
        self.ui().global::<TvText>().set_en(self.lang_en);
        self.apply_theme_if_needed();

        self.ui().set_page(self.page);

        // Navigation
        let nav_labels_da = ["Hjem", "Fortsæt", "Søg", "Bibliotek", "Indstillinger", "Addons"];
        let nav_labels_en = ["Home", "Continue", "Search", "Library", "Settings", "Add-ons"];
        let icons = [
            &self.icons.home,
            &self.icons.cont,
            &self.icons.search,
            &self.icons.library,
            &self.icons.settings,
            &self.icons.addons,
        ];
        let active_idx = NAV_PAGES.iter().position(|p| *p == self.page);
        let nav_items: Vec<TvNav> = (0..NAV_COUNT)
            .map(|i| TvNav {
                nav_key: shared(&format!("nav:{i}")),
                label: shared(if self.lang_en {
                    nav_labels_en[i]
                } else {
                    nav_labels_da[i]
                }),
                icon: icons[i].clone(),
                active: active_idx == Some(i),
                focused: self.nav_focus == Some(i),
            })
            .collect();
        self.ui().set_nav_items(model_rc(nav_items));

        // Loginside
        self.ui().set_server_summary(shared(&if self.server_custom {
            self.server_display.clone()
        } else {
            self.t("Officiel server", "Official server")
        }));
        self.ui().set_server_url(shared(&self.server_input));
        self.ui().set_email_display(shared(&self.login_email));
        self.ui().set_password_display(shared(if self.login_password.is_empty() {
            ""
        } else {
            "••••••••"
        }));
        self.ui().set_login_status(shared(&self.login_status));
        self.ui().set_login_error(shared(&self.login_error));
        self.ui().set_login_busy(self.login_busy);
        self.ui().set_login_focus(self.login_focus);

        // Overskrift og statuslinje
        let header_title = match self.page {
            PAGE_HOME => self.t("Hjem", "Home"),
            PAGE_CONTINUE => self.t("Fortsæt", "Continue"),
            PAGE_SEARCH => self.t("Søg", "Search"),
            PAGE_LIBRARY => self.t("Bibliotek", "Library"),
            PAGE_SETTINGS => self.t("Indstillinger", "Settings"),
            PAGE_PROFILES => self.t("Vælg profil", "Choose profile"),
            PAGE_ADDONS => self.t("Addons", "Add-ons"),
            PAGE_DETAIL => self
                .detail
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| self.t("Detaljer", "Details")),
            PAGE_STREAMS => match &self.streams_ctx {
                Some(ctx) => match (ctx.season, ctx.episode) {
                    (Some(s), Some(e)) => {
                        let mut t = format!("{} · S{}E{}", ctx.title, s, e);
                        if let Some(ep) = &ctx.episode_title {
                            if !ep.is_empty() {
                                t.push_str(" · ");
                                t.push_str(ep);
                            }
                        }
                        t
                    }
                    _ => ctx.title.clone(),
                },
                None => "Streams".to_string(),
            },
            _ => String::new(),
        };
        let status_line = match self.page {
            PAGE_HOME => self.home_status.clone(),
            PAGE_SEARCH => self.search_status.clone(),
            PAGE_SETTINGS => self.set_status.clone(),
            PAGE_PROFILES => self.set_status.clone(),
            PAGE_ADDONS => self.addons_status.clone(),
            PAGE_DETAIL => self.detail_status.clone(),
            PAGE_STREAMS => {
                if self.streams_status.is_empty() {
                    self.streams_idle_status.clone()
                } else {
                    self.streams_status.clone()
                }
            }
            _ => String::new(),
        };
        self.ui().set_header_title(shared(&header_title));
        self.ui().set_status_line(shared(&status_line));

        // Poster-rækker (Hjem, Fortsæt, Bibliotek, søgeresultater)
        let is_rows_page = matches!(
            self.page,
            PAGE_HOME | PAGE_CONTINUE | PAGE_LIBRARY | PAGE_SEARCH
        );
        let rows = if is_rows_page {
            self.current_rows()
        } else {
            Vec::new()
        };
        for row in &rows {
            for card in &row.cards {
                self.request_image(&card.image_url);
            }
        }
        let row_focus_active = self.nav_focus.is_none()
            && is_rows_page
            && !(self.page == PAGE_SEARCH && self.search_on_query);
        let focus_row = self.row_focus.0;
        let focus_col = self.row_focus.1;
        let rows_model: Vec<PosterRow> = rows
            .iter()
            .enumerate()
            .map(|(ri, row)| {
                let focused_row = row_focus_active && ri == focus_row && row.cards.len() > 0;
                let col = if focused_row {
                    focus_col.min(row.cards.len() - 1)
                } else {
                    0
                };
                let col_offset = if focused_row && col >= VISIBLE_CARDS {
                    (col + 1 - VISIBLE_CARDS) as f32 * CARD_W
                } else {
                    0.0
                };
                let items: Vec<PosterItem> = row
                    .cards
                    .iter()
                    .map(|card| PosterItem {
                        item_key: shared(&card.key),
                        title: shared(&card.title),
                        subtitle: shared(&card.subtitle),
                        image: self
                            .images
                            .get(&card.image_url)
                            .cloned()
                            .unwrap_or_default(),
                        progress: card.progress,
                        badge: shared(&card.badge),
                    })
                    .collect();
                PosterRow {
                    row_key: shared(&row.key),
                    title: shared(&row.title),
                    subtitle: shared(&row.subtitle),
                    items: model_rc(items),
                    row_focused: focused_row,
                    focus_col: col as i32,
                    col_offset,
                }
            })
            .collect();
        let rows_len = rows_model.len();
        self.ui().set_rows(model_rc(rows_model));
        let rows_scroll = if rows_len == 0 { 0.0 } else { self.rows_scroll };
        self.ui().set_rows_scroll_y(rows_scroll);
        self.ui().set_rows_loading(self.home_loading && self.page == PAGE_HOME);
        let empty_text = match self.page {
            PAGE_HOME => {
                if self.home_loading {
                    self.t("Indlæser…", "Loading…")
                } else {
                    self.t(
                        "Ingen kataloger endnu. Tilføj en addon under Addons.",
                        "No catalogs yet. Add an add-on under Add-ons.",
                    )
                }
            }
            PAGE_CONTINUE => self.t("Intet at fortsætte endnu.", "Nothing to continue yet."),
            PAGE_LIBRARY => self.t("Biblioteket er tomt.", "Your library is empty."),
            PAGE_SEARCH => {
                if self.search_query.trim().is_empty() {
                    self.t(
                        "Skriv en søgning og tryk OK.",
                        "Enter a search and press OK.",
                    )
                } else if self.search_loading {
                    self.t("Søger…", "Searching…")
                } else {
                    self.t("Ingen resultater.", "No results.")
                }
            }
            _ => String::new(),
        };
        self.ui().set_rows_empty(shared(&empty_text));

        // Søgefelt
        let query_row = TvRow {
            row_key: shared("query"),
            row_kind: 3,
            label: shared(&self.t("Søg", "Search")),
            value: shared(&self.search_query),
            value_label: shared(&if self.search_query.trim().is_empty() {
                self.t("Tryk OK for at skrive", "Press OK to type")
            } else {
                self.search_query.clone()
            }),
            note: shared(""),
            choices: model_rc(Vec::<TvChoice>::new()),
            focused: self.page == PAGE_SEARCH
                && self.nav_focus.is_none()
                && self.search_on_query,
        };
        self.ui().set_search_query_rows(model_rc(vec![query_row]));

        // Indstillinger
        let sections: Vec<TvSection> = tv_settings::section_labels(self.lang_en)
            .into_iter()
            .enumerate()
            .map(|(i, (key, label))| TvSection {
                sec_key: shared(key),
                label: shared(label),
                active: i == self.set_sec,
                focused: self.page == PAGE_SETTINGS
                    && self.nav_focus.is_none()
                    && self.set_focus_nav
                    && i == self.set_sec,
            })
            .collect();
        self.ui().set_set_sections(model_rc(sections));
        let setting_rows = if self.page == PAGE_SETTINGS {
            self.settings_rows()
        } else {
            Vec::new()
        };
        let settings_focused = self.page == PAGE_SETTINGS && self.nav_focus.is_none() && !self.set_focus_nav;
        let set_rows_model: Vec<TvRow> = setting_rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let kind = match r.kind {
                    Kind::Chips => 0,
                    Kind::Toggle => 1,
                    Kind::Text => 2,
                    Kind::Action => 3,
                    Kind::Info => 4,
                    Kind::Select => 5,
                };
                let value_label: String = if r.id == "account" {
                    self.account_text()
                } else if r.id == "version" {
                    env!("CARGO_PKG_VERSION").to_string()
                } else {
                    r.value_label.clone()
                };
                TvRow {
                    row_key: shared(r.id),
                    row_kind: kind,
                    label: shared(&r.label),
                    value: shared(&r.value),
                    value_label: shared(&value_label),
                    note: shared(&r.note),
                    choices: model_rc(
                        r.choices
                            .iter()
                            .map(|(key, label)| TvChoice {
                                choice_key: shared(key),
                                label: shared(label),
                            })
                            .collect(),
                    ),
                    focused: settings_focused && i == self.set_row,
                }
            })
            .collect();
        self.ui().set_set_rows(model_rc(set_rows_model));
        self.ui().set_set_scroll_y(if self.page == PAGE_SETTINGS {
            self.set_scroll
        } else {
            0.0
        });

        // Addons, detaljer
        let list_rows_model: Vec<TvRow> = match self.page {
            PAGE_ADDONS => self.addon_rows().into_iter().map(|(r, _)| r).collect(),
            PAGE_DETAIL => self.detail_rows().into_iter().map(|(r, _)| r).collect(),
            PAGE_STREAMS => self.stream_rows(),
            PAGE_PROFILES => self.profile_rows(),
            _ => Vec::new(),
        };
        let list_len = list_rows_model.len();
        self.ui().set_list_rows(model_rc(list_rows_model));
        self.ui()
            .set_list_scroll_y(if list_len == 0 { 0.0 } else { self.list_scroll });

        // Detaljehoved
        if let Some(d) = &self.detail {
            self.ui().set_detail_title(shared(&d.title));
            self.ui().set_detail_meta(shared(&d.meta_line));
            self.ui().set_detail_overview(shared(&d.overview));
            self.ui().set_detail_status(shared(&self.detail_status));
        } else {
            self.ui().set_detail_title(shared(""));
            self.ui().set_detail_meta(shared(""));
            self.ui().set_detail_overview(shared(""));
            self.ui().set_detail_status(shared(""));
        }
    }

    fn profile_name(&self, p: &crate::NuvioProfile) -> String {
        let name = p.name.trim();
        if name.is_empty() {
            if self.lang_en {
                format!("Profile {}", p.profile_index)
            } else {
                format!("Profil {}", p.profile_index)
            }
        } else {
            name.to_string()
        }
    }

    fn profile_focus_index(&self) -> usize {
        self.profiles
            .iter()
            .position(|p| p.profile_index == self.active_profile_index)
            .unwrap_or(0)
    }

    fn profile_rows(&self) -> Vec<TvRow> {
        let mut rows: Vec<TvRow> = self
            .profiles
            .iter()
            .map(|p| {
                let active = p.profile_index == self.active_profile_index;
                let note = if active {
                    self.t(
                        "Nuværende profil. Tryk OK for at gå ind.",
                        "Current profile. Press OK to enter.",
                    )
                } else {
                    self.t(
                        "Tryk OK for at skifte til denne profil.",
                        "Press OK to switch to this profile.",
                    )
                };
                TvRow {
                    row_key: shared(&format!("profile:{}", p.profile_index)),
                    row_kind: 3,
                    label: shared(&self.profile_name(p)),
                    value: shared(""),
                    value_label: shared(&if active {
                        self.t("Aktiv", "Active")
                    } else {
                        String::new()
                    }),
                    note: shared(&note),
                    choices: model_rc(Vec::<TvChoice>::new()),
                    focused: false,
                }
            })
            .collect();
        for (i, row) in rows.iter_mut().enumerate() {
            row.focused = self.nav_focus.is_none() && i == self.list_focus;
        }
        rows
    }

    /// Skifter profil (eller går ind i den aktive profil) og genindlæser alt
    /// profilbestemt indhold: indstillinger, hjem, fortsæt, bibliotek, addons.
    fn activate_profile(&mut self, index: i32) {
        if self.demo {
            if self.profiles.iter().any(|p| p.profile_index == index) {
                self.active_profile_index = index;
            }
            self.set_status.clear();
            self.enter_shell();
            return;
        }
        if index == self.active_profile_index {
            self.set_status.clear();
            self.enter_shell();
            return;
        }
        match crate::select_profile(crate::bridge::app_state(), index) {
            Ok(st) => {
                self.profiles = st.profiles.clone();
                self.active_profile_index = st.active_profile_index;
                self.auth_email = st.email.clone();
                self.is_guest = st.is_guest && !st.signed_in;
                if let Some(cfg) = &st.server {
                    self.set_server_info(cfg);
                }
                self.reload_settings();
                self.apply_theme_if_needed();
                self.set_status.clear();
                self.enter_shell();
            }
            Err(e) => {
                self.set_status = e;
                self.dirty = true;
            }
        }
    }

    fn profiles_key(&mut self, key: &str) {
        let len = self.profiles.len();
        if len == 0 {
            if key == "back" {
                self.go_back();
            }
            return;
        }
        self.list_focus = self.list_focus.min(len - 1);
        match key {
            "up" => {
                if self.list_focus > 0 {
                    self.list_focus -= 1;
                }
            }
            "down" => {
                if self.list_focus + 1 < len {
                    self.list_focus += 1;
                }
            }
            "ok" => {
                if let Some(p) = self.profiles.get(self.list_focus) {
                    let index = p.profile_index;
                    self.activate_profile(index);
                    return;
                }
            }
            "back" => {
                self.go_back();
                return;
            }
            _ => {}
        }
        self.list_scroll = if self.list_focus >= VISIBLE_LIST_ROWS {
            (self.list_focus + 1 - VISIBLE_LIST_ROWS) as f32 * SET_ROW_H
        } else {
            0.0
        };
        self.dirty = true;
    }

    fn account_text(&self) -> String {
        let base = if self.is_guest {
            self.t("Gæst", "Guest")
        } else if let Some(email) = &self.auth_email {
            email.clone()
        } else {
            self.t("Ikke logget ind", "Not signed in")
        };
        let profile = self
            .profiles
            .iter()
            .find(|p| p.profile_index == self.active_profile_index)
            .map(|p| self.profile_name(p))
            .unwrap_or_default();
        if profile.is_empty() {
            base
        } else {
            format!("{base} · {profile}")
        }
    }

    fn tick(&mut self) {
        crate::bridge::drain_main_tasks();
        // Hændelser fra backend (kataloger, fortsæt, søgning, streams)
        loop {
            match self.rx_ui.try_recv() {
                Ok(crate::bridge::UiEvent::Json { event, payload }) => {
                    self.on_bridge_event(&event, payload);
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        // Svar fra async-opgaver
        let mut msgs = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(m) => msgs.push(m),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        for msg in msgs {
            self.on_msg(msg);
        }
        if self.drain_images() {
            self.dirty = true;
        }
        if self.dirty {
            self.rebuild();
        }
    }
}

// ---------------------------------------------------------------------------
// Start (Windows-preview og Android).
// ---------------------------------------------------------------------------

fn build_tv(
    paths: AppPaths,
    demo: bool,
    #[cfg(target_os = "android")] android_app: slint::android::AndroidApp,
) -> (TvApp, Rc<RefCell<Tvm>>) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to start Tokio runtime");
    let rt: &'static tokio::runtime::Runtime = Box::leak(Box::new(rt));
    let _guard = rt.enter();
    let rt_handle = rt.handle().clone();

    let kv = KvStore::open(paths.db_path()).expect("Failed to open SQLite KV store");
    let cache = CacheStore::open(paths.cache_db_path()).expect("Failed to open Redb cache");
    let addons_http = AddonClient::new().expect("Failed to init HTTP client");
    let settings = crate::load_settings_inner(&kv);
    nuvio_core::storage::dns::configure(&settings.dns_provider, &settings.dns_custom);
    let state = Arc::new(crate::AppState {
        paths,
        kv,
        cache,
        addons_http,
        home_catalog_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        addon_search: Mutex::default(),
        supabase: Arc::new(std::sync::RwLock::new(None)),
        player: crate::player::EmbeddedPlayer::new(),
    });
    crate::bridge::set_state(state);
    let rx_ui = crate::bridge::init_ui_channel();
    let (tx, rx) = mpsc::channel::<Msg>();

    let app = TvApp::new().expect("Failed to create TV window");
    let img_client = reqwest::Client::builder()
        .user_agent("NuvioTV/1.0 (Slint)")
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let lang_en = settings.app_language.eq_ignore_ascii_case("en");

    let tvm = Rc::new(RefCell::new(Tvm {
        app: app.as_weak(),
        rt: rt_handle,
        tx,
        rx,
        rx_ui,
        img_client,
        img_ready: Arc::new(Mutex::new(HashMap::new())),
        images: HashMap::new(),
        img_requested: HashSet::new(),
        icons: load_icons(),
        timer: None,
        #[cfg(target_os = "android")]
        android_app: android_app.clone(),
        dirty: true,
        demo,
        settings,
        lang_en,
        applied_theme: (String::new(), false),
        previews: HashMap::new(),
        auth_email: None,
        is_guest: false,
        profiles: Vec::new(),
        active_profile_index: 0,
        profile_from: 0,
        profile_gen: 0,
        server_custom: false,
        server_display: String::new(),
        server_input: String::new(),
        login_focus: 0,
        login_email: String::new(),
        login_password: String::new(),
        login_status: String::new(),
        login_error: String::new(),
        login_busy: false,
        page: PAGE_LOGIN,
        nav_focus: None,
        row_focus: (0, 0),
        rows_scroll: 0.0,
        home_status: String::new(),
        home_sections: HashMap::new(),
        home_loading: false,
        home_done: false,
        cw_gen: 0,
        cw_pending: false,
        cw_cards: BTreeMap::new(),
        cw_stage: BTreeMap::new(),
        search_query: String::new(),
        search_seq: 0,
        search_on_query: true,
        search_sections: HashMap::new(),
        search_loading: false,
        search_status: String::new(),
        library_items: Vec::new(),
        set_sec: 0,
        set_focus_nav: true,
        set_row: 0,
        set_scroll: 0.0,
        set_status: String::new(),
        addons: Vec::new(),
        addons_status: String::new(),
        detail: None,
        detail_raw: None,
        detail_from: PAGE_HOME,
        detail_status: String::new(),
        detail_gen: 0,
        detail_loading: false,
        streams_ctx: None,
        streams_gen: 0,
        streams: Vec::new(),
        streams_loading: false,
        streams_status: String::new(),
        streams_idle_status: String::new(),
        list_focus: 0,
        list_scroll: 0.0,
        edit: None,
        edit_tick: 0,
        focus_tick: 0,
    }));

    let timer = Timer::default();
    {
        let weak = Rc::downgrade(&tvm);
        timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
            if let Some(tv) = weak.upgrade() {
                if let Ok(mut b) = tv.try_borrow_mut() {
                    b.tick();
                }
            }
        });
    }

    {
        let weak = Rc::downgrade(&tvm);
        app.on_key_pressed(move |key: SharedString| {
            if let Some(tv) = weak.upgrade() {
                if let Ok(mut b) = tv.try_borrow_mut() {
                    b.on_key(&key);
                }
                if let Ok(mut b) = tv.try_borrow_mut() {
                    if b.dirty {
                        b.rebuild();
                    }
                }
            }
        });
    }
    {
        let weak = Rc::downgrade(&tvm);
        app.on_edit_accepted(move || {
            if let Some(tv) = weak.upgrade() {
                if let Ok(mut b) = tv.try_borrow_mut() {
                    b.on_edit_accepted();
                    if b.dirty {
                        b.rebuild();
                    }
                }
            }
        });
    }
    {
        let weak = Rc::downgrade(&tvm);
        app.on_edit_cancelled(move || {
            if let Some(tv) = weak.upgrade() {
                if let Ok(mut b) = tv.try_borrow_mut() {
                    b.on_edit_cancelled();
                }
            }
        });
    }

    {
        let mut tv = tvm.borrow_mut();
        tv.timer = Some(timer);
        tv.rebuild();
        tv.startup();
        if tv.dirty {
            tv.rebuild();
        }
    }

    (app, tvm)
}

#[cfg(not(target_os = "android"))]
fn preview_paths(demo: bool) -> AppPaths {
    let mut base = std::env::temp_dir().join("nuvio_tv_preview");
    if demo {
        // Demotilstanden har sin egen mappe, så den ikke blander sig med
        // login og indstillinger fra en rigtig preview-kørsel.
        base = base.join("demo");
    }
    AppPaths::from_dirs(base.join("config"), base.join("cache"))
        .expect("Failed to create preview folders")
}

/// Starter TV-UI'et i et almindeligt vindue (Windows-preview og test).
/// Med `demo = true` vises eksempeldata uden login og uden server.
#[cfg(not(target_os = "android"))]
pub fn run_preview(demo: bool) {
    let paths = preview_paths(demo);
    let (app, tvm) = build_tv(paths, demo);
    if let Err(e) = app.show() {
        eprintln!("Kunne ikke åbne TV-vinduet: {e}");
        return;
    }
    let _ = slint::run_event_loop();
    drop(tvm);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn android_main(app: slint::android::AndroidApp) {
    let data = app
        .internal_data_path()
        .unwrap_or_else(|| std::env::temp_dir());
    if slint::android::init(app.clone()).is_err() {
        return;
    }
    let paths = match AppPaths::from_dirs(data.join("config"), data.join("cache")) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Nuvio TV: kan ikke oprette mapper: {e}");
            return;
        }
    };
    let (window, tvm) = build_tv(paths, false, app);
    if let Err(e) = window.show() {
        eprintln!("Nuvio TV: kan ikke vise vinduet: {e}");
        return;
    }
    let _ = slint::run_event_loop();
    drop(tvm);
}

/// Starter den native Android-afspiller (MediaPlayer i `PlayerActivity`) med
/// streamens URL og eventuelle headere.
#[cfg(target_os = "android")]
fn launch_player(
    app: &slint::android::AndroidApp,
    url: &str,
    headers: &[(String, String)],
    title: &str,
) -> Result<(), String> {
    use jni::JavaVM;
    use jni::jni_sig;
    use jni::jni_str;
    use jni::objects::{JObject, JValue};

    let headers_json = serde_json::to_string(
        &headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<BTreeMap<String, String>>(),
    )
    .map_err(|e| e.to_string())?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity = unsafe {
            JObject::from_raw(&*env, app.activity_as_ptr() as jni::sys::jobject)
        };
        let class = env.find_class(jni_str!("com/nuvio/tv/PlayerActivity"))?;
        let url_s = env.new_string(url)?;
        let headers_s = env.new_string(&headers_json)?;
        let title_s = env.new_string(title)?;
        env.call_static_method(
            &class,
            jni_str!("start"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"
            ),
            &[
                JValue::from(&activity),
                JValue::from(&url_s),
                JValue::from(&headers_s),
                JValue::from(&title_s),
            ],
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())
}
