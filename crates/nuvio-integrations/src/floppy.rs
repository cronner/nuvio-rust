use crate::default_http_client;
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;
use url::Url;

/// Floppy's default completion threshold for clients that do not pass one.
pub const FLOPPY_DEFAULT_MIN_PROGRESS: u8 = 90;
const BOOTSTRAP_RETRIES: u32 = 4;
const BOOTSTRAP_RETRY_DELAY: Duration = Duration::from_millis(1200);

#[derive(Debug, thiserror::Error)]
pub enum FloppyError {
    #[error("Invalid Floppy server URL.")]
    InvalidUrl,
    #[error("Floppy token is invalid or revoked.")]
    Auth,
    #[error("Floppy token lacks the required permission.")]
    Forbidden,
    #[error("Floppy sync is initializing. Try again shortly.")]
    SyncInitializing,
    #[error("Floppy sync state expired. The sync was restarted.")]
    SyncReset,
    #[error("Floppy could not find the title.")]
    NotFound,
    #[error("Floppy rejected the request.")]
    BadRequest,
    #[error("Floppy server error ({0}).")]
    Server(u16),
    #[error("Could not reach Floppy: {0}")]
    Network(String),
    #[error("Invalid response from Floppy: {0}")]
    Decode(String),
}

pub type FloppyResult<T> = std::result::Result<T, FloppyError>;

/// Provider identifiers Floppy accepts for a scrobble or watched-state write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FloppyIds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmdb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tvdb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anidb: Option<String>,
}

impl FloppyIds {
    pub fn is_empty(&self) -> bool {
        self.imdb.is_none() && self.tmdb.is_none() && self.tvdb.is_none() && self.anidb.is_none()
    }

    /// Reads a Stremio-style content id (`tt…`, `tmdb:…`, `tvdb:…`,
    /// `anidb:…`) and adds an optional resolved TMDB id.
    pub fn from_content_id(content_id: &str, tmdb_hint: Option<&str>) -> Self {
        let raw = content_id.trim();
        let mut ids = Self::default();
        let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if let Some(rest) = raw.strip_prefix("tt")
            && numeric(rest)
        {
            ids.imdb = Some(raw.to_string());
        } else if let Some(rest) = raw.strip_prefix("tmdb:")
            && numeric(rest.trim())
        {
            ids.tmdb = Some(rest.trim().to_string());
        } else if let Some(rest) = raw.strip_prefix("tvdb:")
            && numeric(rest.trim())
        {
            ids.tvdb = Some(rest.trim().to_string());
        } else if let Some(rest) = raw.strip_prefix("anidb:")
            && numeric(rest.trim())
        {
            ids.anidb = Some(rest.trim().to_string());
        }
        if ids.tmdb.is_none()
            && let Some(hint) = tmdb_hint.map(str::trim).filter(|s| numeric(s))
        {
            ids.tmdb = Some(hint.to_string());
        }
        ids
    }
}

/// A movie or episode identified in the way Floppy's scrobble API expects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloppyTarget {
    pub ids: FloppyIds,
    /// `movie` or `episode`.
    pub media_type: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub series_title: String,
    #[serde(default)]
    pub season: Option<i32>,
    #[serde(default)]
    pub episode: Option<i32>,
}

impl FloppyTarget {
    pub fn movie(ids: FloppyIds, title: &str) -> Self {
        Self {
            ids,
            media_type: "movie".into(),
            title: title.trim().to_string(),
            series_title: String::new(),
            season: None,
            episode: None,
        }
    }

    pub fn episode(
        ids: FloppyIds,
        title: &str,
        series_title: &str,
        season: i32,
        episode: i32,
    ) -> Self {
        Self {
            ids,
            media_type: "episode".into(),
            title: title.trim().to_string(),
            series_title: series_title.trim().to_string(),
            season: Some(season),
            episode: Some(episode),
        }
    }

    /// Floppy cannot match by title. An episode also needs both coordinates.
    pub fn is_valid(&self) -> bool {
        if self.ids.is_empty() {
            return false;
        }
        match self.media_type.as_str() {
            "movie" => true,
            "episode" => self
                .season
                .zip(self.episode)
                .is_some_and(|(s, e)| s > 0 && e > 0),
            _ => false,
        }
    }
}

