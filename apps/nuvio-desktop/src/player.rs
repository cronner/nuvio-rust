#![cfg_attr(target_os = "android", allow(dead_code))]

#[cfg(target_os = "linux")]
use crate::player_overlay_linux::{
    LinuxOverlayHandle, LinuxOverlayShared, OVERLAY_REPLY_TAG, schedule_x11_child_cleanup,
};
use crate::skip::SkipChapter;
use libloading::{Library, Symbol};
#[cfg(target_os = "linux")]
use raw_window_handle::RawWindowHandle;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use crate::AppHandle;

const MPV_FORMAT_NONE: c_int = 0;
const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_FORMAT_NODE: c_int = 6;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_COMMAND_REPLY: c_int = 5;
const MPV_EVENT_START_FILE: c_int = 6;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
union MpvNodeValue {
    string: *const c_char,
    flag: c_int,
    int64: i64,
    double_: c_double,
    list: *mut MpvNodeList,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MpvNode {
    u: MpvNodeValue,
    format: c_int,
}

#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayTrack {
    pub index: usize,
    pub id: String,
    pub label: String,
    pub language: String,
    pub selected: bool,
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaTrack {
    pub external: bool,
    pub id: i64,
    pub track_type: String,
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub channels: String,
    pub selected: bool,
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerMediaInfo {
    pub width: i64,
    pub height: i64,
    pub video_codec: String,
    pub hwdec: String,
    pub audio_codec: String,
    pub audio_channels: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerStatePayload {
    pub active: bool,
    pub paused: bool,
    pub buffering: bool,
    pub loading: bool,
    pub ended: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub buffered_secs: f64,
    pub volume: f64,
    pub speed: f64,
    pub audio_tracks: Vec<MediaTrack>,
    pub subtitle_tracks: Vec<MediaTrack>,
    pub reference_id: i64,
    pub reference_text: String,
    pub reference_start_secs: f64,
    pub chapters: Vec<SkipChapter>,
    pub media_info: PlayerMediaInfo,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Serialize)]
pub struct PlayerUiEventPayload {
    pub event_type: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleStylePayload {
    pub font_size_sp: f64,
    pub outline_enabled: bool,
    pub bold: bool,
    pub bottom_offset: i32,
    pub text_color: String,
    pub outline_color: String,
    pub background_color: String,
    pub shadow_enabled: bool,
    pub shadow_opacity: f64,
    pub shadow_size: f64,
    pub font_name: Option<String>,
}

type MpvCreateFn = unsafe extern "C" fn() -> *mut c_void;
type MpvLoadConfigFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type MpvInitializeFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type MpvSetOptionFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type MpvSetOptionStringFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type MpvCommandFn = unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int;
type MpvCommandAsyncFn = unsafe extern "C" fn(*mut c_void, u64, *const *const c_char) -> c_int;
type MpvSetPropertyStringFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type MpvGetPropertyFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type MpvObservePropertyFn =
    unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
type MpvWaitEventFn = unsafe extern "C" fn(*mut c_void, c_double) -> *const MpvEvent;
type MpvWakeupFn = unsafe extern "C" fn(*mut c_void);
type MpvFreeFn = unsafe extern "C" fn(*mut c_void);
type MpvTerminateDestroyFn = unsafe extern "C" fn(*mut c_void);

#[derive(Clone)]
struct MpvApi {
    _lib: Arc<Library>,
    create: MpvCreateFn,
    initialize: MpvInitializeFn,
    load_config: MpvLoadConfigFn,
    set_option: MpvSetOptionFn,
    set_option_string: MpvSetOptionStringFn,
    command: MpvCommandFn,
    command_async: MpvCommandAsyncFn,
    set_property_string: MpvSetPropertyStringFn,
    get_property: MpvGetPropertyFn,
    observe_property: MpvObservePropertyFn,
    wait_event: MpvWaitEventFn,
    wakeup: MpvWakeupFn,
    free: MpvFreeFn,
    terminate_destroy: MpvTerminateDestroyFn,
}

include!(concat!(env!("OUT_DIR"), "/embedded_libmpv.rs"));

impl MpvApi {
    fn load() -> Result<Self, String> {
        let mut candidates: Vec<std::ffi::OsString> = Vec::new();
        if cfg!(target_os = "windows") {
            if let Some(env_path) = std::env::var_os("NUVIO_LIBMPV_PATH")
                && !env_path.is_empty()
            {
                candidates.push(env_path);
            }
            if let Ok(exe_path) = std::env::current_exe()
                && let Some(exe_dir) = exe_path.parent()
            {
                candidates.push(exe_dir.join("libmpv-2.dll").into_os_string());
                candidates.push(exe_dir.join("mpv-2.dll").into_os_string());
                candidates.push(exe_dir.join("runtime").join("libmpv-2.dll").into_os_string());
                candidates.push(exe_dir.join("native").join("libmpv-2.dll").into_os_string());
            }
            if let Some(gz_bytes) = EMBEDDED_LIBMPV_GZ
                && let Ok(extracted) = ensure_embedded_windows_libmpv(gz_bytes)
            {
                candidates.push(extracted.into_os_string());
            }
            candidates.push("libmpv-2.dll".into());
            candidates.push("mpv-2.dll".into());
            candidates.push(r"C:\Program Files (x86)\Nuvio\app\native\libmpv-2.dll".into());
            candidates.push(r"C:\Program Files\Nuvio\app\native\libmpv-2.dll".into());
            candidates.push(r"C:\msys64\ucrt64\bin\libmpv-2.dll".into());
        } else if cfg!(target_os = "macos") {
            let _ = EMBEDDED_LIBMPV_GZ;
            candidates.push("libmpv.2.dylib".into());
            candidates.push("libmpv.dylib".into());
        } else {
            let _ = EMBEDDED_LIBMPV_GZ;
            candidates.push("libmpv.so.2".into());
            candidates.push("libmpv.so".into());
        }

        let mut last_err = String::new();
        crate::crash_log::note("player: loading libmpv");
        for name in &candidates {
            match unsafe { Library::new(name) } {
                Ok(lib) => unsafe {
                    let create: Symbol<MpvCreateFn> =
                        lib.get(b"mpv_create\0").map_err(|e| e.to_string())?;
                    let initialize: Symbol<MpvInitializeFn> =
                        lib.get(b"mpv_initialize\0").map_err(|e| e.to_string())?;
                    let set_option: Symbol<MpvSetOptionFn> =
                        lib.get(b"mpv_set_option\0").map_err(|e| e.to_string())?;
                    let set_option_string: Symbol<MpvSetOptionStringFn> = lib
                        .get(b"mpv_set_option_string\0")
                        .map_err(|e| e.to_string())?;
                    let command: Symbol<MpvCommandFn> =
                        lib.get(b"mpv_command\0").map_err(|e| e.to_string())?;
                    let command_async: Symbol<MpvCommandAsyncFn> =
                        lib.get(b"mpv_command_async\0").map_err(|e| e.to_string())?;
                    let set_property_string: Symbol<MpvSetPropertyStringFn> = lib
                        .get(b"mpv_set_property_string\0")
                        .map_err(|e| e.to_string())?;
                    let get_property: Symbol<MpvGetPropertyFn> =
                        lib.get(b"mpv_get_property\0").map_err(|e| e.to_string())?;
                    let observe_property: Symbol<MpvObservePropertyFn> = lib
                        .get(b"mpv_observe_property\0")
                        .map_err(|e| e.to_string())?;
                    let wait_event: Symbol<MpvWaitEventFn> =
                        lib.get(b"mpv_wait_event\0").map_err(|e| e.to_string())?;
                    let wakeup: Symbol<MpvWakeupFn> =
                        lib.get(b"mpv_wakeup\0").map_err(|e| e.to_string())?;
                    let free: Symbol<MpvFreeFn> =
                        lib.get(b"mpv_free\0").map_err(|e| e.to_string())?;
                    let terminate_destroy: Symbol<MpvTerminateDestroyFn> = lib
                        .get(b"mpv_terminate_destroy\0")
                        .map_err(|e| e.to_string())?;

                    crate::crash_log::note(&format!(
                        "player: libmpv carregada de {}",
                        name.to_string_lossy()
                    ));
                    return Ok(Self {
                        create: *create,
                        initialize: *initialize,
                        load_config: *lib
                            .get::<MpvLoadConfigFn>(b"mpv_load_config_file\0")
                            .map_err(|e| e.to_string())?,
                        set_option: *set_option,
                        set_option_string: *set_option_string,
                        command: *command,
                        command_async: *command_async,
                        set_property_string: *set_property_string,
                        get_property: *get_property,
                        observe_property: *observe_property,
                        wait_event: *wait_event,
                        wakeup: *wakeup,
                        free: *free,
                        terminate_destroy: *terminate_destroy,
                        _lib: Arc::new(lib),
                    });
                },
                Err(e) => last_err = e.to_string(),
            }
        }
        crate::crash_log::note(&format!("player: failed to load libmpv: {last_err}"));
        Err(format!("Failed to load libmpv: {last_err}"))
    }
}

/// Watches the Windows default playback device (the "Default Device" in
/// Sound settings, eConsole role) so the player can move its sound when the
/// user switches output (for example to a headset). libmpv opens the default
/// device only when its audio output starts, and a reload that races the
/// switch can drop the audio track; the player's event thread therefore polls
/// the endpoint itself and reloads the audio output (or re-selects the audio
/// track) after the switch has settled.
#[cfg(target_os = "windows")]
mod audio_output_watch {
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_MMDeviceEnumerator {BCDE0395-E52F-467C-8E3D-C4579291692E}
    const CLSID_MMDEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xBCDE_0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    // IID_IMMDeviceEnumerator {A95664D2-9614-4F35-A746-DE8DB63617E6}
    const IID_IMMDEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xA956_64D2,
        data2: 0x9614,
        data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };

    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: i32 = 0;
    const E_CONSOLE: i32 = 0; // the "Default Device" role in Windows sound settings
    const COINIT_MULTITHREADED: u32 = 0;

    type QueryInterfaceFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type GetDefaultAudioEndpointFn =
        unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
    type GetIdFn = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32;

    #[allow(dead_code)]
    #[repr(C)]
    struct IUnknownVtbl {
        query_interface: QueryInterfaceFn,
        add_ref: *const c_void,
        release: ReleaseFn,
    }

    // IUnknown, EnumAudioEndpoints, GetDefaultAudioEndpoint
    #[allow(dead_code)]
    #[repr(C)]
    struct MMDeviceEnumeratorVtbl {
        base: IUnknownVtbl,
        enum_audio_endpoints: *const c_void,
        get_default_audio_endpoint: GetDefaultAudioEndpointFn,
    }

    // IUnknown, Activate, OpenPropertyStore, GetId
    #[allow(dead_code)]
    #[repr(C)]
    struct MMDeviceVtbl {
        base: IUnknownVtbl,
        activate: *const c_void,
        open_property_store: *const c_void,
        get_id: GetIdFn,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            context: u32,
            iid: *const Guid,
            out: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
    }

    pub struct AudioOutputWatch {
        enumerator: *mut c_void,
        initialized_com: bool,
        last_id: String,
        last_poll: Option<std::time::Instant>,
    }

    impl AudioOutputWatch {
        pub fn new() -> Self {
            let initialized_com =
                unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) >= 0 };
            let mut enumerator = std::ptr::null_mut();
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_MMDEVICE_ENUMERATOR,
                    std::ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_IMMDEVICE_ENUMERATOR,
                    &mut enumerator,
                )
            };
            if hr < 0 {
                enumerator = std::ptr::null_mut();
            }
            let mut watch = Self {
                enumerator,
                initialized_com,
                last_id: String::new(),
                last_poll: None,
            };
            watch.last_id = watch.current_id();
            watch
        }

        fn current_id(&self) -> String {
            if self.enumerator.is_null() {
                return String::new();
            }
            unsafe {
                let vtbl = *(self.enumerator as *mut *const MMDeviceEnumeratorVtbl);
                let mut device: *mut c_void = std::ptr::null_mut();
                let hr = ((*vtbl).get_default_audio_endpoint)(
                    self.enumerator,
                    E_RENDER,
                    E_CONSOLE,
                    &mut device,
                );
                if hr < 0 || device.is_null() {
                    return String::new();
                }
                let device_vtbl = *(device as *mut *const MMDeviceVtbl);
                let mut wide: *mut u16 = std::ptr::null_mut();
                let hr = ((*device_vtbl).get_id)(device, &mut wide);
                let id = if hr >= 0 && !wide.is_null() {
                    let mut len = 0usize;
                    while *wide.add(len) != 0 {
                        len += 1;
                    }
                    let id = String::from_utf16_lossy(std::slice::from_raw_parts(wide, len));
                    CoTaskMemFree(wide.cast());
                    id
                } else {
                    String::new()
                };
                ((*device_vtbl).base.release)(device);
                id
            }
        }

        /// Returns the new default device id once, when it changed. The
        /// system is asked at most every 250 ms.
        pub fn poll(&mut self) -> Option<String> {
            let now = std::time::Instant::now();
            if let Some(last) = self.last_poll
                && now.duration_since(last) < std::time::Duration::from_millis(250)
            {
                return None;
            }
            self.last_poll = Some(now);
            let id = self.current_id();
            if id == self.last_id {
                return None;
            }
            self.last_id = id.clone();
            if id.is_empty() { None } else { Some(id) }
        }

        /// Current default device id; the unit test calls it to prove the
        /// hand-written COM vtable calls work.
        #[cfg(test)]
        pub fn current_default_id(&self) -> String {
            self.current_id()
        }
    }

    impl Drop for AudioOutputWatch {
        fn drop(&mut self) {
            if !self.enumerator.is_null() {
                unsafe {
                    let vtbl = *(self.enumerator as *mut *const MMDeviceEnumeratorVtbl);
                    ((*vtbl).base.release)(self.enumerator);
                }
                self.enumerator = std::ptr::null_mut();
            }
            if self.initialized_com {
                unsafe { CoUninitialize() };
            }
        }
    }
}

/// Delay after Windows reports a new default playback device before the
/// player reloads its audio output: the new device needs a moment to settle.
#[cfg(target_os = "windows")]
const AUDIO_FOLLOW_SETTLE: std::time::Duration = std::time::Duration::from_millis(400);
/// How long after a reload to check that the audio track survived it.
#[cfg(target_os = "windows")]
const AUDIO_FOLLOW_VERIFY: std::time::Duration = std::time::Duration::from_millis(1200);
/// How often a missing audio track is selected again after a device switch.
#[cfg(target_os = "windows")]
const AUDIO_FOLLOW_RETRIES: u8 = 2;

/// A selected audio track id as reported by mpv's `aid` property ("no" and
/// "auto" mean no track and auto selection).
#[cfg(target_os = "windows")]
fn audio_track_selected(aid: &str) -> bool {
    !aid.is_empty() && aid != "no" && aid != "auto"
}

