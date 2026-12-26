use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::{Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, EnumFontFamiliesExW, GetDC, InvalidateRect, ReleaseDC,
    ScreenToClient, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE,
    FW_NORMAL, HFONT, LOGFONTW, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, SetWindowTheme, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX,
    TOOLTIPS_CLASSW, TTM_ADDTOOLW, TTM_NEWTOOLRECTW, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTF_SUBCLASS, TTTOOLINFOW, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DrawIconEx, GetClientRect, GetWindowLongPtrW, GetWindowRect,
    IsZoomed, LoadImageW, PostMessageW, SendMessageW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, DI_NORMAL, GWL_EXSTYLE, GWL_STYLE, HICON,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, HWND_TOPMOST, ICON_SMALL, ICON_SMALL2, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED,
    LWA_ALPHA, NCCALCSIZE_PARAMS, SIZE_MINIMIZED, SM_CXFRAME, SM_CXPADDEDBORDER, SM_CYFRAME,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, WINDOWPOS, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND, WM_GETICON, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT,
    WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WM_WINDOWPOSCHANGING, WS_CAPTION, WS_CLIPCHILDREN,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU, WS_THICKFRAME,
};

const TITLEBAR_HEIGHT_DIP: f64 = 32.0;
const CLOSE_BTN_WIDTH_DIP: f64 = 46.0;
const WIN11_ACTION_BTN_WIDTH_DIP: f64 = 34.0;
const WIN10_ACTION_BTN_WIDTH_DIP: f64 = 36.0;
const ROOT_SUBCLASS_ID: usize = 0x4154_0001;
const WRY_SUBCLASS_ID: usize = 0x4154_0002;

// Official Windows 10 (Segoe MDL2 Assets) & Windows 11 (Segoe Fluent Icons) glyphs
const GLYPH_BACK: &str = "\u{E72B}";
const GLYPH_FORWARD: &str = "\u{E72A}";
const GLYPH_PIN: &str = "\u{E718}";
const GLYPH_PINNED: &str = "\u{E840}";
const GLYPH_CLOSE: &str = "\u{E8BB}";

const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;

static RESIZE_GEN: AtomicU64 = AtomicU64::new(0);
static FEATURE_HWND: AtomicIsize = AtomicIsize::new(0);
static WRY_HWND: AtomicIsize = AtomicIsize::new(0);
static TOOLTIP_HWND: AtomicIsize = AtomicIsize::new(0);

static PINNED_STATE: AtomicBool = AtomicBool::new(false);
static CAN_GO_BACK: AtomicBool = AtomicBool::new(false);
static CAN_GO_FORWARD: AtomicBool = AtomicBool::new(false);
static IS_WIN11: OnceLock<bool> = OnceLock::new();
static ICON_FONT: OnceLock<&'static str> = OnceLock::new();
static TITLE_FONT: OnceLock<&'static str> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitlebarButton {
    Back = 1,
    Forward = 2,
    Pin = 3,
    Close = 4,
}

struct UiState {
    hovered: Option<TitlebarButton>,
    pressed: Option<TitlebarButton>,
    tracking_leave: bool,
    active: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            hovered: None,
            pressed: None,
            tracking_leave: false,
            active: true,
        }
    }
}

thread_local! {
    static WEBVIEW_CONTROLLER: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    static UI_STATE: RefCell<UiState> = RefCell::new(UiState::default());
}

#[derive(Clone, Copy)]
struct WinFrame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy)]
struct TitlebarLayout {
    height: i32,
    scale: f64,
    back: RECT,
    forward: RECT,
    pin: RECT,
    close: RECT,
    icon: RECT,
    title: RECT,
}

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);

#[derive(Clone, Copy)]
struct Rgba(u8, u8, u8, u8);

#[derive(Clone, Copy)]
struct Palette {
    bg: Rgb,
    hairline: Rgb,
    fg: Rgb,
    fg_disabled: Rgb,
    hover_fill: Rgba,
    pressed_fill: Rgba,
    pin_accent_fg: Rgb,
    pin_accent_bg: Rgba,
    pin_accent_hover_bg: Rgba,
    pin_accent_pressed_bg: Rgba,
    close_hover_bg: Rgb,
    close_pressed_bg: Rgb,
    close_hover_fg: Rgb,
}

#[repr(C)]
struct RtlOsVersionInfoW {
    dw_os_version_info_size: u32,
    dw_major_version: u32,
    dw_minor_version: u32,
    dw_build_number: u32,
    dw_platform_id: u32,
    sz_csd_version: [u16; 128],
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(info: *mut RtlOsVersionInfoW) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn hwnd_of(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|h| HWND(h.0 as *mut c_void))
}

fn is_windows_11() -> bool {
    *IS_WIN11.get_or_init(|| {
        let mut info = RtlOsVersionInfoW {
            dw_os_version_info_size: std::mem::size_of::<RtlOsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };
        if unsafe { RtlGetVersion(&mut info) } == 0 {
            info.dw_major_version > 10
                || (info.dw_major_version == 10 && info.dw_build_number >= 22000)
        } else {
            false
        }
    })
}

fn font_exists(name: &str) -> bool {
    unsafe extern "system" fn enum_cb(
        _elf: *const LOGFONTW,
        _tm: *const TEXTMETRICW,
        _font_type: u32,
        lparam: LPARAM,
    ) -> i32 {
        let found = unsafe { &mut *(lparam.0 as *mut bool) };
        *found = true;
        0
    }

    let mut lf = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    for (dst, src) in lf.lfFaceName.iter_mut().zip(name.encode_utf16()) {
        *dst = src;
    }
    let mut found = false;
    unsafe {
        let hdc = GetDC(None);
        if !hdc.is_invalid() {
            let _ = EnumFontFamiliesExW(
                hdc,
                &lf,
                Some(enum_cb),
                LPARAM(&mut found as *mut bool as isize),
                0,
            );
            let _ = ReleaseDC(None, hdc);
        }
    }
    found
}

