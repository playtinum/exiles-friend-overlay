//! Act Timer (spec 0002, "Domain rules"; ADR 0003): Act Times derived from
//! Client Log events and their own time points by a pure reducer.
//!
//! The timer state lives in [`State::timer`]. Log events reach it through
//! [`on_log_event`] (called by `state::reduce_at`), user actions through
//! [`apply_user_event`]. Both go through [`accrue`], which implements the
//! spec's accrual algorithm: Game Time is accumulated in whole milliseconds
//! per Act whenever the Current Run, its highest Act or the running flag
//! changes. [`display`] computes what the Overlay shows at a given "now"
//! without changing the state.

use super::parser::LogEvent;
use super::state::State;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;

/// Bump when the meaning of the stored `timer` block changes; a different
/// stored version triggers a rebuild from the Client Log.
pub const SCHEMA_VERSION: u32 = 1;
/// An unbound Run is only bound by a level-2 line while its Run Time is at
/// most this long.
const BIND_MAX_RUN_MS: u64 = 30 * 60 * 1000;

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

/// A local wall-clock time with second resolution, as a naive date-time
/// (seconds since 1970-01-01T00:00:00 in local time; no time zone).
/// Serialized as `YYYY-MM-DDTHH:MM:SS`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Wall(i64);

impl Wall {
    /// `None` for an invalid date or time.
    pub fn new(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Option<Wall> {
        if !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return None;
        }
        let secs = i64::from(hour * 3600 + minute * 60 + second);
        Some(Wall(days_from_civil(year, month, day) * 86_400 + secs))
    }

    /// Seconds since 1970-01-01T00:00:00 (local, naive).
    #[cfg(test)]
    pub fn secs(self) -> i64 {
        self.0
    }

    /// `YYYY-MM-DDTHH:MM:SS`.
    pub fn parse_iso(s: &str) -> Option<Wall> {
        parse_fields(s, b'-', b'T')
    }

    /// The Client Log's `YYYY/MM/DD HH:MM:SS`.
    pub fn parse_log(s: &str) -> Option<Wall> {
        parse_fields(s, b'/', b' ')
    }

    pub fn to_iso(self) -> String {
        let (days, secs) = (self.0.div_euclid(86_400), self.0.rem_euclid(86_400));
        let (y, m, d) = civil_from_days(days);
        format!(
            "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60
        )
    }
}

impl Serialize for Wall {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_iso())
    }
}

impl<'de> Deserialize<'de> for Wall {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Wall::parse_iso(&s).ok_or_else(|| serde::de::Error::custom(format!("invalid time {s:?}")))
    }
}

fn parse_fields(s: &str, date_sep: u8, mid: u8) -> Option<Wall> {
    let b = s.as_bytes();
    if b.len() != 19 {
        return None;
    }
    let shape_ok = b.iter().enumerate().all(|(i, &c)| match i {
        4 | 7 => c == date_sep,
        10 => c == mid,
        13 | 16 => c == b':',
        _ => c.is_ascii_digit(),
    });
    if !shape_ok {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    Wall::new(i64::from(n(0..4)?), n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?)
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (proleptic Gregorian; H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// When something happened: the local wall time and, when known, the OS
/// uptime in milliseconds (`GetTickCount64`, the clock of the Client Log's
/// `<ticks>` column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimePoint {
    pub wall: Wall,
    #[serde(default)]
    pub ticks: Option<u64>,
}

/// Milliseconds from `a` to the later `b`: the tick difference when both have
/// ticks and it is not negative, otherwise the wall-clock difference
/// (never negative).
pub fn elapsed(a: &TimePoint, b: &TimePoint) -> u64 {
    match (a.ticks, b.ticks) {
        (Some(x), Some(y)) if y >= x => y - x,
        _ => (b.wall.0 - a.wall.0).max(0) as u64 * 1000,
    }
}

/// The Act an Area belongs to: `n` for Area IDs matching `^G(\d+)_` with
/// n ≥ 1; `None` for every other Area (hideouts, Abyss, Sanctum, ...).
pub fn act_of(area_id: &str) -> Option<u32> {
    let (digits, _) = area_id.strip_prefix('G')?.split_once('_')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&n| n >= 1)
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Presence {
    /// Game client closed (or never seen).
    #[default]
    Closed,
    /// Login screen or character select.
    Lobby,
    /// In an Area.
    InGame,
}

/// Game Time spent in one Act, in milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ActTime {
    pub act: u32,
    pub ms: u64,
}

/// A frozen Run: when it was finished and its Act Times at that moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Finished {
    pub at: Wall,
    pub acts: Vec<ActTime>,
}

/// One Character's timed playthrough of the campaign. Long-lived record:
/// later schema versions may only add fields (with defaults).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Run {
    /// `<start wall time>#<seed>`, e.g. `2026-12-03T10:00:30#111`.
    pub id: String,
    /// `None` while unbound (`New Character`).
    pub character: Option<String>,
    pub class: Option<String>,
    pub started_at: Wall,
    pub highest_act: u32,
    /// Accumulated Act Times, excluding the open interval, in Act order.
    pub acts: Vec<ActTime>,
    pub finished: Option<Finished>,
}

impl Run {
    fn add(&mut self, act: u32, ms: u64) {
        add_ms(&mut self.acts, act, ms);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.is_some()
    }
}

fn add_ms(acts: &mut Vec<ActTime>, act: u32, ms: u64) {
    match acts.iter_mut().find(|a| a.act == act) {
        Some(a) => a.ms += ms,
        None => {
            let pos = acts.iter().position(|a| a.act > act).unwrap_or(acts.len());
            acts.insert(pos, ActTime { act, ms });
        }
    }
}

/// A possible new Character's campaign start, waiting for the NPC line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub at: TimePoint,
    pub seed: u64,
}

/// A manual action by the user, as stored and replayed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UserAction {
    Pause,
    Resume,
    /// `run_id: Some` = Reset Run; `run_id: None` = Start Run for `character`.
    Reset {
        run_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        character: Option<String>,
    },
    Finish {
        run_id: String,
    },
    UndoFinish {
        run_id: String,
    },
    SelectCharacter {
        name: String,
    },
    AssignRun {
        run_id: String,
        name: String,
    },
    DeleteRun {
        run_id: String,
    },
}

/// A [`UserAction`] with the time point of the user's action and the Client
/// Log offset at which it was applied (so a replay applies it at the same
/// place).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserEvent {
    #[serde(flatten)]
    pub action: UserAction,
    pub at: TimePoint,
    pub log_offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimerState {
    pub schema_version: u32,
    pub presence: Presence,
    pub manual_pause: bool,
    /// Start of the open running interval; set exactly while Game Time runs.
    pub open_since: Option<TimePoint>,
    /// Time point of the last Client Log line applied.
    pub last_line_at: Option<TimePoint>,
    pub seen_seeds: BTreeSet<u64>,
    pub candidate: Option<Candidate>,
    pub unbound_run_id: Option<String>,
    /// The user selected an Active Character since the unbound Run started.
    pub selected_since_unbound: bool,
    /// The Character a Reset or Start Run waits for.
    pub waiting_for: Option<String>,
    /// Set when the tailer restarted at offset 0: lines not newer than
    /// `last_line_at` are ignored until the first newer one.
    pub restart_guard: bool,
    pub runs: Vec<Run>,
    pub user_events: Vec<UserEvent>,
}

impl Default for TimerState {
    fn default() -> Self {
        TimerState {
            schema_version: SCHEMA_VERSION,
            presence: Presence::Closed,
            manual_pause: false,
            open_since: None,
            last_line_at: None,
            seen_seeds: BTreeSet::new(),
            candidate: None,
            unbound_run_id: None,
            selected_since_unbound: false,
            waiting_for: None,
            restart_guard: false,
            runs: Vec::new(),
            user_events: Vec::new(),
        }
    }
}

impl TimerState {
    pub fn run(&self, id: &str) -> Option<&Run> {
        self.runs.iter().find(|r| r.id == id)
    }

    fn run_mut(&mut self, id: &str) -> Option<&mut Run> {
        self.runs.iter_mut().find(|r| r.id == id)
    }

