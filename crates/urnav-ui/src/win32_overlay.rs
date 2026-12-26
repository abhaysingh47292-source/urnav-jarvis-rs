//! Native Windows 11 Dynamic Island overlay controller:
//! - Borderless, always-on-top, non-taskbar, non-focus-stealing styles
//!   (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`)
//! - Own-window capture exclusion (`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`)
//! - Real DWM Acrylic/Mica backdrop + rounded corners + `SetWindowCompositionAttribute` fallback
//! - Zero-stutter `WM_NCHITTEST` (`HTTRANSPARENT` outside active pill rect) + dynamic
//!   `WS_EX_TRANSPARENT` toggle + cursor hit polling so hover expand (80ms) and leave
//!   collapse (180ms) work across ALL desktop processes with zero bounce
//! - Global `Alt+Space` activation hotkey (`RegisterHotKey` / `WM_HOTKEY`)

#![cfg(target_os = "windows")]

use std::ffi::CStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

const GWL_EXSTYLE: i32 = -20;
const GWLP_WNDPROC: i32 = -4;
const WS_EX_TOPMOST: isize = 0x0000_0008;
const WS_EX_TRANSPARENT: isize = 0x0000_0020;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
const WM_NCHITTEST: u32 = 0x0084;
const WM_HOTKEY: u32 = 0x0312;
const HTTRANSPARENT: isize = -1;
const MOD_ALT: u32 = 0x0001;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_SPACE: u32 = 0x20;
const HOTKEY_ALT_SPACE_ID: i32 = 0x5552;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const HWND_TOPMOST: isize = -1;

type WndProc = Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Margins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut core::ffi::c_void,
    cb_data: usize,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
    fn SetWindowPos(hwnd: isize, insert_after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    fn CallWindowProcW(prev: WndProc, hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn ScreenToClient(hwnd: isize, pt: *mut Point) -> i32;
    fn RegisterHotKey(hwnd: isize, id: i32, modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        val: *const core::ffi::c_void,
        cb: u32,
    ) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, proc_name: *const u8) -> *const core::ffi::c_void;
}

static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static HIT_RECT_PX: Mutex<[i32; 4]> = Mutex::new([0, 0, 920, 490]);
static HOTKEY_FIRED: AtomicBool = AtomicBool::new(false);

fn point_in_rect(x: i32, y: i32, r: [i32; 4]) -> bool {
    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
}

unsafe extern "system" fn overlay_wndproc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_HOTKEY && wparam as i32 == HOTKEY_ALT_SPACE_ID {
        HOTKEY_FIRED.store(true, Ordering::Release);
        return 0;
    }
    if msg == WM_NCHITTEST {
        let sx = (lparam & 0xFFFF) as i16 as i32;
        let sy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let mut pt = Point { x: sx, y: sy };
        if unsafe { ScreenToClient(hwnd, &mut pt) } != 0
            && let Ok(rect) = HIT_RECT_PX.lock()
            && !point_in_rect(pt.x, pt.y, *rect)
        {
            return HTTRANSPARENT;
        }
    }
    let prev_raw = PREV_WNDPROC.load(Ordering::Acquire);
    let prev: WndProc = if prev_raw == 0 {
        None
    } else {
        Some(unsafe { core::mem::transmute::<isize, unsafe extern "system" fn(isize, u32, usize, isize) -> isize>(prev_raw) })
    };
    unsafe { CallWindowProcW(prev, hwnd, msg, wparam, lparam) }
}

pub struct Win32OverlayController {
    hwnd: isize,
    last_transparent: bool,
    last_noactivate: bool,
    hotkey_registered: bool,
}

impl Win32OverlayController {
    pub fn attach(window: &Window) -> Option<Self> {
        let Ok(handle) = window.window_handle() else { return None };
        let RawWindowHandle::Win32(w) = handle.as_raw() else { return None };
        let hwnd = w.hwnd.get();

        unsafe {
            // 1. Always-on-top, hidden from taskbar/Alt-Tab, non-focus-stealing when collapsed
            let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next = cur | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);

            // 2. Own-window capture exclusion so Vision captures never see Urnav itself
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);

