use crate::{IntegrationError, Result, default_http_client};
use reqwest::{Client, Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const TRAKT_API_URL: &str = "https://api.trakt.tv";
/// Default redirect URI used by device-code Trakt apps when none is configured.
pub const TRAKT_DEFAULT_REDIRECT_URI: &str = "urn:ietf:wg:oauth:2.0:oob";
pub const TRAKT_ACTIVATE_URL: &str = "https://trakt.tv/activate";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraktCredentials {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

impl TraktCredentials {
    pub fn new(
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        redirect_uri: impl Into<String>,
    ) -> Self {
        let redirect_uri = redirect_uri.into().trim().to_string();
        Self {
            client_id: client_id.into().trim().to_string(),
            client_secret: client_secret.into().trim().to_string(),
            redirect_uri: if redirect_uri.is_empty() {
                TRAKT_DEFAULT_REDIRECT_URI.to_string()
            } else {
                redirect_uri
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktToken {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    /// Unix epoch seconds when the token was created.
    pub created_at: u64,
}

/// Response of `POST /oauth/device/code`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TraktDeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
}

impl Default for TraktDeviceCode {
    fn default() -> Self {
        Self {
            device_code: String::new(),
            user_code: String::new(),
            verification_url: TRAKT_ACTIVATE_URL.to_string(),
            expires_in: 600,
            interval: 5,
        }
    }
}

/// Result of one `POST /oauth/device/token` poll.
#[derive(Debug, Clone)]
pub enum TraktDevicePoll {
    Pending,
    SlowDown,
    Expired,
    Denied,
    Token(TraktToken),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktIds {
    pub trakt: Option<u64>,
    pub slug: Option<String>,
    pub imdb: Option<String>,
    pub tmdb: Option<u64>,
    pub tvdb: Option<u64>,
}

impl TraktIds {
    /// Local content id: IMDb (`tt…`) when present, else `tmdb:<id>`.
    pub fn content_id(&self) -> Option<String> {
        let imdb = self
            .imdb
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(imdb) = imdb {
            return Some(imdb.to_string());
        }
        self.tmdb.map(|id| format!("tmdb:{id}"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktMedia {
    pub title: Option<String>,
    pub year: Option<i32>,
    /// Minutes. Only sent by Trakt with `extended=full`.
    pub runtime: Option<i64>,
    pub ids: TraktIds,
}

impl TraktMedia {
    pub fn content_id(&self) -> Option<String> {
        self.ids.content_id()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktEpisode {
    pub season: Option<i32>,
    pub number: Option<i32>,
    pub title: Option<String>,
    pub ids: TraktIds,
}

/// One item of `GET /sync/playback?extended=full`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktPlaybackItem {
    pub id: u64,
    /// Watched percentage (0..=100).
    pub progress: f64,
    pub paused_at: Option<String>,
    pub r#type: String,
    pub movie: Option<TraktMedia>,
    pub episode: Option<TraktEpisode>,
    pub show: Option<TraktMedia>,
}

/// One item of `GET /sync/watched/movies?extended=full`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktWatchedMovie {
    pub plays: u32,
    pub last_watched_at: Option<String>,
    pub movie: Option<TraktMedia>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktWatchedEpisode {
    pub number: Option<i32>,
    pub plays: u32,
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktWatchedSeason {
    pub number: Option<i32>,
    pub episodes: Vec<TraktWatchedEpisode>,
}

/// One item of `GET /sync/watched/shows?extended=progress`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TraktWatchedShow {
    pub plays: u32,
    pub last_watched_at: Option<String>,
    pub show: Option<TraktMedia>,
    pub seasons: Vec<TraktWatchedSeason>,
}

/// Maps a local content id to the Trakt id bag (`{"imdb": "tt…"}` or
/// `{"tmdb": 123}`). Returns `None` for ids Trakt cannot match.
pub fn trakt_ids_for_content(content_id: &str) -> Option<Value> {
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

/// `POST /scrobble/{start|pause|stop}` payload. Episodes carry the show ids
/// plus season/number; movies only carry the movie ids.
pub fn scrobble_body(
    progress_percent: f64,
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> Option<Value> {
    let ids = trakt_ids_for_content(content_id)?;
    let progress = if progress_percent.is_finite() {
        progress_percent.clamp(0.0, 100.0)
    } else {
        0.0
    };
    match (season, episode) {
        (Some(season), Some(episode)) => Some(json!({
            "progress": progress,
            "episode": { "season": season, "number": episode },
            "show": { "ids": ids },
        })),
        _ => Some(json!({
            "progress": progress,
            "movie": { "ids": ids },
        })),
    }
}

/// Body for `POST /sync/history` and `POST /sync/history/remove`: a movie, a
/// whole show, or a single episode of a show.
pub fn history_body(
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
    is_series: bool,
) -> Option<Value> {
    let ids = trakt_ids_for_content(content_id)?;
    match (season, episode) {
        (Some(season), Some(episode)) if season >= 0 && episode > 0 => Some(json!({
            "shows": [{
                "ids": ids,
                "seasons": [{ "number": season, "episodes": [{ "number": episode }] }],
            }],
        })),
        _ if is_series => Some(json!({ "shows": [{ "ids": ids }] })),
        _ => Some(json!({ "movies": [{ "ids": ids }] })),
    }
}

#[derive(Clone)]
pub struct TraktClient {
    http: Client,
    creds: TraktCredentials,
}

impl TraktClient {
    pub fn new(creds: TraktCredentials) -> Result<Self> {
        Ok(Self {
            http: default_http_client()?,
            creds,
        })
    }

    fn api(&self, method: Method, path: &str, access_token: Option<&str>) -> RequestBuilder {
        let mut req = self
            .http
            .request(method, format!("{TRAKT_API_URL}{path}"))
            .header("trakt-api-version", "2")
            .header("trakt-api-key", &self.creds.client_id);
        if let Some(token) = access_token {
            req = req.bearer_auth(token);
        }
        req
    }

    async fn send_json(&self, resp: reqwest::Response) -> Result<Value> {
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        if body.trim().is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&body)?)
    }

    pub async fn exchange_code(&self, code: &str) -> Result<TraktToken> {
        let resp = self
            .http
            .post(format!("{TRAKT_API_URL}/oauth/token"))
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({
                "code": code,
                "client_id": self.creds.client_id,
                "client_secret": self.creds.client_secret,
                "redirect_uri": self.creds.redirect_uri,
                "grant_type": "authorization_code"
            }))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(serde_json::from_str(&body)?)
    }

    /// Starts the device authorization flow (`POST /oauth/device/code`).
    pub async fn request_device_code(&self) -> Result<TraktDeviceCode> {
        let resp = self
            .api(Method::POST, "/oauth/device/code", None)
            .json(&json!({ "client_id": self.creds.client_id }))
            .send()
            .await?;
        let value = self.send_json(resp).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Polls `POST /oauth/device/token` once. Trakt answers 400 while the user
    /// has not approved yet, 410 when the code expired, 418 when denied and
    /// 429 when polling too fast.
    pub async fn poll_device_token(&self, device_code: &str) -> Result<TraktDevicePoll> {
        let resp = self
            .api(Method::POST, "/oauth/device/token", None)
            .json(&json!({
                "code": device_code,
                "client_id": self.creds.client_id,
                "client_secret": self.creds.client_secret,
            }))
            .send()
            .await?;
        let status = resp.status().as_u16();
        let body = resp.text().await?;
        match status {
            200 => Ok(TraktDevicePoll::Token(serde_json::from_str(&body)?)),
            400 => Ok(TraktDevicePoll::Pending),
            410 => Ok(TraktDevicePoll::Expired),
            418 => Ok(TraktDevicePoll::Denied),
            429 => Ok(TraktDevicePoll::SlowDown),
            _ => Err(IntegrationError::Api { status, body }),
        }
    }

    /// Refreshes an access token (`grant_type=refresh_token`).
    pub async fn refresh_token(&self, refresh_token: &str) -> Result<TraktToken> {
        let resp = self
            .http
            .post(format!("{TRAKT_API_URL}/oauth/token"))
            .header("Content-Type", "application/json")
            .json(&json!({
                "refresh_token": refresh_token,
                "client_id": self.creds.client_id,
                "client_secret": self.creds.client_secret,
                "redirect_uri": self.creds.redirect_uri,
                "grant_type": "refresh_token",
            }))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(serde_json::from_str(&body)?)
    }

    /// Revokes an access token (`POST /oauth/revoke`).
    pub async fn revoke_token(&self, access_token: &str) -> Result<()> {
        let resp = self
            .http
            .post(format!("{TRAKT_API_URL}/oauth/revoke"))
            .header("Content-Type", "application/json")
            .json(&json!({
                "token": access_token,
                "client_id": self.creds.client_id,
                "client_secret": self.creds.client_secret,
            }))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    /// Username of the connected account (`GET /users/settings`).
    pub async fn get_username(&self, access_token: &str) -> Result<String> {
        let resp = self
            .api(Method::GET, "/users/settings", Some(access_token))
            .send()
            .await?;
        let value = self.send_json(resp).await?;
        Ok(value
            .pointer("/user/username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string())
    }

    pub async fn get_playback(&self, access_token: &str) -> Result<Vec<TraktPlaybackItem>> {
        let resp = self
            .api(
                Method::GET,
                "/sync/playback?extended=full",
                Some(access_token),
            )
            .send()
            .await?;
        let value = self.send_json(resp).await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn get_watched_movies(&self, access_token: &str) -> Result<Vec<TraktWatchedMovie>> {
        let resp = self
            .api(
                Method::GET,
                "/sync/watched/movies?extended=full",
                Some(access_token),
            )
            .send()
            .await?;
        let value = self.send_json(resp).await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn get_watched_shows(&self, access_token: &str) -> Result<Vec<TraktWatchedShow>> {
        let resp = self
            .api(
                Method::GET,
                "/sync/watched/shows?extended=progress",
                Some(access_token),
            )
            .send()
            .await?;
        let value = self.send_json(resp).await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn add_history(&self, access_token: &str, payload: &Value) -> Result<Value> {
        let resp = self
            .api(Method::POST, "/sync/history", Some(access_token))
            .json(payload)
            .send()
            .await?;
        self.send_json(resp).await
    }

    pub async fn remove_history(&self, access_token: &str, payload: &Value) -> Result<Value> {
        let resp = self
            .api(Method::POST, "/sync/history/remove", Some(access_token))
            .json(payload)
            .send()
            .await?;
        self.send_json(resp).await
    }

    pub async fn scrobble(
        &self,
        access_token: &str,
        action: &str,
        payload: &Value,
    ) -> Result<Value> {
        let resp = self
            .api(Method::POST, &format!("/scrobble/{action}"), Some(access_token))
            .json(payload)
            .send()
            .await?;
        self.send_json(resp).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_code_defaults_activate_url() {
        let parsed: TraktDeviceCode = serde_json::from_str(
            r#"{"device_code":"d","user_code":"ABC123","verification_url":"https://trakt.tv/activate","expires_in":600,"interval":5}"#,
        )
        .unwrap();
        assert_eq!(parsed.device_code, "d");
        assert_eq!(parsed.user_code, "ABC123");
        assert_eq!(parsed.verification_url, "https://trakt.tv/activate");
        assert_eq!(parsed.interval, 5);
    }

    #[test]
    fn watched_shows_progress_shape_parses() {
        let raw = r#"[{
            "plays": 3,
            "last_watched_at": "2026-02-01T20:00:00.000Z",
            "show": {"title":"Breaking Bad","year":2008,"ids":{"trakt":1388,"imdb":"tt0903747","tmdb":1396}},
            "seasons": [{"number":1,"episodes":[
                {"number":1,"plays":1,"last_watched_at":"2020-03-01T20:00:00.000Z"},
                {"number":2,"plays":2,"last_watched_at":"2026-02-01T20:00:00.000Z"}
            ]}]
        }]"#;
        let shows: Vec<TraktWatchedShow> = serde_json::from_str(raw).unwrap();
        assert_eq!(shows.len(), 1);
        assert_eq!(
            shows[0].show.as_ref().and_then(TraktMedia::content_id),
            Some("tt0903747".to_string())
        );
        assert_eq!(shows[0].seasons[0].number, Some(1));
        assert_eq!(shows[0].seasons[0].episodes[1].number, Some(2));
        assert_eq!(
            shows[0].seasons[0].episodes[1].last_watched_at.as_deref(),
            Some("2026-02-01T20:00:00.000Z")
        );
    }

    #[test]
    fn playback_shape_parses_runtime_and_ids() {
        let raw = r#"[{
            "progress": 18.0503,
            "paused_at": "2026-06-21T18:33:04.000Z",
            "id": 1782072247,
            "type": "episode",
            "episode": {"season": 2, "number": 3, "title": "Bit by a Dead Bee", "ids": {"trakt": 73482}},
            "show": {"title": "Breaking Bad", "year": 2008, "runtime": 47, "ids": {"imdb": "tt0903747"}}
        }]"#;
        let items: Vec<TraktPlaybackItem> = serde_json::from_str(raw).unwrap();
        assert_eq!(items[0].episode.as_ref().and_then(|e| e.season), Some(2));
        assert_eq!(items[0].episode.as_ref().and_then(|e| e.number), Some(3));
        assert_eq!(items[0].show.as_ref().and_then(|s| s.runtime), Some(47));
        assert_eq!(
            items[0].show.as_ref().and_then(TraktMedia::content_id),
            Some("tt0903747".to_string())
        );
    }

    #[test]
    fn scrobble_body_covers_movies_and_episodes() {
        let movie = scrobble_body(42.5, "tt0372784", None, None).unwrap();
        assert_eq!(movie["progress"], json!(42.5));
        assert_eq!(movie["movie"]["ids"]["imdb"], json!("tt0372784"));
        assert!(movie.get("episode").is_none());

        let episode = scrobble_body(150.0, "tt0903747", Some(1), Some(2)).unwrap();
        assert_eq!(episode["progress"], json!(100.0));
        assert_eq!(episode["episode"], json!({"season": 1, "number": 2}));
        assert_eq!(episode["show"]["ids"]["imdb"], json!("tt0903747"));

        let tmdb = scrobble_body(10.0, "tmdb:1396", None, None).unwrap();
        assert_eq!(tmdb["movie"]["ids"]["tmdb"], json!(1396));

        assert!(scrobble_body(10.0, "local-123", None, None).is_none());
    }

    #[test]
    fn history_body_shapes() {
        let movie = history_body("tt0372784", None, None, false).unwrap();
        assert_eq!(movie, json!({"movies":[{"ids":{"imdb":"tt0372784"}}]}));

        let episode = history_body("tt0903747", Some(1), Some(2), true).unwrap();
        assert_eq!(
            episode,
            json!({"shows":[{"ids":{"imdb":"tt0903747"},"seasons":[{"number":1,"episodes":[{"number":2}]}]}]})
        );

        let show = history_body("tt0903747", None, None, true).unwrap();
        assert_eq!(show, json!({"shows":[{"ids":{"imdb":"tt0903747"}}]}));

        assert!(history_body("unknown", None, None, false).is_none());
    }
}
