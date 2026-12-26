//! Trakt and Simkl tracking: device/PIN sign-in, playback scrobbling, watched
//! history push and pull, and resume-position pull into the local stores.
//!
//! Tokens and sync mirrors live in the `sync_state` kv namespace per profile,
//! next to the Floppy sync state. Everything the user toggles lives in
//! `DesktopSettings::{trakt, simkl}`.

use nuvio_core::integrations::simkl::{
    self, SimklAllItems, SimklClient, SimklLibraryEntry, SimklPinResponse, SimklPlaybackSession,
};
use nuvio_core::integrations::trakt::{
    self, TraktClient, TraktCredentials, TraktDevicePoll, TraktPlaybackItem, TraktWatchedMovie,
    TraktWatchedShow, TRAKT_ACTIVATE_URL, TRAKT_DEFAULT_REDIRECT_URI,
};
use nuvio_core::integrations::IntegrationError;
use nuvio_core::storage::KvStore;
use nuvio_core::supabase::WatchProgressSyncEntry;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

const SYNC_STATE_NAMESPACE: &str = "sync_state";
const PENDING_MAX: usize = 300;
const TOKEN_REFRESH_MARGIN_MS: i64 = 6 * 60 * 60 * 1000;
const SIMKL_PIN_URL: &str = "https://simkl.com/pin";
/// Playback rows at or above this percentage count as finished, matching the
/// Continue row's completion threshold.
const COMPLETE_PERCENT: f64 = crate::CONTINUE_COMPLETE_FRACTION * 100.0;
/// A stop scrobble at or above this percentage marks the item watched at the
/// provider (Trakt's own floor is 80 %).
const SCROBBLE_WATCHED_PERCENT: f64 = 80.0;

// ---------------------------------------------------------------------------
// Settings (saved inside DesktopSettings)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TraktSettings {
    pub enabled: bool,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    /// Send start/pause/stop while playing.
    pub scrobble: bool,
    /// Pull watched history and push local watched changes.
    pub sync_watched: bool,
    /// Pull resume positions into Fortsæt.
    pub sync_progress: bool,
}

impl Default for TraktSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: String::new(),
            client_secret: String::new(),
            redirect_uri: TRAKT_DEFAULT_REDIRECT_URI.to_string(),
            scrobble: true,
            sync_watched: true,
            sync_progress: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SimklSettings {
    pub enabled: bool,
    pub client_id: String,
    pub scrobble: bool,
    pub sync_watched: bool,
    pub sync_progress: bool,
}

impl Default for SimklSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: String::new(),
            scrobble: true,
            sync_watched: true,
            sync_progress: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackToggle {
    Scrobble,
    SyncWatched,
    SyncProgress,
}

pub(crate) fn set_toggle(
    kv: &KvStore,
    provider: &str,
    toggle: TrackToggle,
    value: bool,
) -> Result<(), String> {
    update_settings(kv, |settings| {
        let (scrobble, watched, progress) = if provider == "simkl" {
            (
                &mut settings.simkl.scrobble,
                &mut settings.simkl.sync_watched,
                &mut settings.simkl.sync_progress,
            )
        } else {
            (
                &mut settings.trakt.scrobble,
                &mut settings.trakt.sync_watched,
                &mut settings.trakt.sync_progress,
            )
        };
        match toggle {
            TrackToggle::Scrobble => *scrobble = value,
            TrackToggle::SyncWatched => *watched = value,
            TrackToggle::SyncProgress => *progress = value,
        }
    })
}

fn trakt_creds(settings: &TraktSettings) -> TraktCredentials {
    TraktCredentials::new(
        settings.client_id.clone(),
        settings.client_secret.clone(),
        settings.redirect_uri.clone(),
    )
}

