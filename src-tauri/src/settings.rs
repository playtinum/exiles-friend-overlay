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
            .inner_size(480.0, 900.0)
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
            logln!("cannot open the Settings window: {e}");
        }
    });
}

#[tauri::command]
pub fn get_settings(shared: tauri::State<'_, SharedState>) -> SettingsModel {
    live::lock(&shared).settings_model()
}

pub(crate) fn write_config(shared: &SharedState, edits: &[(&[&str], serde_json::Value)]) -> Result<(), String> {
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

/// The Price Check section of Settings (spec 0004, "Settings").
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceCheckSettings {
    enabled: bool,
    /// Canonical text, `""` when the Module has no hotkey.
    hotkey: String,
    /// Windows refused the hotkey, or it clashes with an Act Timer hotkey.
    hotkey_error: Option<String>,
    league: String,
    listings: u8,
    /// `"panel"` or `"cursor"` (spec 0007).
    position: &'static str,
    /// The first preset for Rare Items and for Magic ones (spec 0007).
    first_ticks: &'static str,
    first_ticks_magic: &'static str,
    /// poe.ninja is asked for the prices of Currency-like Items (ADR 0008).
    currency_prices: bool,
    /// `config.json` is malformed: the controls are disabled.
    config_error: Option<String>,
}

#[tauri::command]
pub fn get_price_check_settings(shared: tauri::State<'_, SharedState>) -> PriceCheckSettings {
    let s = live::lock(&shared);
    let c = &s.config.price_check;
    PriceCheckSettings {
        enabled: c.enabled,
        hotkey: c.hotkey.map(|k| k.to_string()).unwrap_or_default(),
        hotkey_error: (c.enabled && crate::price_check::hotkey_refused()).then(|| crate::price_check::HOTKEY_TAKEN.to_string()),
        league: c.league.clone(),
        listings: c.listings,
        position: c.position.id(),
        first_ticks: c.first_ticks,
        first_ticks_magic: c.first_ticks_magic,
        currency_prices: c.currency_prices,
        config_error: s.config_error.clone(),
    }
}

/// What Settings may change of the Price Check; only the keys given are written.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceCheckPatch {
    enabled: Option<bool>,
    hotkey: Option<String>,
    league: Option<String>,
    listings: Option<u8>,
    position: Option<String>,
    first_ticks: Option<String>,
    first_ticks_magic: Option<String>,
    currency_prices: Option<bool>,
}

/// Validates and saves Price Check settings to `config.json`
/// (`modules.priceCheck`); returns the settings as they are afterwards.
#[tauri::command(async)]
pub fn set_price_check(shared: tauri::State<'_, SharedState>, patch: PriceCheckPatch) -> Result<PriceCheckSettings, String> {
    let mut edits: Vec<(&str, serde_json::Value)> = Vec::new();
    {
        let s = live::lock(&shared);
        if let Some(e) = &s.config_error {
            return Err(e.clone());
        }
        if let Some(enabled) = patch.enabled {
            edits.push(("enabled", json!(enabled)));
        }
        if let Some(hotkey) = &patch.hotkey {
            edits.push(("hotkey", json!(crate::core::config::validate_price_check_hotkey(&s.config, hotkey)?)));
        }
        if let Some(league) = &patch.league {
            let league = league.trim();
            if league.len() > 100 || league.chars().any(|c| c.is_control() || c == '/' || c == '\\') || league.contains("..") {
                return Err("This is not a league name.".into());
            }
            edits.push(("league", json!(league)));
        }
        if let Some(on) = patch.currency_prices {
            edits.push(("currencyPrices", json!(on)));
        }
        if let Some(listings) = patch.listings {
            if listings != 10 && listings != 20 {
                return Err("Listings can be 10 or 20.".into());
            }
            edits.push(("listings", json!(listings)));
        }
        if let Some(position) = &patch.position {
            let Some(position) = crate::core::config::PriceCheckPosition::parse(position) else {
                return Err("The window position can be panel or cursor.".into());
            };
            edits.push(("position", json!(position.id())));
        }
        for (key, value, magic) in [("firstTicks", &patch.first_ticks, false), ("firstTicksMagic", &patch.first_ticks_magic, true)] {
            if let Some(value) = value {
                let Some(preset) = crate::core::config::first_ticks(value, magic) else {
                    return Err("This preset cannot be the first one.".into());
                };
                edits.push((key, json!(preset)));
            }
        }
    }
    let paths: Vec<[&str; 3]> = edits.iter().map(|(key, _)| ["modules", "priceCheck", *key]).collect();
    let edits: Vec<(&[&str], serde_json::Value)> = paths.iter().zip(edits).map(|(path, (_, value))| (&path[..], value)).collect();
    write_config(&shared, &edits)?;
    logln!("price check settings changed: {patch:?}");
    Ok(get_price_check_settings(shared))
}

