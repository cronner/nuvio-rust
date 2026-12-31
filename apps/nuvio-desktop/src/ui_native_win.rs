//! Minimal Win32 helpers for the native Slint player (no extra crates).
//! Used to host the mpv video child window, read the client area, hook the
//! mouse for back/forward and volume wheel, and turn video clicks / keys / wheel
//! into player actions.

#![allow(non_snake_case)]

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Msg, NavAction, TrayAction, UiSender, VideoAction};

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

// Smallest usable main window (logical pixels, scaled by the window DPI).
// 960x620 keeps the sidebar plus every page layout usable without clipping.
const MIN_MAIN_W: i32 = 960;
const MIN_MAIN_H: i32 = 620;

// OPENFILENAMEW for the native file picker (comdlg32 GetOpenFileNameW).
// Fields are only written from Rust and read by Windows, hence dead_code.
#[allow(dead_code)]
#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: Hwnd,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: isize,
    lp_template_name: *const u16,
    pv_reserved: *mut core::ffi::c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

const OFN_HIDEREADONLY: u32 = 0x0000_0004;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_EXPLORER: u32 = 0x0008_0000;

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

/// Opens an http(s) URL in the user's default browser.
pub fn open_url(url: &str) -> bool {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return false;
    }
    let wide = |text: &str| -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    };
    let op = wide("open");
    let file = wide(url);
    let result = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    result > 32
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: Hwnd, point: *mut Point) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetCursor(cursor: isize) -> isize;
    fn LoadCursorW(hinst: isize, name: *const u16) -> isize;
    fn WindowFromPoint(point: Point) -> Hwnd;
    fn GetAncestor(hwnd: Hwnd, flags: u32) -> Hwnd;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
    fn CallWindowProcW(prev: isize, hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn GetKeyState(vk: i32) -> i16;
    fn SetTimer(
        hwnd: Hwnd,
        id: usize,
        elapse: u32,
        func: Option<unsafe extern "system" fn(Hwnd, u32, usize, u32)>,
    ) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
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
    fn LoadImageW(
        hinst: isize,
        name: *const u16,
        type_: u32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> isize;
    fn LoadIconW(hinst: isize, name: *const u16) -> isize;
    fn GetSystemMetrics(index: i32) -> i32;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn TrackPopupMenu(
        menu: isize,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Hwnd,
        rect: *const Rect,
    ) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

/// Region combine mode for `CombineRgn`: dst = src1 minus src2.
const RGN_DIFF: i32 = 4;

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> isize;
    fn CombineRgn(dst: isize, src1: isize, src2: isize, mode: i32) -> i32;
    fn DeleteObject(obj: isize) -> i32;
    fn CreateRoundRectRgn(
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        w: i32,
        h: i32,
    ) -> isize;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> isize;
    fn CreateMutexW(attributes: *const core::ffi::c_void, owner: i32, name: *const u16) -> isize;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
    fn SystemTimeToTzSpecificLocalTime(
        time_zone: *const core::ffi::c_void,
        universal: *const WinSystemTime,
        local: *mut WinSystemTime,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

#[link(name = "uxtheme")]
unsafe extern "system" {
    fn SetWindowTheme(hwnd: Hwnd, sub_app_name: *const u16, sub_id_list: *const u16) -> i32;
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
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
const GA_ROOT: u32 = 2;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_SETCURSOR: u32 = 0x0020;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_CAPTURECHANGED: u32 = 0x0215;
const VK_ESCAPE: u32 = 0x1B;
// Main-window shortcuts (Ctrl+F, Ctrl+1..6) and Alt+Left = back.
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_LEFT: u32 = 0x25;
const VK_F: u32 = 0x46;
const VK_1: u32 = 0x31;
const VK_6: u32 = 0x36;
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
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;
const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MINIMIZE: usize = 0xF020;
const SC_MASK: usize = 0xFFF0;
const WM_NULL: u32 = 0;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_APP: u32 = 0x8000;
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const TRAY_ICON_ID: u32 = 1;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const IMAGE_ICON: u32 = 1;
const LR_SHARED: u32 = 0x8000;
const SM_CXSMICON: i32 = 49;
const SM_CYSMICON: i32 = 50;
const IDI_APPLICATION: usize = 32512;
const TRAY_RESOURCE_ICON: usize = 1;
const MF_STRING: u32 = 0;
const MF_SEPARATOR: u32 = 0x0800;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_BOTTOMALIGN: u32 = 0x0020;
const TPM_RETURNCMD: u32 = 0x0100;
const TRAY_MENU_OPEN: u32 = 1;
const TRAY_MENU_EXIT: u32 = 2;
// Single instance: a per-session mutex and the message that asks the running
// app to show its window.
const ERROR_ALREADY_EXISTS: u32 = 183;
const HWND_BROADCAST: Hwnd = 0xFFFF;
const ASFW_ANY: u32 = 0xFFFF_FFFF;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_TIMER: u32 = 0x0113;
const TIMER_HOLD_SPEED: usize = 1;
// How long the mouse button must stay down on the video before it counts as
// a hold-to-speed press instead of a pause click.
const HOLD_SPEED_MS: u32 = 350;
const IDC_ARROW: usize = 32512;
const WM_APPCOMMAND: u32 = 0x0319;
const APPCOMMAND_BROWSER_BACKWARD: u32 = 1;
const APPCOMMAND_BROWSER_FORWARD: u32 = 2;
const XBUTTON1: u16 = 1;
const XBUTTON2: u16 = 2;
const SW_RESTORE: i32 = 9;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_SHOWNA: i32 = 8;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const GWLP_HWNDPARENT: i32 = -8;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
const HWND_NOTOPMOST: Hwnd = -2;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOOWNERZORDER: u32 = 0x0200;
const LWA_ALPHA: u32 = 0x0000_0002;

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

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: Hwnd,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: isize,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: Guid,
    h_balloon_icon: isize,
}

impl NotifyIconDataW {
    fn new(hwnd: Hwnd) -> Self {
        Self {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            hwnd,
            u_id: TRAY_ICON_ID,
            u_flags: 0,
            u_callback_message: 0,
            h_icon: 0,
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: Guid {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: 0,
        }
    }
}

static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());
static LAST_ACTIVITY: AtomicU64 = AtomicU64::new(0);
static SENDER: Mutex<Option<UiSender>> = Mutex::new(None);
static PLAYER_ACTIVE: AtomicBool = AtomicBool::new(false);
static BAR_MENU_OPEN: AtomicBool = AtomicBool::new(false);
// Video host mouse press tracking for click (pause) vs hold (speed).
static HOLD_PRESS_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOLD_SPEED_ON: AtomicBool = AtomicBool::new(false);
// Mirrors the "hold to speed up" setting: when off, a held click on the video
// is a normal pause click instead of a speed hold.
static HOLD_TO_SPEED_ENABLED: AtomicBool = AtomicBool::new(true);
// Mouse pointer hidden over the video while it rests still on the picture.
static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);
// Wheel delta left over from high-resolution wheels / touchpads (one notch = 120).
static WHEEL_ACC: AtomicI32 = AtomicI32::new(0);
// Native windows used to keep the bar and the video glued to the main window
// while it is moved or resized (also inside Windows' modal drag loop, where
// Slint's event loop is blocked).
static SHELL_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_H: AtomicU32 = AtomicU32::new(0);
// Subtitle menu panel shape (physical pixels): left-docked panel width
// and bottom control strip height. The bar window stays full-size; the
// video area right of the panel and above the strip is cut out of its
// window region, and the video surface is placed in that cut-out.
static BAR_PANEL_W: AtomicU32 = AtomicU32::new(0);
static BAR_STRIP_H: AtomicU32 = AtomicU32::new(0);
// Control bar transparency: desired window alpha (0..=255, 255 = solid).
// set_bar_transparency only touches Win32 when the value changes.
static BAR_ALPHA: AtomicU32 = AtomicU32::new(255);
// Next-episode card window (owned overlay like the bar) and its position
// relative to the client area's top-left corner, in physical pixels.
static BANNER_HWND: AtomicIsize = AtomicIsize::new(0);
static BANNER_X: AtomicI32 = AtomicI32::new(0);
static BANNER_Y: AtomicI32 = AtomicI32::new(0);
static BANNER_W: AtomicU32 = AtomicU32::new(0);
static BANNER_H: AtomicU32 = AtomicU32::new(0);
static VIDEO_HOST: AtomicIsize = AtomicIsize::new(0);
static MPV_CHILD: AtomicIsize = AtomicIsize::new(0);
// Tray icon state. The icon is registered on the main window's hook, so the
// tray callback (WM_TRAY_CALLBACK) arrives in the same wndproc.
static TRAY_ENABLED: AtomicBool = AtomicBool::new(false);
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);
static TRAY_ADDED: AtomicBool = AtomicBool::new(false);
static TRAY_LANG_EN: AtomicBool = AtomicBool::new(false);
static TRAY_MENU_ACTIVE: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SESSION_ENDING: AtomicBool = AtomicBool::new(false);
// Handle of the single-instance mutex, kept open for the process lifetime,
// and the registered message that restores the running window.
static INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);
static RESTORE_MESSAGE: AtomicU32 = AtomicU32::new(0);

