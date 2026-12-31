use crate::{IntegrationError, Result, default_http_client};
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep_until};

const SIMKL_API_URL: &str = "https://api.simkl.com";
// Simkl spaces reads and account mutations separately across all active clients.
static NEXT_READ: Mutex<Option<Instant>> = Mutex::const_new(None);
static NEXT_WRITE: Mutex<Option<Instant>> = Mutex::const_new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimklPinResponse {
    #[serde(default)]
    pub result: Option<String>,
    pub device_code: Option<String>,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub verification_url: Option<String>,
    pub expires_in: Option<u64>,
    pub interval: Option<u64>,
}

/// Answer of `GET /oauth/pin/{user_code}`. `result == "OK"` with an
/// `access_token` means the user approved the PIN; `result == "KO"` without a
/// `device_code` means "still waiting"; a non-blank `device_code` means the
/// PIN is gone (expired or already used).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklPinStatus {
    pub result: String,
    pub access_token: Option<String>,
    pub device_code: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklMedia {
    pub title: Option<String>,
    pub year: Option<i32>,
    /// Minutes.
    pub runtime: Option<i64>,
    pub ids: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklPlaybackEpisode {
    pub season: Option<i32>,
    pub number: Option<i32>,
    pub title: Option<String>,
}

/// One item of `GET /sync/playback`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklPlaybackSession {
    pub id: Option<u64>,
    /// Watched percentage (0..=100).
    pub progress: f64,
    pub paused_at: Option<String>,
    pub watched_at: Option<String>,
    pub r#type: Option<String>,
    pub movie: Option<SimklMedia>,
    pub show: Option<SimklMedia>,
    pub anime: Option<SimklMedia>,
    pub episode: Option<SimklPlaybackEpisode>,
}

impl SimklPlaybackSession {
    /// Movie or show object of the session.
    pub fn media(&self) -> Option<&SimklMedia> {
        self.movie.as_ref().or(self.anime.as_ref()).or(self.show.as_ref())
    }

