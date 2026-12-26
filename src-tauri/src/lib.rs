use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

mod chrome;

use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use tauri::menu::Submenu;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem};
use tauri::{Emitter, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const APP_NAME: &str = "随时问";
const FEATURE: &str = "feature";
const HOT_ZONE_PT: f64 = 36.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy)]
struct DisplayBox {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CustomSite {
    id: String,
    url: String,
    #[serde(default)]
    note: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSettings {
    corner: String,
    hover_delay_ms: u64,
    #[serde(default = "default_animation_style")]
    animation_style: String,
    selected_id: String,
    custom_sites: Vec<CustomSite>,
    #[serde(default = "default_show_welcome_on_startup")]
    show_welcome_on_startup: bool,
}

#[derive(Clone)]
struct LiveConfig {
    corner: Corner,
    delay_ms: u64,
    animation: String,
    url: String,
}

struct HoverState {
    config: Mutex<LiveConfig>,
    pinned: AtomicBool,
    generation: AtomicU64,
}

#[derive(Serialize)]
struct AppInfo {
    name: &'static str,
    version: &'static str,
}

fn default_animation_style() -> String {
    "fade-slide".into()
}

fn default_show_welcome_on_startup() -> bool {
    true
}

fn canonical_style(value: &str) -> String {
    match value {
        "fade-slide"
        | "slide-corner"
        | "scale-pop"
        | "fade-scale"
        | "sheet"
        | "fade"
        | "slide-side"
        | "slide-vertical"
        | "corner-bloom"
        | "zoom-in"
        | "dock-genie"
        | "none" => value.to_string(),
        _ => default_animation_style(),
    }
}

fn normalize_settings(mut settings: StoredSettings) -> StoredSettings {
    settings.hover_delay_ms = settings.hover_delay_ms.min(5000);
    settings.animation_style = canonical_style(&settings.animation_style);
    settings
}

fn default_settings() -> StoredSettings {
    StoredSettings {
        corner: "top-right".into(),
        hover_delay_ms: 300,
        animation_style: default_animation_style(),
        selected_id: "deepseek".into(),
        custom_sites: Vec::new(),
        show_welcome_on_startup: true,
    }
}

fn preset_url(id: &str) -> Option<&'static str> {
    match id {
        "dubber" => Some("https://www.doubao.com"),
        "deepseek" => Some("https://chat.deepseek.com"),
        "qwen" => Some("https://chat.qwen.ai"),
        "gemini" => Some("https://gemini.google.com"),
        "chatgpt" => Some("https://chatgpt.com"),
        _ => None,
    }
}

fn resolve_url(settings: &StoredSettings) -> String {
    if let Some(url) = preset_url(&settings.selected_id) {
        return url.to_string();
    }
    settings
        .custom_sites
        .iter()
        .find(|site| site.id == settings.selected_id)
        .map(|site| site.url.trim().to_string())
        .unwrap_or_default()
}

fn parse_corner(value: &str) -> Corner {
    match value {
        "top-left" => Corner::TopLeft,
        "bottom-left" => Corner::BottomLeft,
        "bottom-right" => Corner::BottomRight,
        _ => Corner::TopRight,
    }
}

fn usable_url(value: &str) -> Option<Url> {
    let parsed = Url::parse(value.trim()).ok()?;
    match parsed.scheme() {
        "http" | "https" => Some(parsed),
        _ => None,
    }
}

fn settings_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_config_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("settings.json"))
}

fn read_settings(app: &tauri::AppHandle) -> StoredSettings {
    let Some(path) = settings_file(app) else {
        return default_settings();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return default_settings();
    };
    normalize_settings(serde_json::from_str(&text).unwrap_or_else(|_| default_settings()))
}

fn write_settings(app: &tauri::AppHandle, settings: &StoredSettings) {
    let Some(path) = settings_file(app) else {
        return;
    };
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, text);
    }
}

fn live_from(settings: &StoredSettings) -> LiveConfig {
    LiveConfig {
        corner: parse_corner(&settings.corner),
        delay_ms: settings.hover_delay_ms.min(5000),
        animation: canonical_style(&settings.animation_style),
        url: resolve_url(settings),
    }
}

