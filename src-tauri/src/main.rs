// Exiles Friend (spec 0001, spec 0002): a transparent, click-through,
// always-on-top Overlay with one small window per enabled Module (XP Penalty,
// Act Timer), shown only while PoE2 is in the foreground; each window can be
// dragged on its own while the move hotkey (default Ctrl+Shift) is held, or,
// with grouping on (spec 0003), one Group window showing them all.
// Shows live data derived from the Client Log. A tray menu and a Settings
// window control it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod log;

mod capture;
mod core;
mod crafting;
mod item_copy;
mod live;
mod overlay;
mod persist;
mod platform;
mod price_check;
mod prices;
mod settings;
mod siege_planner;
mod trade;
mod tray;

use crate::core::config::ModuleId;
use crate::core::view_model::{GroupContent, ModuleRow, SettingsModel};
use live::{Publisher, Shared, SharedState};
use overlay::{Moves, WindowKey};
use settings::SETTINGS_LABEL;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

/// How often `config.json` is re-read (Settings writes reload it at once).
const CONFIG_RELOAD_INTERVAL: Duration = Duration::from_secs(5);
/// How often the game process check runs.
const PROCESS_CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// Pushes the reader's changes to the windows.
struct AppPublisher(AppHandle);

impl Publisher for AppPublisher {
    fn overlay(&self, module: ModuleId, row: Option<ModuleRow>) {
        let _ = self.0.emit_to(overlay::label(module), "view-model", row);
    }

    fn group(&self, content: &GroupContent) {
        let _ = self.0.emit_to(overlay::GROUP_LABEL, "view-model", content);
    }

    fn settings_open(&self) -> bool {
        self.0.get_webview_window(SETTINGS_LABEL).is_some()
    }

    fn settings(&self, model: &SettingsModel) {
        let _ = self.0.emit_to(SETTINGS_LABEL, "settings-model", model);
    }
}

fn main() {
    logln!("started, version {}", env!("CARGO_PKG_VERSION"));
    let data_dir = persist::data_dir();
    let saved = data_dir.as_deref().map(persist::load_state).unwrap_or_default();
    let legacy_position = saved.legacy_overlay_position;
    let shared: SharedState = Arc::new(Mutex::new(Shared::new(saved, data_dir.clone())));
    let (actions, actions_rx) = live::action_channel();
    let shared_for_exit = shared.clone();

    let app = tauri::Builder::default()
        .manage(shared.clone())
        .manage(actions.clone())
        .invoke_handler(tauri::generate_handler![
            overlay::get_overlay_window,
            overlay::report_group_size,
            settings::get_settings,
            settings::set_module_enabled,
            settings::set_hotkey,
            settings::set_layout,
            settings::select_character,
            settings::save_level,
            settings::timer_action,
            settings::assign_run,
            settings::delete_run,
            settings::delete_unfinished_runs,
            settings::close_settings,
            trade::trade_search,
            trade::trade_fetch,
            trade::trade_leagues,
            trade::open_trade_site,
            trade::open_trade_exchange,
            prices::currency_prices,
            price_check::get_price_check,
            price_check::report_price_check_size,
            price_check::focus_price_check,
            price_check::close_price_check,
            price_check::open_crafting_from_price_check,
            log::log_message,
            crafting::get_crafting,
            crafting::report_crafting_size,
            crafting::set_crafting_wide,
            crafting::drag_crafting,
            crafting::focus_crafting,
            crafting::release_crafting_focus,
            crafting::close_crafting,
            settings::get_crafting_settings,
            settings::set_crafting,
            settings::get_price_check_settings,
            settings::set_price_check,
            settings::get_siege_planner_settings,
            settings::set_siege_planner,
            siege_planner::take_siege_picture,
            siege_planner::capture_siege_picture,
            siege_planner::close_siege_planner,
        ])
        .setup(move |app| {
            // The single Overlay window's position of older versions becomes
            // the XP Penalty window's; the Act Timer goes right below it.
            {
                let monitors = overlay::monitors(app.handle());
                let mut s = live::lock(&shared);
                if let Some(positions) = s.overlay_positions.migrated(legacy_position, &monitors) {
                    logln!("migrated the Overlay position to the Module windows: {positions:?}");
                    s.overlay_positions = positions;
                    s.dirty = true; // saved with the next state.json write
                }
            }

            let moves: Moves = Arc::default();
            let windows = overlay::create_wanted(app.handle(), &shared, &moves);

            live::spawn(shared.clone(), actions_rx, AppPublisher(app.handle().clone()));

            tray::create(app.handle(), &shared)?;
            tray::spawn_refresher(app.handle().clone());

            spawn_housekeeping(shared.clone(), moves.clone());
            overlay::spawn_loop(app.handle().clone(), shared.clone(), actions.clone(), moves, windows);
            price_check::spawn(app.handle().clone(), shared.clone());
            crafting::spawn(app.handle().clone(), shared.clone());
            siege_planner::spawn(app.handle().clone(), shared.clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Exiles Friend");

    app.run(move |_app, event| match event {
        // Closing the last window (both Modules off, Settings closed) must
        // not end the app; only Quit (an explicit exit code) does.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => {
            live::save(&shared_for_exit); // final save on Quit
            logln!("exiting, state saved");
        }
        _ => {}
    });
}

/// Background chores that must not run on the 50 ms loop: saving a Module
/// window's position once its drag has settled (not on every move event),
/// the game process check (display only), and re-reading `config.json` so
/// hand edits apply without a restart.
fn spawn_housekeeping(shared: SharedState, moves: Moves) {
    std::thread::Builder::new()
        .name("housekeeping".into())
        .spawn(move || {
            let mut last_config = Instant::now();
            let mut last_process_check: Option<Instant> = None;
            loop {
                let settled = moves.lock().unwrap_or_else(|e| e.into_inner()).settled(Instant::now());
                if !settled.is_empty() {
                    {
                        let mut s = live::lock(&shared);
                        for (key, position) in settled {
                            match key {
                                WindowKey::Module(module) => s.overlay_positions.set(module, position),
                                // Only the group moves while grouped; the
                                // Module positions stay for ungrouping.
                                WindowKey::Group => s.overlay_positions.set_group_corner(position),
                            }
                        }
                        s.dirty = true;
                    }
                    live::save(&shared);
                }

                if last_process_check.is_none_or(|t| t.elapsed() >= PROCESS_CHECK_INTERVAL) {
                    last_process_check = Some(Instant::now());
                    let present = platform::game_process_running();
                    live::lock(&shared).game_process_present = present;
                }

                if last_config.elapsed() >= CONFIG_RELOAD_INTERVAL {
                    last_config = Instant::now();
                    live::reload_config(&shared);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        })
        .expect("spawn housekeeping thread");
}
