#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicPtr, Ordering};
#[cfg(target_os = "macos")]
use std::sync::Mutex;
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::runtime::AnyObject;
#[cfg(target_os = "macos")]
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadOnly};
#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAutoresizingMaskOptions, NSButton,
    NSImage, NSView, NSWindow, NSWindowButton,
};
#[cfg(target_os = "macos")]
use objc2_foundation::{
    ns_string, MainThreadMarker, NSData, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString,
};
#[cfg(target_os = "macos")]
use objc2_quartz_core::CAMediaTimingFunction;
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::WebviewWindow;

#[cfg(windows)]
#[path = "chrome_windows.rs"]
mod chrome_windows;

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
#[cfg(target_os = "macos")]
static BACK: AtomicPtr<NSButton> = AtomicPtr::new(std::ptr::null_mut());
#[cfg(target_os = "macos")]
static FORWARD: AtomicPtr<NSButton> = AtomicPtr::new(std::ptr::null_mut());
#[cfg(target_os = "macos")]
static PIN: AtomicPtr<NSButton> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(target_os = "macos")]
#[derive(Clone, Copy)]
struct Frame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[cfg(target_os = "macos")]
static REST: Mutex<Option<Frame>> = Mutex::new(None);

pub fn remember_app(app: tauri::AppHandle) {
    let _ = APP.set(app);
}

pub fn install_titlebar(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    install_titlebar_macos(window);
    #[cfg(windows)]
    chrome_windows::prepare_feature(window);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = window;
}

pub fn refresh_history(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    refresh_history_macos(window);
    #[cfg(windows)]
    chrome_windows::refresh_history(window);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = window;
}

pub fn animate_now(
    window: &WebviewWindow,
    style: &str,
    corner: super::Corner,
    showing: bool,
    generation: u64,
) {
    #[cfg(target_os = "macos")]
    animate_on_main(window, style, corner, showing, generation);
    #[cfg(windows)]
    chrome_windows::animate_feature(window.clone(), style.to_string(), corner, showing, generation);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (style, corner, generation);
        if showing {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

pub fn animate_feature(
    window: WebviewWindow,
    style: String,
    corner: super::Corner,
    showing: bool,
    generation: u64,
) {
    #[cfg(target_os = "macos")]
    {
        let _ = window.clone().run_on_main_thread(move || {
            animate_on_main(&window, &style, corner, showing, generation);
        });
    }
    #[cfg(windows)]
    chrome_windows::animate_feature(window, style, corner, showing, generation);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (style, corner, generation);
        if showing {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

pub fn set_pin_icon(pinned: bool) {
    #[cfg(target_os = "macos")]
    {
        if MainThreadMarker::new().is_some() {
            apply_pin_icon(pinned);
            return;
        }
        let Some(app) = APP.get() else {
            return;
        };
        let Some(window) = app.get_webview_window(super::FEATURE) else {
            return;
        };
        let _ = window.run_on_main_thread(move || apply_pin_icon(pinned));
    }
    #[cfg(windows)]
    chrome_windows::set_pin_icon(pinned);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = pinned;
}

pub fn sync_titlebar(window: &WebviewWindow) {
    #[cfg(windows)]
    chrome_windows::sync_titlebar(window);
    #[cfg(not(windows))]
    let _ = window;
}

pub fn restore_hidden(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let window = window.clone();
        let _ = window.clone().run_on_main_thread(move || {
            let Ok(ptr) = window.ns_window() else {
                return;
            };
            let ns = unsafe { &*ptr.cast::<NSWindow>() };
            if let Some(rest) = load_rest() {
                ns.setAlphaValue(0.0);
                ns.setFrame_display(to_ns(rest), false);
            }
            ns.setAlphaValue(1.0);
        });
    }
    #[cfg(windows)]
    chrome_windows::restore_hidden(window);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = window;
}

pub fn resize_window_smooth(window: &WebviewWindow, content_height: f64) {
    let clamped = content_height.clamp(240.0, 591.0);
    #[cfg(target_os = "macos")]
    {
        let window = window.clone();
        let _ = window.clone().run_on_main_thread(move || {
            let Ok(ptr) = window.ns_window() else {
                return;
            };
            let ns = unsafe { &*ptr.cast::<NSWindow>() };
            let current = from_ns(ns.frame());
            let layout_h = ns.contentLayoutRect().size.height;
            let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            let inner_h = window
                .inner_size()
                .map(|s| s.height as f64 / scale)
                .unwrap_or(layout_h);
            let chrome_h = (current.h - inner_h.min(layout_h)).max(0.0);
            let target_h = clamped + chrome_h;
            if (current.h - target_h).abs() < 1.5 {
                return;
            }
            let target = Frame {
                x: current.x,
                y: current.y + current.h - target_h,
                w: current.w,
                h: target_h,
            };
            let timing = CAMediaTimingFunction::functionWithName(ns_string!("easeOut"));
            NSAnimationContext::beginGrouping();
            let context = NSAnimationContext::currentContext();
            context.setDuration(0.20);
            context.setTimingFunction(Some(&timing));
            ns.animator().setFrame_display(to_ns(target), true);
            NSAnimationContext::endGrouping();
        });
    }
    #[cfg(windows)]
    chrome_windows::resize_window_smooth(window, clamped);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        if let Ok(size) = window.inner_size() {
            let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            let width = size.width as f64 / scale;
            let _ = window.set_size(tauri::LogicalSize::new(width, clamped));
        }
    }
}

#[cfg(target_os = "macos")]
define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct TitlebarActions;

    unsafe impl NSObjectProtocol for TitlebarActions {}

    impl TitlebarActions {
        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            browse(History::Back);
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            browse(History::Forward);
        }

        #[unsafe(method(togglePin:))]
        fn toggle_pin(&self, _sender: Option<&AnyObject>) {
            let Some(app) = APP.get() else {
                return;
            };
            super::flip_pin(app);
        }
    }
);

