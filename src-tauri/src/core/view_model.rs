//! The view models pushed to the web UI: the Overlay's rows (one object per
//! Module, `null` when the Module is off) and the Settings window's model.
//! Their camelCase JSON shapes are the contract with the UI (see the
//! `*_json_shape` tests).

use super::config::ModuleId;
use super::layout::{Align, Direction, LayoutConfig};
use super::recommended::recommended_level;
use super::state::State;
use super::timer::{self, ActTime, Actions, PauseReason, TimerDisplay, TimerStatus, TimePoint};
use super::xp::{safe_zone, xp_multiplier};
use serde::Serialize;

/// What the Overlay shows: one row per enabled Module. Each Module window
/// receives only its own part (see [`OverlayViewModel::row`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayViewModel {
    pub xp_penalty: Option<XpPenaltyRow>,
    pub act_timer: Option<ActTimerRow>,
}

impl OverlayViewModel {
    /// One Module's part: the payload of the `view-model` event sent to
    /// that Module's window (`None` while the Module is off).
    pub fn row(&self, module: ModuleId) -> Option<ModuleRow> {
        match module {
            ModuleId::XpPenalty => self.xp_penalty.clone().map(ModuleRow::XpPenalty),
            ModuleId::ActTimer => self.act_timer.clone().map(ModuleRow::ActTimer),
        }
    }

    /// The Group window's content (spec 0003): the rows of the enabled
    /// Modules in group order, with the arrangement. The payload of the
    /// `view-model` event sent to the Group window.
    pub fn group(&self, layout: &LayoutConfig) -> GroupContent {
        GroupContent {
            direction: layout.direction,
            align: layout.align,
            rows: layout
                .order
                .iter()
                .filter_map(|&module| self.row(module).map(|row| GroupRow { module, row }))
                .collect(),
        }
    }
}

/// What the Group window shows: its rows in order, stacked or side by side.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupContent {
    pub direction: Direction,
    pub align: Align,
    /// Enabled Modules only, first = top (stacked) or left (side by side).
    pub rows: Vec<GroupRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupRow {
    pub module: ModuleId,
    /// As a Module window's `view-model` payload.
    pub row: ModuleRow,
}

/// What the Group window asks for once its event listeners are registered
/// (`get_overlay_window`), like [`OverlayWindowModel`] for a Module window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupWindowModel {
    /// As the `view-model` event.
    pub group: GroupContent,
    pub visible: bool,
    pub edit: bool,
    pub hold: Option<HoldKind>,
}

/// The answer of `get_overlay_window`: a Module window's or the Group
/// window's model (told apart by `module` versus `group`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum OverlayWindow {
    Module(OverlayWindowModel),
    Group(GroupWindowModel),
}

/// One Module's row, serialised as the bare row object.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ModuleRow {
    XpPenalty(XpPenaltyRow),
    ActTimer(ActTimerRow),
}

/// Hold feedback of the Act Timer's reset or finish hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HoldKind {
    Reset,
    Finish,
}

/// What a Module window asks for once its event listeners are registered
/// (`get_overlay_window`): which Module it shows and the current values of
/// everything its events carry. Events that arrive later win.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayWindowModel {
    pub module: ModuleId,
    /// As the `view-model` event.
    pub row: Option<ModuleRow>,
    /// As `overlay-visible`.
    pub visible: bool,
    /// As `edit-mode`.
    pub edit: bool,
    /// As `hotkey-hold`; only ever set for the Act Timer.
    pub hold: Option<HoldKind>,
}

/// The Act Timer row. While `status` is `running`, the UI adds the time
/// since it received the row to both values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActTimerRow {
    pub status: TimerStatus,
    pub pause_reason: Option<PauseReason>,
    pub act: Option<u32>,
    pub act_ms: u64,
    pub run_ms: u64,
}

impl From<&TimerDisplay> for ActTimerRow {
    fn from(d: &TimerDisplay) -> Self {
        ActTimerRow {
            status: d.status,
            pause_reason: d.pause_reason,
            act: d.act,
            act_ms: d.act_ms,
            run_ms: d.run_ms,
        }
    }
}

