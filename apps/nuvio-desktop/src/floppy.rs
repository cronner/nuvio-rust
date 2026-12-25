//! Floppy tracker sync: outbound playback scrobbles + manual watched marks,
//! and inbound watched-state / resume-position sync through Floppy's
//! reliable-sync contract (`contract=2`).

use nuvio_core::integrations::floppy::{
    FLOPPY_DEFAULT_MIN_PROGRESS, FloppyAction, FloppyClient, FloppyConnectionSummary, FloppyError,
    FloppySyncRow, FloppySyncUrls, FloppyTarget, ScrobbleOptions, normalize_floppy_token,
    normalize_floppy_url, parse_rfc3339_ms, scrobble_body, should_send_pause, target_from_content,
};
use nuvio_core::storage::KvStore;
use nuvio_core::supabase::WatchProgressSyncEntry;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

const SYNC_STATE_NAMESPACE: &str = "sync_state";
const PENDING_MAX: usize = 500;
const SYNC_MAX_PAGES: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FloppySettings {
    pub enabled: bool,
    pub server_url: String,
    pub token: String,
}

impl FloppySettings {
    pub fn is_configured(&self) -> bool {
        self.enabled
            && normalize_floppy_url(&self.server_url).is_ok()
            && !normalize_floppy_token(&self.token).is_empty()
    }

    fn fingerprint(&self) -> String {
        match (
            normalize_floppy_url(&self.server_url),
            normalize_floppy_token(&self.token),
        ) {
            (Ok(url), token) if !token.is_empty() => fingerprint_for(&url, &token),
            _ => String::new(),
        }
    }
}

fn fingerprint_for(url: &str, token: &str) -> String {
    crate::fnv1a_hex(&format!("{url}\n{token}"))
}

fn floppy_client(settings: &FloppySettings) -> Result<FloppyClient, String> {
    if !settings.enabled {
        return Err("Floppy is not configured.".into());
    }
    let token = normalize_floppy_token(&settings.token);
    if token.is_empty() {
        return Err(FloppyError::Auth.to_string());
    }
    FloppyClient::new(&settings.server_url, &token).map_err(|e| e.to_string())
}

pub(crate) fn load_floppy_settings(kv: &KvStore) -> FloppySettings {
    crate::load_settings_inner(kv).floppy
}

pub(crate) fn floppy_enabled(kv: &KvStore) -> bool {
    load_floppy_settings(kv).is_configured()
}

fn save_desktop_settings(kv: &KvStore, settings: &crate::DesktopSettings) -> Result<(), String> {
    let key = crate::profile_settings_key(kv);
    let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
    kv.namespace("desktop_settings")
        .put_string(&key, Some(&json))
        .map_err(|e| e.to_string())
}

fn state_key(pid: i32) -> String {
    format!("floppy_sync_{pid}")
}

fn pending_key(pid: i32) -> String {
    format!("floppy_pending_{pid}")
}

