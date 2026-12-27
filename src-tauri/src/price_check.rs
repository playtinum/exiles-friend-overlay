//! The Price Check Module's window and hotkey (spec 0004; ADR 0004).
//!
//! While the Module is on and PoE2 is in front, its hotkey is **registered**
//! with Windows (so the game does not see it). One press: one copy in the
//! game, one clipboard read, and the Price Check window opens beside the
//! cursor with the Item Text. Nothing else is ever sent to the game, and
//! nothing happens at all while the Module is off.
//!
//! The window is shown without activation and never takes the focus by
//! itself; a click into a number field asks for the keyboard
//! (`focus_price_check`). It closes by its button, by `Esc` (registered
//! while the window is open, so only the window closes), by a click in the
//! game outside it, and when neither the game nor the app is in front.
//!
//! The copy and the clipboard read follow LazyPoe2's `item_copy.rs`
//! (GPL-3.0, ADR 0005).

use crate::core::config::PriceCheckConfig;
use crate::core::hotkey::ActionHotkey;
use crate::core::layout::WindowRect;
use crate::live::{self, SharedState};
use crate::platform::{self, Foreground};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MENU,
    VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, PeekMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_HOTKEY, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub const LABEL: &str = "price-check";
const HOTKEY_ID: i32 = 0x5EF1;
const ESC_ID: i32 = 0x5EF2;
const VK_C: u16 = 0x43;
const CF_UNICODETEXT: u32 = 13;
/// How long the game gets to copy the hovered Item.
const COPY_TIMEOUT: Duration = Duration::from_millis(1000);
/// Once the clipboard changed, how long it must hold still before the one read.
const SETTLE: Duration = Duration::from_millis(60);
const KEY_GAP: Duration = Duration::from_millis(25);
/// A refused registration is tried again this often, not on every pass.
const RETRY_REFUSED: Duration = Duration::from_secs(5);
/// The window's size in logical pixels: the page's panel width, and the
/// height until the page has measured its content.
const WIDTH: f64 = 420.0;
const FIRST_HEIGHT: f64 = 560.0;
const MIN_HEIGHT: f64 = 120.0;
/// At most this share of the monitor's height (spec 0004, "The Price Check window").
const MAX_HEIGHT_SHARE: f64 = 0.8;
/// Distance between the cursor and the window.
const CURSOR_GAP: i32 = 32;
pub const HOTKEY_TAKEN: &str = "This hotkey is in use by another program.";

/// The window, and the game window that was in front at the last check.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static GAME: AtomicIsize = AtomicIsize::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);
/// The last check's payload, for a page that loaded after its event.
static LAST: Mutex<Option<Value>> = Mutex::new(None);
/// Where the cursor was at the last check (the window is placed beside it).
static CURSOR: Mutex<(i32, i32)> = Mutex::new((0, 0));
/// Windows refused the hotkey (shown in Settings).
static HOTKEY_REFUSED: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether Windows refused the configured hotkey.
pub fn hotkey_refused() -> bool {
    HOTKEY_REFUSED.load(Ordering::SeqCst)
}

/// Starts the Price Check thread. It does nothing visible until the Module
/// is switched on.
pub fn spawn(app: AppHandle, shared: SharedState) {
    std::thread::Builder::new()
        .name("price-check".into())
        .spawn(move || run(app, shared))
        .expect("spawn price-check thread");
}

/// The hidden window, created when the Module is first switched on.
fn create_window(app: &AppHandle) -> Option<isize> {
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("price-check.html".into()))
        .title("Exiles Friend: Price Check")
        .inner_size(WIDTH, FIRST_HEIGHT)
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
        .map_err(|e| logln!("cannot create the Price Check window: {e}"))
        .ok()?;
    let hwnd = win.hwnd().ok()?.0 as isize;
    set_no_activate(hwnd, true);
    Some(hwnd)
}