    pub fn is_movie(&self) -> bool {
        self.movie.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklLibraryEpisode {
    pub number: Option<i32>,
    pub watched_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklLibrarySeason {
    pub number: Option<i32>,
    pub episodes: Vec<SimklLibraryEpisode>,
}

/// One entry of `GET /sync/all-items` (`shows`, `movies` or `anime`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklLibraryEntry {
    pub last_watched_at: Option<String>,
    pub status: Option<String>,
    pub movie: Option<SimklMedia>,
    pub show: Option<SimklMedia>,
    pub anime: Option<SimklMedia>,
    /// Flat fallback for entries that carry the media fields at top level.
    pub title: Option<String>,
    pub year: Option<i32>,
    pub ids: Value,
    pub seasons: Vec<SimklLibrarySeason>,
}

impl SimklLibraryEntry {
    pub fn media(&self) -> Option<&SimklMedia> {
        self.movie
            .as_ref()
            .or(self.anime.as_ref())
            .or(self.show.as_ref())
    }

    /// Local content id: IMDb (`tt…`) when present, else `tmdb:<id>`.
    pub fn content_id(&self) -> Option<String> {
        match self.media() {
            Some(media) => content_id_from_simkl_ids(&media.ids),
            None => content_id_from_simkl_ids(&self.ids),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SimklAllItems {
    pub shows: Vec<SimklLibraryEntry>,
    pub movies: Vec<SimklLibraryEntry>,
    pub anime: Vec<SimklLibraryEntry>,
}

/// Local content id from a Simkl `ids` object: IMDb (`tt…`) when present,
/// else `tmdb:<id>`.
pub fn content_id_from_simkl_ids(ids: &Value) -> Option<String> {
    let imdb = ids
        .get("imdb")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(imdb) = imdb {
        return Some(imdb.to_string());
    }
    let tmdb = ids.get("tmdb").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    });
    tmdb.map(|id| format!("tmdb:{id}"))
}

/// Maps a local content id to the Simkl id bag (`{"imdb": "tt…"}` or
/// `{"tmdb": 123}`). Returns `None` for ids Simkl cannot match.
pub fn simkl_ids_for_content(content_id: &str) -> Option<Value> {
    let id = content_id.trim();
    if id.starts_with("tt") && id.len() > 2 && id[2..].chars().all(|c| c.is_ascii_digit()) {
        return Some(json!({ "imdb": id }));
    }
    if let Some(rest) = id.strip_prefix("tmdb:")
        && let Ok(n) = rest.trim().parse::<u64>()
    {
        return Some(json!({ "tmdb": n }));
    }
    None
}

/// `POST /scrobble/{start|pause|stop}` payload. Progress is a rounded
/// percentage (0..=100).
pub fn simkl_scrobble_body(
    progress_percent: f64,
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> Option<Value> {
    let ids = simkl_ids_for_content(content_id)?;
    let raw = if progress_percent.is_finite() {
        progress_percent.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let progress = (raw * 100.0).round() / 100.0;
    match (season, episode) {
        (Some(season), Some(episode)) => Some(json!({
            "progress": progress,
            "show": { "ids": ids },
            "episode": { "season": season, "number": episode },
        })),
        _ => Some(json!({
            "progress": progress,
            "movie": { "ids": ids },
        })),
    }
}

/// Body for `POST /sync/history` (add, `watched_at` = ISO UTC timestamp) and
/// `POST /sync/history/remove` (remove, `watched_at` = `None`).
pub fn simkl_history_body(
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
    is_series: bool,
    watched_at: Option<&str>,
) -> Option<Value> {
    let ids = simkl_ids_for_content(content_id)?;
    match (season, episode) {
        (Some(season), Some(episode)) if season >= 0 && episode > 0 => {
            let mut episode_obj = json!({ "number": episode });
            if let Some(at) = watched_at {
                episode_obj["watched_at"] = json!(at);
            }
            Some(json!({
                "shows": [{
                    "ids": ids,
                    "seasons": [{ "number": season, "episodes": [episode_obj] }],
                }],
            }))
        }
        _ if is_series => {
            let mut show = json!({ "ids": ids });
            if let Some(at) = watched_at {
                show["status"] = json!("completed");
                show["watched_at"] = json!(at);
            }
            Some(json!({ "shows": [show] }))
        }
        _ => {
            let mut movie = json!({ "ids": ids });
            if let Some(at) = watched_at {
                movie["watched_at"] = json!(at);
            }
            Some(json!({ "movies": [movie] }))
        }
    }
}

#[derive(Clone)]
pub struct SimklClient {
    http: Client,
    client_id: String,
}

impl SimklClient {
    pub fn new(client_id: impl Into<String>) -> Result<Self> {
        Ok(Self {
            http: default_http_client()?,
            client_id: client_id.into().trim().to_string(),
        })
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value> {
        let (limit, interval) = if method == Method::GET {
            (&NEXT_READ, Duration::from_millis(100))
        } else {
            (&NEXT_WRITE, Duration::from_secs(1))
        };
        let mut next_request = limit.lock().await;
        if let Some(time) = *next_request {
            sleep_until(time).await;
        }
        let mut req = self
            .http
            .request(method, format!("{SIMKL_API_URL}{path}"))
            // The Simkl API docs require `app-name` in lowercase ("short, lowercase
            // identifier") and accept the client_id in the query only — not in both places.
            .query(&[
                ("client_id", self.client_id.as_str()),
                ("app-name", "nuvio-desktop-rust"),
                ("app-version", env!("CARGO_PKG_VERSION")),
            ])
            .query(query);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        let resp = req.send().await.map_err(reqwest::Error::without_url);
        *next_request = Some(Instant::now() + interval);
        drop(next_request);
        let resp = resp?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if status.as_u16() == 409 && path == "/scrobble/stop" {
            return Ok(Value::Null);
        }
        if !status.is_success() {
            let text = String::from_utf8_lossy(&bytes);
            let trimmed = text.trim();
            // Scrobble has a 20 s lock per user: a duplicate call comes back as
            // HTTP 400 with `RATE_LIMIT` in the body. That is benign (same as the
            // 409 from /scrobble/stop), so it does not become a UI error.
            if status.as_u16() == 400
                && path.starts_with("/scrobble/")
                && trimmed.to_ascii_lowercase().contains("rate_limit")
            {
                return Ok(Value::Null);
            }
            // The Simkl body carries `error`/`code`/`message` (e.g. max_items,
            // empty_field, unauthorized_client). Passing that on lets the UI
            // diagnose the 400 instead of only showing "Simkl".
            let body = if trimmed.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                trimmed.chars().take(400).collect::<String>()
            };
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        if bytes.is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_slice(&bytes)?)
        }
    }

    pub async fn request_pin(&self) -> Result<SimklPinResponse> {
        let value = self
            .request(Method::GET, "/oauth/pin", None, &[], None)
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Polls a PIN request once (`GET /oauth/pin/{user_code}`).
    pub async fn poll_pin(&self, user_code: &str) -> Result<SimklPinStatus> {
        let path = format!("/oauth/pin/{}", user_code.trim());
        let value = self.request(Method::GET, &path, None, &[], None).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Display name of the connected account (`POST /users/settings`).
    pub async fn get_username(&self, access_token: &str) -> Result<String> {
        let value = self
            .request(Method::POST, "/users/settings", Some(access_token), &[], None)
            .await?;
        let name = value
            .pointer("/user/name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(name.unwrap_or_default())
    }

    /// `GET /sync/playback`: in-progress movies and episodes.
    pub async fn get_playback(&self, access_token: &str) -> Result<Vec<SimklPlaybackSession>> {
        let value = self
            .request(Method::GET, "/sync/playback", Some(access_token), &[], None)
            .await?;
        if value.is_null() {
            return Ok(Vec::new());
        }
        Ok(serde_json::from_value(value).unwrap_or_default())
    }

    pub async fn get_all_items(&self, access_token: &str) -> Result<Value> {
        // Phase 1 of the sync guide: `extended=full_anime_seasons` loads
        // `seasons[].episodes[]` (with the TVDB mapping for anime),
        // `episode_watched_at` adds the timestamps used by the history and
        // `episode_tvdb_id` lets episodes match TVDB.
        const RICH: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_watched_at", "yes"),
            ("episode_tvdb_id", "yes"),
            ("include_all_episodes", "yes"),
        ];
        // `include_all_episodes=yes` synthesizes episodes for everything that is
        // completed/dropped and, in large libraries, exceeds the limit of
        // episodes per response (`400 max_items`). `original` is the light
        // variant documented for that case.
        const LIGHTER: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_watched_at", "yes"),
            ("episode_tvdb_id", "yes"),
            ("include_all_episodes", "original"),
        ];
        // Last resort: no episode lists, so the library still syncs
        // (and the user keeps seeing what they have already watched).
        const MINIMAL: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_tvdb_id", "yes"),
        ];
        let mut last_error = None;
        for query in [RICH, LIGHTER, MINIMAL] {
            match self
                .request(Method::GET, "/sync/all-items", Some(access_token), query, None)
                .await
            {
                Ok(value) => return Ok(value),
                // 400 is deterministic in the parameters, but `max_items` is
                // solved by asking for less data; the others try the same.
                Err(err @ IntegrationError::Api { status: 400, .. }) => last_error = Some(err),
                Err(err) => return Err(err),
            }
        }
        Err(last_error.expect("at least one sync attempt was made"))
    }

    /// Typed view of `GET /sync/all-items` (watched movies and episodes).
    pub async fn get_all_items_typed(&self, access_token: &str) -> Result<SimklAllItems> {
        let value = self.get_all_items(access_token).await?;
        Ok(parse_all_items(&value))
    }

    /// Adds items to the watched history (`POST /sync/history`).
    pub async fn add_history(&self, access_token: &str, body: &Value) -> Result<Value> {
        self.request(Method::POST, "/sync/history", Some(access_token), &[], Some(body))
            .await
    }

    /// Removes items from the watched history (`POST /sync/history/remove`).
    pub async fn remove_history(&self, access_token: &str, body: &Value) -> Result<Value> {
        self.request(
            Method::POST,
            "/sync/history/remove",
            Some(access_token),
            &[],
            Some(body),
        )
        .await
    }
}

/// Tolerant parser for `/sync/all-items`: Simkl can answer `null` or `[]`
/// for an empty library.
pub fn parse_all_items(value: &Value) -> SimklAllItems {
    if !value.is_object() {
        return SimklAllItems::default();
    }
    SimklAllItems {
        shows: list_field(value, "shows"),
        movies: list_field(value, "movies"),
        anime: list_field(value, "anime"),
    }
}

fn list_field(value: &Value, key: &str) -> Vec<SimklLibraryEntry> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_items_parses_movies_shows_and_anime() {
        let raw = json!({
            "movies": [{"status": "completed", "last_watched_at": "2026-01-02T10:00:00Z",
                "movie": {"title": "Inception", "year": 2010, "ids": {"simkl": 1, "imdb": "tt1375666", "tmdb": 27205}}}],
            "shows": [{"last_watched_at": "2026-02-01T20:00:00Z",
                "show": {"title": "Breaking Bad", "ids": {"imdb": "tt0903747"}},
                "seasons": [{"number": 1, "episodes": [
                    {"number": 1, "watched_at": "2026-01-01T20:00:00Z"},
                    {"number": 2, "watched_at": "2026-02-01T20:00:00Z"}]}]}],
            "anime": []
        });
        let items = parse_all_items(&raw);
        assert_eq!(items.movies.len(), 1);
        assert_eq!(items.movies[0].content_id().as_deref(), Some("tt1375666"));
        assert_eq!(items.shows[0].content_id().as_deref(), Some("tt0903747"));
        assert_eq!(items.shows[0].seasons[0].episodes[1].number, Some(2));
        assert!(items.anime.is_empty());
        assert!(parse_all_items(&Value::Null).shows.is_empty());
        assert!(parse_all_items(&json!([])).movies.is_empty());
    }

    #[test]
    fn playback_parses_percent_runtime_and_episode() {
        let raw = json!([{
            "id": 123, "progress": 42.123, "paused_at": "2026-03-01T10:00:00Z", "type": "episode",
            "episode": {"season": 2, "number": 3, "title": "Bit by a Dead Bee"},
            "show": {"title": "Breaking Bad", "runtime": 47, "ids": {"imdb": "tt0903747"}}
        }, {
            "id": 124, "progress": 10, "type": "movie",
            "movie": {"title": "Inception", "runtime": 148, "ids": {"tmdb": 27205}}
        }]);
        let items: Vec<SimklPlaybackSession> = serde_json::from_value(raw).unwrap();
        assert_eq!(items.len(), 2);
        assert!(!items[0].is_movie());
        assert_eq!(items[0].episode.as_ref().and_then(|e| e.season), Some(2));
        assert_eq!(items[0].media().and_then(|m| m.runtime), Some(47));
        assert_eq!(
            content_id_from_simkl_ids(&items[0].media().unwrap().ids).as_deref(),
            Some("tt0903747")
        );
        assert!(items[1].is_movie());
        assert_eq!(
            content_id_from_simkl_ids(&items[1].media().unwrap().ids).as_deref(),
            Some("tmdb:27205")
        );
    }

    #[test]
    fn scrobble_body_rounds_progress_and_clamps() {
        let movie = simkl_scrobble_body(42.126, "tt1375666", None, None).unwrap();
        assert_eq!(movie, json!({"progress": 42.13, "movie": {"ids": {"imdb": "tt1375666"}}}));

        let ep = simkl_scrobble_body(100.0, "tt0903747", Some(1), Some(2)).unwrap();
        assert_eq!(
            ep,
            json!({"progress": 100.0, "show": {"ids": {"imdb": "tt0903747"}}, "episode": {"season": 1, "number": 2}})
        );
        assert!(simkl_scrobble_body(5.0, "foo", None, None).is_none());
    }

    #[test]
    fn history_body_add_and_remove() {
        let add = simkl_history_body("tt0903747", Some(1), Some(2), true, Some("2026-02-01T20:00:00Z")).unwrap();
        assert_eq!(
            add,
            json!({"shows": [{"ids": {"imdb": "tt0903747"}, "seasons": [{"number": 1, "episodes": [{"number": 2, "watched_at": "2026-02-01T20:00:00Z"}]}]}]})
        );
        let remove = simkl_history_body("tt0903747", Some(1), Some(2), true, None).unwrap();
        assert_eq!(
            remove,
            json!({"shows": [{"ids": {"imdb": "tt0903747"}, "seasons": [{"number": 1, "episodes": [{"number": 2}]}]}]})
        );
        let movie = simkl_history_body("tt1375666", None, None, false, None).unwrap();
        assert_eq!(movie, json!({"movies": [{"ids": {"imdb": "tt1375666"}}]}));
        let show = simkl_history_body("tt0903747", None, None, true, Some("2026-02-01T20:00:00Z")).unwrap();
        assert_eq!(
            show,
            json!({"shows": [{"ids": {"imdb": "tt0903747"}, "status": "completed", "watched_at": "2026-02-01T20:00:00Z"}]})
        );
    }

    #[test]
    fn pin_status_parses_pending_and_approved() {
        let pending: SimklPinStatus = serde_json::from_value(json!({"result": "KO"})).unwrap();
        assert_eq!(pending.result, "KO");
        assert!(pending.access_token.is_none());
        let approved: SimklPinStatus =
            serde_json::from_value(json!({"result": "OK", "access_token": "tok"})).unwrap();
        assert_eq!(approved.access_token.as_deref(), Some("tok"));
        let gone: SimklPinStatus =
            serde_json::from_value(json!({"result": "KO", "device_code": "abc"})).unwrap();
        assert_eq!(gone.device_code.as_deref(), Some("abc"));
    }
}