fn icon_font_name() -> &'static str {
    *ICON_FONT.get_or_init(|| {
        if is_windows_11() && font_exists("Segoe Fluent Icons") {
            "Segoe Fluent Icons"
        } else if font_exists("Segoe MDL2 Assets") {
            "Segoe MDL2 Assets"
        } else if font_exists("Segoe Fluent Icons") {
            "Segoe Fluent Icons"
        } else {
            "Segoe UI Symbol"
        }
    })
}

fn title_font_name() -> &'static str {
    *TITLE_FONT.get_or_init(|| {
        if is_windows_11() && font_exists("Segoe UI Variable Small") {
            "Segoe UI Variable Small"
        } else if is_windows_11() && font_exists("Segoe UI Variable Text") {
            "Segoe UI Variable Text"
        } else {
            "Segoe UI"
        }
    })
}

fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = wide(subkey);
    let value_w = wide(value_name);
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        Some(data)
    } else {
        None
    }
}

fn is_dark_mode() -> bool {
    read_hkcu_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .map(|v| v == 0)
    .unwrap_or(false)
}

fn accent_rgb(dark: bool) -> Rgb {
    if let Some(abgr) = read_hkcu_dword(r"Software\Microsoft\Windows\DWM", "AccentColor") {
        let r = (abgr & 0xFF) as u8;
        let g = ((abgr >> 8) & 0xFF) as u8;
        let b = ((abgr >> 16) & 0xFF) as u8;
        let lum = 0.2126 * (r as f64) + 0.7152 * (g as f64) + 0.0722 * (b as f64);
        if dark {
            // Ensure high contrast on dark #202020 titlebar
            if lum < 155.0 {
                let mix = ((175.0 - lum) / 255.0).clamp(0.28, 0.58);
                return Rgb(
                    (r as f64 + (255.0 - r as f64) * mix).round() as u8,
                    (g as f64 + (255.0 - g as f64) * mix).round() as u8,
                    (b as f64 + (255.0 - b as f64) * mix).round() as u8,
                );
            }
            return Rgb(r, g, b);
        } else {
            // Ensure crisp legibility on light #F3F3F3 / #FFFFFF titlebar
            if lum > 140.0 {
                let factor = 0.72;
                return Rgb(
                    (r as f64 * factor).round() as u8,
                    (g as f64 * factor).round() as u8,
                    (b as f64 * factor).round() as u8,
                );
            }
            return Rgb(r, g, b);
        }
    }
    if dark {
        Rgb(96, 205, 255)
    } else {
        Rgb(0, 103, 192)
    }
}

fn palette_for(dark: bool, active: bool) -> Palette {
    let win11 = is_windows_11();
    let accent = accent_rgb(dark);
    if dark {
        Palette {
            bg: if win11 {
                Rgb(0x20, 0x20, 0x20)
            } else if active {
                Rgb(0x1F, 0x1F, 0x1F)
            } else {
                Rgb(0x2B, 0x2B, 0x2B)
            },
            hairline: if win11 {
                Rgb(0x2D, 0x2D, 0x2D)
            } else {
                Rgb(0x33, 0x33, 0x33)
            },
            fg: if active {
                Rgb(0xFF, 0xFF, 0xFF)
            } else {
                Rgb(0xC2, 0xC2, 0xC2)
            },
            fg_disabled: Rgb(0x5C, 0x5C, 0x5C),
            hover_fill: if win11 {
                Rgba(255, 255, 255, 16)
            } else {
                Rgba(255, 255, 255, 26)
            },
            pressed_fill: if win11 {
                Rgba(255, 255, 255, 11)
            } else {
                Rgba(255, 255, 255, 42)
            },
            pin_accent_fg: accent,
            pin_accent_bg: Rgba(accent.0, accent.1, accent.2, 34),
            pin_accent_hover_bg: Rgba(accent.0, accent.1, accent.2, 52),
            pin_accent_pressed_bg: Rgba(accent.0, accent.1, accent.2, 26),
            close_hover_bg: if win11 {
                Rgb(0xC4, 0x2B, 0x1C)
            } else {
                Rgb(0xE8, 0x11, 0x23)
            },
            close_pressed_bg: if win11 {
                Rgb(0xB2, 0x27, 0x19)
            } else {
                Rgb(0x9E, 0x1D, 0x27)
            },
            close_hover_fg: Rgb(0xFF, 0xFF, 0xFF),
        }
    } else {
        Palette {
            bg: if win11 {
                if active {
                    Rgb(0xF3, 0xF3, 0xF3)
                } else {
                    Rgb(0xF9, 0xF9, 0xF9)
                }
            } else {
                Rgb(0xFF, 0xFF, 0xFF)
            },
            hairline: Rgb(0xE5, 0xE5, 0xE5),
            fg: if active {
                Rgb(0x19, 0x19, 0x19)
            } else {
                Rgb(0x5A, 0x5A, 0x5A)
            },
            fg_disabled: Rgb(0xA6, 0xA6, 0xA6),
            hover_fill: if win11 {
                Rgba(0, 0, 0, 12)
            } else {
                Rgba(0, 0, 0, 24)
            },
            pressed_fill: if win11 {
                Rgba(0, 0, 0, 20)
            } else {
                Rgba(0, 0, 0, 46)
            },
            pin_accent_fg: accent,
            pin_accent_bg: Rgba(accent.0, accent.1, accent.2, 26),
            pin_accent_hover_bg: Rgba(accent.0, accent.1, accent.2, 42),
            pin_accent_pressed_bg: Rgba(accent.0, accent.1, accent.2, 56),
            close_hover_bg: if win11 {
                Rgb(0xC4, 0x2B, 0x1C)
            } else {
                Rgb(0xE8, 0x11, 0x23)
            },
            close_pressed_bg: if win11 {
                Rgb(0xB2, 0x27, 0x19)
            } else {
                Rgb(0xF1, 0x70, 0x7A)
            },
            close_hover_fg: Rgb(0xFF, 0xFF, 0xFF),
        }
    }
}

