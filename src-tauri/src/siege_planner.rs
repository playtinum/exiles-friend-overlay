//! The Siege Planner Module's window and hotkey (spec 0006; ADR 0007).
//!
//! While the Module is on and PoE2 is in front, its hotkey is **registered**
//! with Windows (so the game does not see it). One press: one picture of the
//! game window (`capture.rs`), handed to the Siege Planner window, which
//! opens at the right edge of the game's monitor. Nothing is sent to the
//! game, the screen is never looked at without a key press, and nothing
//! happens at all while the Module is off.
//!
//! The window is shown without taking the focus; a click into it gives it
//! the keyboard like any window, a click into the game gives it back. It
//! stays open over the game until its close button or `Esc` (with the window
//! focused) closes it, and is hidden while neither the game nor the app is
//! in front.

use crate::capture;
use crate::core::config::SiegePlannerConfig;
use crate::core::hotkey::ActionHotkey;
use crate::core::layout::WindowRect;
use crate::live::{self, SharedState};
use crate::platform::{self, Foreground};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, PeekMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, MSG, PM_REMOVE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_HOTKEY,
};

pub const LABEL: &str = "siege-planner";
const HOTKEY_ID: i32 = 0x5EF3;
/// A refused registration is tried again this often, not on every pass.
const RETRY_REFUSED: Duration = Duration::from_secs(5);
/// How long Windows gets to take the hidden window off the screen before the picture.
const HIDE_SETTLE: Duration = Duration::from_millis(80);
/// The window's width in logical pixels.
const WIDTH: f64 = 460.0;
/// The window's share of the monitor's height.
const HEIGHT_SHARE: f64 = 0.8;
/// Distance to the monitor's right edge, in logical pixels.
const EDGE_GAP: f64 = 24.0;
pub const HOTKEY_TAKEN: &str = "This hotkey is in use by another program.";

/// The window, and the game window that was in front at the last press.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static GAME: AtomicIsize = AtomicIsize::new(0);
/// The user has it open (a press opened it, the close button has not closed it).
static OPEN: AtomicBool = AtomicBool::new(false);
/// It is on the screen right now.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// It has been put at its first place; after that the user's place is kept.
static PLACED: AtomicBool = AtomicBool::new(false);
/// The last picture, as a BMP file, until the page has taken it.
static PICTURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
/// Windows refused the hotkey (shown in Settings).
static HOTKEY_REFUSED: AtomicBool = AtomicBool::new(false);
/// The window's picture button was clicked: one picture is owed.
static BUTTON: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether Windows refused the configured hotkey.
pub fn hotkey_refused() -> bool {
    HOTKEY_REFUSED.load(Ordering::SeqCst)
}

/// Starts the Siege Planner thread. It does nothing visible until the Module
/// is switched on.
pub fn spawn(app: AppHandle, shared: SharedState) {
    std::thread::Builder::new()
        .name("siege-planner".into())
        .spawn(move || run(app, shared))
        .expect("spawn siege-planner thread");
}

/// The hidden window, created when the Module is switched on.
fn create_window(app: &AppHandle) -> Option<isize> {
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("siege-planner.html".into()))
        .title("Exiles Friend: Siege Planner")
        .inner_size(WIDTH, 720.0)
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| logln!("cannot create the Siege Planner window: {e}"))
        .ok()?;
    Some(win.hwnd().ok()?.0 as isize)
}