/// What the event thread must send to mpv for one audio-follow tick.
#[cfg(target_os = "windows")]
#[derive(Debug, PartialEq)]
enum AudioFollowAction {
    None,
    /// `ao-reload`: reopen the audio output on the new default device.
    Reload,
    /// `aid`: mpv dropped the track during the switch; select it again.
    Select(String),
    /// `aid`: the track is still missing after a reload or restore.
    Retry(String),
}

/// Follows the Windows default playback device for the embedded player.
/// The event thread calls `tick` on every wakeup with mpv's `aid` and
/// `audio-device` values and whether `AudioOutputWatch` saw a new default
/// device. After a switch has settled (`AUDIO_FOLLOW_SETTLE`) the audio
/// output is reloaded (`ao-reload`), unless the user pinned a device in a
/// custom mpv.conf (`auto_device` is false). When mpv dropped the audio track
/// during the switch (`aid` is "no", but audio was on before the switch), the
/// last selected track is selected again; `AUDIO_FOLLOW_VERIFY` later a still
/// missing track is retried, up to `AUDIO_FOLLOW_RETRIES` times. Audio that
/// the user turned off stays off.
#[cfg(target_os = "windows")]
struct AudioFollow {
    aid: String,
    off_since: Option<std::time::Instant>,
    follow_at: Option<std::time::Instant>,
    verify_at: Option<std::time::Instant>,
    retries: u8,
}

#[cfg(target_os = "windows")]
impl AudioFollow {
    fn new() -> Self {
        Self {
            aid: String::new(),
            off_since: None,
            follow_at: None,
            verify_at: None,
            retries: 0,
        }
    }

    fn tick(
        &mut self,
        now: std::time::Instant,
        aid: &str,
        auto_device: bool,
        device_changed: bool,
    ) -> AudioFollowAction {
        let selected = audio_track_selected(aid);
        if selected {
            self.aid = aid.to_string();
            self.off_since = None;
        } else if aid == "no"
            && self.off_since.is_none()
            && self.follow_at.is_none()
            && self.verify_at.is_none()
        {
            // The user (or a finished video) turned audio off. A drop right
            // around a device switch is mpv's reload and is cleared below.
            self.off_since = Some(now);
        }
        if device_changed {
            if self
                .off_since
                .is_some_and(|t| now.duration_since(t) <= std::time::Duration::from_secs(2))
            {
                self.off_since = None;
            }
            self.follow_at = Some(now + AUDIO_FOLLOW_SETTLE);
            self.verify_at = None;
            self.retries = 0;
        }
        if let Some(due) = self.follow_at
            && now >= due
        {
            self.follow_at = None;
            if auto_device {
                if selected {
                    self.verify_at = Some(now + AUDIO_FOLLOW_VERIFY);
                    return AudioFollowAction::Reload;
                }
                if self.off_since.is_none() && audio_track_selected(&self.aid) {
                    self.verify_at = Some(now + AUDIO_FOLLOW_VERIFY);
                    return AudioFollowAction::Select(self.aid.clone());
                }
            }
        }
        if let Some(due) = self.verify_at
            && now >= due
        {
            self.verify_at = None;
            if !selected
                && self.off_since.is_none()
                && audio_track_selected(&self.aid)
                && self.retries < AUDIO_FOLLOW_RETRIES
            {
                self.retries += 1;
                self.verify_at = Some(now + AUDIO_FOLLOW_VERIFY);
                return AudioFollowAction::Retry(self.aid.clone());
            }
        }
        AudioFollowAction::None
    }
}

fn ensure_embedded_windows_libmpv(gz_bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    let base_dir = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let runtime_dir = base_dir
        .join("NuvioDesktop")
        .join("runtime")
        .join(env!("CARGO_PKG_VERSION"));
    decompress_embedded_libmpv_to(gz_bytes, &runtime_dir)
}

fn decompress_embedded_libmpv_to(
    gz_bytes: &[u8],
    runtime_dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    std::fs::create_dir_all(runtime_dir).map_err(|e| e.to_string())?;
    let dll_path = runtime_dir.join("libmpv-2.dll");
    let marker_path = runtime_dir.join(".gz-len");
    let expected_marker = gz_bytes.len().to_string();

    if let Ok(meta) = std::fs::metadata(&dll_path)
        && meta.len() > 0
        && std::fs::read_to_string(&marker_path).ok().as_deref() == Some(expected_marker.as_str())
    {
        return Ok(dll_path);
    }

    let tmp_path = runtime_dir.join(format!("libmpv-2.{}.tmp", std::process::id()));
    let mut decoder = GzDecoder::new(gz_bytes);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out).map_err(|e| e.to_string())?;
    std::fs::write(&tmp_path, &out).map_err(|e| e.to_string())?;
    if let Err(err) = std::fs::rename(&tmp_path, &dll_path) {
        let _ = std::fs::remove_file(&tmp_path);
        if !dll_path.exists() {
            return Err(err.to_string());
        }
    }
    let _ = std::fs::write(&marker_path, expected_marker);
    Ok(dll_path)
}

