use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{Manager, WebviewWindow};

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const BS_FLAT: u32 = 0x0000_8000;
const LWA_ALPHA: u32 = 0x0000_0002;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const HWND_TOPMOST: isize = -1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const WM_COMMAND: u32 = 0x0111;
const COLOR_WINDOW: i32 = 5;

const ID_PIN: usize = 101;
const ID_FORWARD: usize = 102;
const ID_BACK: usize = 103;

static RESIZE_GEN: AtomicU64 = AtomicU64::new(0);
static TOOLBAR_HWND: AtomicIsize = AtomicIsize::new(0);
static PIN_BTN_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy)]
struct WinFrame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
    fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, alpha: u8, flags: u32) -> i32;
    fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut WinRect) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut WinRect) -> i32;
    fn RegisterClassW(wc: *const WndClassW) -> u16;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *const std::ffi::c_void,
    ) -> isize;
    fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn hwnd_of(window: &WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|h| h.0 as isize)
}

unsafe extern "system" fn toolbar_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_COMMAND {
        let id = wparam & 0xffff;
        if let Some(app) = super::APP.get() {
            match id {
                ID_PIN => {
                    super::super::flip_pin(app);
                }
                ID_FORWARD => {
                    if let Some(win) = app.get_webview_window(super::super::FEATURE) {
                        let _ = win.eval("window.history.forward()");
                    }
                }
                ID_BACK => {
                    if let Some(win) = app.get_webview_window(super::super::FEATURE) {
                        let _ = win.eval("window.history.back()");
                    }
                }
                _ => {}
            }
        }
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn ensure_toolbar(owner_hwnd: isize, scale: f64) {
    if TOOLBAR_HWND.load(Ordering::Relaxed) != 0 {
        return;
    }
    let class_name = wide("AskAnytimeWinTitlebar");
    let button_class = wide("BUTTON");
    let wc = WndClassW {
        style: 0,
        lpfn_wnd_proc: Some(toolbar_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: 0,
        h_icon: 0,
        h_cursor: 0,
        hbr_background: (COLOR_WINDOW + 1) as isize,
        lpsz_menu_name: std::ptr::null(),
        lpsz_class_name: class_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let h = (24.0 * scale).round() as i32;
    let pin_w = (40.0 * scale).round() as i32;
    let nav_w = (24.0 * scale).round() as i32;
    let gap = (4.0 * scale).round() as i32;
    let total_w = pin_w + gap + nav_w + gap + nav_w;

    let empty = wide("");
    let tb = unsafe {
        CreateWindowExW(
            (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED) as u32,
            class_name.as_ptr(),
            empty.as_ptr(),
            WS_POPUP,
            0,
            0,
            total_w,
            h,
            owner_hwnd,
            0,
            0,
            std::ptr::null(),
        )
    };
    if tb == 0 {
        return;
    }
    set_alpha(tb, 1.0);

    // Order after left title "随时问": 固定 (Pin) -> 前进 (Forward) -> 后退 (Back)
    let pin_label = wide("固定");
    let fwd_label = wide("→");
    let back_label = wide("←");

    let pin_btn = unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            pin_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_FLAT,
            0,
            0,
            pin_w,
            h,
            tb,
            ID_PIN as isize,
            0,
            std::ptr::null(),
        )
    };
    let _fwd_btn = unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            fwd_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_FLAT,
            pin_w + gap,
            0,
            nav_w,
            h,
            tb,
            ID_FORWARD as isize,
            0,
            std::ptr::null(),
        )
    };
    let _back_btn = unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            back_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_FLAT,
            pin_w + gap + nav_w + gap,
            0,
            nav_w,
            h,
            tb,
            ID_BACK as isize,
            0,
            std::ptr::null(),
        )
    };

    TOOLBAR_HWND.store(tb, Ordering::Relaxed);
    PIN_BTN_HWND.store(pin_btn, Ordering::Relaxed);
}

fn position_toolbar(owner_frame: WinFrame, scale: f64) {
    let tb = TOOLBAR_HWND.load(Ordering::Relaxed);
    if tb == 0 {
        return;
    }
    let h = (24.0 * scale).round() as i32;
    let pin_w = (40.0 * scale).round() as i32;
    let nav_w = (24.0 * scale).round() as i32;
    let gap = (4.0 * scale).round() as i32;
    let total_w = pin_w + gap + nav_w + gap + nav_w;

    // Place right after the left-aligned "随时问" title in the Windows titlebar.
    let x = (owner_frame.x + 82.0 * scale).round() as i32;
    let y = (owner_frame.y + 4.0 * scale).round() as i32;
    unsafe {
        SetWindowPos(tb, HWND_TOPMOST, x, y, total_w, h, SWP_NOACTIVATE);
    }
}