/// True only when the tray setting is on AND the icon is actually registered.
/// Minimize/close may never hide the window without a tray icon to restore it.
fn tray_armed() -> bool {
    TRAY_ENABLED.load(Ordering::SeqCst) && TRAY_ADDED.load(Ordering::SeqCst)
}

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

/// Local calendar date for a UTC Unix timestamp in milliseconds, using the
/// Windows time-zone rules (including daylight saving) for that moment.
pub fn local_date_at(epoch_ms: i64) -> Option<(i32, i32, i32)> {
    let secs = epoch_ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = super::civil_from_days(days);
    let utc = WinSystemTime {
        year: year as u16,
        month: month as u16,
        day_of_week: 0,
        day: day as u16,
        hour: (rem / 3600) as u16,
        minute: ((rem % 3600) / 60) as u16,
        second: (rem % 60) as u16,
        milliseconds: 0,
    };
    let mut local = WinSystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
    if ok == 0 || local.year == 0 || local.month == 0 || local.day == 0 {
        return Some((year, month, day));
    }
    Some((local.year as i32, local.month as i32, local.day as i32))
}

/// Local wall-clock time (hour, minute) for a UTC Unix timestamp in
/// milliseconds, using the Windows time-zone rules (including daylight
/// saving) for that moment. Used for the programme times in the TV guide.
pub fn local_clock_at(epoch_ms: i64) -> Option<(u32, u32)> {
    let secs = epoch_ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = super::civil_from_days(days);
    let utc = WinSystemTime {
        year: year as u16,
        month: month as u16,
        day_of_week: 0,
        day: day as u16,
        hour: (rem / 3600) as u16,
        minute: ((rem % 3600) / 60) as u16,
        second: (rem % 60) as u16,
        milliseconds: 0,
    };
    let mut local = WinSystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
    if ok == 0 {
        return None;
    }
    Some((local.hour as u32, local.minute as u32))
}