#[cfg(test)]
mod embedded_libmpv_tests {
    use super::decompress_embedded_libmpv_to;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    #[test]
    fn extracts_gzipped_libmpv_once_and_reuses_cached_file() {
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(b"MZ_FAKE_DLL_BYTES").unwrap();
        let gz = enc.finish().unwrap();

        let dir = std::env::temp_dir().join(format!("nuvio-mpv-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let first = decompress_embedded_libmpv_to(&gz, &dir).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"MZ_FAKE_DLL_BYTES");

        let second = decompress_embedded_libmpv_to(&gz, &dir).unwrap();
        assert_eq!(first, second);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(target_os = "linux")]
mod platform_host {
    use libloading::{Library, Symbol};
    use std::os::raw::{c_int, c_uint, c_ulong, c_void};

    type XOpenDisplayFn = unsafe extern "C" fn(*const i8) -> *mut c_void;
    type XCreateSimpleWindowFn = unsafe extern "C" fn(
        *mut c_void,
        c_ulong,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_uint,
        c_ulong,
        c_ulong,
    ) -> c_ulong;
    type XMapWindowFn = unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
    type XUnmapWindowFn = unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
    type XRaiseWindowFn = unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
    type XMoveResizeWindowFn =
        unsafe extern "C" fn(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint) -> c_int;
    type XDestroyWindowFn = unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int;
    type XCloseDisplayFn = unsafe extern "C" fn(*mut c_void) -> c_int;
    type XSyncFn = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
    type XFlushFn = unsafe extern "C" fn(*mut c_void) -> c_int;

    pub struct ChildSurface {
        _x11: Library,
        display: *mut c_void,
        parent_xid: u64,
        child_xid: c_ulong,
        unmap_win: XUnmapWindowFn,
        raise_window: XRaiseWindowFn,
        move_resize: XMoveResizeWindowFn,
        destroy: XDestroyWindowFn,
        close_display: XCloseDisplayFn,
        flush: XFlushFn,
    }

    unsafe impl Send for ChildSurface {}

    impl ChildSurface {
        pub fn create(parent_xid: u64, x: i32, y: i32, w: u32, h: u32) -> Result<Self, String> {
            unsafe {
                let x11 = Library::new("libX11.so.6").map_err(|e| e.to_string())?;
                let open_display: Symbol<XOpenDisplayFn> =
                    x11.get(b"XOpenDisplay\0").map_err(|e| e.to_string())?;
                let create_simple: Symbol<XCreateSimpleWindowFn> = x11
                    .get(b"XCreateSimpleWindow\0")
                    .map_err(|e| e.to_string())?;
                let map_win: Symbol<XMapWindowFn> =
                    x11.get(b"XMapWindow\0").map_err(|e| e.to_string())?;
                let unmap_win: Symbol<XUnmapWindowFn> =
                    x11.get(b"XUnmapWindow\0").map_err(|e| e.to_string())?;
                let raise_window: Symbol<XRaiseWindowFn> =
                    x11.get(b"XRaiseWindow\0").map_err(|e| e.to_string())?;
                let move_resize: Symbol<XMoveResizeWindowFn> =
                    x11.get(b"XMoveResizeWindow\0").map_err(|e| e.to_string())?;
                let destroy: Symbol<XDestroyWindowFn> =
                    x11.get(b"XDestroyWindow\0").map_err(|e| e.to_string())?;
                let close_display: Symbol<XCloseDisplayFn> =
                    x11.get(b"XCloseDisplay\0").map_err(|e| e.to_string())?;
                let sync: Symbol<XSyncFn> = x11.get(b"XSync\0").map_err(|e| e.to_string())?;
                let flush: Symbol<XFlushFn> = x11.get(b"XFlush\0").map_err(|e| e.to_string())?;

                let display = open_display(std::ptr::null());
                if display.is_null() {
                    return Err("XOpenDisplay returned null (Wayland without XWayland?)".into());
                }
                let child_xid = create_simple(
                    display,
                    parent_xid as c_ulong,
                    x,
                    y,
                    w.max(16),
                    h.max(16),
                    0,
                    0,
                    0,
                );
                if child_xid == 0 {
                    close_display(display);
                    return Err("XCreateSimpleWindow failed".into());
                }
                map_win(display, child_xid);
                raise_window(display, child_xid);
                sync(display, 0);

                Ok(Self {
                    display,
                    parent_xid,
                    child_xid,
                    unmap_win: *unmap_win,
                    raise_window: *raise_window,
                    move_resize: *move_resize,
                    destroy: *destroy,
                    close_display: *close_display,
                    flush: *flush,
                    _x11: x11,
                })
            }
        }

        pub fn wid_string(&self) -> String {
            self.child_xid.to_string()
        }

        pub fn raw_id(&self) -> u64 {
            self.child_xid
        }

        pub fn parent_id(&self) -> u64 {
            self.parent_xid
        }

        pub fn hide_and_detach_for_cleanup(&mut self) -> (*mut c_void, u64) {
            if self.display.is_null() || self.child_xid == 0 {
                return (std::ptr::null_mut(), 0);
            }
            unsafe {
                (self.unmap_win)(self.display, self.child_xid);
                (self.flush)(self.display);
            }
            let dpy = self.display;
            let xid = self.child_xid;
            self.display = std::ptr::null_mut();
            self.child_xid = 0;
            (dpy, xid)
        }

        pub fn set_bounds(&self, x: i32, y: i32, w: u32, h: u32) {
            if self.display.is_null() || self.child_xid == 0 {
                return;
            }
            unsafe {
                (self.move_resize)(self.display, self.child_xid, x, y, w.max(16), h.max(16));
                (self.raise_window)(self.display, self.child_xid);
                (self.flush)(self.display);
            }
        }
    }

    impl Drop for ChildSurface {
        fn drop(&mut self) {
            if self.display.is_null() {
                return;
            }
            unsafe {
                if self.child_xid != 0 {
                    (self.destroy)(self.display, self.child_xid);
                    (self.flush)(self.display);
                }
                (self.close_display)(self.display);
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform_host {
    use libloading::{Library, Symbol};
    use std::os::raw::{c_int, c_void};
    use std::sync::Arc;

    const WS_CHILD: u32 = 0x40000000;
    const WS_VISIBLE: u32 = 0x10000000;
    const WS_CLIPCHILDREN: u32 = 0x02000000;
    const HWND_TOP: isize = 0;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOCOPYBITS: u32 = 0x0100;
    const SWP_ASYNCWINDOWPOS: u32 = 0x4000;

    type CreateWindowExWFn = unsafe extern "system" fn(
        u32,
        *const u16,
        *const u16,
        u32,
        c_int,
        c_int,
        c_int,
        c_int,
        isize,
        isize,
        isize,
        *mut c_void,
    ) -> isize;
    type SetWindowPosFn =
        unsafe extern "system" fn(isize, isize, c_int, c_int, c_int, c_int, u32) -> c_int;
    type DestroyWindowFn = unsafe extern "system" fn(isize) -> c_int;
    type GetWindowThreadProcessIdFn = unsafe extern "system" fn(isize, *mut u32) -> u32;
    type GetCurrentThreadIdFn = unsafe extern "system" fn() -> u32;

    fn current_thread_id() -> u32 {
        unsafe {
            if let Ok(k32) = Library::new("kernel32.dll")
                && let Ok(get_tid) = k32.get::<GetCurrentThreadIdFn>(b"GetCurrentThreadId ")
            {
                return get_tid();
            }
        }
        0
    }

    pub struct ChildSurface {
        _user32: Arc<Library>,
        owner_tid: u32,
        hwnd: isize,
        set_window_pos: SetWindowPosFn,
        destroy_window: DestroyWindowFn,
    }

    unsafe impl Send for ChildSurface {}

    impl ChildSurface {
        pub fn create(
            _app: &crate::AppHandle,
            parent_hwnd: isize,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
        ) -> Result<Self, String> {
            let user32 =
                Arc::new(unsafe { Library::new("user32.dll") }.map_err(|e| e.to_string())?);
            let owner_tid = unsafe {
                let get_win_tid: Symbol<GetWindowThreadProcessIdFn> = user32
                    .get(b"GetWindowThreadProcessId ")
                    .map_err(|e| e.to_string())?;
                get_win_tid(parent_hwnd, std::ptr::null_mut())
            };
            if owner_tid != 0 && current_thread_id() != owner_tid {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                let user32_c = Arc::clone(&user32);
                crate::bridge::run_on_main_thread(move || {
                    let res = Self::create_on_owner_thread(user32_c, parent_hwnd, x, y, w, h);
                    let _ = tx.send(res);
                });
                return rx
                    .recv()
                    .map_err(|_| "Main thread dropped ChildSurface creation".to_string())?;
            }
            Self::create_on_owner_thread(user32, parent_hwnd, x, y, w, h)
        }

        fn create_on_owner_thread(
            user32: Arc<Library>,
            parent_hwnd: isize,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
        ) -> Result<Self, String> {
            unsafe {
                let create_win: Symbol<CreateWindowExWFn> = user32
                    .get(b"CreateWindowExW ")
                    .map_err(|e| e.to_string())?;
                let set_window_pos: Symbol<SetWindowPosFn> = user32
                    .get(b"SetWindowPos ")
                    .map_err(|e| e.to_string())?;
                let destroy_window: Symbol<DestroyWindowFn> = user32
                    .get(b"DestroyWindow ")
                    .map_err(|e| e.to_string())?;

                let class_name: Vec<u16> = "STATIC ".encode_utf16().collect();
                let title: Vec<u16> = "NuvioVideo ".encode_utf16().collect();
                let cw = w.max(16) as c_int;
                let ch = h.max(16) as c_int;
                let hwnd = create_win(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                    x,
                    y,
                    cw,
                    ch,
                    parent_hwnd,
                    0,
                    0,
                    std::ptr::null_mut(),
                );
                if hwnd == 0 {
                    return Err("CreateWindowExW failed".into());
                }
                (set_window_pos)(
                    hwnd,
                    HWND_TOP,
                    x,
                    y,
                    cw,
                    ch,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOCOPYBITS,
                );
                Ok(Self {
                    hwnd,
                    owner_tid: current_thread_id(),
                    set_window_pos: *set_window_pos,
                    destroy_window: *destroy_window,
                    _user32: user32,
                })
            }
        }

        pub fn wid_string(&self) -> String {
            self.hwnd.to_string()
        }

        #[allow(dead_code)]
        pub fn raw_id(&self) -> u64 {
            self.hwnd as u64
        }

        pub fn set_bounds(&self, x: i32, y: i32, w: u32, h: u32) {
            unsafe {
                (self.set_window_pos)(
                    self.hwnd,
                    HWND_TOP,
                    x,
                    y,
                    w.max(16) as c_int,
                    h.max(16) as c_int,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }

    impl Drop for ChildSurface {
        fn drop(&mut self) {
            if self.owner_tid == 0 || current_thread_id() == self.owner_tid {
                unsafe {
                    (self.destroy_window)(self.hwnd);
                }
            } else {
                let hwnd = self.hwnd;
                let destroy = self.destroy_window;
                let user32 = Arc::clone(&self._user32);
                crate::bridge::run_on_main_thread(move || {
                    let _keep_user32 = user32;
                    unsafe {
                        (destroy)(hwnd);
                    }
                });
            }
        }
    }
}

#[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
mod platform_host {
    pub struct ChildSurface;
    impl ChildSurface {
        pub fn create(_parent: u64, _x: i32, _y: i32, _w: u32, _h: u32) -> Result<Self, String> {
            Err("Embedded child surface not implemented for this OS".into())
        }
        pub fn wid_string(&self) -> String {
            String::new()
        }
        pub fn raw_id(&self) -> u64 {
            0
        }
        pub fn set_bounds(&self, _x: i32, _y: i32, _w: u32, _h: u32) {}
    }
}

struct ActiveSession {
    api: MpvApi,
    handle: *mut c_void,
    surface: platform_host::ChildSurface,
    stop_flag: Arc<AtomicBool>,
    ended_flag: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    overlay_shared: Arc<LinuxOverlayShared>,
    #[cfg(target_os = "linux")]
    overlay_handle: Option<LinuxOverlayHandle>,
    #[cfg(not(target_os = "android"))]
    media: Option<Arc<Mutex<crate::media_controls::MediaHandle>>>,
    event_thread: Option<std::thread::JoinHandle<()>>,
}

/// Returns unused glibc heap pages back to the kernel after heavy video/JS teardown.
pub fn trim_process_heap() {
    #[cfg(target_os = "linux")]
    unsafe {
        static TRIM_FN: std::sync::OnceLock<Option<unsafe extern "C" fn(usize) -> c_int>> =
            std::sync::OnceLock::new();
        let fn_opt = TRIM_FN.get_or_init(|| {
            let lib = Box::leak(Box::new(Library::new("libc.so.6").ok()?));
            let sym = lib
                .get::<unsafe extern "C" fn(usize) -> c_int>(b"malloc_trim\0")
                .ok()?;
            Some(*sym)
        });
        if let Some(trim) = fn_opt {
            trim(0);
        }
    }
}

unsafe impl Send for ActiveSession {}

pub struct EmbeddedPlayer {
    session: Arc<Mutex<Option<ActiveSession>>>,
}

#[derive(Debug, Clone, Copy)]
pub struct ViewportRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Canonical picture fit mode from a saved setting. Empty or unknown
/// values fall back to "fit" (the whole picture, bars where needed).
pub fn normalize_resize_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fill" => "fill",
        "zoom" => "zoom",
        "stretch" => "stretch",
        _ => "fit",
    }
}

/// mpv `(keepaspect, panscan)` for a picture fit mode:
/// - "fit": whole picture visible, black bars where the aspect differs.
/// - "fill": crop the edges until the window is filled (panscan 1.0).
/// - "zoom": crop half as much (panscan 0.5).
/// - "stretch": fill the window and accept distortion (keepaspect=no).
fn resize_mode_props(mode: &str) -> (&'static str, &'static str) {
    match mode {
        "fill" => ("yes", "1.0"),
        "zoom" => ("yes", "0.5"),
        "stretch" => ("no", "0.0"),
        _ => ("yes", "0.0"),
    }
}

/// Applies a picture fit mode (see `resize_mode_props`) to a running mpv.
fn apply_resize_mode(api: &MpvApi, handle: *mut c_void, mode: &str) -> Result<(), String> {
    let (keepaspect, panscan) = resize_mode_props(normalize_resize_mode(mode));
    mpv_set_prop(api, handle, "keepaspect", keepaspect)?;
    mpv_set_prop(api, handle, "panscan", panscan)
}

/// Buffer seconds the live prefill accepts above the target before it lets
/// playback start.
const LIVE_PREFILL_MARGIN: f64 = 0.05;
/// Cache must reach this many seconds once before a stalled cache counts as a
/// failed prefill. Below it the stream is still connecting.
const LIVE_PREFILL_STALL_FLOOR: f64 = 0.5;
/// Give up when the cache has not grown for this long.
const LIVE_PREFILL_STALL: std::time::Duration = std::time::Duration::from_secs(3);
/// Give up this many seconds after the target when the cache never reaches it.
const LIVE_PREFILL_TIMEOUT_EXTRA: f64 = 8.0;

/// What the event thread must send to mpv for one live-buffer prefill tick.
#[derive(Debug, PartialEq)]
enum LivePrefillAction {
    /// Still filling; call again on the next tick.
    Wait,
    /// The target is in the cache: send `pause no` and log the success when
    /// mpv accepts it (the attempt then ends).
    Release { started_ms: u128, cache_secs: f64 },
    /// The file ended, the timeout passed or the cache stopped growing: send
    /// `pause no` and start playback (an ended file ends the attempt even if
    /// mpv rejects the call).
    GiveUp { reason: &'static str, cache_secs: f64 },
}

/// Live-buffer prefill: mpv stays paused until the demuxer cache holds the
/// chosen number of seconds, so playback starts behind live and can absorb
/// network jitter. The event thread calls `tick` on every wakeup.
struct LivePrefill {
    target_secs: f64,
    active: bool,
    started: std::time::Instant,
    best_cache: f64,
    last_growth: std::time::Instant,
    error_logged: bool,
}

impl LivePrefill {
    fn new(target_secs: u32, now: std::time::Instant) -> Self {
        let target_secs = target_secs as f64;
        Self {
            target_secs,
            active: target_secs > 0.0,
            started: now,
            best_cache: 0.0,
            last_growth: now,
            error_logged: false,
        }
    }

    /// True while the caller should show loading instead of pause.
    fn is_active(&self) -> bool {
        self.active
    }

    fn tick(
        &mut self,
        now: std::time::Instant,
        cache_secs: f64,
        ended: bool,
    ) -> LivePrefillAction {
        if !self.active {
            return LivePrefillAction::Wait;
        }
        // An ended stream wins over a reached target, so a rejected
        // `pause no` cannot keep retrying after the file is over.
        if ended {
            return LivePrefillAction::GiveUp {
                reason: "ended",
                cache_secs,
            };
        }
        if cache_secs >= self.target_secs + LIVE_PREFILL_MARGIN {
            return LivePrefillAction::Release {
                started_ms: now.duration_since(self.started).as_millis(),
                cache_secs,
            };
        }
        if cache_secs > self.best_cache + LIVE_PREFILL_MARGIN {
            self.best_cache = cache_secs;
            self.last_growth = now;
        }
        // The caller only stops the attempt when mpv accepts `pause no` (or
        // the file ended), so the state stays active until then.
        if self.best_cache >= LIVE_PREFILL_STALL_FLOOR
            && now.duration_since(self.last_growth) >= LIVE_PREFILL_STALL
        {
            return LivePrefillAction::GiveUp {
                reason: "stalled",
                cache_secs,
            };
        }
        let deadline = self.target_secs + LIVE_PREFILL_TIMEOUT_EXTRA;
        if now.duration_since(self.started) >= std::time::Duration::from_secs_f64(deadline) {
            return LivePrefillAction::GiveUp {
                reason: "timeout",
                cache_secs,
            };
        }
        LivePrefillAction::Wait
    }

    /// Returns true when this is the first rejected `pause no` call.
    fn note_start_error(&mut self) -> bool {
        if self.error_logged {
            false
        } else {
            self.error_logged = true;
            true
        }
    }

    /// `pause no` was accepted: the prefill attempt is over.
    fn finish(&mut self) {
        self.active = false;
    }

    fn release_log(&self, action: &LivePrefillAction) -> String {
        match action {
            LivePrefillAction::Release { started_ms, cache_secs } => format!(
                "player: live-buffer {:.0}s klar efter {} ms (cache {:.1}s)",
                self.target_secs, started_ms, cache_secs
            ),
            LivePrefillAction::GiveUp { reason, cache_secs } => format!(
                "player: live-buffer {:.0}s ikke naaet ({reason}, cache {:.1}s) - starter afspilningen",
                self.target_secs, cache_secs
            ),
            LivePrefillAction::Wait => String::new(),
        }
    }
}

impl EmbeddedPlayer {
    pub fn new() -> Self {
        Self {
            session: Arc::new(Mutex::new(None)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn play(
        &self,
        app: AppHandle,
        parent_hwnd: isize,
        url: &str,
        headers: Option<HashMap<String, String>>,
        rect: ViewportRect,
        start_secs: Option<f64>,
        options: &crate::video_options::VideoOptions,
        audio_url: Option<&str>,
        audio_device: Option<&str>,
        resize_mode: &str,
        // Live-buffer i sekunder bagud (0 = spil ved live-kanten). Kun live.
        live_delay_secs: u32,
    ) -> Result<bool, String> {
        self.stop();

        #[cfg(target_os = "windows")]
        let media_hwnd: Option<*mut c_void> = Some(parent_hwnd as *mut c_void);
        #[cfg(not(target_os = "windows"))]
        let media_hwnd: Option<*mut c_void> = None;
        #[cfg(target_os = "windows")]
        let surface = platform_host::ChildSurface::create(&app, parent_hwnd, rect.x, rect.y, rect.w, rect.h)?;
        #[cfg(target_os = "linux")]
        let surface = create_surface_for_linux(
            RawWindowHandle::Xlib(raw_window_handle::XlibWindowHandle::new(parent_hwnd as _)),
            rect,
        )?;
        #[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
        let surface = platform_host::ChildSurface::create(0, 0, 0, 0, 0)?;
        #[cfg(target_os = "linux")]
        let host_id = parent_hwnd as u64;

        let wid = surface.wid_string();
        #[cfg(not(target_os = "windows"))]
        let host_id = surface.raw_id();
        #[cfg(target_os = "linux")]
        let parent_id = surface.parent_id();
        let api = MpvApi::load()?;

        let handle = create_and_init_mpv(
            &api,
            &wid,
            headers.as_ref(),
            start_secs,
            options,
            live_delay_secs,
        )?;
        // A pinned audio output from the player's Audio menu. Only device
        // names mpv lists right now are applied; a removed device falls back
        // to auto (follow the Windows default device).
        if let Some(device) = audio_device
            .map(str::trim)
            .filter(|d| !d.is_empty() && *d != "auto")
        {
            if get_audio_device_list(&api, handle)
                .iter()
                .any(|(name, _)| name == device)
            {
                if let Err(error) = mpv_set_prop(&api, handle, "audio-device", device) {
                    crate::crash_log::note(&format!(
                        "player: audio-device={device} afvist: {error}"
                    ));
                }
            } else {
                crate::crash_log::note(&format!(
                    "player: audio-device={device} findes ikke - bruger standard"
                ));
            }
        }
        // Picture fit mode from the Aspect menu. Applied before the file
        // loads so the first frame already has the right geometry.
        if let Err(error) = apply_resize_mode(&api, handle, resize_mode) {
            crate::crash_log::note(&format!(
                "player: billedformat={resize_mode} afvist: {error}"
            ));
        }
        mpv_cmd(&api, handle, &["loadfile", url, "replace"])?;
        // Audio from another source (4K video from one provider + audio from another):
        // mpv plays the track of the second file/stream together with the video.
        if let Some(audio) = audio_url.map(str::trim).filter(|value| !value.is_empty()) {
            mpv_cmd(&api, handle, &["audio-add", audio, "select"])?;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let first_frame_shown = Arc::new(AtomicBool::new(false));
        let ended_flag = Arc::new(AtomicBool::new(false));

        // Windows mediekontroller: medietaster (play/pause) gaar til mpv.
        // Sessionen slaaes op under laasen, saa en medietast efter stop() ikke
        // kan ramme et frigivet mpv-haandtag.
        #[cfg(not(target_os = "android"))]
        let media = {
            let api_cb = api.clone();
            let ended_cb = Arc::clone(&ended_flag);
            let handle_addr = handle as usize;
            let session_cb = Arc::clone(&self.session);
            crate::media_controls::MediaHandle::new(media_hwnd, move |ev| {
                use souvlaki::{MediaControlEvent, SeekDirection};
                let guard = session_cb.lock().unwrap_or_else(|e| e.into_inner());
                let Some(sess) = guard.as_ref() else {
                    return;
                };
                if sess.handle as usize != handle_addr {
                    return;
                }
                let h = sess.handle;
                match ev {
                    MediaControlEvent::Play => {
                        handle_low_latency_mpv_action(&api_cb, h, &ended_cb, "setPlaybackState", 1.0)
                    }
                    MediaControlEvent::Pause | MediaControlEvent::Stop => {
                        handle_low_latency_mpv_action(&api_cb, h, &ended_cb, "setPlaybackState", 0.0)
                    }
                    MediaControlEvent::Toggle => {
                        handle_low_latency_mpv_action(&api_cb, h, &ended_cb, "toggle", 0.0)
                    }
                    MediaControlEvent::Next
                    | MediaControlEvent::Seek(SeekDirection::Forward)
                    | MediaControlEvent::SeekBy(SeekDirection::Forward, _) => {
                        handle_low_latency_mpv_action(&api_cb, h, &ended_cb, "seekForward", 0.0)
                    }
                    MediaControlEvent::Previous
                    | MediaControlEvent::Seek(SeekDirection::Backward)
                    | MediaControlEvent::SeekBy(SeekDirection::Backward, _) => {
                        handle_low_latency_mpv_action(&api_cb, h, &ended_cb, "seekBack", 0.0)
                    }
                    _ => {}
                }
            })
            .map(|handle| Arc::new(Mutex::new(handle)))
        };

        #[cfg(target_os = "linux")]
        let overlay_shared = LinuxOverlayShared::new();
        #[cfg(target_os = "linux")]
        let overlay_handle = {
            let app_cb = app.clone();
            let api_cb = api.clone();
            let handle_addr = handle as usize;
            let ended_cb = Arc::clone(&ended_flag);
            let shared_cb = Arc::clone(&overlay_shared);
            LinuxOverlayHandle::attach(
                (host_id, parent_id),
                (String::new(), None),
                handle,
                api.command_async,
                api.command,
                Arc::clone(&overlay_shared),
                Box::new(move |ev_type, val| {
                    if shared_cb.mpv_alive.load(Ordering::Relaxed) {
                        handle_low_latency_mpv_action(
                            &api_cb,
                            handle_addr as *mut c_void,
                            &ended_cb,
                            ev_type,
                            val,
                        );
                    }
                    let _ = app_cb.emit(
                        "player:ui_event",
                        PlayerUiEventPayload {
                            event_type: ev_type.to_string(),
                            value: val,
                        },
                    );
                }),
            )
            .ok()
        };

        #[cfg(target_os = "linux")]
        let has_overlay = overlay_handle.is_some();

        #[cfg(not(target_os = "linux"))]
        let has_overlay = true;
        #[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
        let has_overlay = {
            let _ = host_id;
            false
        };

        let stop_clone = Arc::clone(&stop_flag);
        let first_clone = first_frame_shown;
        let ended_clone = Arc::clone(&ended_flag);
        #[cfg(target_os = "linux")]
        let shared_loop = Arc::clone(&overlay_shared);
        let session_arc = Arc::clone(&self.session);

        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveSession {
            api: api.clone(),
            handle,
            surface,
            stop_flag,
            ended_flag,
            #[cfg(target_os = "linux")]
            overlay_shared,
            #[cfg(target_os = "linux")]
            overlay_handle,
            #[cfg(not(target_os = "android"))]
            media: media.as_ref().map(Arc::clone),
            event_thread: None,
        });

        observe_player_properties(&api, handle);

        let api_evt = api.clone();
        let handle_addr_evt = handle as usize;
        let upscale_plan = options.upscale;
        #[cfg(not(target_os = "android"))]
        let media_cb = media.clone();
        let evt_jh = std::thread::spawn(move || {
            const CONTINUOUS_EMIT_INTERVAL: std::time::Duration =
                std::time::Duration::from_millis(200);
            #[cfg(not(target_os = "android"))]
            let mut last_media_playing: Option<bool> = None;
            #[cfg(not(target_os = "android"))]
            let mut last_media_update: Option<std::time::Instant> = None;
            let mut cached = CachedPlayerState {
                position_secs: start_position(start_secs),
                ..Default::default()
            };
            let mut last_emit = std::time::Instant::now()
                .checked_sub(CONTINUOUS_EMIT_INTERVAL)
                .unwrap_or_else(std::time::Instant::now);
            let mut pending_continuous = false;
            let mut upscale_done = false;
            let mut prefill = LivePrefill::new(live_delay_secs, std::time::Instant::now());
            #[cfg(target_os = "windows")]
            let mut audio_watch = audio_output_watch::AudioOutputWatch::new();
            #[cfg(target_os = "windows")]
            let mut audio_follow = AudioFollow::new();

            while !stop_clone.load(Ordering::Relaxed) {
                let h_ptr = handle_addr_evt as *mut c_void;
                let wait_timeout = if pending_continuous {
                    let elapsed = last_emit.elapsed();
                    if elapsed >= CONTINUOUS_EMIT_INTERVAL {
                        0.0
                    } else {
                        (CONTINUOUS_EMIT_INTERVAL - elapsed)
                            .as_secs_f64()
                            .max(0.005)
                    }
                } else if prefill.is_active() {
                    // Live-bufferen fyldes op: vaagn jævnligt for at slippe
                    // afspilningen eller opgive, hvis cachen går i stå.
                    0.2
                } else {
                    // A finite timeout lets the event thread check for a new
                    // Windows default audio device while playback is idle.
                    #[cfg(target_os = "windows")]
                    {
                        0.25
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        -1.0
                    }
                };

                let mut dirty_discrete = false;
                let mut dirty_continuous = false;
                let mut tracks_dirty = false;
                let mut chapters_dirty = false;
                let mut first_wait = true;

                loop {
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }
                    let timeout = if first_wait {
                        first_wait = false;
                        wait_timeout
                    } else {
                        0.0
                    };
                    let ev_ptr = unsafe { (api_evt.wait_event)(h_ptr, timeout) };
                    if ev_ptr.is_null() {
                        break;
                    }
                    let ev = unsafe { &*ev_ptr };
                    if ev.event_id == MPV_EVENT_NONE {
                        break;
                    }
                    match ev.event_id {
                        MPV_EVENT_START_FILE => {
                            first_clone.store(false, Ordering::Relaxed);
                            ended_clone.store(false, Ordering::Relaxed);
                            dirty_discrete = true;
                        }
                        MPV_EVENT_PLAYBACK_RESTART => {
                            first_clone.store(true, Ordering::Relaxed);
                            dirty_discrete = true;
                        }
                        MPV_EVENT_END_FILE => {
                            ended_clone.store(true, Ordering::Relaxed);
                            dirty_discrete = true;
                        }
                        MPV_EVENT_COMMAND_REPLY => {
                            #[cfg(target_os = "linux")]
                            if (ev.reply_userdata >> 32) == OVERLAY_REPLY_TAG {
                                shared_loop.mark_overlay_done(ev.reply_userdata & 0xffff_ffff);
                            }
                        }
                        MPV_EVENT_PROPERTY_CHANGE => {
                            if !ev.data.is_null() {
                                let prop = unsafe { &*(ev.data as *const MpvEventProperty) };
                                let change = cached.apply_property_event(ev.reply_userdata, prop);
                                tracks_dirty |= change.tracks_dirty;
                                chapters_dirty |= change.chapters_dirty;
                                dirty_discrete |= change.discrete;
                                dirty_continuous |= change.continuous;
                                if ev.reply_userdata == PROP_VIDEO_H
                                    && let Some(plan) = upscale_plan
                                {
                                    apply_upscale_for_height(
                                        &api_evt,
                                        h_ptr,
                                        prop_event_i64(prop),
                                        plan,
                                        &mut upscale_done,
                                    );
                                    dirty_discrete = true;
                                }
                            }
                        }
                        MPV_EVENT_SHUTDOWN => {
                            stop_clone.store(true, Ordering::Relaxed);
                            break;
                        }
                        _ => {}
                    }
                }

                if stop_clone.load(Ordering::Relaxed) {
                    break;
                }

                if tracks_dirty {
                    cached.refresh_tracks(&api_evt, h_ptr);
                    dirty_discrete = true;
                }
                if chapters_dirty {
                    cached.refresh_chapters(&api_evt, h_ptr);
                    dirty_discrete = true;
                }

                #[cfg(target_os = "windows")]
                {
                    let now = std::time::Instant::now();
                    let action = audio_follow.tick(
                        now,
                        &get_prop_string(&api_evt, h_ptr, "aid"),
                        get_prop_string(&api_evt, h_ptr, "audio-device") == "auto",
                        audio_watch.poll().is_some(),
                    );
                    match action {
                        AudioFollowAction::None => {}
                        AudioFollowAction::Reload => {
                            crate::crash_log::note(
                                "player: ny standard-lydenhed - genstarter lydudgangen",
                            );
                            if let Err(error) = mpv_cmd_async(&api_evt, h_ptr, &["ao-reload"]) {
                                crate::crash_log::note(&format!(
                                    "player: ao-reload afvist: {error}"
                                ));
                            }
                        }
                        AudioFollowAction::Select(aid) => {
                            crate::crash_log::note(&format!(
                                "player: lydspor {aid} valgt igen efter skift af standard-lydenhed"
                            ));
                            let _ = mpv_set_prop_async(&api_evt, h_ptr, "aid", &aid);
                        }
                        AudioFollowAction::Retry(aid) => {
                            crate::crash_log::note(&format!(
                                "player: lyden mangler efter enhedsskift - prøver lydspor {aid} igen"
                            ));
                            let _ = mpv_set_prop_async(&api_evt, h_ptr, "aid", &aid);
                        }
                    }
                }

                if prefill.is_active() {
                    let now = std::time::Instant::now();
                    let ended = ended_clone.load(Ordering::Relaxed);
                    let action = prefill.tick(now, cached.demux_cache, ended);
                    // Et afvist pause-kald proeves igen ved naeste tick, saa
                    // afspilleren ikke kan blive staaende paa pausen.
                    match action {
                        LivePrefillAction::Wait => {}
                        LivePrefillAction::Release { .. } => {
                            match mpv_set_prop_async(&api_evt, h_ptr, "pause", "no") {
                                Ok(()) => {
                                    prefill.finish();
                                    crate::crash_log::note(&prefill.release_log(&action));
                                }
                                Err(error) => {
                                    if prefill.note_start_error() {
                                        crate::crash_log::note(&format!(
                                            "player: live-buffer kunne ikke starte afspilningen: {error} - proever igen"
                                        ));
                                    }
                                }
                            }
                            dirty_discrete = true;
                        }
                        LivePrefillAction::GiveUp { .. } => {
                            if prefill.note_start_error() {
                                crate::crash_log::note(&prefill.release_log(&action));
                            }
                            let unpaused = ended
                                || mpv_set_prop_async(&api_evt, h_ptr, "pause", "no").is_ok();
                            if unpaused {
                                prefill.finish();
                            }
                            dirty_discrete = true;
                        }
                    }
                }

                let should_emit = if dirty_discrete {
                    true
                } else if dirty_continuous || pending_continuous {
                    if last_emit.elapsed() >= CONTINUOUS_EMIT_INTERVAL {
                        true
                    } else {
                        pending_continuous = true;
                        false
                    }
                } else {
                    false
                };

                if should_emit {
                    last_emit = std::time::Instant::now();
                    pending_continuous = false;
                    let ff = first_clone.load(Ordering::Relaxed);
                    let ended = ended_clone.load(Ordering::Relaxed);
                    let mut payload = cached.build_payload(ff, ended);
                    if prefill.is_active() {
                        // Bufferen fyldes op foer start: vis indlaesning, ikke
                        // pause, saa knappen ikke staar som "afspil" i mellemtiden.
                        payload.paused = false;
                        payload.buffering = false;
                        payload.loading = true;
                    }
                    // The overlay only exists on Linux; skip the JS string on
                    // Windows/macOS where it would be built and thrown away.
                    #[cfg(target_os = "linux")]
                    let update_js = cached.build_update_js(&payload);

                    {
                        let guard = session_arc.lock().unwrap_or_else(|e| e.into_inner());
                        let Some(_sess) = guard.as_ref() else {
                            break;
                        };

                        #[cfg(target_os = "linux")]
                        {
                            _sess
                                .overlay_shared
                                .loading
                                .store(payload.loading, Ordering::Relaxed);
                            _sess
                                .overlay_shared
                                .paused
                                .store(payload.paused, Ordering::Relaxed);
                            if let Some(ref ov) = _sess.overlay_handle {
                                ov.push_update_js(update_js);
                            }
                        }

                    }

                    #[cfg(not(target_os = "android"))]
                    if let Some(ref media_arc) = media_cb {
                        let playing = !payload.paused && !payload.ended;
                        let changed = last_media_playing != Some(playing);
                        let due = last_media_update
                            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
                        if (changed || due)
                            && let Ok(mut media) = media_arc.lock()
                        {
                            media.set_playback(playing, payload.position_secs);
                            last_media_playing = Some(playing);
                            last_media_update = Some(std::time::Instant::now());
                        }
                    }

                    app.emit_player_state(payload);
                }
            }
        });
        if let Some(ref mut sess) = *self.session.lock().unwrap_or_else(|e| e.into_inner()) {
            sess.event_thread = Some(evt_jh);
        }

        Ok(has_overlay)
    }

    /// Opdaterer titel og undertitel i Windows' medieoverlay og mediemenu.
    pub fn set_media_metadata(&self, title: &str, artist: &str) {
        #[cfg(not(target_os = "android"))]
        {
            let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(sess) = guard.as_ref()
                && let Some(ref media_arc) = sess.media
                && let Ok(mut media) = media_arc.lock()
            {
                media.set_metadata(title, artist);
            }
        }
        #[cfg(target_os = "android")]
        let _ = (title, artist);
    }

    /// Gives keyboard focus back to the video surface (the main window hosts the video).
    pub fn focus_video(&self) {
        #[cfg(target_os = "windows")]
        if let Some(hwnd) = self.child_hwnd() {
            crate::ui_native::focus_hwnd(hwnd);
        }
    }

    /// Native window handle of the embedded video surface (child of the main window).
    pub fn child_hwnd(&self) -> Option<isize> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map(|sess| sess.surface.raw_id() as isize)
    }

    pub fn set_bounds(&self, x: i32, y: i32, w: u32, h: u32) {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(sess) = guard.as_ref() {
            sess.surface.set_bounds(x, y, w, h);
        }
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        if !paused && sess.ended_flag.load(Ordering::Relaxed) {
            let _ = mpv_cmd_async(&sess.api, sess.handle, &["seek", "0", "absolute"]);
            sess.ended_flag.store(false, Ordering::Relaxed);
        }
        mpv_set_prop_async(
            &sess.api,
            sess.handle,
            "pause",
            if paused { "yes" } else { "no" },
        )
    }

    // Player-metoderne herunder kaldes fra UI-traaden (Slint-kald og
    // medietaster). De bruger async-kommandoer, saa et langsomt seek eller en
    // travl mpv-kerne aldrig kan blokere vinduet.
    pub fn seek_absolute(&self, secs: f64) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let target = secs.max(0.0).to_string();
        mpv_cmd_async(&sess.api, sess.handle, &["seek", &target, "absolute+exact"])
    }

    pub fn set_volume(&self, vol: f64) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let v = vol.clamp(0.0, 200.0).to_string();
        mpv_set_prop_async(&sess.api, sess.handle, "volume", &v)
    }

    pub fn set_speed(&self, speed: f64) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let s = speed.clamp(0.25, 4.0).to_string();
        mpv_set_prop_async(&sess.api, sess.handle, "speed", &s)
    }

    pub fn set_audio_track(&self, aid: &str) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        mpv_set_prop_async(&sess.api, sess.handle, "aid", aid)
    }

    /// Audio output devices mpv can play to in this session, as `(name,
    /// label)`; the first entry is "auto" (the Windows default device).
    pub fn audio_outputs(&self) -> Vec<(String, String)> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = guard.as_ref() else {
            return Vec::new();
        };
        get_audio_device_list(&sess.api, sess.handle)
    }

    /// The audio output mpv uses now: "auto" (follows the Windows default
    /// device) or a device name from `audio_outputs` (empty without a
    /// session).
    pub fn audio_device(&self) -> String {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = guard.as_ref() else {
            return String::new();
        };
        get_prop_string(&sess.api, sess.handle, "audio-device")
    }

    /// Switches the audio output; mpv reopens its audio output on the new
    /// device. "auto" returns to following the Windows default device.
    pub fn set_audio_device(&self, device: &str) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        mpv_set_prop(&sess.api, sess.handle, "audio-device", device)
    }

    /// Switches how the picture fills the player window (see
    /// `apply_resize_mode`). Takes effect at once, also mid-playback.
    pub fn set_resize_mode(&self, mode: &str) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        apply_resize_mode(&sess.api, sess.handle, mode)
    }

    pub fn set_subtitle_track(&self, sid: &str) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        mpv_set_prop_async(&sess.api, sess.handle, "sid", sid)
    }

    pub fn add_subtitle_url(&self, url: &str) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let _ = mpv_set_prop_async(&sess.api, sess.handle, "sub-visibility", "yes");
        mpv_cmd_async(&sess.api, sess.handle, &["sub-add", url, "select"])
    }

    pub fn clear_external_subtitles(&self) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let _ = mpv_cmd_async(&sess.api, sess.handle, &["sub-remove"]);
        Ok(())
    }

