//! Persistence in `%APPDATA%\ExilesFriend\` (spec 0001, "Persistence").
//!
//! - `config.json`: user-editable, only read. Missing or malformed means
//!   defaults; nothing is ever created.
//! - `state.json`: written by the app, atomically (temp file + rename). Holds
//!   only derived state and the read position, never Client Log content
//!   (ADR 0002).

use crate::core::hotkey::MoveHotkey;
use crate::core::state::State;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const CONFIG_FILE: &str = "config.json";
const STATE_FILE: &str = "state.json";
const STATE_TMP_FILE: &str = "state.json.tmp";

/// `%APPDATA%\ExilesFriend`.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("ExilesFriend"))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Overrides Steam auto-detection of the Client Log.
    pub client_log_path: Option<PathBuf>,
    /// Modifiers that make the Overlay draggable while held, e.g.
    /// `"Ctrl+Shift"` (the default). Invalid values mean the default.
    #[serde(deserialize_with = "lenient_hotkey")]
    pub move_hotkey: MoveHotkey,
}

/// Never fails, so a bad `moveHotkey` does not discard the rest of the config.
fn lenient_hotkey<'de, D: serde::Deserializer<'de>>(d: D) -> Result<MoveHotkey, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().map(MoveHotkey::parse_or_default).unwrap_or_default())
}

/// The Overlay window's top-left corner in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayPosition {
    pub x: i32,
    pub y: i32,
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

/// Offset from the window's top-left corner to a point inside the badge's
/// start (the badge has a 6 px margin), which must be on a monitor.
const BADGE_ANCHOR: (i32, i32) = (24, 16);

impl OverlayPosition {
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
}

impl LogPosition {
    /// Where to start reading `path` of length `file_len`: the stored offset
    /// if it belongs to the same file and the file is at least that large;
    /// otherwise 0 (read the whole file once).
    pub fn resume_offset(stored: Option<&LogPosition>, path: &Path, file_len: u64) -> u64 {
        match stored {
            Some(p) if p.path == path && file_len >= p.offset => p.offset,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedState {
    pub state: State,
    pub log: Option<LogPosition>,
    /// Where the user last dragged the Overlay; `None` means the default.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_position"
    )]
    pub overlay_position: Option<OverlayPosition>,
}

/// A malformed position means the default position, not an empty state.
fn lenient_position<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<OverlayPosition>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// Reads `config.json`; a missing or malformed file yields the defaults.
pub fn load_config(dir: &Path) -> Config {
    load_json(&dir.join(CONFIG_FILE)).unwrap_or_default()
}

/// Reads `state.json`; a missing or malformed file yields an empty state.
pub fn load_state(dir: &Path) -> SavedState {
    load_json(&dir.join(STATE_FILE)).unwrap_or_default()
}

fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            eprintln!("exiles-friend: cannot read {}: {e}", path.display());
            return None;
        }
    };
    // Tolerate a UTF-8 BOM (Notepad may add one).
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("exiles-friend: ignoring malformed {}: {e}", path.display());
            None
        }
    }
}

/// Writes `state.json` atomically: a temp file in the same folder, then a
/// rename over the old file. Creates the folder if needed.
pub fn save_state(dir: &Path, saved: &SavedState) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(saved).map_err(io::Error::other)?;
    let tmp = dir.join(STATE_TMP_FILE);
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, dir.join(STATE_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::parser::LogEvent;
    use crate::core::state::reduce_at;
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
        assert_eq!(load_config(&d.0), Config::default());
        assert_eq!(load_state(&d.0), SavedState::default());
        assert!(!d.0.exists());
    }

    #[test]
    fn malformed_files_give_defaults() {
        let d = TempDir::new();
        std::fs::create_dir_all(&d.0).unwrap();
        std::fs::write(d.0.join(CONFIG_FILE), "{ nope").unwrap();
        std::fs::write(d.0.join(STATE_FILE), "[1, 2]").unwrap();
        assert_eq!(load_config(&d.0), Config::default());
        assert_eq!(load_state(&d.0), SavedState::default());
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
        let parse = |json: &str| serde_json::from_str::<Config>(json).unwrap().move_hotkey;
        assert_eq!(parse("{}"), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": "alt"}"#), MoveHotkey::parse("Alt").unwrap());
        assert_eq!(parse(r#"{"moveHotkey": "Ctrl+Alt"}"#), MoveHotkey::parse("ctrl+alt").unwrap());
        assert_eq!(parse(r#"{"moveHotkey": ""}"#), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": 5}"#), MoveHotkey::default());
        assert_eq!(parse(r#"{"moveHotkey": null}"#), MoveHotkey::default());
    }

    #[test]
    fn overlay_position_is_optional_and_lenient() {
        let pos = |json: &str| serde_json::from_str::<SavedState>(json).unwrap().overlay_position;
        assert_eq!(pos("{}"), None);
        assert_eq!(pos(r#"{"overlayPosition": {"x": -10, "y": 300}}"#), Some(OverlayPosition { x: -10, y: 300 }));
        assert_eq!(pos(r#"{"overlayPosition": "nope"}"#), None);
        // A bad position keeps the rest of the state.
        let saved: SavedState =
            serde_json::from_str(r#"{"overlayPosition": [1], "state": {"activeCharacter": "Me"}}"#).unwrap();
        assert_eq!(saved.state.active_character.as_deref(), Some("Me"));
        // Nothing is written when there is no position.
        assert!(!serde_json::to_string(&SavedState::default()).unwrap().contains("overlayPosition"));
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
            Some("2026-12-03T01:00:00"),
        );
        let saved = SavedState {
            state,
            log: Some(LogPosition {
                path: PathBuf::from(r"D:\x\Client.txt"),
                offset: 100,
                size: 120,
            }),
            overlay_position: Some(OverlayPosition { x: -300, y: 25 }),
        };
        save_state(&d.0, &saved).unwrap();
        // Overwriting an existing file works too.
        save_state(&d.0, &saved).unwrap();
        assert_eq!(load_state(&d.0), saved);
        assert!(!d.0.join(STATE_TMP_FILE).exists());
        let json = std::fs::read_to_string(d.0.join(STATE_FILE)).unwrap();
        assert!(json.contains("\"lastSeen\": \"2026-12-03T01:00:00\""));
    }

    #[test]
    fn resume_offset_rules() {
        let path = Path::new(r"D:\x\Client.txt");
        let stored = LogPosition {
            path: path.to_path_buf(),
            offset: 100,
            size: 120,
        };
        assert_eq!(LogPosition::resume_offset(Some(&stored), path, 100), 100);
        assert_eq!(LogPosition::resume_offset(Some(&stored), path, 5000), 100);
        // Shrunk below the offset: a new file, read it all.
        assert_eq!(LogPosition::resume_offset(Some(&stored), path, 99), 0);
        // Another file, or nothing stored.
        assert_eq!(LogPosition::resume_offset(Some(&stored), Path::new(r"E:\Client.txt"), 5000), 0);
        assert_eq!(LogPosition::resume_offset(None, path, 5000), 0);
    }
}