fn apply_settings(app: &tauri::AppHandle, settings: &StoredSettings) {
    let next = live_from(settings);
    let previous_url = {
        let state = app.state::<HoverState>();
        let mut guard = state.config.lock().unwrap_or_else(|err| err.into_inner());
        let previous = guard.url.clone();
        *guard = next.clone();
        previous
    };
    if previous_url == next.url {
        return;
    }
    let Some(url) = usable_url(&next.url) else {
        return;
    };
    if let Some(window) = app.get_webview_window(FEATURE) {
        let _ = window.navigate(url);
    }
}

fn in_corner(x: f64, y: f64, display: DisplayBox, corner: Corner, zone: f64) -> bool {
    let near_left = x - display.x <= zone;
    let near_right = display.x + display.width - x <= zone;
    let near_top = y - display.y <= zone;
    let near_bottom = display.y + display.height - y <= zone;
    match corner {
        Corner::TopLeft => near_left && near_top,
        Corner::TopRight => near_right && near_top,
        Corner::BottomLeft => near_left && near_bottom,
        Corner::BottomRight => near_right && near_bottom,
    }
}

fn place_feature(window: &tauri::WebviewWindow, corner: Corner, display: DisplayBox) {
    let Ok(size) = window.outer_size() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    let margin = 12.0;
    let top_inset = 36.0;
    let width = size.width as f64 / scale;
    let height = size.height as f64 / scale;
    let x = match corner {
        Corner::TopLeft | Corner::BottomLeft => display.x + margin,
        Corner::TopRight | Corner::BottomRight => display.x + display.width - width - margin,
    };
    let y = match corner {
        Corner::TopLeft | Corner::TopRight => display.y + top_inset,
        Corner::BottomLeft | Corner::BottomRight => display.y + display.height - height - margin,
    };
    let _ = window.set_position(PhysicalPosition::new(
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    ));
}

