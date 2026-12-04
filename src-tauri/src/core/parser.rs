//! Client Log line parser.
//!
//! Each line has the shape
//! `YYYY/MM/DD HH:MM:SS <ticks> <hash> [LEVEL Client <pid>] <message>`.
//! Only the message part is matched. All lines that are not Area or
//! level-up lines are ignored (the Client Log contains private chat).

/// A game event derived from one Client Log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// A new Area was entered: `Generating level 12 area "G1_13_1" with seed ...`.
    AreaGenerated { area_level: u32, area_id: String },
    /// The current Area's display name: `[SCENE] Set Source [The Riverbank]`.
    AreaNamed { area_name: String },
    /// A Character (any, including party members) reached a new Character Level:
    /// `: Name (Class) is now level 7`.
    LevelUp {
        name: String,
        class: String,
        level: u32,
    },
}

/// Parses one Client Log line. Returns `None` for every line that is not one
/// of the recognised events.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    let message = message_part(line)?;
    parse_area_generated(message)
        .or_else(|| parse_area_named(message))
        .or_else(|| parse_level_up(message))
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
    let (area_id, _) = rest.split_once('"')?;
    if area_id.is_empty() {
        return None;
    }
    Some(LogEvent::AreaGenerated {
        area_level,
        area_id: area_id.to_string(),
    })
}

fn parse_area_named(message: &str) -> Option<LogEvent> {
    let name = message
        .strip_prefix("[SCENE] Set Source [")?
        .strip_suffix(']')?;
    if name.is_empty() || name == "(null)" || name == "(unknown)" {
        return None;
    }
    Some(LogEvent::AreaNamed {
        area_name: name.to_string(),
    })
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
    let ts = line.get(..19)?;
    let shape_ok = ts.bytes().enumerate().all(|(i, c)| match i {
        4 | 7 => c == b'/',
        10 => c == b' ',
        13 | 16 => c == b':',
        _ => c.is_ascii_digit(),
    });
    shape_ok.then(|| format!("{}-{}-{}T{}", &ts[0..4], &ts[5..7], &ts[8..10], &ts[11..19]))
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

    fn area(level: u32, id: &str) -> Option<LogEvent> {
        Some(LogEvent::AreaGenerated {
            area_level: level,
            area_id: id.to_string(),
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

    // Spec example lines.

    #[test]
    fn spec_example_area_generated() {
        let line = r#"2026/12/03 23:57:17 93259968 2caa22f9 [DEBUG Client 12972] Generating level 1 area "G1_1" with seed 2134652277"#;
        assert_eq!(parse_line(line), area(1, "G1_1"));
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
        assert_eq!(parse_line(line), area(65, "HideoutArcaneIsle"));
    }

    #[test]
    fn timestamp_is_parsed() {
        let line = "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level 7";
        assert_eq!(parse_timestamp(line).as_deref(), Some("2026-12-03T01:08:10"));
        assert_eq!(parse_timestamp("garbage"), None);
        assert_eq!(parse_timestamp("2026-12-03 01:08:10 x"), None);
        assert_eq!(parse_timestamp("2026/12/ä 01:08:10 xx"), None);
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
            "2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level x",
            r#"2026/12/03 01:08:10 11000000 abcdef01 [DEBUG Client 21056] Generating level x area "G1_1" with seed 1"#,
        ] {
            assert_eq!(parse_line(line), None, "line: {line:?}");
        }
    }
}