    /// The Character's most recently started Run (ties: the later added).
    pub fn latest_run_of(&self, name: &str) -> Option<&Run> {
        self.runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.character.as_deref() == Some(name))
            .max_by_key(|(i, r)| (r.started_at, *i))
            .map(|(_, r)| r)
    }

    /// Adds a Run, replacing one with the same id (a replay reproducing it).
    fn insert_run(&mut self, run: Run) {
        self.runs.retain(|r| r.id != run.id);
        self.runs.push(run);
    }

    fn remove_run(&mut self, id: &str) -> Option<Run> {
        let pos = self.runs.iter().position(|r| r.id == id)?;
        if self.unbound_run_id.as_deref() == Some(id) {
            self.unbound_run_id = None;
            self.selected_since_unbound = false;
        }
        Some(self.runs.remove(pos))
    }
}

// ---------------------------------------------------------------------------
// Current Run
// ---------------------------------------------------------------------------

/// Which rule of "Current Run" applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Current<'a> {
    Run(&'a Run),
    /// A Reset or Start Run waits for the Active Character.
    Ready,
    None,
}

fn current(state: &State) -> Current<'_> {
    let t = &state.timer;
    if let Some(id) = &t.unbound_run_id {
        if !t.selected_since_unbound {
            if let Some(run) = t.run(id) {
                return Current::Run(run);
            }
        }
    }
    let active = state.active_character.as_deref();
    if let (Some(w), Some(a)) = (t.waiting_for.as_deref(), active) {
        if w == a {
            return Current::Ready;
        }
    }
    match active.and_then(|a| t.latest_run_of(a)) {
        Some(run) => Current::Run(run),
        None => Current::None,
    }
}

/// The Current Run, if any.
pub fn current_run(state: &State) -> Option<&Run> {
    match current(state) {
        Current::Run(r) => Some(r),
        _ => None,
    }
}

/// Game Time runs: in game, not manually paused, and a Current Run exists.
pub fn is_running(state: &State) -> bool {
    state.timer.presence == Presence::InGame
        && !state.timer.manual_pause
        && current_run(state).is_some()
}

/// A Run's Act Times up to `upto`: its accumulated times plus, if it is the
/// running Current Run, the open interval. Ignores any finish snapshot.
fn live_acts(state: &State, run: &Run, upto: Option<&TimePoint>) -> Vec<ActTime> {
    let mut acts = run.acts.clone();
    if let (Some(open), Some(upto)) = (state.timer.open_since.as_ref(), upto) {
        if current_run(state).is_some_and(|c| c.id == run.id) {
            add_ms(&mut acts, run.highest_act, elapsed(open, upto));
        }
    }
    acts
}

fn total(acts: &[ActTime]) -> u64 {
    acts.iter().map(|a| a.ms).sum()
}

// ---------------------------------------------------------------------------
// Reducer
// ---------------------------------------------------------------------------

/// Where the accrual closes the old and opens the new running interval.
struct Points {
    close: TimePoint,
    open: TimePoint,
}

#[derive(PartialEq)]
struct Snapshot {
    run: Option<(String, u32)>,
    running: bool,
}

fn snapshot(state: &State) -> Snapshot {
    Snapshot {
        run: current_run(state).map(|r| (r.id.clone(), r.highest_act)),
        running: is_running(state),
    }
}

/// The spec's accrual algorithm around one input at `t`.
fn accrue(state: &mut State, t: TimePoint, change: impl FnOnce(&mut State, &mut Points)) {
    let before = snapshot(state);
    let mut points = Points { close: t, open: t };
    change(state, &mut points);
    let after = snapshot(state);
    if before == after {
        return;
    }
    if let Some(open) = state.timer.open_since.take() {
        if let Some((id, act)) = &before.run {
            let ms = elapsed(&open, &points.close);
            if let Some(run) = state.timer.run_mut(id) {
                run.add(*act, ms);
            }
        }
    }
    state.timer.open_since = after.running.then_some(points.open);
}

/// Makes `open_since` consistent with the running flag after the state was
/// changed outside the reducer (e.g. a rebuild kept a different Active
/// Character). An interval that should run starts at the last line.
pub fn normalize(state: &mut State) {
    let running = is_running(state);
    if running && state.timer.open_since.is_none() {
        state.timer.open_since = state.timer.last_line_at;
    } else if !running {
        state.timer.open_since = None;
    }
}

/// Whether `t` is not newer than `last` by both clocks (restart guard).
fn not_newer(t: &TimePoint, last: Option<&TimePoint>) -> bool {
    let Some(last) = last else {
        return false;
    };
    t.wall <= last.wall
        && match (t.ticks, last.ticks) {
            (Some(a), Some(b)) => a <= b,
            _ => true,
        }
}

/// Marks a tailer restart at offset 0 (restart guard).
pub fn on_log_restart(state: &mut State) {
    state.timer.restart_guard = true;
}

/// Applies one Client Log event at its time point to the timer. Called by
/// `state::reduce_at` after the XP Penalty part of the state was updated.
/// Returns whether the event bound a Run (which makes its Character Active).
pub fn on_log_event(state: &mut State, event: &LogEvent, t: TimePoint) -> bool {
    if state.timer.restart_guard {
        if not_newer(&t, state.timer.last_line_at.as_ref()) {
            return false;
        }
        state.timer.restart_guard = false;
    }
    let mut bound = false;
    if !matches!(event, LogEvent::AreaNamed { .. } | LogEvent::LineSeen) {
        accrue(state, t, |s, points| bound = apply_log_event(s, event, t, points));
    }
    state.timer.last_line_at = Some(t);
    bound
}

fn apply_log_event(s: &mut State, event: &LogEvent, t: TimePoint, points: &mut Points) -> bool {
    match event {
        LogEvent::ClientStarted => {
            let tm = &mut s.timer;
            if tm.presence == Presence::InGame {
                // Crash rule: the previous Client Session ended at its last line.
                points.close = tm.last_line_at.unwrap_or(t);
            }
            tm.presence = Presence::Lobby;
            tm.candidate = None;
        }
        LogEvent::LoginConnecting => {
            s.timer.presence = Presence::Lobby;
            s.timer.candidate = None;
        }
        LogEvent::GameClosing => {
            s.timer.presence = Presence::Closed;
            s.timer.candidate = None;
        }
        LogEvent::AreaGenerated {
            area_level,
            area_id,
            seed,
        } => {
            let tm = &mut s.timer;
            tm.candidate = None;
            tm.presence = Presence::InGame;
            if area_id == "G1_1" {
                if let Some(seed) = *seed {
                    let unseen = tm.seen_seeds.insert(seed);
                    if unseen && *area_level == 1 {
                        tm.candidate = Some(Candidate { at: t, seed });
                    }
                }
            }
            if let Some(act) = act_of(area_id) {
                enter_act(s, act, t, *seed);
            }
        }
        LogEvent::NewCharacterGreeting => {
            if let Some(candidate) = s.timer.candidate.take() {
                start_run(s, candidate, points);
            }
        }
        LogEvent::LevelUp { name, class, level } => return try_bind(s, name, class, *level, &t),
        LogEvent::AreaNamed { .. } | LogEvent::LineSeen => {}
    }
    false
}

/// An Act Area was entered: starts a waiting Reset/Start Run, or Splits.
fn enter_act(s: &mut State, act: u32, t: TimePoint, seed: Option<u64>) {
    let split_run = match current(s) {
        Current::Ready => {
            let name = s.timer.waiting_for.take().unwrap_or_default();
            let class = s.character(&name).map(|c| c.class.clone());
            s.timer.insert_run(Run {
                id: format!("{}#{}", t.wall.to_iso(), seed.unwrap_or(0)),
                character: Some(name),
                class,
                started_at: t.wall,
                highest_act: act,
                acts: vec![ActTime { act, ms: 0 }],
                finished: None,
            });
            return;
        }
        Current::Run(run) if act == run.highest_act + 1 => run.id.clone(),
        _ => return,
    };
    if let Some(run) = s.timer.run_mut(&split_run) {
        run.highest_act = act;
        run.add(act, 0);
    }
}

