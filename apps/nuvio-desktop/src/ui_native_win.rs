//! Minimal Win32 helpers for the native Slint player (no extra crates).
//! Used to host the mpv video child window, read the client area, hook the
//! mouse for back/forward and volume wheel, and turn video clicks / keys / wheel
//! into player actions.

#![allow(non_snake_case)]

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Msg, NavAction, VideoAction};

pub type Hwnd = isize;

#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
struct MinMaxInfo {
    reserved: [i32; 2],
    max_size: [i32; 2],
    max_position: [i32; 2],
    min_track_size: [i32; 2],
    max_track_size: [i32; 2],
}

// Smallest usable main window (logical pixels, scaled by the window DPI):
// below this the video and the player bar get unrealistically small.
const MIN_MAIN_W: i32 = 640;
const MIN_MAIN_H: i32 = 440;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: Hwnd, point: *mut Point) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn CallWindowProcW(prev: isize, hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn EnumChildWindows(
        parent: Hwnd,
        cb: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>,
        lparam: isize,
    ) -> i32;
}

const GWLP_WNDPROC: i32 = -4;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_KEYDOWN: u32 = 0x0100;
const WM_APPCOMMAND: u32 = 0x0319;
const APPCOMMAND_BROWSER_BACKWARD: u32 = 1;
const APPCOMMAND_BROWSER_FORWARD: u32 = 2;
const XBUTTON1: u16 = 1;
const XBUTTON2: u16 = 2;
const SW_RESTORE: i32 = 9;
const SW_HIDE: i32 = 0;
const SW_SHOWNA: i32 = 8;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;

// Hook kinds: who owns an HWND and which messages it should handle.
const KIND_VIDEO: u8 = 0; // mpv host child: click, keys, wheel and nav
const KIND_SHELL: u8 = 1; // main Slint window: wheel (while playing) and nav
const KIND_BAR: u8 = 2; // player bar window: wheel (while playing) and nav
const KIND_MPV: u8 = 3; // mpv's own child window: wheel and nav only

struct Hook {
    hwnd: Hwnd,
    old: isize,
    kind: u8,
}

static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());
static LAST_ACTIVITY: AtomicU64 = AtomicU64::new(0);
static SENDER: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
static PLAYER_ACTIVE: AtomicBool = AtomicBool::new(false);
static BAR_MENU_OPEN: AtomicBool = AtomicBool::new(false);
// Wheel delta left over from high-resolution wheels / touchpads (one notch = 120).
static WHEEL_ACC: AtomicI32 = AtomicI32::new(0);

pub fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn touch() {
    LAST_ACTIVITY.store(epoch_ms(), Ordering::SeqCst);
}

pub fn last_activity_ms() -> u64 {
    LAST_ACTIVITY.load(Ordering::SeqCst)
}

/// Tells the window hooks whether a video is playing (wheel = volume) and
/// whether the player bar menu is open (wheel then scrolls the menu instead).
pub fn set_player_active(on: bool) {
    PLAYER_ACTIVE.store(on, Ordering::SeqCst);
}

pub fn set_bar_menu_open(on: bool) {
    BAR_MENU_OPEN.store(on, Ordering::SeqCst);
}

/// Returns the HWND of a Slint window, or 0 when it is not created yet.
pub fn hwnd_from_window(window: &slint::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    match handle.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as isize,
        _ => 0,
    }
}

fn hook(hwnd: Hwnd, kind: u8, tx: Sender<Msg>) {
    if hwnd == 0 {
        return;
    }
    if let Ok(mut guard) = SENDER.lock() {
        if guard.is_none() {
            *guard = Some(tx);
        }
    }
    {
        let hooks = match HOOKS.lock() {
            Ok(h) => h,
            Err(p) => p.into_inner(),
        };
        if hooks.iter().any(|h| h.hwnd == hwnd) {
            return;
        }
    }
    unsafe {
        let proc_ptr: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize = wndproc;
        let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ptr as usize as isize);
        if prev != 0 {
            if let Ok(mut hooks) = HOOKS.lock() {
                hooks.push(Hook {
                    hwnd,
                    old: prev,
                    kind,
                });
            }
        }
    }
}

/// Main app window: mouse back/forward buttons, and wheel = volume while a
/// video plays. All other messages go to winit/Slint as before.
pub fn install_shell_hook(hwnd: Hwnd, tx: Sender<Msg>) {
    hook(hwnd, KIND_SHELL, tx);
}