/// Native open-file dialog for a local M3U/M3U8 playlist. Returns the chosen
/// path, or None when the user cancels. `all_files` is the localized label of
/// the "all files" filter entry (for example "Alle filer" / "All files").
pub fn pick_playlist_file(title: &str, all_files: &str) -> Option<String> {
    let mut buf = vec![0u16; 4096];
    let filter_text = format!(
        "M3U (*.m3u;*.m3u8)\0*.m3u;*.m3u8\0{all_files} (*.*)\0*.*\0\0"
    );
    let filter: Vec<u16> = filter_text.encode_utf16().collect();
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let ext_w: Vec<u16> = "m3u".encode_utf16().chain(std::iter::once(0)).collect();
    let owner = unsafe { GetForegroundWindow() };
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        h_instance: 0,
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: buf.as_mut_ptr(),
        n_max_file: buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title_w.as_ptr(),
        flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: ext_w.as_ptr(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Marks new user activity (click, wheel, key, resize, move, or real mouse
/// movement sampled in `tick_player`). Resets the idle timer of the bar.
pub fn touch() {
    LAST_ACTIVITY.store(epoch_ms(), Ordering::SeqCst);
}

pub fn last_activity_ms() -> u64 {
    LAST_ACTIVITY.load(Ordering::SeqCst)
}

/// Shows or hides the mouse pointer over the video. Called from `tick_player`
/// while a video plays. While hidden, the WM_SETCURSOR hook answers the video
/// windows with a null cursor; the window under the pointer is refreshed at
/// once so the pointer disappears (or returns) without waiting for the next
/// mouse move.
pub fn set_cursor_hidden(hidden: bool) {
    if CURSOR_HIDDEN.swap(hidden, Ordering::SeqCst) == hidden {
        return;
    }
    unsafe {
        let mut p = Point { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let under = WindowFromPoint(p);
        let mut target = 0;
        if under != 0 {
            let root = GetAncestor(under, GA_ROOT);
            let shell = SHELL_HWND.load(Ordering::SeqCst);
            let bar = BAR_HWND.load(Ordering::SeqCst);
            let banner = BANNER_HWND.load(Ordering::SeqCst);
            if root != 0 && (root == shell || root == bar || root == banner) {
                target = under;
            }
        }
        if target != 0 {
            let hit = HTCLIENT | ((WM_MOUSEMOVE as isize) << 16);
            PostMessageW(target, WM_SETCURSOR, target as usize, hit);
        }
        // The video host (a STATIC child of the main window) belongs to the UI
        // thread: update its cursor right away instead of waiting for the
        // posted message. mpv's drawing child is refreshed on its own thread
        // through the hook above.
        let host = VIDEO_HOST.load(Ordering::SeqCst);
        if under != 0 && under == host {
            if hidden {
                SetCursor(0);
            } else {
                SetCursor(LoadCursorW(0, IDC_ARROW as *const u16));
            }
        }
    }
}

/// Tells the window hooks whether a video is playing (wheel = volume) and
/// whether the player bar menu is open (wheel then scrolls the menu instead).
pub fn set_player_active(on: bool) {
    PLAYER_ACTIVE.store(on, Ordering::SeqCst);
}

pub fn set_bar_menu_open(on: bool) {
    BAR_MENU_OPEN.store(on, Ordering::SeqCst);
}

/// Tells the video hook whether a long press on the video is a hold-to-speed
/// press (setting on) or a normal pause click (setting off).
pub fn set_hold_to_speed(on: bool) {
    HOLD_TO_SPEED_ENABLED.store(on, Ordering::SeqCst);
}

/// Returns the HWND of a Slint window, or 0 when it is not created yet.
pub fn hwnd_from_window(window: &slint::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    match handle.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn hook(hwnd: Hwnd, kind: u8, tx: UiSender) {
    if hwnd == 0 {
        return;
    }
    if let Ok(mut guard) = SENDER.lock()
        && guard.is_none()
    {
        *guard = Some(tx);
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
        if prev != 0
            && let Ok(mut hooks) = HOOKS.lock()
        {
            hooks.push(Hook {
                hwnd,
                old: prev,
                kind,
            });
        }
    }
}

// ---- Dark theme for native popup menus -------------------------------------
// Slint shows context menus as native Win32 popup menus (muda /
// TrackPopupMenu). Windows only draws those dark when the process opts in
// through the undocumented uxtheme exports (the ones muda's menu bar uses).
// The app UI is always dark, so ask for ForceDark regardless of the Windows
// "app mode" setting; builds without these exports keep the default menu.

const UXTHEME_ALLOW_DARK_MODE_FOR_WINDOW: u16 = 133;
const UXTHEME_SET_PREFERRED_APP_MODE: u16 = 135;
const UXTHEME_FLUSH_MENU_THEMES: u16 = 136;
const PREFERRED_APP_MODE_FORCE_DARK: i32 = 2;

type AllowDarkModeForWindowFn = unsafe extern "system" fn(Hwnd, i32) -> i32;
type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
type FlushMenuThemesFn = unsafe extern "system" fn();

struct DarkModeProcs {
    allow_window: AllowDarkModeForWindowFn,
    set_app_mode: SetPreferredAppModeFn,
    flush_menu_themes: FlushMenuThemesFn,
}

unsafe fn uxtheme_proc(ordinal: u16) -> isize {
    // uxtheme.dll is loaded because `SetWindowTheme` is a normal import.
    let module = unsafe { GetModuleHandleW(wide("uxtheme.dll").as_ptr()) };
    if module == 0 {
        return 0;
    }
    unsafe { GetProcAddress(module, ordinal as usize as *const u8) }
}

/// Resolves the uxtheme exports once; `None` when the Windows build lacks
/// them (then menus keep the system default).
fn dark_mode_procs() -> Option<&'static DarkModeProcs> {
    static PROCS: std::sync::OnceLock<Option<DarkModeProcs>> = std::sync::OnceLock::new();
    PROCS
        .get_or_init(|| unsafe {
            let set_app_mode = uxtheme_proc(UXTHEME_SET_PREFERRED_APP_MODE);
            let flush_menu_themes = uxtheme_proc(UXTHEME_FLUSH_MENU_THEMES);
            let allow_window = uxtheme_proc(UXTHEME_ALLOW_DARK_MODE_FOR_WINDOW);
            if set_app_mode == 0 || flush_menu_themes == 0 || allow_window == 0 {
                return None;
            }
            Some(DarkModeProcs {
                allow_window: std::mem::transmute::<isize, AllowDarkModeForWindowFn>(allow_window),
                set_app_mode: std::mem::transmute::<isize, SetPreferredAppModeFn>(set_app_mode),
                flush_menu_themes: std::mem::transmute::<isize, FlushMenuThemesFn>(
                    flush_menu_themes,
                ),
            })
        })
        .as_ref()
}

/// Process-wide: make native popup menus (Slint context menus) use the dark
/// theme. Call once before the windows are shown.
pub fn enable_dark_menus() {
    let Some(procs) = dark_mode_procs() else {
        return;
    };
    unsafe {
        (procs.set_app_mode)(PREFERRED_APP_MODE_FORCE_DARK);
        (procs.flush_menu_themes)();
    }
}

/// Per window: allow dark mode and apply the dark explorer theme, so popup
/// menus owned by this window draw dark.
fn apply_dark_window(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    let Some(procs) = dark_mode_procs() else {
        return;
    };
    unsafe {
        (procs.allow_window)(hwnd, 1);
        let theme = wide("DarkMode_Explorer");
        SetWindowTheme(hwnd, theme.as_ptr(), std::ptr::null());
    }
}

/// Main app window: mouse back/forward buttons, and wheel = volume while a
/// video plays. All other messages go to winit/Slint as before.
pub fn install_shell_hook(hwnd: Hwnd, tx: UiSender) {
    if hwnd != 0 {
        SHELL_HWND.store(hwnd, Ordering::SeqCst);
        apply_dark_window(hwnd);
    }
    hook(hwnd, KIND_SHELL, tx);
}

/// Player bar window: mouse back/forward, and wheel = volume (unless the menu
/// is open, then the wheel scrolls the menu list).
pub fn hook_bar_window(hwnd: Hwnd, tx: UiSender) {
    // The bar belongs to the player, not a separate app window: it is an owned
    // window of the main window (so it minimizes, hides and moves with it and
    // never floats over other apps), stays out of the taskbar and Alt+Tab, and
    // is not topmost. WS_EX_LAYERED lets set_bar_transparency blend the bar
    // with the video behind it (alpha 255 = the normal solid bar).
    if hwnd != 0 {
        BAR_HWND.store(hwnd, Ordering::SeqCst);
        BAR_REGION_KEY.store(0, Ordering::SeqCst);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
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
        apply_bar_transparency(hwnd);
    }
    hook(hwnd, KIND_BAR, tx);
}

/// Bar height (physical pixels) set by the Slint layout; used to keep the bar
/// at the bottom edge of the main window while the user drags or resizes it.
pub fn set_bar_height(h: u32) {
    BAR_H.store(h, Ordering::SeqCst);
}

/// Shape of the bar window (physical pixels): window size `bw` x `bh`,
/// left-docked subtitle panel `panel_w` wide from the top and full-width
/// bottom strip `strip_h` tall. Zero `panel_w` means the plain rectangular
/// window. The shape is stored for `sync_player` and applied to the window
/// region right away; redundant calls (same shape) are ignored.
pub fn set_bar_shape(bw: i32, bh: i32, panel_w: u32, strip_h: u32) {
    if bw <= 0 || bh <= 0 {
        return;
    }
    BAR_PANEL_W.store(panel_w, Ordering::SeqCst);
    BAR_STRIP_H.store(strip_h, Ordering::SeqCst);
    apply_bar_region(bw, bh);
}

/// Win32 alpha byte for a transparency percent (0 = solid, 100 = invisible).
fn bar_alpha_for_transparency(percent: u32) -> u8 {
    let solid = 100u32.saturating_sub(percent.min(100));
    ((solid * 255 + 50) / 100) as u8
}

/// Makes the player bar window see-through (percent 0..=100; 0 = solid):
/// WS_EX_LAYERED + LWA_ALPHA blends the whole bar with the video behind it.
/// Stored for the next `hook_bar_window`; applied at once when the bar exists.
pub fn set_bar_transparency(percent: u32) {
    let alpha = bar_alpha_for_transparency(percent) as u32;
    if BAR_ALPHA.swap(alpha, Ordering::SeqCst) == alpha {
        return;
    }
    let bar = BAR_HWND.load(Ordering::SeqCst);
    if bar != 0 {
        apply_bar_transparency(bar);
    }
}

fn apply_bar_transparency(bar: Hwnd) {
    let alpha = BAR_ALPHA.load(Ordering::SeqCst);
    unsafe {
        if IsWindow(bar) == 0 {
            return;
        }
        let ex = GetWindowLongPtrW(bar, GWL_EXSTYLE);
        if ex & WS_EX_LAYERED == 0 {
            SetWindowLongPtrW(bar, GWL_EXSTYLE, ex | WS_EX_LAYERED);
        }
        SetLayeredWindowAttributes(bar, 0, alpha as u8, LWA_ALPHA);
    }
}

/// Last region shape applied to the bar window (mixes the window handle and
/// the four sizes). A DPI move can change the panel and strip pixels without
/// changing the physical window size, so the region follows every change of
/// the shape, not only of the physical size.
static BAR_REGION_KEY: AtomicU64 = AtomicU64::new(0);

/// Applies the stored panel shape to the bar window of size `bw` x `bh`: the
/// video area right of the panel and above the bottom strip is cut out of
/// the window region, so the Slint window can stay full-size (full-width
/// bottom controls) while the video surface in the cut-out stays visible and
/// receives its own clicks.
fn apply_bar_region(bw: i32, bh: i32) {
    let bar = BAR_HWND.load(Ordering::SeqCst);
    if bar == 0 || bw <= 0 || bh <= 0 {
        return;
    }
    let panel_w = BAR_PANEL_W.load(Ordering::SeqCst) as i32;
    let strip_h = BAR_STRIP_H.load(Ordering::SeqCst) as i32;
    let mut key: u64 = (bar as u64) ^ 0x9E37_79B9_7F4A_7C15;
    for v in [
        bw as u64,
        bh as u64,
        panel_w.max(0) as u64,
        strip_h.max(0) as u64,
    ] {
        key = (key ^ v).wrapping_mul(0x0000_0100_0000_01B3);
    }
    if key == BAR_REGION_KEY.load(Ordering::SeqCst) {
        return;
    }
    unsafe {
        if IsWindow(bar) == 0 {
            return;
        }
        if panel_w <= 0 || panel_w >= bw || strip_h <= 0 || strip_h >= bh {
            if SetWindowRgn(bar, 0, 1) != 0 {
                BAR_REGION_KEY.store(key, Ordering::SeqCst);
            }
            return;
        }
        let rgn = CreateRectRgn(0, 0, bw, bh);
        if rgn == 0 {
            return;
        }
        let cut = CreateRectRgn(panel_w, 0, bw, bh - strip_h);
        if cut != 0 {
            CombineRgn(rgn, rgn, cut, RGN_DIFF);
            DeleteObject(cut);
        }
        if SetWindowRgn(bar, rgn, 1) == 0 {
            DeleteObject(rgn);
        } else {
            BAR_REGION_KEY.store(key, Ordering::SeqCst);
        }
    }
}

/// Player closed: forget the bar and video windows until the next playback.
pub fn release_bar() {
    BAR_HWND.store(0, Ordering::SeqCst);
    BAR_H.store(0, Ordering::SeqCst);
    BAR_PANEL_W.store(0, Ordering::SeqCst);
    BAR_STRIP_H.store(0, Ordering::SeqCst);
    BAR_REGION_KEY.store(0, Ordering::SeqCst);
}

/// Next-episode card window: owned by the main window like the bar (no
/// taskbar button, never topmost) and hooked like the bar, so keys, wheel and
/// back/forward keep working while the card has focus.
pub fn hook_banner_window(hwnd: Hwnd, tx: UiSender) {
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
pub fn install_subclass(hwnd: Hwnd, tx: UiSender) {
    touch();
    set_cursor_hidden(false);
    VIDEO_HOST.store(hwnd, Ordering::SeqCst);
    MPV_CHILD.store(0, Ordering::SeqCst);
    hook(hwnd, KIND_VIDEO, tx);
}

/// All child windows (mpv's own drawing window) get wheel = volume and
/// back/forward, without touching clicks or keys that mpv may forward itself.
pub fn hook_child_windows(parent: Hwnd, tx: UiSender) {
    if parent == 0 {
        return;
    }
    unsafe extern "system" fn collect(h: Hwnd, lparam: isize) -> i32 {
        let tx = unsafe { &*(lparam as *const UiSender) };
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
        EnumChildWindows(parent, Some(collect), &tx as *const UiSender as isize);
    }
}

/// Removes the video hooks (host child + mpv child). Shell and bar hooks stay.
pub fn release_subclass() {
    set_cursor_hidden(false);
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

/// Places the video host at `(x, y, w, h)` in client coordinates (physical
/// pixels) and fits mpv's drawing child to it. Called from `tick_player`
/// whenever the video rectangle changes (the Subtitle menu docking moves the
/// video right of the panel) and from `sync_player` while Windows' modal
/// move/resize loop blocks the Slint event loop.
pub fn place_video(x: i32, y: i32, w: u32, h: u32) {
    let host = VIDEO_HOST.load(Ordering::SeqCst);
    if host == 0 {
        return;
    }
    unsafe {
        if IsWindow(host) == 0 {
            return;
        }
        SetWindowPos(
            host,
            0,
            x,
            y,
            w as i32,
            h as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let mpv = MPV_CHILD.load(Ordering::SeqCst);
        if mpv != 0 && IsWindow(mpv) != 0 {
            // Child of the video host: coordinates are relative to it.
            SetWindowPos(
                mpv,
                0,
                0,
                0,
                w as i32,
                h as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Glues the bar to the bottom of the main window and keeps the video surface
/// filling its client area (or the cut-out next to the left-docked subtitle
/// panel). Called straight from the main window procedure so it also runs
/// inside Windows' modal move/resize loop, where the Slint event loop (and so
/// `tick_player`) is blocked.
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
        // grows taller than the window (a full-height subtitle menu on a
        // short window).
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
            apply_bar_region(bw, bh);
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
        // The video surface fills the client area, or while the Subtitle
        // menu is open only the area right of the left-docked panel and
        // above the bottom controls (same rule as `Ctl::video_rect`, which
        // moves the surface from the UI thread on menu changes).
        let (vx, vy, vw, vh) = super::video_area(
            cw as i32,
            ch as i32,
            BAR_PANEL_W.load(Ordering::SeqCst) as i32,
            BAR_STRIP_H.load(Ordering::SeqCst) as i32,
        );
        place_video(vx, vy, vw, vh);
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

/// True while a border resize drag of the main window is running (the
/// player bar stays visible and reflows during it).
pub fn size_drag_active() -> bool {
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
        // Live TV channel up/down (ignored during normal playback).
        0x21 => Some(VideoAction::PrevChannel),
        0x22 => Some(VideoAction::NextChannel),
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
        if let Ok(guard) = SENDER.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(Msg::Video(action));
        }
    };
    let send_nav = |action: NavAction| {
        if let Ok(guard) = SENDER.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(Msg::Nav(action));
        }
    };
    let send_tray = |action: TrayAction| {
        if let Ok(guard) = SENDER.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(Msg::Tray(action));
        }
    };
    // A second start (for example the pinned taskbar link while the main
    // window is hidden in the tray) asks this running instance to show its
    // window and then exits before it opens the database or the cache.
    let restore_msg = RESTORE_MESSAGE.load(Ordering::SeqCst);
    if restore_msg != 0 && msg == restore_msg && kind == KIND_SHELL {
        send_tray(TrayAction::Show);
        return 0;
    }
    // Hide the mouse pointer over the video while it rests still on the
    // picture (CURSOR_HIDDEN is set by tick_player). Windows asks the window
    // under the pointer for its cursor with WM_SETCURSOR on every move, so
    // answering with a null cursor keeps the pointer hidden over the video
    // host and mpv's drawing child. The bar, menus and the next-episode card
    // fall through and keep their normal cursor.
    if msg == WM_SETCURSOR
        && (lparam & 0xFFFF) == HTCLIENT
        && CURSOR_HIDDEN.load(Ordering::SeqCst)
        && matches!(kind, KIND_VIDEO | KIND_MPV | KIND_SHELL)
    {
        unsafe {
            SetCursor(0);
        }
        return 1;
    }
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
    if msg == WM_QUERYENDSESSION {
        SESSION_ENDING.store(true, Ordering::SeqCst);
    } else if msg == WM_ENDSESSION {
        if wparam == 0 {
            SESSION_ENDING.store(false, Ordering::SeqCst);
        } else if kind == KIND_SHELL {
            tray_remove(hwnd);
        }
    }
    let taskbar_created = TASKBAR_CREATED.load(Ordering::SeqCst);
    if taskbar_created != 0 && msg == taskbar_created {
        // Explorer restarted: register the icon again.
        if kind == KIND_SHELL && TRAY_ENABLED.load(Ordering::SeqCst) {
            TRAY_ADDED.store(false, Ordering::SeqCst);
            tray_add(hwnd);
        }
        return 0;
    }
    match msg {
        // Minimize and close can hide the window in the tray instead of
        // going to the taskbar or ending the app.
        WM_SYSCOMMAND
            if kind == KIND_SHELL
                && (wparam & SC_MASK) == SC_MINIMIZE
                && tray_armed() =>
        {
            send_tray(TrayAction::Hide);
            return 0;
        }
        WM_CLOSE
            if kind == KIND_SHELL
                && tray_armed()
                && CLOSE_TO_TRAY.load(Ordering::SeqCst)
                && !SESSION_ENDING.load(Ordering::SeqCst) =>
        {
            send_tray(TrayAction::Hide);
            return 0;
        }
        // A normal close is handled by the UI thread so the player can save
        // and flush its last progress before the event loop ends. DefWindowProc
        // would destroy the window (and stop the loop) before that. During
        // Windows shutdown the default close still runs at once.
        WM_CLOSE
            if kind == KIND_SHELL && !SESSION_ENDING.load(Ordering::SeqCst) =>
        {
            send_tray(TrayAction::Exit);
            return 0;
        }
        // Classic tray callback: lParam is the mouse message. Left click
        // opens the window; right click opens the tray menu.
        WM_TRAY_CALLBACK if kind == KIND_SHELL => {
            if !TRAY_MENU_ACTIVE.load(Ordering::SeqCst) {
                match (lparam as usize & 0xFFFF) as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => send_tray(TrayAction::Show),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_tray_menu(hwnd),
                    _ => {}
                }
            }
            return 0;
        }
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
            unsafe {
                SetFocus(hwnd);
            }
            if !HOLD_TO_SPEED_ENABLED.load(Ordering::SeqCst) {
                // Hold-to-speed is off: every press is a plain pause click,
                // also when the button stays down for a while.
                HOLD_PRESS_ACTIVE.store(false, Ordering::SeqCst);
                HOLD_SPEED_ON.store(false, Ordering::SeqCst);
                send_video(VideoAction::TogglePause);
                return 0;
            }
            // The click is decided on release: a short press toggles pause, a
            // press held for HOLD_SPEED_MS plays fast until the button is
            // released.
            HOLD_PRESS_ACTIVE.store(true, Ordering::SeqCst);
            HOLD_SPEED_ON.store(false, Ordering::SeqCst);
            unsafe {
                SetCapture(hwnd);
                SetTimer(hwnd, TIMER_HOLD_SPEED, HOLD_SPEED_MS, None);
            }
            return 0;
        }
        WM_TIMER if kind == KIND_VIDEO && wparam == TIMER_HOLD_SPEED => {
            unsafe {
                KillTimer(hwnd, TIMER_HOLD_SPEED);
            }
            if HOLD_PRESS_ACTIVE.load(Ordering::SeqCst)
                && !HOLD_SPEED_ON.swap(true, Ordering::SeqCst)
            {
                send_video(VideoAction::HoldSpeedStart);
            }
            return 0;
        }
        WM_LBUTTONUP if kind == KIND_VIDEO => {
            unsafe {
                KillTimer(hwnd, TIMER_HOLD_SPEED);
            }
            // The release after WM_LBUTTONDBLCLK has no matching press here.
            if !HOLD_PRESS_ACTIVE.swap(false, Ordering::SeqCst) {
                return 0;
            }
            let was_hold = HOLD_SPEED_ON.swap(false, Ordering::SeqCst);
            unsafe {
                let _ = ReleaseCapture();
            }
            touch();
            if was_hold {
                send_video(VideoAction::HoldSpeedEnd);
            } else {
                send_video(VideoAction::TogglePause);
            }
            return 0;
        }
        WM_CAPTURECHANGED if kind == KIND_VIDEO => {
            unsafe {
                KillTimer(hwnd, TIMER_HOLD_SPEED);
            }
            HOLD_PRESS_ACTIVE.store(false, Ordering::SeqCst);
            if HOLD_SPEED_ON.swap(false, Ordering::SeqCst) {
                send_video(VideoAction::HoldSpeedEnd);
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
        // Shortcuts on the main window (not during playback, where the
        // player keys below take over). Alt+Left arrives as WM_SYSKEYDOWN
        // because Alt is a system key. Unhandled keys fall through to Slint.
        WM_KEYDOWN | WM_SYSKEYDOWN
            if kind == KIND_SHELL && !PLAYER_ACTIVE.load(Ordering::SeqCst) =>
        {
            let vk = wparam as u32;
            let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
            let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
            // Windows reports AltGr as Ctrl+Alt. AltGr combinations type
            // characters (for example @ = AltGr+2 on a Danish keyboard), so
            // the Ctrl shortcuts need Ctrl without Alt; AltGr keys fall
            // through to the focused text field.
            if ctrl && !alt && vk == VK_F {
                touch();
                send_nav(NavAction::Shortcut(2));
                return 0;
            }
            if ctrl && !alt && (VK_1..=VK_6).contains(&vk) {
                touch();
                send_nav(NavAction::Shortcut((vk - VK_1 + 1) as u8));
                return 0;
            }
            if alt && vk == VK_LEFT {
                touch();
                send_nav(NavAction::Back);
                return 0;
            }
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

/// True when the topmost window under the cursor is the main window itself
/// (the video surface: video host or mpv's drawing child), not the bar, the
/// next-episode card or another app.
pub fn cursor_on_video(hwnd: Hwnd, cursor: (i32, i32)) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let under = WindowFromPoint(Point {
            x: cursor.0,
            y: cursor.1,
        });
        if under == 0 {
            return false;
        }
        GetAncestor(under, GA_ROOT) == hwnd
    }
}

/// True when the topmost window under the cursor belongs to the player: the
/// main window (video host / mpv child) or one of its owned windows (bar,
/// next-episode card). An overlapping window from another app returns false,
/// so hovering the player never reveals the bar over another app.
pub fn cursor_on_player(hwnd: Hwnd, cursor: (i32, i32)) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let under = WindowFromPoint(Point {
            x: cursor.0,
            y: cursor.1,
        });
        if under == 0 {
            return false;
        }
        let root = GetAncestor(under, GA_ROOT);
        if root == hwnd {
            return true;
        }
        let bar = BAR_HWND.load(Ordering::SeqCst);
        let banner = BANNER_HWND.load(Ordering::SeqCst);
        root == bar || root == banner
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

/// Hides the main window in the tray with Win32 directly, so Slint does not
/// treat the last window as closed and end the event loop.
pub fn hide_main(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// Brings a hidden or minimized main window back without changing a maximized
/// window to normal size. Used when the tray icon opens the app.
pub fn show_and_focus(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide(dst: &mut [u16], text: &str) {
    dst.fill(0);
    let cap = dst.len().saturating_sub(1);
    for (slot, unit) in dst.iter_mut().take(cap).zip(text.encode_utf16()) {
        *slot = unit;
    }
}

fn send_tray(action: TrayAction) {
    if let Ok(guard) = SENDER.lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.send(Msg::Tray(action));
    }
}

/// Loads the small Nuvio icon embedded in the exe (resource id 1). Falls back
/// to the stock application icon when the resource is missing.
unsafe fn tray_icon() -> isize {
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
    let icon = unsafe {
        LoadImageW(
            hinst,
            TRAY_RESOURCE_ICON as *const u16,
            IMAGE_ICON,
            cx,
            cy,
            LR_SHARED,
        )
    };
    if icon != 0 {
        icon
    } else {
        unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) }
    }
}

fn tray_add(hwnd: Hwnd) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        if IsWindow(hwnd) == 0 {
            return false;
        }
        if TASKBAR_CREATED.load(Ordering::SeqCst) == 0 {
            let name = wide("TaskbarCreated");
            let msg = RegisterWindowMessageW(name.as_ptr());
            if msg != 0 {
                TASKBAR_CREATED.store(msg, Ordering::SeqCst);
            }
        }
        let mut nid = NotifyIconDataW::new(hwnd);
        nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.u_callback_message = WM_TRAY_CALLBACK;
        nid.h_icon = tray_icon();
        copy_wide(&mut nid.sz_tip, "Nuvio-rust");
        if TRAY_ADDED.load(Ordering::SeqCst) && Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 {
            return true;
        }
        TRAY_ADDED.store(false, Ordering::SeqCst);
        if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
            TRAY_ADDED.store(true, Ordering::SeqCst);
        }
        TRAY_ADDED.load(Ordering::SeqCst)
    }
}

pub fn tray_remove(hwnd: Hwnd) {
    let hwnd = if hwnd != 0 {
        hwnd
    } else {
        SHELL_HWND.load(Ordering::SeqCst)
    };
    if hwnd == 0 || !TRAY_ADDED.swap(false, Ordering::SeqCst) {
        return;
    }
    let nid = NotifyIconDataW::new(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

// ---- Single instance -------------------------------------------------------
// Only one Nuvio-rust runs per Windows session. A second start (the pinned
// taskbar link, the desktop shortcut or nuvio-rust.exe) must not open the
// database and cache again; it asks the running instance to show its window
// and exits. That also brings back a window hidden in the system tray.

/// Claims the per-session single-instance mutex. Returns false when another
/// Nuvio-rust already runs in this session. The handle stays open for the
/// whole process, so Windows releases the mutex when the app exits. Also
/// registers the message the running instance listens for.
pub fn claim_single_instance() -> bool {
    let restore = wide("NuvioRustRestoreWindow");
    let msg = unsafe { RegisterWindowMessageW(restore.as_ptr()) };
    if msg != 0 {
        RESTORE_MESSAGE.store(msg, Ordering::SeqCst);
    }
    let name = wide("Local\\NuvioRustSingleInstance");
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle == 0 {
        // No mutex means the check is unavailable; never block startup.
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) };
        return false;
    }
    INSTANCE_MUTEX.store(handle, Ordering::SeqCst);
    true
}

/// Tells the running instance to show and focus its main window. Called by a
/// second start right before it exits. The foreground right is passed on so
/// the window really comes to the front.
pub fn signal_running_instance() {
    let msg = RESTORE_MESSAGE.load(Ordering::SeqCst);
    if msg == 0 {
        return;
    }
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(HWND_BROADCAST, msg, 0, 0);
    }
}

/// Shows or removes the tray icon. While on, minimizing hides the main window
/// in the tray instead of the taskbar. Returns false when the icon could not be
/// registered; then the setting is left off so the window is never hidden
/// without an icon to restore it.
pub fn set_tray_enabled(hwnd: Hwnd, on: bool) -> bool {
    if on {
        let hwnd = if hwnd != 0 {
            hwnd
        } else {
            SHELL_HWND.load(Ordering::SeqCst)
        };
        TRAY_ENABLED.store(true, Ordering::SeqCst);
        let added = tray_add(hwnd);
        if !added {
            TRAY_ENABLED.store(false, Ordering::SeqCst);
        }
        added
    } else {
        TRAY_ENABLED.store(false, Ordering::SeqCst);
        tray_remove(hwnd);
        true
    }
}

pub fn set_close_to_tray(on: bool) {
    CLOSE_TO_TRAY.store(on, Ordering::SeqCst);
}

pub fn set_tray_lang(en: bool) {
    TRAY_LANG_EN.store(en, Ordering::SeqCst);
}

fn show_tray_menu(hwnd: Hwnd) {
    if TRAY_MENU_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let en = TRAY_LANG_EN.load(Ordering::SeqCst);
    let open = wide(if en {
        "Open Nuvio-rust"
    } else {
        "Åbn Nuvio-rust"
    });
    let exit = wide(if en { "Exit" } else { "Afslut" });
    unsafe {
        let menu = CreatePopupMenu();
        if menu != 0 {
            AppendMenuW(menu, MF_STRING, TRAY_MENU_OPEN as usize, open.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, TRAY_MENU_EXIT as usize, exit.as_ptr());
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            // The menu needs the owning window in front so it closes when the
            // user clicks outside it.
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            match cmd as u32 {
                TRAY_MENU_OPEN => send_tray(TrayAction::Show),
                TRAY_MENU_EXIT => send_tray(TrayAction::Exit),
                _ => {}
            }
        }
    }
    TRAY_MENU_ACTIVE.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod bar_transparency_tests {
    use super::bar_alpha_for_transparency;

    #[test]
    fn transparency_percent_maps_to_window_alpha() {
        assert_eq!(bar_alpha_for_transparency(0), 255);
        assert_eq!(bar_alpha_for_transparency(50), 128);
        assert_eq!(bar_alpha_for_transparency(80), 51);
        assert_eq!(bar_alpha_for_transparency(100), 0);
        assert_eq!(bar_alpha_for_transparency(150), 0);
    }
}