fn dpi_for(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi >= 96 {
        dpi
    } else {
        96
    }
}

fn scale_for(hwnd: HWND) -> f64 {
    dpi_for(hwnd) as f64 / 96.0
}

fn titlebar_height_px(hwnd: HWND) -> i32 {
    (TITLEBAR_HEIGHT_DIP * scale_for(hwnd)).round() as i32
}

fn compute_layout_with_scale(client_w: i32, scale: f64, win11: bool) -> TitlebarLayout {
    let h = (TITLEBAR_HEIGHT_DIP * scale).round() as i32;
    let close_w = (CLOSE_BTN_WIDTH_DIP * scale).round() as i32;
    let act_w = if win11 {
        (WIN11_ACTION_BTN_WIDTH_DIP * scale).round() as i32
    } else {
        (WIN10_ACTION_BTN_WIDTH_DIP * scale).round() as i32
    };
    let close_gap = if win11 {
        (2.0 * scale).round() as i32
    } else {
        0
    };

    let close_left = (client_w - close_w).max(0);
    let close = RECT {
        left: close_left,
        top: 0,
        right: client_w,
        bottom: h,
    };

    let pin_right = (close.left - close_gap).max(0);
    let pin = RECT {
        left: (pin_right - act_w).max(0),
        top: 0,
        right: pin_right,
        bottom: h,
    };

    let forward_right = pin.left;
    let forward = RECT {
        left: (forward_right - act_w).max(0),
        top: 0,
        right: forward_right,
        bottom: h,
    };

    let back_right = forward.left;
    let back = RECT {
        left: (back_right - act_w).max(0),
        top: 0,
        right: back_right,
        bottom: h,
    };

    let icon_size = (16.0 * scale).round() as i32;
    let icon_left = (10.0 * scale).round() as i32;
    let icon_top = ((h - icon_size) / 2).max(0);
    let icon = RECT {
        left: icon_left,
        top: icon_top,
        right: icon_left + icon_size,
        bottom: icon_top + icon_size,
    };

    let title_left = icon.right + (8.0 * scale).round() as i32;
    let title_right = (back.left - (8.0 * scale).round() as i32).max(title_left);
    let title = RECT {
        left: title_left,
        top: 0,
        right: title_right,
        bottom: h,
    };

    TitlebarLayout {
        height: h,
        scale,
        back,
        forward,
        pin,
        close,
        icon,
        title,
    }
}

fn compute_layout(hwnd: HWND, client_w: i32) -> TitlebarLayout {
    compute_layout_with_scale(client_w, scale_for(hwnd), is_windows_11())
}

fn rect_contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn hit_button(layout: &TitlebarLayout, x: i32, y: i32) -> Option<TitlebarButton> {
    if rect_contains(layout.close, x, y) {
        Some(TitlebarButton::Close)
    } else if rect_contains(layout.pin, x, y) {
        Some(TitlebarButton::Pin)
    } else if rect_contains(layout.forward, x, y) {
        Some(TitlebarButton::Forward)
    } else if rect_contains(layout.back, x, y) {
        Some(TitlebarButton::Back)
    } else {
        None
    }
}

fn button_enabled(btn: TitlebarButton) -> bool {
    match btn {
        TitlebarButton::Back => CAN_GO_BACK.load(Ordering::Relaxed),
        TitlebarButton::Forward => CAN_GO_FORWARD.load(Ordering::Relaxed),
        TitlebarButton::Pin | TitlebarButton::Close => true,
    }
}

fn apply_dwm_attributes(hwnd: HWND) {
    let dark: i32 = if is_dark_mode() { 1 } else { 0 };
    unsafe {
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(
                    DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1 as i32,
                ),
                &dark as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
        if is_windows_11() {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const c_void,
                std::mem::size_of_val(&corner) as u32,
            );
        }
    }

    let tt = TOOLTIP_HWND.load(Ordering::Relaxed);
    if tt != 0 {
        let tt_hwnd = HWND(tt as *mut c_void);
        let theme = wide(if dark != 0 {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        unsafe {
            let _ = SetWindowTheme(tt_hwnd, PCWSTR(theme.as_ptr()), PCWSTR::null());
        }
    }
}

fn ensure_tooltip(owner: HWND) {
    if TOOLTIP_HWND.load(Ordering::Relaxed) != 0 {
        return;
    }
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let Ok(tt) = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP),
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            None,
            None,
        ) else {
            return;
        };

        let theme = wide(if is_dark_mode() {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        let _ = SetWindowTheme(tt, PCWSTR(theme.as_ptr()), PCWSTR::null());

        let mut client = RECT::default();
        let _ = GetClientRect(owner, &mut client);
        let layout = compute_layout(owner, (client.right - client.left).max(1));

        let items = [
            (TitlebarButton::Back as usize, layout.back, "后退"),
            (TitlebarButton::Forward as usize, layout.forward, "前进"),
            (
                TitlebarButton::Pin as usize,
                layout.pin,
                if PINNED_STATE.load(Ordering::Relaxed) {
                    "取消固定"
                } else {
                    "固定"
                },
            ),
            (TitlebarButton::Close as usize, layout.close, "关闭"),
        ];

        for (id, rect, label) in items {
            let mut label_w = wide(label);
            let ti = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_SUBCLASS,
                hwnd: owner,
                uId: id,
                rect,
                hinst: HINSTANCE::default(),
                lpszText: PWSTR(label_w.as_mut_ptr()),
                lParam: LPARAM(0),
                lpReserved: std::ptr::null_mut(),
            };
            SendMessageW(
                tt,
                TTM_ADDTOOLW,
                Some(WPARAM(0)),
                Some(LPARAM(&ti as *const TTTOOLINFOW as isize)),
            );
        }

        TOOLTIP_HWND.store(tt.0 as isize, Ordering::Relaxed);
    }
}

