//! The Overlay's windows (spec 0002 "Window behaviour", spec 0003): one
//! small window per enabled Module, each with its own saved position, or,
//! with grouping on, one Group window showing every enabled Module's badge.
//!
//! Every Overlay window is transparent, borderless, always on top, not in
//! the taskbar, non-activating (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) and
//! click-through. It shows itself through CSS opacity (`overlay-visible`
//! events), never `show()`, which could take focus from the game. A window
//! that is not wanted (Module off, grouping switched) is destroyed, and
//! created again, at its saved position, when it is wanted again.
//!
//! Contract with the page (`index.html` + `main.js`), per window:
//! - `get_overlay_window` returns an [`OverlayWindow`]: for a Module window
//!   which Module it shows and its row, for the Group window the group
//!   (`direction`, `align`, `rows`), plus the current `visible`, `edit` and
//!   `hold` values. The page calls it once, after registering its event
//!   listeners; events win over it.
//! - Events, sent only to the windows they concern: `view-model` (a Module
//!   window: its row; the Group window: the group, see
//!   [`crate::core::view_model::OverlayViewModel::group`]), `overlay-visible`
//!   and `edit-mode` (all windows, bool), `hotkey-hold` (Act Timer and Group
//!   window, `"reset"`, `"finish"` or `null`).
//! - `report_group_size` (Group window only): the group's content size in
//!   CSS pixels; the window is fitted to it (see [`fit_group`]).

use crate::core::config::{Config, ModuleId};
use crate::core::hotkey::{ActionHotkey, HotkeyKind, HotkeyTracker};
use crate::core::layout::{fit_group, initial_group_size, Align, MODULE_WINDOW_WIDTH};
use crate::core::timer::TimerCommand;
use crate::core::view_model::{HoldKind, OverlayWindow};
use crate::live::{self, ActionSender, SharedState};
use crate::persist::{default_position, GroupPosition, MonitorRect, OverlayPosition, Placement};
use crate::platform::{self, Foreground};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// The `tauri.conf.json` window entry every Overlay window is built from
/// (`create: false`; it is never created under this label).
const TEMPLATE_LABEL: &str = "overlay";
/// The Group window's label (also listed in `capabilities/overlay.json`).
pub const GROUP_LABEL: &str = "group";
/// One badge row with its 6 px margin all round: 560 × (6 + 30 + 6) logical
/// pixels. The windows are stacked one row pitch (36 px) apart by default,
/// so neighbouring windows overlap only in their transparent margins.
const WINDOW_WIDTH: f64 = MODULE_WINDOW_WIDTH;
const WINDOW_HEIGHT: f64 = 42.0;
/// A drag counts as finished once a window has not moved for this long.
pub const MOVE_SETTLE: Duration = Duration::from_millis(600);
/// The visibility, move and action hotkey loop.
const LOOP_INTERVAL: Duration = Duration::from_millis(50);
/// Wait before trying again when a window could not be created.
const CREATE_RETRY: Duration = Duration::from_secs(5);

/// An Overlay window: a Module's own window or the Group window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowKey {
    Module(ModuleId),
    Group,
}

impl WindowKey {
    pub fn label(self) -> &'static str {
        match self {
            WindowKey::Module(module) => label(module),
            WindowKey::Group => GROUP_LABEL,
        }
    }

    pub fn of_label(window_label: &str) -> Option<WindowKey> {
        if window_label == GROUP_LABEL {
            return Some(WindowKey::Group);
        }
        ModuleId::ALL.into_iter().find(|&m| label(m) == window_label).map(WindowKey::Module)
    }

    fn title(self) -> &'static str {
        match self {
            WindowKey::Module(ModuleId::XpPenalty) => "Exiles Friend: XP Penalty",
            WindowKey::Module(ModuleId::ActTimer) => "Exiles Friend: Act Timer",
            WindowKey::Group => "Exiles Friend: Overlay",
        }
    }

    /// For sorting and logs.
    fn rank(self) -> u8 {
        match self {
            WindowKey::Module(m) => m as u8,
            WindowKey::Group => u8::MAX,
        }
    }
}

/// The window label of a Module (also listed in `capabilities/overlay.json`).
pub fn label(module: ModuleId) -> &'static str {
    match module {
        ModuleId::XpPenalty => "xp-penalty",
        ModuleId::ActTimer => "act-timer",
    }
}