            // 3. Extend glass frame + DWM Acrylic backdrop + rounded corners
            let margins = Margins {
                cx_left_width: -1,
                cx_right_width: -1,
                cy_top_height: -1,
                cy_bottom_height: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let backdrop_acrylic: u32 = 3; // DWMSBT_TRANSIENTWINDOW
            let corner_round: u32 = 2; // DWMWCP_ROUND
            let dwm_res = DwmSetWindowAttribute(hwnd, 38, (&backdrop_acrylic as *const u32).cast(), 4);
            let _ = DwmSetWindowAttribute(hwnd, 33, (&corner_round as *const u32).cast(), 4);
            if dwm_res != 0 {
                apply_acrylic_fallback(hwnd);
            }

            // 4. Subclass for WM_NCHITTEST pass-through + Alt+Space global hotkey
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, overlay_wndproc as *const () as usize as isize);
            PREV_WNDPROC.store(prev, Ordering::Release);

            // 5. Global Alt+Space hotkey
            let hotkey_registered = RegisterHotKey(hwnd, HOTKEY_ALT_SPACE_ID, MOD_ALT | MOD_NOREPEAT, VK_SPACE) != 0;

            Some(Self {
                hwnd,
                last_transparent: false,
                last_noactivate: true,
                hotkey_registered,
            })
        }
    }

    /// Consumes a pending `Alt+Space` global hotkey trigger.
    pub fn take_hotkey_fired(&self) -> bool {
        HOTKEY_FIRED.swap(false, Ordering::AcqRel)
    }

    /// Updates the active hit rect (physical client px), toggles cross-process click-through
    /// (`WS_EX_TRANSPARENT`) & focusability (`WS_EX_NOACTIVATE`), and returns whether the live
    /// OS cursor is currently inside the active pill/panel rect (for smooth zero-stutter hover).
    pub fn sync_frame(&mut self, rect_px: [i32; 4], want_focusable: bool) -> bool {
        if let Ok(mut g) = HIT_RECT_PX.lock() {
            *g = rect_px;
        }
        let mut cursor_inside = false;
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 && unsafe { ScreenToClient(self.hwnd, &mut pt) } != 0 {
            cursor_inside = point_in_rect(pt.x, pt.y, rect_px);
        }
        let want_transparent = !cursor_inside;
        let want_noactivate = !want_focusable;
        if want_transparent != self.last_transparent || want_noactivate != self.last_noactivate {
            unsafe {
                let mut ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                if want_transparent {
                    ex |= WS_EX_TRANSPARENT;
                } else {
                    ex &= !WS_EX_TRANSPARENT;
                }
                if want_noactivate {
                    ex |= WS_EX_NOACTIVATE;
                } else {
                    ex &= !WS_EX_NOACTIVATE;
                }
                ex |= WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
            }
            self.last_transparent = want_transparent;
            self.last_noactivate = want_noactivate;
        }
        cursor_inside
    }
}

impl Drop for Win32OverlayController {
    fn drop(&mut self) {
        unsafe {
            if self.hotkey_registered {
                let _ = UnregisterHotKey(self.hwnd, HOTKEY_ALT_SPACE_ID);
            }
            let prev = PREV_WNDPROC.swap(0, Ordering::AcqRel);
            if prev != 0 {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_WNDPROC, prev);
            }
        }
    }
}

/// Applies Windows 10/11 undocumented `SetWindowCompositionAttribute(ACCENT_ENABLE_ACRYLICBLURBEHIND)`
/// when `DWMWA_SYSTEMBACKDROP_TYPE` isn't supported.
unsafe fn apply_acrylic_fallback(hwnd: isize) {
    type SetWcaFn = unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;
    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let hmod = unsafe { GetModuleHandleW(user32.as_ptr()) };
    if hmod == 0 {
        return;
    }
    let name: &CStr = c"SetWindowCompositionAttribute";
    let fp = unsafe { GetProcAddress(hmod, name.as_ptr().cast()) };
    if fp.is_null() {
        return;
    }
    let set_wca: SetWcaFn = unsafe { core::mem::transmute(fp) };
    let mut policy = AccentPolicy {
        accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
        accent_flags: 2,
        gradient_color: 0x6612_1820, // subtle translucent dark obsidian tint (AABBGGRR)
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: 19, // WCA_ACCENT_POLICY
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: core::mem::size_of::<AccentPolicy>(),
    };
    let _ = unsafe { set_wca(hwnd, &mut data) };
}