#[cfg(target_os = "macos")]
enum History {
    Back,
    Forward,
}

#[cfg(target_os = "macos")]
fn browse(history: History) {
    let Some(app) = APP.get() else {
        return;
    };
    let Some(window) = app.get_webview_window(super::FEATURE) else {
        return;
    };
    let _ = window.with_webview(move |webview| unsafe {
        let view = &*webview.inner().cast::<AnyObject>();
        match history {
            History::Back => {
                let _: *mut AnyObject = msg_send![view, goBack];
            }
            History::Forward => {
                let _: *mut AnyObject = msg_send![view, goForward];
            }
        }
    });
    refresh_history_macos(&window);
}

#[cfg(target_os = "macos")]
fn install_titlebar_macos(window: &WebviewWindow) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ns = unsafe { &*ptr.cast::<NSWindow>() };
    let target = {
        let this = TitlebarActions::alloc(mtm).set_ivars(());
        let target: Retained<TitlebarActions> = unsafe { msg_send![super(this), init] };
        target
    };
    let back_image = glyph_image(Glyph::Back);
    let forward_image = glyph_image(Glyph::Forward);
    let pin_image = glyph_image(Glyph::Pin);
    let (mark, gap, left_margin, center_y) = traffic_light_metrics(ns);
    let slot = mark + gap;
    let back = icon_button(
        &back_image,
        &target,
        sel!(goBack:),
        slot_frame(0.0, mark, slot),
        ns_string!("后退"),
        mtm,
    );
    let forward = icon_button(
        &forward_image,
        &target,
        sel!(goForward:),
        slot_frame(1.0, mark, slot),
        ns_string!("前进"),
        mtm,
    );
    let pin = icon_button(
        &pin_image,
        &target,
        sel!(togglePin:),
        slot_frame(2.0, mark, slot),
        ns_string!("固定"),
        mtm,
    );
    back.setEnabled(false);
    forward.setEnabled(false);
    let row = slot * 2.0 + mark;
    let group = NSView::initWithFrame(
        NSView::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(row, mark)),
    );
    group.addSubview(back.as_ref());
    group.addSubview(forward.as_ref());
    group.addSubview(pin.as_ref());
    group.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);
    if let Some(titlebar) = titlebar_view(ns) {
        let width = titlebar.bounds().size.width;
        let x = (width - left_margin - row).max(0.0);
        let y = center_y.unwrap_or_else(|| titlebar_group_y(ns, &titlebar));
        group.setFrameOrigin(NSPoint::new(x, y));
        titlebar.addSubview(group.as_ref());
    }
    BACK.store(Retained::as_ptr(&back) as *mut NSButton, Ordering::Relaxed);
    FORWARD.store(Retained::as_ptr(&forward) as *mut NSButton, Ordering::Relaxed);
    PIN.store(Retained::as_ptr(&pin) as *mut NSButton, Ordering::Relaxed);
    std::mem::forget(target);
    std::mem::forget(group);
    std::mem::forget(back);
    std::mem::forget(forward);
    std::mem::forget(pin);
}

