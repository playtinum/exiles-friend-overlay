//! The Crafting Module's window and hotkey (spec 0005; ADR 0006).
//!
//! While the Module is on and PoE2 is in front, its hotkey is **registered**
//! with Windows. One press: one copy in the game, one clipboard read
//! (`item_copy.rs`, the Price Check's own code), and the Crafting window
//! opens with the Item Text. Nothing else is ever sent to the game: the
//! window is a simulation and has no control that acts in the game. This
//! file and its page make no network request.
//!
//! The window is shown without activation and stays open while the user
//! plays. It is hidden once neither the game nor the app has been in front
//! for [`HIDE_AFTER`] (the hand-over of the focus between them passes through
//! such a moment) and comes back with the game. It closes with its button
//! only; `Esc` is not registered. Its header drags it: the page reports the
//! press and this thread follows the cursor, so the window is never
//! activated by a drag. A click into a text field asks for the keyboard
//! (`focus_crafting`); `Esc` in the page gives it back to the game
//! (`release_crafting_focus`).

use crate::core::config::CraftingConfig;
use crate::core::hotkey::ActionHotkey;
use crate::core::layout::WindowRect;
use crate::item_copy::{copy_hovered_item, key_down};
use crate::live::{self, SharedState};
use crate::persist::OverlayPosition;
use crate::platform::{self, Foreground};
use crate::price_check::{modifiers, set_no_activate};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, PeekMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, MSG,
    PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_HOTKEY,
};

pub const LABEL: &str = "crafting";
const HOTKEY_ID: i32 = 0x5EF3;
/// The window's widths in logical pixels: the page's panel, narrow and wide.
const NARROW: f64 = 440.0;
const WIDE: f64 = 800.0;
/// The height until the page has measured its content, and the least.
const FIRST_HEIGHT: f64 = 640.0;
const MIN_HEIGHT: f64 = 200.0;
/// At most this share of the monitor's height.
const MAX_HEIGHT_SHARE: f64 = 0.8;
/// Another program must be in front this long before the window is hidden.
const HIDE_AFTER: Duration = Duration::from_millis(300);
/// A refused registration is tried again this often, not on every pass.
const RETRY_REFUSED: Duration = Duration::from_secs(5);

/// The window, and the game window that was in front at the last copy.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static GAME: AtomicIsize = AtomicIsize::new(0);
/// Opened by the hotkey and not yet closed with its button.
static OPEN: AtomicBool = AtomicBool::new(false);
/// On screen right now (open, and the game or the app in front).
static VISIBLE: AtomicBool = AtomicBool::new(false);
/// The two-column window (follows `modules.crafting.wide`).
static IS_WIDE: AtomicBool = AtomicBool::new(false);
/// Windows refused the hotkey (shown in Settings).
static HOTKEY_REFUSED: AtomicBool = AtomicBool::new(false);
/// While dragging: the cursor's offset inside the window.
static DRAG: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// The last Item Text, for a page that loaded after its event.
static LAST: Mutex<Option<String>> = Mutex::new(None);
/// The content height the page last reported, in logical pixels.
static CONTENT: Mutex<f64> = Mutex::new(FIRST_HEIGHT);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether Windows refused the configured hotkey.
pub fn hotkey_refused() -> bool {
    HOTKEY_REFUSED.load(Ordering::SeqCst)
}

/// Starts the Crafting thread. It does nothing visible until the Module is
/// switched on.
pub fn spawn(app: AppHandle, shared: SharedState) {
    std::thread::Builder::new()
        .name("crafting".into())
        .spawn(move || run(app, shared))
        .expect("spawn crafting thread");
}

/// The hidden window, created when the Module is first switched on.
fn create_window(app: &AppHandle, wide: bool) -> Option<isize> {
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("crafting.html".into()))
        .title("Exiles Friend: Crafting")
        .inner_size(if wide { WIDE } else { NARROW }, FIRST_HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
        .map_err(|e| logln!("crafting: cannot create the window: {e}"))
        .ok()?;
    let hwnd = win.hwnd().ok()?.0 as isize;
    set_no_activate(hwnd, true);
    Some(hwnd)
}

fn monitor_rect(monitor: HMONITOR) -> Option<WindowRect> {
    if monitor.is_null() {
        return None;
    }
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let m = info.rcMonitor;
    Some(WindowRect { x: m.left, y: m.top, width: m.right - m.left, height: m.bottom - m.top })
}