/// The Overlay windows the config asks for: one per enabled Module, or,
/// grouped, the Group window if any Module is enabled.
pub fn wanted_windows(config: &Config) -> Vec<WindowKey> {
    let enabled = config.layout.enabled_in_order(|m| config.module_enabled(m));
    if config.layout.grouped {
        if enabled.is_empty() {
            Vec::new()
        } else {
            vec![WindowKey::Group]
        }
    } else {
        ModuleId::ALL
            .into_iter()
            .filter(|&m| config.module_enabled(m))
            .map(WindowKey::Module)
            .collect()
    }
}

/// The current state of one Overlay window, loaded by its page.
#[tauri::command]
pub fn get_overlay_window(window: WebviewWindow, shared: tauri::State<'_, SharedState>) -> Result<OverlayWindow, String> {
    let s = live::lock(&shared);
    match WindowKey::of_label(window.label()).ok_or("Not an Overlay window.")? {
        WindowKey::Module(module) => Ok(OverlayWindow::Module(s.overlay_window_model(module))),
        WindowKey::Group => Ok(OverlayWindow::Group(s.group_window_model())),
    }
}

/// The Group window's page measured its content (CSS pixels, without the
/// margin); the overlay loop fits the window to it.
#[tauri::command]
pub fn report_group_size(
    window: WebviewWindow,
    shared: tauri::State<'_, SharedState>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if window.label() != GROUP_LABEL {
        return Err("Not the Group window.".into());
    }
    if !(width.is_finite() && height.is_finite()) {
        return Err("Invalid size.".into());
    }
    live::lock(&shared).group_content = Some((width, height));
    Ok(())
}

// ---------------------------------------------------------------------------
// Positions
// ---------------------------------------------------------------------------

/// Window moves that are not saved yet. Every `Moved` event updates the
/// pending position; [`MoveTracker::settled`] hands out the ones that
/// stopped moving and differ from the last known position.
#[derive(Debug, Default)]
pub struct MoveTracker {
    pending: HashMap<WindowKey, (OverlayPosition, Instant)>,
    /// Where each window is known to be: where it was created or fitted,
    /// or the last settled move.
    known: HashMap<WindowKey, OverlayPosition>,
}

pub type Moves = Arc<Mutex<MoveTracker>>;

fn lock_moves(moves: &Moves) -> std::sync::MutexGuard<'_, MoveTracker> {
    moves.lock().unwrap_or_else(|e| e.into_inner())
}

impl MoveTracker {
    /// A window was created or fitted at `position` by the app: not a move
    /// to save.
    pub fn placed(&mut self, key: WindowKey, position: OverlayPosition) {
        self.known.insert(key, position);
        self.pending.remove(&key);
    }

    pub fn moved(&mut self, key: WindowKey, position: OverlayPosition, at: Instant) {
        self.pending.insert(key, (position, at));
    }

