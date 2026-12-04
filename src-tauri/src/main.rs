// Exiles Friend (spec 0001): transparent, click-through, always-on-top overlay
// shown only while PoE2 is in the foreground; draggable while the move hotkey
// (default Ctrl+Shift) is held. Shows live data derived from the Client Log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod live;
mod persist;
mod platform;
mod tray;

use crate::core::hotkey::MoveHotkey;
use crate::core::state::override_level;
use crate::core::view_model::ViewModel;
use live::{Shared, SharedState};
use persist::{MonitorRect, OverlayPosition};
use serde::Serialize;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{Emitter, RunEvent, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const OVERLAY_LABEL: &str = "overlay";
/// A drag counts as finished once the Overlay has not moved for this long.
const MOVE_SETTLE: Duration = Duration::from_millis(600);
/// How often `config.json` is re-read for a changed `moveHotkey`.
const CONFIG_RELOAD_INTERVAL: Duration = Duration::from_secs(5);

/// The current view model; the UI calls this once on load, then listens for
/// `view-model` events.
#[tauri::command]
fn get_view_model(shared: tauri::State<'_, SharedState>) -> ViewModel {
    live::lock(&shared).view_model()
}

/// What the Set level window shows: the Active Character, if any.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetLevelInfo {
    name: String,
    class: String,
    level: u32,
}

#[tauri::command]
fn get_set_level_info(shared: tauri::State<'_, SharedState>) -> Option<SetLevelInfo> {
    live::lock(&shared).state.active_character().map(|c| SetLevelInfo {
        name: c.name.clone(),
        class: c.class.clone(),
        level: c.level,
    })
}

/// Overrides the Active Character's Character Level, persists, updates the
/// Overlay and closes the Set level window.
#[tauri::command]
fn save_level(
    app: tauri::AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, SharedState>,
    level: u32,
) -> Result<(), String> {
    if !(1..=100).contains(&level) {
        return Err("Enter a level from 1 to 100.".into());
    }
    if live::lock(&shared).state.active_character().is_none() {
        return Err("There is no Active Character.".into());
    }
    live::update_state(&shared, |s| override_level(s, level));
    live::save(&shared);
    tray::emit_view_model(&app, &shared);
    tray::invalidate(&app);
    let _ = window.close();
    Ok(())
}

#[tauri::command]
fn close_set_level(window: WebviewWindow) {
    if window.label() == tray::SET_LEVEL_LABEL {
        let _ = window.close();
    }
}

/// Creates the Overlay window from its `tauri.conf.json` entry (which has
/// `create: false`), at the saved position if that is on a current monitor,
/// so it never appears at the default position first.
fn create_overlay(app: &tauri::App, saved: Option<OverlayPosition>) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == OVERLAY_LABEL)
        .expect("overlay window is defined in tauri.conf.json")
        .clone();
    let mut builder = WebviewWindowBuilder::from_config(app.handle(), &config)?;
    if let Some(pos) = saved {
        let monitors: Vec<MonitorRect> = app
            .available_monitors()?
            .iter()
            .map(|m| MonitorRect {
                x: m.position().x,
                y: m.position().y,
                width: m.size().width,
                height: m.size().height,
                scale: m.scale_factor(),
            })
            .collect();
        match pos.place_on(&monitors) {
            // The builder takes logical pixels; the window system converts
            // them back with the scale factor of the monitor containing them.
            Some((p, m)) => {
                builder = builder.position(f64::from(p.x) / m.scale, f64::from(p.y) / m.scale)
            }
            None => eprintln!(
                "exiles-friend: saved Overlay position {},{} is off every monitor, using the default",
                pos.x, pos.y
            ),
        }
    }
    builder.build()
}