/// The monitor a window is on (the nearest one), in physical pixels.
fn monitor_of_window(hwnd: isize) -> Option<WindowRect> {
    monitor_rect(unsafe { MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTONEAREST) })
}

/// The monitor that contains a point; `None` if no monitor does.
fn monitor_containing(x: i32, y: i32) -> Option<WindowRect> {
    monitor_rect(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) })
}

fn cursor() -> POINT {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    p
}

fn move_to(hwnd: isize, x: i32, y: i32) {
    unsafe { SetWindowPos(hwnd as _, HWND_TOPMOST, x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE) };
}

/// Keeps a window of a size inside a monitor (its top-left corner wins if it
/// is larger than the monitor). Pure.
fn inside(monitor: WindowRect, size: (i32, i32), at: (i32, i32)) -> (i32, i32) {
    (
        at.0.clamp(monitor.x, (monitor.x + monitor.width - size.0).max(monitor.x)),
        at.1.clamp(monitor.y, (monitor.y + monitor.height - size.1).max(monitor.y)),
    )
}

/// Where the window opens: at the remembered place, kept inside the monitor
/// that contains it; with none, or one outside every monitor, centred on the
/// game's monitor. Pure.
fn opening_position(remembered: Option<(OverlayPosition, WindowRect)>, game_monitor: WindowRect, size: (i32, i32)) -> (i32, i32) {
    match remembered {
        Some((at, monitor)) => inside(monitor, size, (at.x, at.y)),
        None => inside(
            game_monitor,
            size,
            (game_monitor.x + (game_monitor.width - size.0) / 2, game_monitor.y + (game_monitor.height - size.1) / 2),
        ),
    }
}

/// The window's size in physical pixels for a content height (logical), at a
/// scale and on a monitor: the panel's width, the content's height, at least
/// [`MIN_HEIGHT`] and at most the allowed share of the monitor. Pure.
fn fitted_size(wide: bool, content: f64, scale: f64, monitor: WindowRect) -> (i32, i32) {
    let width = ((if wide { WIDE } else { NARROW }) * scale).ceil().min(f64::from(monitor.width));
    let wanted = (content.max(MIN_HEIGHT) * scale).ceil();
    let most = (f64::from(monitor.height) * MAX_HEIGHT_SHARE).floor();
    (width.max(1.0) as i32, wanted.min(most).max(1.0) as i32)
}

/// Whether the open window is on screen: while the game or the app is in
/// front, and for a short moment after another program came to the front.
/// Pure.
fn on_screen(open: bool, other_in_front_for: Option<Duration>) -> bool {
    open && other_in_front_for.is_none_or(|time| time < HIDE_AFTER)
}

/// Fits the window to the page's content and the narrow / wide choice,
/// keeping its top-left corner where it is and the window on its monitor.
fn fit(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let (Some(r), Some(monitor)) = (platform::window_rect(hwnd as _), monitor_of_window(hwnd)) else {
        return;
    };
    let size = fitted_size(IS_WIDE.load(Ordering::SeqCst), *lock(&CONTENT), platform::window_scale(hwnd as _), monitor);
    if (r.width, r.height) == size {
        return;
    }
    let (x, y) = inside(monitor, size, (r.x, r.y));
    unsafe { SetWindowPos(hwnd as _, HWND_TOPMOST, x, y, size.0, size.1, SWP_NOACTIVATE) };
}

fn payload(text: &str, config: &CraftingConfig) -> Value {
    json!({ "itemText": text, "showChances": config.show_chances, "wide": IS_WIDE.load(Ordering::SeqCst) })
}

