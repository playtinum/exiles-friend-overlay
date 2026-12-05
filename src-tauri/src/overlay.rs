//! The Overlay's Module windows (spec 0002, "Window behaviour"): one small
//! window per enabled Module, each with its own saved position.
//!
//! Every Module window is transparent, borderless, always on top, not in the
//! taskbar, non-activating (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) and
//! click-through. It shows itself through CSS opacity (`overlay-visible`
//! events), never `show()`, which could take focus from the game. A Module
//! that is switched off has no window at all: its window is destroyed and
//! created again, at its saved position, when the Module is switched on.
//!
//! Contract with the page (`index.html` + `main.js`), per window:
//! - `get_overlay_window` (the only command an Overlay window may call)
//!   returns an [`OverlayWindowModel`]: which Module the window shows, its
//!   row, and the current `visible`, `edit` and `hold` values. The page calls
//!   it once, after registering its event listeners; events win over it.
//! - Events, sent only to the windows they concern: `view-model` (that
//!   Module's row; see [`crate::core::view_model::OverlayViewModel::row`]),
//!   `overlay-visible` and `edit-mode` (all windows, bool), `hotkey-hold`
//!   (Act Timer window only, `"reset"`, `"finish"` or `null`).

use crate::core::config::ModuleId;
use crate::core::hotkey::{ActionHotkey, HotkeyKind, HotkeyTracker};
use crate::core::timer::TimerCommand;
use crate::core::view_model::{HoldKind, OverlayWindowModel};
use crate::live::{self, ActionSender, SharedState};
use crate::persist::{default_position, MonitorRect, OverlayPosition};
use crate::platform::{self, Foreground};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// The `tauri.conf.json` window entry every Module window is built from
/// (`create: false`; it is never created under this label).
const TEMPLATE_LABEL: &str = "overlay";
/// One badge row with its 6 px margin all round: 560 × (6 + 30 + 6) logical
/// pixels. The windows are stacked one row pitch (36 px) apart by default,
/// so neighbouring windows overlap only in their transparent margins.
const WINDOW_WIDTH: f64 = 560.0;
const WINDOW_HEIGHT: f64 = 42.0;
/// A drag counts as finished once a window has not moved for this long.
pub const MOVE_SETTLE: Duration = Duration::from_millis(600);
/// The visibility, move and action hotkey loop.
const LOOP_INTERVAL: Duration = Duration::from_millis(50);
/// Wait before trying again when a Module window could not be created.
const CREATE_RETRY: Duration = Duration::from_secs(5);

/// The window label of a Module (also listed in `capabilities/overlay.json`).
pub fn label(module: ModuleId) -> &'static str {
    match module {
        ModuleId::XpPenalty => "xp-penalty",
        ModuleId::ActTimer => "act-timer",
    }
}

pub fn module_of(window_label: &str) -> Option<ModuleId> {
    ModuleId::ALL.into_iter().find(|&m| label(m) == window_label)
}

fn title(module: ModuleId) -> &'static str {
    match module {
        ModuleId::XpPenalty => "Exiles Friend: XP Penalty",
        ModuleId::ActTimer => "Exiles Friend: Act Timer",
    }
}

/// The current state of one Module window, loaded by its page.
#[tauri::command]
pub fn get_overlay_window(window: WebviewWindow, shared: tauri::State<'_, SharedState>) -> Result<OverlayWindowModel, String> {
    let module = module_of(window.label()).ok_or("Not an Overlay window.")?;
    Ok(live::lock(&shared).overlay_window_model(module))
}

// ---------------------------------------------------------------------------
// Positions
// ---------------------------------------------------------------------------

/// Window moves per Module that are not saved yet. Every `Moved` event
/// updates the pending position; [`MoveTracker::settled`] hands out the ones
/// that stopped moving and differ from the last known position.
#[derive(Debug, Default)]
pub struct MoveTracker {
    pending: HashMap<ModuleId, (OverlayPosition, Instant)>,
    /// Where each window is known to be: where it was created, or the last
    /// settled move.
    known: HashMap<ModuleId, OverlayPosition>,
}

