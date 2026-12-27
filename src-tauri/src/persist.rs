//! Persistence in `%APPDATA%\ExilesFriend\` (spec 0001 and 0002,
//! "Persistence").
//!
//! - `config.json`: user-editable preferences, re-read while running. A
//!   missing or malformed file means defaults. The Settings window writes it
//!   (only the keys it sets; see [`crate::core::config::set_keys`]).
//! - `state.json`: written by the app, atomically (temp file + rename). Holds
//!   only derived state and the read position, never Client Log content
//!   (ADR 0002).

use crate::core::config::{self, Config, ModuleId, CONFIG_MALFORMED_MESSAGE};
use crate::core::state::State;
use crate::core::timer::SCHEMA_VERSION;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const CONFIG_FILE: &str = "config.json";
const CONFIG_TMP_FILE: &str = "config.json.tmp";
const STATE_FILE: &str = "state.json";
const STATE_TMP_FILE: &str = "state.json.tmp";

/// `%APPDATA%\ExilesFriend`.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("ExilesFriend"))
}

/// A Module window's top-left corner in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayPosition {
    pub x: i32,
    pub y: i32,
}

/// Distance in logical pixels between the tops of two stacked rows of the
/// former single Overlay window (30 px row + 6 px gap).
pub const ROW_PITCH: f64 = 36.0;

/// Where a Module window goes when it has no saved position: the top-left
/// corner in logical pixels on the primary monitor. The Act Timer sits
/// directly below the XP Penalty window, where its row used to be.
pub fn default_position(module: ModuleId) -> (f64, f64) {
    match module {
        ModuleId::XpPenalty => (40.0, 40.0),
        ModuleId::ActTimer => (40.0, 40.0 + ROW_PITCH),
    }
}

/// The Group window's top-left corner and width in physical screen pixels
/// (spec 0003). The width lets a right-aligned group keep its right edge
/// across restarts; `None` = not known yet (the group's first measurement
/// keeps the left edge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupPosition {
    pub x: i32,
    pub y: i32,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "lenient_width")]
    pub width: Option<u32>,
}

impl GroupPosition {
    pub fn corner(&self) -> OverlayPosition {
        OverlayPosition { x: self.x, y: self.y }
    }
}

/// Where a window goes when it is created.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    /// A saved position in physical pixels (checked against the monitors).
    Saved(OverlayPosition),
    /// The default position of this Module's window (logical pixels on the
    /// primary monitor, see [`default_position`]).
    Default(ModuleId),
}

/// The saved position of each Module window and of the Group window
/// (`state.json` `overlayPositions`); `None` = not moved yet, use the
/// default. The Module positions are kept untouched while grouped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayPositions {
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_position")]
    pub xp_penalty: Option<OverlayPosition>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_position")]
    pub act_timer: Option<OverlayPosition>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_group")]
    pub group: Option<GroupPosition>,
}

impl OverlayPositions {
    pub fn get(&self, module: ModuleId) -> Option<OverlayPosition> {
        match module {
            ModuleId::XpPenalty => self.xp_penalty,
            ModuleId::ActTimer => self.act_timer,
        }
    }

    pub fn set(&mut self, module: ModuleId, position: OverlayPosition) {
        match module {
            ModuleId::XpPenalty => self.xp_penalty = Some(position),
            ModuleId::ActTimer => self.act_timer = Some(position),
        }
    }

    /// Where a Module's own window goes: its saved position or its default.
    pub fn module_placement(&self, module: ModuleId) -> Placement {
        self.get(module).map_or(Placement::Default(module), Placement::Saved)
    }

    /// Grouping was switched on (or the group has no position yet): the
    /// group goes where the first enabled Module in the group order is, so
    /// nothing jumps far. Its width is not known yet.
    pub fn group_hand_over(&self, first: ModuleId) -> Placement {
        self.module_placement(first)
    }

    /// The group was dragged: a new corner, the width stays.
    pub fn set_group_corner(&mut self, position: OverlayPosition) {
        let width = self.group.and_then(|g| g.width);
        self.group = Some(GroupPosition { x: position.x, y: position.y, width });
    }