/// Player bar window: mouse back/forward, and wheel = volume (unless the menu
/// is open, then the wheel scrolls the menu list).
pub fn hook_bar_window(hwnd: Hwnd, tx: Sender<Msg>) {
    // The bar is an overlay for the player, not a second app window: keep it
    // out of the taskbar and Alt+Tab (otherwise it adds its own taskbar button
    // whenever it is shown).
    if hwnd != 0 {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
            if new_ex != ex && SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex) != 0 {
                // Hide/show so the taskbar removes the button it made on show.
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, SW_SHOWNA);
            }
        }
    }
    hook(hwnd, KIND_BAR, tx);
}

/// mpv host child window: clicks, keys, wheel and mouse back/forward.
pub fn install_subclass(hwnd: Hwnd, tx: Sender<Msg>) {
    touch();
    hook(hwnd, KIND_VIDEO, tx);
}

/// All child windows (mpv's own drawing window) get wheel = volume and
/// back/forward, without touching clicks or keys that mpv may forward itself.
pub fn hook_child_windows(parent: Hwnd, tx: Sender<Msg>) {
    if parent == 0 {
        return;
    }
    unsafe extern "system" fn collect(h: Hwnd, lparam: isize) -> i32 {
        let tx = unsafe { &*(lparam as *const Sender<Msg>) };
        let known = match HOOKS.lock() {
            Ok(hooks) => hooks.iter().any(|e| e.hwnd == h),
            Err(_) => true,
        };
        if !known {
            hook(h, KIND_MPV, tx.clone());
        }
        1
    }
    let tx = tx.clone();
    unsafe {
        EnumChildWindows(parent, Some(collect), &tx as *const Sender<Msg> as isize);
    }
}

/// Removes the video hooks (host child + mpv child). Shell and bar hooks stay.
pub fn release_subclass() {
    let mut removed = Vec::new();
    {
        let mut hooks = match HOOKS.lock() {
            Ok(h) => h,
            Err(p) => p.into_inner(),
        };
        let mut keep = Vec::with_capacity(hooks.len());
        for h in hooks.drain(..) {
            if h.kind == KIND_VIDEO || h.kind == KIND_MPV {
                removed.push(h);
            } else {
                keep.push(h);
            }
        }
        *hooks = keep;
    }
    for h in removed {
        unsafe {
            // mpv may already have destroyed its child window.
            if IsWindow(h.hwnd) != 0 {
                SetWindowLongPtrW(h.hwnd, GWLP_WNDPROC, h.old);
            }
        }
    }
}