/// Owns the registered hotkey: `RegisterHotKey` without a window posts
/// `WM_HOTKEY` to the registering thread's queue.
fn run(app: AppHandle, shared: SharedState) {
    let mut registered: Option<ActionHotkey> = None;
    let mut refused: Option<(ActionHotkey, Instant)> = None;
    let mut other_since: Option<Instant> = None;
    let mut seen: Option<(bool, bool)> = None; // (show_chances, wide) as last applied
    loop {
        let config: CraftingConfig = live::lock(&shared).config.crafting.clone();
        let fg = platform::foreground();

        // The window exists only while the Module is on.
        if config.enabled && WINDOW.load(Ordering::SeqCst) == 0 {
            IS_WIDE.store(config.wide, Ordering::SeqCst);
            if let Some(hwnd) = create_window(&app, config.wide) {
                WINDOW.store(hwnd, Ordering::SeqCst);
                seen = Some((config.show_chances, config.wide));
                logln!("crafting: module on, window created ({})", if config.wide { "wide" } else { "narrow" });
            }
        } else if !config.enabled && WINDOW.load(Ordering::SeqCst) != 0 {
            OPEN.store(false, Ordering::SeqCst);
            VISIBLE.store(false, Ordering::SeqCst);
            *lock(&DRAG) = None;
            *lock(&LAST) = None;
            *lock(&CONTENT) = FIRST_HEIGHT;
            if let Some(win) = app.get_webview_window(LABEL) {
                let _ = win.destroy();
            }
            WINDOW.store(0, Ordering::SeqCst);
            seen = None;
            logln!("crafting: module off, window closed and sessions dropped");
        }
        let hwnd = WINDOW.load(Ordering::SeqCst);

        // The hotkey is registered only while the Module is on and the game is in front.
        let wanted = if config.enabled && fg == Foreground::Game && hwnd != 0 { config.hotkey } else { None };
        if !config.enabled || config.hotkey.is_none() || refused.is_some_and(|(key, _)| Some(key) != config.hotkey) {
            refused = None;
            HOTKEY_REFUSED.store(false, Ordering::SeqCst);
        }
        if wanted != registered && refused.is_none_or(|(_, at)| at.elapsed() >= RETRY_REFUSED) {
            unsafe {
                if registered.take().is_some() {
                    UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
                }
                if let Some(key) = wanted {
                    if RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID, modifiers(key) | MOD_NOREPEAT, u32::from(key.key.to_vk())) != 0 {
                        registered = Some(key);
                        refused = None;
                        HOTKEY_REFUSED.store(false, Ordering::SeqCst);
                    } else {
                        if refused.is_none() {
                            logln!("crafting: the hotkey {key} is in use by another program");
                        }
                        refused = Some((key, Instant::now()));
                        HOTKEY_REFUSED.store(true, Ordering::SeqCst);
                    }
                }
            }
        }

        if hwnd != 0 {
            // Settings or a hand edit changed what the page shows or the window's width.
            if let Some((chances, wide)) = seen.replace((config.show_chances, config.wide)) {
                if wide != config.wide {
                    IS_WIDE.store(config.wide, Ordering::SeqCst);
                    fit(hwnd);
                }
                if chances != config.show_chances {
                    if let Some(text) = lock(&LAST).as_deref() {
                        let _ = app.emit_to(LABEL, "crafting://item", payload(text, &config));
                    }
                }
            }
            // Back in the game: the window must not take the focus on a click again.
            if fg == Foreground::Game {
                set_no_activate(hwnd, true);
            }
            // Open and (the game or the app in front): on screen. Otherwise hidden, but kept open.
            other_since = if fg == Foreground::Other { other_since.or_else(|| Some(Instant::now())) } else { None };
            let visible = on_screen(OPEN.load(Ordering::SeqCst), other_since.map(|since| since.elapsed()));
            if visible != VISIBLE.swap(visible, Ordering::SeqCst) {
                unsafe { ShowWindow(hwnd as _, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
                logln!("crafting: window {}", if visible { "shown" } else { "hidden" });
            }
        }

        // Dragging: follow the cursor while the button is down; at the end keep
        // the window on the monitor and remember the place.
        let dragging = *lock(&DRAG);
        if let (Some((dx, dy)), true) = (dragging, hwnd != 0) {
            let p = cursor();
            if key_down(VK_LBUTTON) {
                move_to(hwnd, p.x - dx, p.y - dy);
            } else {
                *lock(&DRAG) = None;
                if let Some(r) = platform::window_rect(hwnd as _) {
                    let monitor = monitor_containing(p.x, p.y).or_else(|| monitor_of_window(hwnd));
                    let (x, y) = monitor.map_or((r.x, r.y), |m| inside(m, (r.width, r.height), (r.x, r.y)));
                    move_to(hwnd, x, y);
                    {
                        let mut s = live::lock(&shared);
                        s.crafting_position = Some(OverlayPosition { x, y });
                        s.dirty = true;
                    }
                    live::save(&shared);
                    logln!("crafting: dragged to {x},{y}");
                }
            }
        }

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_HOTKEY && msg.wParam == HOTKEY_ID as usize {
                    if let Some(key) = registered {
                        on_hotkey(&app, &shared, key, &config);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if dragging.is_some() { 5 } else { 20 }));
    }
}

/// One press of the hotkey: one copy, one clipboard read. With an Item, the
/// window opens with it; without one, nothing happens.
fn on_hotkey(app: &AppHandle, shared: &SharedState, hotkey: ActionHotkey, config: &CraftingConfig) {
    let game = unsafe { GetForegroundWindow() } as isize;
    let Some(text) = copy_hovered_item(hotkey.key.to_vk()) else {
        logln!("crafting: hotkey pressed, no item under the cursor");
        return;
    };
    show_item(app, shared, &text, config, game);
}

/// Shows an Item Text in the Crafting window and opens it. Sends nothing to
/// the game and reads nothing: the text is given.
/// `false`: the window does not exist yet.
pub fn show_item(app: &AppHandle, shared: &SharedState, text: &str, config: &CraftingConfig, game: isize) -> bool {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd == 0 {
        logln!("crafting: item given, but the window does not exist yet");
        return false;
    }
    let head: Vec<&str> = text.lines().take(4).collect();
    let headers = |kind: &str| text.lines().filter(|l| l.starts_with("{ ") && l.contains(kind)).count();
    logln!(
        "crafting: {} ({} lines, {} prefix and {} suffix headers)",
        head.join(" | "),
        text.lines().count(),
        headers("Prefix Modifier"),
        headers("Suffix Modifier")
    );
    GAME.store(game, Ordering::SeqCst);
    *lock(&LAST) = Some(text.to_string());
    let _ = app.emit_to(LABEL, "crafting://item", payload(text, config));

    if !OPEN.load(Ordering::SeqCst) {
        // Opening: where it was last placed, or centred on the game's monitor.
        let remembered = live::lock(shared).crafting_position.and_then(|at| monitor_containing(at.x, at.y).map(|m| (at, m)));
        if let (Some(r), Some(game_monitor)) = (platform::window_rect(hwnd as _), monitor_of_window(game)) {
            let (x, y) = opening_position(remembered, game_monitor, (r.width, r.height));
            move_to(hwnd, x, y);
            logln!("crafting: opened at {x},{y} ({})", if remembered.is_some() { "remembered" } else { "centred" });
        }
        fit(hwnd);
        OPEN.store(true, Ordering::SeqCst);
    }
    true
}

/// The last Item, for a page that loaded after its event (`null`: none yet).
#[tauri::command]
pub fn get_crafting(shared: tauri::State<'_, SharedState>) -> Option<Value> {
    let config = live::lock(&shared).config.crafting.clone();
    lock(&LAST).as_deref().map(|text| payload(text, &config))
}

/// The page measured its content: fit the window to it.
#[tauri::command]
pub fn report_crafting_size(height: f64) {
    if !height.is_finite() || height <= 0.0 {
        return;
    }
    *lock(&CONTENT) = height;
    if lock(&DRAG).is_none() {
        fit(WINDOW.load(Ordering::SeqCst));
    }
}

/// The page switched between one and two columns: resize the window and
/// store the choice (`modules.crafting.wide`).
#[tauri::command(async)]
pub fn set_crafting_wide(shared: tauri::State<'_, SharedState>, wide: bool) {
    IS_WIDE.store(wide, Ordering::SeqCst);
    fit(WINDOW.load(Ordering::SeqCst));
    match crate::settings::write_config(&shared, &[(&["modules", "crafting", "wide"], json!(wide))]) {
        Ok(()) => logln!("crafting: window is now {}", if wide { "wide" } else { "narrow" }),
        Err(e) => logln!("crafting: cannot store the window's width: {e}"),
    }
}

/// The header was pressed: the Crafting thread moves the window with the
/// cursor until the button is released.
#[tauri::command]
pub fn drag_crafting() {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if !VISIBLE.load(Ordering::SeqCst) || !key_down(VK_LBUTTON) {
        return;
    }
    if let Some(r) = platform::window_rect(hwnd as _) {
        let p = cursor();
        *lock(&DRAG) = Some((p.x - r.x, p.y - r.y));
    }
}

/// The page asks for the keyboard (a text or number field was clicked).
#[tauri::command]
pub fn focus_crafting(app: AppHandle) {
    if !VISIBLE.load(Ordering::SeqCst) || platform::foreground() == Foreground::OwnApp {
        return;
    }
    let hwnd = WINDOW.load(Ordering::SeqCst);
    set_no_activate(hwnd, false);
    unsafe { SetForegroundWindow(hwnd as _) };
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.set_focus();
    }
    logln!("crafting: keyboard taken for a field");
}