// ---------------------------------------------------------------------------
// Auth state and sync mirror
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct TraktAuth {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix epoch milliseconds.
    pub expires_at_ms: i64,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct SimklAuth {
    pub access_token: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
struct ProgressMirror {
    position_ms: i64,
    duration_ms: i64,
    last_watched_ms: i64,
}

/// What the providers told us at the last sync, per provider. Used to remove
/// locally mirrored items when the account drops them, and to keep
/// provider-sourced state across a Nuvio cloud replace.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct TrackingState {
    last_sync_ms: i64,
    trakt_watched: HashMap<String, i64>,
    trakt_progress: HashMap<String, ProgressMirror>,
    simkl_watched: HashMap<String, i64>,
    simkl_progress: HashMap<String, ProgressMirror>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
struct PendingOp {
    provider: String,
    content_id: String,
    content_type: String,
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
    watched: bool,
    watched_at_ms: i64,
}

fn auth_key(provider: &str, pid: i32) -> String {
    format!("{provider}_auth_{pid}")
}

fn state_key(pid: i32) -> String {
    format!("tracking_state_{pid}")
}

fn pending_key(pid: i32) -> String {
    format!("tracking_pending_{pid}")
}

fn update_settings(
    kv: &KvStore,
    edit: impl FnOnce(&mut crate::DesktopSettings),
) -> Result<(), String> {
    let mut settings = crate::load_settings_inner(kv);
    edit(&mut settings);
    let key = crate::profile_settings_key(kv);
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    kv.namespace("desktop_settings")
        .put_string(&key, Some(&json))
        .map_err(|e| e.to_string())
}

pub(crate) fn load_trakt_auth(kv: &KvStore, pid: i32) -> TraktAuth {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&auth_key("trakt", pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_trakt_auth(kv: &KvStore, pid: i32, auth: &TraktAuth) -> Result<(), String> {
    let json = serde_json::to_string(auth).map_err(|e| e.to_string())?;
    kv.namespace(SYNC_STATE_NAMESPACE)
        .put_string(&auth_key("trakt", pid), Some(&json))
        .map_err(|e| e.to_string())
}

fn clear_trakt_auth(kv: &KvStore, pid: i32) {
    let _ = kv
        .namespace(SYNC_STATE_NAMESPACE)
        .remove(&auth_key("trakt", pid));
}

pub(crate) fn load_simkl_auth(kv: &KvStore, pid: i32) -> SimklAuth {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&auth_key("simkl", pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_simkl_auth(kv: &KvStore, pid: i32, auth: &SimklAuth) -> Result<(), String> {
    let json = serde_json::to_string(auth).map_err(|e| e.to_string())?;
    kv.namespace(SYNC_STATE_NAMESPACE)
        .put_string(&auth_key("simkl", pid), Some(&json))
        .map_err(|e| e.to_string())
}

fn clear_simkl_auth(kv: &KvStore, pid: i32) {
    let _ = kv
        .namespace(SYNC_STATE_NAMESPACE)
        .remove(&auth_key("simkl", pid));
}

fn load_state(kv: &KvStore, pid: i32) -> TrackingState {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&state_key(pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_state(kv: &KvStore, pid: i32, state: &TrackingState) -> Result<(), String> {
    let json = serde_json::to_string(state).map_err(|e| e.to_string())?;
    kv.namespace(SYNC_STATE_NAMESPACE)
        .put_string(&state_key(pid), Some(&json))
        .map_err(|e| e.to_string())
}

fn load_pending(kv: &KvStore, pid: i32) -> Vec<PendingOp> {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&pending_key(pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_pending(kv: &KvStore, pid: i32, ops: &[PendingOp]) {
    let ns = kv.namespace(SYNC_STATE_NAMESPACE);
    if ops.is_empty() {
        let _ = ns.remove(&pending_key(pid));
    } else if let Ok(json) = serde_json::to_string(ops) {
        let _ = ns.put_string(&pending_key(pid), Some(&json));
    }
}

// ---------------------------------------------------------------------------
// Connection state (read by the UI)
// ---------------------------------------------------------------------------

pub(crate) fn trakt_connected(kv: &KvStore, pid: i32) -> bool {
    let settings = crate::load_settings_inner(kv);
    settings.trakt.enabled && !load_trakt_auth(kv, pid).access_token.is_empty()
}

pub(crate) fn simkl_connected(kv: &KvStore, pid: i32) -> bool {
    let settings = crate::load_settings_inner(kv);
    settings.simkl.enabled && !load_simkl_auth(kv, pid).access_token.is_empty()
}

pub(crate) fn trakt_username(kv: &KvStore, pid: i32) -> String {
    load_trakt_auth(kv, pid).username
}

pub(crate) fn simkl_username(kv: &KvStore, pid: i32) -> String {
    load_simkl_auth(kv, pid).username
}

fn provider_active(settings: &crate::DesktopSettings, auth_trakt: &TraktAuth, auth_simkl: &SimklAuth) -> (bool, bool) {
    (
        settings.trakt.enabled && !auth_trakt.access_token.is_empty(),
        settings.simkl.enabled && !auth_simkl.access_token.is_empty(),
    )
}

/// True when at least one provider is connected for the active profile.
pub(crate) fn enabled(kv: &KvStore) -> bool {
    let pid = crate::active_profile_idx(kv);
    trakt_connected(kv, pid) || simkl_connected(kv, pid)
}

/// True when playback should send start/pause/stop to at least one provider.
pub(crate) fn has_scrobble(kv: &KvStore) -> bool {
    let pid = crate::active_profile_idx(kv);
    let settings = crate::load_settings_inner(kv);
    (settings.trakt.enabled
        && settings.trakt.scrobble
        && !load_trakt_auth(kv, pid).access_token.is_empty())
        || (settings.simkl.enabled
            && settings.simkl.scrobble
            && !load_simkl_auth(kv, pid).access_token.is_empty())
}

// ---------------------------------------------------------------------------
// Sign-in: Trakt device code flow
// ---------------------------------------------------------------------------

pub(crate) struct TraktDeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

fn short_error(err: impl std::fmt::Display) -> String {
    let text = err.to_string();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "unknown error".to_string();
    }
    trimmed.chars().take(240).collect()
}

fn api_status(err: &IntegrationError) -> Option<u16> {
    match err {
        IntegrationError::Api { status, .. } => Some(*status),
        _ => None,
    }
}

/// Validates the Trakt app credentials, stores them and starts the device
/// authorization (`POST /oauth/device/code`).
pub(crate) async fn trakt_begin_device_auth(
    kv: KvStore,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
) -> Result<TraktDeviceStart, String> {
    let client_id = client_id.trim();
    let mut client_secret = client_secret.trim().to_string();
    if client_id.is_empty() {
        return Err("trakt_missing_credentials".into());
    }
    if client_secret.is_empty() {
        // The stored secret is never sent back to the UI; reuse it when the
        // Client ID is unchanged.
        let stored = crate::load_settings_inner(&kv).trakt;
        if stored.client_id.trim() == client_id && !stored.client_secret.trim().is_empty() {
            client_secret = stored.client_secret.trim().to_string();
        }
    }
    if client_secret.is_empty() {
        return Err("trakt_missing_credentials".into());
    }
    let redirect = redirect_uri.trim();
    let redirect = if redirect.is_empty() {
        TRAKT_DEFAULT_REDIRECT_URI
    } else {
        redirect
    };
    update_settings(&kv, |settings| {
        settings.trakt.client_id = client_id.to_string();
        settings.trakt.client_secret = client_secret.clone();
        settings.trakt.redirect_uri = redirect.to_string();
    })?;
    let creds = TraktCredentials::new(client_id, client_secret.as_str(), redirect);
    let client = TraktClient::new(creds).map_err(short_error)?;
    let code = client
        .request_device_code()
        .await
        .map_err(|e| format!("trakt_request_failed: {}", short_error(e)))?;
    if code.device_code.trim().is_empty() || code.user_code.trim().is_empty() {
        return Err("trakt_request_failed: empty device code".into());
    }
    let url = if code.verification_url.trim().is_empty() {
        TRAKT_ACTIVATE_URL.to_string()
    } else {
        code.verification_url.trim().to_string()
    };
    Ok(TraktDeviceStart {
        device_code: code.device_code,
        user_code: code.user_code,
        verification_url: url,
        interval_secs: code.interval.max(1),
        expires_in_secs: code.expires_in.max(60),
    })
}

/// Polls until the user approved the code in the browser, the code expires,
/// or `cancel` no longer matches `generation`. Saves the token and returns
/// the Trakt username (may be empty).
pub(crate) async fn trakt_wait_device_auth(
    kv: KvStore,
    device_code: String,
    interval_secs: u64,
    expires_in_secs: u64,
    cancel: std::sync::Arc<AtomicU64>,
    generation: u64,
) -> Result<String, String> {
    let is_cancelled = || cancel.load(Ordering::Relaxed) != generation;
    let settings = crate::load_settings_inner(&kv);
    let client = TraktClient::new(trakt_creds(&settings.trakt)).map_err(short_error)?;
    let deadline = crate::now_unix_ms() + (expires_in_secs as i64) * 1000;
    let mut interval = interval_secs.clamp(1, 30);
    let mut transient_failures = 0u32;
    loop {
        if is_cancelled() {
            return Err("cancelled".into());
        }
        if crate::now_unix_ms() >= deadline {
            return Err("trakt_expired".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        if is_cancelled() {
            return Err("cancelled".into());
        }
        match client.poll_device_token(&device_code).await {
            Ok(TraktDevicePoll::Token(token)) => {
                if token.access_token.trim().is_empty() {
                    return Err("trakt_request_failed: empty token".into());
                }
                let pid = crate::active_profile_idx(&kv);
                let username = client.get_username(&token.access_token).await.unwrap_or_default();
                let expires_at_ms = token_expiry_ms(&token);
                let auth = TraktAuth {
                    access_token: token.access_token,
                    refresh_token: token.refresh_token,
                    expires_at_ms,
                    username,
                };
                save_trakt_auth(&kv, pid, &auth)?;
                update_settings(&kv, |settings| settings.trakt.enabled = true)?;
                return Ok(auth.username);
            }
            Ok(TraktDevicePoll::Pending) => {
                transient_failures = 0;
            }
            Ok(TraktDevicePoll::SlowDown) => {
                interval = (interval + 5).min(30);
            }
            Ok(TraktDevicePoll::Expired) => return Err("trakt_expired".into()),
            Ok(TraktDevicePoll::Denied) => return Err("trakt_denied".into()),
            Err(err) => {
                transient_failures += 1;
                if transient_failures >= 5 {
                    return Err(format!("trakt_request_failed: {}", short_error(err)));
                }
            }
        }
    }
}

fn token_expiry_ms(token: &trakt::TraktToken) -> i64 {
    if token.created_at > 0 && token.expires_in > 0 {
        ((token.created_at as i64) + (token.expires_in as i64)) * 1000
    } else if token.expires_in > 0 {
        crate::now_unix_ms() + (token.expires_in as i64) * 1000
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Sign-in: Simkl PIN flow
// ---------------------------------------------------------------------------

pub(crate) struct SimklPinStart {
    pub user_code: String,
    pub verification_url: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

fn simkl_pin_from_response(pin: SimklPinResponse) -> Result<SimklPinStart, String> {
    let user_code = pin.user_code.unwrap_or_default().trim().to_string();
    if user_code.is_empty() {
        return Err("simkl_request_failed: empty PIN code".into());
    }
    let url = pin
        .verification_url
        .or(pin.verification_uri)
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| SIMKL_PIN_URL.to_string());
    Ok(SimklPinStart {
        user_code,
        verification_url: url,
        interval_secs: pin.interval.unwrap_or(5).max(1),
        expires_in_secs: pin.expires_in.unwrap_or(900).max(60),
    })
}

/// Stores the Simkl Client ID and requests a PIN (`GET /oauth/pin`).
pub(crate) async fn simkl_begin_pin(
    kv: KvStore,
    client_id: &str,
) -> Result<SimklPinStart, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("simkl_missing_credentials".into());
    }
    update_settings(&kv, |settings| {
        settings.simkl.client_id = client_id.to_string();
    })?;
    let client = SimklClient::new(client_id).map_err(short_error)?;
    let pin = client
        .request_pin()
        .await
        .map_err(|e| format!("simkl_request_failed: {}", short_error(e)))?;
    simkl_pin_from_response(pin)
}

/// Polls `GET /oauth/pin/{user_code}` until the user approves the PIN,
/// it expires, or the wait is cancelled.
pub(crate) async fn simkl_wait_pin(
    kv: KvStore,
    user_code: String,
    interval_secs: u64,
    expires_in_secs: u64,
    cancel: std::sync::Arc<AtomicU64>,
    generation: u64,
) -> Result<String, String> {
    let is_cancelled = || cancel.load(Ordering::Relaxed) != generation;
    let settings = crate::load_settings_inner(&kv);
    let client = SimklClient::new(settings.simkl.client_id.clone()).map_err(short_error)?;
    let deadline = crate::now_unix_ms() + (expires_in_secs as i64) * 1000;
    let interval = interval_secs.clamp(1, 30);
    let mut transient_failures = 0u32;
    loop {
        if is_cancelled() {
            return Err("cancelled".into());
        }
        if crate::now_unix_ms() >= deadline {
            return Err("simkl_expired".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        if is_cancelled() {
            return Err("cancelled".into());
        }
        match client.poll_pin(&user_code).await {
            Ok(status) => {
                let token = status.access_token.unwrap_or_default();
                if status.result.eq_ignore_ascii_case("OK") && !token.trim().is_empty() {
                    let pid = crate::active_profile_idx(&kv);
                    let username = client.get_username(&token).await.unwrap_or_default();
                    let auth = SimklAuth {
                        access_token: token,
                        username,
                    };
                    save_simkl_auth(&kv, pid, &auth)?;
                    update_settings(&kv, |settings| settings.simkl.enabled = true)?;
                    return Ok(auth.username);
                }
                if status
                    .device_code
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|d| !d.is_empty())
                {
                    return Err("simkl_expired".into());
                }
                transient_failures = 0;
            }
            Err(err) => {
                transient_failures += 1;
                if transient_failures >= 5 {
                    return Err(format!("simkl_request_failed: {}", short_error(err)));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Disconnect
// ---------------------------------------------------------------------------

fn drop_provider_ops(kv: &KvStore, pid: i32, provider: &str) {
    let ops = load_pending(kv, pid);
    let kept: Vec<PendingOp> = ops.into_iter().filter(|op| op.provider != provider).collect();
    save_pending(kv, pid, &kept);
}

/// Clears the Trakt token, pending pushes and sync mirror. Returns the
/// credentials + token so the caller can revoke the token at Trakt.
pub(crate) fn disconnect_trakt(
    kv: &KvStore,
) -> Result<Option<(TraktCredentials, String)>, String> {
    let pid = crate::active_profile_idx(kv);
    let auth = load_trakt_auth(kv, pid);
    let settings = crate::load_settings_inner(kv);
    clear_trakt_auth(kv, pid);
    let mut state = load_state(kv, pid);
    state.trakt_watched.clear();
    state.trakt_progress.clear();
    save_state(kv, pid, &state)?;
    drop_provider_ops(kv, pid, "trakt");
    update_settings(kv, |settings| settings.trakt.enabled = false)?;
    if auth.access_token.is_empty() {
        return Ok(None);
    }
    Ok(Some((trakt_creds(&settings.trakt), auth.access_token)))
}

pub(crate) async fn revoke_trakt(creds: TraktCredentials, access_token: String) {
    if let Ok(client) = TraktClient::new(creds) {
        let _ = client.revoke_token(&access_token).await;
    }
}

pub(crate) fn disconnect_simkl(kv: &KvStore) -> Result<(), String> {
    let pid = crate::active_profile_idx(kv);
    clear_simkl_auth(kv, pid);
    let mut state = load_state(kv, pid);
    state.simkl_watched.clear();
    state.simkl_progress.clear();
    save_state(kv, pid, &state)?;
    drop_provider_ops(kv, pid, "simkl");
    update_settings(kv, |settings| settings.simkl.enabled = false)
}

// ---------------------------------------------------------------------------
// Time helpers (UTC, no extra crates)
// ---------------------------------------------------------------------------

/// Parses `YYYY-MM-DDTHH:MM:SS[.frac][Z|±HH:MM]` into Unix milliseconds.
/// Returns 0 when the timestamp cannot be parsed.
pub(crate) fn parse_iso_ms(input: &str) -> i64 {
    let text = input.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 19 {
        return 0;
    }
    let num = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<i64>().ok()
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        num(0..4),
        num(5..7),
        num(8..10),
        num(11..13),
        num(14..16),
        num(17..19),
    ) else {
        return 0;
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return 0;
    }
    let mut rest = &text[19..];
    let mut millis = 0i64;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let frac = &after_dot[..digits];
        if !frac.is_empty() {
            let mut padded = frac.chars().take(3).collect::<String>();
            while padded.len() < 3 {
                padded.push('0');
            }
            millis = padded.parse::<i64>().unwrap_or(0);
        }
        rest = &after_dot[digits..];
    }
    let mut offset_secs = 0i64;
    if rest.starts_with('Z') || rest.starts_with('z') || rest.is_empty() {
        offset_secs = 0;
    } else if rest.starts_with('+') || rest.starts_with('-') {
        let sign = if rest.starts_with('-') { -1 } else { 1 };
        let tz = &rest[1..];
        if tz.len() >= 5 {
            let (Some(oh), Some(om)) = (tz[0..2].parse::<i64>().ok(), tz[3..5].parse::<i64>().ok()) else {
                return 0;
            };
            offset_secs = sign * (oh * 3600 + om * 60);
        }
    }
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs;
    secs * 1000 + millis
}

/// Formats Unix milliseconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn format_iso_utc(ms: i64) -> String {
    let total_secs = ms.div_euclid(1000);
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------------------
// Provider error helpers
// ---------------------------------------------------------------------------

/// Error message for a failed provider API call. 401/403 clears the stored
/// token and returns the `<provider>_auth_expired` code so the UI asks the
/// user to connect again.
fn provider_error(kv: &KvStore, pid: i32, provider: &str, err: &IntegrationError) -> String {
    match api_status(err) {
        Some(401) | Some(403) => {
            if provider == "trakt" {
                clear_trakt_auth(kv, pid);
            } else {
                clear_simkl_auth(kv, pid);
            }
            format!("{provider}_auth_expired")
        }
        _ => format!("{provider}: {}", short_error(err)),
    }
}

// ---------------------------------------------------------------------------
// Token refresh (Trakt)
// ---------------------------------------------------------------------------

/// Returns a usable Trakt access token, refreshing it when it expires within
/// the next six hours. Clears the stored auth and returns
/// `trakt_auth_expired` when Trakt rejects the refresh token.
async fn trakt_token(
    kv: &KvStore,
    pid: i32,
    settings: &TraktSettings,
    auth: &mut TraktAuth,
) -> Result<String, String> {
    if auth.access_token.is_empty() {
        return Err("trakt_auth_expired".into());
    }
    let now = crate::now_unix_ms();
    let needs_refresh = auth.expires_at_ms > 0 && auth.expires_at_ms - now <= TOKEN_REFRESH_MARGIN_MS;
    if !needs_refresh {
        return Ok(auth.access_token.clone());
    }
    let _guard = TRAKT_REFRESH_LOCK.lock().await;
    // Another task may have refreshed (or cleared) the auth while we waited
    // for the lock: adopt what is stored now before touching the network.
    let stored = load_trakt_auth(kv, pid);
    if stored.access_token.is_empty() {
        auth.access_token.clear();
        auth.refresh_token.clear();
        return Err("trakt_auth_expired".into());
    }
    *auth = stored;
    let now = crate::now_unix_ms();
    if auth.expires_at_ms <= 0 || auth.expires_at_ms - now > TOKEN_REFRESH_MARGIN_MS {
        return Ok(auth.access_token.clone());
    }
    if auth.refresh_token.is_empty() {
        if auth.expires_at_ms > now {
            return Ok(auth.access_token.clone());
        }
        clear_trakt_auth(kv, pid);
        auth.access_token.clear();
        return Err("trakt_auth_expired".into());
    }
    let client = TraktClient::new(trakt_creds(settings)).map_err(short_error)?;
    match client.refresh_token(&auth.refresh_token).await {
        Ok(token) if !token.access_token.trim().is_empty() => {
            let expiry = token_expiry_ms(&token);
            auth.access_token = token.access_token;
            if !token.refresh_token.trim().is_empty() {
                auth.refresh_token = token.refresh_token;
            }
            if expiry > 0 {
                auth.expires_at_ms = expiry;
            }
            save_trakt_auth(kv, pid, auth)?;
            Ok(auth.access_token.clone())
        }
        Ok(_) => Err("trakt_refresh_failed".into()),
        Err(IntegrationError::Api { status: 400 | 401 | 403, .. }) => {
            clear_trakt_auth(kv, pid);
            auth.access_token.clear();
            auth.refresh_token.clear();
            Err("trakt_auth_expired".into())
        }
        Err(err) => Err(format!("trakt: {}", short_error(err))),
    }
}

// ---------------------------------------------------------------------------
// Scrobbling
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrobbleAction {
    Start,
    Pause,
    Stop,
}

impl ScrobbleAction {
    fn as_str(self) -> &'static str {
        match self {
            ScrobbleAction::Start => "start",
            ScrobbleAction::Pause => "pause",
            ScrobbleAction::Stop => "stop",
        }
    }
}

static TRACKING_FLUSH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Serializes Trakt token refreshes: the refresh token is single-use, so a
/// scrobble and a sync must not both redeem it.
static TRAKT_REFRESH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Sends a start/pause/stop scrobble to every connected provider that has
/// scrobbling enabled. A failed stop at or above 80 % falls back to a queued
/// watched-history push so the watch is not lost.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn scrobble(
    kv: KvStore,
    action: ScrobbleAction,
    content_id: String,
    content_type: String,
    title: String,
    season: Option<i32>,
    episode: Option<i32>,
    position_secs: f64,
    duration_secs: f64,
    completed: bool,
) {
    let pid = crate::active_profile_idx(&kv);
    let settings = crate::load_settings_inner(&kv);
    let mut auth_trakt = load_trakt_auth(&kv, pid);
    let auth_simkl = load_simkl_auth(&kv, pid);
    let (trakt_on, simkl_on) = provider_active(&settings, &auth_trakt, &auth_simkl);
    let percent = if duration_secs > 0.0 && position_secs.is_finite() && duration_secs.is_finite() {
        ((position_secs / duration_secs) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let mut failed = false;

    if trakt_on
        && settings.trakt.scrobble
        && let Some(body) = trakt::scrobble_body(percent, &content_id, season, episode)
    {
            let sent = match trakt_token(&kv, pid, &settings.trakt, &mut auth_trakt).await {
                Ok(token) => match TraktClient::new(trakt_creds(&settings.trakt)) {
                    Ok(client) => match client.scrobble(&token, action.as_str(), &body).await {
                        Ok(_) => true,
                        Err(err) => {
                            tracing::warn!("Trakt scrobble {} failed: {}", action.as_str(), short_error(&err));
                            false
                        }
                    },
                    Err(_) => false,
                },
                Err(err) => {
                    tracing::warn!("Trakt scrobble token: {err}");
                    false
                }
            };
            if !sent {
                failed = true;
            }
    }

    if simkl_on
        && settings.simkl.scrobble
        && let Some(body) = simkl::simkl_scrobble_body(percent, &content_id, season, episode)
    {
            let sent = match SimklClient::new(settings.simkl.client_id.clone()) {
                Ok(client) => match client
                    .request(
                        reqwest::Method::POST,
                        &format!("/scrobble/{}", action.as_str()),
                        Some(&auth_simkl.access_token),
                        &[],
                        Some(&body),
                    )
                    .await
                {
                    Ok(_) => true,
                    Err(err) => {
                        tracing::warn!("Simkl scrobble {} failed: {}", action.as_str(), short_error(&err));
                        false
                    }
                },
                Err(_) => false,
            };
            if !sent {
                failed = true;
            }
    }

    if failed
        && action == ScrobbleAction::Stop
        && (completed || percent >= SCROBBLE_WATCHED_PERCENT)
        && enqueue_watch_change(
            &kv,
            &content_id,
            &content_type,
            &title,
            season,
            episode,
            true,
            crate::now_unix_ms(),
        )
    {
        flush_pending(kv).await;
    }
}

// ---------------------------------------------------------------------------
// Watched history push (pending queue)
// ---------------------------------------------------------------------------

fn is_series_type(content_type: &str) -> bool {
    matches!(content_type.trim().to_ascii_lowercase().as_str(), "series" | "show" | "tv" | "anime")
}

/// Queues a watched/unwatched change for every connected provider that syncs
/// watched history. Ops for the same item replace each other (last write
/// wins). Returns true when at least one op was queued.
#[allow(clippy::too_many_arguments)]
pub(crate) fn enqueue_watch_change(
    kv: &KvStore,
    content_id: &str,
    content_type: &str,
    title: &str,
    season: Option<i32>,
    episode: Option<i32>,
    watched: bool,
    watched_at_ms: i64,
) -> bool {
    let pid = crate::active_profile_idx(kv);
    let settings = crate::load_settings_inner(kv);
    let auth_trakt = load_trakt_auth(kv, pid);
    let auth_simkl = load_simkl_auth(kv, pid);
    let (trakt_on, simkl_on) = provider_active(&settings, &auth_trakt, &auth_simkl);
    let is_series = is_series_type(content_type) || (season.is_some() && episode.is_some());
    let mut providers: Vec<&'static str> = Vec::new();
    if trakt_on
        && settings.trakt.sync_watched
        && trakt::history_body(content_id, season, episode, is_series).is_some()
    {
        providers.push("trakt");
    }
    if simkl_on
        && settings.simkl.sync_watched
        && simkl::simkl_history_body(content_id, season, episode, is_series, None).is_some()
    {
        providers.push("simkl");
    }
    if providers.is_empty() {
        return false;
    }
    let mut ops = load_pending(kv, pid);
    let key = crate::watched_key(content_id, season, episode);
    for provider in providers {
        ops.retain(|op| {
            !(op.provider == provider
                && crate::watched_key(&op.content_id, op.season, op.episode) == key)
        });
        ops.push(PendingOp {
            provider: provider.to_string(),
            content_id: content_id.to_string(),
            content_type: content_type.to_string(),
            title: title.to_string(),
            season,
            episode,
            watched,
            watched_at_ms,
        });
    }
    if ops.len() > PENDING_MAX {
        let drop_count = ops.len() - PENDING_MAX;
        ops.drain(0..drop_count);
    }
    save_pending(kv, pid, &ops);
    true
}

enum FlushResult {
    Done,
    Drop,
    Auth(&'static str),
    Transient,
}

fn classify_write_error(provider: &str, err: &IntegrationError) -> FlushResult {
    match err {
        IntegrationError::Api { status, body } => match *status {
            401 | 403 => {
                if provider == "trakt" {
                    FlushResult::Auth("trakt_auth_expired")
                } else {
                    FlushResult::Auth("simkl_auth_expired")
                }
            }
            400 if provider == "simkl" && body.to_ascii_lowercase().contains("rate_limit") => {
                FlushResult::Transient
            }
            400 | 404 | 409 | 410 | 422 => FlushResult::Drop,
            _ => FlushResult::Transient,
        },
        _ => FlushResult::Transient,
    }
}

/// Removes the op that was actually sent. An op the user queued or replaced
/// for the same item while the request was in flight stays queued.
fn remove_pending_op(kv: &KvStore, pid: i32, sent: &PendingOp) {
    let mut ops = load_pending(kv, pid);
    if let Some(pos) = ops.iter().position(|op| op == sent) {
        ops.remove(pos);
        save_pending(kv, pid, &ops);
    }
}

async fn flush_one_trakt(
    kv: &KvStore,
    pid: i32,
    settings: &TraktSettings,
    auth: &mut TraktAuth,
    op: &PendingOp,
) -> FlushResult {
    let is_series = is_series_type(&op.content_type) || (op.season.is_some() && op.episode.is_some());
    let Some(body) = trakt::history_body(&op.content_id, op.season, op.episode, is_series) else {
        return FlushResult::Drop;
    };
    let token = match trakt_token(kv, pid, settings, auth).await {
        Ok(token) => token,
        Err(code) if code == "trakt_auth_expired" => return FlushResult::Auth("trakt_auth_expired"),
        Err(_) => return FlushResult::Transient,
    };
    let Ok(client) = TraktClient::new(trakt_creds(settings)) else {
        return FlushResult::Transient;
    };
    let res = if op.watched {
        client.add_history(&token, &body).await
    } else {
        client.remove_history(&token, &body).await
    };
    match res {
        Ok(_) => FlushResult::Done,
        Err(err) => {
            if api_status(&err).is_some_and(|s| s == 401 || s == 403) {
                clear_trakt_auth(kv, pid);
                auth.access_token.clear();
                auth.refresh_token.clear();
                return FlushResult::Auth("trakt_auth_expired");
            }
            classify_write_error("trakt", &err)
        }
    }
}

async fn flush_one_simkl(
    kv: &KvStore,
    pid: i32,
    settings: &SimklSettings,
    auth: &SimklAuth,
    op: &PendingOp,
) -> FlushResult {
    let is_series = is_series_type(&op.content_type) || (op.season.is_some() && op.episode.is_some());
    let watched_at = if op.watched {
        Some(format_iso_utc(op.watched_at_ms))
    } else {
        None
    };
    let Some(body) = simkl::simkl_history_body(
        &op.content_id,
        op.season,
        op.episode,
        is_series,
        watched_at.as_deref(),
    ) else {
        return FlushResult::Drop;
    };
    let Ok(client) = SimklClient::new(settings.client_id.clone()) else {
        return FlushResult::Transient;
    };
    let res = if op.watched {
        client.add_history(&auth.access_token, &body).await
    } else {
        client.remove_history(&auth.access_token, &body).await
    };
    match res {
        Ok(_) => FlushResult::Done,
        Err(err) => {
            if api_status(&err).is_some_and(|s| s == 401 || s == 403) {
                clear_simkl_auth(kv, pid);
                return FlushResult::Auth("simkl_auth_expired");
            }
            classify_write_error("simkl", &err)
        }
    }
}

/// Sends queued watched changes in order. Network/5xx errors leave the op for
/// the next attempt; permanent 400/404 rejections and ops for disconnected
/// providers are dropped. Returns auth-expired codes when a provider rejected
/// the token.
pub(crate) async fn flush_pending(kv: KvStore) -> Vec<String> {
    let _guard = TRACKING_FLUSH_LOCK.lock().await;
    let mut auth_codes: Vec<String> = Vec::new();
    let pid = crate::active_profile_idx(&kv);
    let settings = crate::load_settings_inner(&kv);
    let mut trakt_auth = load_trakt_auth(&kv, pid);
    let mut simkl_auth = load_simkl_auth(&kv, pid);
    let mut blocked_trakt = false;
    let mut blocked_simkl = false;
    loop {
        let ops = load_pending(&kv, pid);
        let Some(index) = ops.iter().position(|op| match op.provider.as_str() {
            "trakt" => !blocked_trakt,
            "simkl" => !blocked_simkl,
            _ => true,
        }) else {
            break;
        };
        let op = ops[index].clone();
        let result = match op.provider.as_str() {
            "trakt" => {
                if !settings.trakt.enabled
                    || !settings.trakt.sync_watched
                    || trakt_auth.access_token.is_empty()
                {
                    FlushResult::Drop
                } else {
                    flush_one_trakt(&kv, pid, &settings.trakt, &mut trakt_auth, &op).await
                }
            }
            "simkl" => {
                if !settings.simkl.enabled
                    || !settings.simkl.sync_watched
                    || simkl_auth.access_token.is_empty()
                {
                    FlushResult::Drop
                } else {
                    flush_one_simkl(&kv, pid, &settings.simkl, &simkl_auth, &op).await
                }
            }
            _ => FlushResult::Drop,
        };
        match result {
            FlushResult::Done | FlushResult::Drop => remove_pending_op(&kv, pid, &op),
            FlushResult::Auth(code) => {
                drop_provider_ops(&kv, pid, &op.provider);
                auth_codes.push(code.to_string());
                if op.provider == "trakt" {
                    blocked_trakt = true;
                    trakt_auth = TraktAuth::default();
                } else {
                    blocked_simkl = true;
                    simkl_auth = SimklAuth::default();
                }
            }
            FlushResult::Transient => break,
        }
    }
    auth_codes
}

// ---------------------------------------------------------------------------
// Pull: row extraction and merge
// ---------------------------------------------------------------------------

struct LocalData {
    watched: HashSet<String>,
    watched_times: HashMap<String, i64>,
    progress: HashMap<String, WatchProgressSyncEntry>,
}

impl LocalData {
    fn load(kv: &KvStore) -> Self {
        Self {
            watched: crate::load_watched_keys_inner(kv).into_iter().collect(),
            watched_times: crate::load_watched_times_inner(kv).unwrap_or_default(),
            progress: crate::load_local_progress_inner(kv),
        }
    }
}

#[derive(Debug, Clone)]
struct RemoteWatch {
    key: String,
    time_ms: i64,
}

#[derive(Debug, Clone)]
struct RemoteProgress {
    content_id: String,
    content_type: &'static str,
    season: Option<i32>,
    episode: Option<i32>,
    percent: f64,
    runtime_ms: i64,
    remote_time_ms: i64,
}

fn progress_key_for_local(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}_s{s}e{e}"),
        _ => content_id.to_string(),
    }
}

fn video_id_for_local(content_id: &str, season: Option<i32>, episode: Option<i32>) -> String {
    match (season, episode) {
        (Some(s), Some(e)) => format!("{content_id}:{s}:{e}"),
        _ => content_id.to_string(),
    }
}

fn runtime_ms(minutes: Option<i64>) -> i64 {
    minutes
        .filter(|m| *m > 0 && *m < 24 * 60)
        .map(|m| m * 60_000)
        .unwrap_or(0)
}

fn progress_matches(mirror: &ProgressMirror, entry: &WatchProgressSyncEntry) -> bool {
    mirror.position_ms == entry.position
        && mirror.duration_ms == entry.duration
        && mirror.last_watched_ms == entry.last_watched
}

/// Watched rows from Trakt's `/sync/watched/movies` + `/sync/watched/shows`.
fn trakt_watch_rows(movies: &[TraktWatchedMovie], shows: &[TraktWatchedShow]) -> Vec<RemoteWatch> {
    let mut rows = Vec::new();
    for item in movies {
        let Some(movie) = &item.movie else { continue };
        let Some(cid) = movie.content_id() else { continue };
        let time = item
            .last_watched_at
            .as_deref()
            .map(parse_iso_ms)
            .unwrap_or(0);
        rows.push(RemoteWatch {
            key: crate::watched_key(&cid, None, None),
            time_ms: time,
        });
    }
    for item in shows {
        let Some(show) = &item.show else { continue };
        let Some(cid) = show.content_id() else { continue };
        let show_time = item
            .last_watched_at
            .as_deref()
            .map(parse_iso_ms)
            .unwrap_or(0);
        for season in &item.seasons {
            let Some(sn) = season.number else { continue };
            for ep in &season.episodes {
                let Some(en) = ep.number else { continue };
                let time = ep
                    .last_watched_at
                    .as_deref()
                    .map(parse_iso_ms)
                    .filter(|t| *t > 0)
                    .unwrap_or(show_time);
                rows.push(RemoteWatch {
                    key: crate::watched_key(&cid, Some(sn), Some(en)),
                    time_ms: time,
                });
            }
        }
    }
    rows
}

fn trakt_progress_rows(items: &[TraktPlaybackItem]) -> Vec<RemoteProgress> {
    let mut rows = Vec::new();
    for item in items {
        let time = item
            .paused_at
            .as_deref()
            .map(parse_iso_ms)
            .unwrap_or(0);
        if let Some(movie) = &item.movie {
            let Some(cid) = movie.content_id() else { continue };
            rows.push(RemoteProgress {
                content_id: cid,
                content_type: "movie",
                season: None,
                episode: None,
                percent: item.progress,
                runtime_ms: runtime_ms(movie.runtime),
                remote_time_ms: time,
            });
        } else if let (Some(show), Some(episode)) = (&item.show, &item.episode) {
            let Some(cid) = show.content_id() else { continue };
            let (Some(season), Some(number)) = (episode.season, episode.number) else {
                continue;
            };
            rows.push(RemoteProgress {
                content_id: cid,
                content_type: "series",
                season: Some(season),
                episode: Some(number),
                percent: item.progress,
                runtime_ms: runtime_ms(show.runtime),
                remote_time_ms: time,
            });
        }
    }
    rows
}

/// Watched rows from Simkl's `/sync/all-items` response.
fn simkl_watch_rows(items: &SimklAllItems) -> Vec<RemoteWatch> {
    let mut rows = Vec::new();
    for entry in &items.movies {
        let Some(cid) = entry.content_id() else { continue };
        let watched = entry
            .status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("completed"))
            || entry
                .last_watched_at
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
        if !watched {
            continue;
        }
        let time = entry
            .last_watched_at
            .as_deref()
            .map(parse_iso_ms)
            .unwrap_or(0);
        rows.push(RemoteWatch {
            key: crate::watched_key(&cid, None, None),
            time_ms: time,
        });
    }
    let episodes_from_entries = |entries: &[SimklLibraryEntry], rows: &mut Vec<RemoteWatch>| {
        for entry in entries {
            let Some(cid) = entry.content_id() else { continue };
            let mut any_episode = false;
            for season in &entry.seasons {
                let Some(sn) = season.number else { continue };
                for ep in &season.episodes {
                    let Some(en) = ep.number else { continue };
                    let watched_at = ep
                        .watched_at
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let Some(at) = watched_at else { continue };
                    any_episode = true;
                    rows.push(RemoteWatch {
                        key: crate::watched_key(&cid, Some(sn), Some(en)),
                        time_ms: parse_iso_ms(at),
                    });
                }
            }
            // An anime movie carries no seasons; count it as a watched movie
            // when Simkl reports the entry as completed.
            if !any_episode
                && entry.seasons.is_empty()
                && entry.show.is_none()
                && entry
                    .status
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("completed"))
            {
                let time = entry
                    .last_watched_at
                    .as_deref()
                    .map(parse_iso_ms)
                    .unwrap_or(0);
                rows.push(RemoteWatch {
                    key: crate::watched_key(&cid, None, None),
                    time_ms: time,
                });
            }
        }
    };
    episodes_from_entries(&items.shows, &mut rows);
    episodes_from_entries(&items.anime, &mut rows);
    rows
}

fn simkl_progress_rows(items: &[SimklPlaybackSession]) -> Vec<RemoteProgress> {
    let mut rows = Vec::new();
    for item in items {
        let Some(media) = item.media() else { continue };
        let Some(cid) = simkl::content_id_from_simkl_ids(&media.ids) else {
            continue;
        };
        let time = item
            .paused_at
            .as_deref()
            .or(item.watched_at.as_deref())
            .map(parse_iso_ms)
            .unwrap_or(0);
        if item.is_movie() {
            rows.push(RemoteProgress {
                content_id: cid,
                content_type: "movie",
                season: None,
                episode: None,
                percent: item.progress,
                runtime_ms: runtime_ms(media.runtime),
                remote_time_ms: time,
            });
        } else if let Some(episode) = &item.episode {
            let (Some(season), Some(number)) = (episode.season, episode.number) else {
                continue;
            };
            rows.push(RemoteProgress {
                content_id: cid,
                content_type: "series",
                season: Some(season),
                episode: Some(number),
                percent: item.progress,
                runtime_ms: runtime_ms(media.runtime),
                remote_time_ms: time,
            });
        }
    }
    rows
}

/// Merges watched rows into the local store and reconciles the provider
/// mirror. Items the account no longer lists are removed locally only when
/// the local key still matches the old mirror, no pending unwatch suppresses
/// it, and no other provider claims the key.
#[allow(clippy::too_many_arguments)]
fn apply_watched_rows(
    local: &mut LocalData,
    old_mirror: &HashMap<String, i64>,
    rows: Vec<RemoteWatch>,
    other: &HashSet<String>,
    suppress: &HashSet<String>,
    ignored: &HashMap<String, i64>,
    fallback_time_ms: i64,
) -> (HashMap<String, i64>, bool) {
    let mut new_mirror: HashMap<String, i64> = HashMap::new();
    let mut changed = false;
    for row in rows {
        let key = row.key;
        let blocked_by_ignore = ignored
            .get(&format!("w:{key}"))
            .is_some_and(|removed_at| row.time_ms <= *removed_at);
        if suppress.contains(&key) || blocked_by_ignore {
            if let Some(old) = old_mirror.get(&key) {
                new_mirror.insert(key, *old);
            }
            continue;
        }
        if row.time_ms > 0 {
            if local.watched.insert(key.clone()) {
                changed = true;
            }
            let current = local.watched_times.get(&key).copied().unwrap_or(0);
            if row.time_ms > current {
                local.watched_times.insert(key.clone(), row.time_ms);
                changed = true;
            }
            new_mirror.insert(key, row.time_ms);
        } else {
            let current = local.watched_times.get(&key).copied().unwrap_or(0);
            let time = if current > 0 { current } else { fallback_time_ms };
            if local.watched.insert(key.clone()) {
                changed = true;
            }
            if current == 0 {
                local.watched_times.insert(key.clone(), time);
                changed = true;
            }
            new_mirror.insert(key, time);
        }
    }
    for (key, mirror_time) in old_mirror {
        if new_mirror.contains_key(key) || other.contains(key) {
            continue;
        }
        if !local.watched.contains(key) {
            continue;
        }
        let current = local.watched_times.get(key).copied().unwrap_or(0);
        if current <= *mirror_time {
            local.watched.remove(key);
            changed = true;
            if local.watched_times.remove(key).is_some() {
                changed = true;
            }
        }
    }
    (new_mirror, changed)
}

/// Merges resume rows into the local progress store and reconciles the
/// provider mirror. A local resume point saved while the sync was running is
/// kept; a local resume point removed by the user stays removed.
#[allow(clippy::too_many_arguments)]
fn apply_progress_rows(
    local: &mut LocalData,
    old_mirror: &HashMap<String, ProgressMirror>,
    rows: Vec<RemoteProgress>,
    other: &HashSet<String>,
    ignored: &HashMap<String, i64>,
    sync_start_ms: i64,
    fallback_time_ms: i64,
) -> (HashMap<String, ProgressMirror>, bool) {
    let mut new_mirror: HashMap<String, ProgressMirror> = HashMap::new();
    let mut changed = false;
    for row in rows {
        let pkey = progress_key_for_local(&row.content_id, row.season, row.episode);
        if let Some(removed_at) = ignored.get(&format!("p:{pkey}"))
            && row.remote_time_ms <= *removed_at
        {
            if let Some(old) = old_mirror.get(&pkey) {
                new_mirror.insert(pkey, old.clone());
            }
            continue;
        }
        if !(row.percent > 0.0 && row.percent < COMPLETE_PERCENT) {
            continue;
        }
        let cur = local.progress.get(&pkey).cloned();
        let old = old_mirror.get(&pkey);
        if let (Some(cur), Some(old)) = (&cur, old)
            && !progress_matches(old, cur)
            && cur.last_watched >= sync_start_ms
        {
            new_mirror.insert(pkey, old.clone());
            continue;
        }
        // Prefer the duration of an existing local entry (exact for the
        // episode) and fall back to the provider runtime (movie runtime, or
        // the show's typical episode runtime for series).
        let duration_ms = cur
            .as_ref()
            .map(|c| c.duration)
            .filter(|d| *d > 0)
            .unwrap_or(row.runtime_ms);
        if duration_ms <= 0 {
            continue;
        }
        let raw_pos = ((row.percent / 100.0) * duration_ms as f64).round() as i64;
        let position_ms = raw_pos.clamp(1, (duration_ms - 1000).max(1));
        let mut last_watched = if row.remote_time_ms > 0 {
            row.remote_time_ms
        } else {
            old.map(|m| m.last_watched_ms)
                .filter(|t| *t > 0)
                .or_else(|| cur.as_ref().map(|c| c.last_watched).filter(|t| *t > 0))
                .unwrap_or(fallback_time_ms)
        };
        if let (Some(cur), Some(old)) = (&cur, old)
            && old.position_ms == position_ms
            && old.duration_ms == duration_ms
        {
            last_watched = cur.last_watched.max(last_watched);
        }
        let entry = WatchProgressSyncEntry {
            video_id: video_id_for_local(&row.content_id, row.season, row.episode),
            content_id: row.content_id.clone(),
            content_type: row.content_type.to_string(),
            season: row.season,
            episode: row.episode,
            position: position_ms,
            duration: duration_ms,
            last_watched,
            progress_key: pkey.clone(),
        };
        let differs = local
            .progress
            .get(&pkey)
            .is_none_or(|c| crate::progress_entry_differs(c, &entry));
        if differs {
            local.progress.insert(pkey.clone(), entry);
            changed = true;
        }
        new_mirror.insert(
            pkey,
            ProgressMirror {
                position_ms,
                duration_ms,
                last_watched_ms: last_watched,
            },
        );
    }
    for (pkey, old) in old_mirror {
        if new_mirror.contains_key(pkey) || other.contains(pkey) {
            continue;
        }
        if let Some(cur) = local.progress.get(pkey)
            && progress_matches(old, cur)
        {
            local.progress.remove(pkey);
            changed = true;
        }
    }
    (new_mirror, changed)
}

#[derive(Default)]
struct TraktPull {
    movies: Option<Vec<TraktWatchedMovie>>,
    shows: Option<Vec<TraktWatchedShow>>,
    playback: Option<Vec<TraktPlaybackItem>>,
    error: Option<String>,
}

#[derive(Default)]
struct SimklPull {
    items: Option<SimklAllItems>,
    playback: Option<Vec<SimklPlaybackSession>>,
    error: Option<String>,
}

async fn pull_trakt(
    kv: &KvStore,
    pid: i32,
    settings: &TraktSettings,
    auth: &mut TraktAuth,
) -> TraktPull {
    let mut out = TraktPull::default();
    let Ok(client) = TraktClient::new(trakt_creds(settings)) else {
        out.error = Some("trakt: bad client".into());
        return out;
    };
    let token = match trakt_token(kv, pid, settings, auth).await {
        Ok(token) => token,
        Err(code) => {
            out.error = Some(code);
            return out;
        }
    };
    if settings.sync_watched {
        match client.get_watched_movies(&token).await {
            Ok(movies) => match client.get_watched_shows(&token).await {
                Ok(shows) => {
                    out.movies = Some(movies);
                    out.shows = Some(shows);
                }
                Err(err) => out.error = Some(provider_error(kv, pid, "trakt", &err)),
            },
            Err(err) => out.error = Some(provider_error(kv, pid, "trakt", &err)),
        }
    }
    if settings.sync_progress {
        match client.get_playback(&token).await {
            Ok(items) => out.playback = Some(items),
            Err(err) => out.error = Some(provider_error(kv, pid, "trakt", &err)),
        }
    }
    out
}

async fn pull_simkl(kv: &KvStore, pid: i32, settings: &SimklSettings, auth: &SimklAuth) -> SimklPull {
    let mut out = SimklPull::default();
    let Ok(client) = SimklClient::new(settings.client_id.clone()) else {
        out.error = Some("simkl: bad client".into());
        return out;
    };
    if settings.sync_watched {
        match client.get_all_items_typed(&auth.access_token).await {
            Ok(items) => out.items = Some(items),
            Err(err) => out.error = Some(provider_error(kv, pid, "simkl", &err)),
        }
    }
    if settings.sync_progress {
        match client.get_playback(&auth.access_token).await {
            Ok(items) => out.playback = Some(items),
            Err(err) => out.error = Some(provider_error(kv, pid, "simkl", &err)),
        }
    }
    out
}

fn persist_local(kv: &KvStore, local: &LocalData) -> Result<(), String> {
    let mut keys: Vec<String> = local.watched.iter().cloned().collect();
    keys.sort();
    crate::save_watched_keys_inner(kv, &keys)?;
    crate::save_watched_times_inner(kv, &local.watched_times)?;
    crate::save_local_progress_inner(kv, &local.progress)?;
    Ok(())
}

fn mirror_counts(state: &TrackingState) -> (usize, usize) {
    let mut watched: HashSet<&String> = HashSet::new();
    watched.extend(state.trakt_watched.keys());
    watched.extend(state.simkl_watched.keys());
    let mut progress: HashSet<&String> = HashSet::new();
    progress.extend(state.trakt_progress.keys());
    progress.extend(state.simkl_progress.keys());
    (watched.len(), progress.len())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackingSyncSummary {
    /// Watched entries currently mirrored from Trakt/Simkl.
    pub watched: usize,
    /// Resume positions currently mirrored from Trakt/Simkl.
    pub resume: usize,
    /// True when local watched/progress data changed.
    pub changed: bool,
    /// First non-fatal provider error (for example when only one of two
    /// providers could be reached).
    pub warning: Option<String>,
}

/// Pulls watched history and resume positions from every connected provider
/// and reconciles them with the local stores. Pending watched pushes are
/// flushed first. Returns `not_configured` when no provider is connected.
pub(crate) async fn sync_now(kv: KvStore) -> Result<TrackingSyncSummary, String> {
    let pid = crate::active_profile_idx(&kv);
    let settings = crate::load_settings_inner(&kv);
    let mut trakt_auth = load_trakt_auth(&kv, pid);
    let mut simkl_auth = load_simkl_auth(&kv, pid);
    let (trakt_on, simkl_on) = provider_active(&settings, &trakt_auth, &simkl_auth);
    if !trakt_on && !simkl_on {
        return Err("not_configured".into());
    }

    let mut errors: Vec<String> = flush_pending(kv.clone()).await;
    trakt_auth = load_trakt_auth(&kv, pid);
    simkl_auth = load_simkl_auth(&kv, pid);
    if trakt_on && trakt_auth.access_token.is_empty() && !errors.iter().any(|e| e == "trakt_auth_expired") {
        errors.push("trakt_auth_expired".into());
    }
    if simkl_on && simkl_auth.access_token.is_empty() && !errors.iter().any(|e| e == "simkl_auth_expired") {
        errors.push("simkl_auth_expired".into());
    }
    let trakt_can_pull = trakt_on && !trakt_auth.access_token.is_empty();
    let simkl_can_pull = simkl_on && !simkl_auth.access_token.is_empty();

    let mut state = load_state(&kv, pid);
    let mut local = LocalData::load(&kv);
    let now_ms = crate::now_unix_ms();
    let sync_start_ms = now_ms;
    let ignored = crate::load_official_ignored_inner(&kv);
    let pending = load_pending(&kv, pid);
    let mut changed = false;
    let mut any_success = false;

    // ---- Trakt ----
    if trakt_can_pull && (settings.trakt.sync_watched || settings.trakt.sync_progress) {
        let pull = pull_trakt(&kv, pid, &settings.trakt, &mut trakt_auth).await;
        if let Some(err) = &pull.error {
            errors.push(err.clone());
        }
        if settings.trakt.sync_watched
            && let (Some(movies), Some(shows)) = (&pull.movies, &pull.shows)
        {
            any_success = true;
            let rows = trakt_watch_rows(movies, shows);
            let other: HashSet<String> = state.simkl_watched.keys().cloned().collect();
            let suppress: HashSet<String> = pending
                .iter()
                .filter(|op| op.provider == "trakt" && !op.watched)
                .map(|op| crate::watched_key(&op.content_id, op.season, op.episode))
                .collect();
            let (mirror, did_change) = apply_watched_rows(
                &mut local,
                &state.trakt_watched,
                rows,
                &other,
                &suppress,
                &ignored,
                now_ms,
            );
            state.trakt_watched = mirror;
            changed |= did_change;
        }
        if settings.trakt.sync_progress
            && let Some(playback) = &pull.playback
        {
            any_success = true;
            let rows = trakt_progress_rows(playback);
            let other: HashSet<String> = state.simkl_progress.keys().cloned().collect();
            let (mirror, did_change) = apply_progress_rows(
                &mut local,
                &state.trakt_progress,
                rows,
                &other,
                &ignored,
                sync_start_ms,
                now_ms,
            );
            state.trakt_progress = mirror;
            changed |= did_change;
        }
    }

    // ---- Simkl ----
    if simkl_can_pull && (settings.simkl.sync_watched || settings.simkl.sync_progress) {
        let pull = pull_simkl(&kv, pid, &settings.simkl, &simkl_auth).await;
        if let Some(err) = &pull.error {
            errors.push(err.clone());
        }
        if settings.simkl.sync_watched
            && let Some(items) = &pull.items
        {
            any_success = true;
            let rows = simkl_watch_rows(items);
            let other: HashSet<String> = state.trakt_watched.keys().cloned().collect();
            let suppress: HashSet<String> = pending
                .iter()
                .filter(|op| op.provider == "simkl" && !op.watched)
                .map(|op| crate::watched_key(&op.content_id, op.season, op.episode))
                .collect();
            let (mirror, did_change) = apply_watched_rows(
                &mut local,
                &state.simkl_watched,
                rows,
                &other,
                &suppress,
                &ignored,
                now_ms,
            );
            state.simkl_watched = mirror;
            changed |= did_change;
        }
        if settings.simkl.sync_progress
            && let Some(playback) = &pull.playback
        {
            any_success = true;
            let rows = simkl_progress_rows(playback);
            let other: HashSet<String> = state.trakt_progress.keys().cloned().collect();
            let (mirror, did_change) = apply_progress_rows(
                &mut local,
                &state.simkl_progress,
                rows,
                &other,
                &ignored,
                sync_start_ms,
                now_ms,
            );
            state.simkl_progress = mirror;
            changed |= did_change;
        }
    }

    if !any_success && !errors.is_empty() {
        return Err(errors[0].clone());
    }
    if changed {
        persist_local(&kv, &local)?;
    }
    state.last_sync_ms = crate::now_unix_ms();
    save_state(&kv, pid, &state)?;
    let (watched, resume) = mirror_counts(&state);
    Ok(TrackingSyncSummary {
        watched,
        resume,
        changed,
        warning: errors.first().cloned(),
    })
}

// ---------------------------------------------------------------------------
// Mirrors kept across Nuvio cloud syncs
// ---------------------------------------------------------------------------

/// Watched keys and timestamps currently sourced from Trakt or Simkl.
pub(crate) fn mirror_watched_snapshot(
    kv: &KvStore,
    pid: i32,
) -> (HashSet<String>, HashMap<String, i64>) {
    let state = load_state(kv, pid);
    let mut times: HashMap<String, i64> = HashMap::new();
    for (key, time) in state.trakt_watched.iter().chain(state.simkl_watched.iter()) {
        let slot = times.entry(key.clone()).or_insert(0);
        if *time > *slot {
            *slot = *time;
        }
    }
    (times.keys().cloned().collect(), times)
}

/// Local progress entries currently sourced from Trakt or Simkl.
pub(crate) fn mirror_progress_entries(
    kv: &KvStore,
    pid: i32,
) -> HashMap<String, WatchProgressSyncEntry> {
    let state = load_state(kv, pid);
    if state.trakt_progress.is_empty() && state.simkl_progress.is_empty() {
        return HashMap::new();
    }
    crate::load_local_progress_inner(kv)
        .into_iter()
        .filter(|(key, _)| {
            state.trakt_progress.contains_key(key) || state.simkl_progress.contains_key(key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::integrations::trakt::{TraktEpisode, TraktIds, TraktMedia};

    fn empty_local() -> LocalData {
        LocalData {
            watched: HashSet::new(),
            watched_times: HashMap::new(),
            progress: HashMap::new(),
        }
    }

    #[test]
    fn iso_time_round_trip() {
        assert_eq!(parse_iso_ms("2026-02-01T20:00:00.000Z"), 1_769_976_000_000);
        assert_eq!(parse_iso_ms("2026-02-01T20:00:00Z"), 1_769_976_000_000);
        assert_eq!(parse_iso_ms("2026-02-01T21:00:00+01:00"), 1_769_976_000_000);
        assert_eq!(format_iso_utc(1_769_976_000_000), "2026-02-01T20:00:00Z");
        assert_eq!(parse_iso_ms("not-a-date"), 0);
        assert_eq!(parse_iso_ms(""), 0);
        assert_eq!(parse_iso_ms("2026-12-31T23:59:59.999Z"), 1_798_761_599_999);
    }

    fn trakt_media(imdb: &str, runtime: Option<i64>) -> TraktMedia {
        TraktMedia {
            title: None,
            year: None,
            runtime,
            ids: TraktIds {
                trakt: None,
                slug: None,
                imdb: Some(imdb.to_string()),
                tmdb: None,
                tvdb: None,
            },
        }
    }

    #[test]
    fn trakt_rows_map_watched_movies_and_episodes() {
        let movies = vec![TraktWatchedMovie {
            plays: 1,
            last_watched_at: Some("2026-01-05T10:00:00.000Z".into()),
            movie: Some(trakt_media("tt1375666", Some(148))),
        }];
        let shows = vec![TraktWatchedShow {
            plays: 2,
            last_watched_at: Some("2026-02-01T20:00:00.000Z".into()),
            show: Some(trakt_media("tt0903747", Some(47))),
            seasons: vec![trakt::TraktWatchedSeason {
                number: Some(1),
                episodes: vec![trakt::TraktWatchedEpisode {
                    number: Some(2),
                    plays: 1,
                    last_watched_at: Some("2026-02-01T20:00:00.000Z".into()),
                }],
            }],
        }];
        let rows = trakt_watch_rows(&movies, &shows);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].key, "tt1375666");
        assert_eq!(rows[0].time_ms, parse_iso_ms("2026-01-05T10:00:00.000Z"));
        assert_eq!(rows[1].key, "tt0903747:1:2");
        assert_eq!(rows[1].time_ms, parse_iso_ms("2026-02-01T20:00:00.000Z"));
    }

    #[test]
    fn trakt_progress_rows_use_runtime_and_episode_coordinates() {
        let items = vec![
            TraktPlaybackItem {
                id: 1,
                progress: 50.0,
                paused_at: Some("2026-03-01T10:00:00.000Z".into()),
                r#type: "movie".into(),
                movie: Some(trakt_media("tt1375666", Some(100))),
                episode: None,
                show: None,
            },
            TraktPlaybackItem {
                id: 2,
                progress: 10.0,
                paused_at: Some("2026-03-02T10:00:00.000Z".into()),
                r#type: "episode".into(),
                movie: None,
                episode: Some(TraktEpisode {
                    season: Some(2),
                    number: Some(3),
                    title: None,
                    ids: TraktIds::default(),
                }),
                show: Some(trakt_media("tt0903747", Some(50))),
            },
        ];
        let rows = trakt_progress_rows(&items);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].content_type, "movie");
        assert_eq!(rows[0].runtime_ms, 6_000_000);
        assert_eq!(rows[1].content_type, "series");
        assert_eq!((rows[1].season, rows[1].episode), (Some(2), Some(3)));
        assert_eq!(rows[1].runtime_ms, 3_000_000);
    }

    #[test]
    fn simkl_rows_mark_only_timestamped_episodes_and_completed_movies() {
        let items = SimklAllItems {
            movies: vec![
                SimklLibraryEntry {
                    status: Some("completed".into()),
                    last_watched_at: Some("2026-01-02T10:00:00Z".into()),
                    movie: Some(simkl::SimklMedia {
                        title: None,
                        year: None,
                        runtime: None,
                        ids: serde_json::json!({"imdb": "tt1375666"}),
                    }),
                    ..Default::default()
                },
                SimklLibraryEntry {
                    status: Some("plan".into()),
                    movie: Some(simkl::SimklMedia {
                        title: None,
                        year: None,
                        runtime: None,
                        ids: serde_json::json!({"imdb": "tt9999999"}),
                    }),
                    ..Default::default()
                },
            ],
            shows: vec![SimklLibraryEntry {
                show: Some(simkl::SimklMedia {
                    title: None,
                    year: None,
                    runtime: None,
                    ids: serde_json::json!({"imdb": "tt0903747"}),
                }),
                seasons: vec![simkl::SimklLibrarySeason {
                    number: Some(1),
                    episodes: vec![
                        simkl::SimklLibraryEpisode {
                            number: Some(1),
                            watched_at: Some("2026-01-01T20:00:00Z".into()),
                        },
                        simkl::SimklLibraryEpisode {
                            number: Some(2),
                            watched_at: None,
                        },
                    ],
                }],
                ..Default::default()
            }],
            anime: vec![],
        };
        let rows = simkl_watch_rows(&items);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].key, "tt1375666");
        assert_eq!(rows[1].key, "tt0903747:1:1");
        assert_eq!(rows[1].time_ms, parse_iso_ms("2026-01-01T20:00:00Z"));
    }

    #[test]
    fn watched_rows_add_update_and_reconcile_removals() {
        let mut local = empty_local();
        local.watched.insert("tt100".into());
        local.watched_times.insert("tt100".into(), 1000);
        local.watched.insert("tt200".into());
        local.watched_times.insert("tt200".into(), 9000);
        let mut old_mirror = HashMap::new();
        old_mirror.insert("tt100".to_string(), 1000);
        old_mirror.insert("tt200".to_string(), 5000);
        let rows = vec![
            RemoteWatch {
                key: "tt300".into(),
                time_ms: 7000,
            },
            RemoteWatch {
                key: "tt100".into(),
                time_ms: 3000,
            },
        ];
        let ignored = HashMap::new();
        let (mirror, changed) = apply_watched_rows(
            &mut local,
            &old_mirror,
            rows,
            &HashSet::new(),
            &HashSet::new(),
            &ignored,
            99_000,
        );
        assert!(changed);
        assert!(local.watched.contains("tt300"));
        assert_eq!(local.watched_times.get("tt300"), Some(&7000));
        assert_eq!(local.watched_times.get("tt100"), Some(&3000));
        // tt200 was re-watched locally after the mirror timestamp: kept.
        assert!(local.watched.contains("tt200"));
        assert!(!mirror.contains_key("tt200"));

        // A remote removal of a mirror-owned key removes it locally.
        let mut local2 = empty_local();
        local2.watched.insert("tt100".into());
        local2.watched_times.insert("tt100".into(), 1000);
        let mut old2 = HashMap::new();
        old2.insert("tt100".to_string(), 1000);
        let (mirror2, changed2) = apply_watched_rows(
            &mut local2,
            &old2,
            Vec::new(),
            &HashSet::new(),
            &HashSet::new(),
            &ignored,
            99_000,
        );
        assert!(changed2);
        assert!(!local2.watched.contains("tt100"));
        assert!(mirror2.is_empty());

        // Another provider still claiming the key protects it.
        let mut local3 = empty_local();
        local3.watched.insert("tt100".into());
        local3.watched_times.insert("tt100".into(), 1000);
        let other: HashSet<String> = ["tt100".to_string()].into_iter().collect();
        let (_, changed3) = apply_watched_rows(
            &mut local3,
            &old2,
            Vec::new(),
            &other,
            &HashSet::new(),
            &ignored,
            99_000,
        );
        assert!(!changed3);
        assert!(local3.watched.contains("tt100"));
    }

    #[test]
    fn watched_rows_respect_pending_unwatch_and_ignored_local_unwatch() {
        let mut local = empty_local();
        local.watched.insert("tt200".into());
        local.watched_times.insert("tt200".into(), 500);
        let rows = vec![
            RemoteWatch {
                key: "tt100".into(),
                time_ms: 1000,
            },
            RemoteWatch {
                key: "tt200".into(),
                time_ms: 1000,
            },
        ];
        let suppress: HashSet<String> = ["tt100".to_string()].into_iter().collect();
        let ignored: HashMap<String, i64> = [("w:tt200".to_string(), 2000)].into_iter().collect();
        let (mirror, changed) = apply_watched_rows(
            &mut local,
            &HashMap::new(),
            rows,
            &HashSet::new(),
            &suppress,
            &ignored,
            99_000,
        );
        assert!(!changed);
        assert!(!local.watched.contains("tt100"));
        assert!(local.watched.contains("tt200"));
        assert!(!mirror.contains_key("tt100"));
    }

    #[test]
    fn progress_rows_build_resume_entries_and_keep_newer_local() {
        let mut local = empty_local();
        let old_mirror = HashMap::new();
        let ignored = HashMap::new();
        let rows = vec![
            RemoteProgress {
                content_id: "tt0903747".into(),
                content_type: "series",
                season: Some(1),
                episode: Some(2),
                percent: 50.0,
                runtime_ms: 2_000_000,
                remote_time_ms: 5_000,
            },
            RemoteProgress {
                content_id: "tt1375666".into(),
                content_type: "movie",
                season: None,
                episode: None,
                percent: 10.0,
                runtime_ms: 0,
                remote_time_ms: 6_000,
            },
            RemoteProgress {
                content_id: "tt0000001".into(),
                content_type: "movie",
                season: None,
                episode: None,
                percent: 96.0,
                runtime_ms: 6_000_000,
                remote_time_ms: 6_000,
            },
        ];
        let (mirror, changed) =
            apply_progress_rows(&mut local, &old_mirror, rows, &HashSet::new(), &ignored, 1_000, 9_000);
        assert!(changed);
        let ep = local.progress.get("tt0903747_s1e2").expect("episode resume");
        assert_eq!(ep.position, 1_000_000);
        assert_eq!(ep.duration, 2_000_000);
        assert_eq!(ep.last_watched, 5_000);
        assert_eq!(ep.content_type, "series");
        assert_eq!(ep.video_id, "tt0903747:1:2");
        // No runtime and no local duration: skipped.
        assert!(!local.progress.contains_key("tt1375666"));
        // At or above the completion threshold: skipped.
        assert!(!local.progress.contains_key("tt0000001"));
        assert_eq!(mirror.len(), 1);

        // Re-syncing with the same remote row is stable and not "changed".
        let old = mirror.clone();
        let rows_again = vec![RemoteProgress {
            content_id: "tt0903747".into(),
            content_type: "series",
            season: Some(1),
            episode: Some(2),
            percent: 50.0,
            runtime_ms: 2_000_000,
            remote_time_ms: 5_000,
        }];
        let (mirror2, changed2) = apply_progress_rows(
            &mut local,
            &old,
            rows_again,
            &HashSet::new(),
            &ignored,
            10_000,
            20_000,
        );
        assert!(!changed2);
        assert_eq!(mirror2.len(), 1);
        assert_eq!(local.progress.len(), 1);
    }

    #[test]
    fn progress_rows_remove_mirrored_entry_when_remote_drops_it() {
        let mut local = empty_local();
        let entry = WatchProgressSyncEntry {
            content_id: "tt1375666".into(),
            content_type: "movie".into(),
            video_id: "tt1375666".into(),
            season: None,
            episode: None,
            position: 600_000,
            duration: 6_000_000,
            last_watched: 5_000,
            progress_key: "tt1375666".into(),
        };
        local.progress.insert("tt1375666".into(), entry);
        let mut old = HashMap::new();
        old.insert(
            "tt1375666".to_string(),
            ProgressMirror {
                position_ms: 600_000,
                duration_ms: 6_000_000,
                last_watched_ms: 5_000,
            },
        );
        let (mirror, changed) =
            apply_progress_rows(&mut local, &old, Vec::new(), &HashSet::new(), &HashMap::new(), 1000, 9000);
        assert!(changed);
        assert!(local.progress.is_empty());
        assert!(mirror.is_empty());
    }

    #[test]
    fn pending_ops_require_connected_provider_and_replace_same_item() {
        let kv = KvStore::open_in_memory().unwrap();
        assert!(!enqueue_watch_change(
            &kv, "tt1375666", "movie", "Inception", None, None, true, 1000
        ));
        assert!(load_pending(&kv, 0).is_empty());

        let mut settings = crate::DesktopSettings::default();
        settings.trakt.enabled = true;
        let key = crate::profile_settings_key(&kv);
        kv.namespace("desktop_settings")
            .put_string(&key, Some(&serde_json::to_string(&settings).unwrap()))
            .unwrap();
        let pid = crate::active_profile_idx(&kv);
        save_trakt_auth(
            &kv,
            pid,
            &TraktAuth {
                access_token: "tok".into(),
                refresh_token: "ref".into(),
                expires_at_ms: 0,
                username: "cronner".into(),
            },
        )
        .unwrap();
        assert!(enqueue_watch_change(
            &kv, "tt0903747", "series", "Breaking Bad", Some(1), Some(2), true, 1000
        ));
        assert!(enqueue_watch_change(
            &kv, "tt0903747", "series", "Breaking Bad", Some(1), Some(2), false, 2000
        ));
        let ops = load_pending(&kv, pid);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].provider, "trakt");
        assert!(!ops[0].watched);
        assert_eq!(ops[0].episode, Some(2));

        // Local-only ids cannot be pushed anywhere.
        assert!(!enqueue_watch_change(
            &kv, "local-123", "movie", "Local", None, None, true, 3000
        ));
        disconnect_trakt(&kv).unwrap();
        assert!(load_pending(&kv, pid).is_empty());
        assert!(!trakt_connected(&kv, pid));
    }

    #[test]
    fn provider_error_clears_auth_on_401() {
        let kv = KvStore::open_in_memory().unwrap();
        let pid = 0;
        save_trakt_auth(
            &kv,
            pid,
            &TraktAuth {
                access_token: "tok".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let err = IntegrationError::Api {
            status: 401,
            body: "unauthorized".into(),
        };
        assert_eq!(provider_error(&kv, pid, "trakt", &err), "trakt_auth_expired");
        assert!(load_trakt_auth(&kv, pid).access_token.is_empty());
        let err500 = IntegrationError::Api {
            status: 500,
            body: "oops".into(),
        };
        assert!(provider_error(&kv, pid, "simkl", &err500).starts_with("simkl: "));
    }

    #[test]
    fn mirror_snapshots_union_both_providers() {
        let kv = KvStore::open_in_memory().unwrap();
        let pid = crate::active_profile_idx(&kv);
        let mut state = load_state(&kv, pid);
        state.trakt_watched.insert("tt1".into(), 100);
        state.simkl_watched.insert("tt2".into(), 200);
        state.trakt_watched.insert("tt3".into(), 50);
        state.simkl_watched.insert("tt3".into(), 80);
        state.trakt_progress.insert(
            "tt1".into(),
            ProgressMirror {
                position_ms: 10,
                duration_ms: 100,
                last_watched_ms: 5,
            },
        );
        save_state(&kv, pid, &state).unwrap();
        let (keys, times) = mirror_watched_snapshot(&kv, pid);
        assert_eq!(keys.len(), 3);
        assert_eq!(times.get("tt3"), Some(&80));
        let mut progress = HashMap::new();
        progress.insert(
            "tt1".to_string(),
            WatchProgressSyncEntry {
                content_id: "tt1".into(),
                content_type: "movie".into(),
                video_id: "tt1".into(),
                season: None,
                episode: None,
                position: 10,
                duration: 100,
                last_watched: 5,
                progress_key: "tt1".into(),
            },
        );
        crate::save_local_progress_inner(&kv, &progress).unwrap();
        let mirrored = mirror_progress_entries(&kv, pid);
        assert_eq!(mirrored.len(), 1);
        assert!(mirrored.contains_key("tt1"));
    }
}