#[cfg(target_os = "macos")]
fn titlebar_view(ns: &NSWindow) -> Option<Retained<NSView>> {
    let close = ns.standardWindowButton(NSWindowButton::CloseButton)?;
    unsafe { close.superview() }
}

/// Bottom of the title bar, the row's original vertical position.
#[cfg(target_os = "macos")]
fn titlebar_group_y(ns: &NSWindow, titlebar: &NSView) -> f64 {
    let height = titlebar.bounds().size.height;
    if height <= 80.0 {
        return 0.0;
    }
    let content = ns.contentLayoutRect();
    content.origin.y + content.size.height
}

/// Matches the traffic lights on this Mac.
#[cfg(target_os = "macos")]
const MARK: f64 = 16.0;
#[cfg(target_os = "macos")]
const DEFAULT_GAP: f64 = 8.0;

#[cfg(target_os = "macos")]
fn traffic_light_metrics(ns: &NSWindow) -> (f64, f64, f64, Option<f64>) {
    let Some(close) = ns.standardWindowButton(NSWindowButton::CloseButton) else {
        return (MARK, DEFAULT_GAP, 14.0, None);
    };
    let cf = close.frame();
    let mark = cf.size.width.max(cf.size.height).max(MARK);
    let gap = ns
        .standardWindowButton(NSWindowButton::MiniaturizeButton)
        .map(|mini| {
            let mf = mini.frame();
            (mf.origin.x - (cf.origin.x + cf.size.width)).max(4.0)
        })
        .unwrap_or(DEFAULT_GAP);
    let center_y = cf.origin.y + (cf.size.height - mark) / 2.0;
    (mark, gap, cf.origin.x, Some(center_y))
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy)]
enum Glyph {
    Back,
    Forward,
    Pin,
    Unpin,
}

#[cfg(target_os = "macos")]
fn slot_frame(index: f64, mark: f64, slot: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(index * slot, 0.0),
        NSSize::new(mark, mark),
    )
}

#[cfg(target_os = "macos")]
fn icon_button(
    image: &NSImage,
    target: &TitlebarActions,
    action: objc2::runtime::Sel,
    frame: NSRect,
    tip: &NSString,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithImage_target_action(image, Some(target.as_ref()), Some(action), mtm)
    };
    button.setFrame(frame);
    button.setBordered(false);
    button.setTitle(ns_string!(""));
    let _: () = unsafe { msg_send![&*button, setButtonType: 5usize] };
    let _: () = unsafe { msg_send![&*button, setImagePosition: 1usize] };
    let _: () = unsafe { msg_send![&*button, setImageScaling: 2usize] };
    let view: &NSView = button.as_ref();
    view.setToolTip(Some(tip));
    button
}

#[cfg(target_os = "macos")]
const BACK_SVG: &str = r##"<svg viewBox="0 0 1024 1024" xmlns="http://www.w3.org/2000/svg"><path d="M512 961c247.424 0 448-200.576 448-448S759.424 65 512 65 64 265.576 64 513s200.576 448 448 448z m0-64c-212.077 0-384-171.923-384-384s171.923-384 384-384 384 171.923 384 384-171.923 384-384 384z m36-166c12.753 13.043 32.937 13.203 45 1 12.906-12.468 13.187-32.449 1-45L428.51 517.64a8 8 0 0 1 0.05-11.232L594 340c12.012-12.826 12.088-32.809 0-45v-1c-12.744-12.023-32.65-12.1-45 0L366.32 478.371c-18.476 18.648-18.545 48.679-0.155 67.411L548 731z" fill="#333333"/></svg>"##;

#[cfg(target_os = "macos")]
const FORWARD_SVG: &str = r##"<svg viewBox="0 0 1024 1024" xmlns="http://www.w3.org/2000/svg"><path d="M512 64C264.576 64 64 264.576 64 512s200.576 448 448 448 448-200.576 448-448S759.424 64 512 64z m0 64c212.077 0 384 171.923 384 384S724.077 896 512 896 128 724.077 128 512s171.923-384 384-384z m-37.224 165.552c-12.397-12.595-32.656-12.755-45.25-0.357-12.468 12.273-12.75 32.254-0.725 44.873l0.368 0.38L595.38 507.32a8 8 0 0 1-0.03 11.255l-166.055 166.85c-12.342 12.401-12.418 32.384-0.266 44.88l0.372 0.375c12.4 12.343 32.38 12.42 44.874 0.266l0.377-0.372 182.812-183.688c18.564-18.653 18.648-48.775 0.188-67.53L474.776 293.551z" fill="#333333"/></svg>"##;