fn sync_tooltip_rects(owner: HWND, layout: &TitlebarLayout) {
    let tt = TOOLTIP_HWND.load(Ordering::Relaxed);
    if tt == 0 {
        return;
    }
    let tt_hwnd = HWND(tt as *mut c_void);
    let items = [
        (TitlebarButton::Back as usize, layout.back),
        (TitlebarButton::Forward as usize, layout.forward),
        (TitlebarButton::Pin as usize, layout.pin),
        (TitlebarButton::Close as usize, layout.close),
    ];
    for (id, rect) in items {
        let ti = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: owner,
            uId: id,
            rect,
            hinst: HINSTANCE::default(),
            lpszText: PWSTR::null(),
            lParam: LPARAM(0),
            lpReserved: std::ptr::null_mut(),
        };
        unsafe {
            SendMessageW(
                tt_hwnd,
                TTM_NEWTOOLRECTW,
                Some(WPARAM(0)),
                Some(LPARAM(&ti as *const TTTOOLINFOW as isize)),
            );
        }
    }
}

fn update_pin_tooltip(owner: HWND, pinned: bool) {
    let tt = TOOLTIP_HWND.load(Ordering::Relaxed);
    if tt == 0 {
        return;
    }
    let tt_hwnd = HWND(tt as *mut c_void);
    let mut label_w = wide(if pinned { "取消固定" } else { "固定" });
    let ti = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_SUBCLASS,
        hwnd: owner,
        uId: TitlebarButton::Pin as usize,
        rect: RECT::default(),
        hinst: HINSTANCE::default(),
        lpszText: PWSTR(label_w.as_mut_ptr()),
        lParam: LPARAM(0),
        lpReserved: std::ptr::null_mut(),
    };
    unsafe {
        SendMessageW(
            tt_hwnd,
            TTM_UPDATETIPTEXTW,
            Some(WPARAM(0)),
            Some(LPARAM(&ti as *const TTTOOLINFOW as isize)),
        );
    }
}

fn invalidate_titlebar(hwnd: HWND) {
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) }.is_ok() {
        let bar = RECT {
            left: 0,
            top: 0,
            right: client.right,
            bottom: titlebar_height_px(hwnd),
        };
        unsafe {
            let _ = InvalidateRect(Some(hwnd), Some(&bar), false);
        }
    }
}

fn layout_webview(hwnd: HWND) {
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return;
    }
    let w = (client.right - client.left).max(0);
    let h = (client.bottom - client.top).max(0);
    let tb_h = titlebar_height_px(hwnd).min(h);
    let web_h = (h - tb_h).max(0);

    let layout = compute_layout(hwnd, w);
    sync_tooltip_rects(hwnd, &layout);

    let wry = WRY_HWND.load(Ordering::Relaxed);
    if wry != 0 {
        unsafe {
            let _ = SetWindowPos(
                HWND(wry as *mut c_void),
                None,
                0,
                tb_h,
                w,
                web_h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    WEBVIEW_CONTROLLER.with(|cell| {
        if let Some(controller) = cell.borrow().as_ref() {
            unsafe {
                let _ = controller.SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: web_h,
                });
            }
        }
    });
}

fn blend_pixel(buf: &mut [u32], width: i32, height: i32, x: i32, y: i32, color: Rgba) {
    if x < 0 || y < 0 || x >= width || y >= height || color.3 == 0 {
        return;
    }
    let idx = (y as usize) * (width as usize) + (x as usize);
    let dst = buf[idx];
    let dst_b = (dst & 0xFF) as u32;
    let dst_g = ((dst >> 8) & 0xFF) as u32;
    let dst_r = ((dst >> 16) & 0xFF) as u32;
    let a = color.3 as u32;
    let inv = 255 - a;
    let out_r = (color.0 as u32 * a + dst_r * inv + 127) / 255;
    let out_g = (color.1 as u32 * a + dst_g * inv + 127) / 255;
    let out_b = (color.2 as u32 * a + dst_b * inv + 127) / 255;
    buf[idx] = 0xFF00_0000 | (out_r << 16) | (out_g << 8) | out_b;
}

fn fill_rect_alpha(buf: &mut [u32], width: i32, height: i32, rect: RECT, color: Rgba) {
    let x0 = rect.left.max(0);
    let y0 = rect.top.max(0);
    let x1 = rect.right.min(width);
    let y1 = rect.bottom.min(height);
    for y in y0..y1 {
        for x in x0..x1 {
            blend_pixel(buf, width, height, x, y, color);
        }
    }
}

/// Analytical anti-aliased rounded rectangle fill in 32-bit BGRA DIB buffer.
fn fill_round_rect_aa(
    buf: &mut [u32],
    width: i32,
    height: i32,
    rect: RECT,
    radius: f64,
    color: Rgba,
) {
    if color.3 == 0 || rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    if radius <= 0.5 {
        fill_rect_alpha(buf, width, height, rect, color);
        return;
    }
    let rw = (rect.right - rect.left) as f64;
    let rh = (rect.bottom - rect.top) as f64;
    let r = radius.min(rw * 0.5).min(rh * 0.5);
    let cx = (rect.left + rect.right) as f64 * 0.5;
    let cy = (rect.top + rect.bottom) as f64 * 0.5;
    let hx = rw * 0.5 - r;
    let hy = rh * 0.5 - r;

    let x0 = rect.left.max(0);
    let y0 = rect.top.max(0);
    let x1 = rect.right.min(width);
    let y1 = rect.bottom.min(height);

    for y in y0..y1 {
        let py = (y as f64 + 0.5 - cy).abs() - hy;
        for x in x0..x1 {
            let px = (x as f64 + 0.5 - cx).abs() - hx;
            let dx = px.max(0.0);
            let dy = py.max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() + px.max(py).min(0.0) - r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (color.3 as f64 * cov).round() as u8;
                blend_pixel(buf, width, height, x, y, Rgba(color.0, color.1, color.2, a));
            }
        }
    }
}

