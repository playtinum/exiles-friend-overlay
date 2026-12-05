//! Client Log line parser (spec 0001 "Lines to parse", spec 0002 "New lines
//! to parse").
//!
//! Each line has the shape
//! `YYYY/MM/DD HH:MM:SS <ticks> <hash> [LEVEL Client <pid>] <message>`,
//! except the client start line `YYYY/MM/DD HH:MM:SS ***** LOG FILE OPENING *****`.
//! Only the message part is matched, always anchored at its start, so chat
//! lines (`#Name: ...`, `@From Name: ...`, `Name: ...`) never match. All
//! other lines are ignored (the Client Log contains private chat).

use super::timer::{TimePoint, Wall};

/// A game event derived from one Client Log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// A new Area was entered: `Generating level 12 area "G1_13_1" with seed 42`.
    /// A missing or malformed seed still yields the Area, without a seed.
    AreaGenerated {
        area_level: u32,
        area_id: String,
        seed: Option<u64>,
    },
    /// The current Area's display name: `[SCENE] Set Source [The Riverbank]`.
    AreaNamed { area_name: String },
    /// A Character (any, including party members) reached a new Character Level:
    /// `: Name (Class) is now level 7`.
    LevelUp {
        name: String,
        class: String,
        level: u32,
    },
    /// `***** LOG FILE OPENING *****`: the game client started.
    ClientStarted,
    /// `Async connecting to <host>:<port>`: login server, at client start and
    /// after logging out to character select.
    LoginConnecting,
    /// `Closing game gracefully`.
    GameClosing,
    /// `Wounded Man: By the First Ones! You're alive!`: the first NPC line of
    /// a new Character's campaign.
    NewCharacterGreeting,
    /// Never parsed: stands for "some Client Log line was read at this time
    /// point" and only advances the timer's `lastLineAt` (see `live.rs`).
    LineSeen,
}

const LOG_FILE_OPENING: &str = " ***** LOG FILE OPENING *****";
const GREETING: &str = "Wounded Man: By the First Ones! You're alive!";

/// Parses one Client Log line. Returns `None` for every line that is not one
/// of the recognised events.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    if is_log_file_opening(line) {
        return Some(LogEvent::ClientStarted);
    }
    let message = message_part(line)?;
    if message.starts_with("Async connecting to ") {
        return Some(LogEvent::LoginConnecting);
    }
    if message == "Closing game gracefully" {
        return Some(LogEvent::GameClosing);
    }
    if message == GREETING {
        return Some(LogEvent::NewCharacterGreeting);
    }
    parse_area_generated(message)
        .or_else(|| parse_area_named(message))
        .or_else(|| parse_level_up(message))
}

fn is_log_file_opening(line: &str) -> bool {
    line.get(..19).and_then(Wall::parse_log).is_some() && line.get(19..) == Some(LOG_FILE_OPENING)
}

/// Strips the `... [LEVEL Client <pid>] ` prefix and trailing line endings.
/// The timestamp, ticks and hash contain no `[`, so the first `[...]` group
/// is the prefix's.
fn message_part(line: &str) -> Option<&str> {
    let line = line.trim_end_matches(['\r', '\n']);
    let open = line.find('[')?;
    let close = open + line[open..].find(']')?;
    let tag = &line[open + 1..close];
    if !tag.contains(" Client ") {
        return None;
    }
    line[close + 1..].strip_prefix(' ')
}

fn parse_area_generated(message: &str) -> Option<LogEvent> {
    let rest = message.strip_prefix("Generating level ")?;
    let (level, rest) = rest.split_once(' ')?;
    let area_level = parse_number(level)?;
    let rest = rest.strip_prefix("area \"")?;
    let (area_id, rest) = rest.split_once('"')?;
    if area_id.is_empty() {
        return None;
    }
    let seed = rest
        .strip_prefix(" with seed ")
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok());
    Some(LogEvent::AreaGenerated {
        area_level,
        area_id: area_id.to_string(),
        seed,
    })
}

fn parse_area_named(message: &str) -> Option<LogEvent> {
    let name = message
        .strip_prefix("[SCENE] Set Source [")?
        .strip_suffix(']')?;
    if name.is_empty() || name == "(null)" || name == "(unknown)" || is_world_map_scene(name) {
        return None;
    }
    Some(LogEvent::AreaNamed {
        area_name: name.to_string(),
    })
}