fn load_state(kv: &KvStore, pid: i32) -> FloppySyncState {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&state_key(pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_state(kv: &KvStore, pid: i32, state: &FloppySyncState) -> Result<(), String> {
    let json = serde_json::to_string(state).map_err(|e| e.to_string())?;
    kv.namespace(SYNC_STATE_NAMESPACE)
        .put_string(&state_key(pid), Some(&json))
        .map_err(|e| e.to_string())
}

fn load_pending(kv: &KvStore, pid: i32) -> Vec<FloppyPendingOp> {
    kv.namespace(SYNC_STATE_NAMESPACE)
        .get_string(&pending_key(pid))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_pending(kv: &KvStore, pid: i32, ops: &[FloppyPendingOp]) {
    let ns = kv.namespace(SYNC_STATE_NAMESPACE);
    if ops.is_empty() {
        let _ = ns.remove(&pending_key(pid));
    } else if let Ok(json) = serde_json::to_string(ops) {
        let _ = ns.put_string(&pending_key(pid), Some(&json));
    }
}

fn enqueue_pending(kv: &KvStore, pid: i32, op: FloppyPendingOp) -> Result<(), String> {
    let mut ops = load_pending(kv, pid);
    ops.push(op);
    if ops.len() > PENDING_MAX {
        let drop_count = ops.len() - PENDING_MAX;
        ops.drain(0..drop_count);
    }
    save_pending(kv, pid, &ops);
    Ok(())
}

/// Mirrors the app's progress keys (`<id>_s<season>e<episode>` for episodes).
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

/// Connect: verify the server/token, then store the enabled configuration.
/// A changed server/token starts with a clean sync state and pending queue.
pub(crate) async fn connect(
    kv: KvStore,
    server_url: &str,
    token: &str,
) -> Result<FloppyConnectionSummary, String> {
    let url = normalize_floppy_url(server_url).map_err(|e| e.to_string())?;
    let token = normalize_floppy_token(token);
    if token.is_empty() {
        return Err(FloppyError::Auth.to_string());
    }
    let client = FloppyClient::new(&url, &token).map_err(|e| e.to_string())?;
    let summary = client
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;
    let mut desktop = crate::load_settings_inner(&kv);
    let old_fp = desktop.floppy.fingerprint();
    let new_fp = fingerprint_for(&url, &token);
    desktop.floppy = FloppySettings {
        enabled: true,
        server_url: url,
        token,
    };
    save_desktop_settings(&kv, &desktop)?;
    if old_fp != new_fp {
        let pid = crate::active_profile_idx(&kv);
        let ns = kv.namespace(SYNC_STATE_NAMESPACE);
        let _ = ns.remove(&pending_key(pid));
        let _ = ns.remove(&state_key(pid));
    }
    Ok(summary)
}

/// Reads Floppy's connection diagnostics (connection count, failed
/// deliveries, how far behind, last error) for the active profile.
pub(crate) async fn connection_summary(kv: KvStore) -> Result<FloppyConnectionSummary, String> {
    let settings = load_floppy_settings(&kv);
    if !settings.is_configured() {
        return Err("Floppy is not configured.".into());
    }
    let client = floppy_client(&settings)?;
    client
        .verify_connection()
        .await
        .map_err(|e| e.to_string())
}

/// Disconnect: forget the local credential and sync state. Floppy's tracking
/// data is never erased, and local watched/progress entries stay in place.
pub(crate) fn disconnect(kv: &KvStore) -> Result<(), String> {
    let mut desktop = crate::load_settings_inner(kv);
    desktop.floppy.enabled = false;
    desktop.floppy.token.clear();
    save_desktop_settings(kv, &desktop)?;
    let pid = crate::active_profile_idx(kv);
    let ns = kv.namespace(SYNC_STATE_NAMESPACE);
    let _ = ns.remove(&pending_key(pid));
    let _ = ns.remove(&state_key(pid));
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FloppyPendingOp {
    pub(crate) event_id: String,
    pub(crate) body: Value,
    #[serde(default)]
    pub(crate) min_progress: Option<u8>,
    #[serde(default)]
    pub(crate) created_at: i64,
}

static EVENT_SEQ: AtomicU64 = AtomicU64::new(0);

fn new_event_id(prefix: &str) -> String {
    let seq = EVENT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("nuvio-{prefix}-{}-{seq}", crate::now_unix_ms())
}

pub(crate) fn target_for_play(
    content_id: &str,
    content_type: &str,
    title: &str,
    episode_title: &str,
    season: Option<i32>,
    episode: Option<i32>,
    tmdb_hint: Option<&str>,
) -> Option<FloppyTarget> {
    target_from_content(
        content_id,
        content_type,
        title,
        episode_title,
        season,
        episode,
        tmdb_hint,
    )
    .filter(FloppyTarget::is_valid)
}

/// Queues a start/pause/stop playback event. A stop under the 1 % skim floor
/// is sent as a pause, matching Floppy's client guide. Returns true when an
/// operation was queued.
pub(crate) fn enqueue_playback(
    kv: &KvStore,
    target: &FloppyTarget,
    action: FloppyAction,
    position_secs: f64,
    duration_secs: f64,
    completed: bool,
) -> bool {
    let settings = load_floppy_settings(kv);
    if !settings.is_configured() {
        return false;
    }
    let (action, min_progress, completed) = match action {
        FloppyAction::Start => (FloppyAction::Start, None, None),
        FloppyAction::Pause => {
            if !should_send_pause(position_secs, duration_secs) {
                return false;
            }
            (FloppyAction::Pause, None, None)
        }
        FloppyAction::Stop => {
            if !should_send_pause(position_secs, duration_secs) {
                (FloppyAction::Pause, None, None)
            } else {
                (
                    FloppyAction::Stop,
                    Some(FLOPPY_DEFAULT_MIN_PROGRESS),
                    Some(completed),
                )
            }
        }
        FloppyAction::Unwatch => return false,
    };
    let prefix = match action {
        FloppyAction::Start => "start",
        FloppyAction::Pause => "pause",
        FloppyAction::Stop => "stop",
        FloppyAction::Unwatch => "unwatch",
    };
    let event_id = new_event_id(prefix);
    let opts = ScrobbleOptions {
        action,
        position_secs: Some(position_secs),
        duration_secs: Some(duration_secs),
        completed,
        manual: false,
        played_at_ms: None,
        client_event_id: &event_id,
    };
    let Some(body) = scrobble_body(target, &opts) else {
        return false;
    };
    let pid = crate::active_profile_idx(kv);
    enqueue_pending(
        kv,
        pid,
        FloppyPendingOp {
            event_id,
            body,
            min_progress,
            created_at: crate::now_unix_ms(),
        },
    )
    .is_ok()
}

/// Queues a manual watched mark (idempotent stop with `manual: true`) or an
/// `unwatch` retraction. Series-level markers are skipped because Floppy's
/// scrobble API addresses movies and individual episodes only.
#[allow(clippy::too_many_arguments)]
pub(crate) fn enqueue_manual_watch(
    kv: &KvStore,
    content_id: &str,
    content_type: &str,
    title: &str,
    season: Option<i32>,
    episode: Option<i32>,
    watched: bool,
    watched_at_ms: Option<i64>,
) -> bool {
    let settings = load_floppy_settings(kv);
    if !settings.is_configured() {
        return false;
    }
    let Some(target) =
        target_from_content(content_id, content_type, title, "", season, episode, None)
            .filter(FloppyTarget::is_valid)
    else {
        return false;
    };
    let action = if watched {
        FloppyAction::Stop
    } else {
        FloppyAction::Unwatch
    };
    let event_id = new_event_id(if watched { "mark" } else { "unmark" });
    let played_at_ms = if watched {
        Some(watched_at_ms.unwrap_or_else(crate::now_unix_ms))
    } else {
        watched_at_ms
    };
    let opts = ScrobbleOptions {
        action,
        position_secs: None,
        duration_secs: None,
        completed: watched.then_some(true),
        manual: watched,
        played_at_ms,
        client_event_id: &event_id,
    };
    let Some(body) = scrobble_body(&target, &opts) else {
        return false;
    };
    let pid = crate::active_profile_idx(kv);
    enqueue_pending(
        kv,
        pid,
        FloppyPendingOp {
            event_id,
            body,
            min_progress: None,
            created_at: crate::now_unix_ms(),
        },
    )
    .is_ok()
}

static FLOPPY_FLUSH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Sends queued Floppy mutations in order. Network/auth/server errors keep
/// the current operation for the next attempt; permanent 400/404 rejections
/// are dropped so one bad event cannot block the queue forever.
pub(crate) async fn flush_pending(kv: KvStore) {
    let _guard = FLOPPY_FLUSH_LOCK.lock().await;
    loop {
        let settings = load_floppy_settings(&kv);
        if !settings.is_configured() {
            break;
        }
        let Ok(client) = floppy_client(&settings) else {
            break;
        };
        let pid = crate::active_profile_idx(&kv);
        let Some(op) = load_pending(&kv, pid).into_iter().next() else {
            break;
        };
        match client
            .scrobble(&op.body, &op.event_id, op.min_progress)
            .await
        {
            Ok(()) => {
                let mut current = load_pending(&kv, pid);
                current.retain(|o| o.event_id != op.event_id);
                save_pending(&kv, pid, &current);
            }
            Err(e) if matches!(e, FloppyError::BadRequest | FloppyError::NotFound) => {
                tracing::warn!("Floppy: dropped rejected event {}: {e}", op.event_id);
                let mut current = load_pending(&kv, pid);
                current.retain(|o| o.event_id != op.event_id);
                save_pending(&kv, pid, &current);
            }
            Err(e) => {
                tracing::warn!("Floppy: event {} deferred: {e}", op.event_id);
                break;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct FloppySyncState {
    #[serde(default)]
    fingerprint: String,
    #[serde(default)]
    context: String,
    #[serde(default)]
    generation: String,
    #[serde(default)]
    feeds: FloppySyncUrls,
    #[serde(default)]
    watched_cursor: i64,
    #[serde(default)]
    progress_cursor: i64,
    /// Local watched key -> watched-at milliseconds applied from Floppy.
    #[serde(default)]
    watched_mirror: HashMap<String, i64>,
    /// Local progress key -> resume values applied from Floppy.
    #[serde(default)]
    progress_mirror: HashMap<String, ProgressMirror>,
    #[serde(default)]
    last_sync_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
struct ProgressMirror {
    position_ms: i64,
    duration_ms: i64,
    last_watched_ms: i64,
}

fn progress_matches(mirror: &ProgressMirror, entry: &WatchProgressSyncEntry) -> bool {
    mirror.position_ms == entry.position
        && mirror.duration_ms == entry.duration
        && mirror.last_watched_ms == entry.last_watched
}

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

#[derive(Debug, Clone, Copy, Default)]
struct Changes {
    watched_keys: bool,
    watched_times: bool,
    progress: bool,
}

impl Changes {
    fn any(self) -> bool {
        self.watched_keys || self.watched_times || self.progress
    }

    fn merge(&mut self, other: Self) {
        self.watched_keys |= other.watched_keys;
        self.watched_times |= other.watched_times;
        self.progress |= other.progress;
    }
}

fn persist_local(kv: &KvStore, local: &LocalData, changes: Changes) -> Result<(), String> {
    if changes.watched_keys {
        let mut keys: Vec<String> = local.watched.iter().cloned().collect();
        keys.sort();
        crate::save_watched_keys_inner(kv, &keys)?;
    }
    if changes.watched_times {
        crate::save_watched_times_inner(kv, &local.watched_times)?;
    }
    if changes.progress {
        crate::save_local_progress_inner(kv, &local.progress)?;
    }
    Ok(())
}

/// Splits a Floppy row into `(local content id, season, episode, local type)`.
/// Series-level rows without episode coordinates cannot be placed in the
/// app's episode-keyed stores and are skipped.
fn row_parts(row: &FloppySyncRow) -> Option<(String, Option<i32>, Option<i32>, String)> {
    let content_id = row.local_content_id()?;
    let media_type = row.media_type.as_deref().unwrap_or("").to_ascii_lowercase();
    let kind = row
        .floppy_kind
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let looks_tv = matches!(
        media_type.as_str(),
        "tv" | "series" | "show" | "season" | "episode"
    ) || matches!(kind.as_str(), "show" | "season" | "episode")
        || row.season_number.is_some()
        || row.episode_number.is_some();
    if looks_tv {
        let (Some(s), Some(e)) = (row.season_number, row.episode_number) else {
            return None;
        };
        if s <= 0 || e <= 0 {
            return None;
        }
        Some((content_id, Some(s), Some(e), "series".to_string()))
    } else {
        Some((content_id, None, None, "movie".to_string()))
    }
}

fn apply_watched_snapshot(
    local: &mut LocalData,
    state: &mut FloppySyncState,
    rows: &[FloppySyncRow],
) -> Changes {
    let old_mirror = std::mem::take(&mut state.watched_mirror);
    let mut new_mirror: HashMap<String, i64> = HashMap::new();
    let mut explicit_unwatched: HashSet<String> = HashSet::new();
    let mut changes = Changes::default();
    for row in rows {
        let Some((content_id, season, episode, _)) = row_parts(row) else {
            continue;
        };
        let key = crate::watched_key(&content_id, season, episode);
        let watched = !row.is_delete() && row.watched.unwrap_or(false);
        if watched {
            let remote_time = row
                .watched_at
                .as_deref()
                .and_then(parse_rfc3339_ms)
                .unwrap_or(0);
            let local_time = local.watched_times.get(&key).copied().unwrap_or(0);
            let time = local_time.max(remote_time);
            if local.watched.insert(key.clone()) {
                changes.watched_keys = true;
            }
            if time > 0 && local_time != time {
                local.watched_times.insert(key.clone(), time);
                changes.watched_times = true;
            }
            new_mirror.insert(key, time);
        } else {
            explicit_unwatched.insert(key);
        }
    }
    for (key, mirror_time) in old_mirror {
        if new_mirror.contains_key(&key) {
            continue;
        }
        if !local.watched.contains(&key) {
            continue;
        }
        let local_time = local.watched_times.get(&key).copied().unwrap_or(0);
        if explicit_unwatched.contains(&key) || local_time <= mirror_time {
            if local.watched.remove(&key) {
                changes.watched_keys = true;
            }
            if local.watched_times.remove(&key).is_some() {
                changes.watched_times = true;
            }
        }
    }
    state.watched_mirror = new_mirror;
    changes
}

/// True when a Floppy progress row describes activity at or before the user
/// removed that resume point in Nuvio-rust. Such rows are skipped so a Floppy
/// snapshot does not bring a removed Continue card back; newer Floppy
/// activity (watched on another device) still wins.
fn progress_row_suppressed(
    ignored: &HashMap<String, i64>,
    pkey: &str,
    row: &FloppySyncRow,
) -> bool {
    let Some(&removed_at) = ignored.get(&format!("p:{pkey}")) else {
        return false;
    };
    let row_time = row
        .watched_at
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .unwrap_or(0);
    row_time <= removed_at
}

fn apply_progress_snapshot(
    local: &mut LocalData,
    state: &mut FloppySyncState,
    rows: &[FloppySyncRow],
    now_ms: i64,
    sync_start_ms: i64,
    ignored: &HashMap<String, i64>,
) -> Changes {
    let old_mirror = std::mem::take(&mut state.progress_mirror);
    let mut new_mirror: HashMap<String, ProgressMirror> = HashMap::new();
    let mut changes = Changes::default();
    for row in rows {
        let Some((content_id, season, episode, content_type)) = row_parts(row) else {
            continue;
        };
        let pkey = progress_key_for_local(&content_id, season, episode);
        let completed = row.completed.unwrap_or(false);
        let delete = row.is_delete();
        let pos_ms = row.position_seconds.unwrap_or(0).max(0) * 1000;
        let dur_ms = row.duration_seconds.unwrap_or(0).max(0) * 1000;
        if !delete && !completed && pos_ms > 0 && progress_row_suppressed(ignored, &pkey, row) {
            continue;
        }
        if delete || completed || pos_ms <= 0 {
            if completed && !delete {
                let wk = crate::watched_key(&content_id, season, episode);
                if local.watched.insert(wk.clone()) {
                    changes.watched_keys = true;
                }
                let at = old_mirror
                    .get(&pkey)
                    .map(|m| m.last_watched_ms)
                    .filter(|t| *t > 0)
                    .unwrap_or(now_ms);
                let cur = local.watched_times.get(&wk).copied().unwrap_or(0);
                if cur == 0 {
                    local.watched_times.insert(wk.clone(), at);
                    changes.watched_times = true;
                }
                state.watched_mirror.entry(wk).or_insert(at);
            }
            if local.progress.remove(&pkey).is_some() {
                changes.progress = true;
            }
            continue;
        }
        let cur = local.progress.get(&pkey).cloned();
        let old = old_mirror.get(&pkey).cloned();
        // Keep a newer local resume point (for example playback that started
        // while this sync was running) instead of overwriting it with an
        // older snapshot row.
        if let (Some(cur), Some(old)) = (&cur, &old)
            && !progress_matches(old, cur)
            && cur.last_watched >= sync_start_ms
        {
            new_mirror.insert(pkey, old.clone());
            continue;
        }
        let mut last_watched = old
            .as_ref()
            .map(|m| m.last_watched_ms)
            .filter(|t| *t > 0)
            .unwrap_or(now_ms);
        if let (Some(cur), Some(old)) = (&cur, &old)
            && old.position_ms == pos_ms
            && old.duration_ms == dur_ms
        {
            last_watched = cur.last_watched.max(last_watched);
        }
        let entry = WatchProgressSyncEntry {
            video_id: video_id_for_local(&content_id, season, episode),
            content_id,
            content_type,
            season,
            episode,
            position: pos_ms,
            duration: dur_ms,
            last_watched,
            progress_key: pkey.clone(),
        };
        let differs = local
            .progress
            .get(&pkey)
            .is_none_or(|c| crate::progress_entry_differs(c, &entry));
        if differs {
            local.progress.insert(pkey.clone(), entry);
            changes.progress = true;
        }
        new_mirror.insert(
            pkey,
            ProgressMirror {
                position_ms: pos_ms,
                duration_ms: dur_ms,
                last_watched_ms: last_watched,
            },
        );
    }
    for (pkey, old) in old_mirror {
        if new_mirror.contains_key(&pkey) {
            continue;
        }
        if let Some(cur) = local.progress.get(&pkey)
            && progress_matches(&old, cur)
        {
            local.progress.remove(&pkey);
            changes.progress = true;
        }
    }
    state.progress_mirror = new_mirror;
    changes
}

fn apply_watched_feed(
    local: &mut LocalData,
    state: &mut FloppySyncState,
    rows: &[FloppySyncRow],
) -> Changes {
    let mut changes = Changes::default();
    for row in rows {
        let Some((content_id, season, episode, _)) = row_parts(row) else {
            continue;
        };
        let key = crate::watched_key(&content_id, season, episode);
        let watched = !row.is_delete() && row.watched.unwrap_or(true);
        if watched {
            let remote_time = row
                .watched_at
                .as_deref()
                .and_then(parse_rfc3339_ms)
                .unwrap_or(0);
            let local_time = local.watched_times.get(&key).copied().unwrap_or(0);
            let time = local_time.max(remote_time);
            if local.watched.insert(key.clone()) {
                changes.watched_keys = true;
            }
            if time > 0 && local_time != time {
                local.watched_times.insert(key.clone(), time);
                changes.watched_times = true;
            }
            state.watched_mirror.insert(key, time);
        } else {
            if local.watched.remove(&key) {
                changes.watched_keys = true;
            }
            if local.watched_times.remove(&key).is_some() {
                changes.watched_times = true;
            }
            state.watched_mirror.remove(&key);
        }
    }
    changes
}

fn apply_progress_feed(
    local: &mut LocalData,
    state: &mut FloppySyncState,
    rows: &[FloppySyncRow],
    now_ms: i64,
    ignored: &HashMap<String, i64>,
) -> Changes {
    let mut changes = Changes::default();
    for row in rows {
        let Some((content_id, season, episode, content_type)) = row_parts(row) else {
            continue;
        };
        let pkey = progress_key_for_local(&content_id, season, episode);
        let old = state.progress_mirror.get(&pkey).cloned();
        let delete = row.is_delete();
        let completed = row.completed.unwrap_or(false);
        let pos_ms = row.position_seconds.unwrap_or(0).max(0) * 1000;
        let dur_ms = row.duration_seconds.unwrap_or(0).max(0) * 1000;
        if !delete && !completed && pos_ms > 0 && progress_row_suppressed(ignored, &pkey, row) {
            state.progress_mirror.remove(&pkey);
            continue;
        }
        if delete || completed || pos_ms <= 0 {
            if local.progress.remove(&pkey).is_some() {
                changes.progress = true;
            }
            state.progress_mirror.remove(&pkey);
            if completed && !delete {
                let wk = crate::watched_key(&content_id, season, episode);
                if local.watched.insert(wk.clone()) {
                    changes.watched_keys = true;
                }
                let at = old
                    .as_ref()
                    .map(|m| m.last_watched_ms)
                    .filter(|t| *t > 0)
                    .unwrap_or(now_ms);
                let cur = local.watched_times.get(&wk).copied().unwrap_or(0);
                if cur == 0 {
                    local.watched_times.insert(wk.clone(), at);
                    changes.watched_times = true;
                }
                state.watched_mirror.entry(wk).or_insert(at);
            }
            continue;
        }
        let mut last_watched = old
            .as_ref()
            .map(|m| m.last_watched_ms)
            .filter(|t| *t > 0)
            .unwrap_or(now_ms);
        if let Some(cur) = local.progress.get(&pkey)
            && let Some(old) = &old
            && old.position_ms == pos_ms
            && old.duration_ms == dur_ms
        {
            last_watched = cur.last_watched.max(last_watched);
        }
        let entry = WatchProgressSyncEntry {
            video_id: video_id_for_local(&content_id, season, episode),
            content_id,
            content_type,
            season,
            episode,
            position: pos_ms,
            duration: dur_ms,
            last_watched,
            progress_key: pkey.clone(),
        };
        let entry_last = entry.last_watched;
        let differs = local
            .progress
            .get(&pkey)
            .is_none_or(|c| crate::progress_entry_differs(c, &entry));
        if differs {
            local.progress.insert(pkey.clone(), entry);
            changes.progress = true;
        }
        state.progress_mirror.insert(
            pkey,
            ProgressMirror {
                position_ms: pos_ms,
                duration_ms: dur_ms,
                last_watched_ms: entry_last,
            },
        );
    }
    changes
}

enum SyncFailure {
    Floppy(FloppyError),
    Local(String),
}

impl From<FloppyError> for SyncFailure {
    fn from(value: FloppyError) -> Self {
        Self::Floppy(value)
    }
}

impl From<String> for SyncFailure {
    fn from(value: String) -> Self {
        Self::Local(value)
    }
}

impl SyncFailure {
    fn is_reset(&self) -> bool {
        matches!(self, Self::Floppy(FloppyError::SyncReset))
    }

    fn message(&self) -> String {
        match self {
            Self::Floppy(e) => e.to_string(),
            Self::Local(s) => s.clone(),
        }
    }
}

async fn fetch_snapshot(
    client: &FloppyClient,
    url: &str,
    resource: &str,
) -> Result<Vec<FloppySyncRow>, FloppyError> {
    let mut out = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..SYNC_MAX_PAGES {
        let page = client.fetch_snapshot_page(url, after.as_deref()).await?;
        if let Some(got) = page.resource.as_deref()
            && got != resource
        {
            return Err(FloppyError::Decode("snapshot resource mismatch".into()));
        }
        out.extend(page.results);
        if !page.has_more {
            return Ok(out);
        }
        let Some(next) = page.after.filter(|s| !s.trim().is_empty()) else {
            return Err(FloppyError::Decode(
                "snapshot is missing its continuation".into(),
            ));
        };
        if after.as_deref() == Some(next.as_str()) {
            return Err(FloppyError::Decode("snapshot continuation repeated".into()));
        }
        after = Some(next);
    }
    Err(FloppyError::Decode("too many snapshot pages".into()))
}

#[derive(Debug, Clone, Copy)]
enum FeedResource {
    Watched,
    Progress,
}

async fn pull_resource(
    client: &FloppyClient,
    kv: &KvStore,
    pid: i32,
    state: &mut FloppySyncState,
    local: &mut LocalData,
    resource: FeedResource,
    now_ms: i64,
) -> Result<Changes, SyncFailure> {
    let mut total = Changes::default();
    for _ in 0..SYNC_MAX_PAGES {
        let (url, cursor) = match resource {
            FeedResource::Watched => (state.feeds.watched.clone(), state.watched_cursor),
            FeedResource::Progress => (state.feeds.progress.clone(), state.progress_cursor),
        };
        if url.trim().is_empty() {
            return Err(SyncFailure::Floppy(FloppyError::SyncReset));
        }
        let page = client.fetch_feed_page(&url, cursor).await?;
        let changes = match resource {
            FeedResource::Watched => apply_watched_feed(local, state, &page.results),
            FeedResource::Progress => {
                let ignored = crate::load_official_ignored_inner(kv);
                apply_progress_feed(local, state, &page.results, now_ms, &ignored)
            }
        };
        let next = page.next_cursor.unwrap_or(cursor).max(cursor);
        match resource {
            FeedResource::Watched => state.watched_cursor = next,
            FeedResource::Progress => state.progress_cursor = next,
        }
        persist_local(kv, local, changes)?;
        save_state(kv, pid, state)?;
        total.merge(changes);
        if !page.has_more || (next == cursor && page.results.is_empty()) {
            break;
        }
    }
    Ok(total)
}

async fn pull_feeds(
    client: &FloppyClient,
    kv: &KvStore,
    pid: i32,
    state: &mut FloppySyncState,
    local: &mut LocalData,
    now_ms: i64,
) -> Result<Changes, SyncFailure> {
    let mut total =
        pull_resource(client, kv, pid, state, local, FeedResource::Watched, now_ms).await?;
    total.merge(
        pull_resource(
            client,
            kv,
            pid,
            state,
            local,
            FeedResource::Progress,
            now_ms,
        )
        .await?,
    );
    Ok(total)
}

async fn bootstrap_and_reconcile(
    client: &FloppyClient,
    kv: &KvStore,
    pid: i32,
    state: &mut FloppySyncState,
    local: &mut LocalData,
    now_ms: i64,
    sync_start_ms: i64,
) -> Result<Changes, SyncFailure> {
    let boot = client.bootstrap_sync().await?;
    let watched_rows = fetch_snapshot(client, &boot.snapshots.watched, "watched").await?;
    let progress_rows = fetch_snapshot(client, &boot.snapshots.progress, "progress").await?;
    let mut changes = apply_watched_snapshot(local, state, &watched_rows);
    let ignored = crate::load_official_ignored_inner(kv);
    changes.merge(apply_progress_snapshot(
        local,
        state,
        &progress_rows,
        now_ms,
        sync_start_ms,
        &ignored,
    ));
    state.context = boot.context;
    state.generation = boot.generation;
    state.feeds = boot.feeds;
    state.watched_cursor = boot.cursors.watched.max(0);
    state.progress_cursor = boot.cursors.progress.max(0);
    persist_local(kv, local, changes)?;
    save_state(kv, pid, state)?;
    let feed_changes = pull_feeds(client, kv, pid, state, local, now_ms).await?;
    changes.merge(feed_changes);
    Ok(changes)
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FloppySyncSummary {
    /// Watched entries currently mirrored from Floppy.
    #[serde(default)]
    pub watched: usize,
    /// Resume positions currently mirrored from Floppy.
    #[serde(default)]
    pub resume: usize,
    /// True when local watched/progress data changed.
    #[serde(default)]
    pub changed: bool,
    #[serde(default)]
    pub last_sync_ms: i64,
}

/// Runs a full or incremental Floppy sync for the active profile. Outbound
/// queued events are flushed first, then snapshots/feeds are applied.
pub(crate) async fn sync_now(kv: KvStore) -> Result<FloppySyncSummary, String> {
    let settings = load_floppy_settings(&kv);
    if !settings.is_configured() {
        return Err("Floppy is not configured.".into());
    }
    let client = floppy_client(&settings)?;
    let fp = settings.fingerprint();
    flush_pending(kv.clone()).await;

    let pid = crate::active_profile_idx(&kv);
    let mut state = load_state(&kv, pid);
    if state.fingerprint != fp {
        state = FloppySyncState {
            fingerprint: fp,
            last_sync_ms: state.last_sync_ms,
            ..Default::default()
        };
        save_state(&kv, pid, &state)?;
    }
    let mut local = LocalData::load(&kv);
    let now_ms = crate::now_unix_ms();
    let sync_start_ms = now_ms;
    let mut changed = false;
    let mut last_failure: Option<SyncFailure> = None;

    for attempt in 0..2 {
        let outcome = if state.context.is_empty()
            || state.feeds.watched.trim().is_empty()
            || state.feeds.progress.trim().is_empty()
        {
            bootstrap_and_reconcile(
                &client,
                &kv,
                pid,
                &mut state,
                &mut local,
                now_ms,
                sync_start_ms,
            )
            .await
        } else {
            pull_feeds(&client, &kv, pid, &mut state, &mut local, now_ms).await
        };
        match outcome {
            Ok(part) => {
                changed |= part.any();
                last_failure = None;
                break;
            }
            Err(failure) if failure.is_reset() && attempt == 0 => {
                // Expired/invalid sync context: discard cursors and start a
                // fresh bootstrap + snapshot baseline on the next pass.
                state.context.clear();
                state.generation.clear();
                state.feeds = FloppySyncUrls::default();
                state.watched_cursor = 0;
                state.progress_cursor = 0;
                save_state(&kv, pid, &state)?;
                last_failure = Some(failure);
            }
            Err(failure) => {
                last_failure = Some(failure);
                break;
            }
        }
    }
    if let Some(failure) = last_failure {
        return Err(failure.message());
    }
    state.last_sync_ms = crate::now_unix_ms();
    save_state(&kv, pid, &state)?;
    Ok(FloppySyncSummary {
        watched: state.watched_mirror.len(),
        resume: state.progress_mirror.len(),
        changed,
        last_sync_ms: state.last_sync_ms,
    })
}

/// Watched keys and timestamps currently sourced from Floppy. The Nuvio cloud
/// sync preserves these so a pull cannot wipe Floppy-only state.
pub(crate) fn mirror_watched_snapshot(
    kv: &KvStore,
    pid: i32,
) -> (HashSet<String>, HashMap<String, i64>) {
    let state = load_state(kv, pid);
    (
        state.watched_mirror.keys().cloned().collect(),
        state.watched_mirror,
    )
}

/// Local progress entries currently sourced from Floppy.
pub(crate) fn mirror_progress_entries(
    kv: &KvStore,
    pid: i32,
) -> HashMap<String, WatchProgressSyncEntry> {
    let state = load_state(kv, pid);
    if state.progress_mirror.is_empty() {
        return HashMap::new();
    }
    crate::load_local_progress_inner(kv)
        .into_iter()
        .filter(|(key, _)| state.progress_mirror.contains_key(key))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_state() -> FloppySyncState {
        FloppySyncState::default()
    }

    fn write_enabled_settings(kv: &KvStore) {
        let settings = crate::DesktopSettings {
            floppy: FloppySettings {
                enabled: true,
                server_url: "http://127.0.0.1:8792".into(),
                token: "flp_test".into(),
            },
            ..Default::default()
        };
        save_desktop_settings(kv, &settings).unwrap();
    }

    #[test]
    fn snapshot_reconciles_new_rows_and_removes_stale_mirror_entries() {
        let mut local = LocalData {
            watched: ["tt1000001".to_string(), "tt1000002".to_string()]
                .into_iter()
                .collect(),
            watched_times: [
                ("tt1000001".to_string(), 1000),
                ("tt1000002".to_string(), 5000),
            ]
            .into_iter()
            .collect(),
            progress: [
                (
                    "tmdb:9".to_string(),
                    WatchProgressSyncEntry {
                        content_id: "tmdb:9".into(),
                        content_type: "movie".into(),
                        video_id: "tmdb:9".into(),
                        season: None,
                        episode: None,
                        position: 60_000,
                        duration: 600_000,
                        last_watched: 1000,
                        progress_key: "tmdb:9".into(),
                    },
                ),
                (
                    "tmdb:10".to_string(),
                    WatchProgressSyncEntry {
                        content_id: "tmdb:10".into(),
                        content_type: "movie".into(),
                        video_id: "tmdb:10".into(),
                        season: None,
                        episode: None,
                        position: 60_000,
                        duration: 600_000,
                        last_watched: 1000,
                        progress_key: "tmdb:10".into(),
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };
        let mut state = sample_state();
        state.watched_mirror.insert("tt1000001".into(), 1000);
        state.watched_mirror.insert("tt1000002".into(), 5000);
        state.progress_mirror.insert(
            "tmdb:9".into(),
            ProgressMirror {
                position_ms: 60_000,
                duration_ms: 600_000,
                last_watched_ms: 1000,
            },
        );
        state.progress_mirror.insert(
            "tmdb:10".into(),
            ProgressMirror {
                position_ms: 1,
                duration_ms: 600_000,
                last_watched_ms: 1000,
            },
        );

        let watched_rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "kind": "upsert", "media_type": "movie", "watched": true,
                "ids": {"imdb": "tt1000003"}, "watched_at": "2026-01-01T10:00:00Z"
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "kind": "delete", "media_type": "movie", "watched": false,
                "ids": {"imdb": "tt1000002"}
            }))
            .unwrap(),
        ];
        let progress_rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "media_type": "episode", "season_number": 1, "episode_number": 2,
                "ids": {"imdb": "tt0903747"}, "position_seconds": 120, "duration_seconds": 600,
                "completed": false
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "media_type": "movie", "ids": {"tmdb": "11"},
                "position_seconds": 600, "duration_seconds": 600, "completed": true
            }))
            .unwrap(),
        ];
        let watched_changes = apply_watched_snapshot(&mut local, &mut state, &watched_rows);
        assert!(watched_changes.watched_keys);
        assert!(local.watched.contains("tt1000003"));
        assert!(!local.watched.contains("tt1000001"));
        assert!(!local.watched.contains("tt1000002"));
        assert_eq!(
            local.watched_times.get("tt1000003").copied(),
            parse_rfc3339_ms("2026-01-01T10:00:00Z")
        );
        assert_eq!(state.watched_mirror.len(), 1);

        let progress_changes =
            apply_progress_snapshot(&mut local, &mut state, &progress_rows, 50_000, 10_000, &HashMap::new());
        assert!(progress_changes.progress);
        // Stale mirrored resume entry removed, local-only conflicting kept.
        assert!(!local.progress.contains_key("tmdb:9"));
        assert!(local.progress.contains_key("tmdb:10"));
        let episode = local
            .progress
            .get("tt0903747_s1e2")
            .expect("episode progress");
        assert_eq!(episode.content_type, "series");
        assert_eq!(episode.video_id, "tt0903747:1:2");
        assert_eq!(episode.position, 120_000);
        assert_eq!(episode.duration, 600_000);
        // Completed progress is marked watched and never kept as resumable.
        assert!(!local.progress.contains_key("tmdb:11"));
        assert!(local.watched.contains("tmdb:11"));
        assert!(state.progress_mirror.contains_key("tt0903747_s1e2"));
        assert!(!state.progress_mirror.contains_key("tmdb:11"));
    }

    #[test]
    fn feed_rows_apply_upserts_deletes_and_completion() {
        let mut local = LocalData {
            watched: HashSet::new(),
            watched_times: HashMap::new(),
            progress: HashMap::new(),
        };
        let mut state = sample_state();
        let rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 1, "kind": "upsert", "media_type": "movie", "watched": true,
                "ids": {"imdb": "tt0133093"}, "watched_at": "2026-01-01T20:30:00Z"
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 2, "kind": "delete", "media_type": "movie", "watched": false,
                "ids": {"imdb": "tt0133093"}
            }))
            .unwrap(),
        ];
        let ch = apply_watched_feed(&mut local, &mut state, &rows);
        assert!(ch.watched_keys && ch.watched_times);
        assert!(!local.watched.contains("tt0133093"));
        assert!(!state.watched_mirror.contains_key("tt0133093"));

        let rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 3, "kind": "upsert", "media_type": "episode",
                "season_number": 1, "episode_number": 1, "ids": {"tmdb": "1668"},
                "position_seconds": 300, "duration_seconds": 1200, "completed": false
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 4, "kind": "delete", "media_type": "movie",
                "ids": {"tmdb": "603"}
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 5, "kind": "upsert", "media_type": "movie",
                "ids": {"tmdb": "604"}, "position_seconds": 500, "duration_seconds": 500,
                "completed": true
            }))
            .unwrap(),
        ];
        let mut progress_local = LocalData {
            watched: HashSet::new(),
            watched_times: HashMap::new(),
            progress: [(
                "tmdb:603".to_string(),
                WatchProgressSyncEntry {
                    content_id: "tmdb:603".into(),
                    content_type: "movie".into(),
                    video_id: "tmdb:603".into(),
                    season: None,
                    episode: None,
                    position: 1000,
                    duration: 5000,
                    last_watched: 100,
                    progress_key: "tmdb:603".into(),
                },
            )]
            .into_iter()
            .collect(),
        };
        let mut feed_state = sample_state();
        let ch = apply_progress_feed(&mut progress_local, &mut feed_state, &rows, 99_000, &HashMap::new());
        assert!(ch.progress);
        assert!(progress_local.progress.contains_key("tmdb:1668_s1e1"));
        assert!(!progress_local.progress.contains_key("tmdb:603"));
        assert!(!progress_local.progress.contains_key("tmdb:604"));
        assert!(progress_local.watched.contains("tmdb:604"));
        assert!(feed_state.progress_mirror.contains_key("tmdb:1668_s1e1"));
        assert!(!feed_state.progress_mirror.contains_key("tmdb:603"));
    }

    #[test]
    fn removed_progress_stays_removed_until_floppy_sees_newer_activity() {
        let mut local = LocalData {
            watched: HashSet::new(),
            watched_times: HashMap::new(),
            progress: HashMap::new(),
        };
        let removed_at = parse_rfc3339_ms("2026-01-02T12:00:00Z").unwrap();
        let ignored: HashMap<String, i64> = [("p:tmdb:21".to_string(), removed_at)]
            .into_iter()
            .collect();
        let snapshot_rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "media_type": "movie", "ids": {"tmdb": "21"},
                "position_seconds": 300, "duration_seconds": 1200, "completed": false,
                "watched_at": "2026-01-02T11:00:00Z"
            }))
            .unwrap(),
            serde_json::from_value::<FloppySyncRow>(json!({
                "media_type": "movie", "ids": {"tmdb": "22"},
                "position_seconds": 200, "duration_seconds": 1200, "completed": false,
                "watched_at": "2026-01-02T11:30:00Z"
            }))
            .unwrap(),
        ];
        let mut state = sample_state();
        let ch = apply_progress_snapshot(
            &mut local,
            &mut state,
            &snapshot_rows,
            90_000,
            80_000,
            &ignored,
        );
        assert!(ch.progress);
        assert!(!local.progress.contains_key("tmdb:21"));
        assert!(!state.progress_mirror.contains_key("tmdb:21"));
        assert!(local.progress.contains_key("tmdb:22"));

        let feed_rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "sequence": 1, "kind": "upsert", "media_type": "movie",
                "ids": {"tmdb": "21"}, "position_seconds": 300,
                "duration_seconds": 1200, "completed": false,
                "watched_at": "2026-01-02T11:59:59Z"
            }))
            .unwrap(),
        ];
        let _ = apply_progress_feed(&mut local, &mut state, &feed_rows, 95_000, &ignored);
        assert!(!local.progress.contains_key("tmdb:21"));
        assert!(!state.progress_mirror.contains_key("tmdb:21"));

        let newer_rows = vec![
            serde_json::from_value::<FloppySyncRow>(json!({
                "media_type": "movie", "ids": {"tmdb": "21"},
                "position_seconds": 600, "duration_seconds": 1200, "completed": false,
                "watched_at": "2026-01-02T12:00:01Z"
            }))
            .unwrap(),
        ];
        let ch = apply_progress_snapshot(
            &mut local,
            &mut state,
            &newer_rows,
            99_000,
            96_000,
            &ignored,
        );
        assert!(ch.progress);
        assert_eq!(
            local.progress.get("tmdb:21").map(|e| e.position),
            Some(600_000)
        );
        assert!(state.progress_mirror.contains_key("tmdb:21"));
    }

    #[test]
    fn playback_and_manual_events_respect_floor_and_manual_rules() {
        let kv = KvStore::open_in_memory().unwrap();
        write_enabled_settings(&kv);
        let target = target_for_play(
            "tt0133093",
            "movie",
            "The Matrix",
            "",
            None,
            None,
            Some("603"),
        )
        .unwrap();
        // Start at 0 is still sent.
        assert!(enqueue_playback(
            &kv,
            &target,
            FloppyAction::Start,
            0.0,
            0.0,
            false
        ));
        // Pause under 1 % is a skim and is not durable.
        assert!(!enqueue_playback(
            &kv,
            &target,
            FloppyAction::Pause,
            30.0,
            7200.0,
            false
        ));
        // Stop under 1 % is sent as a pause.
        assert!(enqueue_playback(
            &kv,
            &target,
            FloppyAction::Stop,
            30.0,
            7200.0,
            false
        ));
        // Stop at 95 % carries completed + min_progress.
        assert!(enqueue_playback(
            &kv,
            &target,
            FloppyAction::Stop,
            6840.0,
            7200.0,
            true
        ));
        // Manual watched mark and unwatch.
        assert!(enqueue_manual_watch(
            &kv,
            "tt0133093",
            "movie",
            "The Matrix",
            None,
            None,
            true,
            Some(1_700_000_000_000)
        ));
        assert!(enqueue_manual_watch(
            &kv,
            "tt0133093",
            "movie",
            "The Matrix",
            None,
            None,
            false,
            Some(1_700_000_000_000)
        ));
        // Series-level markers cannot be sent to Floppy's scrobble API.
        assert!(!enqueue_manual_watch(
            &kv,
            "tt0944947",
            "series",
            "Game of Thrones",
            None,
            None,
            true,
            None
        ));
        let ops = load_pending(&kv, 1);
        assert_eq!(ops.len(), 5);
        assert_eq!(ops[0].body["action"], "start");
        assert_eq!(ops[1].body["action"], "pause");
        assert_eq!(ops[2].body["action"], "stop");
        assert_eq!(ops[2].min_progress, Some(90));
        assert_eq!(ops[2].body["completed"], true);
        assert_eq!(ops[3].body["action"], "stop");
        assert_eq!(ops[3].body["manual"], true);
        assert_eq!(ops[3].body["played_at"], "2023-11-14T22:13:20.000Z");
        assert!(ops[3].body.get("position_seconds").is_none());
        assert_eq!(ops[3].min_progress, None);
        assert_eq!(ops[4].body["action"], "unwatch");
        assert_eq!(ops[4].body["played_at"], "2023-11-14T22:13:20.000Z");
        assert_eq!(ops[0].body["ids"]["tmdb"], "603");
        assert_eq!(ops[0].body["ids"]["imdb"], "tt0133093");
        assert_eq!(ops[0].body["client_event_id"], ops[0].event_id);
        let mut ids: Vec<&str> = ops.iter().map(|o| o.event_id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5);
    }

    #[test]
    fn pending_queue_caps_and_keeps_the_newest_operations() {
        let kv = KvStore::open_in_memory().unwrap();
        for i in 0..(PENDING_MAX + 5) {
            enqueue_pending(
                &kv,
                1,
                FloppyPendingOp {
                    event_id: format!("e{i}"),
                    body: json!({"n": i}),
                    min_progress: None,
                    created_at: i as i64,
                },
            )
            .unwrap();
        }
        let ops = load_pending(&kv, 1);
        assert_eq!(ops.len(), PENDING_MAX);
        assert_eq!(ops.first().unwrap().event_id, "e5");
        assert_eq!(
            ops.last().unwrap().event_id,
            format!("e{}", PENDING_MAX + 4)
        );
    }

    #[test]
    fn cloud_replace_preserves_floppy_mirrored_state() {
        let kv = KvStore::open_in_memory().unwrap();
        let mut state = sample_state();
        state.watched_mirror.insert("tt9000001".into(), 1234);
        state.progress_mirror.insert(
            "tt9000002".into(),
            ProgressMirror {
                position_ms: 20_000,
                duration_ms: 62_000,
                last_watched_ms: 5678,
            },
        );
        save_state(&kv, 1, &state).unwrap();
        crate::save_watched_keys_inner(&kv, &["tt9000001".to_string(), "ttother".to_string()])
            .unwrap();
        let mut times = HashMap::new();
        times.insert("tt9000001".to_string(), 1234);
        times.insert("ttother".to_string(), 99);
        crate::save_watched_times_inner(&kv, &times).unwrap();
        let progress_entry = WatchProgressSyncEntry {
            content_id: "tt9000002".into(),
            content_type: "movie".into(),
            video_id: "tt9000002".into(),
            season: None,
            episode: None,
            position: 20_000,
            duration: 62_000,
            last_watched: 5678,
            progress_key: "tt9000002".into(),
        };
        let mut progress = HashMap::new();
        progress.insert("tt9000002".to_string(), progress_entry);
        progress.insert(
            "ttotherprogress".to_string(),
            WatchProgressSyncEntry {
                content_id: "ttotherprogress".into(),
                content_type: "movie".into(),
                video_id: "ttotherprogress".into(),
                season: None,
                episode: None,
                position: 10_000,
                duration: 60_000,
                last_watched: 10,
                progress_key: "ttotherprogress".into(),
            },
        );
        crate::save_local_progress_inner(&kv, &progress).unwrap();

        // A full cloud pull with an empty list drops cloud-only entries but
        // must not wipe Floppy entries.
        assert!(crate::replace_local_progress_with_cloud(&kv, &[], &[]));
        let kept = crate::load_local_progress_inner(&kv);
        assert!(kept.contains_key("tt9000002"));
        assert!(!kept.contains_key("ttotherprogress"));

        // Watched sync preservation: cloud deleted everything, Floppy keys stay.
        let mut keys: HashSet<String> = ["ttother".to_string()].into_iter().collect();
        let mut next_times = HashMap::new();
        let pending: Vec<crate::WatchedPendingOp> = Vec::new();
        let (keys_changed, times_changed) =
            crate::preserve_floppy_watched(&kv, 1, &mut keys, &mut next_times, &pending);
        assert!(keys_changed && times_changed);
        assert!(keys.contains("tt9000001"));
        assert_eq!(next_times.get("tt9000001"), Some(&1234));

        // A pending local unwatch still wins over the mirror.
        let pending_delete = vec![crate::WatchedPendingOp {
            delete: true,
            content_id: "tt9000001".into(),
            content_type: "movie".into(),
            title: "Watched".into(),
            season: None,
            episode: None,
            watched_at: 1234,
        }];
        let mut keys: HashSet<String> = HashSet::new();
        let mut times = HashMap::new();
        let (keys_changed, times_changed) =
            crate::preserve_floppy_watched(&kv, 1, &mut keys, &mut times, &pending_delete);
        assert!(!keys_changed && !times_changed);
        assert!(keys.is_empty());
    }
}