fn create_font(face: &str, px_height: i32) -> HFONT {
    let mut lf = LOGFONTW {
        lfHeight: -px_height.max(8),
        lfWeight: FW_NORMAL.0 as i32,
        lfCharSet: DEFAULT_CHARSET,
        lfOutPrecision: OUT_DEFAULT_PRECIS,
        lfClipPrecision: CLIP_DEFAULT_PRECIS,
        lfQuality: CLEARTYPE_QUALITY,
        lfPitchAndFamily: DEFAULT_PITCH.0 | FF_DONTCARE.0,
        ..Default::default()
    };
    for (dst, src) in lf.lfFaceName.iter_mut().zip(face.encode_utf16()) {
        *dst = src;
    }
    unsafe { CreateFontIndirectW(&lf) }
}

fn colorref(c: Rgb) -> COLORREF {
    COLORREF((c.0 as u32) | ((c.1 as u32) << 8) | ((c.2 as u32) << 16))
}

fn app_small_icon(hwnd: HWND, size: i32) -> Option<HICON> {
    unsafe {
        let mut h = SendMessageW(hwnd, WM_GETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(0))).0;
        if h == 0 {
            h = SendMessageW(hwnd, WM_GETICON, Some(WPARAM(ICON_SMALL2 as usize)), Some(LPARAM(0))).0;
        }
        if h != 0 {
            return Some(HICON(h as *mut c_void));
        }
        if let Ok(module) = GetModuleHandleW(PCWSTR::null()) {
            // Tauri embeds icon.ico at resource ID 32512
            if let Ok(handle) = LoadImageW(
                Some(module.into()),
                PCWSTR(32512usize as *const u16),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR | LR_SHARED,
            ) {
                if !handle.is_invalid() {
                    return Some(HICON(handle.0));
                }
            }
        }
    }
    None
}

fn paint_titlebar(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_invalid() {
        return;
    }

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let w = (client.right - client.left).max(1);
    let layout = compute_layout(hwnd, w);
    let h = layout.height.max(1);
    let win11 = is_windows_11();

    let (hovered, pressed, active) = UI_STATE.with(|s| {
        let st = s.borrow();
        (st.hovered, st.pressed, st.active)
    });
    let pinned = PINNED_STATE.load(Ordering::Relaxed);
    let can_back = CAN_GO_BACK.load(Ordering::Relaxed);
    let can_fwd = CAN_GO_FORWARD.load(Ordering::Relaxed);
    let pal = palette_for(is_dark_mode(), active);

    unsafe {
        let mem_dc = CreateCompatibleDC(Some(hdc));
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
            return;
        };
        let old_bmp = SelectObject(mem_dc, dib.into());

        if !bits.is_null() {
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w as usize) * (h as usize));
            let bg_px = 0xFF00_0000
                | ((pal.bg.0 as u32) << 16)
                | ((pal.bg.1 as u32) << 8)
                | (pal.bg.2 as u32);
            pixels.fill(bg_px);

            // Bottom 1px separator hairline
            let line_px = 0xFF00_0000
                | ((pal.hairline.0 as u32) << 16)
                | ((pal.hairline.1 as u32) << 8)
                | (pal.hairline.2 as u32);
            let last_row = ((h - 1) as usize) * (w as usize);
            for px in &mut pixels[last_row..last_row + w as usize] {
                *px = line_px;
            }

            // Button backgrounds
            let pill_inset_x = if win11 {
                (2.0 * layout.scale).round() as i32
            } else {
                0
            };
            let pill_inset_y = if win11 {
                (3.0 * layout.scale).round() as i32
            } else {
                0
            };
            let pill_radius = if win11 { 4.0 * layout.scale } else { 0.0 };

            let draw_action_bg = |buf: &mut [u32], btn: TitlebarButton, rect: RECT, enabled: bool, is_pin_active: bool| {
                let is_pressed = pressed == Some(btn);
                let is_hovered = hovered == Some(btn);
                let fill = if !enabled {
                    None
                } else if is_pin_active {
                    if is_pressed {
                        Some(pal.pin_accent_pressed_bg)
                    } else if is_hovered {
                        Some(pal.pin_accent_hover_bg)
                    } else {
                        Some(pal.pin_accent_bg)
                    }
                } else if is_pressed {
                    Some(pal.pressed_fill)
                } else if is_hovered {
                    Some(pal.hover_fill)
                } else {
                    None
                };

                if let Some(col) = fill {
                    let pill = RECT {
                        left: rect.left + pill_inset_x,
                        top: rect.top + pill_inset_y,
                        right: rect.right - pill_inset_x,
                        bottom: (rect.bottom - pill_inset_y).min(h - 1),
                    };
                    fill_round_rect_aa(buf, w, h, pill, pill_radius, col);
                }
            };

            draw_action_bg(pixels, TitlebarButton::Back, layout.back, can_back, false);
            draw_action_bg(pixels, TitlebarButton::Forward, layout.forward, can_fwd, false);
            draw_action_bg(pixels, TitlebarButton::Pin, layout.pin, true, pinned);

            // Close button: full-bleed top-right native caption button
            let close_is_pressed = pressed == Some(TitlebarButton::Close);
            let close_is_hovered = hovered == Some(TitlebarButton::Close);
            if close_is_pressed || close_is_hovered {
                let c = if close_is_pressed {
                    pal.close_pressed_bg
                } else {
                    pal.close_hover_bg
                };
                fill_rect_alpha(pixels, w, h, layout.close, Rgba(c.0, c.1, c.2, 255));
            }
        }

        // Draw app icon on the left
        let icon_sz = layout.icon.right - layout.icon.left;
        if let Some(hicon) = app_small_icon(hwnd, icon_sz) {
            let _ = DrawIconEx(
                mem_dc,
                layout.icon.left,
                layout.icon.top,
                hicon,
                icon_sz,
                icon_sz,
                0,
                None,
                DI_NORMAL,
            );
        }

        SetBkMode(mem_dc, TRANSPARENT);

        // Draw title text ("随时问")
        let title_font = create_font(title_font_name(), (12.0 * layout.scale).round() as i32);
        let old_font = SelectObject(mem_dc, title_font.into());
        SetTextColor(mem_dc, colorref(pal.fg));
        let mut title_w: Vec<u16> = super::super::APP_NAME.encode_utf16().collect();
        let mut title_rect = layout.title;
        DrawTextW(
            mem_dc,
            &mut title_w,
            &mut title_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(title_font.into());

        // Draw Back / Forward / Pin glyphs (12px logical Segoe Fluent Icons / Segoe MDL2 Assets)
        let action_font = create_font(icon_font_name(), (12.0 * layout.scale).round() as i32);
        let old_font = SelectObject(mem_dc, action_font.into());

        let draw_glyph = |rect: RECT, glyph: &str, color: Rgb| {
            SetTextColor(mem_dc, colorref(color));
            let mut buf: Vec<u16> = glyph.encode_utf16().collect();
            let mut r = rect;
            DrawTextW(
                mem_dc,
                &mut buf,
                &mut r,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        };

        draw_glyph(
            layout.back,
            GLYPH_BACK,
            if can_back { pal.fg } else { pal.fg_disabled },
        );
        draw_glyph(
            layout.forward,
            GLYPH_FORWARD,
            if can_fwd { pal.fg } else { pal.fg_disabled },
        );
        draw_glyph(
            layout.pin,
            if pinned { GLYPH_PINNED } else { GLYPH_PIN },
            if pinned { pal.pin_accent_fg } else { pal.fg },
        );

        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(action_font.into());

        // Draw Close glyph (10px logical ChromeClose — exact Win10/Win11 DWM caption spec)
        let close_font = create_font(icon_font_name(), (10.0 * layout.scale).round() as i32);
        let old_font = SelectObject(mem_dc, close_font.into());
        let close_fg = if hovered == Some(TitlebarButton::Close)
            || pressed == Some(TitlebarButton::Close)
        {
            pal.close_hover_fg
        } else {
            pal.fg
        };
        SetTextColor(mem_dc, colorref(close_fg));
        let mut close_buf: Vec<u16> = GLYPH_CLOSE.encode_utf16().collect();
        let mut close_rect = layout.close;
        DrawTextW(
            mem_dc,
            &mut close_buf,
            &mut close_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(close_font.into());

        // Restore opaque alpha byte on every pixel after GDI text drawing
        if !bits.is_null() {
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w as usize) * (h as usize));
            for px in pixels {
                *px |= 0xFF00_0000;
            }
        }

        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

fn sync_history_on_main(hwnd: HWND) {
    let mut changed = false;
    WEBVIEW_CONTROLLER.with(|cell| {
        if let Some(controller) = cell.borrow().as_ref() {
            if let Ok(core) = unsafe { controller.CoreWebView2() } {
                let mut back = windows::core::BOOL(0);
                let mut fwd = windows::core::BOOL(0);
                if unsafe { core.CanGoBack(&mut back) }.is_ok() {
                    let b = back.as_bool();
                    if CAN_GO_BACK.swap(b, Ordering::Relaxed) != b {
                        changed = true;
                    }
                }
                if unsafe { core.CanGoForward(&mut fwd) }.is_ok() {
                    let f = fwd.as_bool();
                    if CAN_GO_FORWARD.swap(f, Ordering::Relaxed) != f {
                        changed = true;
                    }
                }
            }
        }
    });
    if changed {
        invalidate_titlebar(hwnd);
    }
}

fn trigger_button(hwnd: HWND, btn: TitlebarButton) {
    match btn {
        TitlebarButton::Back => {
            WEBVIEW_CONTROLLER.with(|cell| {
                if let Some(controller) = cell.borrow().as_ref() {
                    if let Ok(core) = unsafe { controller.CoreWebView2() } {
                        let _ = unsafe { core.GoBack() };
                    }
                }
            });
            sync_history_on_main(hwnd);
        }
        TitlebarButton::Forward => {
            WEBVIEW_CONTROLLER.with(|cell| {
                if let Some(controller) = cell.borrow().as_ref() {
                    if let Ok(core) = unsafe { controller.CoreWebView2() } {
                        let _ = unsafe { core.GoForward() };
                    }
                }
            });
            sync_history_on_main(hwnd);
        }
        TitlebarButton::Pin => {
            if let Some(app) = super::APP.get() {
                super::super::flip_pin(app);
            }
        }
        TitlebarButton::Close => unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        },
    }
}

