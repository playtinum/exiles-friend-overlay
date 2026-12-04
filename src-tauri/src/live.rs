//! Live Client Log pipeline (spec 0001, "Reading strategy"): a background
//! thread that locates the Client Log, catches up once, then tails it every
//! 250 ms, applies events to the shared state, pushes view-model changes to
//! the UI and persists `state.json`.
//!
//! [`save`] is the only place that writes `state.json`; the reader thread,
//! the tray, the Set level window, the Overlay position and the exit handler
//! all go through it.

use crate::core::locator;
use crate::core::parser::{parse_line, parse_timestamp, LogEvent};
use crate::core::state::{reduce_batch, State};
use crate::core::tailer::Tailer;
use crate::core::view_model::{build_view_model, ViewModel, CLIENT_LOG_NOT_FOUND_MESSAGE};
use crate::persist::{self, LogPosition, OverlayPosition, SavedState};
use crate::platform;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// How often the locator re-runs while the Client Log is missing.
const LOCATE_INTERVAL: Duration = Duration::from_secs(5);
/// Minimum time between two `state.json` writes by the reader thread.
const SAVE_INTERVAL: Duration = Duration::from_secs(1);

/// State shared between the reader thread, Tauri commands, the tray and the
/// window glue.
#[derive(Debug, Default)]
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
    /// Where the user last dragged the Overlay, if anywhere.
    pub overlay_position: Option<OverlayPosition>,
    /// `%APPDATA%\ExilesFriend`; no persistence if `None`.
    data_dir: Option<PathBuf>,
}

impl Shared {
    pub fn new(saved: SavedState, data_dir: Option<PathBuf>) -> Self {
        Shared {
            state: saved.state,
            log_found: true, // until the locator says otherwise
            dirty: false,
            log: saved.log,
            overlay_position: saved.overlay_position,
            data_dir,
        }
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.data_dir.as_deref()
    }

    pub fn view_model(&self) -> ViewModel {
        if self.log_found {
            build_view_model(&self.state)
        } else {
            ViewModel::message(CLIENT_LOG_NOT_FOUND_MESSAGE)
        }
    }
}

pub type SharedState = Arc<Mutex<Shared>>;

pub fn lock(shared: &SharedState) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

/// Applies `f` to the state (e.g. a tray action) and marks it dirty if it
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
        overlay_position: s.overlay_position,
    };
    match persist::save_state(&dir, &saved) {
        Ok(()) => {
            s.dirty = false;
            true
        }
        Err(e) => {
            eprintln!("exiles-friend: cannot write state.json: {e}");
            false
        }
    }
}

/// Starts the reader thread; `publish` is called with each changed view model.
pub fn spawn(shared: SharedState, publish: impl Fn(&ViewModel) + Send + 'static) {
    std::thread::Builder::new()
        .name("client-log".into())
        .spawn(move || Reader::new(shared, publish).run())
        .expect("spawn Client Log reader thread");
}

struct Reader<P> {
    shared: SharedState,
    data_dir: Option<PathBuf>,
    publish: P,
    tailer: Option<Tailer>,
    caught_up: bool,
    last_locate: Option<Instant>,
    last_save: Option<Instant>,
    last_published: Option<ViewModel>,
}

impl<P: Fn(&ViewModel)> Reader<P> {
    fn new(shared: SharedState, publish: P) -> Self {
        let (last_published, data_dir) = {
            let s = lock(&shared);
            (Some(s.view_model()), s.data_dir.clone())
        };
        Reader {
            shared,
            data_dir,
            publish,
            tailer: None,
            caught_up: false,
            last_locate: None,
            last_save: None,
            last_published,
        }
    }

    fn run(mut self) {
        loop {
            self.step();
            std::thread::sleep(POLL_INTERVAL);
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
    }

    fn locate(&mut self) {
        self.last_locate = Some(Instant::now());
        let found = locate_client_log(self.data_dir.as_deref());
        match &found {
            Some(path) => self.start_tailing(path),
            None => {
                lock(&self.shared).log_found = false;
                self.publish_if_changed();
            }
        }
    }

    fn start_tailing(&mut self, path: &Path) {
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let stored = lock(&self.shared).log.clone();
        let offset = LogPosition::resume_offset(stored.as_ref(), path, len);
        eprintln!(
            "exiles-friend: Client Log at {} ({len} bytes), reading from offset {offset}",
            path.display()
        );
        self.tailer = Some(Tailer::new(path, offset));
        self.caught_up = false;
        lock(&self.shared).log_found = true;
    }

    fn poll(&mut self) {
        let Some(tailer) = self.tailer.as_mut() else {
            return;
        };
        let started = Instant::now();
        let mut events: Vec<(LogEvent, Option<String>)> = Vec::new();
        match tailer.poll(|line| {
            if let Some(event) = parse_line(line) {
                events.push((event, parse_timestamp(line)));
            }
        }) {
            Ok(outcome) => {
                let position = LogPosition {
                    path: tailer.path().to_path_buf(),
                    offset: tailer.line_offset(),
                    size: outcome.file_len,
                };
                if outcome.restarted {
                    eprintln!("exiles-friend: Client Log shrank, re-reading from offset 0");
                }
                {
                    let mut shared = lock(&self.shared);
                    if !events.is_empty() {
                        let before = shared.state.clone();
                        let state = std::mem::take(&mut shared.state);
                        shared.state = reduce_batch(state, events);
                        if shared.state != before {
                            shared.dirty = true;
                        }
                    }
                    shared.log = Some(position);
                }
                if !self.caught_up {
                    self.caught_up = true;
                    eprintln!(
                        "exiles-friend: catch-up done: {} bytes in {} ms",
                        outcome.bytes_read,
                        started.elapsed().as_millis()
                    );
                    self.save();
                }
                self.publish_if_changed();
            }
            Err(_) => self.relocate_if_due(),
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

    fn publish_if_changed(&mut self) {
        let vm = lock(&self.shared).view_model();
        if self.last_published.as_ref() != Some(&vm) {
            (self.publish)(&vm);
            self.last_published = Some(vm);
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
