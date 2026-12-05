//! Derived game state and its reducer (spec 0001, "Active Character and
//! Character Level", "Towns and hideouts"; spec 0002 for the timer part).
//!
//! The state is serde-serializable so it can be persisted to `state.json`.
//! It holds only derived data, never raw Client Log content.

use super::parser::LogEvent;
use super::timer::{self, TimePoint, TimerState};
use serde::{Deserialize, Serialize};

/// A Character known from the Client Log. Identified by its name (unique in
/// PoE2); the class is stored for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub name: String,
    pub class: String,
    /// Character Level: from the latest level-up line, or a manual override.
    pub level: u32,
    /// Local timestamp (`YYYY-MM-DDTHH:MM:SS`) of the latest level-up line
    /// naming this Character, if known. Set by [`reduce_at`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

/// The Area the Character is currently in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentArea {
    pub area_id: String,
    pub area_level: u32,
    /// Unknown until the scene line following the Area line.
    pub area_name: Option<String>,
}

impl CurrentArea {
    pub fn is_town_or_hideout(&self) -> bool {
        is_town_or_hideout(&self.area_id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    /// All Characters seen in level-up lines (including party members), in
    /// order of first appearance.
    pub characters: Vec<Character>,
    /// Name of the Active Character, if any.
    pub active_character: Option<String>,
    pub current_area: Option<CurrentArea>,
    /// The Act Timer (spec 0002). A malformed block reads as the default;
    /// `persist::load_state` detects that and triggers a rebuild.
    #[serde(deserialize_with = "lenient_timer")]
    pub timer: TimerState,
}

fn lenient_timer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<TimerState, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl State {
    pub fn character(&self, name: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.name == name)
    }

    fn character_mut(&mut self, name: &str) -> Option<&mut Character> {
        self.characters.iter_mut().find(|c| c.name == name)
    }

    pub fn active_character(&self) -> Option<&Character> {
        self.active_character
            .as_deref()
            .and_then(|name| self.character(name))
    }

    /// All known Characters, most recently seen first (tray menu). Characters
    /// without a "last seen" time come last; ties keep the most recently
    /// added Character first.
    pub fn characters_by_recency(&self) -> Vec<&Character> {
        let mut list: Vec<&Character> = self.characters.iter().rev().collect();
        // Stable sort: equal keys keep the reversed (newest first) order.
        // `None < Some(_)`, so sorting by descending key puts `None` last.
        list.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
        list
    }
}

/// Applies one Client Log event to the XP Penalty part of the state.
///
/// - Every level-up updates the stored level (and class) of the Character it
///   names, adding the Character if unknown.
/// - If no Active Character is set, the levelling Character becomes it.
///   Otherwise the Active Character is left unchanged, so party members'
///   level-ups never hijack it (the timer's Run binding is the one
///   exception, see [`reduce_at`]).
/// - A new Area clears the Area Name until the next scene line.
pub fn reduce(mut state: State, event: LogEvent) -> State {
    match event {
        LogEvent::AreaGenerated {
            area_level,
            area_id,
            ..
        } => {
            state.current_area = Some(CurrentArea {
                area_id,
                area_level,
                area_name: None,
            });
        }
        LogEvent::AreaNamed { area_name } => {
            if let Some(area) = state.current_area.as_mut() {
                area.area_name = Some(area_name);
            }
        }
        LogEvent::LevelUp { name, class, level } => {
            if state.active_character.is_none() {
                state.active_character = Some(name.clone());
            }
            match state.character_mut(&name) {
                Some(c) => {
                    c.class = class;
                    c.level = level;
                }
                None => state.characters.push(Character {
                    name,
                    class,
                    level,
                    last_seen: None,
                }),
            }
        }
        LogEvent::ClientStarted
        | LogEvent::LoginConnecting
        | LogEvent::GameClosing
        | LogEvent::NewCharacterGreeting
        | LogEvent::LineSeen => {}
    }
    state
}

/// Like [`reduce`], plus what needs the line's time point `at`: the "last
/// seen" time of the Character a level-up names, and the Act Timer. Times
/// come from the log, not the clock, so the reducer stays pure. The app
/// feeds lines through [`reduce_batch`]; this single-event form is for tests.
#[cfg(test)]
pub fn reduce_at(state: State, event: LogEvent, at: Option<TimePoint>) -> State {
    reduce_at_inner(state, event, at).0
}

/// [`reduce_at`], also returning whether the event bound a Run.
fn reduce_at_inner(state: State, event: LogEvent, at: Option<TimePoint>) -> (State, bool) {
    let name = match &event {
        LogEvent::LevelUp { name, .. } => Some(name.clone()),
        _ => None,
    };
    let mut state = reduce(state, event.clone());
    if let (Some(name), Some(at)) = (name, at) {
        if let Some(c) = state.character_mut(&name) {
            c.last_seen = Some(at.wall.to_iso());
        }
    }
    let bound = match at {
        Some(t) => timer::on_log_event(&mut state, &event, t),
        None => false,
    };
    (state, bound)
}

/// Applies a batch of events read together (e.g. the whole Client Log on first
/// start), each with its line's time point, via [`reduce_at`].
///
/// If no Active Character was set before the batch and no Run was bound in
/// it, the Character named in the batch's *last* level-up becomes it (spec:
/// "the Character named in the most recent level-up line"), not the first
/// one, which on a full replay would be the oldest Character in the log. If a
/// Run was bound, the latest binding's Character stands.
pub fn reduce_batch(
    state: State,
    events: impl IntoIterator<Item = (LogEvent, Option<TimePoint>)>,
) -> State {
    let had_active = state.active_character.is_some();
    let mut last_level_up = None;
    let mut any_bound = false;
    let mut state = state;
    for (event, at) in events {
        if let LogEvent::LevelUp { name, .. } = &event {
            last_level_up = Some(name.clone());
        }
        let (next, bound) = reduce_at_inner(state, event, at);
        state = next;
        any_bound |= bound;
    }
    if !had_active && !any_bound {
        if let Some(name) = last_level_up {
            state.active_character = Some(name);
        }
    }
    state
}

/// Manually overrides the Active Character's Character Level (Settings).
/// Later level-up lines overwrite it again. No-op without an Active Character.
pub fn override_level(mut state: State, level: u32) -> State {
    if let Some(name) = state.active_character.clone() {
        if let Some(c) = state.character_mut(&name) {
            c.level = level;
        }
    }
    state
}

/// Towns (`G<digits>_town`) and hideouts (Area ID starting with `Hideout`).
pub fn is_town_or_hideout(area_id: &str) -> bool {
    if area_id.starts_with("Hideout") {
        return true;
    }
    area_id
        .strip_prefix('G')
        .and_then(|rest| rest.strip_suffix("_town"))
        .is_some_and(|act| !act.is_empty() && act.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::timer::{apply_user_event, UserAction, UserEvent, Wall};

    fn level_up(name: &str, class: &str, level: u32) -> LogEvent {
        LogEvent::LevelUp {
            name: name.into(),
            class: class.into(),
            level,
        }
    }

    fn area(level: u32, id: &str) -> LogEvent {
        LogEvent::AreaGenerated {
            area_level: level,
            area_id: id.into(),
            seed: None,
        }
    }

    fn named(name: &str) -> LogEvent {
        LogEvent::AreaNamed {
            area_name: name.into(),
        }
    }

    fn at(iso: &str) -> Option<TimePoint> {
        Some(TimePoint {
            wall: Wall::parse_iso(iso).unwrap(),
            ticks: None,
        })
    }

    fn apply(events: impl IntoIterator<Item = LogEvent>) -> State {
        events.into_iter().fold(State::default(), reduce)
    }

    /// Selecting the Active Character (tray or Settings) is a user event.
    fn select(state: State, name: &str) -> State {
        apply_user_event(
            state,
            UserEvent {
                action: UserAction::SelectCharacter { name: name.into() },
                at: at("2026-12-03T12:00:00").unwrap(),
                log_offset: 0,
            },
        )
    }

    #[test]
    fn first_level_up_sets_active_character() {
        let s = apply([level_up("Me", "Sorceress", 2)]);
        assert_eq!(s.active_character.as_deref(), Some("Me"));
        assert_eq!(s.active_character().unwrap().level, 2);
    }

    #[test]
    fn party_member_level_up_does_not_switch_active_character() {
        let s = apply([
            level_up("Me", "Sorceress", 7),
            level_up("Friend", "Warrior", 12),
        ]);
        assert_eq!(s.active_character.as_deref(), Some("Me"));
        assert_eq!(s.active_character().unwrap().level, 7);
        // ...but the party member's level is still stored.
        assert_eq!(s.character("Friend").unwrap().level, 12);
        assert_eq!(s.characters.len(), 2);
    }

    #[test]
    fn level_up_updates_existing_character() {
        let s = apply([level_up("Me", "Sorceress", 7), level_up("Me", "Sorceress", 8)]);
        assert_eq!(s.characters.len(), 1);
        assert_eq!(s.active_character().unwrap().level, 8);
    }

    #[test]
    fn select_character_switches_only_to_known_characters() {
        let s = apply([level_up("Me", "Sorceress", 7), level_up("Alt", "Monk", 30)]);
        let s = select(s, "Alt");
        assert_eq!(s.active_character.as_deref(), Some("Alt"));
        let s = select(s, "Nobody");
        assert_eq!(s.active_character.as_deref(), Some("Alt"));
        // Afterwards, other level-ups still do not switch it.
        let s = reduce(s, level_up("Me", "Sorceress", 8));
        assert_eq!(s.active_character.as_deref(), Some("Alt"));
    }

    #[test]
    fn override_level_is_overwritten_by_later_level_up() {
        let s = apply([level_up("Me", "Sorceress", 7)]);
        let s = override_level(s, 20);
        assert_eq!(s.active_character().unwrap().level, 20);
        let s = reduce(s, level_up("Me", "Sorceress", 8));
        assert_eq!(s.active_character().unwrap().level, 8);
    }

    #[test]
    fn override_level_without_active_character_is_noop() {
        assert_eq!(override_level(State::default(), 5), State::default());
    }

    #[test]
    fn area_then_name() {
        let s = apply([area(1, "G1_1"), named("The Riverbank")]);
        let a = s.current_area.unwrap();
        assert_eq!(a.area_id, "G1_1");
        assert_eq!(a.area_level, 1);
        assert_eq!(a.area_name.as_deref(), Some("The Riverbank"));
    }

    #[test]
    fn new_area_clears_area_name() {
        let s = apply([area(1, "G1_1"), named("The Riverbank"), area(2, "G1_2")]);
        let a = s.current_area.unwrap();
        assert_eq!(a.area_id, "G1_2");
        assert_eq!(a.area_name, None);
    }

    #[test]
    fn area_name_without_area_is_ignored() {
        assert_eq!(apply([named("The Riverbank")]), State::default());
    }

    #[test]
    fn same_area_id_with_different_area_levels() {
        let s = apply([area(21, "G2_6"), area(26, "G2_6")]);
        assert_eq!(s.current_area.unwrap().area_level, 26);
    }

    #[test]
    fn town_and_hideout_detection() {
        for id in ["G1_town", "G2_town", "G10_town", "HideoutArcaneIsle", "Hideout"] {
            assert!(is_town_or_hideout(id), "{id}");
        }
        for id in ["G1_1", "G_town", "Gx_town", "G1_town2", "Abyss_Hub", "Sanctum_1", "MyHideout"] {
            assert!(!is_town_or_hideout(id), "{id}");
        }
    }

    #[test]
    fn state_round_trips_through_json() {
        let s = apply([
            level_up("Jörmüngänd", "Sorceress", 7),
            level_up("Friend", "Warrior", 12),
            area(7, "G1_7"),
            named("Cemetery of the Eternals"),
        ]);
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"activeCharacter\":\"Jörmüngänd\""));
        let back: State = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn reduce_at_records_last_seen_of_the_levelling_character() {
        let s = reduce_at(State::default(), level_up("Me", "Sorceress", 2), at("2026-12-03T01:00:00"));
        let s = reduce_at(s, level_up("Friend", "Warrior", 9), at("2026-12-03T02:00:00"));
        let s = reduce_at(s, area(3, "G1_3"), at("2026-12-03T03:00:00"));
        assert_eq!(s.character("Me").unwrap().last_seen.as_deref(), Some("2026-12-03T01:00:00"));
        assert_eq!(s.character("Friend").unwrap().last_seen.as_deref(), Some("2026-12-03T02:00:00"));
        // Without a timestamp the previous one is kept.
        let s = reduce_at(s, level_up("Me", "Sorceress", 3), None);
        let me = s.character("Me").unwrap();
        assert_eq!((me.level, me.last_seen.as_deref()), (3, Some("2026-12-03T01:00:00")));
    }

    #[test]
    fn batch_without_active_character_picks_most_recent_level_up() {
        let s = reduce_batch(
            State::default(),
            [
                (level_up("Old", "Monk", 40), None),
                (level_up("Newest", "Witch", 5), None),
                (area(5, "G1_5"), None),
            ],
        );
        assert_eq!(s.active_character.as_deref(), Some("Newest"));
        assert_eq!(s.characters.len(), 2);
    }

    #[test]
    fn batch_with_a_binding_keeps_the_bound_character_active() {
        let g1_1 = LogEvent::AreaGenerated {
            area_level: 1,
            area_id: "G1_1".into(),
            seed: Some(5),
        };
        let s = reduce_batch(
            State::default(),
            [
                (g1_1, at("2026-12-03T10:00:00")),
                (LogEvent::NewCharacterGreeting, at("2026-12-03T10:00:10")),
                (level_up("Newbie", "Witch", 2), at("2026-12-03T10:01:00")),
                (level_up("Friend", "Warrior", 30), at("2026-12-03T10:02:00")),
            ],
        );
        assert_eq!(s.active_character.as_deref(), Some("Newbie"));
    }

    #[test]
    fn batch_keeps_an_existing_active_character() {
        let s = apply([level_up("Me", "Sorceress", 7)]);
        let s = reduce_batch(s, [(level_up("Friend", "Warrior", 12), None)]);
        assert_eq!(s.active_character.as_deref(), Some("Me"));
    }

    #[test]
    fn characters_by_recency_puts_most_recently_seen_first() {
        let s = reduce_at(State::default(), level_up("A", "Monk", 10), at("2026-12-01T10:00:00"));
        let s = reduce_at(s, level_up("B", "Witch", 20), at("2026-12-03T10:00:00"));
        let s = reduce_at(s, level_up("C", "Ranger", 30), at("2026-12-02T10:00:00"));
        let s = reduce_at(s, level_up("D", "Mercenary", 1), None);
        let s = reduce_at(s, level_up("E", "Warrior", 2), None);
        let names: Vec<&str> = s.characters_by_recency().iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "A", "E", "D"]);
        // A later level-up moves a Character to the front.
        let s = reduce_at(s, level_up("A", "Monk", 11), at("2026-12-04T10:00:00"));
        assert_eq!(s.characters_by_recency()[0].name, "A");
    }

    #[test]
    fn missing_fields_deserialize_to_defaults() {
        let s: State = serde_json::from_str("{}").unwrap();
        assert_eq!(s, State::default());
    }

    #[test]
    fn malformed_timer_reads_as_default_and_keeps_the_rest() {
        let s: State = serde_json::from_str(r#"{"activeCharacter": "Me", "timer": {"runs": 5}}"#).unwrap();
        assert_eq!(s.active_character.as_deref(), Some("Me"));
        assert_eq!(s.timer, TimerState::default());
    }
}