/// Builds the Overlay view model. `xp_message` replaces the XP Penalty row's
/// content (e.g. "Client Log not found").
pub fn build_overlay_view_model(
    state: &State,
    timer: &TimerDisplay,
    xp_enabled: bool,
    timer_enabled: bool,
    xp_message: Option<&str>,
) -> OverlayViewModel {
    OverlayViewModel {
        xp_penalty: xp_enabled.then(|| match xp_message {
            Some(m) => XpPenaltyRow::message(m),
            None => build_xp_penalty_row(state),
        }),
        act_timer: timer_enabled.then(|| ActTimerRow::from(timer)),
    }
}

// ---------------------------------------------------------------------------
// Settings window model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsModel {
    pub client_log_found: bool,
    pub config_error: Option<String>,
    /// Most recently seen first.
    pub characters: Vec<CharacterEntry>,
    pub active_character: Option<String>,
    pub layout: LayoutSettings,
    pub xp_penalty: ModuleSettings,
    pub act_timer: ActTimerSettings,
}

/// The Layout section (spec 0003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutSettings {
    pub grouped: bool,
    pub direction: Direction,
    pub align: Align,
    /// Every Module in group order, also the ones switched off.
    pub modules: Vec<LayoutModule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutModule {
    pub module: ModuleId,
    pub name: String,
    pub enabled: bool,
}