    pub fn set_subtitle_visible(&self, visible: bool) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        mpv_set_prop_async(
            &sess.api,
            sess.handle,
            "sub-visibility",
            if visible { "yes" } else { "no" },
        )
    }

    pub fn set_subtitle_delay_ms(&self, delay_ms: i64) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let secs = (delay_ms as f64) / 1000.0;
        mpv_set_prop_async(&sess.api, sess.handle, "sub-delay", &format!("{secs:.3}"))
    }

    pub fn set_audio_delay_ms(&self, delay_ms: i64) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let secs = (delay_ms as f64) / 1000.0;
        mpv_set_prop_async(&sess.api, sess.handle, "audio-delay", &format!("{secs:.3}"))
    }

    pub fn apply_subtitle_style(&self, style: &SubtitleStylePayload) -> Result<(), String> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let sess = guard.as_ref().ok_or("No active player")?;
        let a = &sess.api;
        let h = sess.handle;

        let transparent_bg = style
            .background_color
            .to_ascii_lowercase()
            .starts_with("#00");
        let custom_ass_override = style.bold
            || !style.outline_enabled
            || !transparent_bg
            || !style.text_color.eq_ignore_ascii_case("#FFFFFFFF")
            || !style.outline_color.eq_ignore_ascii_case("#FF000000")
            || (style.font_size_sp - 20.0).abs() > 0.25
            || style
                .font_name
                .as_deref()
                .is_some_and(|n| !n.trim().is_empty());
        let _ = mpv_set_prop_async(
            a,
            h,
            "sub-ass-override",
            if custom_ass_override { "force" } else { "yes" },
        );
        let _ = mpv_set_prop_async(a, h, "sub-color", &style.text_color);
        let _ = mpv_set_prop_async(a, h, "sub-border-color", &style.outline_color);
        let _ = mpv_set_prop_async(a, h, "sub-back-color", &style.background_color);
        let border_style = if transparent_bg {
            "outline-and-shadow"
        } else {
            "background-box"
        };
        let _ = mpv_set_prop_async(a, h, "sub-border-style", border_style);
        let border_size = if style.outline_enabled { "2.2" } else { "0" };
        let _ = mpv_set_prop_async(a, h, "sub-border-size", border_size);
        let _ = mpv_set_prop_async(a, h, "sub-bold", if style.bold { "yes" } else { "no" });
        let mapped_size = (style.font_size_sp * 2.1).clamp(16.0, 96.0);
        let _ = mpv_set_prop_async(a, h, "sub-font-size", &format!("{mapped_size:.1}"));
        let pos = (100 - style.bottom_offset.clamp(0, 120) / 3).clamp(40, 100);
        let _ = mpv_set_prop_async(a, h, "sub-pos", &pos.to_string());
        if style.shadow_enabled {
            let alpha = ((style.shadow_opacity / 100.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let _ = mpv_set_prop_async(a, h, "sub-shadow-color", &format!("#{alpha:02X}000000"));
            let _ = mpv_set_prop_async(
                a,
                h,
                "sub-shadow-offset",
                &format!("{:.1}", style.shadow_size.clamp(0.0, 8.0)),
            );
        } else {
            let _ = mpv_set_prop_async(a, h, "sub-shadow-offset", "0");
        }
        if let Some(ref fname) = style.font_name
            && !fname.trim().is_empty()
        {
            let _ = mpv_set_prop_async(a, h, "sub-font", fname.trim());
        } else {
            let _ = mpv_set_prop_async(a, h, "sub-font", "JetBrains Sans");
        }
        Ok(())
    }

    pub fn stop(&self) {
        let taken = self.session.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(mut sess) = taken {
            sess.stop_flag.store(true, Ordering::SeqCst);
            #[cfg(not(target_os = "android"))]
            if let Some(ref media_arc) = sess.media
                && let Ok(mut media) = media_arc.lock()
            {
                media.clear();
            }
            #[cfg(target_os = "linux")]
            {
                sess.overlay_shared.mpv_alive.store(false, Ordering::SeqCst);
                let (dpy, xid) = sess.surface.hide_and_detach_for_cleanup();
                if let Some(ov) = sess.overlay_handle.take() {
                    ov.destroy();
                }
                unsafe {
                    (sess.api.wakeup)(sess.handle);
                }
                if let Some(jh) = sess.event_thread.take() {
                    let _ = jh.join();
                }
                unsafe {
                    (sess.api.terminate_destroy)(sess.handle);
                }
                schedule_x11_child_cleanup(dpy, xid);
            }
            #[cfg(not(target_os = "linux"))]
            {
                unsafe {
                    (sess.api.wakeup)(sess.handle);
                }
                if let Some(jh) = sess.event_thread.take() {
                    let _ = jh.join();
                }
                unsafe {
                    (sess.api.terminate_destroy)(sess.handle);
                }
                drop(sess.surface);
            }
            trim_process_heap();
        }
    }
}