#[cfg(target_os = "macos")]
const PIN_SVG: &str = r##"<svg viewBox="-73 -73 1170 1170" xmlns="http://www.w3.org/2000/svg"><path d="M519.065252 0.049275A511.951045 511.951045 0 0 0 0.07488 504.960993 497.872391 497.872391 0 0 0 9.034023 607.991141 482.51386 482.51386 0 0 0 37.83127 703.981962a411.480652 411.480652 0 0 0 20.478041 45.435655A534.988842 534.988842 0 0 0 112.70411 831.969723a518.990372 518.990372 0 0 0 149.105742 127.987761c14.078654 8.319204 29.437185 15.358531 44.155777 22.397858a494.032758 494.032758 0 0 0 95.990821 30.717063 498.51233 498.51233 0 0 0 103.030148 10.87896 511.951045 511.951045 0 1 0 14.078654-1023.90209z m235.49748 453.716614L601.617358 602.231692a134.387149 134.387149 0 0 1-23.677736 127.987761l-1.919817 1.919816a26.237491 26.237491 0 0 1-37.756389 0L432.033574 627.189305l-127.987761 123.50819-37.75639 7.039326a6.399388 6.399388 0 0 1-7.679265-5.11951l8.319204-37.75639 127.987761-123.508189-103.030148-108.149658a27.517369 27.517369 0 0 1 0-38.396329 8.319204 8.319204 0 0 1 4.479572-3.839632 134.387149 134.387149 0 0 1 127.987761-20.478042L576.019805 271.383329a27.517369 27.517369 0 0 1 38.396329 0l140.786537 144.62617a26.87743 26.87743 0 0 1-0.639939 37.75639z" fill="#3F485B"/></svg>"##;

#[cfg(target_os = "macos")]
const UNPIN_SVG: &str = r##"<svg viewBox="0 0 1024 1024" xmlns="http://www.w3.org/2000/svg"><path d="M512 64a448 448 0 1 1 0 896A448 448 0 0 1 512 64zM357.888 307.2a32 32 0 0 0 1.536 45.184L435.2 423.04a108.16 108.16 0 0 1-20.224 3.2 115.136 115.136 0 0 0-10.432-1.088l-4.224-0.448a106.752 106.752 0 0 0-34.56-5.76c-15.68 0-31.168 3.584-45.248 10.432a93.696 93.696 0 0 0-35.648 30.4 25.472 25.472 0 0 0 4.032 30.912L372.224 574.08l-111.168 153.152a25.216 25.216 0 0 0 2.56 33.28 25.216 25.216 0 0 0 17.792 7.488 24.32 24.32 0 0 0 14.976-5.12l150.208-114.176 82.368 82.496a25.344 25.344 0 0 0 31.488 3.648 96.192 96.192 0 0 0 38.144-110.08l-1.92-15.36c1.472-9.92 3.904-19.584 7.36-28.864l83.072 77.376a32 32 0 1 0 43.648-46.784L639.616 526.08 403.072 305.6a32 32 0 0 0-45.184 1.536zM574.336 256a56.832 56.832 0 0 0-40.512 16.832 53.696 53.696 0 0 0-10.496 49.92c0.128 2.496 0.128 5.056 0.192 7.552L706.56 501.12l3.2 0.448c3.328 0.384 6.72 0.576 10.048 0.64a45.12 45.12 0 0 0 31.104-11.264 57.28 57.28 0 0 0-0.704-82.432l-9.856-9.856-5.312-5.312-94.72-94.592-18.56-18.496-7.872-7.808-2.24-2.24-1.28-1.28A56.768 56.768 0 0 0 574.336 256z" fill="#333333"/></svg>"##;

#[cfg(target_os = "macos")]
fn glyph_image(kind: Glyph) -> Retained<NSImage> {
    let svg = match kind {
        Glyph::Back => BACK_SVG,
        Glyph::Forward => FORWARD_SVG,
        Glyph::Pin => PIN_SVG,
        Glyph::Unpin => UNPIN_SVG,
    };
    let data = NSData::with_bytes(svg.as_bytes());
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        image.setSize(NSSize::new(MARK, MARK));
        image.setTemplate(true);
        return image;
    }
    let image = NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(MARK, MARK),
        true,
        &block2::RcBlock::new(move |_bounds: NSRect| objc2::runtime::Bool::YES),
    );
    image.setTemplate(true);
    image
}

