//! Minimal Win32 helpers for the native Slint player (no extra crates).
//! Used to host the mpv video child window, read the client area, hook the
//! mouse for back/forward and volume wheel, and turn video clicks / keys / wheel
//! into player actions.

#![allow(non_snake_case)]

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering};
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
struct WinSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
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
    fn IsZoomed(hwnd: Hwnd) -> i32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn SetCapture(hwnd: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn EnumChildWindows(
        parent: Hwnd,
        cb: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>,
        lparam: isize,
    ) -> i32;
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SetWindowRgn(hwnd: Hwnd, rgn: isize, redraw: i32) -> i32;
    fn GetLocalTime(st: *mut WinSystemTime);
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        w: i32,
        h: i32,
    ) -> isize;
}

const GWLP_WNDPROC: i32 = -4;
const WS_THICKFRAME: isize = 0x0004_0000;
const WS_MAXIMIZEBOX: isize = 0x0001_0000;
const WS_CAPTION: isize = 0x00C0_0000;
const WS_SYSMENU: isize = 0x0008_0000;
const WS_MINIMIZEBOX: isize = 0x0002_0000;
const SWP_FRAMECHANGED: u32 = 0x0020;
const WM_NCHITTEST: u32 = 0x0084;
const HTCLIENT: isize = 1;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_CAPTURECHANGED: u32 = 0x0215;
const VK_ESCAPE: u32 = 0x1B;
// Non-client hit codes for the eight window border/corner resize handles.
const HTLEFT: isize = 10;
const HTRIGHT: isize = 11;
const HTTOP: isize = 12;
const HTTOPLEFT: isize = 13;
const HTTOPRIGHT: isize = 14;
const HTBOTTOM: isize = 15;
const HTBOTTOMLEFT: isize = 16;
const HTBOTTOMRIGHT: isize = 17;
const WM_CLOSE: u32 = 0x0010;
const WM_KEYDOWN: u32 = 0x0100;
const WM_APPCOMMAND: u32 = 0x0319;
const APPCOMMAND_BROWSER_BACKWARD: u32 = 1;
const APPCOMMAND_BROWSER_FORWARD: u32 = 2;
const XBUTTON1: u16 = 1;
const XBUTTON2: u16 = 2;
const SW_RESTORE: i32 = 9;
const SW_HIDE: i32 = 0;
const SW_SHOWNA: i32 = 8;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const GWLP_HWNDPARENT: i32 = -8;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const HWND_NOTOPMOST: Hwnd = -2;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOOWNERZORDER: u32 = 0x0200;

// Hook kinds: who owns an HWND and which messages it should handle.
const KIND_VIDEO: u8 = 0; // mpv host child: click, keys, wheel and nav
const KIND_SHELL: u8 = 1; // main window: wheel and player keys (while playing), nav
const KIND_BAR: u8 = 2; // player bar: wheel and player keys (while playing), nav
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
// Native windows used to keep the bar and the video glued to the main window
// while it is moved or resized (also inside Windows' modal drag loop, where
// Slint's event loop is blocked).
static SHELL_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_H: AtomicU32 = AtomicU32::new(0);
// Next-episode card window (owned overlay like the bar) and its position
// relative to the client area's top-left corner, in physical pixels.
static BANNER_HWND: AtomicIsize = AtomicIsize::new(0);
static BANNER_X: AtomicI32 = AtomicI32::new(0);
static BANNER_Y: AtomicI32 = AtomicI32::new(0);
static BANNER_W: AtomicU32 = AtomicU32::new(0);
static BANNER_H: AtomicU32 = AtomicU32::new(0);
static VIDEO_HOST: AtomicIsize = AtomicIsize::new(0);
static MPV_CHILD: AtomicIsize = AtomicIsize::new(0);

pub fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Today's local date as (year, month, day), for the official air-date check.
pub fn local_date() -> Option<(i32, i32, i32)> {
    let mut st = WinSystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    if st.year == 0 || st.month == 0 || st.day == 0 {
        return None;
    }
    Some((st.year as i32, st.month as i32, st.day as i32))
}