fn handle_low_latency_mpv_action(
    api: &MpvApi,
    handle: *mut c_void,
    ended_flag: &AtomicBool,
    ev_type: &str,
    val: f64,
) {
    match ev_type {
        "setPlaybackState" | "setPlaybackStateQuiet" => {
            let should_play = val >= 0.5;
            if should_play && ended_flag.load(Ordering::Relaxed) {
                let _ = mpv_cmd_async(api, handle, &["seek", "0", "absolute"]);
                ended_flag.store(false, Ordering::Relaxed);
            }
            let _ = mpv_set_prop_async(api, handle, "pause", if should_play { "no" } else { "yes" });
        }
        "toggle" | "keyboardToggle" => {
            let paused = get_prop_flag(api, handle, "pause");
            if paused && ended_flag.load(Ordering::Relaxed) {
                let _ = mpv_cmd_async(api, handle, &["seek", "0", "absolute"]);
                ended_flag.store(false, Ordering::Relaxed);
            }
            let _ = mpv_set_prop_async(api, handle, "pause", if paused { "no" } else { "yes" });
        }
        "scrubFinish" => {
            let secs = (val / 1000.0).max(0.0);
            let _ = mpv_cmd_async(api, handle, &["seek", &format!("{secs:.3}"), "absolute+exact"]);
        }
        "seekBack" | "keyboardSeekBack" => {
            let _ = mpv_cmd_async(api, handle, &["seek", "-10", "relative"]);
        }
        "seekForward" | "keyboardSeekForward" => {
            let _ = mpv_cmd_async(api, handle, &["seek", "10", "relative"]);
        }
        "setPlaybackSpeed" => {
            let spd = val.clamp(0.25, 4.0);
            let _ = mpv_set_prop_async(api, handle, "speed", &format!("{spd:.2}"));
        }
        "volumeChange" | "volumeChangeTemporary" => {
            let vol = (val * 100.0).clamp(0.0, 200.0);
            let _ = mpv_set_prop_async(api, handle, "volume", &format!("{vol:.1}"));
        }
        "keyboardVolumeUp" => {
            let vol = (get_prop_double(api, handle, "volume") + 10.0).clamp(0.0, 200.0);
            let _ = mpv_set_prop_async(api, handle, "volume", &format!("{vol:.1}"));
        }
        "keyboardVolumeDown" => {
            let vol = (get_prop_double(api, handle, "volume") - 10.0).clamp(0.0, 200.0);
            let _ = mpv_set_prop_async(api, handle, "volume", &format!("{vol:.1}"));
        }
        "selectAudioTrack" => {
            let id = val.round() as i64;
            if id > 0 {
                let _ = mpv_set_prop_async(api, handle, "aid", &id.to_string());
            }
        }
        "subtitleVisibility" => {
            let _ = mpv_set_prop_async(
                api,
                handle,
                "sub-visibility",
                if val >= 0.5 { "yes" } else { "no" },
            );
        }
        _ => {}
    }
}

#[cfg(target_os = "linux")]
fn create_surface_for_linux(
    raw: RawWindowHandle,
    rect: ViewportRect,
) -> Result<platform_host::ChildSurface, String> {
    match raw {
        RawWindowHandle::Xlib(handle) => {
            platform_host::ChildSurface::create(handle.window, rect.x, rect.y, rect.w, rect.h)
        }
        RawWindowHandle::Xcb(handle) => platform_host::ChildSurface::create(
            u64::from(handle.window.get()),
            rect.x,
            rect.y,
            rect.w,
            rect.h,
        ),
        other => Err(format!(
            "Unsupported Linux window handle {other:?}; ensure GDK_BACKEND=x11"
        )),
    }
}

fn ensure_c_lc_numeric() {
    #[cfg(target_os = "linux")]
    unsafe {
        if let Ok(libc) = Library::new("libc.so.6")
            && let Ok(setlocale) = libc
                .get::<unsafe extern "C" fn(c_int, *const c_char) -> *const c_char>(b"setlocale\0")
        {
            // GTK initializes LC_NUMERIC from the user locale (e.g. de_DE.UTF-8), causing libmpv's mpv_create() to return NULL.
            const LC_NUMERIC: c_int = 1;
            setlocale(LC_NUMERIC, c"C".as_ptr().cast());
        }
    }
}

/// Start position given to mpv's `start` option. `CachedPlayerState` starts
/// from the same value, so payloads sent while a new file loads report where
/// playback begins instead of 0:00.
fn start_position(start_secs: Option<f64>) -> f64 {
    match start_secs {
        Some(secs) if secs > 2.0 => secs,
        _ => 0.0,
    }
}

fn create_and_init_mpv(
    api: &MpvApi,
    wid: &str,
    headers: Option<&HashMap<String, String>>,
    start_secs: Option<f64>,
    options: &crate::video_options::VideoOptions,
    live_delay_secs: u32,
) -> Result<*mut c_void, String> {
    ensure_c_lc_numeric();
    // Live-buffer: mpv starter paa pause, og cachen fyldes til det valgte
    // antal sekunder, foer afspilningen slippes (se prefill i play()).
    let start_paused = live_delay_secs > 0;

    #[cfg(target_os = "linux")]
    let base: &[(&str, &str, &str)] = &[
        ("gpu", "x11egl", "auto"),
        ("gpu", "x11vk", "nvdec-copy"),
        ("gpu", "x11", "auto"),
    ];
    #[cfg(target_os = "windows")]
    let base: &[(&str, &str, &str)] = &[
        ("gpu-next,gpu", "auto", "auto"),
        ("gpu", "d3d11", "d3d11va"),
        ("gpu", "win", "auto"),
    ];
    #[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
    let base: &[(&str, &str, &str)] = &[("gpu", "auto", "auto")];

    // Settings choices override the default chain: an explicit video output is
    // tried first, then the normal fallbacks. `hwdec` replaces the hardware
    // decoder of every attempt ("no" = off, "auto-safe" = safe mode).
    let mut attempts: Vec<(&str, &str, &str)> = Vec::new();
    let hwdec_override = options.hwdec.as_deref();
    if let Some(vo) = options.vo.as_deref() {
        attempts.push((vo, "auto", hwdec_override.unwrap_or("auto")));
    }
    for &(vo, gpu_ctx, hwdec) in base {
        attempts.push((vo, gpu_ctx, hwdec_override.unwrap_or(hwdec)));
    }

    let mut last_err = 0;
    for &(vo, gpu_ctx, hwdec) in &attempts {
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create returned null".into());
        }
        let _ = mpv_set_opt(api, handle, "wid", wid);
        let _ = mpv_set_opt(api, handle, "stop-screensaver", "yes");
        let _ = mpv_set_opt(api, handle, "osc", "no");
        let _ = mpv_set_opt(api, handle, "osd-level", "0");
        let _ = mpv_set_opt(api, handle, "input-default-bindings", "no");
        let _ = mpv_set_opt(api, handle, "input-vo-keyboard", "no");
        let _ = mpv_set_opt(api, handle, "input-cursor", "no");
        let _ = mpv_set_opt(api, handle, "cursor-autohide", "no");
        let _ = mpv_set_opt(api, handle, "keep-open", "yes");
        let _ = mpv_set_opt(api, handle, "idle", "yes");
        // Live-buffer: start paa pause, saa cachen kan fyldes op, foer
        // afspilningen slippes (se prefill i play()).
        if start_paused {
            let _ = mpv_set_opt(api, handle, "pause", "yes");
        }
        let _ = mpv_set_opt(api, handle, "vo", vo);
        let _ = mpv_set_opt(api, handle, "force-window", "immediate");
        let _ = mpv_set_opt(api, handle, "gpu-context", gpu_ctx);
        let _ = mpv_set_opt(api, handle, "hwdec", hwdec);
        let _ = mpv_set_opt(api, handle, "gpu-hwdec-interop", "auto");
        #[cfg(target_os = "windows")]
        if let Some(ref adapter) = options.gpu_adapter {
            let _ = mpv_set_opt(api, handle, "d3d11-adapter", adapter);
        }
        let _ = mpv_set_opt(api, handle, "vd-lavc-software-fallback", "yes");
        let _ = mpv_set_opt(api, handle, "vd-lavc-threads", "0");
        let _ = mpv_set_opt(api, handle, "force-seekable", "yes");
        let _ = mpv_set_opt(api, handle, "volume-max", "200");
        // Buffer-optionerne kommer fra VideoOptions (buffer_options), saa den
        // indlejrede og den eksterne afspiller altid faar de samme vaerdier:
        // frem-buffer og tilbage-buffer i hukommelsen (altid begraenset, saa RSS
        // ikke vokser paa lange streams), samt forudlaesning som baade
        // demuxer-readahead-secs (lokale filer) og cache-secs (netvaerk, hvor
        // cache-secs ellers overstyrer readahead-secs).
        // Netvaerks-optionerne giver desuden en doed forbindelse en fast frist,
        // og mpv genoptager korte afbrydelser selv. Et afvist option skrives i
        // crash.log i stedet for at forsvinde.
        // En live-kanal med live-buffer faar forudlaesningen sat til den
        // valgte forsinkelse i stedet for readahead_secs (se
        // live_buffer_options), saa cachen fyldes praecist til forsinkelsen.
        let mut player_options = if start_paused {
            options.live_buffer_options().to_vec()
        } else {
            options.buffer_options().to_vec()
        };
        player_options.push(("network-timeout", "20".to_string()));
        player_options.push((
            "stream-lavf-o",
            "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5".to_string(),
        ));
        for (key, value) in player_options {
            if let Err(error) = mpv_set_opt(api, handle, key, &value) {
                crate::crash_log::note(&format!(
                    "player: option {key}={value} afvist: {error}"
                ));
            }
        }
        let _ = mpv_set_opt(api, handle, "cache", "auto");
        let _ = mpv_set_opt(api, handle, "cache-on-disk", "no");
        let _ = mpv_set_opt(api, handle, "audio-buffer", "0.5");
        let _ = mpv_set_opt(api, handle, "sub-ass-override", "yes");
        let _ = mpv_set_opt(api, handle, "audio-channels", "auto");

        let start_pos = start_position(start_secs);
        if start_pos > 0.0 {
            let _ = mpv_set_opt(api, handle, "start", &format!("{start_pos:.1}"));
        }

        if let Some(hdrs) = headers {
            let fields = format_http_header_fields(hdrs);
            if !fields.is_empty() {
                let _ = mpv_set_opt_string_array(api, handle, "http-header-fields", &fields);
            }
        }

        if let Some(ref alang) = options.alang {
            let _ = mpv_set_opt(api, handle, "alang", alang);
        }
        if let Some(ref slang) = options.slang {
            let _ = mpv_set_opt(api, handle, "slang", slang);
        }

        for &(key, value) in &options.options {
            if let Err(error) = mpv_set_opt(api, handle, key, value) {
                unsafe { (api.terminate_destroy)(handle) };
                return Err(error);
            }
        }
        if let Some(path) = &options.config {
            let filename =
                CString::new(path.to_string_lossy().as_bytes()).expect("filesystem path");
            if unsafe { (api.load_config)(handle, filename.as_ptr()) } < 0 {
                unsafe { (api.terminate_destroy)(handle) };
                return Err("Failed to load mpv configuration".into());
            }
        }
        let rc = unsafe { (api.initialize)(handle) };
        if rc >= 0 {
            let live_note = if start_paused {
                format!(" (live-buffer {live_delay_secs}s)")
            } else {
                String::new()
            };
            crate::crash_log::note(&format!(
                "player: mpv klar (vo={vo}, hwdec={hwdec}): buffer {}MiB frem/{}MiB tilbage, forudlæsning {}s{live_note}",
                options.cache_mb,
                options.demuxer_max_back_mb(),
                options.readahead_secs,
            ));
            return Ok(handle);
        }
        last_err = rc;
        unsafe { (api.terminate_destroy)(handle) };
    }
    Err(format!("mpv_initialize failed (error {last_err})"))
}