#[cfg(target_os = "macos")]
fn apply_pin_icon(pinned: bool) {
    let button = PIN.load(Ordering::Relaxed);
    if button.is_null() {
        return;
    }
    let button = unsafe { &*button };
    let image = glyph_image(if pinned { Glyph::Unpin } else { Glyph::Pin });
    button.setImage(Some(&image));
    let tip = if pinned {
        ns_string!("取消固定")
    } else {
        ns_string!("固定")
    };
    let view: &NSView = button.as_ref();
    view.setToolTip(Some(tip));
}

#[cfg(target_os = "macos")]
fn refresh_history_macos(window: &WebviewWindow) {
    let _ = window.with_webview(|webview| unsafe {
        let view = &*webview.inner().cast::<AnyObject>();
        let can_back: bool = msg_send![view, canGoBack];
        let can_forward: bool = msg_send![view, canGoForward];
        set_enabled(BACK.load(Ordering::Relaxed), can_back);
        set_enabled(FORWARD.load(Ordering::Relaxed), can_forward);
    });
}

#[cfg(target_os = "macos")]
fn set_enabled(button: *mut NSButton, enabled: bool) {
    if button.is_null() {
        return;
    }
    unsafe { &*button }.setEnabled(enabled);
}

#[cfg(target_os = "macos")]
fn animate_on_main(
    window: &WebviewWindow,
    style: &str,
    corner: super::Corner,
    showing: bool,
    generation: u64,
) {
    let Ok(ptr) = window.ns_window() else {
        if showing {
            let _ = window.show();
        }
        return;
    };
    let ns = unsafe { &*ptr.cast::<NSWindow>() };
    let current = from_ns(ns.frame());
    let rest = if showing || ns.alphaValue() > 0.95 {
        current
    } else {
        load_rest().unwrap_or(current)
    };
    store_rest(rest);
    let (away, duration, ease_out) = away_motion(style, corner, rest);
    if duration <= 0.0 {
        if showing {
            ns.setFrame_display(to_ns(rest), false);
            ns.setAlphaValue(1.0);
            let _ = window.show();
            refresh_history_macos(window);
        } else {
            let _ = window.hide();
            ns.setFrame_display(to_ns(rest), false);
            ns.setAlphaValue(1.0);
        }
        return;
    }
    let (from, to, from_alpha, to_alpha) = if showing {
        (away, rest, 0.0, 1.0)
    } else {
        (current, away, ns.alphaValue().clamp(0.0, 1.0), 0.0)
    };
    let resize = (to.w - from.w).abs() > 0.5 || (to.h - from.h).abs() > 0.5;
    ns.setAlphaValue(from_alpha);
    ns.setFrame_display(to_ns(from), false);
    if showing {
        let _ = window.show();
        ns.setAlphaValue(0.0);
        ns.setFrame_display(to_ns(from), false);
    }
    let to_frame = to_ns(to);
    let window_done = window.clone();
    let ease_out = ease_out;
    let _ = window.clone().run_on_main_thread(move || {
        let Ok(ptr) = window_done.ns_window() else {
            return;
        };
        let ns = unsafe { &*ptr.cast::<NSWindow>() };
        ns.setAlphaValue(from_alpha);
        ns.setFrame_display(to_ns(from), false);
        let done = block2::RcBlock::new({
            let window_done = window_done.clone();
            move || finish_animation(&window_done, showing, generation)
        });
        let timing = CAMediaTimingFunction::functionWithName(if ease_out {
            ns_string!("easeOut")
        } else {
            ns_string!("linear")
        });
        NSAnimationContext::beginGrouping();
        let context = NSAnimationContext::currentContext();
        context.setDuration(duration);
        context.setTimingFunction(Some(&timing));
        context.setCompletionHandler(Some(&done));
        let animator = ns.animator();
        animator.setAlphaValue(to_alpha);
        if resize {
            animator.setFrame_display(to_frame, true);
        } else {
            animator.setFrameOrigin(NSPoint::new(to.x, to.y));
        }
        NSAnimationContext::endGrouping();
    });
}