fn lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe extern "system" fn wry_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    ref_data: usize,
) -> LRESULT {
    let root = HWND(ref_data as *mut c_void);
    if msg == WM_WINDOWPOSCHANGING && lparam.0 != 0 {
        let wp = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        let mut client = RECT::default();
        if unsafe { GetClientRect(root, &mut client) }.is_ok() {
            let w = (client.right - client.left).max(0);
            let h = (client.bottom - client.top).max(0);
            let tb_h = titlebar_height_px(root).min(h);
            wp.x = 0;
            wp.y = tb_h;
            wp.cx = w;
            wp.cy = (h - tb_h).max(0);
        }
    } else if msg == WM_DESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(wry_subclass_proc), WRY_SUBCLASS_ID);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn root_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => {
            let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
            let dpi = dpi_for(hwnd);
            let frame_x = unsafe {
                GetSystemMetricsForDpi(SM_CXFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
            };
            let frame_y = unsafe {
                GetSystemMetricsForDpi(SM_CYFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
            };
            params.rgrc[0].left += frame_x;
            params.rgrc[0].right -= frame_x;
            params.rgrc[0].bottom -= frame_y;
            if unsafe { IsZoomed(hwnd) }.as_bool() {
                params.rgrc[0].top += frame_y;
            } else if !is_windows_11() {
                // Keep Windows 10's crisp 1px top border line
                params.rgrc[0].top += 1;
            }
            return LRESULT(0);
        }

        WM_NCHITTEST => {
            let base = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            match base.0 as u32 {
                HTLEFT | HTRIGHT | HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT | HTTOPLEFT
                | HTTOPRIGHT => return base,
                _ => {}
            }

            let (sx, sy) = lparam_xy(lparam);
            let mut pt = POINT { x: sx, y: sy };
            if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                let mut client = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut client) };
                let client_w = (client.right - client.left).max(0);
                let layout = compute_layout(hwnd, client_w);
                if pt.y >= 0 && pt.y < layout.height {
                    let top_edge = (4.0 * layout.scale).round() as i32;
                    let corner_edge = (8.0 * layout.scale).round() as i32;
                    if hit_button(&layout, pt.x, pt.y).is_some() {
                        return LRESULT(HTCLIENT as isize);
                    }
                    if pt.y < top_edge {
                        if pt.x < corner_edge {
                            return LRESULT(HTTOPLEFT as isize);
                        }
                        if pt.x >= client_w - corner_edge {
                            return LRESULT(HTTOPRIGHT as isize);
                        }
                        return LRESULT(HTTOP as isize);
                    }
                    return LRESULT(HTCAPTION as isize);
                }
            }
            return base;
        }

        WM_ERASEBKGND => return LRESULT(1),

        WM_PAINT => {
            paint_titlebar(hwnd);
            return LRESULT(0);
        }

        WM_SIZE if wparam.0 != SIZE_MINIMIZED as usize => {
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            layout_webview(hwnd);
            invalidate_titlebar(hwnd);
            return res;
        }

        WM_DPICHANGED => {
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            layout_webview(hwnd);
            invalidate_titlebar(hwnd);
            return res;
        }

        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            let layout = compute_layout(hwnd, (client.right - client.left).max(0));
            let hit = if y >= 0 && y < layout.height {
                hit_button(&layout, x, y)
            } else {
                None
            };

            let mut need_track = false;
            let mut changed = false;
            UI_STATE.with(|s| {
                let mut st = s.borrow_mut();
                if !st.tracking_leave {
                    st.tracking_leave = true;
                    need_track = true;
                }
                if st.hovered != hit {
                    st.hovered = hit;
                    changed = true;
                }
            });
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            if changed {
                invalidate_titlebar(hwnd);
            }
            return LRESULT(0);
        }

        WM_MOUSELEAVE => {
            let mut changed = false;
            UI_STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.tracking_leave = false;
                if st.hovered.is_some() {
                    st.hovered = None;
                    changed = true;
                }
            });
            if changed {
                invalidate_titlebar(hwnd);
            }
            return LRESULT(0);
        }

        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            let layout = compute_layout(hwnd, (client.right - client.left).max(0));
            if let Some(btn) = hit_button(&layout, x, y) {
                if button_enabled(btn) {
                    UI_STATE.with(|s| {
                        let mut st = s.borrow_mut();
                        st.pressed = Some(btn);
                        st.hovered = Some(btn);
                    });
                    unsafe {
                        SetCapture(hwnd);
                    }
                    invalidate_titlebar(hwnd);
                    return LRESULT(0);
                }
            }
        }

        WM_LBUTTONUP => {
            let pressed = UI_STATE.with(|s| s.borrow_mut().pressed.take());
            if let Some(btn) = pressed {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let (x, y) = lparam_xy(lparam);
                let mut client = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut client) };
                let layout = compute_layout(hwnd, (client.right - client.left).max(0));
                let hit = if y >= 0 && y < layout.height {
                    hit_button(&layout, x, y)
                } else {
                    None
                };
                UI_STATE.with(|s| s.borrow_mut().hovered = hit);
                invalidate_titlebar(hwnd);
                if hit == Some(btn) && button_enabled(btn) {
                    trigger_button(hwnd, btn);
                }
                return LRESULT(0);
            }
        }

        WM_CAPTURECHANGED => {
            let changed = UI_STATE.with(|s| s.borrow_mut().pressed.take().is_some());
            if changed {
                invalidate_titlebar(hwnd);
            }
        }

        WM_NCACTIVATE | WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) != 0;
            UI_STATE.with(|s| s.borrow_mut().active = active);
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            invalidate_titlebar(hwnd);
            return res;
        }

        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            apply_dwm_attributes(hwnd);
            invalidate_titlebar(hwnd);
        }

        WM_DESTROY => {
            let tt = TOOLTIP_HWND.swap(0, Ordering::Relaxed);
            if tt != 0 {
                unsafe {
                    let _ = DestroyWindow(HWND(tt as *mut c_void));
                }
            }
            WEBVIEW_CONTROLLER.with(|c| {
                *c.borrow_mut() = None;
            });
            FEATURE_HWND.store(0, Ordering::Relaxed);
            WRY_HWND.store(0, Ordering::Relaxed);
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(root_subclass_proc), ROOT_SUBCLASS_ID);
            }
        }

        _ => {}
    }

    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn configure_window_styles(hwnd: HWND) {
    unsafe {
        // Remove WS_EX_TOOLWINDOW so DWM renders full modern Win10/Win11 chrome
        // (rounded corners, native shadows) instead of the legacy thin toolwindow frame.
        // Taskbar exclusion is already handled by Tauri's skip_taskbar(true) via ITaskbarList.
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = (ex_style & !(WS_EX_TOOLWINDOW.0 as isize)) | (WS_EX_LAYERED.0 as isize);
        if next_ex != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
        }

        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let keep = (WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN).0 as isize;
        let strip = (WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0 as isize;
        let next_style = (style | keep) & !strip;
        if next_style != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
        }
    }
}