    pub fn is_empty(&self) -> bool {
        self.xp_penalty.is_none() && self.act_timer.is_none() && self.group.is_none()
    }

    /// No Module window position is stored (the migration's condition).
    fn modules_empty(&self) -> bool {
        self.xp_penalty.is_none() && self.act_timer.is_none()
    }

    /// Migration from the single Overlay window (spec 0002 before the split):
    /// when no Module position is stored yet but the old `overlayPosition`
    /// is, it becomes the XP Penalty window's position and the Act Timer
    /// window goes directly below it, where its row was (one row pitch,
    /// scaled for the monitor showing the XP Penalty badge). `None` when
    /// there is nothing to migrate.
    pub fn migrated(&self, legacy: Option<OverlayPosition>, monitors: &[MonitorRect]) -> Option<OverlayPositions> {
        if !self.modules_empty() {
            return None;
        }
        let xp = legacy?;
        let scale = xp.place_on(monitors).map_or(1.0, |(_, m)| m.scale);
        Some(OverlayPositions {
            xp_penalty: Some(xp),
            act_timer: Some(xp.below(scale)),
            group: self.group,
        })
    }
}

/// A monitor's bounds in physical pixels and its scale factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl MonitorRect {
    fn contains(&self, x: i32, y: i32) -> bool {
        let (x, y) = (i64::from(x), i64::from(y));
        let (left, top) = (i64::from(self.x), i64::from(self.y));
        x >= left && y >= top && x < left + i64::from(self.width) && y < top + i64::from(self.height)
    }
}

/// Offset from a Module window's top-left corner to a point inside the start
/// of its badge (the badge has a 6 px margin), which must be on a monitor.
const BADGE_ANCHOR: (i32, i32) = (24, 16);

impl OverlayPosition {
    /// One row pitch further down, in physical pixels at `scale`.
    pub fn below(self, scale: f64) -> OverlayPosition {
        OverlayPosition {
            x: self.x,
            y: self.y.saturating_add((ROW_PITCH * scale).round() as i32),
        }
    }

    /// Where to restore a saved position on the current monitors: the monitor
    /// showing the start of the badge, and the position clamped so the
    /// window's corner lies on that monitor too. `None` if the badge would be
    /// off every monitor (use the default position then).
    pub fn place_on(&self, monitors: &[MonitorRect]) -> Option<(OverlayPosition, MonitorRect)> {
        let (ax, ay) = (self.x.saturating_add(BADGE_ANCHOR.0), self.y.saturating_add(BADGE_ANCHOR.1));
        let m = monitors.iter().find(|m| m.contains(ax, ay))?;
        let placed = OverlayPosition {
            x: self.x.max(m.x),
            y: self.y.max(m.y),
        };
        Some((placed, *m))
    }
}

/// Where reading the Client Log stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPosition {
    pub path: PathBuf,
    /// Start of the first line not yet applied to the state.
    pub offset: u64,
    /// File size when the position was stored.
    pub size: u64,
    /// Wall time (`YYYY-MM-DDTHH:MM:SS`) of the file's first line, to tell
    /// whether `Client.txt` was replaced. `None` = unknown (spec 0001 state).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<String>,
}

