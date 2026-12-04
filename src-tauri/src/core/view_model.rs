//! The view model pushed to the web UI. Its camelCase JSON shape is the
//! contract with the UI (see `view_model_json_shape` test).

use super::recommended::recommended_level;
use super::state::State;
use super::xp::{safe_zone, xp_multiplier};
use serde::Serialize;

/// Shown while no Area has been seen yet.
pub const WAITING_MESSAGE: &str = "Waiting for Path of Exile 2";
/// Shown when the Client Log cannot be located.
pub const CLIENT_LOG_NOT_FOUND_MESSAGE: &str = "Client Log not found";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BadgeState {
    Neutral,
    Green,
    Yellow,
    Red,
}

impl BadgeState {
    /// Green = 100 %, yellow = 50 % to < 100 %, red < 50 %.
    pub fn for_multiplier(xp_multiplier: f64) -> Self {
        if xp_multiplier >= 1.0 {
            BadgeState::Green
        } else if xp_multiplier >= 0.5 {
            BadgeState::Yellow
        } else {
            BadgeState::Red
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SafeZone {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewModel {
    pub area_name: Option<String>,
    /// `None` in towns/hideouts.
    pub area_level: Option<u32>,
    /// `None` = unknown; the UI shows `Lvl ?`.
    pub character_level: Option<u32>,
    /// `None` in towns/hideouts.
    pub safe_zone: Option<SafeZone>,
    /// `0.01..=1.0`; `None` in towns/hideouts or when the level is unknown.
    pub xp_multiplier: Option<f64>,
    /// Set whenever the (non-town) Area has one, independent of the Character Level.
    pub recommended_level: Option<f64>,
    /// True only when the Character Level is known and below `recommended_level`.
    pub below_recommended: bool,
    /// Town or hideout.
    pub is_town: bool,
    pub state: BadgeState,
    /// When set, the UI shows only this text in the neutral state.
    pub message: Option<String>,
}

impl ViewModel {
    /// A neutral badge showing only `message` (e.g. "Client Log not found").
    pub fn message(message: &str) -> Self {
        ViewModel {
            area_name: None,
            area_level: None,
            character_level: None,
            safe_zone: None,
            xp_multiplier: None,
            recommended_level: None,
            below_recommended: false,
            is_town: false,
            state: BadgeState::Neutral,
            message: Some(message.to_string()),
        }
    }
}

/// Builds the view model for the Active Character in the current Area.
pub fn build_view_model(state: &State) -> ViewModel {
    let character_level = state.active_character().map(|c| c.level);
    let Some(area) = &state.current_area else {
        return ViewModel {
            character_level,
            ..ViewModel::message(WAITING_MESSAGE)
        };
    };

    let area_name = Some(area.area_name.clone().unwrap_or_else(|| area.area_id.clone()));

    if area.is_town_or_hideout() {
        return ViewModel {
            area_name,
            area_level: None,
            character_level,
            safe_zone: None,
            xp_multiplier: None,
            recommended_level: None,
            below_recommended: false,
            is_town: true,
            state: BadgeState::Neutral,
            message: None,
        };
    }

    let (min, max) = safe_zone(area.area_level);
    let xp = character_level.map(|l| xp_multiplier(l, area.area_level));
    let recommended = recommended_level(&area.area_id);
    let below_recommended = recommended
        .zip(character_level)
        .is_some_and(|(rec, l)| f64::from(l) < rec);

    ViewModel {
        area_name,
        area_level: Some(area.area_level),
        character_level,
        safe_zone: Some(SafeZone { min, max }),
        xp_multiplier: xp,
        recommended_level: recommended,
        below_recommended,
        is_town: false,
        state: xp.map_or(BadgeState::Neutral, BadgeState::for_multiplier),
        message: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::parser::LogEvent;
    use crate::core::state::{reduce, set_active_character};
    use serde_json::json;

    fn level_up(name: &str, level: u32) -> LogEvent {
        LogEvent::LevelUp {
            name: name.into(),
            class: "Sorceress".into(),
            level,
        }
    }

    fn area(level: u32, id: &str) -> LogEvent {
        LogEvent::AreaGenerated {
            area_level: level,
            area_id: id.into(),
        }
    }

    fn named(name: &str) -> LogEvent {
        LogEvent::AreaNamed {
            area_name: name.into(),
        }
    }

    fn vm(events: impl IntoIterator<Item = LogEvent>) -> ViewModel {
        build_view_model(&events.into_iter().fold(State::default(), reduce))
    }

    fn to_json(vm: &ViewModel) -> serde_json::Value {
        serde_json::to_value(vm).unwrap()
    }

    #[test]
    fn view_model_json_shape() {
        let v = vm([
            level_up("Me", 6),
            area(7, "G1_7"),
            named("Cemetery of the Eternals"),
        ]);
        assert_eq!(
            to_json(&v),
            json!({
                "areaName": "Cemetery of the Eternals",
                "areaLevel": 7,
                "characterLevel": 6,
                "safeZone": {"min": 4, "max": 10},
                "xpMultiplier": 1.0,
                "recommendedLevel": 5.0,
                "belowRecommended": false,
                "isTown": false,
                "state": "green",
                "message": null
            })
        );
    }

    #[test]
    fn recommended_level_below_it() {
        let v = vm([level_up("Me", 4), area(7, "G1_7")]);
        assert_eq!(v.recommended_level, Some(5.0));
        assert!(v.below_recommended);
        assert_eq!(to_json(&v)["recommendedLevel"], json!(5.0));
        assert_eq!(to_json(&v)["belowRecommended"], json!(true));
    }

    #[test]
    fn recommended_level_fractional() {
        let v = vm([level_up("Me", 15), area(16, "G2_10_2")]);
        assert_eq!(to_json(&v)["recommendedLevel"], json!(15.5));
        assert!(v.below_recommended);
    }

    #[test]
    fn recommended_level_kept_at_or_above_it() {
        for level in [5, 9] {
            let v = vm([level_up("Me", level), area(7, "G1_7")]);
            assert_eq!(v.recommended_level, Some(5.0));
            assert!(!v.below_recommended);
        }
    }

    #[test]
    fn recommended_level_kept_when_level_unknown() {
        let v = vm([area(7, "G1_7")]);
        assert_eq!(v.recommended_level, Some(5.0));
        assert!(!v.below_recommended);
    }

    #[test]
    fn no_recommended_level_for_unlisted_area() {
        let v = vm([level_up("Me", 6), area(7, "X")]);
        assert_eq!(v.recommended_level, None);
        assert!(!v.below_recommended);
    }

    #[test]
    fn area_id_is_fallback_area_name() {
        let v = vm([level_up("Me", 6), area(7, "G1_7")]);
        assert_eq!(v.area_name.as_deref(), Some("G1_7"));
    }

    #[test]
    fn yellow_and_red_states() {
        // 10 in Area Level 15: 66.0 %.
        assert_eq!(vm([level_up("Me", 10), area(15, "X")]).state, BadgeState::Yellow);
        // 20 in Area Level 12: 34.3 %.
        assert_eq!(vm([level_up("Me", 20), area(12, "X")]).state, BadgeState::Red);
    }

    #[test]
    fn state_thresholds() {
        assert_eq!(BadgeState::for_multiplier(1.0), BadgeState::Green);
        assert_eq!(BadgeState::for_multiplier(0.999), BadgeState::Yellow);
        assert_eq!(BadgeState::for_multiplier(0.5), BadgeState::Yellow);
        assert_eq!(BadgeState::for_multiplier(0.499), BadgeState::Red);
        assert_eq!(BadgeState::for_multiplier(0.01), BadgeState::Red);
    }

    #[test]
    fn unknown_level_is_neutral() {
        let v = vm([area(7, "G1_7"), named("Cemetery of the Eternals")]);
        assert_eq!(
            to_json(&v),
            json!({
                "areaName": "Cemetery of the Eternals",
                "areaLevel": 7,
                "characterLevel": null,
                "safeZone": {"min": 4, "max": 10},
                "xpMultiplier": null,
                "recommendedLevel": 5.0,
                "belowRecommended": false,
                "isTown": false,
                "state": "neutral",
                "message": null
            })
        );
    }

    #[test]
    fn town_is_neutral_without_area_details() {
        let v = vm([level_up("Me", 6), area(15, "G1_town"), named("Clearfell Encampment")]);
        assert_eq!(
            to_json(&v),
            json!({
                "areaName": "Clearfell Encampment",
                "areaLevel": null,
                "characterLevel": 6,
                "safeZone": null,
                "xpMultiplier": null,
                "recommendedLevel": null,
                "belowRecommended": false,
                "isTown": true,
                "state": "neutral",
                "message": null
            })
        );
    }

    #[test]
    fn hideout_is_neutral() {
        let v = vm([level_up("Me", 6), area(65, "HideoutArcaneIsle")]);
        assert!(v.is_town);
        assert_eq!(v.state, BadgeState::Neutral);
        assert_eq!(v.area_name.as_deref(), Some("HideoutArcaneIsle"));
    }

    #[test]
    fn no_area_yet_shows_waiting_message() {
        let v = build_view_model(&State::default());
        assert_eq!(v.state, BadgeState::Neutral);
        assert_eq!(v.message.as_deref(), Some(WAITING_MESSAGE));
        assert_eq!(v.area_name, None);
    }

    #[test]
    fn client_log_not_found_message() {
        assert_eq!(
            to_json(&ViewModel::message(CLIENT_LOG_NOT_FOUND_MESSAGE)),
            json!({
                "areaName": null,
                "areaLevel": null,
                "characterLevel": null,
                "safeZone": null,
                "xpMultiplier": null,
                "recommendedLevel": null,
                "belowRecommended": false,
                "isTown": false,
                "state": "neutral",
                "message": "Client Log not found"
            })
        );
    }

    #[test]
    fn uses_active_character_not_party_member() {
        let s = [level_up("Me", 7), level_up("Friend", 30), area(7, "G1_7")]
            .into_iter()
            .fold(State::default(), reduce);
        assert_eq!(build_view_model(&s).character_level, Some(7));
        let s = set_active_character(s, "Friend");
        let v = build_view_model(&s);
        assert_eq!(v.character_level, Some(30));
        assert_eq!(v.state, BadgeState::Red);
    }
}