pub type Moves = Arc<Mutex<MoveTracker>>;

fn lock_moves(moves: &Moves) -> std::sync::MutexGuard<'_, MoveTracker> {
    moves.lock().unwrap_or_else(|e| e.into_inner())
}

impl MoveTracker {
    /// A window was created at `position`: not a move to save.
    pub fn placed(&mut self, module: ModuleId, position: OverlayPosition) {
        self.known.insert(module, position);
        self.pending.remove(&module);
    }

    pub fn moved(&mut self, module: ModuleId, position: OverlayPosition, at: Instant) {
        self.pending.insert(module, (position, at));
    }

    /// Moves that have not changed for [`MOVE_SETTLE`] at `now` and lead
    /// somewhere new; they become the known positions.
    pub fn settled(&mut self, now: Instant) -> Vec<(ModuleId, OverlayPosition)> {
        let done: Vec<ModuleId> = self
            .pending
            .iter()
            .filter(|(_, (_, at))| now.saturating_duration_since(*at) >= MOVE_SETTLE)
            .map(|(&m, _)| m)
            .collect();
        let mut out = Vec::new();
        for module in done {
            let (position, _) = self.pending.remove(&module).expect("listed above");
            if self.known.insert(module, position) != Some(position) {
                out.push((module, position));
            }
        }
        out.sort_by_key(|(m, _)| *m as u8);
        out
    }
}

/// The current monitors in physical pixels with their scale factors.
pub fn monitors(app: &AppHandle) -> Vec<MonitorRect> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| MonitorRect {
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

/// Creates a Module's window from the `tauri.conf.json` template, one row
/// high, at the saved position if that is on a current monitor (otherwise
/// at the Module's default), so it never appears elsewhere first. Created
/// non-focusable and shown without activation; made click-through at once.
pub fn create_window(
    app: &AppHandle,
    module: ModuleId,
    saved: Option<OverlayPosition>,
    moves: &Moves,
) -> tauri::Result<WebviewWindow> {
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == TEMPLATE_LABEL)
        .expect("the overlay window template is defined in tauri.conf.json")
        .clone();
    config.label = label(module).to_string();
    config.title = title(module).to_string();
    config.width = WINDOW_WIDTH;
    config.height = WINDOW_HEIGHT;
    let (x, y) = default_position(module);
    config.x = Some(x);
    config.y = Some(y);
    let mut builder = WebviewWindowBuilder::from_config(app, &config)?;
    if let Some(pos) = saved {
        match pos.place_on(&monitors(app)) {
            // The builder takes logical pixels; the window system converts
            // them back with the scale factor of the monitor containing them.
            Some((p, m)) => builder = builder.position(f64::from(p.x) / m.scale, f64::from(p.y) / m.scale),
            None => eprintln!(
                "exiles-friend: saved {} position {},{} is off every monitor, using the default",
                module.key(),
                pos.x,
                pos.y
            ),
        }
    }
    let win = builder.build()?;
    win.set_ignore_cursor_events(true)?;
    if let Ok(hwnd) = win.hwnd() {
        platform::ensure_non_activating(hwnd.0 as _);
    }
    if let Ok(p) = win.outer_position() {
        lock_moves(moves).placed(module, OverlayPosition { x: p.x, y: p.y });
    }
    let moves = moves.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::Moved(p) = event {
            lock_moves(&moves).moved(module, OverlayPosition { x: p.x, y: p.y }, Instant::now());
        }
    });
    Ok(win)
}