/// A confirmed new Character start: a new unbound Run from the candidate's
/// time point.
fn start_run(s: &mut State, candidate: Candidate, points: &mut Points) {
    let tm = &mut s.timer;
    if let Some(old) = tm.unbound_run_id.take() {
        tm.runs.retain(|r| r.id != old);
    }
    let id = format!("{}#{}", candidate.at.wall.to_iso(), candidate.seed);
    tm.insert_run(Run {
        id: id.clone(),
        character: None,
        class: None,
        started_at: candidate.at.wall,
        highest_act: 1,
        acts: vec![ActTime { act: 1, ms: 0 }],
        finished: None,
    });
    tm.unbound_run_id = Some(id);
    tm.selected_since_unbound = false;
    tm.manual_pause = false;
    points.close = candidate.at;
    points.open = candidate.at;
}

fn try_bind(s: &mut State, name: &str, class: &str, level: u32, t: &TimePoint) -> bool {
    if level != 2 {
        return false;
    }
    let Some(id) = s.timer.unbound_run_id.clone() else {
        return false;
    };
    let in_act_1 = s
        .current_area
        .as_ref()
        .and_then(|a| act_of(&a.area_id))
        == Some(1);
    let Some(run) = s.timer.run(&id) else {
        return false;
    };
    if !in_act_1 || total(&live_acts(s, run, Some(t))) > BIND_MAX_RUN_MS {
        return false;
    }
    bind(s, &id, name, Some(class.to_string()));
    true
}

/// Binds (or rebinds) a Run to a Character and makes it the Active Character.
fn bind(s: &mut State, run_id: &str, name: &str, class: Option<String>) {
    let tm = &mut s.timer;
    if let Some(run) = tm.run_mut(run_id) {
        run.character = Some(name.to_string());
        run.class = class;
    }
    if tm.unbound_run_id.as_deref() == Some(run_id) {
        tm.unbound_run_id = None;
        tm.selected_since_unbound = false;
    }
    if tm.waiting_for.as_deref() == Some(name) {
        tm.waiting_for = None;
    }
    s.active_character = Some(name.to_string());
}

// ---------------------------------------------------------------------------
// User events
// ---------------------------------------------------------------------------

/// Whether a user action applies to the current state (the "Available when"
/// column of the spec's Manual actions table).
pub fn is_available(state: &State, action: &UserAction) -> bool {
    let tm = &state.timer;
    let current = current_run(state);
    let current_is = |id: &str| current.is_some_and(|r| r.id == id);
    match action {
        UserAction::Pause => !tm.manual_pause,
        UserAction::Resume => tm.manual_pause,
        UserAction::Reset { run_id: Some(id), .. } => {
            current.is_some_and(|r| r.id == *id && r.character.is_some() && !r.is_finished())
        }
        UserAction::Reset { run_id: None, character } => match character {
            Some(name) => {
                state.active_character.as_deref() == Some(name.as_str())
                    && state.character(name).is_some()
                    && tm.latest_run_of(name).is_none()
                    && tm.waiting_for.as_deref() != Some(name.as_str())
                    && !matches!(current_run(state), Some(r) if r.character.is_none())
            }
            None => false,
        },
        UserAction::Finish { run_id } => match tm.run(run_id) {
            Some(r) if !r.is_finished() => !current_is(run_id) || r.character.is_some(),
            _ => false,
        },
        UserAction::UndoFinish { run_id } => current.is_some_and(|r| r.id == *run_id && r.is_finished()),
        UserAction::SelectCharacter { name } => state.character(name).is_some(),
        UserAction::AssignRun { run_id, name } => current_is(run_id) && state.character(name).is_some(),
        UserAction::DeleteRun { run_id } => tm.run(run_id).is_some(),
    }
}

/// Applies a user event (pure). An action that is not available leaves the
/// state unchanged and is not recorded.
pub fn apply_user_event(mut state: State, event: UserEvent) -> State {
    if !is_available(&state, &event.action) {
        return state;
    }
    let t = event.at;
    accrue(&mut state, t, |s, _| apply_action(s, &event.action, &t));
    state.timer.user_events.push(event);
    state
}

fn apply_action(s: &mut State, action: &UserAction, t: &TimePoint) {
    match action {
        UserAction::Pause => s.timer.manual_pause = true,
        UserAction::Resume => s.timer.manual_pause = false,
        UserAction::Reset { run_id: Some(id), .. } => {
            if let Some(run) = s.timer.remove_run(id) {
                s.timer.waiting_for = run.character;
            }
        }
        UserAction::Reset { run_id: None, character } => s.timer.waiting_for = character.clone(),
        UserAction::Finish { run_id } => {
            let acts = match s.timer.run(run_id) {
                Some(run) => live_acts(s, run, Some(t)),
                None => return,
            };
            if let Some(run) = s.timer.run_mut(run_id) {
                run.finished = Some(Finished { at: t.wall, acts });
            }
        }
        UserAction::UndoFinish { run_id } => {
            if let Some(run) = s.timer.run_mut(run_id) {
                run.finished = None;
            }
        }
        UserAction::SelectCharacter { name } => {
            s.active_character = Some(name.clone());
            if s.timer.unbound_run_id.is_some() {
                s.timer.selected_since_unbound = true;
            }
        }
        UserAction::AssignRun { run_id, name } => {
            let class = s.character(name).map(|c| c.class.clone());
            bind(s, run_id, name, class);
        }
        UserAction::DeleteRun { run_id } => {
            s.timer.remove_run(run_id);
        }
    }
}

/// What the tray, the hotkeys and the Settings window ask for. Resolved into
/// [`UserAction`]s against the state at the moment it is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerCommand {
    Pause,
    Resume,
    /// Pause/resume hotkey.
    TogglePause,
    ResetRun,
    StartRun,
    /// Reset hotkey: Reset Run, or Start Run when that applies instead.
    ResetOrStart,
    /// `None` = the Current Run.
    Finish { run_id: Option<String> },
    UndoFinish,
    SelectCharacter { name: String },
    AssignRun { run_id: String, name: String },
    DeleteRun { run_id: String },
    DeleteUnfinishedRuns,
}

/// Turns a command into the user actions to record, or an error message for
/// the UI when it does not apply.
pub fn resolve(state: &State, command: &TimerCommand) -> Result<Vec<UserAction>, String> {
    let current_id = || current_run(state).map(|r| r.id.clone());
    let reset = || UserAction::Reset {
        run_id: current_id(),
        character: None,
    };
    let start = || UserAction::Reset {
        run_id: None,
        character: state.active_character.clone(),
    };
    let one = |action: UserAction, error: &str| {
        if is_available(state, &action) {
            Ok(vec![action])
        } else {
            Err(error.to_string())
        }
    };
    match command {
        TimerCommand::Pause => one(UserAction::Pause, "The timer is already paused."),
        TimerCommand::Resume => one(UserAction::Resume, "The timer is not paused."),
        TimerCommand::TogglePause => Ok(vec![if state.timer.manual_pause {
            UserAction::Resume
        } else {
            UserAction::Pause
        }]),
        TimerCommand::ResetRun => one(reset(), "There is no Run to reset."),
        TimerCommand::StartRun => one(start(), "Start Run needs an Active Character without a Run."),
        TimerCommand::ResetOrStart => one(reset(), "")
            .or_else(|_| one(start(), "Nothing to reset or start.")),
        TimerCommand::Finish { run_id } => {
            let run_id = run_id.clone().or_else(current_id).unwrap_or_default();
            one(UserAction::Finish { run_id }, "There is no unfinished Run to finish.")
        }
        TimerCommand::UndoFinish => one(
            UserAction::UndoFinish {
                run_id: current_id().unwrap_or_default(),
            },
            "The Current Run is not finished.",
        ),
        TimerCommand::SelectCharacter { name } => one(
            UserAction::SelectCharacter { name: name.clone() },
            "Unknown Character.",
        ),
        TimerCommand::AssignRun { run_id, name } => one(
            UserAction::AssignRun {
                run_id: run_id.clone(),
                name: name.clone(),
            },
            "Only the Current Run can be assigned, to a known Character.",
        ),
        TimerCommand::DeleteRun { run_id } => one(
            UserAction::DeleteRun {
                run_id: run_id.clone(),
            },
            "That Run no longer exists.",
        ),
        TimerCommand::DeleteUnfinishedRuns => {
            let current = current_id();
            Ok(state
                .timer
                .runs
                .iter()
                .filter(|r| !r.is_finished() && Some(&r.id) != current.as_ref())
                .map(|r| UserAction::DeleteRun { run_id: r.id.clone() })
                .collect())
        }
    }
}