fn get_rect(hwnd: HWND) -> Option<WinFrame> {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    Some(WinFrame {
        x: rect.left as f64,
        y: rect.top as f64,
        w: (rect.right - rect.left) as f64,
        h: (rect.bottom - rect.top) as f64,
    })
}

fn set_alpha(hwnd: HWND, alpha: f64) {
    let byte = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), byte, LWA_ALPHA);
    }
}

fn set_topmost_pos(hwnd: HWND, frame: WinFrame) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            frame.x.round() as i32,
            frame.y.round() as i32,
            frame.w.round() as i32,
            frame.h.round() as i32,
            SWP_NOACTIVATE,
        );
    }
}

pub fn prepare_feature(window: &WebviewWindow) {
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    if FEATURE_HWND.swap(hwnd.0 as isize, Ordering::Relaxed) == hwnd.0 as isize {
        return;
    }

    configure_window_styles(hwnd);
    let _ = window.set_skip_taskbar(true);
    set_alpha(hwnd, 1.0);
    apply_dwm_attributes(hwnd);

    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(root_subclass_proc), ROOT_SUBCLASS_ID, 0);
    }
    ensure_tooltip(hwnd);

    let root_raw = hwnd.0 as usize;
    let _ = window.with_webview(move |webview| {
        let controller = webview.controller();
        let mut parent = HWND::default();
        if unsafe { controller.ParentWindow(&mut parent) }.is_ok() && !parent.is_invalid() {
            WRY_HWND.store(parent.0 as isize, Ordering::Relaxed);
            unsafe {
                let _ = SetWindowSubclass(
                    parent,
                    Some(wry_subclass_proc),
                    WRY_SUBCLASS_ID,
                    root_raw,
                );
            }
        }
        WEBVIEW_CONTROLLER.with(|cell| {
            *cell.borrow_mut() = Some(controller);
        });
        let root_hwnd = HWND(root_raw as *mut c_void);
        layout_webview(root_hwnd);
        sync_history_on_main(root_hwnd);
        invalidate_titlebar(root_hwnd);
    });

    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    layout_webview(hwnd);
    invalidate_titlebar(hwnd);
}