fn point_over_window(window: &tauri::WebviewWindow, x: f64, y: f64) -> bool {
    let Ok(origin) = window.outer_position() else {
        return false;
    };
    let Ok(size) = window.outer_size() else {
        return false;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    let left = origin.x as f64 / scale - 8.0;
    let top = origin.y as f64 / scale - 8.0;
    let right = left + size.width as f64 / scale + 16.0;
    let bottom = top + size.height as f64 / scale + 16.0;
    x >= left && x <= right && y >= top && y <= bottom
}

fn is_pinned(app: &tauri::AppHandle) -> bool {
    app.state::<HoverState>()
        .pinned
        .load(Ordering::Relaxed)
}

fn next_generation(app: &tauri::AppHandle) -> u64 {
    app.state::<HoverState>()
        .generation
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

fn generation_is(app: &tauri::AppHandle, generation: u64) -> bool {
    app.state::<HoverState>().generation.load(Ordering::Relaxed) == generation
}

fn motion_style(app: &tauri::AppHandle) -> String {
    let state = app.state::<HoverState>();
    state
        .config
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .animation
        .clone()
}

fn show_feature(app: &tauri::AppHandle, corner: Corner, display: DisplayBox) {
    let Some(window) = app.get_webview_window(FEATURE) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        return;
    }
    let style = motion_style(app);
    let generation = next_generation(app);
    let window_main = window.clone();
    let _ = window.run_on_main_thread(move || {
        place_feature(&window_main, corner, display);
        chrome::animate_now(&window_main, &style, corner, true, generation);
    });
}

fn hide_feature(app: &tauri::AppHandle) {
    if is_pinned(app) {
        return;
    }
    let Some(window) = app.get_webview_window(FEATURE) else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let corner = {
        let state = app.state::<HoverState>();
        state
            .config
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .corner
    };
    let generation = next_generation(app);
    chrome::animate_feature(window, motion_style(app), corner, false, generation);
}

fn dismiss_feature(app: &tauri::AppHandle) {
    app.state::<HoverState>()
        .pinned
        .store(false, Ordering::Relaxed);
    let _ = next_generation(app);
    chrome::set_pin_icon(false);
    if let Some(window) = app.get_webview_window(FEATURE) {
        let _ = window.hide();
        chrome::restore_hidden(&window);
    }
}

fn flip_pin(app: &tauri::AppHandle) -> bool {
    let state = app.state::<HoverState>();
    let pinned = !state.pinned.load(Ordering::Relaxed);
    state.pinned.store(pinned, Ordering::Relaxed);
    let _ = app.emit("pin-changed", pinned);
    chrome::set_pin_icon(pinned);
    pinned
}

fn show_settings(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit("open-settings", ());
}

fn show_welcome(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.center();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit("open-welcome", ());
}

#[cfg(target_os = "macos")]
fn pointer_sample() -> Option<(f64, f64, DisplayBox)> {
    #[derive(Clone, Copy)]
    #[repr(C)]
    struct CgPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    struct CgSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    struct CgRect {
        origin: CgPoint,
        size: CgSize,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreate(source: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CGEventGetLocation(event: *mut std::ffi::c_void) -> CgPoint;
        fn CGGetDisplaysWithPoint(
            point: CgPoint,
            max_displays: u32,
            displays: *mut u32,
            matching: *mut u32,
        ) -> i32;
        fn CGDisplayBounds(display: u32) -> CgRect;
        fn CGMainDisplayID() -> u32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: *const std::ffi::c_void);
    }

    unsafe {
        let event = CGEventCreate(std::ptr::null_mut());
        if event.is_null() {
            return None;
        }
        let point = CGEventGetLocation(event);
        CFRelease(event);
        let mut display = 0u32;
        let mut count = 0u32;
        let status = CGGetDisplaysWithPoint(point, 1, &mut display, &mut count);
        if status != 0 || count == 0 {
            display = CGMainDisplayID();
        }
        let bounds = CGDisplayBounds(display);
        Some((
            point.x,
            point.y,
            DisplayBox {
                x: bounds.origin.x,
                y: bounds.origin.y,
                width: bounds.size.width,
                height: bounds.size.height,
            },
        ))
    }
}

#[cfg(windows)]
fn pointer_sample() -> Option<(f64, f64, DisplayBox)> {
    #[derive(Clone, Copy)]
    #[repr(C)]
    struct WinPoint {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        monitor: WinRect,
        work: WinRect,
        flags: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(point: *mut WinPoint) -> i32;
        fn MonitorFromPoint(point: WinPoint, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    }
    #[link(name = "shcore")]
    unsafe extern "system" {
        fn GetDpiForMonitor(monitor: isize, dpi_type: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }

    unsafe {
        let mut point = WinPoint { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let monitor = MonitorFromPoint(point, 2);
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            work: WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            flags: 0,
        };
        if monitor == 0 || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(monitor, 0, &mut dpi_x, &mut dpi_y) == 0 && dpi_x >= 96 {
            dpi_x as f64 / 96.0
        } else {
            1.0
        };
        Some((
            point.x as f64 / scale,
            point.y as f64 / scale,
            DisplayBox {
                x: info.monitor.left as f64 / scale,
                y: info.monitor.top as f64 / scale,
                width: (info.monitor.right - info.monitor.left) as f64 / scale,
                height: (info.monitor.bottom - info.monitor.top) as f64 / scale,
            },
        ))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn pointer_sample() -> Option<(f64, f64, DisplayBox)> {
    None
}

fn start_hover_monitor(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("hover".into())
        .spawn(move || {
            let mut armed_at: Option<Instant> = None;
            let mut hide_at: Option<Instant> = None;
            let mut history_tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(40));
                let config = {
                    let state = app.state::<HoverState>();
                    state
                        .config
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .clone()
                };
                let Some((x, y, display)) = pointer_sample() else {
                    continue;
                };
                let window = app.get_webview_window(FEATURE);
                let visible = window
                    .as_ref()
                    .and_then(|item| item.is_visible().ok())
                    .unwrap_or(false);
                let over_window = visible
                    && window
                        .as_ref()
                        .is_some_and(|item| point_over_window(item, x, y));
                let hovering = in_corner(x, y, display, config.corner, HOT_ZONE_PT);

                if visible {
                    history_tick = history_tick.wrapping_add(1);
                    if history_tick.is_multiple_of(8) {
                        if let Some(window) = window.as_ref() {
                            chrome::refresh_history(window);
                        }
                    }
                }
                if hovering {
                    hide_at = None;
                    if !visible && usable_url(&config.url).is_some() {
                        let started = armed_at.get_or_insert_with(Instant::now);
                        if started.elapsed() >= Duration::from_millis(config.delay_ms) {
                            show_feature(&app, config.corner, display);
                            armed_at = None;
                        }
                    }
                } else if visible {
                    armed_at = None;
                    if is_pinned(&app) || over_window {
                        hide_at = None;
                    } else {
                        let deadline = hide_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(700));
                        if Instant::now() >= *deadline {
                            hide_feature(&app);
                            hide_at = None;
                        }
                    }
                } else {
                    armed_at = None;
                    hide_at = None;
                }
            }
        })
        .ok();
}

fn open_feature_now(app: &tauri::AppHandle) {
    let config = {
        let state = app.state::<HoverState>();
        state
            .config
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    };
    if usable_url(&config.url).is_none() {
        return;
    }
    let Some((_, _, display)) = pointer_sample() else {
        return;
    };
    show_feature(app, config.corner, display);
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: APP_NAME,
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
fn load_settings(app: tauri::AppHandle) -> StoredSettings {
    read_settings(&app)
}

#[tauri::command]
fn pin_state(app: tauri::AppHandle) -> bool {
    is_pinned(&app)
}

#[tauri::command]
fn toggle_pin(app: tauri::AppHandle) -> bool {
    flip_pin(&app)
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: StoredSettings) {
    let settings = normalize_settings(settings);
    write_settings(&app, &settings);
    apply_settings(&app, &settings);
}

#[tauri::command]
fn resize_settings(app: tauri::AppHandle, height: f64) {
    if let Some(window) = app.get_webview_window("main") {
        chrome::resize_window_smooth(&window, height);
    }
}

#[tauri::command]
fn hide_settings(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn preview_feature(app: tauri::AppHandle) {
    open_feature_now(&app);
}

fn about_metadata() -> AboutMetadata<'static> {
    AboutMetadata {
        name: Some(APP_NAME.to_string()),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        authors: Some(vec!["土酱实验室".to_string()]),
        copyright: Some("© 土酱实验室 (tut.wang)".to_string()),
        website: Some("https://tut.wang".to_string()),
        website_label: Some("tut.wang".to_string()),
        ..Default::default()
    }
}

#[cfg(target_os = "macos")]
fn setup_macos_menu(app: &tauri::App) -> tauri::Result<()> {
    let about = PredefinedMenuItem::about(
        app,
        Some("关于随时问"),
        Some(about_metadata()),
    )?;
    let welcome = MenuItem::with_id(app, "welcome", "使用引导", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, Some("CmdOrCtrl+,"))?;
    let quit = PredefinedMenuItem::quit(app, Some("退出随时问"))?;
    let app_menu = Submenu::with_items(
        app,
        APP_NAME,
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &welcome,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "编辑",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("撤销"))?,
            &PredefinedMenuItem::redo(app, Some("重做"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("剪切"))?,
            &PredefinedMenuItem::copy(app, Some("复制"))?,
            &PredefinedMenuItem::paste(app, Some("粘贴"))?,
            &PredefinedMenuItem::select_all(app, Some("全选"))?,
        ],
    )?;
    app.set_menu(Menu::with_items(app, &[&app_menu, &edit_menu])?)?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn status_mark(x: i32, y: i32) -> bool {
    let dx = x - 8;
    let dy = y - 7;
    dx * dx + dy * dy <= 30 || matches!((x, y), (6, 12) | (6, 13) | (5, 13) | (5, 14) | (4, 15))
}

#[cfg(target_os = "macos")]
fn menu_bar_icon() -> tauri::image::Image<'static> {
    const N: u32 = 18;
    let mut rgba = vec![0u8; (N * N * 4) as usize];
    for y in 0..N as i32 {
        for x in 0..N as i32 {
            if status_mark(x, y) {
                let index = ((y as u32 * N + x as u32) * 4) as usize;
                rgba[index + 3] = 255;
            }
        }
    }
    tauri::image::Image::new_owned(rgba, N, N)
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    #[cfg(windows)]
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
    use tauri::tray::TrayIconBuilder;

    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let welcome = MenuItem::with_id(app, "welcome", "使用引导", true, None::<&str>)?;
    let show = MenuItem::with_id(app, "tray-show", "显示", true, None::<&str>)?;
    let pin = MenuItem::with_id(app, "tray-pin", "固定 / 取消固定", true, None::<&str>)?;
    let about = PredefinedMenuItem::about(
        app,
        Some("关于随时问"),
        Some(about_metadata()),
    )?;
    let quit = MenuItem::with_id(app, "tray-quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &welcome, &show, &pin, &about, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip(APP_NAME)
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| {
            if event.id() == "tray-show" {
                open_feature_now(app);
            } else if event.id() == "tray-pin" {
                flip_pin(app);
            } else if event.id() == "tray-quit" {
                app.exit(0);
            }
        })
        .on_tray_icon_event(|tray, event| {
            #[cfg(windows)]
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_feature_now(tray.app_handle());
            }
            #[cfg(not(windows))]
            let _ = (tray, event);
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(menu_bar_icon());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let icon = app
            .default_window_icon()
            .cloned()
            .expect("随时问 is missing its window icon");
        builder = builder.icon(icon);
    }

    let _tray = builder.build(app)?;
    Ok(())
}

fn open_feature_window(app: &tauri::App, settings: &StoredSettings) -> tauri::Result<()> {
    let url = usable_url(&resolve_url(settings))
        .unwrap_or_else(|| Url::parse("https://chat.deepseek.com").expect("preset url"));
    let window = WebviewWindowBuilder::new(app, FEATURE, WebviewUrl::External(url))
        .title(APP_NAME)
        .inner_size(390.0, 591.0)
        .min_inner_size(320.0, 398.0)
        .resizable(true)
        .visible(false)
        .focused(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .build()?;
    if let Some((_, _, display)) = pointer_sample() {
        place_feature(&window, parse_corner(&settings.corner), display);
    }
    chrome::install_titlebar(&window);
    Ok(())
}

#[cfg_attr(not(windows), allow(dead_code))]
fn hide_main_when_minimized(window: &tauri::Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    if let WindowEvent::Resized(size) = event {
        let minimized = window.is_minimized().unwrap_or(false);
        if minimized || (size.width == 0 && size.height == 0) {
            let _ = window.hide();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            load_settings,
            save_settings,
            resize_settings,
            hide_settings,
            preview_feature,
            pin_state,
            toggle_pin
        ])
        .on_menu_event(|app, event| {
            if event.id() == "settings" {
                show_settings(app);
            } else if event.id() == "welcome" {
                show_welcome(app);
            }
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if window.label() == FEATURE {
                    dismiss_feature(window.app_handle());
                } else {
                    let _ = window.hide();
                }
                return;
            }
            #[cfg(windows)]
            {
                if window.label() == FEATURE
                    && matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_))
                {
                    if let Some(webview) = window.app_handle().get_webview_window(FEATURE) {
                        chrome::sync_titlebar(&webview);
                    }
                }
                hide_main_when_minimized(window, event);
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let stored = read_settings(app.handle());
            chrome::remember_app(app.handle().clone());
            app.manage(HoverState {
                config: Mutex::new(live_from(&stored)),
                pinned: AtomicBool::new(false),
                generation: AtomicU64::new(0),
            });
            #[cfg(target_os = "macos")]
            setup_macos_menu(app)?;
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            setup_tray(app)?;
            open_feature_window(app, &stored)?;
            if let Some(window) = app.get_webview_window("main") {
                if stored.show_welcome_on_startup {
                    let _ = window.center();
                    let _ = window.show();
                    let _ = window.set_focus();
                } else {
                    let _ = window.hide();
                }
            }
            start_hover_monitor(app.handle().clone());
            Ok(())
        });

    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::{Corner, DisplayBox, StoredSettings, in_corner};

    fn screen() -> DisplayBox {
        DisplayBox {
            x: 0.0,
            y: 0.0,
            width: 1000.0,
            height: 800.0,
        }
    }

    #[test]
    fn top_right_zone_is_only_that_corner() {
        let display = screen();
        assert!(in_corner(990.0, 10.0, display, Corner::TopRight, 36.0));
        assert!(!in_corner(10.0, 10.0, display, Corner::TopRight, 36.0));
        assert!(in_corner(10.0, 10.0, display, Corner::TopLeft, 36.0));
        assert!(in_corner(10.0, 790.0, display, Corner::BottomLeft, 36.0));
        assert!(in_corner(990.0, 790.0, display, Corner::BottomRight, 36.0));
    }

    #[test]
    fn legacy_settings_json_defaults_welcome_to_true() {
        let raw = r#"{"corner":"top-right","hoverDelayMs":300,"selectedId":"chatgpt","customSites":[]}"#;
        let parsed: StoredSettings = serde_json::from_str(raw).expect("valid legacy json");
        assert!(parsed.show_welcome_on_startup);
        assert_eq!(parsed.animation_style, "fade-slide");
    }
}
