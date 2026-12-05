//! The Settings window (spec 0002, "Settings window" and "Settings window
//! contract"): its Tauri commands and opening it from the tray.
//!
//! Module switches and hotkeys are written to `config.json` and re-read
//! right away; the Character Level override changes the state directly;
//! everything the timer records (Character selection, timer actions, Run
//! assignment and deletion) goes through the reader thread as user events.
//! Commands that wait for the reader run off the main thread (`async`).

use crate::core::config::{validate_hotkey, HotkeyAction, ModuleId};
use crate::core::layout::LayoutPatch;
use crate::core::state::override_level;
use crate::core::timer::TimerCommand;
use crate::core::view_model::SettingsModel;
use crate::live::{self, ActionSender, SharedState};
use serde_json::json;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const SETTINGS_LABEL: &str = "settings";

/// Opens (or focuses) the Settings window. This one may take focus: the user
/// opens it deliberately. The Overlay never does.
pub fn open_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    // Creating a webview from a menu event handler can deadlock on Windows
    // (WebView2); build it from another thread.
    let app = app.clone();
    std::thread::spawn(move || {
        let result = WebviewWindowBuilder::new(&app, SETTINGS_LABEL, WebviewUrl::App("settings.html".into()))
            .title("Exiles Friend: Settings")
            .inner_size(480.0, 840.0)
            // Resizable vertically only.
            .min_inner_size(480.0, 360.0)
            .max_inner_size(480.0, 4000.0)
            .resizable(true)
            .maximizable(false)
            .minimizable(false)
            .center()
            .focused(true)
            .always_on_top(true)
            .theme(Some(tauri::Theme::Dark))
            .background_color(tauri::window::Color(24, 21, 18, 255))
            .build();
        if let Err(e) = result {
            eprintln!("exiles-friend: cannot open the Settings window: {e}");
        }
    });
}

#[tauri::command]
pub fn get_settings(shared: tauri::State<'_, SharedState>) -> SettingsModel {
    live::lock(&shared).settings_model()
}

fn write_config(shared: &SharedState, edits: &[(&[&str], serde_json::Value)]) -> Result<(), String> {
    let dir = live::lock(shared)
        .data_dir()
        .map(|d| d.to_path_buf())
        .ok_or("No settings folder (APPDATA is not set).")?;
    crate::persist::write_config_keys(&dir, edits)?;
    live::reload_config(shared);
    Ok(())
}

#[tauri::command(async)]
pub fn set_module_enabled(shared: tauri::State<'_, SharedState>, module: String, enabled: bool) -> Result<(), String> {
    let module = ModuleId::parse(&module).ok_or("Unknown Module.")?;
    write_config(&shared, &[(&["modules", module.key(), "enabled"], json!(enabled))])
}

/// Changes the Layout settings (spec 0003): any of `grouped`, `direction`,
/// `align`, `order`. Written to `config.json` `layout`; the Overlay follows
/// at once.
#[tauri::command(async)]
pub fn set_layout(shared: tauri::State<'_, SharedState>, patch: LayoutPatch) -> Result<(), String> {
    let edits = patch.edits()?;
    let paths: Vec<[&str; 2]> = edits.iter().map(|(key, _)| ["layout", *key]).collect();
    let edits: Vec<(&[&str], serde_json::Value)> =
        paths.iter().zip(edits).map(|(path, (_, value))| (&path[..], value)).collect();
    write_config(&shared, &edits)
}

/// Validates and saves a hotkey; returns the stored text (canonical form,
/// `""` when disabled).
#[tauri::command(async)]
pub fn set_hotkey(shared: tauri::State<'_, SharedState>, action: String, value: String) -> Result<String, String> {
    let action = HotkeyAction::parse(&action).ok_or("Unknown hotkey.")?;
    let text = {
        let s = live::lock(&shared);
        if let Some(e) = &s.config_error {
            return Err(e.clone());
        }
        validate_hotkey(&s.config, action, &value)?
    };
    write_config(&shared, &[(&["modules", "actTimer", action.config_key()], json!(text))])?;
    Ok(text)
}

#[tauri::command(async)]
pub fn select_character(actions: tauri::State<'_, ActionSender>, name: String) -> Result<(), String> {
    actions.request(TimerCommand::SelectCharacter { name })
}

/// Overrides the Active Character's Character Level (what Set level did;
/// the window stays open).
#[tauri::command(async)]
pub fn save_level(shared: tauri::State<'_, SharedState>, level: u32) -> Result<(), String> {
    if !(1..=100).contains(&level) {
        return Err("Enter a level from 1 to 100.".into());
    }
    if live::lock(&shared).state.active_character().is_none() {
        return Err("There is no Active Character.".into());
    }
    live::update_state(&shared, |s| override_level(s, level));
    live::save(&shared);
    Ok(())
}

#[tauri::command(async)]
pub fn timer_action(
    actions: tauri::State<'_, ActionSender>,
    action: String,
    run_id: Option<String>,
) -> Result<(), String> {
    let command = match action.as_str() {
        "pause" => TimerCommand::Pause,
        "resume" => TimerCommand::Resume,
        "reset" => TimerCommand::ResetRun,
        "startRun" => TimerCommand::StartRun,
        "finish" => TimerCommand::Finish { run_id },
        "undoFinish" => TimerCommand::UndoFinish,
        _ => return Err("Unknown timer action.".into()),
    };
    actions.request(command)
}

#[tauri::command(async)]
pub fn assign_run(actions: tauri::State<'_, ActionSender>, run_id: String, name: String) -> Result<(), String> {
    actions.request(TimerCommand::AssignRun { run_id, name })
}

#[tauri::command(async)]
pub fn delete_run(actions: tauri::State<'_, ActionSender>, run_id: String) -> Result<(), String> {
    actions.request(TimerCommand::DeleteRun { run_id })
}

#[tauri::command(async)]
pub fn delete_unfinished_runs(actions: tauri::State<'_, ActionSender>) -> Result<(), String> {
    actions.request(TimerCommand::DeleteUnfinishedRuns)
}

#[tauri::command]
pub fn close_settings(window: WebviewWindow) {
    if window.label() == SETTINGS_LABEL {
        let _ = window.close();
    }
}