impl LogPosition {
    /// Where to start reading `path` of length `file_len` whose first line has
    /// the time `opened_at`: the stored offset if it belongs to the same file
    /// (same path, same first line if both are known) and the file is at
    /// least that large; otherwise 0 (read the whole file once).
    pub fn resume_offset(stored: Option<&LogPosition>, path: &Path, file_len: u64, opened_at: Option<&str>) -> u64 {
        match stored {
            Some(p) if p.path == path && file_len >= p.offset => match (p.opened_at.as_deref(), opened_at) {
                (Some(a), Some(b)) if a != b => 0,
                _ => p.offset,
            },
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedState {
    pub state: State,
    pub log: Option<LogPosition>,
    /// Where the user last dragged each Module window and the Group window.
    #[serde(skip_serializing_if = "OverlayPositions::is_empty", deserialize_with = "lenient_positions")]
    pub overlay_positions: OverlayPositions,
    /// The single Overlay window's position of older versions: read for the
    /// migration (see [`OverlayPositions::migrated`]), never written.
    #[serde(rename = "overlayPosition", skip_serializing, deserialize_with = "lenient_position")]
    pub legacy_overlay_position: Option<OverlayPosition>,
    /// Where the user last dragged the Crafting window (spec 0005).
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_position")]
    pub crafting_position: Option<OverlayPosition>,
    /// The stored `state.timer` was missing, malformed or of another schema
    /// version: rebuild it from the Client Log (not persisted).
    #[serde(skip)]
    pub timer_needs_rebuild: bool,
}

/// A malformed position means the default position, not an empty state.
fn lenient_position<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<OverlayPosition>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// A malformed group position means "no group position" (the hand-over
/// rule places the group then).
fn lenient_group<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<GroupPosition>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// A malformed width means "unknown", keeping the corner.
fn lenient_width<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<u32>(value).ok().filter(|&w| w > 0))
}

/// A malformed `overlayPositions` block means default positions.
fn lenient_positions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<OverlayPositions, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Reads `config.json`; a missing or malformed file yields the defaults.
pub fn load_config(dir: &Path) -> Config {
    load_config_checked(dir).0
}

/// Reads `config.json`, also returning the Settings error message when the
/// file exists but is malformed (the defaults are used then).
pub fn load_config_checked(dir: &Path) -> (Config, Option<String>) {
    match read_text(&dir.join(CONFIG_FILE)) {
        None => (Config::default(), None),
        Some(text) => match Config::parse(&text) {
            Ok(config) => (config, None),
            Err(e) => {
                logln!("ignoring malformed config.json: {e}");
                (Config::default(), Some(CONFIG_MALFORMED_MESSAGE.to_string()))
            }
        },
    }
}

/// Sets keys in `config.json` (creating it if missing), keeping all other
/// keys; refuses to overwrite a malformed file. Written atomically.
pub fn write_config_keys(dir: &Path, edits: &[(&[&str], serde_json::Value)]) -> Result<(), String> {
    let path = dir.join(CONFIG_FILE);
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Cannot read config.json: {e}")),
    };
    let text = config::set_keys(existing.as_deref(), edits)?;
    write_atomically(dir, CONFIG_TMP_FILE, CONFIG_FILE, text.as_bytes())
        .map_err(|e| format!("Cannot write config.json: {e}"))
}

/// Reads `state.json`; a missing or malformed file yields an empty state. A
/// missing, malformed or outdated `timer` block marks the timer for a rebuild
/// without losing the rest.
pub fn load_state(dir: &Path) -> SavedState {
    let Some(text) = read_text(&dir.join(STATE_FILE)) else {
        return SavedState {
            timer_needs_rebuild: true,
            ..SavedState::default()
        };
    };
    parse_state(&text)
}

fn parse_state(text: &str) -> SavedState {
    let value: serde_json::Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => {
            logln!("ignoring malformed state.json: {e}");
            return SavedState {
                timer_needs_rebuild: true,
                ..SavedState::default()
            };
        }
    };
    let timer = value.get("state").and_then(|s| s.get("timer"));
    let timer_ok = timer.is_some_and(|t| {
        t.get("schemaVersion").and_then(serde_json::Value::as_u64) == Some(u64::from(SCHEMA_VERSION))
            && serde_json::from_value::<crate::core::timer::TimerState>(t.clone()).is_ok()
    });
    match serde_json::from_value::<SavedState>(value) {
        Ok(saved) => SavedState {
            timer_needs_rebuild: !timer_ok,
            ..saved
        },
        Err(e) => {
            logln!("ignoring malformed state.json: {e}");
            SavedState {
                timer_needs_rebuild: true,
                ..SavedState::default()
            }
        }
    }
}

/// A file's text with a UTF-8 BOM removed (Notepad may add one); `None` if
/// missing or unreadable.
fn read_text(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text.trim_start_matches('\u{feff}').to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            logln!("cannot read {}: {e}", path.display());
            None
        }
    }
}