/// Builds a scrobble target from app content data. Series-level markers (no
/// season/episode) return `None`: Floppy's scrobble API only marks movies and
/// individual episodes.
pub fn target_from_content(
    content_id: &str,
    content_type: &str,
    title: &str,
    episode_title: &str,
    season: Option<i32>,
    episode: Option<i32>,
    tmdb_hint: Option<&str>,
) -> Option<FloppyTarget> {
    let ids = FloppyIds::from_content_id(content_id, tmdb_hint);
    if ids.is_empty() {
        return None;
    }
    if let (Some(s), Some(e)) = (season, episode) {
        if s <= 0 || e <= 0 {
            return None;
        }
        return Some(FloppyTarget::episode(
            ids,
            episode_title.trim(),
            title,
            s,
            e,
        ));
    }
    let is_series = matches!(
        content_type.trim().to_ascii_lowercase().as_str(),
        "series" | "tv" | "show"
    );
    if is_series {
        return None;
    }
    Some(FloppyTarget::movie(ids, title))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FloppyAction {
    #[default]
    Start,
    Pause,
    Stop,
    Unwatch,
}

impl FloppyAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Pause => "pause",
            Self::Stop => "stop",
            Self::Unwatch => "unwatch",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScrobbleOptions<'a> {
    pub action: FloppyAction,
    pub position_secs: Option<f64>,
    pub duration_secs: Option<f64>,
    /// Explicit completion decision for a stop. Manual marks force true.
    pub completed: Option<bool>,
    /// Manual watched mark: stop + completed + manual, never a play.
    pub manual: bool,
    /// When the viewing happened (manual mark / unwatch attribution).
    pub played_at_ms: Option<i64>,
    pub client_event_id: &'a str,
}

fn valid_duration(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v > 0.0)
}

fn valid_position(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

/// Percent 0..100 with two decimals when both position and duration exist.
pub fn progress_percent(position_secs: Option<f64>, duration_secs: Option<f64>) -> Option<f64> {
    let pos = valid_position(position_secs)?;
    let dur = valid_duration(duration_secs)?;
    let pct = ((pos / dur) * 100.0).clamp(0.0, 100.0);
    Some((pct * 100.0).round() / 100.0)
}

/// Builds the JSON body for `POST /api/v1/scrobble/`.
pub fn scrobble_body(target: &FloppyTarget, opts: &ScrobbleOptions<'_>) -> Option<Value> {
    if !target.is_valid() || opts.client_event_id.trim().is_empty() {
        return None;
    }
    let mut body = serde_json::Map::new();
    body.insert("action".into(), json!(opts.action.as_str()));
    body.insert("media_type".into(), json!(target.media_type));
    body.insert("ids".into(), json!(target.ids));
    body.insert("client_event_id".into(), json!(opts.client_event_id.trim()));
    let is_unwatch = opts.action == FloppyAction::Unwatch;
    if target.media_type == "episode" {
        if !is_unwatch {
            if !target.series_title.is_empty() {
                body.insert("series_title".into(), json!(target.series_title));
            }
            if !target.title.is_empty() {
                body.insert("title".into(), json!(target.title));
            }
        }
        body.insert("season_number".into(), json!(target.season));
        body.insert("episode_number".into(), json!(target.episode));
    } else if !is_unwatch && !target.title.is_empty() {
        body.insert("title".into(), json!(target.title));
    }

    let played_at = opts.played_at_ms.map(format_rfc3339_utc);
    if is_unwatch {
        if let Some(at) = played_at {
            body.insert("played_at".into(), json!(at));
        }
        return Some(Value::Object(body));
    }

    if opts.action == FloppyAction::Stop && opts.manual {
        body.insert("completed".into(), json!(true));
        body.insert("manual".into(), json!(true));
        if let Some(at) = played_at {
            body.insert("played_at".into(), json!(at));
        }
        return Some(Value::Object(body));
    }

    let pos = valid_position(opts.position_secs);
    let dur = valid_duration(opts.duration_secs);
    if let Some(p) = pos
        && p > 0.0
    {
        body.insert("position_seconds".into(), json!(p.round() as i64));
    }
    if let Some(d) = dur {
        body.insert("duration_seconds".into(), json!(d.round() as i64));
    }
    if let Some(pct) = progress_percent(pos, dur) {
        body.insert("progress_percent".into(), json!(pct));
    }
    if opts.action == FloppyAction::Stop {
        let completed = opts
            .completed
            .or_else(|| progress_percent(pos, dur).map(|p| p >= 90.0));
        if let Some(done) = completed {
            body.insert("completed".into(), json!(done));
        }
        if let Some(at) = played_at {
            body.insert("played_at".into(), json!(at));
        }
    }
    Some(Value::Object(body))
}

/// Whether a playback pause should be reported as a durable pause. Floppy's
/// skim floor is 1 % (or 30 s when no duration is known).
pub fn should_send_pause(position_secs: f64, duration_secs: f64) -> bool {
    if !position_secs.is_finite() || position_secs <= 0.0 {
        return false;
    }
    if duration_secs.is_finite() && duration_secs > 0.0 {
        (position_secs / duration_secs) * 100.0 >= 1.0
    } else {
        position_secs >= 30.0
    }
}

pub fn normalize_floppy_url(raw: &str) -> FloppyResult<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(FloppyError::InvalidUrl);
    }
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|_| FloppyError::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(FloppyError::InvalidUrl);
    }
    let mut path = url.path().trim_end_matches('/').to_string();
    if let Some(stripped) = path.strip_suffix("/api/v1") {
        path = stripped.trim_end_matches('/').to_string();
    }
    url.set_path(if path.is_empty() { "/" } else { &path });
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.as_str().trim_end_matches('/').to_string())
}