fn set_no_activate(hwnd: isize, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE);
        let tool = WS_EX_TOOLWINDOW as isize;
        let flag = WS_EX_NOACTIVATE as isize;
        let wanted = if on { style | tool | flag } else { (style | tool) & !flag };
        if wanted != style {
            SetWindowLongPtrW(hwnd as _, GWL_EXSTYLE, wanted);
        }
    }
}

/// Hides the window and tells its page to drop its Listings.
fn hide(app: &AppHandle) {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if SHOWN.swap(false, Ordering::SeqCst) {
        unsafe { ShowWindow(hwnd as _, SW_HIDE) };
        set_no_activate(hwnd, true);
        let _ = app.emit_to(LABEL, "price-check://closed", ());
    }
}

fn modifiers(key: ActionHotkey) -> u32 {
    (if key.ctrl { MOD_CONTROL } else { 0 }) | (if key.shift { MOD_SHIFT } else { 0 }) | (if key.alt { MOD_ALT } else { 0 })
}

/// Owns the registered hotkeys: `RegisterHotKey` without a window posts
/// `WM_HOTKEY` to the registering thread's queue.
fn run(app: AppHandle, shared: SharedState) {
    let mut registered: Option<ActionHotkey> = None;
    let mut refused: Option<(ActionHotkey, Instant)> = None;
    let mut esc_registered = false;
    let mut button_was_down = false;
    loop {
        let config: PriceCheckConfig = live::lock(&shared).config.price_check.clone();
        let fg = platform::foreground();

        // The window exists only while the Module is on.
        if config.enabled && WINDOW.load(Ordering::SeqCst) == 0 {
            if let Some(hwnd) = create_window(&app) {
                WINDOW.store(hwnd, Ordering::SeqCst);
            }
        } else if !config.enabled && WINDOW.load(Ordering::SeqCst) != 0 {
            hide(&app);
            if let Some(win) = app.get_webview_window(LABEL) {
                let _ = win.destroy();
            }
            WINDOW.store(0, Ordering::SeqCst);
            *lock(&LAST) = None;
        }

        // The hotkey is registered only while the Module is on and the game is in front.
        let wanted = if config.enabled && fg == Foreground::Game && WINDOW.load(Ordering::SeqCst) != 0 { config.hotkey } else { None };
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
                            logln!("the Price Check hotkey {key} is in use by another program");
                        }
                        refused = Some((key, Instant::now()));
                        HOTKEY_REFUSED.store(true, Ordering::SeqCst);
                    }
                }
            }
        }

        let shown = SHOWN.load(Ordering::SeqCst);
        // Esc while the window is open and the game has the keyboard: registered
        // too, so only the window closes. (With the window focused, its page handles Esc.)
        let want_esc = shown && fg == Foreground::Game;
        if want_esc != esc_registered {
            unsafe {
                if want_esc {
                    esc_registered = RegisterHotKey(std::ptr::null_mut(), ESC_ID, MOD_NOREPEAT, u32::from(VK_ESCAPE)) != 0;
                } else {
                    UnregisterHotKey(std::ptr::null_mut(), ESC_ID);
                    esc_registered = false;
                }
            }
        }
        if shown && fg == Foreground::Other {
            hide(&app);
        }
        // A click in the game outside the window closes it (only observed).
        let button_down = key_down(VK_LBUTTON);
        if shown && fg == Foreground::Game && button_down && !button_was_down && !cursor_over_window() {
            hide(&app);
        }
        button_was_down = button_down;

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message != WM_HOTKEY {
                    continue;
                }
                if msg.wParam == HOTKEY_ID as usize {
                    if let Some(key) = registered {
                        on_hotkey(&app, key, &config);
                    }
                } else if msg.wParam == ESC_ID as usize {
                    hide(&app);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn cursor_over_window() -> bool {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    platform::window_rect(WINDOW.load(Ordering::SeqCst) as _)
        .is_some_and(|r| p.x >= r.x && p.x < r.x + r.width && p.y >= r.y && p.y < r.y + r.height)
}

/// One press of the hotkey: one copy, one clipboard read. With an Item, the
/// window opens with it; without one, nothing happens.
fn on_hotkey(app: &AppHandle, hotkey: ActionHotkey, config: &PriceCheckConfig) {
    let game = unsafe { GetForegroundWindow() } as isize;
    let Some(item_text) = copy_hovered_item(hotkey.key.to_vk()) else {
        logln!("price check: hotkey pressed, no item under the cursor");
        return;
    };
    let head: Vec<&str> = item_text.lines().take(4).collect();
    logln!("price check: {} ({} lines), league {:?}", head.join(" | "), item_text.lines().count(), config.league);
    GAME.store(game, Ordering::SeqCst);
    let payload = json!({ "itemText": item_text, "league": config.league, "listings": config.listings });
    *lock(&LAST) = Some(payload.clone());
    let _ = app.emit_to(LABEL, "price-check://item", payload);

    let hwnd = WINDOW.load(Ordering::SeqCst);
    set_no_activate(hwnd, true);
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    *lock(&CURSOR) = (p.x, p.y);
    if let Some(size) = platform::window_rect(hwnd as _) {
        place(hwnd, p, size.width, size.height);
    }
    unsafe { ShowWindow(hwnd as _, SW_SHOWNOACTIVATE) };
    SHOWN.store(true, Ordering::SeqCst);
}

/// The monitor under a point, as a rectangle in physical pixels.
fn monitor_at(p: POINT) -> Option<WindowRect> {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info) } == 0 {
        return None;
    }
    let m = info.rcMonitor;
    Some(WindowRect { x: m.left, y: m.top, width: m.right - m.left, height: m.bottom - m.top })
}