impl LayoutSettings {
    pub fn new(layout: &LayoutConfig, enabled: impl Fn(ModuleId) -> bool) -> Self {
        LayoutSettings {
            grouped: layout.grouped,
            direction: layout.direction,
            align: layout.align,
            modules: layout
                .order
                .iter()
                .map(|&module| LayoutModule { module, name: module.name().to_string(), enabled: enabled(module) })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterEntry {
    pub name: String,
    pub class: String,
    pub level: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSettings {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActTimerSettings {
    pub enabled: bool,
    pub hotkeys: HotkeyTexts,
    pub row: ActTimerRow,
    pub current_run: Option<CurrentRunEntry>,
    pub actions: Actions,
    /// All Runs, newest first.
    pub history: Vec<HistoryEntry>,
}

/// Effective hotkeys as text (`""` when disabled).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeyTexts {
    pub pause: String,
    pub reset: String,
    pub finish: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentRunEntry {
    pub run_id: String,
    /// `None` while unbound (`New Character`).
    pub character: Option<String>,
    pub class: Option<String>,
    pub acts: Vec<ActTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryStatus {
    Current,
    Unfinished,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub run_id: String,
    pub character: Option<String>,
    pub class: Option<String>,
    /// `YYYY-MM-DDTHH:MM:SS`.
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: HistoryStatus,
    pub acts: Vec<ActTime>,
    pub run_ms: u64,
}

/// Inputs of the Settings model that are not in [`State`].
pub struct SettingsInputs<'a> {
    pub client_log_found: bool,
    pub config_error: Option<&'a str>,
    pub xp_enabled: bool,
    pub timer_enabled: bool,
    pub hotkeys: HotkeyTexts,
    pub layout: LayoutSettings,
}

/// Builds the Settings model. `timer` is the display at `now` (see
/// [`timer::display`]); `now` is also used for the running Current Run in
/// the history (`None` = without the open interval).
pub fn build_settings_model(
    state: &State,
    timer: &TimerDisplay,
    now: Option<&TimePoint>,
    inputs: SettingsInputs<'_>,
) -> SettingsModel {
    let current_run = timer::current_run(state);
    let mut runs: Vec<&timer::Run> = state.timer.runs.iter().collect();
    // Newest first; stable for equal start times (later added first).
    runs.reverse();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    let history = runs
        .into_iter()
        .map(|run| {
            let is_current = current_run.is_some_and(|c| c.id == run.id);
            let (acts, run_ms) = if is_current {
                (timer.acts.clone(), timer.run_ms)
            } else {
                timer::run_times(state, run, now)
            };
            HistoryEntry {
                run_id: run.id.clone(),
                character: run.character.clone(),
                class: run.class.clone(),
                started_at: run.started_at.to_iso(),
                finished_at: run.finished.as_ref().map(|f| f.at.to_iso()),
                status: if is_current {
                    HistoryStatus::Current
                } else if run.is_finished() {
                    HistoryStatus::Finished
                } else {
                    HistoryStatus::Unfinished
                },
                acts,
                run_ms,
            }
        })
        .collect();
    SettingsModel {
        client_log_found: inputs.client_log_found,
        config_error: inputs.config_error.map(str::to_string),
        characters: state
            .characters_by_recency()
            .into_iter()
            .map(|c| CharacterEntry {
                name: c.name.clone(),
                class: c.class.clone(),
                level: c.level,
            })
            .collect(),
        active_character: state.active_character().map(|c| c.name.clone()),
        layout: inputs.layout,
        xp_penalty: ModuleSettings {
            enabled: inputs.xp_enabled,
        },
        act_timer: ActTimerSettings {
            enabled: inputs.timer_enabled,
            hotkeys: inputs.hotkeys,
            row: ActTimerRow::from(timer),
            current_run: current_run.map(|run| CurrentRunEntry {
                run_id: run.id.clone(),
                character: run.character.clone(),
                class: run.class.clone(),
                acts: timer.acts.clone(),
            }),
            actions: timer::available_actions(state),
            history,
        },
    }
}

// ---------------------------------------------------------------------------
// XP Penalty row
// ---------------------------------------------------------------------------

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
pub struct XpPenaltyRow {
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

impl XpPenaltyRow {
    /// A neutral badge showing only `message` (e.g. "Client Log not found").
    pub fn message(message: &str) -> Self {
        XpPenaltyRow {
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
pub fn build_xp_penalty_row(state: &State) -> XpPenaltyRow {
    let character_level = state.active_character().map(|c| c.level);
    let Some(area) = &state.current_area else {
        return XpPenaltyRow {
            character_level,
            ..XpPenaltyRow::message(WAITING_MESSAGE)
        };
    };

    let area_name = Some(area.area_name.clone().unwrap_or_else(|| area.area_id.clone()));

    if area.is_town_or_hideout() {
        return XpPenaltyRow {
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

    XpPenaltyRow {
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
    use crate::core::state::reduce;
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
            seed: None,
        }
    }

    fn named(name: &str) -> LogEvent {
        LogEvent::AreaNamed {
            area_name: name.into(),
        }
    }

    #[test]
    fn view_model_json_shape() {
        use crate::core::timer::{display, Wall};
        let state = [level_up("Me", 6), area(7, "G1_7"), named("Cemetery of the Eternals")]
            .into_iter()
            .fold(State::default(), reduce);
        let now = TimePoint { wall: Wall::parse_iso("2026-12-03T10:00:00").unwrap(), ticks: None };
        let d = display(&state, Some(&now), true);
        let v = serde_json::to_value(build_overlay_view_model(&state, &d, true, true, None)).unwrap();
        assert_eq!(
            v,
            json!({
                "xpPenalty": {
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
                },
                "actTimer": {
                    "status": "noRun",
                    "pauseReason": null,
                    "act": null,
                    "actMs": 0,
                    "runMs": 0
                }
            })
        );
        // A Module that is off is null; the message replaces the XP row.
        let v = serde_json::to_value(build_overlay_view_model(&state, &d, true, false, Some("Client Log not found"))).unwrap();
        assert_eq!(v["actTimer"], serde_json::Value::Null);
        assert_eq!(v["xpPenalty"]["message"], "Client Log not found");
        let v = serde_json::to_value(build_overlay_view_model(&state, &d, false, true, None)).unwrap();
        assert_eq!(v["xpPenalty"], serde_json::Value::Null);
    }

    #[test]
    fn each_module_window_gets_only_its_row() {
        use crate::core::timer::{display, Wall};
        let state = [level_up("Me", 6), area(7, "G1_7"), named("Cemetery of the Eternals")]
            .into_iter()
            .fold(State::default(), reduce);
        let now = TimePoint { wall: Wall::parse_iso("2026-12-03T10:00:00").unwrap(), ticks: None };
        let d = display(&state, Some(&now), true);
        let vm = build_overlay_view_model(&state, &d, true, true, None);
        let full = serde_json::to_value(&vm).unwrap();
        // The `view-model` payload of each window is exactly its part.
        assert_eq!(serde_json::to_value(vm.row(ModuleId::XpPenalty)).unwrap(), full["xpPenalty"]);
        assert_eq!(serde_json::to_value(vm.row(ModuleId::ActTimer)).unwrap(), full["actTimer"]);
        let off = build_overlay_view_model(&state, &d, false, true, None);
        assert_eq!(off.row(ModuleId::XpPenalty), None);

        let window = OverlayWindowModel {
            module: ModuleId::ActTimer,
            row: vm.row(ModuleId::ActTimer),
            visible: true,
            edit: false,
            hold: Some(HoldKind::Reset),
        };
        assert_eq!(
            serde_json::to_value(window).unwrap(),
            json!({
                "module": "actTimer",
                "row": {"status": "noRun", "pauseReason": null, "act": null, "actMs": 0, "runMs": 0},
                "visible": true,
                "edit": false,
                "hold": "reset"
            })
        );
        assert_eq!(serde_json::to_value(HoldKind::Finish).unwrap(), json!("finish"));
    }

    #[test]
    fn group_window_gets_the_enabled_rows_in_order() {
        use crate::core::layout::{Align, Direction};
        use crate::core::timer::{display, Wall};
        let state = [level_up("Me", 6), area(7, "G1_7"), named("Cemetery of the Eternals")]
            .into_iter()
            .fold(State::default(), reduce);
        let now = TimePoint { wall: Wall::parse_iso("2026-12-03T10:00:00").unwrap(), ticks: None };
        let d = display(&state, Some(&now), true);
        let vm = build_overlay_view_model(&state, &d, true, true, None);
        let full = serde_json::to_value(&vm).unwrap();
        let layout = LayoutConfig {
            grouped: true,
            direction: Direction::Horizontal,
            align: Align::Right,
            order: vec![ModuleId::ActTimer, ModuleId::XpPenalty],
        };
        assert_eq!(
            serde_json::to_value(vm.group(&layout)).unwrap(),
            json!({
                "direction": "horizontal",
                "align": "right",
                "rows": [
                    {"module": "actTimer", "row": full["actTimer"]},
                    {"module": "xpPenalty", "row": full["xpPenalty"]}
                ]
            })
        );
        // A Module that is off is simply absent; the group closes up.
        let off = build_overlay_view_model(&state, &d, true, false, None);
        let rows = serde_json::to_value(off.group(&layout)).unwrap()["rows"].clone();
        assert_eq!(rows, json!([{"module": "xpPenalty", "row": full["xpPenalty"]}]));
        assert!(build_overlay_view_model(&state, &d, false, false, None).group(&layout).rows.is_empty());

        // get_overlay_window: the Group window's model has `group`, a
        // Module window's has `module`.
        let window = OverlayWindow::Group(GroupWindowModel {
            group: off.group(&LayoutConfig::default()),
            visible: false,
            edit: true,
            hold: None,
        });
        let v = serde_json::to_value(window).unwrap();
        assert_eq!(v["group"]["direction"], "vertical");
        assert_eq!(v["group"]["align"], "left");
        assert_eq!((v["visible"].clone(), v["edit"].clone(), v["hold"].clone()), (json!(false), json!(true), json!(null)));
        assert!(v.get("module").is_none());
        let module = OverlayWindow::Module(OverlayWindowModel {
            module: ModuleId::XpPenalty,
            row: vm.row(ModuleId::XpPenalty),
            visible: true,
            edit: false,
            hold: None,
        });
        let v = serde_json::to_value(module).unwrap();
        assert_eq!(v["module"], "xpPenalty");
        assert!(v.get("group").is_none());
    }

    #[test]
    fn settings_model_json_shape() {
        use crate::core::timer::{display, Wall};
        let tp = |s: &str, ticks: u64| Some(TimePoint { wall: Wall::parse_iso(s).unwrap(), ticks: Some(ticks) });
        let state = crate::core::state::reduce_batch(
            State::default(),
            [
                (LogEvent::AreaGenerated { area_level: 1, area_id: "G1_1".into(), seed: Some(111) }, tp("2026-12-03T10:00:30", 30_000)),
                (LogEvent::NewCharacterGreeting, tp("2026-12-03T10:00:42", 42_000)),
                (LogEvent::LevelUp { name: "Newbie".into(), class: "Witch".into(), level: 2 }, tp("2026-12-03T10:01:30", 90_000)),
                (LogEvent::AreaGenerated { area_level: 13, area_id: "G2_1".into(), seed: Some(222) }, tp("2026-12-03T11:00:00", 3_600_000)),
            ],
        );
        let now = tp("2026-12-03T11:47:12", 3_600_000 + 2_832_000).unwrap();
        let d = display(&state, Some(&now), true);
        let model = build_settings_model(
            &state,
            &d,
            Some(&now),
            SettingsInputs {
                client_log_found: true,
                config_error: None,
                xp_enabled: true,
                timer_enabled: true,
                hotkeys: HotkeyTexts { pause: "Ctrl+Shift+P".into(), reset: "Ctrl+Shift+R".into(), finish: "Ctrl+Shift+F".into() },
                layout: LayoutSettings::new(&LayoutConfig::default(), |m| m == ModuleId::XpPenalty),
            },
        );
        let acts = json!([{"act": 1, "ms": 3570000}, {"act": 2, "ms": 2832000}]);
        assert_eq!(
            serde_json::to_value(model).unwrap(),
            json!({
                "clientLogFound": true,
                "configError": null,
                "characters": [{"name": "Newbie", "class": "Witch", "level": 2}],
                "activeCharacter": "Newbie",
                "layout": {
                    "grouped": false,
                    "direction": "vertical",
                    "align": "left",
                    "modules": [
                        {"module": "xpPenalty", "name": "XP Penalty", "enabled": true},
                        {"module": "actTimer", "name": "Act Timer", "enabled": false}
                    ]
                },
                "xpPenalty": {"enabled": true},
                "actTimer": {
                    "enabled": true,
                    "hotkeys": {"pause": "Ctrl+Shift+P", "reset": "Ctrl+Shift+R", "finish": "Ctrl+Shift+F"},
                    "row": {"status": "running", "pauseReason": null, "act": 2, "actMs": 2832000, "runMs": 6402000},
                    "currentRun": {"runId": "2026-12-03T10:00:30#111", "character": "Newbie", "class": "Witch", "acts": acts},
                    "actions": {"pause": true, "resume": false, "reset": true, "startRun": false, "finish": true, "undoFinish": false},
                    "history": [{
                        "runId": "2026-12-03T10:00:30#111",
                        "character": "Newbie",
                        "class": "Witch",
                        "startedAt": "2026-12-03T10:00:30",
                        "finishedAt": null,
                        "status": "current",
                        "acts": acts,
                        "runMs": 6402000
                    }]
                }
            })
        );
    }

    fn vm(events: impl IntoIterator<Item = LogEvent>) -> XpPenaltyRow {
        build_xp_penalty_row(&events.into_iter().fold(State::default(), reduce))
    }

    fn to_json(vm: &XpPenaltyRow) -> serde_json::Value {
        serde_json::to_value(vm).unwrap()
    }

    #[test]
    fn xp_penalty_row_json_shape() {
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
        let v = build_xp_penalty_row(&State::default());
        assert_eq!(v.state, BadgeState::Neutral);
        assert_eq!(v.message.as_deref(), Some(WAITING_MESSAGE));
        assert_eq!(v.area_name, None);
    }

    #[test]
    fn client_log_not_found_message() {
        assert_eq!(
            to_json(&XpPenaltyRow::message(CLIENT_LOG_NOT_FOUND_MESSAGE)),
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
        assert_eq!(build_xp_penalty_row(&s).character_level, Some(7));
        let s = State { active_character: Some("Friend".into()), ..s };
        let v = build_xp_penalty_row(&s);
        assert_eq!(v.character_level, Some(30));
        assert_eq!(v.state, BadgeState::Red);
    }
}
