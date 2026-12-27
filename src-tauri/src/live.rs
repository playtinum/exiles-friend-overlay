//! Live Client Log pipeline (spec 0001 "Reading strategy", spec 0002
//! "Replay, persistence of the timer and determinism"): a background thread
//! that locates the Client Log, rebuilds the timer once if needed, catches
//! up, then tails the log every 250 ms, applies events and user actions to
//! the shared state, pushes view-model changes to the UI and persists
//! `state.json`.
//!
//! User actions (tray, hotkeys, Settings) arrive through an [`ActionSender`].
//! The reader first reads all lines present in the Client Log, then applies
//! the action stamped with the time point of the user's action and records
//! it with the log offset reached, so a replay reproduces it.
//!
//! [`save`] is the only place that writes `state.json`; the reader thread,
//! the Settings window, the Module window positions and the exit handler all go
//! through it.

use crate::core::config::{Config, ModuleId};
use crate::core::hotkey::ActTimerHotkeys;
use crate::core::locator;
use crate::core::parser::parse_timestamp;
use crate::core::replay::{rebuild_timer, LineFeeder};
use crate::core::state::{reduce_batch, State};
use crate::core::tailer::Tailer;
use crate::core::timer::{self, apply_user_event, TimePoint, TimerCommand, TimerDisplay, TimerState, UserEvent};
use crate::core::layout::LayoutConfig;
use crate::core::view_model::{
    build_overlay_view_model, build_settings_model, GroupContent, GroupWindowModel, HoldKind, HotkeyTexts,
    LayoutSettings, ModuleRow, OverlayViewModel, OverlayWindowModel, SettingsInputs, SettingsModel,
    CLIENT_LOG_NOT_FOUND_MESSAGE,
};
use crate::persist::{self, LogPosition, OverlayPositions, SavedState};
use crate::platform;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// How often the locator re-runs while the Client Log is missing.
const LOCATE_INTERVAL: Duration = Duration::from_secs(5);
/// Minimum time between two `state.json` writes by the reader thread.
const SAVE_INTERVAL: Duration = Duration::from_secs(1);
/// How long a Settings command waits for the reader to apply its action.
const ACTION_TIMEOUT: Duration = Duration::from_secs(5);

/// State shared between the reader thread, Tauri commands, the tray and the
/// window glue.
#[derive(Debug)]
pub struct Shared {
    pub state: State,
    /// `false` once the locator has found no Client Log.
    pub log_found: bool,
    /// Something persisted changed since the last `state.json` write.
    pub dirty: bool,
    /// Client Log read position: the one from `state.json` until the reader
    /// has polled, then the reader's current one. Always consistent with
    /// `state` (both are updated under the same lock).
    pub log: Option<LogPosition>,
    /// Where the user last dragged each Module window and the Group window.
    pub overlay_positions: OverlayPositions,
    /// Where the user last dragged the Crafting window (spec 0005).
    pub crafting_position: Option<crate::persist::OverlayPosition>,
    /// The Group window's content size in logical pixels as its page last
    /// measured it (spec 0003); the overlay loop fits the window to it.
    pub group_content: Option<(f64, f64)>,
    /// What the Module windows currently show besides their rows (written by
    /// the overlay loop, read by `get_overlay_window`).
    pub overlay_flags: OverlayFlags,
    /// The effective `config.json` (defaults when missing or malformed).
    pub config: Config,
    /// Shown in Settings when `config.json` is malformed.
    pub config_error: Option<String>,
    /// Process check (every 2 s): a `PathOfExile*.exe` process exists.
    pub game_process_present: bool,
    /// The stored timer must be rebuilt from the Client Log first.
    timer_needs_rebuild: bool,
    /// `%APPDATA%\ExilesFriend`; no persistence if `None`.
    data_dir: Option<PathBuf>,
}

impl Shared {
    pub fn new(saved: SavedState, data_dir: Option<PathBuf>) -> Self {
        let (config, config_error) = data_dir
            .as_deref()
            .map(persist::load_config_checked)
            .unwrap_or_default();
        let mut state = saved.state;
        timer::normalize(&mut state);
        Shared {
            state,
            log_found: true, // until the locator says otherwise
            dirty: false,
            log: saved.log,
            overlay_positions: saved.overlay_positions,
            crafting_position: saved.crafting_position,
            group_content: None,
            overlay_flags: OverlayFlags::default(),
            config,
            config_error,
            game_process_present: true, // until the first process check
            timer_needs_rebuild: saved.timer_needs_rebuild,
            data_dir,
        }
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.data_dir.as_deref()
    }