fn show(hwnd: isize) {
    if !SHOWN.swap(true, Ordering::SeqCst) {
        unsafe {
            SetWindowPos(hwnd as _, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            ShowWindow(hwnd as _, SW_SHOWNOACTIVATE);
        }
    }
}

fn hide(hwnd: isize) {
    if SHOWN.swap(false, Ordering::SeqCst) {
        unsafe { ShowWindow(hwnd as _, SW_HIDE) };
    }
}

fn modifiers(key: ActionHotkey) -> u32 {
    (if key.ctrl { MOD_CONTROL } else { 0 }) | (if key.shift { MOD_SHIFT } else { 0 }) | (if key.alt { MOD_ALT } else { 0 })
}

/// Owns the registered hotkey: `RegisterHotKey` without a window posts
/// `WM_HOTKEY` to the registering thread's queue.
fn run(app: AppHandle, shared: SharedState) {
    let mut registered: Option<ActionHotkey> = None;
    let mut refused: Option<(ActionHotkey, Instant)> = None;
    loop {
        let config: SiegePlannerConfig = live::lock(&shared).config.siege_planner.clone();
        let fg = platform::foreground();

        // The window exists only while the Module is on.
        if config.enabled && WINDOW.load(Ordering::SeqCst) == 0 {
            if let Some(hwnd) = create_window(&app) {
                WINDOW.store(hwnd, Ordering::SeqCst);
                logln!("siege planner: switched on");
            }
        } else if !config.enabled && WINDOW.load(Ordering::SeqCst) != 0 {
            hide(WINDOW.load(Ordering::SeqCst));
            if let Some(win) = app.get_webview_window(LABEL) {
                let _ = win.destroy();
            }
            WINDOW.store(0, Ordering::SeqCst);
            OPEN.store(false, Ordering::SeqCst);
            PLACED.store(false, Ordering::SeqCst);
            *lock(&PICTURE) = None;
            logln!("siege planner: switched off");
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
                            logln!("the Siege Planner hotkey {key} is in use by another program");
                        }
                        refused = Some((key, Instant::now()));
                        HOTKEY_REFUSED.store(true, Ordering::SeqCst);
                    }
                }
            }
        }

        // Open means: on the screen while the game or the app is in front.
        if hwnd != 0 {
            if OPEN.load(Ordering::SeqCst) && fg != Foreground::Other {
                show(hwnd);
            } else {
                hide(hwnd);
            }
        }

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_HOTKEY && msg.wParam == HOTKEY_ID as usize && registered.is_some() && hwnd != 0 {
                    take_picture(&app, hwnd, GetForegroundWindow() as isize, "hotkey pressed");
                }
            }
        }
        // One click on the window's picture button: one picture of the game
        // window the last picture came from.
        if BUTTON.swap(false, Ordering::SeqCst) && config.enabled && hwnd != 0 {
            take_picture(&app, hwnd, GAME.load(Ordering::SeqCst), "button clicked");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// One press of the hotkey or one click on the window's picture button: one
/// picture of the game window, and the window opens with it. Without a
/// picture, nothing changes.
fn take_picture(app: &AppHandle, hwnd: isize, game: isize, cause: &str) {
    let started = Instant::now();
    let game = game as windows_sys::Win32::Foundation::HWND;
    let Some(area) = capture::client_area(game) else {
        logln!("siege planner: {cause}, the game window has no area to take a picture of");
        return;
    };
    // Our own window must not be in the picture.
    if SHOWN.load(Ordering::SeqCst) {
        hide(hwnd);
        std::thread::sleep(HIDE_SETTLE);
    }
    let Some(pixels) = capture::screen_pixels(area) else {
        logln!("siege planner: Windows refused the picture of {}x{}", area.width, area.height);
        return;
    };
    let blank = capture::is_blank(&pixels);
    logln!(
        "siege planner: {cause}, picture {}x{} in {} ms{}",
        area.width,
        area.height,
        started.elapsed().as_millis(),
        if blank { ", all one colour (exclusive fullscreen?)" } else { "" }
    );
    GAME.store(game as isize, Ordering::SeqCst);
    *lock(&PICTURE) = Some(capture::bmp(area.width as u32, area.height as u32, pixels));
    let _ = app.emit_to(LABEL, "siege-planner://picture", json!({ "width": area.width, "height": area.height, "blank": blank }));

    if !PLACED.swap(true, Ordering::SeqCst) {
        place(hwnd, game as isize);
    }
    OPEN.store(true, Ordering::SeqCst);
    show(hwnd);
}

/// The monitor a window is on, as a rectangle in physical pixels.
fn monitor_of(hwnd: isize) -> Option<WindowRect> {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTONEAREST), &mut info) } == 0 {
        return None;
    }
    let m = info.rcMonitor;
    Some(WindowRect { x: m.left, y: m.top, width: m.right - m.left, height: m.bottom - m.top })
}

/// The window's first place: at the right edge of a monitor, vertically
/// centred, a share of its height. Never wider or taller than the monitor. Pure.
fn first_place(monitor: WindowRect, scale: f64) -> WindowRect {
    let width = ((WIDTH * scale).ceil() as i32).min(monitor.width);
    let height = ((f64::from(monitor.height) * HEIGHT_SHARE).round() as i32).min(monitor.height);
    let gap = (EDGE_GAP * scale).round() as i32;
    let x = (monitor.x + monitor.width - gap - width).max(monitor.x);
    WindowRect { x, y: monitor.y + (monitor.height - height) / 2, width, height }
}

/// Puts the window on the game's monitor.
fn place(hwnd: isize, game: isize) {
    let Some(monitor) = monitor_of(game) else { return };
    // Move it there first, so its scale is that monitor's.
    platform::set_window_rect(hwnd as _, WindowRect { x: monitor.x, y: monitor.y, width: 200, height: 200 });
    platform::set_window_rect(hwnd as _, first_place(monitor, platform::window_scale(hwnd as _)));
}

/// The last picture as a BMP file, once: the page takes it and it is gone
/// here. Empty if there is none.
#[tauri::command]
pub fn take_siege_picture() -> tauri::ipc::Response {
    tauri::ipc::Response::new(lock(&PICTURE).take().unwrap_or_default())
}

/// The window's picture button: asks for one picture of the game window, the
/// same as one press of the hotkey. One click, one picture.
#[tauri::command]
pub fn capture_siege_picture() {
    BUTTON.store(true, Ordering::SeqCst);
}

/// Closes the window; if it had the keyboard, the game gets it back.
#[tauri::command]
pub fn close_siege_planner() {
    let ours = platform::foreground() == Foreground::OwnApp;
    OPEN.store(false, Ordering::SeqCst);
    hide(WINDOW.load(Ordering::SeqCst));
    *lock(&PICTURE) = None;
    let game = GAME.load(Ordering::SeqCst);
    if ours && game != 0 {
        unsafe { SetForegroundWindow(game as _) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_starts_at_the_right_edge_of_the_games_monitor() {
        let monitor = WindowRect { x: 0, y: 0, width: 2560, height: 1440 };
        assert_eq!(first_place(monitor, 1.0), WindowRect { x: 2560 - 24 - 460, y: 144, width: 460, height: 1152 });
        // 150 % scaling: wider window, wider gap, same share of the height.
        assert_eq!(first_place(monitor, 1.5), WindowRect { x: 2560 - 36 - 690, y: 144, width: 690, height: 1152 });
        // A second monitor to the left (negative coordinates).
        let left = WindowRect { x: -1920, y: 0, width: 1920, height: 1080 };
        assert_eq!(first_place(left, 1.0), WindowRect { x: -24 - 460, y: 108, width: 460, height: 864 });
        // A monitor narrower than the window: the window fills its width.
        let narrow = WindowRect { x: 0, y: 0, width: 400, height: 800 };
        assert_eq!(first_place(narrow, 1.0), WindowRect { x: 0, y: 80, width: 400, height: 640 });
    }
}