/// The Crafting section of Settings (spec 0005, "Settings").
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftingSettings {
    enabled: bool,
    /// Canonical text, `""` when the Module has no hotkey.
    hotkey: String,
    /// Windows refused the hotkey.
    hotkey_error: Option<String>,
    show_chances: bool,
    /// `config.json` is malformed: the controls are disabled.
    config_error: Option<String>,
}

#[tauri::command]
pub fn get_crafting_settings(shared: tauri::State<'_, SharedState>) -> CraftingSettings {
    let s = live::lock(&shared);
    let c = &s.config.crafting;
    CraftingSettings {
        enabled: c.enabled,
        hotkey: c.hotkey.map(|k| k.to_string()).unwrap_or_default(),
        hotkey_error: (c.enabled && crate::crafting::hotkey_refused()).then(|| crate::price_check::HOTKEY_TAKEN.to_string()),
        show_chances: c.show_chances,
        config_error: s.config_error.clone(),
    }
}

/// What Settings may change of Crafting; only the keys given are written.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CraftingPatch {
    enabled: Option<bool>,
    hotkey: Option<String>,
    show_chances: Option<bool>,
}

/// Validates and saves Crafting settings to `config.json`
/// (`modules.crafting`); returns the settings as they are afterwards.
#[tauri::command(async)]
pub fn set_crafting(shared: tauri::State<'_, SharedState>, patch: CraftingPatch) -> Result<CraftingSettings, String> {
    let mut edits: Vec<(&str, serde_json::Value)> = Vec::new();
    {
        let s = live::lock(&shared);
        if let Some(e) = &s.config_error {
            return Err(e.clone());
        }
        if let Some(enabled) = patch.enabled {
            edits.push(("enabled", json!(enabled)));
        }
        if let Some(hotkey) = &patch.hotkey {
            edits.push(("hotkey", json!(crate::core::config::validate_crafting_hotkey(&s.config, hotkey)?)));
        }
        if let Some(show) = patch.show_chances {
            edits.push(("showChances", json!(show)));
        }
    }
    let paths: Vec<[&str; 3]> = edits.iter().map(|(key, _)| ["modules", "crafting", *key]).collect();
    let edits: Vec<(&[&str], serde_json::Value)> = paths.iter().zip(edits).map(|(path, (_, value))| (&path[..], value)).collect();
    write_config(&shared, &edits)?;
    logln!("crafting settings changed: {patch:?}");
    Ok(get_crafting_settings(shared))
}

/// The Siege Planner section of Settings (spec 0006, "Settings").
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiegePlannerSettings {
    enabled: bool,
    /// Canonical text, `""` when the Module has no hotkey.
    hotkey: String,
    /// Windows refused the hotkey.
    hotkey_error: Option<String>,
    /// `config.json` is malformed: the controls are disabled.
    config_error: Option<String>,
}

#[tauri::command]
pub fn get_siege_planner_settings(shared: tauri::State<'_, SharedState>) -> SiegePlannerSettings {
    let s = live::lock(&shared);
    let c = &s.config.siege_planner;
    SiegePlannerSettings {
        enabled: c.enabled,
        hotkey: c.hotkey.map(|k| k.to_string()).unwrap_or_default(),
        hotkey_error: (c.enabled && crate::siege_planner::hotkey_refused()).then(|| crate::siege_planner::HOTKEY_TAKEN.to_string()),
        config_error: s.config_error.clone(),
    }
}

/// What Settings may change of the Siege Planner; only the keys given are written.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiegePlannerPatch {
    enabled: Option<bool>,
    hotkey: Option<String>,
}

/// Validates and saves Siege Planner settings to `config.json`
/// (`modules.siegePlanner`); returns the settings as they are afterwards.
#[tauri::command(async)]
pub fn set_siege_planner(shared: tauri::State<'_, SharedState>, patch: SiegePlannerPatch) -> Result<SiegePlannerSettings, String> {
    let mut edits: Vec<(&[&str], serde_json::Value)> = Vec::new();
    {
        let s = live::lock(&shared);
        if let Some(e) = &s.config_error {
            return Err(e.clone());
        }
        if let Some(enabled) = patch.enabled {
            edits.push((&["modules", "siegePlanner", "enabled"], json!(enabled)));
        }
        if let Some(hotkey) = &patch.hotkey {
            let text = crate::core::config::validate_siege_planner_hotkey(&s.config, hotkey)?;
            edits.push((&["modules", "siegePlanner", "hotkey"], json!(text)));
        }
    }
    write_config(&shared, &edits)?;
    Ok(get_siege_planner_settings(shared))
}