    /// Moves that have not changed for [`MOVE_SETTLE`] at `now` and lead
    /// somewhere new; they become the known positions.
    pub fn settled(&mut self, now: Instant) -> Vec<(WindowKey, OverlayPosition)> {
        let done: Vec<WindowKey> = self
            .pending
            .iter()
            .filter(|(_, (_, at))| now.saturating_duration_since(*at) >= MOVE_SETTLE)
            .map(|(&k, _)| k)
            .collect();
        let mut out = Vec::new();
        for key in done {
            let (position, _) = self.pending.remove(&key).expect("listed above");
            if self.known.insert(key, position) != Some(position) {
                out.push((key, position));
            }
        }
        out.sort_by_key(|(k, _)| k.rank());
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

/// How to create one window.
struct WindowSpec {
    key: WindowKey,
    /// Saved top-left corner (physical); `None` or off every monitor means
    /// the default position of `default_of`.
    saved: Option<OverlayPosition>,
    default_of: ModuleId,
    /// Logical size; `physical_width` (if known) replaces the width,
    /// converted with the scale of the monitor the window lands on.
    size: (f64, f64),
    physical_width: Option<u32>,
}

/// Creates an Overlay window from the `tauri.conf.json` template at its
/// place, so it never appears elsewhere first. Created non-focusable and
/// shown without activation; made click-through at once.
fn create_window(app: &AppHandle, spec: &WindowSpec, moves: &Moves) -> tauri::Result<WebviewWindow> {
    let key = spec.key;
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == TEMPLATE_LABEL)
        .expect("the overlay window template is defined in tauri.conf.json")
        .clone();
    config.label = key.label().to_string();
    config.title = key.title().to_string();
    config.width = spec.size.0;
    config.height = spec.size.1;
    let (x, y) = default_position(spec.default_of);
    config.x = Some(x);
    config.y = Some(y);
    let mut builder = WebviewWindowBuilder::from_config(app, &config)?;
    if let Some(pos) = spec.saved {
        match pos.place_on(&monitors(app)) {
            // The builder takes logical pixels; the window system converts
            // them back with the scale factor of the monitor containing them.
            Some((p, m)) => {
                builder = builder.position(f64::from(p.x) / m.scale, f64::from(p.y) / m.scale);
                if let Some(w) = spec.physical_width {
                    builder = builder.inner_size(f64::from(w) / m.scale, spec.size.1);
                }
            }
            None => eprintln!(
                "exiles-friend: saved {} position {},{} is off every monitor, using the default",
                key.label(),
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
        lock_moves(moves).placed(key, OverlayPosition { x: p.x, y: p.y });
    }
    let moves = moves.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::Moved(p) = event {
            lock_moves(&moves).moved(key, OverlayPosition { x: p.x, y: p.y }, Instant::now());
        }
    });
    Ok(win)
}

/// A window that was just created.
pub struct Opened {
    pub key: WindowKey,
    pub win: WebviewWindow,
    /// Group window only: its width is a saved one, so a right-aligned group
    /// keeps its right edge from the first fit on.
    pub width_known: bool,
}

/// Creates one wanted window. A Module window goes to its saved position.
/// The Group window goes to its saved position, or, on `hand_over` (grouping
/// was just switched on) or without a saved one, where the first enabled
/// Module in the group order is; that position is then saved.
fn open(app: &AppHandle, shared: &SharedState, key: WindowKey, hand_over: bool, moves: &Moves) -> tauri::Result<Opened> {
    // Never build a window with the shared state locked: building waits
    // for the main thread.
    let (config, positions) = {
        let s = live::lock(shared);
        (s.config.clone(), s.overlay_positions)
    };
    let spec = match key {
        WindowKey::Module(m) => WindowSpec {
            key,
            saved: positions.get(m),
            default_of: m,
            size: (WINDOW_WIDTH, WINDOW_HEIGHT),
            physical_width: None,
        },
        WindowKey::Group => {
            let enabled = config.layout.enabled_in_order(|m| config.module_enabled(m));
            let first = enabled.first().copied().unwrap_or(ModuleId::ALL[0]);
            let stored = positions.group.filter(|_| !hand_over);
            let (saved, physical_width) = match stored {
                Some(g) => (Some(g.corner()), g.width),
                None => match positions.group_hand_over(first) {
                    Placement::Saved(p) => (Some(p), None),
                    Placement::Default(_) => (None, None),
                },
            };
            WindowSpec {
                key,
                saved,
                default_of: first,
                size: initial_group_size(config.layout.direction, enabled.len(), None),
                physical_width,
            }
        }
    };
    let win = create_window(app, &spec, moves)?;
    let width_known = spec.physical_width.is_some();
    if key == WindowKey::Group {
        let corner = win.outer_position().ok().map(|p| OverlayPosition { x: p.x, y: p.y });
        let mut s = live::lock(shared);
        // A size reported by an earlier Group window is not this one's.
        s.group_content = None;
        if !width_known {
            if let Some(c) = corner {
                // Handed over (or first start): remember where the group is.
                s.overlay_positions.group = Some(GroupPosition { x: c.x, y: c.y, width: None });
                s.dirty = true;
            }
        }
    }
    Ok(Opened { key, win, width_known })
}

/// Creates the wanted windows (at startup, from `setup`).
pub fn create_wanted(app: &AppHandle, shared: &SharedState, moves: &Moves) -> Vec<Opened> {
    let config = live::lock(shared).config.clone();
    wanted_windows(&config)
        .into_iter()
        .filter_map(|key| match open(app, shared, key, false, moves) {
            Ok(opened) => Some(opened),
            Err(e) => {
                eprintln!("exiles-friend: cannot create the {} window: {e}", key.label());
                None
            }
        })
        .collect()
}

struct OverlayWin {
    win: WebviewWindow,
    /// Asked once: every `hwnd()` call is a round trip to the main thread.
    hwnd: Option<isize>,
    /// Whether mouse input currently passes through the window.
    click_through: bool,
}

impl OverlayWin {
    fn new(win: WebviewWindow) -> Self {
        let hwnd = win.hwnd().ok().map(|h| h.0 as isize);
        OverlayWin { win, hwnd, click_through: true }
    }
}

/// What the Group window was last fitted to.
#[derive(Debug, Default)]
struct GroupFit {
    /// (content size, scale, alignment) of the last fit.
    applied: Option<((f64, f64), f64, Align)>,
    /// The window's current width is meaningful (saved or fitted), so a
    /// right-aligned group keeps its right edge.
    keep_right: bool,
}

/// The 50 ms loop: creates and destroys Overlay windows as Modules and
/// grouping are switched, fits the Group window to its content,
/// visibility, the move hotkey (click-through off for every window while
/// held), and the Act Timer's action hotkeys with hold feedback.
pub fn spawn_loop(app: AppHandle, shared: SharedState, actions: ActionSender, moves: Moves, initial: Vec<Opened>) {
    // Dev aid: EF_ALWAYS_SHOW=1 keeps the Overlay visible without the game.
    let always_show = std::env::var("EF_ALWAYS_SHOW").is_ok();
    std::thread::Builder::new()
        .name("overlay-loop".into())
        .spawn(move || {
            let mut fit = GroupFit::default();
            let mut windows: HashMap<WindowKey, OverlayWin> = HashMap::new();
            for opened in initial {
                if opened.key == WindowKey::Group {
                    fit.keep_right = opened.width_known;
                }
                windows.insert(opened.key, OverlayWin::new(opened.win));
            }
            let mut retry_at: HashMap<WindowKey, Instant> = HashMap::new();
            let mut last_grouped: Option<bool> = None;
            let mut hand_over = false;
            let mut flags: Option<live::OverlayFlags> = None;
            let mut pause = HotkeyTracker::new(HotkeyKind::Press);
            let mut reset = HotkeyTracker::new(HotkeyKind::Hold);
            let mut finish = HotkeyTracker::new(HotkeyKind::Hold);
            loop {
                let (config, hotkeys, group_content) = {
                    let s = live::lock(&shared);
                    (s.config.clone(), s.hotkeys(), s.group_content)
                };

                // Grouping switched on: the group takes the first Module's
                // place (until the Group window exists).
                let grouped = config.layout.grouped;
                if last_grouped == Some(false) && grouped {
                    hand_over = true;
                }
                hand_over &= grouped;
                last_grouped = Some(grouped);

                // Windows that are no longer wanted are destroyed, missing
                // ones created. Never with the shared state locked: creating
                // a window waits for the main thread.
                let wanted = wanted_windows(&config);
                let unwanted: Vec<WindowKey> = windows.keys().copied().filter(|k| !wanted.contains(k)).collect();
                for key in unwanted {
                    if let Some(w) = windows.remove(&key) {
                        if let Err(e) = w.win.destroy() {
                            eprintln!("exiles-friend: cannot close the {} window: {e}", key.label());
                        }
                    }
                    if key == WindowKey::Group {
                        live::lock(&shared).group_content = None;
                        fit = GroupFit::default();
                    }
                }
                retry_at.retain(|k, _| wanted.contains(k));
                for key in wanted {
                    if windows.contains_key(&key) || retry_at.get(&key).is_some_and(|t| Instant::now() < *t) {
                        continue;
                    }
                    match open(&app, &shared, key, hand_over, &moves) {
                        Ok(opened) => {
                            retry_at.remove(&key);
                            if key == WindowKey::Group {
                                hand_over = false;
                                fit = GroupFit { applied: None, keep_right: opened.width_known };
                            }
                            windows.insert(key, OverlayWin::new(opened.win));
                        }
                        Err(e) => {
                            eprintln!("exiles-friend: cannot create the {} window: {e}", key.label());
                            retry_at.insert(key, Instant::now() + CREATE_RETRY);
                        }
                    }
                }

                // The Group window follows its content's size.
                if let (Some(hwnd), Some(content)) =
                    (windows.get(&WindowKey::Group).and_then(|w| w.hwnd), group_content)
                {
                    fit_group_window(hwnd, content, config.layout.align, &mut fit, &shared, &moves);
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
                        let _ = app.emit_to(GROUP_LABEL, "hotkey-hold", hold);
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

/// Fits the Group window to its content (`content` in logical pixels) when
/// the content, the window's scale (moved to another monitor) or the
/// alignment changed. Moves and resizes in one step without activation;
/// the new rectangle is saved (corner and width) and is not a user move.
fn fit_group_window(hwnd: isize, content: (f64, f64), align: Align, fit: &mut GroupFit, shared: &SharedState, moves: &Moves) {
    let scale = platform::window_scale(hwnd as _);
    let want = (content, scale, align);
    if fit.applied == Some(want) {
        return;
    }
    let Some(rect) = platform::window_rect(hwnd as _) else {
        return;
    };
    let next = fit_group(rect, content, scale, align, fit.keep_right);
    fit.applied = Some(want);
    fit.keep_right = true;
    if next != rect {
        lock_moves(moves).placed(WindowKey::Group, OverlayPosition { x: next.x, y: next.y });
        if !platform::set_window_rect(hwnd as _, next) {
            eprintln!("exiles-friend: cannot resize the Group window");
            return;
        }
    }
    let position = GroupPosition { x: next.x, y: next.y, width: u32::try_from(next.width).ok() };
    let mut s = live::lock(shared);
    if s.overlay_positions.group != Some(position) {
        s.overlay_positions.group = Some(position);
        s.dirty = true;
    }
}

fn emit_all(app: &AppHandle, windows: &HashMap<WindowKey, OverlayWin>, event: &str, payload: bool) {
    for key in windows.keys() {
        let _ = app.emit_to(key.label(), event, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::layout::LayoutConfig;

    #[test]
    fn labels_round_trip() {
        for m in ModuleId::ALL {
            assert_eq!(WindowKey::of_label(label(m)), Some(WindowKey::Module(m)));
            assert_eq!(WindowKey::Module(m).label(), label(m));
        }
        assert_eq!(WindowKey::of_label(GROUP_LABEL), Some(WindowKey::Group));
        assert_eq!(WindowKey::of_label("settings"), None);
        assert_eq!(WindowKey::of_label(TEMPLATE_LABEL), None);
    }

    #[test]
    fn wanted_windows_follow_modules_and_grouping() {
        use ModuleId::{ActTimer, XpPenalty};
        let config = |xp: bool, timer: bool, grouped: bool| {
            let mut c = Config::default();
            c.xp_penalty.enabled = xp;
            c.act_timer.enabled = timer;
            c.layout = LayoutConfig { grouped, ..LayoutConfig::default() };
            c
        };
        // Ungrouped: exactly as in spec 0002.
        assert_eq!(wanted_windows(&config(true, true, false)), vec![WindowKey::Module(XpPenalty), WindowKey::Module(ActTimer)]);
        assert_eq!(wanted_windows(&config(false, true, false)), vec![WindowKey::Module(ActTimer)]);
        assert_eq!(wanted_windows(&config(false, false, false)), vec![]);
        // Grouped: one window while any Module is on, none otherwise.
        assert_eq!(wanted_windows(&config(true, true, true)), vec![WindowKey::Group]);
        assert_eq!(wanted_windows(&config(false, true, true)), vec![WindowKey::Group]);
        assert_eq!(wanted_windows(&config(false, false, true)), vec![]);
    }

    #[test]
    fn moves_are_saved_once_settled_and_only_when_new() {
        let at = |x, y| OverlayPosition { x, y };
        let xp = WindowKey::Module(ModuleId::XpPenalty);
        let timer = WindowKey::Module(ModuleId::ActTimer);
        let t0 = Instant::now();
        let mut t = MoveTracker::default();
        t.placed(xp, at(10, 10));
        t.placed(timer, at(10, 46));
        // The creation's own move event changes nothing.
        t.moved(xp, at(10, 10), t0);
        assert_eq!(t.settled(t0 + MOVE_SETTLE), vec![]);
        // A drag of the Act Timer window: saved once it settled.
        t.moved(timer, at(300, 300), t0);
        t.moved(timer, at(310, 305), t0 + Duration::from_millis(100));
        assert_eq!(t.settled(t0 + Duration::from_millis(500)), vec![]);
        assert_eq!(t.settled(t0 + Duration::from_millis(700)), vec![(timer, at(310, 305))]);
        assert_eq!(t.settled(t0 + Duration::from_secs(5)), vec![]);
        // Both moved: each reported for itself.
        t.moved(xp, at(0, 0), t0);
        t.moved(timer, at(1, 1), t0);
        assert_eq!(t.settled(t0 + Duration::from_secs(1)), vec![(xp, at(0, 0)), (timer, at(1, 1))]);
    }

    #[test]
    fn fitting_the_group_window_is_not_a_move_to_save() {
        let at = |x, y| OverlayPosition { x, y };
        let t0 = Instant::now();
        let mut t = MoveTracker::default();
        t.placed(WindowKey::Group, at(100, 100));
        // A right-aligned fit moves the corner: placed by the app, and the
        // window's own move event for it is not saved.
        t.placed(WindowKey::Group, at(80, 100));
        t.moved(WindowKey::Group, at(80, 100), t0);
        assert_eq!(t.settled(t0 + MOVE_SETTLE), vec![]);
        // A drag of the group is.
        t.moved(WindowKey::Group, at(500, 600), t0);
        assert_eq!(t.settled(t0 + MOVE_SETTLE), vec![(WindowKey::Group, at(500, 600))]);
    }
}