    pub fn hotkeys(&self) -> ActTimerHotkeys {
        self.config.act_timer.hotkeys
    }

    fn timer_display(&self, now: Option<&TimePoint>) -> TimerDisplay {
        timer::display(&self.state, now, self.game_process_present)
    }

    /// The Overlay view model now.
    pub fn view_model(&self) -> OverlayViewModel {
        self.view_model_at(Some(&platform::now()))
    }

    /// `now = None`: without the running time (for change detection).
    fn view_model_at(&self, now: Option<&TimePoint>) -> OverlayViewModel {
        build_overlay_view_model(
            &self.state,
            &self.timer_display(now),
            self.config.xp_penalty.enabled,
            self.config.act_timer.enabled,
            (!self.log_found).then_some(CLIENT_LOG_NOT_FOUND_MESSAGE),
        )
    }

    /// The Settings window model now.
    pub fn settings_model(&self) -> SettingsModel {
        self.settings_model_at(Some(&platform::now()))
    }

    fn settings_model_at(&self, now: Option<&TimePoint>) -> SettingsModel {
        use crate::core::config::HotkeyAction;
        build_settings_model(
            &self.state,
            &self.timer_display(now),
            now,
            SettingsInputs {
                client_log_found: self.log_found,
                config_error: self.config_error.as_deref(),
                xp_enabled: self.config.xp_penalty.enabled,
                timer_enabled: self.config.act_timer.enabled,
                hotkeys: HotkeyTexts {
                    pause: self.config.hotkey_text(HotkeyAction::Pause),
                    reset: self.config.hotkey_text(HotkeyAction::Reset),
                    finish: self.config.hotkey_text(HotkeyAction::Finish),
                },
                layout: LayoutSettings::new(&self.config.layout, |m| self.config.module_enabled(m)),
            },
        )
    }
}

/// The Module windows' state besides their rows, the same for every window
/// (`hold` only matters to the Act Timer).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayFlags {
    /// Shown (CSS opacity), as the `overlay-visible` event.
    pub visible: bool,
    /// The move hotkey is held, as the `edit-mode` event.
    pub edit: bool,
    /// As the `hotkey-hold` event.
    pub hold: Option<HoldKind>,
}

impl Shared {
    /// What a Module window loads once its event listeners are registered.
    pub fn overlay_window_model(&self, module: ModuleId) -> OverlayWindowModel {
        OverlayWindowModel {
            module,
            row: self.view_model().row(module),
            visible: self.overlay_flags.visible,
            edit: self.overlay_flags.edit,
            hold: match module {
                ModuleId::ActTimer => self.overlay_flags.hold,
                ModuleId::XpPenalty => None,
            },
        }
    }

    /// What the Group window loads once its event listeners are registered.
    pub fn group_window_model(&self) -> GroupWindowModel {
        GroupWindowModel {
            group: self.view_model().group(&self.config.layout),
            visible: self.overlay_flags.visible,
            edit: self.overlay_flags.edit,
            hold: self.overlay_flags.hold,
        }
    }
}

pub type SharedState = Arc<Mutex<Shared>>;

pub fn lock(shared: &SharedState) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

/// Applies `f` to the state (e.g. a level override) and marks it dirty if it
/// changed. Returns whether it changed.
pub fn update_state(shared: &SharedState, f: impl FnOnce(State) -> State) -> bool {
    let mut s = lock(shared);
    let before = s.state.clone();
    s.state = f(std::mem::take(&mut s.state));
    let changed = s.state != before;
    s.dirty |= changed;
    changed
}

/// Writes `state.json` now. The lock is held while writing, so concurrent
/// callers are serialized and every write is a consistent snapshot. Never
/// call this while holding the lock. Returns `false` if nothing was written.
pub fn save(shared: &SharedState) -> bool {
    let mut s = lock(shared);
    let Some(dir) = s.data_dir.clone() else {
        return false;
    };
    let saved = SavedState {
        state: s.state.clone(),
        log: s.log.clone(),
        overlay_positions: s.overlay_positions,
        legacy_overlay_position: None,
        crafting_position: s.crafting_position,
        timer_needs_rebuild: false,
    };
    match persist::save_state(&dir, &saved) {
        Ok(()) => {
            s.dirty = false;
            true
        }
        Err(e) => {
            logln!("cannot write state.json: {e}");
            false
        }
    }
}