/// Marks new user activity (click, wheel, key, resize, move, or real mouse
/// movement sampled in `tick_player`). Resets the idle timer of the bar.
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
    if hwnd != 0 {
        SHELL_HWND.store(hwnd, Ordering::SeqCst);
    }
    hook(hwnd, KIND_SHELL, tx);
}

/// Player bar window: mouse back/forward, and wheel = volume (unless the menu
/// is open, then the wheel scrolls the menu list).
pub fn hook_bar_window(hwnd: Hwnd, tx: Sender<Msg>) {
    // The bar belongs to the player, not a separate app window: it is an owned
    // window of the main window (so it minimizes, hides and moves with it and
    // never floats over other apps), stays out of the taskbar and Alt+Tab, and
    // is not topmost.
    if hwnd != 0 {
        BAR_HWND.store(hwnd, Ordering::SeqCst);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
            if new_ex != ex && SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex) != 0 {
                // Hide/show so the taskbar removes the button it made on show.
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, SW_SHOWNA);
            }
            let main = SHELL_HWND.load(Ordering::SeqCst);
            if main != 0 && GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != main {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, main);
            }
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    hook(hwnd, KIND_BAR, tx);
}

/// Bar height (physical pixels) set by the Slint layout; used to keep the bar
/// at the bottom edge of the main window while the user drags or resizes it.
pub fn set_bar_height(h: u32) {
    BAR_H.store(h, Ordering::SeqCst);
}

/// Player closed: forget the bar and video windows until the next playback.
pub fn release_bar() {
    BAR_HWND.store(0, Ordering::SeqCst);
    BAR_H.store(0, Ordering::SeqCst);
}

/// Next-episode card window: owned by the main window like the bar (no
/// taskbar button, never topmost) and hooked like the bar, so keys, wheel and
/// back/forward keep working while the card has focus.
pub fn hook_banner_window(hwnd: Hwnd, tx: Sender<Msg>) {
    if hwnd != 0 {
        BANNER_HWND.store(hwnd, Ordering::SeqCst);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
            if new_ex != ex && SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex) != 0 {
                // Hide/show so the taskbar removes the button it made on show.
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, SW_SHOWNA);
            }
            // Same fixed-size frame style as the bar, and no caption bits:
            // Windows draws a caption title ("Nuvio") over the top of the
            // client area of a small window that still has them.
            let st = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let frame = WS_THICKFRAME | WS_MAXIMIZEBOX;
            let new_st = st & !(frame | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX);
            if new_st != st {
                SetWindowLongPtrW(hwnd, GWL_STYLE, new_st);
                SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
                        | SWP_FRAMECHANGED,
                );
            }
            let main = SHELL_HWND.load(Ordering::SeqCst);
            if main != 0 && GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != main {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, main);
            }
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    hook(hwnd, KIND_BAR, tx);
}

/// Rounded corners for the borderless card: Windows windows are not
/// transparent, so the corners are cut out with a window region instead.
/// `radius` is in physical pixels (the Slint border radius times the scale).
pub fn set_banner_region(w: u32, h: u32, radius: u32) {
    let hwnd = BANNER_HWND.load(Ordering::SeqCst);
    if hwnd == 0 || w == 0 || h == 0 {
        return;
    }
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        let d = (radius.max(1) * 2) as i32;
        let rgn = CreateRoundRectRgn(0, 0, w as i32 + 1, h as i32 + 1, d, d);
        if rgn != 0 {
            SetWindowRgn(hwnd, rgn, 1);
        }
    }
}

/// Card position inside the client area; `sync_player` re-applies it while the
/// main window is moved or resized in Windows' modal loop.
pub fn set_banner_rect(x: i32, y: i32, w: u32, h: u32) {
    BANNER_X.store(x, Ordering::SeqCst);
    BANNER_Y.store(y, Ordering::SeqCst);
    BANNER_W.store(w, Ordering::SeqCst);
    BANNER_H.store(h, Ordering::SeqCst);
}

/// Player closed: forget the card window until the next playback.
pub fn release_banner() {
    BANNER_HWND.store(0, Ordering::SeqCst);
    BANNER_X.store(0, Ordering::SeqCst);
    BANNER_Y.store(0, Ordering::SeqCst);
    BANNER_W.store(0, Ordering::SeqCst);
    BANNER_H.store(0, Ordering::SeqCst);
}