pub fn set_pin_icon(pinned: bool) {
    let btn = PIN_BTN_HWND.load(Ordering::Relaxed);
    if btn == 0 {
        return;
    }
    let text = wide(if pinned { "已固定" } else { "固定" });
    unsafe {
        SetWindowTextW(btn, text.as_ptr());
    }
}

pub fn sync_titlebar(window: &WebviewWindow) {
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let Some(frame) = get_rect(hwnd) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    position_toolbar(frame, scale);
}

fn ensure_layered_tool_window(hwnd: isize) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = style | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

fn get_rect(hwnd: isize) -> Option<WinFrame> {
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    Some(WinFrame {
        x: rect.left as f64,
        y: rect.top as f64,
        w: (rect.right - rect.left) as f64,
        h: (rect.bottom - rect.top) as f64,
    })
}

fn set_alpha(hwnd: isize, alpha: f64) {
    let byte = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, byte, LWA_ALPHA);
    }
}

fn set_topmost_pos(hwnd: isize, frame: WinFrame) {
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            frame.x.round() as i32,
            frame.y.round() as i32,
            frame.w.round() as i32,
            frame.h.round() as i32,
            SWP_NOACTIVATE,
        );
    }
}

pub fn prepare_feature(window: &WebviewWindow) {
    if let Some(hwnd) = hwnd_of(window) {
        ensure_layered_tool_window(hwnd);
        set_alpha(hwnd, 1.0);
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
        ensure_toolbar(hwnd, scale);
    }
}

