//! System-tray icon and menu (spec 0002, "Tray icon").
//!
//! The menu is rebuilt by [`spawn_refresher`] whenever what it shows (the
//! Character list, the Active Character, whether the Client Log was found,
//! the Act Timer's state and hotkeys) changes, so level-ups and timer changes
//! keep it current. Menu building never happens while the shared state is
//! locked: Tauri runs menu operations on the main thread, which may itself be
//! waiting for that lock.
//!
//! Timer actions and Character selection go to the reader thread through the
//! [`ActionSender`]; the menu never blocks on them.

use crate::core::config::HotkeyAction;
use crate::core::timer::{self, Actions, TimerCommand};
use crate::live::{self, ActionSender, SharedState};
use crate::settings;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

const TRAY_ID: &str = "main";
const CHARACTER_PREFIX: &str = "character:";
const REFRESH_INTERVAL: Duration = Duration::from_millis(250);

/// Everything the menu shows; the menu is rebuilt when this changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MenuModel {
    log_found: bool,
    /// (name, class, level), most recently seen first.
    characters: Vec<(String, String, u32)>,
    /// Name of the Active Character, if it is a known Character.
    active: Option<String>,
    /// The timer block; `None` while the Act Timer Module is off.
    timer: Option<TimerMenu>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TimerMenu {
    actions: Actions,
    /// Manual pause on: show Resume instead of Pause.
    paused: bool,
    /// The Active Character has no Run: show Start Run instead of Reset Run.
    show_start: bool,
    /// The Current Run is finished: show Undo Finish instead of Finish Run.
    finished: bool,
    pause_hotkey: String,
    finish_hotkey: String,
}

impl MenuModel {
    fn of(shared: &SharedState) -> Self {
        let s = live::lock(shared);
        let state = &s.state;
        let timer = s.config.act_timer.enabled.then(|| TimerMenu {
            actions: timer::available_actions(state),
            paused: state.timer.manual_pause,
            show_start: state
                .active_character
                .as_deref()
                .is_some_and(|a| state.timer.latest_run_of(a).is_none()),
            finished: timer::current_run(state).is_some_and(|r| r.is_finished()),
            pause_hotkey: s.config.hotkey_text(HotkeyAction::Pause),
            finish_hotkey: s.config.hotkey_text(HotkeyAction::Finish),
        });
        MenuModel {
            log_found: s.log_found,
            characters: state
                .characters_by_recency()
                .into_iter()
                .map(|c| (c.name.clone(), c.class.clone(), c.level))
                .collect(),
            active: state.active_character().map(|c| c.name.clone()),
            timer,
        }
    }
}

/// The model the current tray menu was built from; `None` forces a rebuild.
#[derive(Default)]
struct BuiltMenu(Mutex<Option<MenuModel>>);