/// `Act <digits>` marks the world map / waypoint UI, not an Area.
fn is_world_map_scene(name: &str) -> bool {
    name.strip_prefix("Act ")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A real level-up message starts with `: ` directly after the log prefix.
/// Chat lines start with a channel marker and sender instead
/// (`@From Name: ...`, `#Name: ...`), so they never match even if their text
/// contains "is now level".
fn parse_level_up(message: &str) -> Option<LogEvent> {
    let rest = message.strip_prefix(": ")?;
    let (head, level) = rest.rsplit_once(" is now level ")?;
    let level = parse_number(level)?;
    let (name, class) = head.strip_suffix(')')?.rsplit_once(" (")?;
    if name.is_empty()
        || class.is_empty()
        || !class.chars().all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(LogEvent::LevelUp {
        name: name.to_string(),
        class: class.to_string(),
        level,
    })
}

/// The line's local timestamp (`YYYY/MM/DD HH:MM:SS`) as
/// `YYYY-MM-DDTHH:MM:SS` (local time, no offset; the Client Log has none).
pub fn parse_timestamp(line: &str) -> Option<String> {
    line.get(..19).and_then(Wall::parse_log).map(Wall::to_iso)
}

/// The line's time point: its wall time plus the `<ticks>` field (OS uptime
/// in ms) when the line has the full prefix shape
/// `<date> <time> <ticks> <hash> [`. `LOG FILE OPENING` lines have no ticks.
pub fn parse_time_point(line: &str) -> Option<TimePoint> {
    let wall = line.get(..19).and_then(Wall::parse_log)?;
    let ticks = line.get(19..).and_then(|rest| {
        let mut parts = rest.strip_prefix(' ')?.splitn(3, ' ');
        let ticks = parts.next()?;
        let hash = parts.next()?;
        let tail = parts.next()?;
        let shape_ok = !ticks.is_empty()
            && ticks.bytes().all(|b| b.is_ascii_digit())
            && !hash.is_empty()
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && tail.starts_with('[');
        if shape_ok {
            ticks.parse().ok()
        } else {
            None
        }
    });
    Some(TimePoint { wall, ticks })
}

fn parse_number(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(level: u32, id: &str, seed: Option<u64>) -> Option<LogEvent> {
        Some(LogEvent::AreaGenerated {
            area_level: level,
            area_id: id.to_string(),
            seed,
        })
    }

    fn named(name: &str) -> Option<LogEvent> {
        Some(LogEvent::AreaNamed {
            area_name: name.to_string(),
        })
    }

    fn level_up(name: &str, class: &str, level: u32) -> Option<LogEvent> {
        Some(LogEvent::LevelUp {
            name: name.to_string(),
            class: class.to_string(),
            level,
        })
    }

    // Spec 0001 example lines.

    #[test]
    fn spec_example_area_generated() {
        let line = r#"2026/12/03 23:57:17 93259968 2caa22f9 [DEBUG Client 12972] Generating level 1 area "G1_1" with seed 2134652277"#;
        assert_eq!(parse_line(line), area(1, "G1_1", Some(2134652277)));
    }

    #[test]
    fn spec_example_scene_null_is_ignored() {
        let line = "2026/12/03 23:57:17 93259890 7fbd1225 [INFO Client 12972] [SCENE] Set Source [(null)]";
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn spec_example_scene_name() {
        let line = "2026/12/03 23:57:17 93260312 7fbd1225 [INFO Client 12972] [SCENE] Set Source [The Riverbank]";
        assert_eq!(parse_line(line), named("The Riverbank"));
    }

    #[test]
    fn spec_example_level_up() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level 7";
        assert_eq!(parse_line(line), level_up("Testchar", "Sorceress", 7));
    }

    #[test]
    fn spec_example_hideout() {
        let line = r#"2026/12/03 23:46:36 92618828 2caa22f9 [DEBUG Client 11908] Generating level 65 area "HideoutArcaneIsle" with seed 1"#;
        assert_eq!(parse_line(line), area(65, "HideoutArcaneIsle", Some(1)));
    }

    #[test]
    fn timestamp_is_parsed() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level 7";
        assert_eq!(parse_timestamp(line).as_deref(), Some("2026-12-03T01:08:10"));
        assert_eq!(parse_timestamp("garbage"), None);
        assert_eq!(parse_timestamp("2026-12-03 01:08:10 x"), None);
        assert_eq!(parse_timestamp("2026/12/ä 01:08:10 xx"), None);
        assert_eq!(parse_timestamp("2026/13/03 01:08:10 x"), None);
    }

    // Spec 0002 example lines.

    const SPEC_0002_LINES: [&str; 14] = [
        "2026/12/03 10:00:00 ***** LOG FILE OPENING *****",
        "2026/12/03 10:00:05 5005000 4f3e4d2c [INFO Client 4242] Async connecting to login.example.net:20481",
        "2026/12/03 10:00:05 5005031 4f3e4ba1 [INFO Client 4242] Connected to login.example.net in 31ms.",
        "2026/12/03 10:00:29 5029000 2d8e64dd [DEBUG Client 4242] Got Instance Details from login server",
        "2026/12/03 10:00:29 5029110 2caa235a [DEBUG Client 4242] Client-Safe Instance ID = 123456789",
        r#"2026/12/03 10:00:30 5030000 2caa22f9 [DEBUG Client 4242] Generating level 1 area "G1_1" with seed 111"#,
        "2026/12/03 10:00:30 5030060 7fbd1225 [INFO Client 4242] [SCENE] Set Source [(null)]",
        "2026/12/03 10:00:30 5030060 7fbd1225 [INFO Client 4242] [SCENE] Set Source [The Riverbank]",
        "2026/12/03 10:00:32 5032100 4cba6a94 [INFO Client 4242] [LOADING SCREEN] (The Riverbank) Duration = 1.9 seconds",
        "2026/12/03 10:00:42 5042000 3ef23348 [INFO Client 4242] Wounded Man: By the First Ones! You're alive!",
        "2026/12/03 10:01:30 5090000 3ef23348 [INFO Client 4242] : Newbie (Witch) is now level 2",
        "2026/12/03 10:39:57 7397000 7fbd1225 [INFO Client 4242] [SCENE] Set Source [Act 1]",
        "2026/12/03 10:45:10 7710000 528852df [INFO Client 4242] [WINDOW] Lost focus",
        "2026/12/03 11:20:00 9800000 a1e41499 [INFO Client 4242] Closing game gracefully",
    ];

    #[test]
    fn spec_0002_example_lines() {
        let expected = [
            Some(LogEvent::ClientStarted),
            Some(LogEvent::LoginConnecting),
            None, // Connected to
            None, // Got Instance Details
            None, // Client-Safe Instance ID
            area(1, "G1_1", Some(111)),
            None, // (null)
            named("The Riverbank"),
            None, // LOADING SCREEN
            Some(LogEvent::NewCharacterGreeting),
            level_up("Newbie", "Witch", 2),
            None, // Act 1 = world map, not an Area
            None, // WINDOW
            Some(LogEvent::GameClosing),
        ];
        for (line, want) in SPEC_0002_LINES.iter().zip(expected) {
            assert_eq!(parse_line(line), want, "line: {line}");
        }
    }

    #[test]
    fn log_file_opening_has_no_ticks() {
        let tp = parse_time_point(SPEC_0002_LINES[0]).unwrap();
        assert_eq!(tp.wall.to_iso(), "2026-12-03T10:00:00");
        assert_eq!(tp.ticks, None);
        assert_eq!(parse_line("2026/12/03 10:00:00 ***** LOG FILE OPENING *****\r"), Some(LogEvent::ClientStarted));
        // Not at the start, or with a different text: not a client start.
        assert_eq!(parse_line("x 2026/12/03 10:00:00 ***** LOG FILE OPENING *****"), None);
        assert_eq!(parse_line("2026/12/03 10:00:00 ***** LOG FILE OPENING ***** x"), None);
    }

    #[test]
    fn time_point_with_ticks() {
        let tp = parse_time_point(SPEC_0002_LINES[1]).unwrap();
        assert_eq!(tp.wall.to_iso(), "2026-12-03T10:00:05");
        assert_eq!(tp.ticks, Some(5005000));
        assert_eq!(parse_time_point("garbage"), None);
        // A timestamp without the full prefix shape has no ticks.
        assert_eq!(parse_time_point("2026/12/03 10:00:05 12 zz [x").unwrap().ticks, None);
        assert_eq!(parse_time_point("2026/12/03 10:00:05 12 ab").unwrap().ticks, None);
    }

    #[test]
    fn world_map_scene_is_ignored_but_act_like_names_are_not() {
        let line = |name: &str| format!("2026/12/03 10:39:57 7397000 7fbd1225 [INFO Client 4242] [SCENE] Set Source [{name}]");
        assert_eq!(parse_line(&line("Act 1")), None);
        assert_eq!(parse_line(&line("Act 12")), None);
        assert_eq!(parse_line(&line("Act One")), named("Act One"));
        assert_eq!(parse_line(&line("Act ")), named("Act "));
    }

    #[test]
    fn area_seed_missing_or_malformed() {
        let line = |tail: &str| format!(r#"2026/12/03 10:00:30 5030000 2caa22f9 [DEBUG Client 4242] Generating level 1 area "G1_1"{tail}"#);
        assert_eq!(parse_line(&line("")), area(1, "G1_1", None));
        assert_eq!(parse_line(&line(" with seed x1")), area(1, "G1_1", None));
        assert_eq!(parse_line(&line(" with seed ")), area(1, "G1_1", None));
        assert_eq!(parse_line(&line(" with seed 99999999999999999999999")), area(1, "G1_1", None));
        assert_eq!(parse_line(&line(" with seed 7")), area(1, "G1_1", Some(7)));
    }

    #[test]
    fn chat_quoting_new_lines_is_ignored() {
        for message in [
            "#Someone: Closing game gracefully",
            "@From Someone: Async connecting to login.example.net:20481",
            "Someone: Wounded Man: By the First Ones! You're alive!",
            "#Someone: Wounded Man: By the First Ones! You're alive!",
            "%Someone: ***** LOG FILE OPENING *****",
            "Closing game gracefully now",
            "x Async connecting to host:1",
        ] {
            let line = format!("2026/12/03 10:00:42 5042000 3ef23348 [INFO Client 4242] {message}");
            assert_eq!(parse_line(&line), None, "{message}");
        }
    }

    // Further cases.

    #[test]
    fn scene_unknown_is_ignored() {
        let line = "2026/12/03 23:57:17 93259890 7fbd1225 [INFO Client 12972] [SCENE] Set Source [(unknown)]";
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn crlf_line_ending_is_tolerated() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level 7\r\n";
        assert_eq!(parse_line(line), level_up("Testchar", "Sorceress", 7));
    }

    #[test]
    fn area_name_with_apostrophe() {
        let line = "2026/12/03 23:57:17 93260312 7fbd1225 [INFO Client 12972] [SCENE] Set Source [Traitor's Passage]";
        assert_eq!(parse_line(line), named("Traitor's Passage"));
    }

    #[test]
    fn party_member_level_up_is_parsed() {
        let line = "2026/12/03 01:10:00 11000500 abcdef01 [INFO Client 21056] : PartyFriend (Warrior) is now level 12";
        assert_eq!(parse_line(line), level_up("PartyFriend", "Warrior", 12));
    }

    #[test]
    fn non_ascii_character_name() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Jörmüngänd_Ærø (Monk) is now level 42";
        assert_eq!(parse_line(line), level_up("Jörmüngänd_Ærø", "Monk", 42));
    }

    #[test]
    fn whisper_mentioning_level_up_is_ignored() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] @From Someone: Testchar (Sorceress) is now level 99";
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn local_chat_mentioning_level_up_is_ignored() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] #Someone: : Fake (Witch) is now level 50";
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn chat_area_line_is_ignored() {
        let line = r#"2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] #Someone: Generating level 80 area "G1_1" with seed 1"#;
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn unrelated_lines_are_ignored() {
        for line in [
            "",
            "garbage",
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] Connecting to instance server",
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : You have entered The Riverbank.",
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : You have played for 1 hour, 2 minutes, and 3 seconds.",
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level x",
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] [WINDOW] Gained focus",
            r#"2026/12/03 01:08:10 11000000 abcdef01 [DEBUG Client 21056] Generating level x area "G1_1" with seed 1"#,
        ] {
            assert_eq!(parse_line(line), None, "line: {line:?}");
        }
    }
}