/// `Esc` in the page: the keyboard goes back to the game, the window stays.
#[tauri::command]
pub fn release_crafting_focus() {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd == 0 {
        return;
    }
    let ours = platform::foreground() == Foreground::OwnApp;
    set_no_activate(hwnd, true);
    let game = GAME.load(Ordering::SeqCst);
    if ours && game != 0 {
        unsafe { SetForegroundWindow(game as _) };
        logln!("crafting: keyboard given back to the game");
    }
}

/// The window's button: hides it until the next Item; if it had the
/// keyboard, the game gets it back. The page keeps its Craft Sessions.
#[tauri::command]
pub fn close_crafting() {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd == 0 {
        return;
    }
    let ours = platform::foreground() == Foreground::OwnApp;
    OPEN.store(false, Ordering::SeqCst);
    *lock(&DRAG) = None;
    set_no_activate(hwnd, true);
    let game = GAME.load(Ordering::SeqCst);
    if ours && game != 0 {
        unsafe { SetForegroundWindow(game as _) };
    }
    logln!("crafting: closed with its button");
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: WindowRect = WindowRect { x: 0, y: 0, width: 2560, height: 1440 };
    const LEFT: WindowRect = WindowRect { x: -1920, y: 0, width: 1920, height: 1080 };

    #[test]
    fn the_window_is_kept_inside_its_monitor() {
        let size = (440, 600);
        assert_eq!(inside(MONITOR, size, (100, 200)), (100, 200));
        assert_eq!(inside(MONITOR, size, (2500, 1400)), (2560 - 440, 1440 - 600));
        assert_eq!(inside(MONITOR, size, (-30, -5)), (0, 0));
        assert_eq!(inside(LEFT, size, (-100, 900)), (-440, 480));
        // Larger than the monitor: its top-left corner stays visible.
        assert_eq!(inside(MONITOR, (3000, 2000), (50, 50)), (0, 0));
    }

    #[test]
    fn it_opens_where_it_was_or_centred_on_the_games_monitor() {
        let size = (440, 600);
        // Never placed: centred on the game's monitor.
        assert_eq!(opening_position(None, MONITOR, size), (1060, 420));
        assert_eq!(opening_position(None, LEFT, size), (-1920 + 740, 240));
        // Remembered: there, also on another monitor than the game's.
        let at = OverlayPosition { x: -1800, y: 100 };
        assert_eq!(opening_position(Some((at, LEFT)), MONITOR, size), (-1800, 100));
        // Remembered at a monitor's edge (the window grew, or the scale changed): pulled inside.
        let at = OverlayPosition { x: 2400, y: 1300 };
        assert_eq!(opening_position(Some((at, MONITOR)), MONITOR, size), (2120, 840));
    }

    #[test]
    fn the_size_follows_the_content_the_width_choice_and_the_scale() {
        assert_eq!(fitted_size(false, 500.0, 1.0, MONITOR), (440, 500));
        assert_eq!(fitted_size(true, 500.2, 1.5, MONITOR), (1200, 751));
        // At most four fifths of the monitor's height, at least the minimum.
        assert_eq!(fitted_size(false, 5000.0, 1.0, MONITOR), (440, 1152));
        assert_eq!(fitted_size(false, 10.0, 1.0, MONITOR), (440, 200));
        // Never wider than the monitor.
        let small = WindowRect { x: 0, y: 0, width: 1280, height: 720 };
        assert_eq!(fitted_size(true, 300.0, 2.0, small), (1280, 576));
    }

    #[test]
    fn it_hides_only_after_another_program_stayed_in_front() {
        let ms = Duration::from_millis;
        assert!(on_screen(true, None));
        // The focus hand-over between the window and the game: 30 to 140 ms of neither.
        assert!(on_screen(true, Some(ms(0))));
        assert!(on_screen(true, Some(ms(140))));
        assert!(on_screen(true, Some(ms(299))));
        assert!(!on_screen(true, Some(ms(300))));
        assert!(!on_screen(true, Some(ms(5000))));
        // Closed with its button: never on screen.
        assert!(!on_screen(false, None));
        assert!(!on_screen(false, Some(ms(0))));
    }
}