/// Creates the windows of the enabled Modules (at startup, from `setup`).
pub fn create_enabled(app: &AppHandle, shared: &SharedState, moves: &Moves) -> Vec<(ModuleId, WebviewWindow)> {
    let (config, positions) = {
        let s = live::lock(shared);
        (s.config.clone(), s.overlay_positions)
    };
    ModuleId::ALL
        .into_iter()
        .filter(|&m| config.module_enabled(m))
        .filter_map(|m| match create_window(app, m, positions.get(m), moves) {
            Ok(win) => Some((m, win)),
            Err(e) => {
                eprintln!("exiles-friend: cannot create the {} window: {e}", m.key());
                None
            }
        })
        .collect()
}

struct ModuleWindow {
    win: WebviewWindow,
    /// Asked once: every `hwnd()` call is a round trip to the main thread.
    hwnd: Option<isize>,
    /// Whether mouse input currently passes through the window.
    click_through: bool,
}

impl ModuleWindow {
    fn new(win: WebviewWindow) -> Self {
        let hwnd = win.hwnd().ok().map(|h| h.0 as isize);
        ModuleWindow { win, hwnd, click_through: true }
    }
}

/// The 50 ms loop: creates and destroys Module windows as Modules are
/// switched on and off, visibility, the move hotkey (click-through off for
/// every window while held), and the Act Timer's action hotkeys with hold
/// feedback.
pub fn spawn_loop(
    app: AppHandle,
    shared: SharedState,
    actions: ActionSender,
    moves: Moves,
    initial: Vec<(ModuleId, WebviewWindow)>,
) {
    // Dev aid: EF_ALWAYS_SHOW=1 keeps the Overlay visible without the game.
    let always_show = std::env::var("EF_ALWAYS_SHOW").is_ok();
    std::thread::Builder::new()
        .name("overlay-loop".into())
        .spawn(move || {
            let mut windows: HashMap<ModuleId, ModuleWindow> = initial
                .into_iter()
                .map(|(m, win)| (m, ModuleWindow::new(win)))
                .collect();
            let mut retry_at: HashMap<ModuleId, Instant> = HashMap::new();
            let mut flags: Option<live::OverlayFlags> = None;
            let mut pause = HotkeyTracker::new(HotkeyKind::Press);
            let mut reset = HotkeyTracker::new(HotkeyKind::Hold);
            let mut finish = HotkeyTracker::new(HotkeyKind::Hold);
            loop {
                let (config, hotkeys, positions) = {
                    let s = live::lock(&shared);
                    (s.config.clone(), s.hotkeys(), s.overlay_positions)
                };

                // Module switches: a Module that is off has no window. Never
                // called with the shared state locked: creating a window
                // waits for the main thread.
                for module in ModuleId::ALL {
                    let enabled = config.module_enabled(module);
                    if !enabled {
                        retry_at.remove(&module);
                        if let Some(w) = windows.remove(&module) {
                            if let Err(e) = w.win.destroy() {
                                eprintln!("exiles-friend: cannot close the {} window: {e}", module.key());
                            }
                        }
                    } else if !windows.contains_key(&module)
                        && retry_at.get(&module).is_none_or(|t| Instant::now() >= *t)
                    {
                        match create_window(&app, module, positions.get(module), &moves) {
                            Ok(win) => {
                                retry_at.remove(&module);
                                windows.insert(module, ModuleWindow::new(win));
                            }
                            Err(e) => {
                                eprintln!("exiles-friend: cannot create the {} window: {e}", module.key());
                                retry_at.insert(module, Instant::now() + CREATE_RETRY);
                            }
                        }
                    }
                }

                let fg = platform::foreground();
                let edit = platform::hotkey_held(config.move_hotkey);
                let was_edit = flags.is_some_and(|f| f.edit);
                let visible = always_show || fg != Foreground::Other || (edit && was_edit);

                // Action hotkeys: only while the Act Timer is on and the game
                // (not the Overlay or Settings) is the foreground window.
                let active = config.act_timer.enabled && fg == Foreground::Game;
                let matching = |k: Option<ActionHotkey>| active && k.is_some_and(platform::action_hotkey_down);
                let now = platform::tick_ms();
                if pause.update(matching(hotkeys.pause), now).fired {
                    actions.send(TimerCommand::TogglePause);
                }
                let r = reset.update(matching(hotkeys.reset), now);
                if r.fired {
                    actions.send(TimerCommand::ResetOrStart);
                }
                let f = finish.update(matching(hotkeys.finish), now);
                if f.fired {
                    actions.send(TimerCommand::Finish { run_id: None });
                }
                let hold = if r.holding {
                    Some(HoldKind::Reset)
                } else if f.holding {
                    Some(HoldKind::Finish)
                } else {
                    None
                };

                // Publish changes: first to the shared state (what a newly
                // loaded page asks for), then as events.
                let next = live::OverlayFlags { visible, edit, hold };
                if flags != Some(next) {
                    live::lock(&shared).overlay_flags = next;
                    let old = flags;
                    flags = Some(next);
                    // Visibility is CSS opacity, not show()/hide(): showing a
                    // window can steal focus from the game.
                    if old.is_none_or(|o| o.visible != visible) {
                        emit_all(&app, &windows, "overlay-visible", visible);
                    }
                    if old.is_none_or(|o| o.edit != edit) {
                        emit_all(&app, &windows, "edit-mode", edit);
                    }
                    if old.is_none_or(|o| o.hold != hold) {
                        let _ = app.emit_to(label(ModuleId::ActTimer), "hotkey-hold", hold);
                    }
                }

                for w in windows.values_mut() {
                    if w.click_through == edit {
                        let _ = w.win.set_ignore_cursor_events(!edit);
                        w.click_through = !edit;
                    }
                    if let Some(hwnd) = w.hwnd {
                        platform::ensure_non_activating(hwnd as _);
                    }
                }
                std::thread::sleep(LOOP_INTERVAL);
            }
        })
        .expect("spawn overlay loop thread");
}