pub fn set_pin_icon(pinned: bool) {
    PINNED_STATE.store(pinned, Ordering::Relaxed);
    let raw = FEATURE_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    let Some(app) = super::APP.get() else {
        invalidate_titlebar(HWND(raw as *mut c_void));
        return;
    };
    if let Some(win) = app.get_webview_window(super::super::FEATURE) {
        let _ = win.run_on_main_thread(move || {
            let hwnd = HWND(raw as *mut c_void);
            update_pin_tooltip(hwnd, pinned);
            invalidate_titlebar(hwnd);
        });
    }
}

pub fn refresh_history(window: &WebviewWindow) {
    let raw = FEATURE_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    let _ = window.run_on_main_thread(move || {
        sync_history_on_main(HWND(raw as *mut c_void));
    });
}

pub fn sync_titlebar(window: &WebviewWindow) {
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let raw = hwnd.0 as usize;
    let _ = window.run_on_main_thread(move || {
        let h = HWND(raw as *mut c_void);
        layout_webview(h);
        invalidate_titlebar(h);
    });
}

pub fn restore_hidden(window: &WebviewWindow) {
    if let Some(hwnd) = hwnd_of(window) {
        set_alpha(hwnd, 1.0);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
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
    if FEATURE_HWND.load(Ordering::Relaxed) == 0 {
        prepare_feature(&window);
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);

    let Some(rest) = get_rect(hwnd) else {
        return;
    };
    let (away, duration_s, ease_out) = away_motion(&style, corner, rest, scale);
    let hwnd_raw = hwnd.0 as isize;

    if duration_s <= 0.0 {
        if showing {
            set_topmost_pos(hwnd, rest);
            set_alpha(hwnd, 1.0);
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = window.set_skip_taskbar(true);
            refresh_history(&window);
            invalidate_titlebar(hwnd);
        } else {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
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
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let _ = window.set_skip_taskbar(true);
    }

    let duration = Duration::from_secs_f64(duration_s);
    std::thread::Builder::new()
        .name("win-anim".into())
        .spawn(move || {
            let h = HWND(hwnd_raw as *mut c_void);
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
                set_topmost_pos(h, frame);
                set_alpha(h, alpha);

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
                set_topmost_pos(h, rest);
                set_alpha(h, 1.0);
                refresh_history(&window);
                invalidate_titlebar(h);
            } else {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
                set_topmost_pos(h, rest);
                set_alpha(h, 1.0);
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
    let mut client = RECT::default();
    let client_h = if unsafe { GetClientRect(hwnd, &mut client) }.is_ok() {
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
    let hwnd_raw = hwnd.0 as isize;

    std::thread::Builder::new()
        .name("win-resize".into())
        .spawn(move || {
            let h_wnd = HWND(hwnd_raw as *mut c_void);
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
                    let _ = SetWindowPos(h_wnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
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

#[cfg(test)]
mod tests {
    use super::{compute_layout_with_scale, hit_button, TitlebarButton};

    #[test]
    fn win11_titlebar_buttons_are_ordered_and_hit_tested() {
        let layout = compute_layout_with_scale(390, 1.0, true);
        assert_eq!(layout.height, 32);
        assert!(layout.title.right <= layout.back.left);
        assert!(layout.back.right <= layout.forward.left);
        assert!(layout.forward.right <= layout.pin.left);
        assert!(layout.pin.right <= layout.close.left);
        assert_eq!(layout.close.right, 390);
        assert_eq!(
            hit_button(&layout, (layout.back.left + layout.back.right) / 2, 16),
            Some(TitlebarButton::Back)
        );
        assert_eq!(
            hit_button(&layout, (layout.forward.left + layout.forward.right) / 2, 16),
            Some(TitlebarButton::Forward)
        );
        assert_eq!(
            hit_button(&layout, (layout.pin.left + layout.pin.right) / 2, 16),
            Some(TitlebarButton::Pin)
        );
        assert_eq!(
            hit_button(&layout, (layout.close.left + layout.close.right) / 2, 16),
            Some(TitlebarButton::Close)
        );
        assert_eq!(hit_button(&layout, 50, 16), None);
    }

    #[test]
    fn win10_titlebar_buttons_flush_at_hidpi() {
        let layout = compute_layout_with_scale(585, 1.5, false);
        assert_eq!(layout.height, 48);
        assert_eq!(layout.back.right, layout.forward.left);
        assert_eq!(layout.forward.right, layout.pin.left);
        assert_eq!(layout.pin.right, layout.close.left);
        assert_eq!(layout.close.right, 585);
    }
}