/// Re-reads `config.json` into the shared state. Returns whether the
/// effective config (or its error) changed.
pub fn reload_config(shared: &SharedState) -> bool {
    let Some(dir) = lock(shared).data_dir.clone() else {
        return false;
    };
    let (config, error) = persist::load_config_checked(&dir);
    let mut s = lock(shared);
    if s.config == config && s.config_error == error {
        return false;
    }
    if s.config.move_hotkey != config.move_hotkey {
        logln!("move hotkey is now {:?}", config.move_hotkey);
    }
    s.config = config;
    s.config_error = error;
    true
}

// ---------------------------------------------------------------------------
// User actions
// ---------------------------------------------------------------------------

/// A user action on its way to the reader thread.
pub struct ActionRequest {
    pub command: TimerCommand,
    /// When the user acted.
    pub at: TimePoint,
    pub reply: Option<Sender<Result<(), String>>>,
}

/// Sends user actions to the reader thread (tray, hotkeys, Settings).
#[derive(Clone)]
pub struct ActionSender(Arc<Mutex<Sender<ActionRequest>>>);

impl ActionSender {
    /// Fire and forget (tray, hotkeys): never blocks.
    pub fn send(&self, command: TimerCommand) {
        let request = ActionRequest {
            command,
            at: platform::now(),
            reply: None,
        };
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).send(request);
    }

    /// Waits until the reader applied the action (Settings commands; call
    /// from a worker thread, not the main thread).
    pub fn request(&self, command: TimerCommand) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        let request = ActionRequest {
            command,
            at: platform::now(),
            reply: Some(tx),
        };
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(request)
            .map_err(|_| "The Client Log reader is not running.".to_string())?;
        rx.recv_timeout(ACTION_TIMEOUT)
            .unwrap_or_else(|_| Err("The Client Log reader did not respond.".into()))
    }
}

pub fn action_channel() -> (ActionSender, Receiver<ActionRequest>) {
    let (tx, rx) = mpsc::channel();
    (ActionSender(Arc::new(Mutex::new(tx))), rx)
}

// ---------------------------------------------------------------------------
// Reader thread
// ---------------------------------------------------------------------------

/// Where the reader pushes changes.
pub trait Publisher: Send + 'static {
    /// One Module window's row changed (`None`: the Module is off).
    fn overlay(&self, module: ModuleId, row: Option<ModuleRow>);
    /// The Group window's content changed (only while grouped).
    fn group(&self, content: &GroupContent);
    /// Whether the Settings window is open (its model is only built then).
    fn settings_open(&self) -> bool;
    fn settings(&self, model: &SettingsModel);
}

/// Starts the reader thread.
pub fn spawn(shared: SharedState, actions: Receiver<ActionRequest>, publisher: impl Publisher) {
    std::thread::Builder::new()
        .name("client-log".into())
        .spawn(move || Reader::new(shared, actions, publisher).run())
        .expect("spawn Client Log reader thread");
}

struct Reader<P> {
    shared: SharedState,
    data_dir: Option<PathBuf>,
    publisher: P,
    actions: Receiver<ActionRequest>,
    tailer: Option<Tailer>,
    feeder: LineFeeder,
    /// First-line time of the file being tailed (`log.openedAt`).
    opened_at: Option<String>,
    caught_up: bool,
    last_locate: Option<Instant>,
    last_save: Option<Instant>,
    /// Change keys (view models without the running time) last published.
    last_overlay: Option<OverlayViewModel>,
    /// The layout the last Overlay push was made for.
    last_layout: Option<LayoutConfig>,
    last_settings: Option<SettingsModel>,
}

impl<P: Publisher> Reader<P> {
    fn new(shared: SharedState, actions: Receiver<ActionRequest>, publisher: P) -> Self {
        let data_dir = lock(&shared).data_dir.clone();
        Reader {
            shared,
            data_dir,
            publisher,
            actions,
            tailer: None,
            feeder: LineFeeder::default(),
            opened_at: None,
            caught_up: false,
            last_locate: None,
            last_save: None,
            last_overlay: None,
            last_layout: None,
            last_settings: None,
        }
    }