/// Which manual actions apply now (Settings buttons, tray items).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Actions {
    pub pause: bool,
    pub resume: bool,
    pub reset: bool,
    pub start_run: bool,
    pub finish: bool,
    pub undo_finish: bool,
}

pub fn available_actions(state: &State) -> Actions {
    let ok = |cmd: TimerCommand| resolve(state, &cmd).is_ok_and(|a| !a.is_empty());
    Actions {
        pause: ok(TimerCommand::Pause),
        resume: ok(TimerCommand::Resume),
        reset: ok(TimerCommand::ResetRun),
        start_run: ok(TimerCommand::StartRun),
        finish: ok(TimerCommand::Finish { run_id: None }),
        undo_finish: ok(TimerCommand::UndoFinish),
    }
}

// ---------------------------------------------------------------------------
// Display
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TimerStatus {
    NoRun,
    Ready,
    Running,
    Paused,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PauseReason {
    Manual,
    GameClosed,
    NotInGame,
}

/// What the timer shows at a given "now".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerDisplay {
    pub status: TimerStatus,
    pub pause_reason: Option<PauseReason>,
    /// The Current Run, if any.
    pub run_id: Option<String>,
    /// Highest Act (finished: the snapshot's last Act).
    pub act: Option<u32>,
    /// The Current Run's Act Times as displayed.
    pub acts: Vec<ActTime>,
    pub act_ms: u64,
    pub run_ms: u64,
}

/// The display at `now` (`None`: without the open interval, used to detect
/// changes other than the running time). `game_process_present` is the
/// platform's process check: when the reducer says Game Time runs but the
/// game process is gone, the display shows the value at `lastLineAt`,
/// paused (`gameClosed`). Never changes the state.
pub fn display(state: &State, now: Option<&TimePoint>, game_process_present: bool) -> TimerDisplay {
    let tm = &state.timer;
    let empty = |status| TimerDisplay {
        status,
        pause_reason: None,
        run_id: None,
        act: None,
        acts: Vec::new(),
        act_ms: 0,
        run_ms: 0,
    };
    let run = match current(state) {
        Current::Run(run) => run,
        Current::Ready => return empty(TimerStatus::Ready),
        Current::None => return empty(TimerStatus::NoRun),
    };
    let (status, pause_reason, acts, act) = if let Some(f) = &run.finished {
        let act = f.acts.iter().map(|a| a.act).max().unwrap_or(run.highest_act);
        (TimerStatus::Finished, None, f.acts.clone(), act)
    } else {
        let running = is_running(state);
        let (status, reason, upto) = if tm.manual_pause {
            (TimerStatus::Paused, Some(PauseReason::Manual), None)
        } else if !running {
            let reason = match tm.presence {
                Presence::Closed => PauseReason::GameClosed,
                _ => PauseReason::NotInGame,
            };
            (TimerStatus::Paused, Some(reason), None)
        } else if !game_process_present {
            (TimerStatus::Paused, Some(PauseReason::GameClosed), tm.last_line_at.as_ref())
        } else {
            (TimerStatus::Running, None, now)
        };
        (status, reason, live_acts(state, run, upto), run.highest_act)
    };
    TimerDisplay {
        status,
        pause_reason,
        run_id: Some(run.id.clone()),
        act: Some(act),
        act_ms: acts.iter().find(|a| a.act == act).map_or(0, |a| a.ms),
        run_ms: total(&acts),
        acts,
    }
}

/// A Run's displayed Act Times and Run Time at `now` (history): the finish
/// snapshot when finished, else the live values.
pub fn run_times(state: &State, run: &Run, now: Option<&TimePoint>) -> (Vec<ActTime>, u64) {
    let acts = match &run.finished {
        Some(f) => f.acts.clone(),
        None => live_acts(state, run, now),
    };
    let ms = total(&acts);
    (acts, ms)
}