pub fn format_http_header_fields(headers: &HashMap<String, String>) -> Vec<String> {
    let mut fields: Vec<String> = headers
        .iter()
        .filter_map(|(k, v)| {
            let clean_k = k.replace(['\r', '\n'], "");
            let clean_k = clean_k.trim();
            if clean_k.is_empty() || clean_k.eq_ignore_ascii_case("range") {
                return None;
            }
            let clean_v = v.replace(['\r', '\n'], "");
            let clean_v = clean_v.trim();
            Some(format!("{clean_k}: {clean_v}"))
        })
        .collect();
    fields.sort();
    fields
}

pub fn format_external_mpv_header_fields(headers: &HashMap<String, String>) -> Option<String> {
    let fields = format_http_header_fields(headers);
    if fields.is_empty() {
        return None;
    }
    let escaped: Vec<String> = fields
        .into_iter()
        .map(|entry| entry.replace('\\', "\\\\").replace(',', "\\,"))
        .collect();
    Some(escaped.join(","))
}

fn mpv_set_opt(api: &MpvApi, handle: *mut c_void, k: &str, v: &str) -> Result<(), String> {
    let ck = CString::new(k).map_err(|e| e.to_string())?;
    let cv = CString::new(v).map_err(|e| e.to_string())?;
    let rc = unsafe { (api.set_option_string)(handle, ck.as_ptr(), cv.as_ptr()) };
    if rc < 0 {
        Err(format!("mpv_set_option_string({k}) failed: {rc}"))
    } else {
        Ok(())
    }
}