fn main() {
    let data_dir = persist::data_dir();
    let saved = data_dir.as_deref().map(persist::load_state).unwrap_or_default();
    let config = data_dir.as_deref().map(persist::load_config).unwrap_or_default();
    let saved_position = saved.overlay_position;
    let shared: SharedState = Arc::new(Mutex::new(Shared::new(saved, data_dir.clone())));
    let hotkey = Arc::new(AtomicU8::new(config.move_hotkey.to_bits()));
    let shared_for_exit = shared.clone();

    let app = tauri::Builder::default()
        .manage(shared.clone())
        .invoke_handler(tauri::generate_handler![
            get_view_model,
            get_set_level_info,
            save_level,
            close_set_level
        ])
        .setup(move |app| {
            let win = create_overlay(app, saved_position)?;
            win.set_ignore_cursor_events(true)?;
            if let Ok(hwnd) = win.hwnd() {
                platform::make_non_activating(hwnd.0 as _);
            }

            let handle = app.handle().clone();
            live::spawn(shared.clone(), move |vm| {
                let _ = handle.emit_to(OVERLAY_LABEL, "view-model", vm);
            });

            tray::create(app.handle(), &shared)?;
            tray::spawn_refresher(app.handle().clone());

            // Remember where the Overlay was dragged to: every move updates
            // `pending`; the housekeeping thread saves it once it settles.
            let pending: Arc<Mutex<Option<(OverlayPosition, Instant)>>> = Arc::default();
            {
                let pending = pending.clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::Moved(p) = event {
                        let pos = OverlayPosition { x: p.x, y: p.y };
                        *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some((pos, Instant::now()));
                    }
                });
            }
            let initial_position = win
                .outer_position()
                .ok()
                .map(|p| OverlayPosition { x: p.x, y: p.y });
            spawn_housekeeping(
                shared.clone(),
                pending,
                saved_position.or(initial_position),
                data_dir.clone(),
                hotkey.clone(),
            );

            // Dev aid: EF_ALWAYS_SHOW=1 keeps the badge visible without the game.
            let always_show = std::env::var("EF_ALWAYS_SHOW").is_ok();

            std::thread::spawn(move || {
                let mut visible: Option<bool> = None;
                let mut edit = false;
                loop {
                    let key = MoveHotkey::from_bits(hotkey.load(Ordering::Relaxed));
                    let want_edit = platform::hotkey_held(key);
                    let want_visible =
                        always_show || platform::foreground_is_game_or_self() || (want_edit && edit);

                    // Visibility is CSS opacity, not show()/hide(): showing a window can
                    // steal focus from the game.
                    if visible != Some(want_visible) {
                        let _ = win.emit("overlay-visible", want_visible);
                        visible = Some(want_visible);
                    }
                    if want_edit != edit {
                        let _ = win.set_ignore_cursor_events(!want_edit);
                        let _ = win.emit("edit-mode", want_edit);
                        edit = want_edit;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Exiles Friend");

    app.run(move |_app, event| {
        if let RunEvent::Exit = event {
            live::save(&shared_for_exit); // final save on Quit
        }
    });
}

/// Background chores that must not run on the visibility loop: saving the
/// Overlay position once a drag has settled (not on every move event), and
/// re-reading `moveHotkey` from `config.json` so edits apply without a restart.
fn spawn_housekeeping(
    shared: SharedState,
    pending: Arc<Mutex<Option<(OverlayPosition, Instant)>>>,
    mut last_position: Option<OverlayPosition>,
    data_dir: Option<std::path::PathBuf>,
    hotkey: Arc<AtomicU8>,
) {
    std::thread::Builder::new()
        .name("housekeeping".into())
        .spawn(move || {
            let mut last_config = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(250));

                let settled = {
                    let mut p = pending.lock().unwrap_or_else(|e| e.into_inner());
                    match *p {
                        Some((pos, at)) if at.elapsed() >= MOVE_SETTLE => {
                            *p = None;
                            Some(pos)
                        }
                        _ => None,
                    }
                };
                if let Some(pos) = settled.filter(|pos| Some(*pos) != last_position) {
                    last_position = Some(pos);
                    {
                        let mut s = live::lock(&shared);
                        s.overlay_position = Some(pos);
                        s.dirty = true;
                    }
                    live::save(&shared);
                }

                if last_config.elapsed() >= CONFIG_RELOAD_INTERVAL {
                    last_config = Instant::now();
                    let key = data_dir
                        .as_deref()
                        .map(persist::load_config)
                        .unwrap_or_default()
                        .move_hotkey;
                    let bits = key.to_bits();
                    if hotkey.swap(bits, Ordering::Relaxed) != bits {
                        eprintln!("exiles-friend: move hotkey is now {key:?}");
                    }
                }
            }
        })
        .expect("spawn housekeeping thread");
}