unsafe extern "system" fn wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    // A panic must never cross the FFI boundary (that aborts the process), so
    // the real handler runs inside catch_unwind.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        wndproc_inner(hwnd, msg, wparam, lparam)
    })) {
        Ok(result) => result,
        Err(_) => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn wndproc_inner(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let (kind, old) = {
        let hooks = match HOOKS.lock() {
            Ok(h) => h,
            Err(p) => p.into_inner(),
        };
        match hooks.iter().find(|h| h.hwnd == hwnd) {
            Some(h) => (h.kind, h.old),
            None => (KIND_SHELL, 0),
        }
    };
    let send_video = |action: VideoAction| {
        if let Ok(guard) = SENDER.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(Msg::Video(action));
            }
        }
    };
    let send_nav = |action: NavAction| {
        if let Ok(guard) = SENDER.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(Msg::Nav(action));
            }
        }
    };
    // Minimum size of the main window, like other desktop players enforce a
    // smallest window that still fits the video and the controls.
    if kind == KIND_SHELL && msg == WM_GETMINMAXINFO && lparam != 0 {
        unsafe {
            let mmi = &mut *(lparam as *mut MinMaxInfo);
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            mmi.min_track_size[0] = (MIN_MAIN_W as f32 * dpi / 96.0).round() as i32;
            mmi.min_track_size[1] = (MIN_MAIN_H as f32 * dpi / 96.0).round() as i32;
        }
        return 0;
    }
    match msg {
        // Mouse side buttons: XBUTTON1 = Back, XBUTTON2 = Forward.
        WM_XBUTTONDOWN => {
            let button = ((wparam >> 16) & 0xFFFF) as u16;
            if button == XBUTTON1 {
                touch();
                send_nav(NavAction::Back);
                return 1;
            }
            if button == XBUTTON2 {
                touch();
                send_nav(NavAction::Forward);
                return 1;
            }
        }
        // Some mice and keyboards send browser back/forward as app commands.
        WM_APPCOMMAND => {
            let command = ((lparam >> 16) & 0x0FFF) as u32;
            if command == APPCOMMAND_BROWSER_BACKWARD {
                touch();
                send_nav(NavAction::Back);
                return 1;
            }
            if command == APPCOMMAND_BROWSER_FORWARD {
                touch();
                send_nav(NavAction::Forward);
                return 1;
            }
        }
        WM_MOUSEWHEEL => {
            let handle = match kind {
                KIND_VIDEO | KIND_MPV => true,
                KIND_SHELL => PLAYER_ACTIVE.load(Ordering::SeqCst),
                KIND_BAR => {
                    PLAYER_ACTIVE.load(Ordering::SeqCst)
                        && !BAR_MENU_OPEN.load(Ordering::SeqCst)
                }
                _ => false,
            };
            if handle {
                touch();
                let delta = (((wparam >> 16) & 0xFFFF) as u16 as i16) as i32;
                if delta != 0 {
                    // One notch (120) = 5 %. Small touchpad deltas accumulate
                    // until they make a full notch.
                    let acc = WHEEL_ACC.fetch_add(delta, Ordering::SeqCst) + delta;
                    let steps = acc / 120;
                    if steps != 0 {
                        WHEEL_ACC.store(acc % 120, Ordering::SeqCst);
                        send_video(VideoAction::VolumeDelta(
                            steps.clamp(-3, 3) as f64 * 5.0,
                        ));
                    }
                }
                return 0;
            }
        }
        WM_MOUSEMOVE if kind == KIND_VIDEO => {
            touch();
        }
        WM_LBUTTONDOWN if kind == KIND_VIDEO => {
            touch();
            send_video(VideoAction::TogglePause);
            unsafe {
                SetFocus(hwnd);
            }
            return 0;
        }
        WM_LBUTTONDBLCLK if kind == KIND_VIDEO => {
            touch();
            send_video(VideoAction::ToggleFullscreen);
            return 0;
        }
        WM_RBUTTONDOWN if kind == KIND_VIDEO => {
            touch();
            send_video(VideoAction::ShowBar);
            return 0;
        }
        WM_KEYDOWN if kind == KIND_VIDEO => {
            touch();
            let handled = match wparam as u32 {
                0x20 => {
                    send_video(VideoAction::TogglePause);
                    true
                }
                0x25 => {
                    send_video(VideoAction::SeekRelative(-10.0));
                    true
                }
                0x27 => {
                    send_video(VideoAction::SeekRelative(10.0));
                    true
                }
                0x26 => {
                    send_video(VideoAction::VolumeDelta(5.0));
                    true
                }
                0x28 => {
                    send_video(VideoAction::VolumeDelta(-5.0));
                    true
                }
                0x0D | 0x46 => {
                    send_video(VideoAction::ToggleFullscreen);
                    true
                }
                0x1B => {
                    send_video(VideoAction::Close);
                    true
                }
                0x4D => {
                    send_video(VideoAction::Mute);
                    true
                }
                _ => false,
            };
            if handled {
                return 0;
            }
        }
        _ => {}
    }
    if old != 0 {
        unsafe { CallWindowProcW(old, hwnd, msg, wparam, lparam) }
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

/// Client area size (physical pixels) and screen position of its top-left corner.
pub fn client_geometry(hwnd: Hwnd) -> Option<(i32, i32, u32, u32)> {
    if hwnd == 0 {
        return None;
    }
    unsafe {
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let w = (rect.right - rect.left).max(0) as u32;
        let h = (rect.bottom - rect.top).max(0) as u32;
        let mut origin = Point { x: 0, y: 0 };
        if ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }
        Some((origin.x, origin.y, w, h))
    }
}

pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let mut p = Point { x: 0, y: 0 };
        GetCursorPos(&mut p);
        (p.x, p.y)
    }
}

pub fn main_visible(hwnd: Hwnd) -> bool {
    if hwnd == 0 {
        return true;
    }
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

pub fn focus(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

pub fn focus_raw(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}