/// Where a window of a size goes: beside the cursor on the side with room,
/// vertically centred on it, and always inside the monitor. Pure.
fn placement(cursor: (i32, i32), size: (i32, i32), monitor: WindowRect) -> (i32, i32) {
    let (right, bottom) = (monitor.x + monitor.width, monitor.y + monitor.height);
    let mut x = cursor.0 + CURSOR_GAP;
    if x + size.0 > right {
        x = cursor.0 - CURSOR_GAP - size.0;
    }
    let x = x.clamp(monitor.x, (right - size.0).max(monitor.x));
    let y = (cursor.1 - size.1 / 2).clamp(monitor.y, (bottom - size.1).max(monitor.y));
    (x, y)
}

/// Moves and sizes the window (physical pixels) without activating it.
fn place(hwnd: isize, cursor: POINT, width: i32, height: i32) {
    let (x, y) = match monitor_at(cursor) {
        Some(monitor) => placement((cursor.x, cursor.y), (width, height), monitor),
        None => (cursor.x + CURSOR_GAP, cursor.y),
    };
    unsafe { SetWindowPos(hwnd as _, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE) };
}

/// The window's height for a content height (logical pixels), at a scale and
/// on a monitor of a height (physical): fits the content, at least
/// [`MIN_HEIGHT`], at most the allowed share of the monitor. Pure.
fn fitted_height(content: f64, scale: f64, monitor_height: i32) -> i32 {
    let wanted = (content.max(MIN_HEIGHT) * scale).ceil();
    let most = (f64::from(monitor_height) * MAX_HEIGHT_SHARE).floor();
    wanted.min(most).max(1.0) as i32
}

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    }
}