// ---------------------------------------------------------------------------
// Tests: the spec's reducer test cases
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::state::{reduce_at, reduce_batch, Character};

    /// Test inputs, as in the spec's conventions.
    #[derive(Debug, Clone)]
    enum In {
        Open,
        Login,
        Area(&'static str, u64),
        Greet,
        Lvl(&'static str, &'static str, u32),
        Close,
        Line,
        Pause,
        Resume,
        Reset,
        Start,
        Finish,
        Undo,
        Select(&'static str),
        Assign(&'static str),
    }
    use In::*;

    /// A time point on 2026-12-`day`; ticks advance exactly with the wall
    /// clock (one base for the whole test), except for `OPEN`.
    fn tp_on(day: u32, hms: &str) -> TimePoint {
        let p: Vec<u32> = hms.split(':').map(|x| x.parse().unwrap()).collect();
        let wall = Wall::new(2026, 12, day, p[0], p[1], p[2]).unwrap();
        let base = Wall::new(2026, 12, 1, 0, 0, 0).unwrap();
        TimePoint {
            wall,
            ticks: Some((wall.0 - base.0) as u64 * 1000 + 1_000_000),
        }
    }

    /// `H:MM:SS` or `MM:SS` as milliseconds.
    fn ms(text: &str) -> u64 {
        text.split(':').fold(0, |acc, p| acc * 60 + p.parse::<u64>().unwrap()) * 1000
    }

    #[derive(Clone)]
    struct Sim {
        state: State,
        day: u32,
        offset: u64,
    }

    impl Sim {
        fn new() -> Self {
            Sim {
                state: State::default(),
                day: 3,
                offset: 0,
            }
        }

        fn tp(&self, hms: &str) -> TimePoint {
            tp_on(self.day, hms)
        }

        fn log_event(input: &In) -> Option<LogEvent> {
            Some(match input {
                Open => LogEvent::ClientStarted,
                Login => LogEvent::LoginConnecting,
                Area(id, seed) => LogEvent::AreaGenerated {
                    area_level: if *id == "G1_1" { 1 } else { 10 },
                    area_id: id.to_string(),
                    seed: Some(*seed),
                },
                Greet => LogEvent::NewCharacterGreeting,
                Lvl(name, class, level) => LogEvent::LevelUp {
                    name: name.to_string(),
                    class: class.to_string(),
                    level: *level,
                },
                Close => LogEvent::GameClosing,
                Line => LogEvent::LineSeen,
                _ => return None,
            })
        }

        fn command(input: &In) -> TimerCommand {
            match input {
                Pause => TimerCommand::Pause,
                Resume => TimerCommand::Resume,
                Reset => TimerCommand::ResetRun,
                Start => TimerCommand::StartRun,
                Finish => TimerCommand::Finish { run_id: None },
                Undo => TimerCommand::UndoFinish,
                Select(n) => TimerCommand::SelectCharacter { name: n.to_string() },
                _ => unreachable!("{input:?} is handled by Sim::step"),
            }
        }

        /// The inputs of one step: a log event (with its time point) or the
        /// user actions a command resolves to.
        fn step(&self, hms: &str, input: &In) -> Step {
            let mut t = self.tp(hms);
            if let Some(event) = Self::log_event(input) {
                if matches!(input, Open) {
                    t.ticks = None;
                }
                return Step::Log(event, t);
            }
            let command = match input {
                Assign(n) => TimerCommand::AssignRun {
                    run_id: current_run(&self.state).map(|r| r.id.clone()).unwrap_or_default(),
                    name: n.to_string(),
                },
                other => Self::command(other),
            };
            let actions = resolve(&self.state, &command).unwrap_or_else(|e| panic!("{input:?} at {hms}: {e}"));
            Step::User(
                actions
                    .into_iter()
                    .map(|action| UserEvent {
                        action,
                        at: t,
                        log_offset: self.offset,
                    })
                    .collect(),
            )
        }

        fn feed(&mut self, hms: &str, input: In) -> &mut Self {
            match self.step(hms, &input) {
                Step::Log(event, t) => {
                    self.offset += 1;
                    self.state = reduce_at(std::mem::take(&mut self.state), event, Some(t));
                }
                Step::User(events) => {
                    for e in events {
                        self.state = apply_user_event(std::mem::take(&mut self.state), e);
                    }
                }
            }
            self
        }

        fn feed_all(&mut self, inputs: &[(&str, In)]) -> &mut Self {
            for (hms, input) in inputs {
                self.feed(hms, input.clone());
            }
            self
        }

        fn day(&mut self, day: u32) -> &mut Self {
            self.day = day;
            self
        }

        fn now(&self, hms: &str) -> TimerDisplay {
            display(&self.state, Some(&self.tp(hms)), true)
        }

        fn now_absent(&self, hms: &str) -> TimerDisplay {
            display(&self.state, Some(&self.tp(hms)), false)
        }

        fn act_ms(&self, hms: &str, act: u32) -> u64 {
            let d = self.now(hms);
            d.acts.iter().find(|a| a.act == act).map_or(0, |a| a.ms)
        }

        fn run(&self, id: &str) -> &Run {
            self.state.timer.run(id).unwrap_or_else(|| panic!("no Run {id}"))
        }
    }

    enum Step {
        Log(LogEvent, TimePoint),
        User(Vec<UserEvent>),
    }

    const RUN_1: &str = "2026-12-03T10:00:30#111";

    fn case_1_inputs() -> Vec<(&'static str, In)> {
        vec![
            ("10:00:00", Open),
            ("10:00:05", Login),
            ("10:00:30", Area("G1_1", 111)),
            ("10:00:42", Greet),
            ("10:01:30", Lvl("Newbie", "Witch", 2)),
            ("10:40:00", Area("G1_town", 1)),
            ("11:00:00", Area("G2_1", 222)),
        ]
    }

    fn case_1() -> Sim {
        let mut sim = Sim::new();
        sim.feed_all(&case_1_inputs());
        sim
    }

    #[test]
    fn case_01_fresh_start_binding_and_split() {
        let sim = case_1();
        let t = &sim.state.timer;
        assert_eq!(t.runs.len(), 1);
        let run = sim.run(RUN_1);
        assert_eq!(run.character.as_deref(), Some("Newbie"));
        assert_eq!(run.class.as_deref(), Some("Witch"));
        assert_eq!(sim.state.active_character.as_deref(), Some("Newbie"));
        let d = sim.now("11:30:00");
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!(d.act, Some(2));
        assert_eq!(sim.act_ms("11:30:00", 1), ms("59:30"));
        assert_eq!(d.act_ms, ms("30:00"));
        assert_eq!(d.run_ms, ms("1:29:30"));

        // Before GREET: no Run yet.
        let mut early = Sim::new();
        early.feed_all(&case_1_inputs()[..3]);
        assert_eq!(early.now("10:00:40").status, TimerStatus::NoRun);
        // After GREET: an unbound Run, running since the area line.
        early.feed("10:00:42", Greet);
        let d = early.now("10:01:00");
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!((d.act, d.act_ms), (Some(1), ms("0:30")));
        assert_eq!(current_run(&early.state).unwrap().character, None);
    }

    fn case_2_inputs() -> Vec<(&'static str, In)> {
        vec![
            ("11:10:00", Login),
            ("11:12:00", Area("G2_town", 1)),
            ("11:20:00", Close),
        ]
    }

    #[test]
    fn case_02_character_select_and_exit_pause() {
        let mut sim = case_1();
        sim.feed("11:10:00", Login);
        let d = sim.now("11:11:00");
        assert_eq!((d.status, d.pause_reason), (TimerStatus::Paused, Some(PauseReason::NotInGame)));
        assert_eq!(d.act_ms, ms("10:00"));
        sim.feed("11:12:00", Area("G2_town", 1)).feed("11:20:00", Close);
        let d = sim.now("11:25:00");
        assert_eq!((d.status, d.pause_reason), (TimerStatus::Paused, Some(PauseReason::GameClosed)));
        assert_eq!(d.act_ms, ms("18:00"));

        sim.day(4)
            .feed("09:00:00", Open)
            .feed("09:00:10", Login)
            .feed("09:01:00", Area("G2_2", 333));
        let d = sim.now("09:31:00");
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!(d.act_ms, ms("48:00"));
        assert_eq!(sim.act_ms("09:31:00", 1), ms("59:30"));
        assert_eq!(d.run_ms, ms("1:47:30"));
    }

    #[test]
    fn case_03_crash() {
        let mut sim = case_1();
        sim.feed("11:20:00", Line);
        assert_eq!(sim.now_absent("11:22:00").status, TimerStatus::Paused);
        assert_eq!(sim.now_absent("11:22:00").pause_reason, Some(PauseReason::GameClosed));
        assert_eq!(sim.now_absent("11:22:00").act_ms, ms("20:00"));
        let d = sim.now("11:22:00");
        assert_eq!((d.status, d.act_ms), (TimerStatus::Running, ms("22:00")));

        sim.feed("11:25:00", Open)
            .feed("11:25:10", Login)
            .feed("11:26:00", Area("G2_town", 1));
        assert_eq!(sim.now("11:30:00").act_ms, ms("24:00"));
    }

    /// A Run of `name` in Act `act` (earlier Acts 1:00:00 each), running in
    /// `area` since `since` on day 3.
    fn running_in_act(name: &str, act: u32, area: &'static str, since: &str) -> Sim {
        let mut sim = Sim::new();
        let t = sim.tp(since);
        let mut state = State {
            characters: vec![Character {
                name: name.into(),
                class: "Witch".into(),
                level: 10,
                last_seen: None,
            }],
            active_character: Some(name.into()),
            ..State::default()
        };
        state.timer.runs.push(Run {
            id: format!("{name}-run"),
            character: Some(name.into()),
            class: Some("Witch".into()),
            started_at: tp_on(3, "08:00:00").wall,
            highest_act: act,
            acts: (1..=act)
                .map(|a| ActTime {
                    act: a,
                    ms: if a < act { ms("1:00:00") } else { 0 },
                })
                .collect(),
            finished: None,
        });
        state.timer.presence = Presence::InGame;
        state.timer.open_since = Some(t);
        state.timer.last_line_at = Some(t);
        state.current_area = Some(crate::core::state::CurrentArea {
            area_id: area.into(),
            area_level: 10,
            area_name: None,
        });
        sim.state = state;
        sim
    }

    #[test]
    fn case_04_backtracking_does_not_split() {
        let mut sim = running_in_act("Alpha", 3, "G3_1", "12:00:00");
        sim.feed("12:30:00", Area("G2_town", 1))
            .feed("12:35:00", Area("G2_13", 444))
            .feed("12:40:00", Area("G3_town", 1));
        let d = sim.now("12:50:00");
        assert_eq!(d.act, Some(3));
        assert_eq!(sim.act_ms("12:50:00", 2), ms("1:00:00"));
        assert_eq!(d.act_ms, ms("50:00"));
    }

    #[test]
    fn case_05_trials_and_non_act_areas() {
        let mut sim = running_in_act("Alpha", 4, "G4_1_1", "14:00:00");
        sim.feed("14:10:00", Area("G3_10", 555))
            .feed("14:12:00", Area("G3_10_Airlock", 556))
            .feed("14:20:00", Area("HideoutArcaneIsle", 1))
            .feed("14:25:00", Area("Abyss_Hub", 7))
            .feed("14:30:00", Area("Sanctum_1_Foyer_1", 8));
        let d = sim.now("14:40:00");
        assert_eq!(d.act, Some(4));
        assert_eq!(d.act_ms, ms("40:00"));
        assert_eq!(d.acts.len(), 4);
    }

    #[test]
    fn case_06_seen_seed_revisit() {
        let mut sim = Sim::new();
        sim.feed_all(&case_1_inputs()[..5]);
        sim.feed("10:05:00", Area("G1_1", 111))
            .feed("10:05:10", Greet)
            .feed("10:05:30", Area("G1_2", 9));
        assert_eq!(sim.state.timer.runs.len(), 1);
        let d = sim.now("10:10:00");
        assert_eq!((d.status, d.act_ms), (TimerStatus::Running, ms("9:30")));
    }

    #[test]
    fn case_07_new_seed_without_npc_line() {
        let mut sim = case_1();
        sim.feed("11:30:00", Area("G1_1", 777)).feed("11:31:00", Area("G1_2", 778));
        assert_eq!(sim.state.timer.runs.len(), 1);
        assert!(sim.state.timer.seen_seeds.contains(&777));
        assert_eq!(sim.now("11:40:00").act_ms, ms("40:00"));
    }

    #[test]
    fn case_08_manual_pause_across_character_select() {
        let mut sim = case_1();
        sim.feed("11:10:00", Pause)
            .feed("11:15:00", Login)
            .feed("11:16:00", Area("G2_town", 1));
        let d = sim.now("11:18:00");
        assert_eq!((d.status, d.pause_reason), (TimerStatus::Paused, Some(PauseReason::Manual)));
        sim.feed("11:20:00", Resume);
        assert_eq!(sim.now("11:30:00").act_ms, ms("20:00"));
    }

    #[test]
    fn case_09_reset() {
        let mut sim = case_1();
        sim.feed("11:15:00", Reset);
        assert_eq!(sim.now("11:15:30").status, TimerStatus::Ready);
        assert!(sim.state.timer.run(RUN_1).is_none());
        let mut variant = sim.clone();

        sim.feed("11:16:00", Area("G2_3", 900));
        let run = sim.run("2026-12-03T11:16:00#900");
        assert_eq!(run.character.as_deref(), Some("Newbie"));
        assert_eq!(run.class.as_deref(), Some("Witch"));
        let d = sim.now("11:20:00");
        assert_eq!((d.act, d.act_ms, d.run_ms), (Some(2), ms("4:00"), ms("4:00")));
        assert!(d.acts.iter().all(|a| a.act != 1));
        assert_eq!(sim.state.timer.runs.len(), 1);

        // Variant: an Area without an Act does not start it.
        variant.feed("11:16:00", Area("HideoutArcaneIsle", 1));
        assert_eq!(variant.now("11:16:30").status, TimerStatus::Ready);
        variant.feed("11:17:00", Area("G2_town", 1));
        let d = variant.now("11:20:00");
        assert_eq!((d.status, d.act, d.act_ms), (TimerStatus::Running, Some(2), ms("3:00")));
    }

    #[test]
    fn case_10_start_run() {
        let mut sim = case_1();
        // Oldie is known (levelled earlier), has no Run.
        sim.feed("11:05:00", Lvl("Oldie", "Monk", 30));
        sim.feed("14:59:00", Select("Oldie"));
        assert_eq!(sim.now("14:59:30").status, TimerStatus::NoRun);
        assert!(available_actions(&sim.state).start_run);
        sim.feed("15:00:00", Start);
        assert_eq!(sim.now("15:00:30").status, TimerStatus::Ready);
        sim.feed("15:01:00", Area("G3_town", 1));
        let d = sim.now("15:11:00");
        assert_eq!((d.status, d.act, d.act_ms), (TimerStatus::Running, Some(3), ms("10:00")));
        assert_eq!(current_run(&sim.state).unwrap().character.as_deref(), Some("Oldie"));
    }

    #[test]
    fn case_11_finish_and_undo_finish() {
        let mut sim = running_in_act("Alpha", 4, "G4_1_1", "14:00:00");
        sim.feed("15:00:00", Finish);
        let d = sim.now("15:30:00");
        assert_eq!(d.status, TimerStatus::Finished);
        assert_eq!((d.act, d.act_ms, d.run_ms), (Some(4), ms("1:00:00"), ms("4:00:00")));
        assert_eq!(
            current_run(&sim.state).unwrap().finished.as_ref().unwrap().at,
            tp_on(3, "15:00:00").wall
        );
        assert!(available_actions(&sim.state).undo_finish);
        assert!(!available_actions(&sim.state).reset);
        sim.feed("15:30:00", Undo);
        let d = sim.now("15:40:00");
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!((d.act_ms, d.run_ms), (ms("1:40:00"), ms("4:40:00")));
    }

    fn case_12_inputs() -> Vec<(&'static str, In)> {
        vec![
            ("12:50:00", Login),
            ("12:51:00", Area("G1_1", 1001)),
            ("12:51:12", Greet),
        ]
    }

    #[test]
    fn case_12_new_character_while_another_run_is_unfinished() {
        let mut sim = running_in_act("Alpha", 3, "G3_1", "12:00:00");
        sim.feed_all(&case_12_inputs())
            .feed("12:52:30", Lvl("Beta", "Ranger", 2))
            .feed("13:00:00", Area("G1_2", 1002));
        let a = sim.run("Alpha-run");
        assert_eq!(a.acts.iter().find(|x| x.act == 3).unwrap().ms, ms("50:00"));
        assert!(!a.is_finished());
        let b = sim.run("2026-12-03T12:51:00#1001");
        assert_eq!(b.character.as_deref(), Some("Beta"));
        assert_eq!(sim.state.active_character.as_deref(), Some("Beta"));
        let d = sim.now("13:10:00");
        assert_eq!((d.act, d.act_ms), (Some(1), ms("19:00")));
    }

    fn case_13_base() -> Sim {
        let mut sim = running_in_act("Alpha", 3, "G3_1", "12:00:00");
        sim.feed_all(&case_12_inputs());
        sim
    }

    const RUN_B: &str = "2026-12-03T12:51:00#1001";

    #[test]
    fn case_13a_party_member_level_up_not_level_2() {
        let mut sim = case_13_base();
        sim.feed("12:51:40", Lvl("Friend", "Warrior", 14));
        assert_eq!(sim.state.character("Friend").unwrap().level, 14);
        assert_eq!(sim.run(RUN_B).character, None);
        assert_eq!(sim.state.active_character.as_deref(), Some("Alpha"));
        sim.feed("12:52:30", Lvl("Beta", "Ranger", 2));
        assert_eq!(sim.run(RUN_B).character.as_deref(), Some("Beta"));
        assert_eq!(sim.state.active_character.as_deref(), Some("Beta"));
    }

    #[test]
    fn case_13b_party_member_binds_then_assign() {
        let mut sim = case_13_base();
        sim.feed("12:51:40", Lvl("Friend", "Warrior", 2));
        assert_eq!(sim.run(RUN_B).character.as_deref(), Some("Friend"));
        assert_eq!(sim.state.active_character.as_deref(), Some("Friend"));
        let before = sim.now("12:52:00").acts;
        sim.feed("12:52:30", Lvl("Beta", "Ranger", 2));
        assert_eq!(sim.run(RUN_B).character.as_deref(), Some("Friend"));
        sim.feed("12:53:00", Assign("Beta"));
        let run = sim.run(RUN_B);
        assert_eq!((run.character.as_deref(), run.class.as_deref()), (Some("Beta"), Some("Ranger")));
        assert_eq!(sim.state.active_character.as_deref(), Some("Beta"));
        let d = sim.now("12:52:00");
        assert_eq!(d.run_id.as_deref(), Some(RUN_B));
        assert_eq!(d.acts, before);
        assert_eq!(sim.now("12:53:00").act_ms, ms("2:00"));
    }

    #[test]
    fn case_13c_level_2_after_31_minutes_does_not_bind() {
        let mut sim = case_13_base();
        sim.feed("13:22:00", Lvl("Beta", "Ranger", 2));
        assert_eq!(sim.run(RUN_B).character, None);
        assert_eq!(sim.now("13:23:00").run_id.as_deref(), Some(RUN_B));
        // Exactly 30 minutes still binds.
        let mut sim = case_13_base();
        sim.feed("13:21:00", Lvl("Beta", "Ranger", 2));
        assert_eq!(sim.run(RUN_B).character.as_deref(), Some("Beta"));
    }

    #[test]
    fn case_13d_level_2_outside_act_1_does_not_bind() {
        let mut sim = case_13_base();
        sim.feed("12:51:30", Area("G2_1", 5));
        sim.feed("12:51:40", Lvl("Friend", "Warrior", 2));
        assert_eq!(sim.run(RUN_B).character, None);
        assert_eq!(sim.state.active_character.as_deref(), Some("Alpha"));
    }

    /// A of Alpha in Act 3, B of Beta in Act 1, Active Beta, at character
    /// select since 14:00:00.
    fn case_14_base() -> Sim {
        let mut sim = case_13_base();
        sim.feed("12:52:30", Lvl("Beta", "Ranger", 2))
            .feed("14:00:00", Login);
        sim
    }

    #[test]
    fn case_14a_select_the_other_character() {
        let mut sim = case_14_base();
        let a_before = sim.run("Alpha-run").acts.clone();
        let b_before = sim.run(RUN_B).acts.clone();
        sim.feed("14:00:30", Select("Alpha")).feed("14:01:00", Area("G3_town", 1));
        let d = sim.now("14:31:00");
        assert_eq!(d.run_id.as_deref(), Some("Alpha-run"));
        let a3 = a_before.iter().find(|x| x.act == 3).unwrap().ms;
        assert_eq!(d.act_ms, a3 + ms("30:00"));
        assert_eq!(sim.run(RUN_B).acts, b_before);
    }

    #[test]
    fn case_14b_without_select_time_is_misattributed_but_no_split() {
        let mut sim = case_14_base();
        let b1 = sim.run(RUN_B).acts[0].ms;
        sim.feed("14:01:00", Area("G3_town", 1));
        let d = sim.now("14:31:00");
        assert_eq!(d.run_id.as_deref(), Some(RUN_B));
        assert_eq!(d.act, Some(1));
        assert_eq!(d.act_ms, b1 + ms("30:00"));
    }

    #[test]
    fn case_15_unbound_run_replaced() {
        let mut sim = Sim::new();
        sim.feed("10:00:00", Area("G1_1", 1))
            .feed("10:00:10", Greet)
            .feed("10:05:00", Area("G1_1", 2))
            .feed("10:05:10", Greet);
        let ids: Vec<&str> = sim.state.timer.runs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["2026-12-03T10:05:00#2"]);
        assert_eq!(sim.state.timer.unbound_run_id.as_deref(), Some("2026-12-03T10:05:00#2"));
    }

    #[test]
    fn case_16_run_start_clears_manual_pause() {
        let mut sim = case_1();
        sim.feed("11:10:00", Pause)
            .feed("11:20:00", Area("G1_1", 5000))
            .feed("11:20:15", Greet);
        assert!(!sim.state.timer.manual_pause);
        let d = sim.now("11:30:00");
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!(d.run_id.as_deref(), Some("2026-12-03T11:20:00#5000"));
        assert_eq!(d.act_ms, ms("10:00"));
        // The old Run got nothing while paused.
        assert_eq!(sim.run(RUN_1).acts[1].ms, ms("10:00"));
    }

    #[test]
    fn case_17_split_guard() {
        let mut sim2 = Sim::new();
        sim2.feed_all(&case_1_inputs()[..5]);
        sim2.feed("10:30:00", Area("G3_town", 1));
        let d = sim2.now("10:40:00");
        assert_eq!((d.act, d.act_ms), (Some(1), ms("39:30")));
        sim2.feed("10:40:00", Area("G2_1", 5));
        let d = sim2.now("10:50:00");
        assert_eq!((d.act, d.act_ms), (Some(2), ms("10:00")));
        assert_eq!(sim2.act_ms("10:50:00", 1), ms("39:30"));
    }

    #[test]
    fn case_18_ticks_versus_wall_clock() {
        let mut sim = running_in_act("Alpha", 2, "G2_1", "11:00:00");
        sim.state.timer.open_since = Some(TimePoint {
            wall: tp_on(3, "11:00:00").wall,
            ticks: Some(5_000_000),
        });
        // Clock set back one hour: ticks win.
        let mut a = sim.clone();
        a.state = apply_user_event(
            a.state,
            UserEvent {
                action: UserAction::Pause,
                at: TimePoint {
                    wall: tp_on(3, "10:30:00").wall,
                    ticks: Some(6_800_000),
                },
                log_offset: 0,
            },
        );
        assert_eq!(a.run("Alpha-run").acts[1].ms, ms("30:00"));
        // Negative tick delta (reboot): wall clock fallback.
        let mut b = sim.clone();
        b.state = apply_user_event(
            b.state,
            UserEvent {
                action: UserAction::Pause,
                at: TimePoint {
                    wall: tp_on(3, "11:10:00").wall,
                    ticks: Some(100),
                },
                log_offset: 0,
            },
        );
        assert_eq!(b.run("Alpha-run").acts[1].ms, ms("10:00"));
    }

    #[test]
    fn case_19_restart_guard() {
        let mut sim = case_1();
        sim.feed("11:20:00", Line);
        let before = sim.state.clone();
        on_log_restart(&mut sim.state);
        // The old file's lines again: ignored by the timer.
        for (hms, input) in case_1_inputs() {
            sim.feed(hms, input);
        }
        sim.feed("11:20:00", Line);
        assert_eq!(sim.state.timer.runs, before.timer.runs);
        assert_eq!(sim.state.timer.open_since, before.timer.open_since);
        assert!(sim.state.timer.restart_guard);
        // The first newer line and everything after it are applied.
        sim.feed("11:21:00", Login);
        assert!(!sim.state.timer.restart_guard);
        assert_eq!(sim.state.timer.presence, Presence::Lobby);
        assert_eq!(sim.run(RUN_1).acts[1].ms, ms("21:00"));
    }

    /// Cases 1, 2, 9, 11 and 12 as one input sequence (on one timeline).
    fn determinism_inputs() -> Vec<(u32, &'static str, In)> {
        let mut v: Vec<(u32, &str, In)> = case_1_inputs().into_iter().map(|(t, i)| (3, t, i)).collect();
        v.extend(case_2_inputs().into_iter().map(|(t, i)| (3, t, i)));
        v.extend([
            (4, "09:00:00", Open),
            (4, "09:00:10", Login),
            (4, "09:01:00", Area("G2_2", 333)),
            (4, "09:10:00", Finish),
            (4, "09:20:00", Undo),
            (4, "09:30:00", Reset),
            (4, "09:31:00", Area("G2_3", 900)),
            (4, "12:50:00", Login),
            (4, "12:51:00", Area("G1_1", 1001)),
            (4, "12:51:12", Greet),
            (4, "12:52:30", Lvl("Beta", "Ranger", 2)),
            (4, "13:00:00", Area("G1_2", 1002)),
            (4, "13:05:00", Pause),
            (4, "13:06:00", Line),
        ]);
        v
    }

    #[test]
    fn case_20_determinism() {
        // One by one.
        let mut single = Sim::new();
        // One by one with a JSON round trip between inputs.
        let mut round = Sim::new();
        // Log events in batches (between user events).
        let mut batched = Sim::new();
        let mut pending: Vec<(LogEvent, Option<TimePoint>)> = Vec::new();
        for (day, hms, input) in determinism_inputs() {
            single.day(day).feed(hms, input.clone());
            round.day(day).feed(hms, input.clone());
            let json = serde_json::to_string(&round.state).unwrap();
            round.state = serde_json::from_str(&json).unwrap();

            batched.day(day);
            if Sim::log_event(&input).is_none() {
                // User actions are applied after all lines read so far.
                batched.state = reduce_batch(std::mem::take(&mut batched.state), pending.drain(..));
            }
            match batched.step(hms, &input) {
                Step::Log(e, t) => {
                    batched.offset += 1;
                    pending.push((e, Some(t)));
                }
                Step::User(events) => {
                    for e in events {
                        batched.state = apply_user_event(std::mem::take(&mut batched.state), e);
                    }
                }
            }
        }
        batched.state = reduce_batch(std::mem::take(&mut batched.state), pending.drain(..));
        // Sanity: the sequence produced what the cases say.
        assert_eq!(single.state.timer.runs.len(), 2);
        assert!(single.state.timer.manual_pause);
        assert_eq!(single.state, round.state);
        assert_eq!(single.state.timer, batched.state.timer);
        assert_eq!(single.state.active_character, batched.state.active_character);
    }

    #[test]
    fn timer_state_json_shape() {
        let mut sim = case_1();
        sim.feed("11:10:00", Pause);
        let v = serde_json::to_value(&sim.state.timer).unwrap();
        assert_eq!(v["schemaVersion"], 1);
        assert_eq!(v["presence"], "inGame");
        assert_eq!(v["manualPause"], true);
        assert_eq!(v["openSince"], serde_json::Value::Null);
        assert_eq!(v["lastLineAt"]["wall"], "2026-12-03T11:00:00");
        assert_eq!(v["seenSeeds"], serde_json::json!([111]));
        assert_eq!(
            v["runs"][0],
            serde_json::json!({
                "id": RUN_1,
                "character": "Newbie",
                "class": "Witch",
                "startedAt": "2026-12-03T10:00:30",
                "highestAct": 2,
                "acts": [{"act": 1, "ms": 3570000}, {"act": 2, "ms": 600000}],
                "finished": null
            })
        );
        let event = &v["userEvents"][0];
        assert_eq!(event["kind"], "pause");
        assert_eq!(event["at"]["wall"], "2026-12-03T11:10:00");
        assert!(event["logOffset"].is_u64());
        // All user event kinds round-trip.
        for action in [
            UserAction::Pause,
            UserAction::Resume,
            UserAction::Reset { run_id: Some("r".into()), character: None },
            UserAction::Reset { run_id: None, character: Some("C".into()) },
            UserAction::Finish { run_id: "r".into() },
            UserAction::UndoFinish { run_id: "r".into() },
            UserAction::SelectCharacter { name: "C".into() },
            UserAction::AssignRun { run_id: "r".into(), name: "C".into() },
            UserAction::DeleteRun { run_id: "r".into() },
        ] {
            let e = UserEvent { action, at: tp_on(3, "10:00:00"), log_offset: 7 };
            let json = serde_json::to_value(&e).unwrap();
            assert!(json["kind"].is_string());
            assert_eq!(serde_json::from_value::<UserEvent>(json).unwrap(), e);
        }
        let reset = serde_json::to_value(UserEvent {
            action: UserAction::Reset { run_id: Some("r".into()), character: None },
            at: tp_on(3, "10:00:00"),
            log_offset: 7,
        })
        .unwrap();
        assert_eq!(reset["runId"], "r");
        let start = serde_json::to_value(UserEvent {
            action: UserAction::Reset { run_id: None, character: Some("C".into()) },
            at: tp_on(3, "10:00:00"),
            log_offset: 7,
        })
        .unwrap();
        assert_eq!((start["runId"].clone(), start["character"].clone()), (serde_json::Value::Null, "C".into()));
    }

    // Further rules.

    #[test]
    fn wall_clock_round_trip_and_validation() {
        for s in ["2026-12-03T10:00:30", "2024-02-29T23:59:59", "1999-12-31T00:00:00", "2100-03-01T12:00:00"] {
            assert_eq!(Wall::parse_iso(s).unwrap().to_iso(), s);
        }
        for s in ["2026-02-29T00:00:00", "2026-13-01T00:00:00", "2026-12-03T24:00:00", "2026-12-03 10:00:30", "x"] {
            assert_eq!(Wall::parse_iso(s), None, "{s}");
        }
        let a = Wall::parse_iso("2026-12-31T23:59:59").unwrap();
        let b = Wall::parse_iso("2027-01-01T00:00:01").unwrap();
        assert_eq!(b.0 - a.0, 2);
    }

    #[test]
    fn elapsed_rules() {
        let at = |s: &str, ticks: Option<u64>| TimePoint { wall: Wall::parse_iso(s).unwrap(), ticks };
        assert_eq!(elapsed(&at("2026-12-03T10:00:00", Some(1000)), &at("2026-12-03T10:00:00", Some(1500))), 500);
        assert_eq!(elapsed(&at("2026-12-03T10:00:00", None), &at("2026-12-03T10:00:05", Some(1))), 5000);
        assert_eq!(elapsed(&at("2026-12-03T10:00:05", None), &at("2026-12-03T10:00:00", None)), 0);
    }

    #[test]
    fn act_of_area_ids() {
        for (id, act) in [("G1_1", Some(1)), ("G2_10_2", Some(2)), ("G3_town", Some(3)), ("G10_4", Some(10))] {
            assert_eq!(act_of(id), act, "{id}");
        }
        for id in ["Abyss_Hub", "Abyss_Intro", "Sanctum_1_Foyer_1", "HideoutArcaneIsle", "ExpeditionSubArea_1", "G0_1", "G_1", "Gx_1", "G1"] {
            assert_eq!(act_of(id), None, "{id}");
        }
    }

    #[test]
    fn candidate_dropped_by_next_area_line() {
        let mut sim = Sim::new();
        sim.feed("10:00:30", Area("G1_1", 111))
            .feed("10:00:35", Area("G1_2", 112))
            .feed("10:00:42", Greet);
        assert!(sim.state.timer.runs.is_empty());
        for dropper in [Login, Open, Close] {
            let mut sim = Sim::new();
            sim.feed("10:00:30", Area("G1_1", 111)).feed("10:00:35", dropper).feed("10:00:42", Greet);
            assert!(sim.state.timer.runs.is_empty());
        }
    }

    #[test]
    fn reset_and_finish_do_nothing_while_unbound() {
        let mut sim = Sim::new();
        sim.feed_all(&case_1_inputs()[..4]);
        let a = available_actions(&sim.state);
        assert!(!a.reset && !a.finish && !a.start_run);
        assert!(resolve(&sim.state, &TimerCommand::ResetOrStart).is_err());
        assert!(resolve(&sim.state, &TimerCommand::Finish { run_id: None }).is_err());
    }

    #[test]
    fn delete_current_run_falls_back_to_previous_and_delete_unfinished_keeps_current() {
        let mut sim = case_1();
        // Two Runs for Newbie (name reused): finish, then a new start bound
        // to the same name.
        sim.feed("11:10:00", Finish)
            .feed("11:20:00", Area("G1_1", 2000))
            .feed("11:20:15", Greet)
            .feed("11:21:00", Lvl("Newbie", "Witch", 2));
        assert_eq!(sim.state.timer.runs.len(), 2);
        assert_eq!(current_run(&sim.state).unwrap().id, "2026-12-03T11:20:00#2000");
        let actions = resolve(&sim.state, &TimerCommand::DeleteUnfinishedRuns).unwrap();
        assert!(actions.is_empty(), "the only unfinished Run is current");
        let delete = UserEvent {
            action: UserAction::DeleteRun { run_id: "2026-12-03T11:20:00#2000".into() },
            at: tp_on(3, "11:30:00"),
            log_offset: 0,
        };
        sim.state = apply_user_event(sim.state, delete);
        assert_eq!(current_run(&sim.state).unwrap().id, RUN_1);
        assert_eq!(sim.now("11:40:00").status, TimerStatus::Finished);
    }

    #[test]
    fn finish_from_history_freezes_a_non_current_run() {
        let mut sim = case_13_base();
        sim.feed("12:52:30", Lvl("Beta", "Ranger", 2));
        let a = sim.run("Alpha-run").acts.clone();
        let cmd = TimerCommand::Finish { run_id: Some("Alpha-run".into()) };
        let actions = resolve(&sim.state, &cmd).unwrap();
        for action in actions {
            sim.state = apply_user_event(sim.state, UserEvent { action, at: tp_on(3, "13:00:00"), log_offset: 0 });
        }
        let run = sim.run("Alpha-run");
        assert_eq!(run.finished.as_ref().unwrap().acts, a);
        assert_eq!(current_run(&sim.state).unwrap().id, RUN_B);
    }

    #[test]
    fn unavailable_actions_are_not_recorded() {
        let sim = case_1();
        let state = apply_user_event(
            sim.state.clone(),
            UserEvent { action: UserAction::Resume, at: tp_on(3, "11:00:00"), log_offset: 0 },
        );
        assert_eq!(state, sim.state);
    }
}