fn mpv_set_opt_string_array(
    api: &MpvApi,
    handle: *mut c_void,
    k: &str,
    items: &[String],
) -> Result<(), String> {
    let ck = CString::new(k).map_err(|e| e.to_string())?;
    let c_items: Vec<CString> = items
        .iter()
        .map(|s| CString::new(s.as_str()).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let mut nodes: Vec<MpvNode> = c_items
        .iter()
        .map(|cs| MpvNode {
            u: MpvNodeValue {
                string: cs.as_ptr(),
            },
            format: MPV_FORMAT_STRING,
        })
        .collect();
    let mut node_list = MpvNodeList {
        num: nodes.len() as c_int,
        values: nodes.as_mut_ptr(),
        keys: std::ptr::null_mut(),
    };
    let mut root = MpvNode {
        u: MpvNodeValue {
            list: &mut node_list,
        },
        format: MPV_FORMAT_NODE_ARRAY,
    };
    let rc = unsafe {
        (api.set_option)(
            handle,
            ck.as_ptr(),
            MPV_FORMAT_NODE,
            (&mut root as *mut MpvNode).cast(),
        )
    };
    if rc < 0 {
        Err(format!("mpv_set_option({k}) failed: {rc}"))
    } else {
        Ok(())
    }
}

/// Sources at this height or higher already have enough detail: `scale`/`cscale`
/// on them only cost GPU and CPU without recovering anything.
const UPSCALE_MAX_SOURCE_HEIGHT: i64 = 1080;

#[derive(Debug, PartialEq, Eq)]
enum UpscaleDecision {
    /// The height is not known yet (property zero before the first frame).
    Wait,
    /// Source 1080p or higher: applying the filter would only cost GPU/CPU.
    Skip,
    Apply,
}

fn upscale_decision(height: i64) -> UpscaleDecision {
    if height <= 0 {
        UpscaleDecision::Wait
    } else if height >= UPSCALE_MAX_SOURCE_HEIGHT {
        UpscaleDecision::Skip
    } else {
        UpscaleDecision::Apply
    }
}

/// Applies the upscaler when the real height of the source is known — never before.
fn apply_upscale_for_height(
    api: &MpvApi,
    handle: *mut c_void,
    height: i64,
    plan: crate::video_options::UpscalePlan,
    done: &mut bool,
) {
    if *done {
        return;
    }
    match upscale_decision(height) {
        UpscaleDecision::Wait => return,
        UpscaleDecision::Skip => {
            *done = true;
            eprintln!("[upscale] ignorado: fonte {height}p (limite {UPSCALE_MAX_SOURCE_HEIGHT}p)");
            return;
        }
        UpscaleDecision::Apply => *done = true,
    }
    let mut applied = true;
    for (key, value) in [
        ("scale", plan.scaler),
        ("cscale", plan.scaler),
        ("sigmoid-upscaling", "yes"),
    ] {
        if let Err(error) = mpv_set_prop(api, handle, key, value) {
            applied = false;
            eprintln!("[upscale] failed to set {key}: {error}");
        }
    }
    if applied {
        eprintln!(
            "[upscale] {} em {height}p (VO {})",
            plan.scaler,
            get_prop_string(api, handle, "current-vo")
        );
    }
}

fn mpv_set_prop(api: &MpvApi, handle: *mut c_void, k: &str, v: &str) -> Result<(), String> {
    let ck = CString::new(k).map_err(|e| e.to_string())?;
    let cv = CString::new(v).map_err(|e| e.to_string())?;
    let rc = unsafe { (api.set_property_string)(handle, ck.as_ptr(), cv.as_ptr()) };
    if rc < 0 {
        Err(format!("mpv_set_property_string({k}) failed: {rc}"))
    } else {
        Ok(())
    }
}

fn mpv_cmd(api: &MpvApi, handle: *mut c_void, args: &[&str]) -> Result<(), String> {
    let c_args: Vec<CString> = args
        .iter()
        .map(|s| CString::new(*s).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let mut ptrs: Vec<*const c_char> = c_args.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    let rc = unsafe { (api.command)(handle, ptrs.as_ptr()) };
    if rc < 0 {
        Err(format!("mpv_command({args:?}) failed: {rc}"))
    } else {
        Ok(())
    }
}

/// Non-blocking command for calls from the UI thread: mpv copies the arguments
/// and runs the command on its own core thread, so a slow seek on a network
/// stream cannot stall the window.
fn mpv_cmd_async(api: &MpvApi, handle: *mut c_void, args: &[&str]) -> Result<(), String> {
    let c_args: Vec<CString> = args
        .iter()
        .map(|s| CString::new(*s).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let mut ptrs: Vec<*const c_char> = c_args.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    let rc = unsafe { (api.command_async)(handle, 0, ptrs.as_ptr()) };
    if rc < 0 {
        Err(format!("mpv_command_async({args:?}) failed: {rc}"))
    } else {
        Ok(())
    }
}

/// Sets an mpv property through the async command queue (`set` command).
fn mpv_set_prop_async(api: &MpvApi, handle: *mut c_void, k: &str, v: &str) -> Result<(), String> {
    mpv_cmd_async(api, handle, &["set", k, v])
}

fn get_prop_double(api: &MpvApi, handle: *mut c_void, name: &str) -> f64 {
    let Ok(cname) = CString::new(name) else {
        return 0.0;
    };
    let mut val: c_double = 0.0;
    let rc = unsafe {
        (api.get_property)(
            handle,
            cname.as_ptr(),
            MPV_FORMAT_DOUBLE,
            (&mut val as *mut c_double).cast(),
        )
    };
    if rc >= 0 && val.is_finite() { val } else { 0.0 }
}

fn get_prop_flag(api: &MpvApi, handle: *mut c_void, name: &str) -> bool {
    let Ok(cname) = CString::new(name) else {
        return false;
    };
    let mut val: c_int = 0;
    let rc = unsafe {
        (api.get_property)(
            handle,
            cname.as_ptr(),
            MPV_FORMAT_FLAG,
            (&mut val as *mut c_int).cast(),
        )
    };
    rc >= 0 && val != 0
}

fn get_prop_i64(api: &MpvApi, handle: *mut c_void, name: &str) -> i64 {
    let Ok(cname) = CString::new(name) else {
        return 0;
    };
    let mut val: i64 = 0;
    let rc = unsafe {
        (api.get_property)(
            handle,
            cname.as_ptr(),
            MPV_FORMAT_INT64,
            (&mut val as *mut i64).cast(),
        )
    };
    if rc >= 0 { val } else { 0 }
}

fn get_prop_string(api: &MpvApi, handle: *mut c_void, name: &str) -> String {
    let Ok(cname) = CString::new(name) else {
        return String::new();
    };
    let mut ptr: *mut c_char = std::ptr::null_mut();
    let rc = unsafe {
        (api.get_property)(
            handle,
            cname.as_ptr(),
            MPV_FORMAT_STRING,
            (&mut ptr as *mut *mut c_char).cast(),
        )
    };
    if rc >= 0 && !ptr.is_null() {
        let out = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        unsafe { (api.free)(ptr.cast()) };
        out
    } else {
        String::new()
    }
}

/// Parses mpv's `audio-device-list` (a node property, so mpv returns it as
/// JSON in string form) into `(name, label)` pairs. The internal "auto"
/// entry (Windows default) and real playback devices (`backend/device`, for
/// example `wasapi/{guid}`) are kept; other entries such as `openal` are
/// dropped.
fn parse_audio_device_list(raw: &str) -> Vec<(String, String)> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(raw)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if name.is_empty() || (name != "auto" && !name.contains('/')) {
            continue;
        }
        let desc = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let label = if desc.is_empty() { name } else { desc };
        out.push((name.to_string(), label.to_string()));
    }
    out
}

fn get_audio_device_list(api: &MpvApi, handle: *mut c_void) -> Vec<(String, String)> {
    parse_audio_device_list(&get_prop_string(api, handle, "audio-device-list"))
}

fn format_track_label(title: &str, lang: &str, codec: &str, ch: &str, idx: usize) -> String {
    let base = if !title.trim().is_empty() {
        title.trim().to_string()
    } else if !lang.trim().is_empty() {
        lang.trim().to_string()
    } else {
        format!("Faixa {}", idx + 1)
    };
    let extra: Vec<&str> = [ch.trim(), codec.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if extra.is_empty() {
        base
    } else {
        format!("{base} ({})", extra.join(", "))
    }
}

const PROP_TRACK_LIST: u64 = 1;
const PROP_AID: u64 = 2;
const PROP_SID: u64 = 3;
const PROP_CHAPTER_COUNT: u64 = 4;
const PROP_DURATION: u64 = 5;
const PROP_TIME_POS: u64 = 6;
const PROP_DEMUXER_CACHE_TIME: u64 = 7;
const PROP_PAUSE: u64 = 8;
const PROP_EOF_REACHED: u64 = 9;
const PROP_PAUSED_FOR_CACHE: u64 = 10;
const PROP_CORE_IDLE: u64 = 11;
const PROP_VOLUME: u64 = 12;
const PROP_SPEED: u64 = 13;
const PROP_VIDEO_W: u64 = 14;
const PROP_VIDEO_H: u64 = 15;
const PROP_VIDEO_FORMAT: u64 = 16;
const PROP_HWDEC_CURRENT: u64 = 17;
const PROP_AUDIO_CODEC: u64 = 18;
const PROP_AUDIO_CHANNELS: u64 = 19;
const PROP_SECONDARY_SID: u64 = 20;
const PROP_SECONDARY_SUB_TEXT: u64 = 21;
const PROP_SECONDARY_SUB_START: u64 = 22;

fn observe_player_properties(api: &MpvApi, handle: *mut c_void) {
    let observed: &[(u64, &str, c_int)] = &[
        (PROP_TRACK_LIST, "track-list", MPV_FORMAT_NONE),
        (PROP_AID, "aid", MPV_FORMAT_NONE),
        (PROP_SID, "sid", MPV_FORMAT_NONE),
        (PROP_CHAPTER_COUNT, "chapter-list/count", MPV_FORMAT_INT64),
        (PROP_DURATION, "duration", MPV_FORMAT_DOUBLE),
        (PROP_TIME_POS, "time-pos", MPV_FORMAT_DOUBLE),
        (
            PROP_DEMUXER_CACHE_TIME,
            "demuxer-cache-time",
            MPV_FORMAT_DOUBLE,
        ),
        (PROP_PAUSE, "pause", MPV_FORMAT_FLAG),
        (PROP_EOF_REACHED, "eof-reached", MPV_FORMAT_FLAG),
        (PROP_PAUSED_FOR_CACHE, "paused-for-cache", MPV_FORMAT_FLAG),
        (PROP_CORE_IDLE, "core-idle", MPV_FORMAT_FLAG),
        (PROP_VOLUME, "volume", MPV_FORMAT_DOUBLE),
        (PROP_SPEED, "speed", MPV_FORMAT_DOUBLE),
        (PROP_VIDEO_W, "video-params/w", MPV_FORMAT_INT64),
        (PROP_VIDEO_H, "video-params/h", MPV_FORMAT_INT64),
        (PROP_VIDEO_FORMAT, "video-format", MPV_FORMAT_STRING),
        (PROP_HWDEC_CURRENT, "hwdec-current", MPV_FORMAT_STRING),
        (PROP_AUDIO_CODEC, "audio-codec-name", MPV_FORMAT_STRING),
        (
            PROP_AUDIO_CHANNELS,
            "audio-params/channels",
            MPV_FORMAT_STRING,
        ),
        (PROP_SECONDARY_SID, "secondary-sid", MPV_FORMAT_INT64),
        (
            PROP_SECONDARY_SUB_TEXT,
            "secondary-sub-text",
            MPV_FORMAT_STRING,
        ),
        (
            PROP_SECONDARY_SUB_START,
            "secondary-sub-start",
            MPV_FORMAT_DOUBLE,
        ),
    ];

    for &(tag, name, fmt) in observed {
        if let Ok(cname) = CString::new(name) {
            unsafe {
                (api.observe_property)(handle, tag, cname.as_ptr(), fmt);
            }
        }
    }
}

#[derive(Default)]
struct PropertyChangeFlags {
    tracks_dirty: bool,
    chapters_dirty: bool,
    discrete: bool,
    continuous: bool,
}

fn prop_event_double_opt(prop: &MpvEventProperty) -> Option<f64> {
    if prop.format == MPV_FORMAT_DOUBLE && !prop.data.is_null() {
        let val = unsafe { *(prop.data as *const c_double) };
        val.is_finite().then_some(val)
    } else {
        None
    }
}

fn prop_event_double(prop: &MpvEventProperty) -> f64 {
    prop_event_double_opt(prop).unwrap_or(0.0)
}

fn prop_event_flag(prop: &MpvEventProperty) -> bool {
    if prop.format == MPV_FORMAT_FLAG && !prop.data.is_null() {
        unsafe { *(prop.data as *const c_int) != 0 }
    } else {
        false
    }
}

fn prop_event_i64(prop: &MpvEventProperty) -> i64 {
    if prop.format == MPV_FORMAT_INT64 && !prop.data.is_null() {
        unsafe { *(prop.data as *const i64) }
    } else {
        0
    }
}

fn prop_event_string(prop: &MpvEventProperty) -> String {
    if prop.format == MPV_FORMAT_STRING && !prop.data.is_null() {
        let ptr = unsafe { *(prop.data as *const *const c_char) };
        if !ptr.is_null() {
            return unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        }
    }
    String::new()
}

struct CachedPlayerState {
    audio_tracks: Vec<MediaTrack>,
    subtitle_tracks: Vec<MediaTrack>,
    overlay_audio: Vec<OverlayTrack>,
    overlay_subs: Vec<OverlayTrack>,
    chapters: Vec<SkipChapter>,
    duration_secs: f64,
    position_secs: f64,
    demux_cache: f64,
    paused: bool,
    eof_reached: bool,
    paused_for_cache: bool,
    core_idle: bool,
    volume: f64,
    speed: f64,
    media_info: PlayerMediaInfo,
    reference_id: i64,
    reference_text: String,
    reference_start_secs: f64,
}

impl Default for CachedPlayerState {
    fn default() -> Self {
        Self {
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            overlay_audio: Vec::new(),
            overlay_subs: Vec::new(),
            chapters: Vec::new(),
            duration_secs: 0.0,
            position_secs: 0.0,
            demux_cache: 0.0,
            paused: false,
            eof_reached: false,
            paused_for_cache: false,
            core_idle: false,
            volume: 100.0,
            speed: 1.0,
            media_info: PlayerMediaInfo {
                width: 0,
                height: 0,
                video_codec: String::new(),
                hwdec: String::new(),
                audio_codec: String::new(),
                audio_channels: String::new(),
            },
            reference_id: 0,
            reference_text: String::new(),
            reference_start_secs: 0.0,
        }
    }
}

impl CachedPlayerState {
    fn apply_property_event(
        &mut self,
        userdata: u64,
        prop: &MpvEventProperty,
    ) -> PropertyChangeFlags {
        let mut flags = PropertyChangeFlags::default();
        match userdata {
            PROP_TRACK_LIST | PROP_AID | PROP_SID => {
                flags.tracks_dirty = true;
            }
            PROP_CHAPTER_COUNT => {
                flags.chapters_dirty = true;
            }
            PROP_DURATION => {
                self.duration_secs = prop_event_double(prop);
                flags.discrete = true;
            }
            PROP_TIME_POS => {
                // An unavailable time-pos (no file open yet) must not reset
                // the position playback starts from to 0.0.
                if let Some(secs) = prop_event_double_opt(prop) {
                    self.position_secs = secs;
                }
                flags.continuous = true;
            }
            PROP_DEMUXER_CACHE_TIME => {
                self.demux_cache = prop_event_double(prop);
                flags.continuous = true;
            }
            PROP_PAUSE => {
                self.paused = prop_event_flag(prop);
                flags.discrete = true;
            }
            PROP_EOF_REACHED => {
                self.eof_reached = prop_event_flag(prop);
                flags.discrete = true;
            }
            PROP_PAUSED_FOR_CACHE => {
                self.paused_for_cache = prop_event_flag(prop);
                flags.discrete = true;
            }
            PROP_CORE_IDLE => {
                self.core_idle = prop_event_flag(prop);
                flags.discrete = true;
            }
            PROP_VOLUME => {
                self.volume = prop_event_double(prop).clamp(0.0, 200.0);
                flags.discrete = true;
            }
            PROP_SPEED => {
                self.speed = prop_event_double(prop);
                flags.discrete = true;
            }
            PROP_VIDEO_W => {
                self.media_info.width = prop_event_i64(prop);
                flags.discrete = true;
            }
            PROP_VIDEO_H => {
                self.media_info.height = prop_event_i64(prop);
                flags.discrete = true;
            }
            PROP_VIDEO_FORMAT => {
                self.media_info.video_codec = prop_event_string(prop);
                flags.discrete = true;
            }
            PROP_HWDEC_CURRENT => {
                self.media_info.hwdec = prop_event_string(prop);
                flags.discrete = true;
            }
            PROP_AUDIO_CODEC => {
                self.media_info.audio_codec = prop_event_string(prop);
                flags.discrete = true;
            }
            PROP_AUDIO_CHANNELS => {
                self.media_info.audio_channels = prop_event_string(prop);
                flags.discrete = true;
            }
            PROP_SECONDARY_SID => {
                self.reference_id = prop_event_i64(prop);
                flags.discrete = true;
            }
            PROP_SECONDARY_SUB_TEXT => {
                self.reference_text = prop_event_string(prop);
                flags.discrete = true;
            }
            PROP_SECONDARY_SUB_START => {
                self.reference_start_secs = prop_event_double(prop);
                flags.discrete = true;
            }
            _ => {}
        }
        flags
    }

    fn refresh_tracks(&mut self, api: &MpvApi, handle: *mut c_void) {
        let count = get_prop_i64(api, handle, "track-list/count").clamp(0, 64);
        self.audio_tracks.clear();
        self.subtitle_tracks.clear();
        self.overlay_audio.clear();
        self.overlay_subs.clear();

        for i in 0..count {
            let t_type = get_prop_string(api, handle, &format!("track-list/{i}/type"));
            if t_type != "audio" && t_type != "sub" {
                continue;
            }
            let id = get_prop_i64(api, handle, &format!("track-list/{i}/id"));
            let title = get_prop_string(api, handle, &format!("track-list/{i}/title"));
            let lang = get_prop_string(api, handle, &format!("track-list/{i}/lang"));
            let codec = get_prop_string(api, handle, &format!("track-list/{i}/codec"));
            let channels = get_prop_string(api, handle, &format!("track-list/{i}/demux-channels"));
            let selected = get_prop_flag(api, handle, &format!("track-list/{i}/selected"));
            let forced = get_prop_flag(api, handle, &format!("track-list/{i}/forced"));

            let track = MediaTrack {
                external: get_prop_flag(api, handle, &format!("track-list/{i}/external")),
                id,
                track_type: t_type.clone(),
                title: title.clone(),
                lang: lang.clone(),
                codec: codec.clone(),
                channels: channels.clone(),
                selected,
                forced,
            };
            if t_type == "audio" {
                let idx = self.audio_tracks.len();
                self.overlay_audio.push(OverlayTrack {
                    index: idx,
                    id: id.to_string(),
                    label: format_track_label(&title, &lang, &codec, &channels, idx),
                    language: lang,
                    selected,
                    forced,
                });
                self.audio_tracks.push(track);
            } else {
                let idx = self.subtitle_tracks.len();
                self.overlay_subs.push(OverlayTrack {
                    index: idx,
                    id: id.to_string(),
                    label: format_track_label(&title, &lang, &codec, "", idx),
                    language: lang,
                    selected,
                    forced,
                });
                self.subtitle_tracks.push(track);
            }
        }
    }

    fn refresh_chapters(&mut self, api: &MpvApi, handle: *mut c_void) {
        let chap_count = get_prop_i64(api, handle, "chapter-list/count").clamp(0, 128);
        self.chapters.clear();
        for i in 0..chap_count {
            let start_s = get_prop_double(api, handle, &format!("chapter-list/{i}/time"));
            let title = get_prop_string(api, handle, &format!("chapter-list/{i}/title"));
            self.chapters.push(SkipChapter {
                start_ms: (start_s * 1000.0).round() as i64,
                end_ms: None,
                title,
            });
        }
    }

    fn build_payload(
        &self,
        first_frame_shown: bool,
        ended_flag: bool,
    ) -> PlayerStatePayload {
        let buffered_secs = self.demux_cache.max(self.position_secs).max(0.0);
        let ended = ended_flag || self.eof_reached;
        let loading = !first_frame_shown
            || self.paused_for_cache
            || (self.core_idle && !self.paused && !ended && self.duration_secs <= 0.0);
        PlayerStatePayload {
            active: true,
            paused: self.paused,
            buffering: self.paused_for_cache,
            loading,
            ended,
            position_secs: self.position_secs,
            duration_secs: self.duration_secs,
            buffered_secs,
            volume: self.volume,
            speed: self.speed,
            audio_tracks: self.audio_tracks.clone(),
            subtitle_tracks: self.subtitle_tracks.clone(),
            reference_id: self.reference_id,
            reference_text: self.reference_text.clone(),
            reference_start_secs: self.reference_start_secs,
            chapters: self.chapters.clone(),
            media_info: self.media_info.clone(),
        }
    }

    /// JS update for the Linux overlay window. The embedded Windows/macOS
    /// player draws nothing there, so the event loop does not call this there.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn build_update_js(&self, payload: &PlayerStatePayload) -> String {
        let volume_level = (payload.volume / 100.0).clamp(0.0, 2.0);
        let audio_json = serde_json::to_string(&self.overlay_audio).unwrap_or_else(|_| "[]".into());
        let sub_json = serde_json::to_string(&self.overlay_subs).unwrap_or_else(|_| "[]".into());
        format!(
            "window.playerUpdate&&window.playerUpdate({{duration:{:.3},position:{:.3},bufferedPosition:{:.3},volumeLevel:{volume_level:.3},paused:{},loading:{},audioTracks:{audio_json},subtitleTracks:{sub_json}}})",
            payload.duration_secs,
            payload.position_secs,
            payload.buffered_secs,
            payload.paused,
            payload.loading,
        )
    }
}

#[cfg(test)]
mod player_tests {
    use super::{UpscaleDecision, upscale_decision};
    use super::{normalize_resize_mode, resize_mode_props};

    #[test]
    fn resize_modes_map_to_mpv_keepaspect_and_panscan() {
        assert_eq!(resize_mode_props("fit"), ("yes", "0.0"));
        assert_eq!(resize_mode_props("fill"), ("yes", "1.0"));
        assert_eq!(resize_mode_props("zoom"), ("yes", "0.5"));
        assert_eq!(resize_mode_props("stretch"), ("no", "0.0"));
        assert_eq!(resize_mode_props("bogus"), ("yes", "0.0"));
        assert_eq!(normalize_resize_mode(" Fill "), "fill");
        assert_eq!(normalize_resize_mode("ZOOM"), "zoom");
        assert_eq!(normalize_resize_mode("stretch"), "stretch");
        assert_eq!(normalize_resize_mode(""), "fit");
        assert_eq!(normalize_resize_mode("old-value"), "fit");
    }

    #[test]
    fn upscale_only_applies_below_1080_lines() {
        assert_eq!(upscale_decision(0), UpscaleDecision::Wait);
        assert_eq!(upscale_decision(360), UpscaleDecision::Apply);
        assert_eq!(upscale_decision(720), UpscaleDecision::Apply);
        assert_eq!(upscale_decision(1079), UpscaleDecision::Apply);
        assert_eq!(upscale_decision(1080), UpscaleDecision::Skip);
        assert_eq!(upscale_decision(2160), UpscaleDecision::Skip);
    }
    use super::{
        CachedPlayerState, MPV_FORMAT_DOUBLE, MPV_FORMAT_NONE, MpvEventProperty, MpvNode,
        MpvNodeList, PROP_TIME_POS, format_external_mpv_header_fields,
        format_http_header_fields, start_position,
    };
    use std::collections::HashMap;
    use std::ffi::c_void;

    #[test]
    fn filters_range_and_preserves_commas_and_backslashes_for_node_array() {
        let mut headers = HashMap::new();
        headers.insert("Range".to_string(), "bytes=0-1024".to_string());
        headers.insert("range".to_string(), "bytes=512-".to_string());
        headers.insert("User-Agent".to_string(), "Mozilla/5.0 (Win64, x64)\\v1".to_string());
        headers.insert("Cookie".to_string(), "a=1,2; b=x\\y\r\n".to_string());
        headers.insert("   ".to_string(), "ignored".to_string());

        let fields = format_http_header_fields(&headers);
        assert_eq!(
            fields,
            vec![
                "Cookie: a=1,2; b=x\\y".to_string(),
                "User-Agent: Mozilla/5.0 (Win64, x64)\\v1".to_string(),
            ]
        );
    }

    #[test]
    fn external_header_fields_strip_range_and_escape_cli_delimiters() {
        let mut headers = HashMap::new();
        headers.insert("RANGE".to_string(), "bytes=0-1".to_string());
        assert_eq!(format_external_mpv_header_fields(&headers), None);

        headers.insert("Referer".to_string(), "https://ex.com/a,b\\c".to_string());
        assert_eq!(
            format_external_mpv_header_fields(&headers).as_deref(),
            Some("Referer: https://ex.com/a\\,b\\\\c")
        );
    }

    #[test]
    fn bundled_libmpv_accepts_buffer_and_network_options() {
        // Springes over, hvis DLL'en ikke ligger i workspace (fx CI uden libmpv).
        let dll =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libs/libmpv-2.dll");
        if !dll.exists() {
            return;
        }
        let lib = unsafe { libloading::Library::new(&dll) }.expect("load libmpv");
        unsafe {
            type CreateFn = unsafe extern "C" fn() -> *mut std::os::raw::c_void;
            type SetOptFn = unsafe extern "C" fn(
                *mut std::os::raw::c_void,
                *const std::os::raw::c_char,
                *const std::os::raw::c_char,
            ) -> std::os::raw::c_int;
            type DestroyFn = unsafe extern "C" fn(*mut std::os::raw::c_void);
            let create: libloading::Symbol<CreateFn> = lib.get(b"mpv_create\0").unwrap();
            let set_opt: libloading::Symbol<SetOptFn> =
                lib.get(b"mpv_set_option_string\0").unwrap();
            let destroy: libloading::Symbol<DestroyFn> =
                lib.get(b"mpv_terminate_destroy\0").unwrap();
            let handle = create();
            assert!(!handle.is_null());
            // Stoerste buffer og forudlaesning fra Indstillinger (4K-remux).
            let expected: [(&str, &str); 11] = [
                ("demuxer-max-bytes", "768MiB"),
                ("demuxer-max-back-bytes", "128MiB"),
                ("demuxer-readahead-secs", "60"),
                ("cache-secs", "60"),
                ("network-timeout", "20"),
                (
                    "stream-lavf-o",
                    "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
                ),
                // New video settings from Indstillinger → Video.
                ("target-colorspace-hint", "yes"),
                ("audio-normalize-downmix", "yes"),
                ("audio-channels", "stereo"),
                ("hwdec", "no"),
                ("hwdec", "auto-safe"),
            ];
            for (key, value) in expected {
                let ck = std::ffi::CString::new(key).unwrap();
                let cv = std::ffi::CString::new(value).unwrap();
                let rc = set_opt(handle, ck.as_ptr(), cv.as_ptr());
                assert!(rc >= 0, "libmpv rejected {key}={value} (rc {rc})");
            }
            destroy(handle);
        }
    }

    #[test]
    fn mpv_node_layout_matches_c_abi() {
        assert_eq!(std::mem::size_of::<MpvNode>(), 16);
        assert_eq!(std::mem::align_of::<MpvNode>(), 8);
        assert!(std::mem::size_of::<MpvNodeList>() >= 24);
    }

    #[test]
    fn cached_player_state_computes_loading_ended_and_buffer() {
        let mut state = CachedPlayerState {
            duration_secs: 120.0,
            position_secs: 30.0,
            demux_cache: 45.0,
            volume: 150.0,
            ..Default::default()
        };

        let payload = state.build_payload(true, false);
        assert!(!payload.loading);
        assert!(!payload.ended);
        assert_eq!(payload.buffered_secs, 45.0);
        let js = state.build_update_js(&payload);
        assert!(js.contains("volumeLevel:1.500"));
        assert!(js.contains("position:30.000"));

        state.paused_for_cache = true;
        let buffering_payload = state.build_payload(true, false);
        assert!(buffering_payload.loading);
        assert!(buffering_payload.buffering);
    }

    #[test]
    fn loading_player_state_keeps_the_start_position_until_mpv_reports_one() {
        // The state starts from the `start` seek mpv gets, so a payload sent
        // before the new file has its first frame reports the start position
        // to every consumer (bar, SMTC, overlay).
        assert_eq!(start_position(Some(2248.9)), 2248.9);
        assert_eq!(start_position(Some(2.0)), 0.0);
        assert_eq!(start_position(None), 0.0);
        let mut state = CachedPlayerState {
            position_secs: start_position(Some(2248.9)),
            ..Default::default()
        };
        let payload = state.build_payload(false, false);
        assert!(payload.loading);
        assert_eq!(payload.position_secs, 2248.9);
        // mpv reports time-pos as unavailable until the file is open: keep
        // the start position. A real time-pos value always wins.
        let unavailable = MpvEventProperty {
            name: std::ptr::null(),
            format: MPV_FORMAT_NONE,
            data: std::ptr::null_mut(),
        };
        state.apply_property_event(PROP_TIME_POS, &unavailable);
        assert_eq!(state.position_secs, 2248.9);
        let value = 2250.25_f64;
        let reported = MpvEventProperty {
            name: std::ptr::null(),
            format: MPV_FORMAT_DOUBLE,
            data: &value as *const f64 as *mut c_void,
        };
        state.apply_property_event(PROP_TIME_POS, &reported);
        assert_eq!(state.position_secs, 2250.25);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn audio_track_selection_recognises_active_tracks() {
        use crate::player::audio_track_selected;
        assert!(audio_track_selected("1"));
        assert!(audio_track_selected("2"));
        assert!(!audio_track_selected("no"));
        assert!(!audio_track_selected("auto"));
        assert!(!audio_track_selected(""));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn audio_output_watch_queries_the_default_device() {
        use crate::player::audio_output_watch::AudioOutputWatch;
        let mut watch = AudioOutputWatch::new();
        // The hand-written COM vtable calls must not crash, and a fresh
        // watcher (rate-limited) reports no change on its first poll.
        let _ = watch.current_default_id();
        assert!(watch.poll().is_none());
    }

    #[test]
    fn audio_device_list_keeps_auto_and_real_devices() {
        use crate::player::parse_audio_device_list;
        let raw = r#"[
            {"name":"auto","description":"Autoselect device"},
            {"name":"wasapi/{17e7a1ef-141d-4883-a07e-b51a40dfeae2}","description":"Højttalere (EDIFIER M60)"},
            {"name":"wasapi/{fe2c12cc-9316-4282-9b5c-a75d40757dfe}","description":"Headset (PRO X 2 LIGHTSPEED)"},
            {"name":"openal","description":"Default (openal)"},
            {"name":"","description":"broken"}
        ]"#;
        assert_eq!(
            parse_audio_device_list(raw),
            vec![
                ("auto".to_string(), "Autoselect device".to_string()),
                (
                    "wasapi/{17e7a1ef-141d-4883-a07e-b51a40dfeae2}".to_string(),
                    "Højttalere (EDIFIER M60)".to_string()
                ),
                (
                    "wasapi/{fe2c12cc-9316-4282-9b5c-a75d40757dfe}".to_string(),
                    "Headset (PRO X 2 LIGHTSPEED)".to_string()
                ),
            ]
        );
        assert!(parse_audio_device_list("").is_empty());
    }
}

#[cfg(all(test, target_os = "windows"))]
mod audio_follow_tests {
    use super::{AUDIO_FOLLOW_SETTLE, AUDIO_FOLLOW_VERIFY, AudioFollow, AudioFollowAction};
    use std::time::{Duration, Instant};

    #[test]
    fn device_switch_reloads_after_the_settle_delay() {
        let t0 = Instant::now();
        let mut follow = AudioFollow::new();
        assert_eq!(follow.tick(t0, "1", true, false), AudioFollowAction::None);
        let switch = t0 + Duration::from_millis(100);
        assert_eq!(follow.tick(switch, "1", true, true), AudioFollowAction::None);
        let due = switch + AUDIO_FOLLOW_SETTLE;
        assert_eq!(follow.tick(due, "1", true, false), AudioFollowAction::Reload);
        // The track stayed selected: verification has nothing to do.
        assert_eq!(
            follow.tick(due + AUDIO_FOLLOW_VERIFY, "1", true, false),
            AudioFollowAction::None
        );
    }

    #[test]
    fn pinned_device_is_left_alone() {
        let t0 = Instant::now();
        let mut follow = AudioFollow::new();
        let _ = follow.tick(t0, "1", false, true);
        assert_eq!(
            follow.tick(t0 + AUDIO_FOLLOW_SETTLE, "1", false, false),
            AudioFollowAction::None
        );
    }

    #[test]
    fn dropped_track_is_selected_again_and_retried() {
        let t0 = Instant::now();
        let mut follow = AudioFollow::new();
        let _ = follow.tick(t0, "2", true, false);
        // mpv dropped the track during the switch.
        let switch = t0 + Duration::from_millis(100);
        let _ = follow.tick(switch, "no", true, true);
        let due = switch + AUDIO_FOLLOW_SETTLE;
        assert_eq!(
            follow.tick(due, "no", true, false),
            AudioFollowAction::Select("2".into())
        );
        assert_eq!(
            follow.tick(due + AUDIO_FOLLOW_VERIFY, "no", true, false),
            AudioFollowAction::Retry("2".into())
        );
        assert_eq!(
            follow.tick(due + AUDIO_FOLLOW_VERIFY * 2, "no", true, false),
            AudioFollowAction::Retry("2".into())
        );
        // At most two retries.
        assert_eq!(
            follow.tick(due + AUDIO_FOLLOW_VERIFY * 3, "no", true, false),
            AudioFollowAction::None
        );
    }

    #[test]
    fn audio_turned_off_by_the_user_stays_off() {
        let t0 = Instant::now();
        let mut follow = AudioFollow::new();
        let _ = follow.tick(t0, "1", true, false);
        let off = t0 + Duration::from_secs(30);
        let _ = follow.tick(off, "no", true, false);
        let switch = off + Duration::from_secs(5);
        let _ = follow.tick(switch, "no", true, true);
        assert_eq!(
            follow.tick(switch + AUDIO_FOLLOW_SETTLE, "no", true, false),
            AudioFollowAction::None
        );
    }
}

#[cfg(test)]
mod live_prefill_tests {
    use super::{LivePrefill, LivePrefillAction};
    use std::time::{Duration, Instant};

    #[test]
    fn zero_target_is_inactive_and_does_nothing() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(0, t0);
        assert!(!prefill.is_active());
        assert_eq!(prefill.tick(t0 + Duration::from_secs(5), 12.0, false), LivePrefillAction::Wait);
        assert!(!prefill.is_active());
    }

    #[test]
    fn reaches_target_and_releases_with_timing() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        assert!(prefill.is_active());
        // 10.04 s is still short of target + 0.05 s.
        let early = prefill.tick(t0 + Duration::from_millis(900), 10.04, false);
        assert_eq!(early, LivePrefillAction::Wait);
        let ready = prefill.tick(t0 + Duration::from_millis(1157), 10.06, false);
        assert_eq!(
            ready,
            LivePrefillAction::Release { started_ms: 1157, cache_secs: 10.06 }
        );
        assert_eq!(
            prefill.release_log(&ready),
            "player: live-buffer 10s klar efter 1157 ms (cache 10.1s)"
        );
        // A rejected `pause no` retries on the next tick: the attempt stays
        // active until the caller stops it with finish() once mpv accepts.
        assert!(prefill.is_active());
        assert_eq!(
            prefill.tick(t0 + Duration::from_secs(2), 10.06, false),
            LivePrefillAction::Release { started_ms: 2000, cache_secs: 10.06 }
        );
        prefill.finish();
        // Once released the prefill stays quiet.
        assert!(!prefill.is_active());
        assert_eq!(prefill.tick(t0 + Duration::from_secs(3), 9.0, false), LivePrefillAction::Wait);
    }

    #[test]
    fn gives_up_when_the_cache_stops_growing() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        let grew = t0 + Duration::from_secs(1);
        assert_eq!(prefill.tick(grew, 1.0, false), LivePrefillAction::Wait);
        assert_eq!(prefill.tick(grew + Duration::from_millis(2900), 1.0, false), LivePrefillAction::Wait);
        let stall = prefill.tick(grew + Duration::from_secs(3), 1.0, false);
        assert_eq!(stall, LivePrefillAction::GiveUp { reason: "stalled", cache_secs: 1.0 });
        assert!(prefill.is_active(), "stays active until mpv accepts pause no");
        assert_eq!(
            prefill.release_log(&stall),
            "player: live-buffer 10s ikke naaet (stalled, cache 1.0s) - starter afspilningen"
        );
        prefill.finish();
        assert!(!prefill.is_active());
    }

    #[test]
    fn small_cache_does_not_count_as_stalled() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        // Below the 0.5 s floor the stream is still connecting.
        assert_eq!(prefill.tick(t0 + Duration::from_secs(4), 0.4, false), LivePrefillAction::Wait);
        assert_eq!(prefill.tick(t0 + Duration::from_secs(12), 0.4, false), LivePrefillAction::Wait);
    }

    #[test]
    fn gives_up_when_the_timeout_passes() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        // Cache keeps growing slowly, so the stall rule never fires.
        assert_eq!(prefill.tick(t0 + Duration::from_secs(17), 9.0, false), LivePrefillAction::Wait);
        let late = prefill.tick(t0 + Duration::from_secs(18), 9.0, false);
        assert_eq!(late, LivePrefillAction::GiveUp { reason: "timeout", cache_secs: 9.0 });
        assert_eq!(
            prefill.release_log(&late),
            "player: live-buffer 10s ikke naaet (timeout, cache 9.0s) - starter afspilningen"
        );
    }

    #[test]
    fn gives_up_when_the_file_ends() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        let ended = prefill.tick(t0 + Duration::from_millis(300), 0.0, true);
        assert_eq!(ended, LivePrefillAction::GiveUp { reason: "ended", cache_secs: 0.0 });
        // A stream that ends after the target is met gives up instead of
        // retrying the release forever.
        let mut prefill = LivePrefill::new(10, t0);
        let ended_at_target = prefill.tick(t0 + Duration::from_secs(1), 12.0, true);
        assert_eq!(
            ended_at_target,
            LivePrefillAction::GiveUp { reason: "ended", cache_secs: 12.0 }
        );
    }

    #[test]
    fn start_error_is_logged_once() {
        let t0 = Instant::now();
        let mut prefill = LivePrefill::new(10, t0);
        assert!(prefill.note_start_error());
        assert!(!prefill.note_start_error());
    }
}