/// Writes `state.json` atomically: a temp file in the same folder, then a
/// rename over the old file. Creates the folder if needed.
pub fn save_state(dir: &Path, saved: &SavedState) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(saved).map_err(io::Error::other)?;
    write_atomically(dir, STATE_TMP_FILE, STATE_FILE, &json)
}

fn write_atomically(dir: &Path, tmp_name: &str, name: &str, bytes: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(tmp_name);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dir.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::hotkey::MoveHotkey;
    use crate::core::parser::LogEvent;
    use crate::core::state::reduce_at;
    use crate::core::timer::{TimePoint, Wall};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            TempDir(std::env::temp_dir().join(format!(
                "exiles-friend-persist-{}-{n}",
                std::process::id()
            )))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_files_give_defaults_and_create_nothing() {
        let d = TempDir::new();
        assert_eq!(load_config_checked(&d.0), (Config::default(), None));
        let saved = load_state(&d.0);
        assert!(saved.timer_needs_rebuild);
        assert_eq!(SavedState { timer_needs_rebuild: false, ..saved }, SavedState::default());
        assert!(!d.0.exists());
    }

    #[test]
    fn malformed_files_give_defaults() {
        let d = TempDir::new();
        std::fs::create_dir_all(&d.0).unwrap();
        std::fs::write(d.0.join(CONFIG_FILE), "{ nope").unwrap();
        std::fs::write(d.0.join(STATE_FILE), "[1, 2]").unwrap();
        assert_eq!(
            load_config_checked(&d.0),
            (Config::default(), Some(CONFIG_MALFORMED_MESSAGE.to_string()))
        );
        let saved = load_state(&d.0);
        assert_eq!(SavedState { timer_needs_rebuild: false, ..saved }, SavedState::default());
    }

    #[test]
    fn timer_block_missing_malformed_or_outdated_needs_a_rebuild() {
        let state = |timer: &str| parse_state(&format!(r#"{{"state": {{"activeCharacter": "Me"{timer}}}}}"#));
        assert!(state("").timer_needs_rebuild);
        assert!(state(r#", "timer": {"schemaVersion": 1, "runs": 5}"#).timer_needs_rebuild);
        assert!(state(r#", "timer": {"schemaVersion": 0}"#).timer_needs_rebuild);
        assert!(state(r#", "timer": "x""#).timer_needs_rebuild);
        let ok = state(r#", "timer": {"schemaVersion": 1}"#);
        assert!(!ok.timer_needs_rebuild);
        // The rest of the state survives in every case.
        assert_eq!(state(r#", "timer": {"runs": 5}"#).state.active_character.as_deref(), Some("Me"));
    }

    #[test]
    fn config_writing_keeps_hand_written_keys_and_refuses_malformed_files() {
        let d = TempDir::new();
        // A missing file is created.
        write_config_keys(&d.0, &[(&["modules", "actTimer", "enabled"], serde_json::json!(false))]).unwrap();
        assert!(!load_config(&d.0).act_timer.enabled);
        // Hand-written keys stay.
        std::fs::write(d.0.join(CONFIG_FILE), "{\"moveHotkey\": \"Alt\", \"mine\": [1]}").unwrap();
        write_config_keys(&d.0, &[(&["modules", "xpPenalty", "enabled"], serde_json::json!(false))]).unwrap();
        let text = std::fs::read_to_string(d.0.join(CONFIG_FILE)).unwrap();
        assert!(text.starts_with("{\n  \"moveHotkey\": \"Alt\",\n  \"mine\": ["), "{text}");
        let config = load_config(&d.0);
        assert!(!config.xp_penalty.enabled);
        assert_eq!(config.move_hotkey, MoveHotkey::parse("Alt").unwrap());
        assert!(!d.0.join(CONFIG_TMP_FILE).exists());
        // A malformed file is not overwritten.
        std::fs::write(d.0.join(CONFIG_FILE), "{ nope").unwrap();
        let err = write_config_keys(&d.0, &[(&["a"], serde_json::json!(1))]).unwrap_err();
        assert_eq!(err, CONFIG_MALFORMED_MESSAGE);
        assert_eq!(std::fs::read_to_string(d.0.join(CONFIG_FILE)).unwrap(), "{ nope");
    }

    #[test]
    fn config_with_path_bom_and_unknown_keys() {
        let d = TempDir::new();
        std::fs::create_dir_all(&d.0).unwrap();
        std::fs::write(
            d.0.join(CONFIG_FILE),
            "\u{feff}{\"clientLogPath\": \"E:\\\\Games\\\\Client.txt\", \"moveHotkey\": \"x\"}",
        )
        .unwrap();
        let config = load_config(&d.0);
        assert_eq!(config.client_log_path, Some(PathBuf::from(r"E:\Games\Client.txt")));
        // An invalid hotkey falls back to the default without losing the path.
        assert_eq!(config.move_hotkey, MoveHotkey::default());
    }

    #[test]
    fn config_move_hotkey() {
        let parse = |json: &str| Config::parse(json).unwrap().move_hotkey;
        assert_eq!(parse("{}"), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": "alt"}"#), MoveHotkey::parse("Alt").unwrap());
        assert_eq!(parse(r#"{"moveHotkey": "Ctrl+Alt"}"#), MoveHotkey::parse("ctrl+alt").unwrap());
        assert_eq!(parse(r#"{"moveHotkey": ""}"#), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": 5}"#), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": null}"#), MoveHotkey::default());
    }

    #[test]
    fn legacy_overlay_position_is_read_but_never_written() {
        let pos = |json: &str| serde_json::from_str::<SavedState>(json).unwrap().legacy_overlay_position;
        assert_eq!(pos("{}"), None);
        assert_eq!(pos(r#"{"overlayPosition": {"x": -10, "y": 300}}"#), Some(OverlayPosition { x: -10, y: 300 }));
        assert_eq!(pos(r#"{"overlayPosition": "nope"}"#), None);
        // A bad position keeps the rest of the state.
        let saved: SavedState =
            serde_json::from_str(r#"{"overlayPosition": [1], "state": {"activeCharacter": "Me"}}"#).unwrap();
        assert_eq!(saved.state.active_character.as_deref(), Some("Me"));
        // Never written back, even when it was read.
        let saved: SavedState = serde_json::from_str(r#"{"overlayPosition": {"x": 1, "y": 2}}"#).unwrap();
        let json = serde_json::to_string(&saved).unwrap();
        assert!(!json.contains("overlayPosition"), "{json}");
    }

    #[test]
    fn module_positions_are_optional_and_lenient_per_module() {
        let at = |x, y| Some(OverlayPosition { x, y });
        let positions = |json: &str| serde_json::from_str::<SavedState>(json).unwrap().overlay_positions;
        assert!(positions("{}").is_empty());
        let p = positions(r#"{"overlayPositions": {"xpPenalty": {"x": 10, "y": 20}, "actTimer": {"x": -5, "y": 74}}}"#);
        assert_eq!((p.xp_penalty, p.act_timer), (at(10, 20), at(-5, 74)));
        assert_eq!(p.get(ModuleId::XpPenalty), at(10, 20));
        assert_eq!(p.get(ModuleId::ActTimer), at(-5, 74));
        // A bad entry only loses that Module's position.
        let p = positions(r#"{"overlayPositions": {"xpPenalty": "nope", "actTimer": {"x": 1, "y": 2}}}"#);
        assert_eq!((p.xp_penalty, p.act_timer), (None, at(1, 2)));
        // A bad block loses the positions, not the state.
        let saved: SavedState =
            serde_json::from_str(r#"{"overlayPositions": [1], "state": {"activeCharacter": "Me"}}"#).unwrap();
        assert!(saved.overlay_positions.is_empty());
        assert_eq!(saved.state.active_character.as_deref(), Some("Me"));
        // Nothing is written when no window was moved; only moved ones otherwise.
        assert!(!serde_json::to_string(&SavedState::default()).unwrap().contains("overlayPositions"));
        let mut only_timer = OverlayPositions::default();
        only_timer.set(ModuleId::ActTimer, OverlayPosition { x: 3, y: 4 });
        let json = serde_json::to_value(SavedState { overlay_positions: only_timer, ..SavedState::default() }).unwrap();
        assert_eq!(json["overlayPositions"], serde_json::json!({"actTimer": {"x": 3, "y": 4}}));
    }

    #[test]
    fn group_position_sits_next_to_the_module_positions_and_is_lenient() {
        let at = |x, y| Some(OverlayPosition { x, y });
        let positions = |json: &str| serde_json::from_str::<SavedState>(json).unwrap().overlay_positions;
        let p = positions(
            r#"{"overlayPositions": {"xpPenalty": {"x": 10, "y": 20}, "group": {"x": 1337, "y": 1970, "width": 812}}}"#,
        );
        assert_eq!(p.xp_penalty, at(10, 20));
        assert_eq!(p.group, Some(GroupPosition { x: 1337, y: 1970, width: Some(812) }));
        // Width optional or malformed: the corner is kept.
        let p = positions(r#"{"overlayPositions": {"group": {"x": 1, "y": 2}}}"#);
        assert_eq!(p.group, Some(GroupPosition { x: 1, y: 2, width: None }));
        let p = positions(r#"{"overlayPositions": {"group": {"x": 1, "y": 2, "width": -4}}}"#);
        assert_eq!(p.group, Some(GroupPosition { x: 1, y: 2, width: None }));
        // A malformed group entry loses only the group position.
        let p = positions(r#"{"overlayPositions": {"actTimer": {"x": 5, "y": 6}, "group": {"x": "a"}}}"#);
        assert_eq!((p.act_timer, p.group), (at(5, 6), None));
        // Written next to the Module positions; width only when known.
        let mut p = OverlayPositions::default();
        p.set_group_corner(OverlayPosition { x: 7, y: 8 });
        let json = serde_json::to_value(SavedState { overlay_positions: p, ..SavedState::default() }).unwrap();
        assert_eq!(json["overlayPositions"], serde_json::json!({"group": {"x": 7, "y": 8}}));
    }

    #[test]
    fn grouping_hands_over_positions_and_keeps_the_module_positions() {
        let at = |x, y| OverlayPosition { x, y };
        // The owner's kind of layout: Act Timer placed above XP Penalty.
        let mut p = OverlayPositions {
            xp_penalty: Some(at(1434, 2018)),
            act_timer: Some(at(1429, 1959)),
            group: None,
        };
        let before = p;
        // On: the group goes where the first enabled Module (in order) is.
        assert_eq!(p.group_hand_over(ModuleId::XpPenalty), Placement::Saved(at(1434, 2018)));
        assert_eq!(p.group_hand_over(ModuleId::ActTimer), Placement::Saved(at(1429, 1959)));
        // A Module never moved: its default place.
        let fresh = OverlayPositions::default();
        assert_eq!(fresh.group_hand_over(ModuleId::ActTimer), Placement::Default(ModuleId::ActTimer));
        // While grouped, only the group moves; its width survives a drag.
        p.group = Some(GroupPosition { x: 1434, y: 2018, width: Some(700) });
        p.set_group_corner(at(100, 200));
        assert_eq!(p.group, Some(GroupPosition { x: 100, y: 200, width: Some(700) }));
        // Off: each Module window goes back to its own, untouched position.
        assert_eq!((p.xp_penalty, p.act_timer), (before.xp_penalty, before.act_timer));
        assert_eq!(p.module_placement(ModuleId::XpPenalty), Placement::Saved(at(1434, 2018)));
        assert_eq!(p.module_placement(ModuleId::ActTimer), Placement::Saved(at(1429, 1959)));
        // The migration of spec 0002 ignores the group position.
        let only_group = OverlayPositions { group: p.group, ..OverlayPositions::default() };
        let migrated = only_group.migrated(Some(at(1, 1)), &[]).unwrap();
        assert_eq!((migrated.xp_penalty, migrated.group), (Some(at(1, 1)), p.group));
    }

    #[test]
    fn default_positions_stack_the_act_timer_below_the_xp_penalty_window() {
        assert_eq!(default_position(ModuleId::XpPenalty), (40.0, 40.0));
        assert_eq!(default_position(ModuleId::ActTimer), (40.0, 76.0));
        let at = |x, y| OverlayPosition { x, y };
        assert_eq!(at(100, 200).below(1.0), at(100, 236));
        assert_eq!(at(100, 200).below(1.5), at(100, 254));
        assert_eq!(at(100, 200).below(1.25), at(100, 245));
        assert_eq!(at(0, i32::MAX).below(2.0), at(0, i32::MAX));
    }

    #[test]
    fn single_window_position_migrates_to_both_module_windows() {
        let at = |x, y| OverlayPosition { x, y };
        let primary = monitor(0, 0, 3840, 2160, 1.5);
        let portrait = monitor(-2160, -605, 2160, 3840, 1.0);
        let monitors = [primary, portrait];
        let none = OverlayPositions::default();
        // The old position becomes the XP Penalty window's; the Act Timer
        // goes where its row was: 36 logical px lower at that monitor's scale.
        assert_eq!(
            none.migrated(Some(at(1337, 1970)), &monitors),
            Some(OverlayPositions { xp_penalty: Some(at(1337, 1970)), act_timer: Some(at(1337, 2024)), group: None })
        );
        assert_eq!(
            none.migrated(Some(at(-1000, 300)), &monitors),
            Some(OverlayPositions { xp_penalty: Some(at(-1000, 300)), act_timer: Some(at(-1000, 336)), group: None })
        );
        // Off every monitor: scale 1 (the windows then use their defaults anyway).
        assert_eq!(
            none.migrated(Some(at(9000, 100)), &monitors).unwrap().act_timer,
            Some(at(9000, 136))
        );
        // Nothing to migrate, or already migrated (the old key is ignored).
        assert_eq!(none.migrated(None, &monitors), None);
        let mut moved = OverlayPositions::default();
        moved.set(ModuleId::ActTimer, at(5, 5));
        assert_eq!(moved.migrated(Some(at(1337, 1970)), &monitors), None);
    }

    #[test]
    fn migrated_state_json_round_trip() {
        // An old state.json: after migration and a save only the new key is left.
        let mut saved = parse_state(r#"{"overlayPosition": {"x": 1337, "y": 1970}, "state": {"timer": {"schemaVersion": 1}}}"#);
        let monitors = [monitor(0, 0, 3840, 2160, 1.5)];
        saved.overlay_positions = saved
            .overlay_positions
            .migrated(saved.legacy_overlay_position, &monitors)
            .unwrap();
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(
            json["overlayPositions"],
            serde_json::json!({"xpPenalty": {"x": 1337, "y": 1970}, "actTimer": {"x": 1337, "y": 2024}})
        );
        assert!(json.get("overlayPosition").is_none());
        let reread = parse_state(&json.to_string());
        assert_eq!(reread.overlay_positions, saved.overlay_positions);
        assert_eq!(reread.overlay_positions.migrated(reread.legacy_overlay_position, &monitors), None);
    }

    fn monitor(x: i32, y: i32, width: u32, height: u32, scale: f64) -> MonitorRect {
        MonitorRect { x, y, width, height, scale }
    }

    #[test]
    fn overlay_position_placement() {
        let primary = monitor(0, 0, 2560, 1440, 1.0);
        let left = monitor(-1920, 200, 1920, 1080, 1.5);
        let monitors = [primary, left];
        let at = |x, y| OverlayPosition { x, y };

        assert_eq!(at(40, 40).place_on(&monitors), Some((at(40, 40), primary)));
        assert_eq!(at(-1000, 500).place_on(&monitors), Some((at(-1000, 500), left)));
        // Corner slightly off the monitor but the badge visible: clamped.
        assert_eq!(at(-6, -6).place_on(&monitors), Some((at(0, 0), primary)));
        // Off every monitor: a disconnected monitor, or the gap above `left`.
        assert_eq!(at(3000, 100).place_on(&monitors), None);
        assert_eq!(at(-1000, 0).place_on(&monitors), None);
        assert_eq!(at(i32::MAX, i32::MAX).place_on(&monitors), None);
        assert_eq!(at(40, 40).place_on(&[]), None);
    }

    #[test]
    fn state_round_trips_and_leaves_no_temp_file() {
        let d = TempDir::new();
        let state = reduce_at(
            State::default(),
            LogEvent::LevelUp {
                name: "Me".into(),
                class: "Monk".into(),
                level: 12,
            },
            Some(TimePoint {
                wall: Wall::parse_iso("2026-12-03T01:00:00").unwrap(),
                ticks: Some(5),
            }),
        );
        let saved = SavedState {
            state,
            log: Some(LogPosition {
                path: PathBuf::from(r"D:\x\Client.txt"),
                offset: 100,
                size: 120,
                opened_at: Some("2026-12-03T00:59:00".into()),
            }),
            overlay_positions: OverlayPositions {
                xp_penalty: Some(OverlayPosition { x: -300, y: 25 }),
                act_timer: Some(OverlayPosition { x: -300, y: 79 }),
                group: Some(GroupPosition { x: -320, y: 25, width: Some(700) }),
            },
            legacy_overlay_position: None,
            crafting_position: Some(OverlayPosition { x: -12, y: 34 }),
            timer_needs_rebuild: false,
        };
        save_state(&d.0, &saved).unwrap();
        // Overwriting an existing file works too.
        save_state(&d.0, &saved).unwrap();
        assert_eq!(load_state(&d.0), saved);
        assert!(!d.0.join(STATE_TMP_FILE).exists());
        let json = std::fs::read_to_string(d.0.join(STATE_FILE)).unwrap();
        assert!(json.contains("\"lastSeen\": \"2026-12-03T01:00:00\""));
        assert!(json.contains("\"openedAt\": \"2026-12-03T00:59:00\""));
        assert!(json.contains("\"schemaVersion\": 1"));
    }

    #[test]
    fn resume_offset_rules() {
        let path = Path::new(r"D:\x\Client.txt");
        let stored = LogPosition {
            path: path.to_path_buf(),
            offset: 100,
            size: 120,
            opened_at: Some("2026-12-03T10:00:00".into()),
        };
        let resume = |stored, path, len, opened_at| LogPosition::resume_offset(stored, path, len, opened_at);
        assert_eq!(resume(Some(&stored), path, 100, Some("2026-12-03T10:00:00")), 100);
        assert_eq!(resume(Some(&stored), path, 5000, Some("2026-12-03T10:00:00")), 100);
        // Shrunk below the offset: a new file, read it all.
        assert_eq!(resume(Some(&stored), path, 99, Some("2026-12-03T10:00:00")), 0);
        // Replaced and regrown past the offset: a different first line.
        assert_eq!(resume(Some(&stored), path, 5000, Some("2026-12-04T09:00:00")), 0);
        // First line unknown on either side: trust the offset (spec 0001).
        assert_eq!(resume(Some(&stored), path, 5000, None), 100);
        let old = LogPosition { opened_at: None, ..stored.clone() };
        assert_eq!(resume(Some(&old), path, 5000, Some("2026-12-04T09:00:00")), 100);
        // Another file, or nothing stored.
        assert_eq!(resume(Some(&stored), Path::new(r"E:\Client.txt"), 5000, None), 0);
        assert_eq!(resume(None, path, 5000, None), 0);
    }

    #[test]
    fn the_crafting_position_is_kept_and_read_leniently() {
        let pos = |json: &str| serde_json::from_str::<SavedState>(json).unwrap().crafting_position;
        assert_eq!(pos(r#"{"craftingPosition": {"x": -40, "y": 12}}"#), Some(OverlayPosition { x: -40, y: 12 }));
        assert_eq!(pos(r#"{"craftingPosition": "nope"}"#), None);
        assert_eq!(pos("{}"), None);
        assert!(!serde_json::to_string(&SavedState::default()).unwrap().contains("craftingPosition"));
        let saved = SavedState { crafting_position: Some(OverlayPosition { x: 5, y: 6 }), ..SavedState::default() };
        assert_eq!(serde_json::to_value(&saved).unwrap()["craftingPosition"], serde_json::json!({"x": 5, "y": 6}));
    }
}