/// Creates the tray icon. Call once, from `setup`.
pub fn create(app: &AppHandle, shared: &SharedState) -> tauri::Result<()> {
    let model = MenuModel::of(shared);
    let menu = build_menu(app, &model)?;
    app.manage(BuiltMenu(Mutex::new(Some(model))));
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Exiles Friend")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(on_menu_event);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Starts the thread that keeps the menu current.
pub fn spawn_refresher(app: AppHandle) {
    std::thread::Builder::new()
        .name("tray-refresh".into())
        .spawn(move || loop {
            refresh(&app);
            std::thread::sleep(REFRESH_INTERVAL);
        })
        .expect("spawn tray refresh thread");
}

/// Makes the next [`refresh`] rebuild the menu (e.g. after a click toggled a
/// check mark on its own).
pub fn invalidate(app: &AppHandle) {
    if let Some(built) = app.try_state::<BuiltMenu>() {
        *built.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn refresh(app: &AppHandle) {
    let shared = app.state::<SharedState>();
    let model = MenuModel::of(&shared);
    {
        let built = app.state::<BuiltMenu>();
        let mut last = built.0.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref() == Some(&model) {
            return;
        }
        *last = Some(model.clone());
    }
    let result = build_menu(app, &model).and_then(|menu| match app.tray_by_id(TRAY_ID) {
        Some(tray) => tray.set_menu(Some(menu)),
        None => Ok(()),
    });
    if let Err(e) = result {
        eprintln!("exiles-friend: cannot update the tray menu: {e}");
        invalidate(app);
    }
}

/// Menu texts treat `&` as a mnemonic marker.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

/// `Label (Ctrl+Shift+P)`, or just `Label` without a hotkey.
fn with_hotkey(label: &str, hotkey: &str) -> String {
    if hotkey.is_empty() {
        label.to_string()
    } else {
        format!("{label} ({hotkey})")
    }
}

fn build_menu(app: &AppHandle, model: &MenuModel) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    if !model.log_found {
        menu.append(&MenuItem::with_id(
            app,
            "log-not-found",
            "Client Log not found: set clientLogPath in config.json",
            false,
            None::<&str>,
        )?)?;
    }

    let characters = Submenu::with_id(app, "characters", "Active Character", true)?;
    if model.characters.is_empty() {
        characters.append(&MenuItem::with_id(
            app,
            "no-characters",
            "No Characters known yet (level up once)",
            false,
            None::<&str>,
        )?)?;
    }
    for (name, class, level) in &model.characters {
        let checked = model.active.as_deref() == Some(name.as_str());
        characters.append(&CheckMenuItem::with_id(
            app,
            format!("{CHARACTER_PREFIX}{name}"),
            menu_text(&format!("{name} ({class}, level {level})")),
            true,
            checked,
            None::<&str>,
        )?)?;
    }
    menu.append(&characters)?;
    menu.append(&MenuItem::with_id(app, "settings", "Settings\u{2026}", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    if let Some(t) = &model.timer {
        let a = t.actions;
        let pause = if t.paused {
            MenuItem::with_id(app, "timer:resume", with_hotkey("Resume timer", &t.pause_hotkey), a.resume, None::<&str>)?
        } else {
            MenuItem::with_id(app, "timer:pause", with_hotkey("Pause timer", &t.pause_hotkey), a.pause, None::<&str>)?
        };
        menu.append(&pause)?;
        if t.show_start {
            menu.append(&MenuItem::with_id(app, "timer:start", "Start Run", a.start_run, None::<&str>)?)?;
        } else {
            let reset = Submenu::with_id(app, "timer:reset-menu", "Reset Run", a.reset)?;
            reset.append(&MenuItem::with_id(app, "timer:reset", "Confirm reset", a.reset, None::<&str>)?)?;
            menu.append(&reset)?;
        }
        let finish = if t.finished {
            MenuItem::with_id(app, "timer:undo", "Undo Finish", a.undo_finish, None::<&str>)?
        } else {
            MenuItem::with_id(app, "timer:finish", with_hotkey("Finish Run", &t.finish_hotkey), a.finish, None::<&str>)?
        };
        menu.append(&finish)?;
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }

    menu.append(&MenuItem::with_id(app, "open-config", "Open config folder", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?)?;
    Ok(menu)
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    let command = match id {
        "quit" => {
            app.exit(0); // the exit handler in main.rs saves state.json
            return;
        }
        "open-config" => {
            open_config_folder(app);
            return;
        }
        "settings" => {
            settings::open_window(app);
            return;
        }
        "timer:pause" => TimerCommand::Pause,
        "timer:resume" => TimerCommand::Resume,
        "timer:reset" => TimerCommand::ResetRun,
        "timer:start" => TimerCommand::StartRun,
        "timer:finish" => TimerCommand::Finish { run_id: None },
        "timer:undo" => TimerCommand::UndoFinish,
        _ => match id.strip_prefix(CHARACTER_PREFIX) {
            Some(name) => TimerCommand::SelectCharacter { name: name.to_string() },
            None => return,
        },
    };
    app.state::<ActionSender>().send(command);
    // Clicking toggles a check mark by itself; rebuild to show the truth.
    invalidate(app);
}

fn open_config_folder(app: &AppHandle) {
    let shared = app.state::<SharedState>();
    let Some(dir) = live::lock(&shared).data_dir().map(|d| d.to_path_buf()) else {
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("exiles-friend: cannot create {}: {e}", dir.display());
        return;
    }
    if let Err(e) = std::process::Command::new("explorer.exe").arg(&dir).spawn() {
        eprintln!("exiles-friend: cannot open Explorer: {e}");
    }
}