pub fn restore_hidden(window: &WebviewWindow) {
    if let Some(hwnd) = hwnd_of(window) {
        set_alpha(hwnd, 1.0);
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
    let tb = TOOLBAR_HWND.load(Ordering::Relaxed);
    if tb != 0 {
        unsafe {
            ShowWindow(tb, SW_HIDE);
        }
    }
}

pub fn animate_feature(
    window: WebviewWindow,
    style: String,
    corner: super::super::Corner,
    showing: bool,
    generation: u64,
) {
    let Some(hwnd) = hwnd_of(&window) else {
        if showing {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
        return;
    };
    ensure_layered_tool_window(hwnd);
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    ensure_toolbar(hwnd, scale);
    let tb = TOOLBAR_HWND.load(Ordering::Relaxed);

    let Some(rest) = get_rect(hwnd) else {
        return;
    };
    let (away, duration_s, ease_out) = away_motion(&style, corner, rest, scale);

    if duration_s <= 0.0 {
        if showing {
            set_topmost_pos(hwnd, rest);
            set_alpha(hwnd, 1.0);
            unsafe {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            if tb != 0 {
                position_toolbar(rest, scale);
                set_alpha(tb, 1.0);
                unsafe {
                    ShowWindow(tb, SW_SHOWNOACTIVATE);
                }
            }
        } else {
            if tb != 0 {
                unsafe {
                    ShowWindow(tb, SW_HIDE);
                }
            }
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            set_topmost_pos(hwnd, rest);
            set_alpha(hwnd, 1.0);
        }
        return;
    }

    let (from, to, from_alpha, to_alpha) = if showing {
        (away, rest, 0.0, 1.0)
    } else {
        (rest, away, 1.0, 0.0)
    };

    if showing {
        set_alpha(hwnd, 0.0);
        set_topmost_pos(hwnd, from);
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        if tb != 0 {
            set_alpha(tb, 0.0);
            position_toolbar(from, scale);
            unsafe {
                ShowWindow(tb, SW_SHOWNOACTIVATE);
            }
        }
    }

    let duration = Duration::from_secs_f64(duration_s);
    std::thread::Builder::new()
        .name("win-anim".into())
        .spawn(move || {
            let start = Instant::now();
            loop {
                if let Some(app) = super::APP.get() {
                    if !super::super::generation_is(app, generation) {
                        return;
                    }
                }
                let raw = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
                let t = if ease_out {
                    1.0 - (1.0 - raw).powi(3)
                } else {
                    raw
                };
                let frame = lerp_frame(from, to, t);
                let alpha = from_alpha + (to_alpha - from_alpha) * t;
                set_topmost_pos(hwnd, frame);
                set_alpha(hwnd, alpha);
                if tb != 0 {
                    position_toolbar(frame, scale);
                    set_alpha(tb, alpha);
                }

                if raw >= 1.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(16));
            }

            if let Some(app) = super::APP.get() {
                if !super::super::generation_is(app, generation) {
                    return;
                }
            }
            if showing {
                set_topmost_pos(hwnd, rest);
                set_alpha(hwnd, 1.0);
                if tb != 0 {
                    position_toolbar(rest, scale);
                    set_alpha(tb, 1.0);
                }
            } else {
                if tb != 0 {
                    unsafe {
                        ShowWindow(tb, SW_HIDE);
                    }
                    set_alpha(tb, 1.0);
                }
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                set_topmost_pos(hwnd, rest);
                set_alpha(hwnd, 1.0);
            }
        })
        .ok();
}

pub fn resize_window_smooth(window: &WebviewWindow, content_height: f64) {
    let clamped = content_height.clamp(240.0, 591.0);
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let Some(current) = get_rect(hwnd) else {
        return;
    };
    let mut client = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let client_h = if unsafe { GetClientRect(hwnd, &mut client) } != 0 {
        (client.bottom - client.top) as f64
    } else {
        current.h
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    let chrome_h = (current.h - client_h).max(0.0);
    let target_h = (clamped * scale).round() + chrome_h;
    if (current.h - target_h).abs() < 2.0 {
        return;
    }

    let resize_gen = RESIZE_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let start_h = current.h;
    let x = current.x.round() as i32;
    let y = current.y.round() as i32;
    let w = current.w.round() as i32;

    std::thread::Builder::new()
        .name("win-resize".into())
        .spawn(move || {
            let start = Instant::now();
            let duration = Duration::from_millis(180);
            loop {
                if RESIZE_GEN.load(Ordering::Relaxed) != resize_gen {
                    return;
                }
                let raw = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
                let t = 1.0 - (1.0 - raw).powi(3);
                let h = (start_h + (target_h - start_h) * t).round() as i32;
                unsafe {
                    SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                if raw >= 1.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        })
        .ok();
}

fn lerp_frame(a: WinFrame, b: WinFrame, t: f64) -> WinFrame {
    WinFrame {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        w: a.w + (b.w - a.w) * t,
        h: a.h + (b.h - a.h) * t,
    }
}

fn away_motion(
    style: &str,
    corner: super::super::Corner,
    rest: WinFrame,
    scale: f64,
) -> (WinFrame, f64, bool) {
    let mut away = rest;
    match style {
        "slide-corner" => {
            let (sx, sy) = match corner {
                super::super::Corner::TopLeft => (-1.0, -1.0),
                super::super::Corner::TopRight => (1.0, -1.0),
                super::super::Corner::BottomLeft => (-1.0, 1.0),
                super::super::Corner::BottomRight => (1.0, 1.0),
            };
            away.x += sx * 56.0 * scale;
            away.y += sy * 56.0 * scale;
            (away, 0.22, true)
        }
        "scale-pop" => (scaled(rest, 0.86), 0.24, true),
        "fade-scale" => (scaled(rest, 0.92), 0.20, true),
        "sheet" => {
            away.y -= rest.h * 0.42;
            (away, 0.28, true)
        }
        "fade" => (rest, 0.18, false),
        "slide-side" => {
            let sx = match corner {
                super::super::Corner::TopLeft | super::super::Corner::BottomLeft => -1.0,
                super::super::Corner::TopRight | super::super::Corner::BottomRight => 1.0,
            };
            away.x += sx * 80.0 * scale;
            (away, 0.22, true)
        }
        "slide-vertical" => {
            let sy = match corner {
                super::super::Corner::TopLeft | super::super::Corner::TopRight => -1.0,
                super::super::Corner::BottomLeft | super::super::Corner::BottomRight => 1.0,
            };
            away.y += sy * 72.0 * scale;
            (away, 0.22, true)
        }
        "corner-bloom" => (anchored_corner(rest, corner, 0.72, 0.72), 0.24, true),
        "zoom-in" => (scaled(rest, 0.65), 0.26, true),
        "dock-genie" => (anchored_corner(rest, corner, 0.25, 0.45), 0.30, true),
        "none" => (rest, 0.0, false),
        _ => {
            away.y += match corner {
                super::super::Corner::TopLeft | super::super::Corner::TopRight => 16.0 * scale,
                super::super::Corner::BottomLeft | super::super::Corner::BottomRight => -16.0 * scale,
            };
            (away, 0.18, false)
        }
    }
}

fn anchored_corner(rest: WinFrame, corner: super::super::Corner, fw: f64, fh: f64) -> WinFrame {
    let w = rest.w * fw;
    let h = rest.h * fh;
    let x = match corner {
        super::super::Corner::TopLeft | super::super::Corner::BottomLeft => rest.x,
        super::super::Corner::TopRight | super::super::Corner::BottomRight => rest.x + rest.w - w,
    };
    let y = match corner {
        super::super::Corner::TopLeft | super::super::Corner::TopRight => rest.y,
        super::super::Corner::BottomLeft | super::super::Corner::BottomRight => rest.y + rest.h - h,
    };
    WinFrame { x, y, w, h }
}

fn scaled(rest: WinFrame, factor: f64) -> WinFrame {
    let w = rest.w * factor;
    let h = rest.h * factor;
    WinFrame {
        x: rest.x + (rest.w - w) / 2.0,
        y: rest.y + (rest.h - h) / 2.0,
        w,
        h,
    }
}
