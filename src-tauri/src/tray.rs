//! System-tray icon and menu (spec 0001, "Tray icon"), plus the Set level
//! window it opens.
//!
//! The menu is rebuilt by [`spawn_refresher`] whenever what it shows (the
//! Character list, the Active Character, whether the Client Log was found)
//! changes, so level-ups keep it current. Menu building never happens while
//! the shared state is locked: Tauri runs menu operations on the main thread,
//! which may itself be waiting for that lock.

use crate::core::state::set_active_character;
use crate::live::{self, SharedState};
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

const TRAY_ID: &str = "main";
pub const SET_LEVEL_LABEL: &str = "set-level";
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
}

impl MenuModel {
    fn of(shared: &SharedState) -> Self {
        let s = live::lock(shared);
        MenuModel {
            log_found: s.log_found,
            characters: s
                .state
                .characters_by_recency()
                .into_iter()
                .map(|c| (c.name.clone(), c.class.clone(), c.level))
                .collect(),
            active: s.state.active_character().map(|c| c.name.clone()),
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
        menu.append(&PredefinedMenuItem::separator(app)?)?;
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

    let set_level = match &model.active {
        Some(_) => MenuItem::with_id(app, "set-level", "Set level\u{2026}", true, None::<&str>)?,
        None => MenuItem::with_id(
            app,
            "set-level",
            "Set level\u{2026} (no Active Character)",
            false,
            None::<&str>,
        )?,
    };
    menu.append(&set_level)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "open-config", "Open config folder", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?)?;
    Ok(menu)
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        "quit" => app.exit(0), // the exit handler in main.rs saves state.json
        "open-config" => open_config_folder(app),
        "set-level" => open_set_level_window(app),
        _ => {
            if let Some(name) = id.strip_prefix(CHARACTER_PREFIX) {
                select_character(app, name);
            }
        }
    }
}

fn select_character(app: &AppHandle, name: &str) {
    let shared = app.state::<SharedState>().inner().clone();
    if live::update_state(&shared, |s| set_active_character(s, name)) {
        live::save(&shared);
        emit_view_model(app, &shared);
    }
    // Clicking toggles the check mark by itself; rebuild to show the truth.
    invalidate(app);
}

/// Pushes the current view model to the Overlay right away.
pub fn emit_view_model(app: &AppHandle, shared: &SharedState) {
    let vm = live::lock(shared).view_model();
    let _ = app.emit_to("overlay", "view-model", vm);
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

/// Opens (or focuses) the Set level window. This one may take focus: the user
/// opens it deliberately.
fn open_set_level_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SET_LEVEL_LABEL) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    // Creating a webview from a menu event handler can deadlock on Windows
    // (WebView2); build it from another thread.
    let app = app.clone();
    std::thread::spawn(move || {
        let result = WebviewWindowBuilder::new(
            &app,
            SET_LEVEL_LABEL,
            WebviewUrl::App("set-level.html".into()),
        )
        .title("Exiles Friend: Set level")
        .inner_size(320.0, 176.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .center()
        .focused(true)
        .always_on_top(true)
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(24, 21, 18, 255))
        .build();
        if let Err(e) = result {
            eprintln!("exiles-friend: cannot open the Set level window: {e}");
        }
    });
}
