//! Native UI bridge. Replaces the small part of Tauri that the backend used:
//! app state access, state-passing into functions and events to the UI.
//! Events are plain JSON messages sent over a channel to the Slint event loop.

use serde::Serialize;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone)]
pub enum UiEvent {
    /// Generic event emitted with `AppHandle::emit` (JSON payload).
    Json {
        event: String,
        payload: serde_json::Value,
    },
    /// Player state from the mpv event thread (5 Hz while playing), passed as
    /// a typed value so it skips the `serde_json::to_value` / `from_value`
    /// round trip on every update.
    PlayerState(Box<crate::player::PlayerStatePayload>),
}

/// Handle used by the backend to send events and reach the app state.
#[derive(Clone)]
pub struct AppHandle {
    tx: Sender<UiEvent>,
}

/// Types that can be fetched from the global app state (`app.state::<T>()`).
pub trait FromApp {
    fn from_app() -> &'static Self;
}

impl FromApp for crate::AppState {
    fn from_app() -> &'static Self {
        state_ref()
    }
}

impl AppHandle {
    pub fn emit<S: Serialize>(&self, event: &str, payload: S) {
        if let Ok(payload) = serde_json::to_value(payload) {
            if self
                .tx
                .send(UiEvent::Json {
                    event: event.to_string(),
                    payload,
                })
                .is_ok()
            {
                crate::ui_native::wake_ui_from_any_thread();
            }
        }
    }

    /// Sends player state typed (see `UiEvent::PlayerState`). Silently dropped
    /// when no UI receiver exists, like `emit`.
    pub fn emit_player_state(
        &self,
        payload: crate::player::PlayerStatePayload,
    ) {
        if self
            .tx
            .send(UiEvent::PlayerState(Box::new(payload)))
            .is_ok()
        {
            crate::ui_native::wake_ui_from_any_thread();
        }
    }

    pub fn state<T: FromApp>(&self) -> &'static T {
        T::from_app()
    }

    pub fn run_on_main_thread(&self, f: impl FnOnce() + Send + 'static) {
        run_on_main_thread(f);
    }

    /// Stops the app. Used after installing an update, before the installer runs.
    pub fn exit(&self, code: i32) {
        crate::ui_native::request_exit(code);
    }
}

/// Stand-in for `tauri::State`: a thin reference wrapper around `AppState`.
pub struct State<'a, T> {
    inner: &'a T,
}

impl<'a, T> State<'a, T> {
    pub fn new(inner: &'a T) -> Self {
        Self { inner }
    }
}

impl<T> std::ops::Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.inner
    }
}

static STATE: OnceLock<Arc<crate::AppState>> = OnceLock::new();
static EVENT_TX: Mutex<Option<Sender<UiEvent>>> = Mutex::new(None);
static MAIN_TASKS: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

pub fn set_state(state: Arc<crate::AppState>) {
    let _ = STATE.set(state);
}

pub fn state_ref() -> &'static crate::AppState {
    STATE
        .get()
        .expect("AppState is not initialised before the UI starts")
        .as_ref()
}

pub fn app_state() -> State<'static, crate::AppState> {
    State::new(state_ref())
}

pub fn init_ui_channel() -> mpsc::Receiver<UiEvent> {
    let (tx, rx) = mpsc::channel();
    *EVENT_TX.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    rx
}

pub fn app_handle() -> AppHandle {
    // A poisoned lock or a missing channel must never crash a backend thread;
    // events are simply dropped when the UI is gone.
    let tx = EVENT_TX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| mpsc::channel().0);
    AppHandle { tx }
}

/// Queues work for the UI thread (the Slint event loop drains it with a timer).
pub fn run_on_main_thread(f: impl FnOnce() + Send + 'static) {
    if let Ok(mut queue) = MAIN_TASKS.lock() {
        queue.push(Box::new(f));
        drop(queue);
        crate::ui_native::wake_ui_from_any_thread();
    }
}

pub fn drain_main_tasks() {
    let tasks: Vec<Box<dyn FnOnce() + Send>> = match MAIN_TASKS.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(_) => return,
    };
    for task in tasks {
        task();
    }
}