/// The key events of the game's own item copy, given which keys are held:
/// release the hotkey's key and Shift/Alt (they would change the copy), then
/// Ctrl+C, pressing Ctrl only if it is not already down. Pure.
fn copy_keys(hotkey_vk: u16, held: impl Fn(u16) -> bool) -> Vec<(u16, bool)> {
    let mut keys = Vec::new();
    for vk in [hotkey_vk, VK_SHIFT, VK_MENU] {
        if held(vk) {
            keys.push((vk, true));
        }
    }
    let ctrl_held = held(VK_CONTROL);
    if !ctrl_held {
        keys.push((VK_CONTROL, false));
    }
    keys.push((VK_C, false));
    keys.push((VK_C, true));
    if !ctrl_held {
        keys.push((VK_CONTROL, true));
    }
    keys
}

/// Item Text starts with this line (English client only, spec 0004).
fn is_item_text(text: &str) -> bool {
    text.starts_with("Item Class: ")
}

/// One copy in the game, one clipboard read. `None` if the game copied
/// nothing in time or the text is not an Item's. The clipboard's sequence
/// number tells when it changed without reading it; the text is read a single
/// time and never written back.
fn copy_hovered_item(hotkey_vk: u16) -> Option<String> {
    let before = unsafe { GetClipboardSequenceNumber() };
    for (i, (vk, up)) in copy_keys(hotkey_vk, key_down).into_iter().enumerate() {
        if i > 0 {
            std::thread::sleep(KEY_GAP);
        }
        let input = key(vk, up);
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    }

    let started = Instant::now();
    let mut seen = unsafe { GetClipboardSequenceNumber() };
    while seen == before {
        if started.elapsed() > COPY_TIMEOUT {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
        seen = unsafe { GetClipboardSequenceNumber() };
    }
    // The game may write in several steps (a long unique): wait until the number holds still.
    let mut still = Instant::now();
    while still.elapsed() < SETTLE && started.elapsed() < COPY_TIMEOUT * 2 {
        std::thread::sleep(Duration::from_millis(10));
        let now = unsafe { GetClipboardSequenceNumber() };
        if now != seen {
            seen = now;
            still = Instant::now();
        }
    }
    read_clipboard_text().filter(|text| is_item_text(text))
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if !handle.is_null() {
            let data = GlobalLock(handle) as *const u16;
            if !data.is_null() {
                let max = GlobalSize(handle) / 2;
                let units = std::slice::from_raw_parts(data, max);
                let len = units.iter().position(|&u| u == 0).unwrap_or(max);
                text = Some(String::from_utf16_lossy(&units[..len]));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        text
    }
}

/// The last check, for a page that loaded after its event (`null` while the
/// window is hidden).
#[tauri::command]
pub fn get_price_check() -> Option<Value> {
    if SHOWN.load(Ordering::SeqCst) {
        lock(&LAST).clone()
    } else {
        None
    }
}

/// The page measured its panel: fit the window to it and keep it beside the
/// cursor, inside the monitor.
#[tauri::command]
pub fn report_price_check_size(height: f64) {
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd == 0 || !height.is_finite() || height <= 0.0 {
        return;
    }
    let (x, y) = *lock(&CURSOR);
    let cursor = POINT { x, y };
    let scale = platform::window_scale(hwnd as _);
    let monitor_height = monitor_at(cursor).map(|m| m.height).unwrap_or(1080);
    let (width, height) = ((WIDTH * scale).ceil() as i32, fitted_height(height, scale, monitor_height));
    if platform::window_rect(hwnd as _).is_some_and(|r| r.width == width && r.height == height) {
        return;
    }
    place(hwnd, cursor, width, height);
}

/// The page asks for the keyboard (a number field was clicked).
#[tauri::command]
pub fn focus_price_check(app: AppHandle) {
    if !SHOWN.load(Ordering::SeqCst) || platform::foreground() == Foreground::OwnApp {
        return;
    }
    let hwnd = WINDOW.load(Ordering::SeqCst);
    set_no_activate(hwnd, false);
    unsafe { SetForegroundWindow(hwnd as _) };
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.set_focus();
    }
}

/// Hides the window; if it had the keyboard, the game gets it back.
#[tauri::command]
pub fn close_price_check(app: AppHandle) {
    let ours = platform::foreground() == Foreground::OwnApp;
    hide(&app);
    let game = GAME.load(Ordering::SeqCst);
    if ours && game != 0 {
        unsafe { SetForegroundWindow(game as _) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: WindowRect = WindowRect { x: 0, y: 0, width: 2560, height: 1440 };

    #[test]
    fn the_window_goes_beside_the_cursor_and_stays_on_the_monitor() {
        let size = (420, 600);
        // Room on the right: right of the cursor, centred on it.
        assert_eq!(placement((1000, 700), size, MONITOR), (1032, 400));
        // No room on the right: left of the cursor.
        assert_eq!(placement((2400, 700), size, MONITOR), (2400 - 32 - 420, 400));
        // Top and bottom edges.
        assert_eq!(placement((1000, 10), size, MONITOR).1, 0);
        assert_eq!(placement((1000, 1430), size, MONITOR).1, 1440 - 600);
        // A second monitor to the left (negative coordinates).
        let left = WindowRect { x: -1920, y: 0, width: 1920, height: 1080 };
        assert_eq!(placement((-100, 500), size, left), (-100 - 32 - 420, 200));
        assert_eq!(placement((-1900, 500), size, left), (-1868, 200));
        // A window taller or wider than the monitor starts at its corner.
        assert_eq!(placement((100, 100), (3000, 2000), MONITOR), (0, 0));
    }

    #[test]
    fn the_height_fits_the_content_up_to_four_fifths_of_the_monitor() {
        assert_eq!(fitted_height(500.0, 1.0, 1440), 500);
        assert_eq!(fitted_height(500.2, 1.5, 1440), 751);
        assert_eq!(fitted_height(5000.0, 1.0, 1440), 1152);
        assert_eq!(fitted_height(10.0, 1.0, 1440), 120);
        assert_eq!(fitted_height(800.0, 2.0, 2160), 1600);
    }

    #[test]
    fn the_copy_is_ctrl_c_with_the_hotkeys_keys_released() {
        const F: u16 = 0x46;
        // Alt+F held: release F and Alt, then Ctrl+C with Ctrl pressed and released.
        let held = |vk: u16| vk == F || vk == VK_MENU;
        assert_eq!(copy_keys(F, held), [(F, true), (VK_MENU, true), (VK_CONTROL, false), (VK_C, false), (VK_C, true), (VK_CONTROL, true)]);
        // Ctrl+D held: Ctrl stays down, only C is sent.
        let held = |vk: u16| vk == 0x44 || vk == VK_CONTROL;
        assert_eq!(copy_keys(0x44, held), [(0x44, true), (VK_C, false), (VK_C, true)]);
        // Keys already released by the time the hotkey fires.
        assert_eq!(copy_keys(F, |_| false), [(VK_CONTROL, false), (VK_C, false), (VK_C, true), (VK_CONTROL, true)]);
        // Exactly one C press in every case: one copy per key press.
        for held in [0u16, F, VK_SHIFT, VK_CONTROL] {
            let keys = copy_keys(F, |vk| vk == held);
            assert_eq!(keys.iter().filter(|k| **k == (VK_C, false)).count(), 1);
        }
    }

    #[test]
    fn only_english_item_text_is_taken() {
        assert!(is_item_text("Item Class: Gloves\nRarity: Rare"));
        for text in ["", "hello", "Rarity: Rare", "Classe d'objet : Dagues", " Item Class: Gloves", "item class: gloves"] {
            assert!(!is_item_text(text), "{text:?}");
        }
    }

    #[test]
    fn hotkey_modifiers_map_to_windows_flags() {
        let key = |text: &str| ActionHotkey::parse(text).unwrap().unwrap();
        assert_eq!(modifiers(key("Alt+F")), MOD_ALT);
        assert_eq!(modifiers(key("Ctrl+Shift+D")), MOD_CONTROL | MOD_SHIFT);
    }
}