fn emit_all(app: &AppHandle, windows: &HashMap<ModuleId, ModuleWindow>, event: &str, payload: bool) {
    for module in windows.keys() {
        let _ = app.emit_to(label(*module), event, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_round_trip() {
        for m in ModuleId::ALL {
            assert_eq!(module_of(label(m)), Some(m));
        }
        assert_eq!(module_of("settings"), None);
        assert_eq!(module_of(TEMPLATE_LABEL), None);
    }

    #[test]
    fn moves_are_saved_once_settled_and_only_when_new() {
        let at = |x, y| OverlayPosition { x, y };
        let t0 = Instant::now();
        let mut t = MoveTracker::default();
        t.placed(ModuleId::XpPenalty, at(10, 10));
        t.placed(ModuleId::ActTimer, at(10, 46));
        // The creation's own move event changes nothing.
        t.moved(ModuleId::XpPenalty, at(10, 10), t0);
        assert_eq!(t.settled(t0 + MOVE_SETTLE), vec![]);
        // A drag of the Act Timer window: saved once it settled.
        t.moved(ModuleId::ActTimer, at(300, 300), t0);
        t.moved(ModuleId::ActTimer, at(310, 305), t0 + Duration::from_millis(100));
        assert_eq!(t.settled(t0 + Duration::from_millis(500)), vec![]);
        assert_eq!(t.settled(t0 + Duration::from_millis(700)), vec![(ModuleId::ActTimer, at(310, 305))]);
        assert_eq!(t.settled(t0 + Duration::from_secs(5)), vec![]);
        // Both moved: each reported for itself.
        t.moved(ModuleId::XpPenalty, at(0, 0), t0);
        t.moved(ModuleId::ActTimer, at(1, 1), t0);
        assert_eq!(
            t.settled(t0 + Duration::from_secs(1)),
            vec![(ModuleId::XpPenalty, at(0, 0)), (ModuleId::ActTimer, at(1, 1))]
        );
    }
}