#[cfg(target_os = "macos")]
fn finish_animation(window: &WebviewWindow, showing: bool, generation: u64) {
    let Some(app) = APP.get() else {
        return;
    };
    if !super::generation_is(app, generation) {
        return;
    }
    if showing {
        if let Ok(ptr) = window.ns_window() {
            let ns = unsafe { &*ptr.cast::<NSWindow>() };
            ns.setAlphaValue(1.0);
            if let Some(rest) = load_rest() {
                ns.setFrame_display(to_ns(rest), false);
            }
        }
        refresh_history_macos(window);
        return;
    }
    if let Ok(ptr) = window.ns_window() {
        let ns = unsafe { &*ptr.cast::<NSWindow>() };
        ns.setAlphaValue(0.0);
        if let Some(rest) = load_rest() {
            ns.setFrame_display(to_ns(rest), false);
        }
        ns.setAlphaValue(1.0);
    }
    let _ = window.hide();
}

#[cfg(target_os = "macos")]
fn away_motion(style: &str, corner: super::Corner, rest: Frame) -> (Frame, f64, bool) {
    let mut away = rest;
    match style {
        "slide-corner" => {
            let (sx, sy) = match corner {
                super::Corner::TopLeft => (-1.0, 1.0),
                super::Corner::TopRight => (1.0, 1.0),
                super::Corner::BottomLeft => (-1.0, -1.0),
                super::Corner::BottomRight => (1.0, -1.0),
            };
            away.x += sx * 56.0;
            away.y += sy * 56.0;
            (away, 0.22, true)
        }
        "scale-pop" => (scaled(rest, 0.86), 0.24, true),
        "fade-scale" => (scaled(rest, 0.92), 0.20, true),
        "sheet" => {
            away.y += rest.h * 0.42;
            (away, 0.28, true)
        }
        "fade" => (rest, 0.18, false),
        "slide-side" => {
            let sx = match corner {
                super::Corner::TopLeft | super::Corner::BottomLeft => -1.0,
                super::Corner::TopRight | super::Corner::BottomRight => 1.0,
            };
            away.x += sx * 80.0;
            (away, 0.22, true)
        }
        "slide-vertical" => {
            let sy = match corner {
                super::Corner::TopLeft | super::Corner::TopRight => 1.0,
                super::Corner::BottomLeft | super::Corner::BottomRight => -1.0,
            };
            away.y += sy * 72.0;
            (away, 0.22, true)
        }
        "corner-bloom" => (anchored_corner(rest, corner, 0.72, 0.72), 0.24, true),
        "zoom-in" => (scaled(rest, 0.65), 0.26, true),
        "dock-genie" => (anchored_corner(rest, corner, 0.25, 0.45), 0.30, true),
        "none" => (rest, 0.0, false),
        _ => {
            away.y += match corner {
                super::Corner::TopLeft | super::Corner::TopRight => -16.0,
                super::Corner::BottomLeft | super::Corner::BottomRight => 16.0,
            };
            (away, 0.18, false)
        }
    }
}

#[cfg(target_os = "macos")]
fn anchored_corner(rest: Frame, corner: super::Corner, fw: f64, fh: f64) -> Frame {
    let w = rest.w * fw;
    let h = rest.h * fh;
    let x = match corner {
        super::Corner::TopLeft | super::Corner::BottomLeft => rest.x,
        super::Corner::TopRight | super::Corner::BottomRight => rest.x + rest.w - w,
    };
    let y = match corner {
        super::Corner::TopLeft | super::Corner::TopRight => rest.y + rest.h - h,
        super::Corner::BottomLeft | super::Corner::BottomRight => rest.y,
    };
    Frame { x, y, w, h }
}

#[cfg(target_os = "macos")]
fn scaled(rest: Frame, factor: f64) -> Frame {
    let w = rest.w * factor;
    let h = rest.h * factor;
    Frame {
        x: rest.x + (rest.w - w) / 2.0,
        y: rest.y + (rest.h - h) / 2.0,
        w,
        h,
    }
}

#[cfg(target_os = "macos")]
fn from_ns(rect: NSRect) -> Frame {
    Frame {
        x: rect.origin.x,
        y: rect.origin.y,
        w: rect.size.width,
        h: rect.size.height,
    }
}

#[cfg(target_os = "macos")]
fn to_ns(frame: Frame) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.w, frame.h),
    )
}

#[cfg(target_os = "macos")]
fn store_rest(frame: Frame) {
    *REST.lock().unwrap_or_else(|err| err.into_inner()) = Some(frame);
}

#[cfg(target_os = "macos")]
fn load_rest() -> Option<Frame> {
    *REST.lock().unwrap_or_else(|err| err.into_inner())
}