/// mpv host child window: clicks, keys, wheel and mouse back/forward.
pub fn install_subclass(hwnd: Hwnd, tx: Sender<Msg>) {
    touch();
    VIDEO_HOST.store(hwnd, Ordering::SeqCst);
    MPV_CHILD.store(0, Ordering::SeqCst);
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
            MPV_CHILD.store(h, Ordering::SeqCst);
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
    VIDEO_HOST.store(0, Ordering::SeqCst);
    MPV_CHILD.store(0, Ordering::SeqCst);
}

/// Glues the bar to the bottom of the main window and keeps the video surface
/// filling its client area. Called straight from the main window procedure so
/// it also runs inside Windows' modal move/resize loop, where the Slint event
/// loop (and so `tick_player`) is blocked.
fn sync_player(hwnd: Hwnd) {
    if unsafe { IsIconic(hwnd) } != 0 {
        return;
    }
    let Some((ox, oy, cw, ch)) = client_geometry(hwnd) else {
        return;
    };
    if cw < 64 || ch < 64 {
        return;
    }
    unsafe {
        let bar = BAR_HWND.load(Ordering::SeqCst);
        // Same rules as layout_bar: the bar spans the client area and never
        // grows taller than the window (a 600 px open menu on a short window).
        let bh = (BAR_H.load(Ordering::SeqCst) as i32).min(ch.max(80) as i32);
        if bar != 0 && bh > 0 && IsWindow(bar) != 0 && IsWindowVisible(bar) != 0 {
            let bw = (cw as i32).max(200);
            SetWindowPos(
                bar,
                0,
                ox,
                oy + ch as i32 - bh,
                bw,
                bh,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        // The next-episode card moves with the window too.
        let banner = BANNER_HWND.load(Ordering::SeqCst);
        let cw_px = BANNER_W.load(Ordering::SeqCst) as i32;
        let ch_px = BANNER_H.load(Ordering::SeqCst) as i32;
        if banner != 0
            && cw_px > 0
            && ch_px > 0
            && IsWindow(banner) != 0
            && IsWindowVisible(banner) != 0
        {
            SetWindowPos(
                banner,
                0,
                ox + BANNER_X.load(Ordering::SeqCst),
                oy + BANNER_Y.load(Ordering::SeqCst),
                cw_px,
                ch_px,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        for h in [
            VIDEO_HOST.load(Ordering::SeqCst),
            MPV_CHILD.load(Ordering::SeqCst),
        ] {
            if h != 0 && IsWindow(h) != 0 {
                SetWindowPos(
                    h,
                    0,
                    0,
                    0,
                    cw as i32,
                    ch as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// Border resize of the main window in progress while the player is open.
/// The drag runs as our own mouse-capture loop instead of Windows' modal
/// resize loop: the modal loop blocks Slint's event loop, so the controls
/// stayed at the old width until the mouse button was released.
#[derive(Clone, Copy)]
struct SizeDrag {
    hit: isize,
    start: (i32, i32),
    rect: (i32, i32, i32, i32),
    min_w: i32,
    min_h: i32,
}

static SIZE_DRAG: Mutex<Option<SizeDrag>> = Mutex::new(None);

fn resize_hit(hit: isize) -> bool {
    (HTLEFT..=HTBOTTOMRIGHT).contains(&hit)
}

fn size_drag_active() -> bool {
    match SIZE_DRAG.lock() {
        Ok(g) => g.is_some(),
        Err(_) => false,
    }
}

/// Starts a border size drag on the main window. Returns false when the
/// window cannot be sized (maximized, minimized or busy), so the default
/// handling runs instead.
fn begin_size_drag(hwnd: Hwnd, hit: isize) -> bool {
    unsafe {
        if IsZoomed(hwnd) != 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        let mut r = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut r) == 0 {
            return false;
        }
        let mut cur = Point { x: 0, y: 0 };
        GetCursorPos(&mut cur);
        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let drag = SizeDrag {
            hit,
            start: (cur.x, cur.y),
            rect: (r.left, r.top, r.right, r.bottom),
            min_w: (MIN_MAIN_W as f32 * dpi / 96.0).round() as i32,
            min_h: (MIN_MAIN_H as f32 * dpi / 96.0).round() as i32,
        };
        let mut guard = match SIZE_DRAG.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        if guard.is_some() {
            return false;
        }
        *guard = Some(drag);
        SetCapture(hwnd);
        true
    }
}

/// One step of the size drag: moves the dragged edge(s) to the cursor and
/// applies the new window rectangle. The Slint event loop keeps running
/// between messages, so `tick_player` re-lays out the controls live.
fn size_drag_step(hwnd: Hwnd) {
    let drag = match SIZE_DRAG.lock() {
        Ok(g) => *g,
        Err(_) => None,
    };
    let Some(d) = drag else {
        return;
    };
    let mut cur = Point { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut cur);
    }
    let (mut l, mut t, mut r, mut b) = d.rect;
    let left = matches!(d.hit, HTLEFT | HTTOPLEFT | HTBOTTOMLEFT);
    let right = matches!(d.hit, HTRIGHT | HTTOPRIGHT | HTBOTTOMRIGHT);
    let top = matches!(d.hit, HTTOP | HTTOPLEFT | HTTOPRIGHT);
    let bottom = matches!(d.hit, HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT);
    let dx = cur.x - d.start.0;
    let dy = cur.y - d.start.1;
    if left {
        l += dx;
    }
    if right {
        r += dx;
    }
    if top {
        t += dy;
    }
    if bottom {
        b += dy;
    }
    if r - l < d.min_w {
        if left {
            l = r - d.min_w;
        } else {
            r = l + d.min_w;
        }
    }
    if b - t < d.min_h {
        if top {
            t = b - d.min_h;
        } else {
            b = t + d.min_h;
        }
    }
    unsafe {
        SetWindowPos(
            hwnd,
            0,
            l,
            t,
            r - l,
            b - t,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
    touch();
}

/// Esc during a size drag: puts the window back where it started and ends
/// the drag, like Windows' own border sizing does.
fn cancel_size_drag() {
    let drag = match SIZE_DRAG.lock() {
        Ok(mut g) => g.take(),
        Err(_) => None,
    };
    let Some(d) = drag else {
        return;
    };
    unsafe {
        let hwnd = SHELL_HWND.load(Ordering::SeqCst);
        if hwnd != 0 && IsWindow(hwnd) != 0 {
            SetWindowPos(
                hwnd,
                0,
                d.rect.0,
                d.rect.1,
                d.rect.2 - d.rect.0,
                d.rect.3 - d.rect.1,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        ReleaseCapture();
    }
    touch();
}

/// Player keyboard shortcuts. The same keys work on the video surface, on the
/// player bar and in the main window while a video plays, so the shortcuts
/// keep working no matter which of the player's windows has keyboard focus
/// (clicking the bar's volume slider, Alt+Tab back to the app, title bar
/// click).
fn player_key_action(vk: u32) -> Option<VideoAction> {
    match vk {
        0x20 => Some(VideoAction::TogglePause),
        0x25 => Some(VideoAction::SeekRelative(-10.0)),
        0x27 => Some(VideoAction::SeekRelative(10.0)),
        0x26 => Some(VideoAction::VolumeDelta(5.0)),
        0x28 => Some(VideoAction::VolumeDelta(-5.0)),
        0x0D | 0x46 => Some(VideoAction::ToggleFullscreen),
        0x1B => Some(VideoAction::Close),
        0x4D => Some(VideoAction::Mute),
        0x4E => Some(VideoAction::NextEpisode),
        _ => None,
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
        // No WM_MOUSEMOVE arm: Windows sends a synthetic move at the same
        // position when another window hides or appears under the cursor
        // (e.g. the bar itself), so tick_player samples win::cursor_pos().
        // With the player open, a border resize runs as our own mouse-capture
        // loop instead of Windows' modal resize loop: the modal loop blocks
        // Slint's event loop, so the controls stayed at the old width until
        // the button was released. Window moves still use the modal loop
        // (the bar only needs to be moved there, see sync_player).
        WM_NCLBUTTONDOWN
            if kind == KIND_SHELL
                && PLAYER_ACTIVE.load(Ordering::SeqCst)
                && resize_hit(wparam as isize) =>
        {
            if begin_size_drag(hwnd, wparam as isize) {
                // DefWindowProc is not called for this press, so bring the
                // window to the front here like it would have done.
                unsafe {
                    if GetForegroundWindow() != hwnd {
                        SetForegroundWindow(hwnd);
                        SetFocus(hwnd);
                    }
                }
                return 0;
            }
        }
        // Esc cancels the size drag (before the player's own Esc shortcut).
        WM_KEYDOWN if size_drag_active() && wparam as u32 == VK_ESCAPE => {
            cancel_size_drag();
            return 0;
        }
        // A second press on the border during the drag arrives as a client
        // click because the capture is held; it belongs to the resize only.
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
            if kind == KIND_SHELL && size_drag_active() =>
        {
            return 0;
        }
        WM_MOUSEMOVE if kind == KIND_SHELL && size_drag_active() => {
            size_drag_step(hwnd);
            return 0;
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if kind == KIND_SHELL => {
            if size_drag_active() {
                if let Ok(mut g) = SIZE_DRAG.lock() {
                    *g = None;
                }
                if msg == WM_LBUTTONUP {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                return 0;
            }
        }
        // Moving the main window counts as activity: a visible bar stays up,
        // and a hidden bar comes back when the drag ends (ShowBar is handled
        // by Slint after the modal move loop).
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE
            if kind == KIND_SHELL && PLAYER_ACTIVE.load(Ordering::SeqCst) =>
        {
            touch();
            send_video(VideoAction::ShowBar);
            sync_player(hwnd);
        }
        // Windows runs its own modal loop while the user drags the window;
        // Slint's event loop is blocked until the drag ends. Move the bar
        // with the window and resize the video right here so nothing is left
        // behind at the old position during the drag.
        WM_WINDOWPOSCHANGED | WM_SIZE | WM_MOVE
            if kind == KIND_SHELL && PLAYER_ACTIVE.load(Ordering::SeqCst) =>
        {
            if msg != WM_WINDOWPOSCHANGED {
                touch();
            }
            sync_player(hwnd);
        }
        // The video host is a STATIC window, whose default hit-test is
        // HTTRANSPARENT. With a real mouse, every click and move on the
        // video would then pass through to the main window below instead of
        // reaching this hook (the mpv child window is disabled, so the hit
        // test goes to the host). Answer HTCLIENT so the host gets the mouse.
        WM_NCHITTEST if kind == KIND_VIDEO => return HTCLIENT,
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
            // The first click of the double click already sent TogglePause.
            // Send it again so play/pause stays unchanged, then toggle
            // fullscreen.
            send_video(VideoAction::TogglePause);
            send_video(VideoAction::ToggleFullscreen);
            return 0;
        }
        WM_RBUTTONDOWN if kind == KIND_VIDEO => {
            touch();
            send_video(VideoAction::ShowBar);
            return 0;
        }
        WM_KEYDOWN
            if kind == KIND_VIDEO
                || ((kind == KIND_BAR || kind == KIND_SHELL)
                    && PLAYER_ACTIVE.load(Ordering::SeqCst)) =>
        {
            if let Some(action) = player_key_action(wparam as u32) {
                touch();
                send_video(action);
                return 0;
            }
        }
        // Alt+F4 (or any close request) on the controls must close the app
        // like it does from the main window. Without this Windows only hides
        // the bar window, and the player keeps running without controls.
        // If the main window is unknown, fall through to the default handler.
        WM_CLOSE if kind == KIND_BAR => {
            let main = SHELL_HWND.load(Ordering::SeqCst);
            if main != 0 {
                unsafe {
                    PostMessageW(main, WM_CLOSE, 0, 0);
                }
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

/// True while the player is the active app: the main window or the player bar
/// is the foreground window. When another app is active, `tick_player` hides
/// the bar, so the controls never sit over other windows while the player is
/// not the active window.
pub fn app_is_active(hwnd: Hwnd) -> bool {
    if hwnd == 0 {
        return true;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg == 0 {
            // No foreground window (e.g. during a desktop switch): keep as is.
            return true;
        }
        let bar = BAR_HWND.load(Ordering::SeqCst);
        let banner = BANNER_HWND.load(Ordering::SeqCst);
        fg == hwnd || (bar != 0 && fg == bar) || (banner != 0 && fg == banner)
    }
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