pub fn normalize_floppy_token(raw: &str) -> String {
    let token = raw.trim();
    let token = token
        .strip_prefix("Bearer ")
        .or_else(|| token.strip_prefix("bearer "))
        .unwrap_or(token)
        .trim();
    token.to_string()
}

fn deserialize_id_map<'de, D>(deserializer: D) -> Result<BTreeMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    let mut out = BTreeMap::new();
    if let Some(Value::Object(map)) = value {
        for (k, v) in map {
            match v {
                Value::String(s) if !s.trim().is_empty() => {
                    out.insert(k, s.trim().to_string());
                }
                Value::Number(n) => {
                    out.insert(k, n.to_string());
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FloppySyncRow {
    #[serde(default)]
    pub item_id: Option<i64>,
    #[serde(default)]
    pub sequence: Option<i64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub media_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub season_number: Option<i32>,
    #[serde(default)]
    pub episode_number: Option<i32>,
    #[serde(default)]
    pub watched: Option<bool>,
    #[serde(default)]
    pub completed: Option<bool>,
    #[serde(default)]
    pub watched_at: Option<String>,
    #[serde(default)]
    pub position_seconds: Option<i64>,
    #[serde(default)]
    pub duration_seconds: Option<i64>,
    #[serde(default)]
    pub play_count: Option<i64>,
    #[serde(default)]
    pub origin_key: Option<String>,
    #[serde(default, deserialize_with = "deserialize_id_map")]
    pub ids: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "deserialize_id_map")]
    pub episode_ids: BTreeMap<String, String>,
    #[serde(default)]
    pub floppy_kind: Option<String>,
    #[serde(default)]
    pub floppy_id: Option<String>,
}

impl FloppySyncRow {
    pub fn is_delete(&self) -> bool {
        self.kind
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case("delete"))
    }

    /// Picks the local content id matching this row: IMDb first, then TMDB,
    /// then the explicit source/media id. Rows that only carry provider ids
    /// the app cannot open return `None`.
    pub fn local_content_id(&self) -> Option<String> {
        let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if let Some(imdb) = self
            .ids
            .get("imdb")
            .map(|s| s.trim())
            .filter(|s| s.starts_with("tt") && numeric(&s[2..]))
        {
            return Some(imdb.to_string());
        }
        if let Some(tmdb) = self
            .ids
            .get("tmdb")
            .map(|s| s.trim())
            .filter(|s| numeric(s))
        {
            return Some(format!("tmdb:{tmdb}"));
        }
        let source = self
            .source
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let media_id = self.media_id.as_deref().unwrap_or("").trim();
        match source.as_str() {
            "imdb" if media_id.starts_with("tt") && numeric(&media_id[2..]) => {
                Some(media_id.to_string())
            }
            "tmdb" if numeric(media_id) => Some(format!("tmdb:{media_id}")),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FloppySyncPage {
    #[serde(default)]
    pub results: Vec<FloppySyncRow>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub cursor: Option<i64>,
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub next_cursor: Option<i64>,
    #[serde(default)]
    pub generation: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FloppyCursors {
    #[serde(default)]
    pub watched: i64,
    #[serde(default)]
    pub progress: i64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct FloppySyncUrls {
    #[serde(default)]
    pub watched: String,
    #[serde(default)]
    pub progress: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FloppyBootstrap {
    pub contract: u32,
    pub context: String,
    pub generation: String,
    #[serde(default)]
    pub cursors: FloppyCursors,
    #[serde(default)]
    pub feeds: FloppySyncUrls,
    #[serde(default)]
    pub snapshots: FloppySyncUrls,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FloppyConnectionSummary {
    #[serde(default)]
    pub connections: usize,
    #[serde(default)]
    pub failed_deliveries: u64,
    #[serde(default)]
    pub behind_by: u64,
    #[serde(default)]
    pub last_error: Option<String>,
}

pub fn connection_summary_from_value(value: &Value) -> FloppyConnectionSummary {
    let rows = value["results"].as_array().cloned().unwrap_or_default();
    let mut summary = FloppyConnectionSummary {
        connections: rows.len(),
        ..Default::default()
    };
    for row in &rows {
        if let Some(n) = row["failed_deliveries"].as_u64() {
            summary.failed_deliveries = summary.failed_deliveries.saturating_add(n);
        }
        if let Some(msg) = row["last_error_message"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && summary.last_error.is_none()
        {
            summary.last_error = Some(msg.to_string());
        }
        let mut consider = |checkpoint: &Value| {
            if let Some(n) = checkpoint["behind_by"].as_u64() {
                summary.behind_by = summary.behind_by.max(n);
            }
        };
        match &row["checkpoints"] {
            Value::Array(list) => list.iter().for_each(&mut consider),
            Value::Object(map) => map.values().for_each(&mut consider),
            _ => {}
        }
    }
    summary
}

/// Classifies a Floppy error response body (`code`, `detail`) without
/// touching the network.
pub fn classify_error(status: u16, value: &Value) -> FloppyError {
    let code = value["code"].as_str().unwrap_or("");
    match status {
        401 => FloppyError::Auth,
        403 => FloppyError::Forbidden,
        404 => FloppyError::NotFound,
        409 => match code {
            "sync_initializing" => FloppyError::SyncInitializing,
            "sync_reset_required"
            | "cursor_expired"
            | "cursor_invalid"
            | "sync_not_initialized" => FloppyError::SyncReset,
            _ => FloppyError::BadRequest,
        },
        400 => match code {
            "invalid_context" => FloppyError::SyncReset,
            _ => FloppyError::BadRequest,
        },
        500..=599 => FloppyError::Server(status),
        _ => FloppyError::BadRequest,
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

fn digits(s: &str, start: usize, len: usize) -> Option<i64> {
    let part = s.get(start..start + len)?;
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// Parses an ISO-8601 / RFC-3339 timestamp with an explicit offset into epoch
/// milliseconds.
pub fn parse_rfc3339_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 20 {
        return None;
    }
    let y = digits(s, 0, 4)?;
    let m = digits(s, 5, 2)?;
    let d = digits(s, 8, 2)?;
    let h = digits(s, 11, 2)?;
    let mi = digits(s, 14, 2)?;
    let se = digits(s, 17, 2)?;
    if s.as_bytes().get(4) != Some(&b'-')
        || s.as_bytes().get(7) != Some(&b'-')
        || !matches!(s.as_bytes().get(10), Some(b'T') | Some(b't') | Some(b' '))
        || s.as_bytes().get(13) != Some(&b':')
        || s.as_bytes().get(16) != Some(&b':')
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || h > 23
        || mi > 59
        || se > 60
    {
        return None;
    }
    let mut rest = &s[19..];
    let mut millis = 0i64;
    if let Some(frac) = rest.strip_prefix('.') {
        let n = frac.bytes().take_while(|b| b.is_ascii_digit()).count();
        if n == 0 {
            return None;
        }
        let mut value = 0i64;
        let mut used = 0;
        for b in frac.bytes().take(3) {
            value = value * 10 + i64::from(b - b'0');
            used += 1;
        }
        while used < 3 {
            value *= 10;
            used += 1;
        }
        millis = value;
        rest = &frac[n..];
    }
    let offset_secs = match rest.as_bytes().first().copied() {
        Some(b'Z') | Some(b'z') if rest.len() == 1 => 0,
        Some(sign @ (b'+' | b'-')) => {
            let hm = &rest[1..];
            let oh = digits(hm, 0, 2)?;
            let colon = hm.as_bytes().get(2) == Some(&b':');
            let om = if colon {
                digits(hm, 3, 2)?
            } else {
                digits(hm, 2, 2)?
            };
            if hm.len() != if colon { 5 } else { 4 } || oh > 23 || om > 59 {
                return None;
            }
            let total = oh * 3600 + om * 60;
            if sign == b'+' { total } else { -total }
        }
        _ => return None,
    };
    let days = days_from_civil(y, m, d);
    let secs = days * 86_400 + h * 3600 + mi * 60 + se - offset_secs;
    Some(secs * 1000 + millis)
}

/// Formats epoch milliseconds as an RFC-3339 UTC timestamp.
pub fn format_rfc3339_utc(ms: i64) -> String {
    let total_secs = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let days = total_secs.div_euclid(86_400);
    let sod = total_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

/// Client for a self-hosted Floppy instance.
#[derive(Clone)]
pub struct FloppyClient {
    http: Client,
    base_url: String,
    token: String,
}

impl FloppyClient {
    pub fn new(server_url: &str, token: &str) -> FloppyResult<Self> {
        let base_url = normalize_floppy_url(server_url)?;
        let token = normalize_floppy_token(token);
        if token.is_empty() {
            return Err(FloppyError::Auth);
        }
        Ok(Self {
            http: default_http_client().map_err(|e| FloppyError::Network(e.to_string()))?,
            base_url,
            token,
        })
    }

    fn api_url(&self, path: &str) -> FloppyResult<Url> {
        let raw = format!("{}/api/v1/{}", self.base_url, path.trim_start_matches('/'));
        Url::parse(&raw).map_err(|_| FloppyError::InvalidUrl)
    }

    fn resolve_url(&self, relative: &str) -> FloppyResult<Url> {
        let relative = relative.trim();
        if relative.is_empty() {
            return Err(FloppyError::InvalidUrl);
        }
        let raw = if relative.starts_with("http://") || relative.starts_with("https://") {
            relative.to_string()
        } else {
            format!("{}/{}", self.base_url, relative.trim_start_matches('/'))
        };
        let url = Url::parse(&raw).map_err(|_| FloppyError::InvalidUrl)?;
        let base = Url::parse(&self.base_url).map_err(|_| FloppyError::InvalidUrl)?;
        if url.scheme() != base.scheme()
            || url.host_str() != base.host_str()
            || url.port_or_known_default() != base.port_or_known_default()
        {
            return Err(FloppyError::InvalidUrl);
        }
        Ok(url)
    }

    async fn raw_request(
        &self,
        method: Method,
        url: Url,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> FloppyResult<(StatusCode, Value)> {
        let mut req = self
            .http
            .request(method, url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/json");
        if let Some(key) = idempotency_key {
            req = req.header("Idempotency-Key", key);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| FloppyError::Network(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| FloppyError::Network(e.to_string()))?;
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| json!({ "detail": text }))
        };
        Ok((status, value))
    }

    async fn connections_raw(&self) -> FloppyResult<Value> {
        let url = self.api_url("sync/connections/")?;
        let (status, value) = self.raw_request(Method::GET, url, None, None).await?;
        if status.is_success() {
            return Ok(value);
        }
        if status == StatusCode::FORBIDDEN || status == StatusCode::UNAUTHORIZED {
            return Err(FloppyError::Auth);
        }
        Err(classify_error(status.as_u16(), &value))
    }

    async fn error_for(
        &self,
        status: StatusCode,
        value: &Value,
        is_connections_probe: bool,
    ) -> FloppyError {
        if status == StatusCode::FORBIDDEN && !is_connections_probe {
            // Floppy returns 403 for both a dead token and a missing scope.
            // A low-scope connection check tells the two apart.
            return match self.connections_raw().await {
                Ok(_) => FloppyError::Forbidden,
                Err(FloppyError::Auth) => FloppyError::Auth,
                Err(_) => FloppyError::Forbidden,
            };
        }
        classify_error(status.as_u16(), value)
    }

    /// Checks the token against the low-scope connections endpoint and reads
    /// its diagnostics (failed deliveries / how far behind a connection is).
    pub async fn verify_connection(&self) -> FloppyResult<FloppyConnectionSummary> {
        let value = self.connections_raw().await?;
        Ok(connection_summary_from_value(&value))
    }

    /// Sends one playback / manual-mark event. Mutations carry both the body
    /// `client_event_id` and the `Idempotency-Key` header, as Floppy expects.
    pub async fn scrobble(
        &self,
        body: &Value,
        event_id: &str,
        min_progress: Option<u8>,
    ) -> FloppyResult<()> {
        let event_id = event_id.trim();
        if event_id.is_empty() {
            return Err(FloppyError::BadRequest);
        }
        let mut url = self.api_url("scrobble/")?;
        if let Some(min) = min_progress {
            if !(50..=100).contains(&min) {
                return Err(FloppyError::BadRequest);
            }
            url.query_pairs_mut()
                .append_pair("min_progress", &min.to_string());
        }
        let (status, value) = self
            .raw_request(Method::POST, url, Some(body), Some(event_id))
            .await?;
        if status.is_success() {
            return Ok(());
        }
        Err(self.error_for(status, &value, false).await)
    }

    /// Starts a reliable-sync baseline. Floppy answers `409 sync_initializing`
    /// while the account's first canonical repair runs; that is retried a few
    /// times before it is reported as still initializing.
    pub async fn bootstrap_sync(&self) -> FloppyResult<FloppyBootstrap> {
        let url = self.api_url("sync/bootstrap/")?;
        for attempt in 0..BOOTSTRAP_RETRIES {
            let (status, value) = self
                .raw_request(Method::POST, url.clone(), None, None)
                .await?;
            if status.is_success() {
                let boot: FloppyBootstrap = serde_json::from_value(value)
                    .map_err(|e| FloppyError::Decode(e.to_string()))?;
                if boot.contract != 2 {
                    return Err(FloppyError::Decode("unsupported sync contract".into()));
                }
                if boot.context.is_empty()
                    || boot.generation.is_empty()
                    || boot.feeds.watched.is_empty()
                    || boot.feeds.progress.is_empty()
                    || boot.snapshots.watched.is_empty()
                    || boot.snapshots.progress.is_empty()
                {
                    return Err(FloppyError::Decode("incomplete sync bootstrap".into()));
                }
                return Ok(boot);
            }
            let err = self.error_for(status, &value, false).await;
            if matches!(err, FloppyError::SyncInitializing) && attempt + 1 < BOOTSTRAP_RETRIES {
                tokio::time::sleep(BOOTSTRAP_RETRY_DELAY).await;
                continue;
            }
            return Err(err);
        }
        Err(FloppyError::SyncInitializing)
    }

    fn set_page_params(url: &mut Url, pairs: &[(&str, String)]) {
        let existing: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(k, _)| !pairs.iter().any(|(name, _)| k == *name))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        url.set_query(None);
        {
            let mut q = url.query_pairs_mut();
            for (k, v) in existing {
                q.append_pair(&k, &v);
            }
            for (k, v) in pairs {
                q.append_pair(k, v);
            }
        }
    }

    pub async fn fetch_snapshot_page(
        &self,
        relative_url: &str,
        after: Option<&str>,
    ) -> FloppyResult<FloppySyncPage> {
        let mut url = self.resolve_url(relative_url)?;
        let mut params = vec![("limit", "500".to_string())];
        if let Some(after) = after.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("after", after.to_string()));
        }
        Self::set_page_params(&mut url, &params);
        let (status, value) = self.raw_request(Method::GET, url, None, None).await?;
        if !status.is_success() {
            return Err(self.error_for(status, &value, false).await);
        }
        serde_json::from_value(value).map_err(|e| FloppyError::Decode(e.to_string()))
    }

    pub async fn fetch_feed_page(
        &self,
        relative_url: &str,
        cursor: i64,
    ) -> FloppyResult<FloppySyncPage> {
        let mut url = self.resolve_url(relative_url)?;
        Self::set_page_params(
            &mut url,
            &[
                ("cursor", cursor.max(0).to_string()),
                ("limit", "500".to_string()),
            ],
        );
        let (status, value) = self.raw_request(Method::GET, url, None, None).await?;
        if !status.is_success() {
            return Err(self.error_for(status, &value, false).await);
        }
        serde_json::from_value(value).map_err(|e| FloppyError::Decode(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(action: FloppyAction) -> ScrobbleOptions<'static> {
        ScrobbleOptions {
            action,
            client_event_id: "evt-1",
            ..Default::default()
        }
    }

    #[test]
    fn normalizes_server_urls_and_preserves_subpaths() {
        assert_eq!(
            normalize_floppy_url("floppy.example.com/").unwrap(),
            "https://floppy.example.com"
        );
        assert_eq!(
            normalize_floppy_url("http://127.0.0.1:8792/api/v1/").unwrap(),
            "http://127.0.0.1:8792"
        );
        assert_eq!(
            normalize_floppy_url("https://example.com/floppy/").unwrap(),
            "https://example.com/floppy"
        );
        assert!(matches!(
            normalize_floppy_url("ftp://example.com"),
            Err(FloppyError::InvalidUrl)
        ));
        assert!(matches!(
            normalize_floppy_url("https://user:pass@example.com"),
            Err(FloppyError::InvalidUrl)
        ));
        assert!(matches!(
            normalize_floppy_url(" "),
            Err(FloppyError::InvalidUrl)
        ));
        assert_eq!(
            normalize_floppy_token("  Bearer flp_abc  "),
            "flp_abc".to_string()
        );
        assert_eq!(normalize_floppy_token("Token flp_abc"), "Token flp_abc");
    }

    #[test]
    fn builds_ids_and_targets_from_content_ids() {
        assert_eq!(
            FloppyIds::from_content_id("tt0133093", Some("603")),
            FloppyIds {
                imdb: Some("tt0133093".into()),
                tmdb: Some("603".into()),
                tvdb: None,
                anidb: None,
            }
        );
        assert_eq!(
            FloppyIds::from_content_id("tmdb:603", None).tmdb.as_deref(),
            Some("603")
        );
        assert_eq!(
            FloppyIds::from_content_id("tvdb:81189", None)
                .tvdb
                .as_deref(),
            Some("81189")
        );
        assert_eq!(
            FloppyIds::from_content_id("anidb:123", None)
                .anidb
                .as_deref(),
            Some("123")
        );
        assert!(FloppyIds::from_content_id("kitsu:42", None).is_empty());

        let movie = target_from_content("tt0133093", "movie", "The Matrix", "", None, None, None)
            .expect("movie target");
        assert_eq!(movie.media_type, "movie");
        assert_eq!(movie.title, "The Matrix");
        assert!(target_from_content("tt0133093", "series", "Show", "", None, None, None).is_none());
        let ep = target_from_content(
            "tmdb:1668",
            "series",
            "Friends",
            "The Pilot",
            Some(1),
            Some(1),
            None,
        )
        .expect("episode target");
        assert_eq!(ep.media_type, "episode");
        assert_eq!(ep.title, "The Pilot");
        assert_eq!(ep.series_title, "Friends");
        assert_eq!(ep.season, Some(1));
        assert_eq!(ep.episode, Some(1));
    }

    #[test]
    fn scrobble_bodies_match_the_floppy_contract() {
        let movie = FloppyTarget::movie(
            FloppyIds {
                imdb: Some("tt0133093".into()),
                tmdb: Some("603".into()),
                ..Default::default()
            },
            "The Matrix",
        );
        let start = scrobble_body(
            &movie,
            &ScrobbleOptions {
                position_secs: Some(1800.0),
                duration_secs: Some(7200.0),
                ..opts(FloppyAction::Start)
            },
        )
        .unwrap();
        assert_eq!(start["action"], "start");
        assert_eq!(start["media_type"], "movie");
        assert_eq!(start["ids"]["tmdb"], "603");
        assert_eq!(start["position_seconds"], 1800);
        assert_eq!(start["duration_seconds"], 7200);
        assert_eq!(start["progress_percent"], 25.0);
        assert!(start.get("completed").is_none());
        assert!(start.get("manual").is_none());

        let stop = scrobble_body(
            &movie,
            &ScrobbleOptions {
                position_secs: Some(6800.0),
                duration_secs: Some(7200.0),
                completed: Some(true),
                ..opts(FloppyAction::Stop)
            },
        )
        .unwrap();
        assert_eq!(stop["action"], "stop");
        assert_eq!(stop["completed"], true);
        assert!(stop.get("manual").is_none());
        assert_eq!(stop["played_at"], Value::Null);

        let manual = scrobble_body(
            &movie,
            &ScrobbleOptions {
                position_secs: Some(300.0),
                duration_secs: Some(7200.0),
                manual: true,
                played_at_ms: Some(1_700_000_000_123),
                ..opts(FloppyAction::Stop)
            },
        )
        .unwrap();
        assert_eq!(manual["manual"], true);
        assert_eq!(manual["completed"], true);
        assert_eq!(manual["played_at"], "2023-11-14T22:13:20.123Z");
        assert!(manual.get("position_seconds").is_none());
        assert!(manual.get("progress_percent").is_none());

        let unwatch = scrobble_body(
            &movie,
            &ScrobbleOptions {
                played_at_ms: Some(1_700_000_000_000),
                ..opts(FloppyAction::Unwatch)
            },
        )
        .unwrap();
        assert_eq!(unwatch["action"], "unwatch");
        assert!(unwatch.get("title").is_none());
        assert!(unwatch.get("completed").is_none());
        assert_eq!(unwatch["played_at"], "2023-11-14T22:13:20.000Z");

        let episode = FloppyTarget::episode(
            FloppyIds {
                imdb: Some("tt11280740".into()),
                ..Default::default()
            },
            "Good News About Hell",
            "Severance",
            1,
            1,
        );
        let ep_body = scrobble_body(
            &episode,
            &ScrobbleOptions {
                completed: Some(false),
                ..opts(FloppyAction::Stop)
            },
        )
        .unwrap();
        assert_eq!(ep_body["media_type"], "episode");
        assert_eq!(ep_body["season_number"], 1);
        assert_eq!(ep_body["episode_number"], 1);
        assert_eq!(ep_body["series_title"], "Severance");
        assert_eq!(ep_body["title"], "Good News About Hell");
        assert_eq!(ep_body["completed"], false);
    }

    #[test]
    fn percent_rounding_and_pause_floor() {
        assert_eq!(progress_percent(Some(0.0), Some(0.0)), None);
        assert_eq!(progress_percent(Some(1.0), Some(3.0)), Some(33.33));
        assert_eq!(progress_percent(Some(9999.0), Some(3.0)), Some(100.0));
        assert!(should_send_pause(120.0, 7200.0));
        assert!(!should_send_pause(60.0, 7200.0));
        assert!(!should_send_pause(30.0, 7200.0));
        assert!(should_send_pause(30.0, 0.0));
        assert!(!should_send_pause(0.0, 7200.0));
        let movie = FloppyTarget::movie(
            FloppyIds {
                tmdb: Some("603".into()),
                ..Default::default()
            },
            "The Matrix",
        );
        let stop = scrobble_body(
            &movie,
            &ScrobbleOptions {
                position_secs: Some(6800.0),
                duration_secs: Some(7200.0),
                ..opts(FloppyAction::Stop)
            },
        )
        .unwrap();
        assert_eq!(stop["completed"], true);
        let pause = scrobble_body(
            &movie,
            &ScrobbleOptions {
                position_secs: Some(7200.0),
                duration_secs: Some(7200.0),
                ..opts(FloppyAction::Pause)
            },
        )
        .unwrap();
        assert!(pause.get("completed").is_none());
    }

    #[test]
    fn timestamps_roundtrip_and_respect_offsets() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("2023-11-14T23:13:20+01:00"),
            Some(1_700_000_000_000)
        );
        assert_eq!(
            parse_rfc3339_ms("2023-11-14T22:13:20.123456Z"),
            Some(1_700_000_000_123)
        );
        assert_eq!(
            format_rfc3339_utc(1_700_000_000_123),
            "2023-11-14T22:13:20.123Z"
        );
        assert!(parse_rfc3339_ms("2023-11-14 22:13:20").is_none());
        assert!(parse_rfc3339_ms("not a date").is_none());
        let ms = 1_765_000_000_456;
        assert_eq!(parse_rfc3339_ms(&format_rfc3339_utc(ms)), Some(ms));
    }

    #[test]
    fn parses_sync_rows_and_error_codes() {
        let row: FloppySyncRow = serde_json::from_value(json!({
            "item_id": 12,
            "kind": "upsert",
            "media_type": "episode",
            "season_number": 2,
            "episode_number": 3,
            "watched": true,
            "watched_at": "2026-01-01T20:30:00Z",
            "ids": {"imdb": "tt0944947", "tmdb": 1399},
            "episode_ids": {"tvdb": 123456}
        }))
        .unwrap();
        assert_eq!(row.local_content_id().as_deref(), Some("tt0944947"));
        assert_eq!(row.ids.get("tmdb").map(String::as_str), Some("1399"));
        assert_eq!(row.season_number, Some(2));
        assert_eq!(row.episode_number, Some(3));
        assert!(!row.is_delete());

        let tmdb_only: FloppySyncRow = serde_json::from_value(json!({
            "media_type": "movie",
            "source": "tmdb",
            "media_id": "603",
            "ids": {}
        }))
        .unwrap();
        assert_eq!(tmdb_only.local_content_id().as_deref(), Some("tmdb:603"));
        let unknown: FloppySyncRow = serde_json::from_value(json!({
            "media_type": "movie",
            "source": "mal",
            "media_id": "42",
            "ids": {"mal": "42"}
        }))
        .unwrap();
        assert_eq!(unknown.local_content_id(), None);

        assert!(matches!(
            classify_error(409, &json!({"code": "cursor_expired"})),
            FloppyError::SyncReset
        ));
        assert!(matches!(
            classify_error(409, &json!({"code": "sync_initializing"})),
            FloppyError::SyncInitializing
        ));
        assert!(matches!(
            classify_error(400, &json!({"code": "invalid_context"})),
            FloppyError::SyncReset
        ));
        assert!(matches!(
            classify_error(404, &json!({})),
            FloppyError::NotFound
        ));
        assert!(matches!(
            classify_error(403, &json!({"detail": "no"})),
            FloppyError::Forbidden
        ));
        assert!(matches!(
            classify_error(503, &json!({})),
            FloppyError::Server(503)
        ));
    }

    #[test]
    fn summarizes_connection_diagnostics() {
        let value = json!({"results": [
            {"origin_key": "a", "failed_deliveries": 2, "last_error_message": "boom",
             "checkpoints": {"watched": {"behind_by": 4}, "progress": {"behind_by": 9}}},
            {"origin_key": "b", "failed_deliveries": 1,
             "checkpoints": [{"behind_by": 3}]}
        ]});
        let summary = connection_summary_from_value(&value);
        assert_eq!(summary.connections, 2);
        assert_eq!(summary.failed_deliveries, 3);
        assert_eq!(summary.behind_by, 9);
        assert_eq!(summary.last_error.as_deref(), Some("boom"));
    }
}