    fn run(mut self) {
        loop {
            self.step();
            match self.actions.recv_timeout(POLL_INTERVAL) {
                Ok(request) => self.apply_action(request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(POLL_INTERVAL),
            }
        }
    }

    fn step(&mut self) {
        let locate_due = !self
            .last_locate
            .is_some_and(|t| t.elapsed() < LOCATE_INTERVAL);
        if self.tailer.is_none() && locate_due {
            self.locate();
        }
        if self.tailer.is_some() {
            self.poll();
        }
        self.save_if_due();
        self.publish_if_changed();
    }

    fn locate(&mut self) {
        self.last_locate = Some(Instant::now());
        match locate_client_log(self.data_dir.as_deref()) {
            Some(path) => self.start_tailing(&path),
            None => lock(&self.shared).log_found = false,
        }
    }

    fn start_tailing(&mut self, path: &Path) {
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let opened_at = first_line_time(path);
        let stored = lock(&self.shared).log.clone();
        let offset = LogPosition::resume_offset(stored.as_ref(), path, len, opened_at.as_deref());
        logln!(
            "Client Log at {} ({len} bytes), reading from offset {offset}",
            path.display()
        );
        self.rebuild_timer_if_needed(path, offset);
        self.opened_at = opened_at;
        self.tailer = Some(Tailer::new(path, offset));
        self.feeder = LineFeeder::default();
        self.caught_up = false;
        lock(&self.shared).log_found = true;
    }

    /// Spec 0002 "Rebuild": replays the Client Log up to `offset` (where the
    /// rest of the state continues) to rebuild a missing or outdated timer.
    /// With `offset == 0` the normal catch-up builds everything at once.
    fn rebuild_timer_if_needed(&mut self, path: &Path, offset: u64) {
        let stored = {
            let mut s = lock(&self.shared);
            if !std::mem::take(&mut s.timer_needs_rebuild) {
                return;
            }
            // Keep stored Runs (long-lived records); start everything else fresh.
            let runs = std::mem::take(&mut s.state.timer.runs);
            s.state.timer = TimerState {
                runs,
                ..TimerState::default()
            };
            s.dirty = true;
            if offset == 0 {
                return;
            }
            s.state.clone()
        };
        let started = Instant::now();
        match rebuild_timer(&stored, path, offset) {
            Ok((rebuilt, stats)) => {
                let mut s = lock(&self.shared);
                s.state.timer = rebuilt.timer;
                timer::normalize(&mut s.state);
                s.dirty = true;
                logln!(
                    "timer rebuilt from {} lines up to offset {offset} in {} ms: {} Runs",
                    stats.lines,
                    started.elapsed().as_millis(),
                    stats.runs
                );
            }
            Err(e) => logln!("cannot rebuild the timer: {e}"),
        }
    }

    fn poll(&mut self) {
        let Some(tailer) = self.tailer.as_mut() else {
            return;
        };
        let started = Instant::now();
        let mut events = Vec::new();
        let feeder = &mut self.feeder;
        match tailer.poll(|line| feeder.line(line, &mut events)) {
            Ok(outcome) => {
                feeder.end_of_poll(&mut events);
                if outcome.restarted {
                    logln!("Client Log shrank, re-reading from offset 0");
                    self.opened_at = first_line_time(tailer.path());
                }
                let position = LogPosition {
                    path: tailer.path().to_path_buf(),
                    offset: tailer.line_offset(),
                    size: outcome.file_len,
                    opened_at: self.opened_at.clone(),
                };
                {
                    let mut shared = lock(&self.shared);
                    if outcome.restarted {
                        timer::on_log_restart(&mut shared.state);
                    }
                    if !events.is_empty() {
                        let before = shared.state.clone();
                        let state = std::mem::take(&mut shared.state);
                        shared.state = reduce_batch(state, events);
                        if changed_beyond_last_line(&before, &shared.state) {
                            shared.dirty = true;
                        }
                    }
                    shared.log = Some(position);
                }
                if !self.caught_up {
                    self.caught_up = true;
                    logln!(
                        "catch-up done: {} bytes in {} ms",
                        outcome.bytes_read,
                        started.elapsed().as_millis()
                    );
                    self.save();
                }
            }
            Err(_) => self.relocate_if_due(),
        }
    }

    /// Spec 0002 "Manual actions": read what is in the Client Log, then
    /// apply the action at the offset reached, save and publish right away.
    fn apply_action(&mut self, request: ActionRequest) {
        if self.tailer.is_some() {
            self.poll();
        }
        let offset = self
            .tailer
            .as_ref()
            .map(Tailer::line_offset)
            .or_else(|| lock(&self.shared).log.as_ref().map(|l| l.offset))
            .unwrap_or(0);
        let result = {
            let mut s = lock(&self.shared);
            match timer::resolve(&s.state, &request.command) {
                Ok(actions) => {
                    for action in actions {
                        let state = std::mem::take(&mut s.state);
                        s.state = apply_user_event(
                            state,
                            UserEvent {
                                action,
                                at: request.at,
                                log_offset: offset,
                            },
                        );
                    }
                    s.dirty = true;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        };
        if result.is_ok() {
            self.save();
        }
        self.publish_if_changed();
        if let Some(reply) = request.reply {
            let _ = reply.send(result);
        }
    }

    /// The Client Log is missing or unreadable: wait silently, and re-run the
    /// locator now and then in case it moved (e.g. a changed config).
    fn relocate_if_due(&mut self) {
        if self.last_locate.is_some_and(|t| t.elapsed() < LOCATE_INTERVAL) {
            return;
        }
        self.last_locate = Some(Instant::now());
        let current = self.tailer.as_ref().map(|t| t.path().to_path_buf());
        if let Some(path) = locate_client_log(self.data_dir.as_deref()) {
            if Some(&path) != current.as_ref() {
                self.start_tailing(&path);
            }
        }
    }

    /// Pushes the view models when anything but the running time changed.
    fn publish_if_changed(&mut self) {
        let settings_open = self.publisher.settings_open();
        let (overlay, settings) = {
            let s = lock(&self.shared);
            let key = s.view_model_at(None);
            let layout = &s.config.layout;
            let changed = self.last_overlay.as_ref() != Some(&key) || self.last_layout.as_ref() != Some(layout);
            let overlay = changed.then(|| (s.view_model(), key, layout.clone()));
            let settings = if settings_open {
                let key = s.settings_model_at(None);
                (self.last_settings.as_ref() != Some(&key)).then(|| (s.settings_model(), key))
            } else {
                self.last_settings = None;
                None
            };
            (overlay, settings)
        };
        if let Some((vm, key, layout)) = overlay {
            if layout.grouped {
                // One window shows every row: it hears about any change.
                self.publisher.group(&vm.group(&layout));
            } else {
                // Only the windows whose part changed hear about it.
                let was_grouped = self.last_layout.as_ref().is_some_and(|l| l.grouped);
                for module in ModuleId::ALL {
                    let unchanged = !was_grouped
                        && self.last_overlay.as_ref().is_some_and(|last| last.row(module) == key.row(module));
                    if !unchanged {
                        self.publisher.overlay(module, vm.row(module));
                    }
                }
            }
            self.last_overlay = Some(key);
            self.last_layout = Some(layout);
        }
        if let Some((model, key)) = settings {
            self.publisher.settings(&model);
            self.last_settings = Some(key);
        }
    }

    fn save_if_due(&mut self) {
        if !self.caught_up || self.last_save.is_some_and(|t| t.elapsed() < SAVE_INTERVAL) {
            return;
        }
        if lock(&self.shared).dirty {
            self.save();
        }
    }

    fn save(&mut self) {
        self.last_save = Some(Instant::now());
        save(&self.shared);
    }
}

/// `lastLineAt` changes alone do not mark the state dirty (spec 0002).
fn changed_beyond_last_line(before: &State, after: &State) -> bool {
    if before.timer.last_line_at == after.timer.last_line_at {
        return before != after;
    }
    let mut before = before.clone();
    before.timer.last_line_at = after.timer.last_line_at;
    before != *after
}

/// The wall time of the file's first line (`log.openedAt`).
fn first_line_time(path: &Path) -> Option<String> {
    Tailer::first_line(path).and_then(|line| parse_timestamp(&line))
}

/// Config override first, then Steam auto-detection. The config is re-read on
/// every call, so editing it takes effect without a restart.
fn locate_client_log(data_dir: Option<&Path>) -> Option<PathBuf> {
    let config = data_dir.map(persist::load_config).unwrap_or_default();
    locator::locate(
        config.client_log_path.as_deref(),
        platform::steam_path().as_deref(),
        |p| std::fs::read_to_string(p).ok(),
        |p| p.is_file(),
    )
}
