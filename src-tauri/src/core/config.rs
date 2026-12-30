//! `config.json` (spec 0001 and spec 0002, "Persistence"): user preferences,
//! hand-editable and also written by the Settings window.
//!
//! Reading is lenient per key: a wrong type or value means that key's
//! default, never an empty config. Writing changes only the keys being set
//! and keeps every other key and their order. Both are pure here; the file
//! system part is in `persist.rs`.

use super::hotkey::{ActTimerHotkeys, ActionHotkey, MoveHotkey};
use super::layout::LayoutConfig;
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::PathBuf;

/// Shown in Settings when `config.json` is not valid JSON.
pub const CONFIG_MALFORMED_MESSAGE: &str =
    "config.json is not valid JSON. Fix or delete it to change settings here.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Overrides Steam auto-detection of the Client Log.
    pub client_log_path: Option<PathBuf>,
    /// Modifiers that make the Overlay draggable while held, e.g.
    /// `"Ctrl+Shift"` (the default). Invalid values mean the default.
    pub move_hotkey: MoveHotkey,
    pub xp_penalty: XpPenaltyConfig,
    pub act_timer: ActTimerConfig,
    /// Grouping of the Module windows (spec 0003).
    pub layout: LayoutConfig,
    /// The Price Check Module (spec 0004). It has no badge, so it is not a
    /// [`ModuleId`] and not part of the Layout.
    pub price_check: PriceCheckConfig,
    /// The Crafting Module (spec 0005). No badge either.
    pub crafting: CraftingConfig,
    /// The Siege Planner Module (spec 0006). No badge either.
    pub siege_planner: SiegePlannerConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiegePlannerConfig {
    /// Off by default (ADR 0007).
    pub enabled: bool,
    /// `None`: no hotkey (disabled, or the same as another Module's hotkey).
    pub hotkey: Option<ActionHotkey>,
}

impl SiegePlannerConfig {
    /// `Alt+B`.
    pub fn default_hotkey() -> ActionHotkey {
        ActionHotkey::parse("Alt+B").ok().flatten().expect("the default Siege Planner hotkey is valid")
    }
}

impl Default for SiegePlannerConfig {
    fn default() -> Self {
        SiegePlannerConfig { enabled: false, hotkey: Some(Self::default_hotkey()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCheckConfig {
    /// Off by default (ADR 0004).
    pub enabled: bool,
    /// `None`: no hotkey (disabled, or the same as an Act Timer hotkey).
    pub hotkey: Option<ActionHotkey>,
    /// League id as the Trade Site names it; empty: none chosen.
    pub league: String,
    /// Listings shown: 10 or 20.
    pub listings: u8,
    /// Where the window opens (spec 0007).
    pub position: PriceCheckPosition,
    /// The preset a check starts with for Rare, Unique and Normal Items:
    /// `"keyStats"` or `"similar"` (spec 0007).
    pub first_ticks: &'static str,
    /// The same for Magic Items: `"base"`, `"keyStats"` or `"similar"`.
    pub first_ticks_magic: &'static str,
    /// Prices of Currency-like Items are read from poe.ninja (spec 0007,
    /// part 3; ADR 0008). Off until the owner switches it on.
    pub currency_prices: bool,
}

/// The presets a Price Check can start with, as `config.json` names them.
pub fn first_ticks(text: &str, magic: bool) -> Option<&'static str> {
    match text {
        "keyStats" => Some("keyStats"),
        "similar" => Some("similar"),
        "base" if magic => Some("base"),
        _ => None,
    }
}

/// Where the Price Check window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceCheckPosition {
    /// In the Panel Slot: beside the game's side panel, as tall as the game.
    Panel,
    /// Beside the cursor, as tall as its content (spec 0004).
    Cursor,
}

impl PriceCheckPosition {
    /// The value in `config.json`.
    pub fn id(self) -> &'static str {
        match self {
            PriceCheckPosition::Panel => "panel",
            PriceCheckPosition::Cursor => "cursor",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "panel" => Some(PriceCheckPosition::Panel),
            "cursor" => Some(PriceCheckPosition::Cursor),
            _ => None,
        }
    }
}

impl PriceCheckConfig {
    /// `Alt+F`.
    pub fn default_hotkey() -> ActionHotkey {
        ActionHotkey::parse("Alt+F").ok().flatten().expect("the default Price Check hotkey is valid")
    }
}

impl Default for PriceCheckConfig {
    fn default() -> Self {
        PriceCheckConfig { enabled: false, hotkey: Some(Self::default_hotkey()), league: String::new(), listings: 10, position: PriceCheckPosition::Panel, first_ticks: "keyStats", first_ticks_magic: "base", currency_prices: false }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftingConfig {
    /// Off by default (ADR 0006).
    pub enabled: bool,
    /// `None`: no hotkey (disabled, or the same as another hotkey).
    pub hotkey: Option<ActionHotkey>,
    /// Chances in `family` stages and on random marks.
    pub show_chances: bool,
    /// The two-column window.
    pub wide: bool,
}

impl CraftingConfig {
    /// `Alt+V`.
    pub fn default_hotkey() -> ActionHotkey {
        ActionHotkey::parse("Alt+V").ok().flatten().expect("the default Crafting hotkey is valid")
    }
}

impl Default for CraftingConfig {
    fn default() -> Self {
        CraftingConfig { enabled: false, hotkey: Some(Self::default_hotkey()), show_chances: true, wide: false }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XpPenaltyConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActTimerConfig {
    pub enabled: bool,
    /// Effective hotkeys: parsed, defaults for invalid values, deduplicated.
    pub hotkeys: ActTimerHotkeys,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            client_log_path: None,
            move_hotkey: MoveHotkey::default(),
            xp_penalty: XpPenaltyConfig { enabled: true },
            act_timer: ActTimerConfig {
                enabled: true,
                hotkeys: ActTimerHotkeys::default(),
            },
            layout: LayoutConfig::default(),
            price_check: PriceCheckConfig::default(),
            crafting: CraftingConfig::default(),
            siege_planner: SiegePlannerConfig::default(),
        }
    }
}

/// The Modules. Each enabled Module has its own Overlay window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModuleId {
    XpPenalty,
    ActTimer,
}

impl ModuleId {
    pub const ALL: [ModuleId; 2] = [ModuleId::XpPenalty, ModuleId::ActTimer];

    pub fn parse(s: &str) -> Option<ModuleId> {
        match s {
            "xpPenalty" => Some(ModuleId::XpPenalty),
            "actTimer" => Some(ModuleId::ActTimer),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ModuleId::XpPenalty => "xpPenalty",
            ModuleId::ActTimer => "actTimer",
        }
    }

    /// The name shown to the user.
    pub fn name(self) -> &'static str {
        match self {
            ModuleId::XpPenalty => "XP Penalty",
            ModuleId::ActTimer => "Act Timer",
        }
    }
}

/// The Act Timer's hotkey actions, in priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Pause,
    Reset,
    Finish,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 3] = [HotkeyAction::Pause, HotkeyAction::Reset, HotkeyAction::Finish];

    pub fn parse(s: &str) -> Option<HotkeyAction> {
        match s {
            "pause" => Some(HotkeyAction::Pause),
            "reset" => Some(HotkeyAction::Reset),
            "finish" => Some(HotkeyAction::Finish),
            _ => None,
        }
    }

    /// The key under `modules.actTimer`.
    pub fn config_key(self) -> &'static str {
        match self {
            HotkeyAction::Pause => "pauseHotkey",
            HotkeyAction::Reset => "resetHotkey",
            HotkeyAction::Finish => "finishHotkey",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HotkeyAction::Pause => "Pause/Resume",
            HotkeyAction::Reset => "Reset",
            HotkeyAction::Finish => "Finish",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

impl Config {
    /// Whether a Module is switched on (it then has an Overlay window).
    pub fn module_enabled(&self, module: ModuleId) -> bool {
        match module {
            ModuleId::XpPenalty => self.xp_penalty.enabled,
            ModuleId::ActTimer => self.act_timer.enabled,
        }
    }

    /// The effective hotkey of an action, as shown in Settings and the tray
    /// (`""` when disabled).
    pub fn hotkey_text(&self, action: HotkeyAction) -> String {
        self.act_timer.hotkeys.all()[action.index()]
            .map(|k| k.to_string())
            .unwrap_or_default()
    }

    /// Parses `config.json` text. `Err` for malformed JSON (or JSON that is
    /// not an object); the caller then uses the defaults. A UTF-8 BOM is
    /// tolerated.
    pub fn parse(text: &str) -> Result<Config, String> {
        let value = parse_object(text)?;
        Ok(Config::from_value(&value))
    }

    /// Lenient per key.
    pub fn from_value(value: &Value) -> Config {
        let mut config = Config::default();
        if let Some(path) = value.get("clientLogPath").and_then(Value::as_str) {
            if !path.trim().is_empty() {
                config.client_log_path = Some(PathBuf::from(path));
            }
        }
        if let Some(text) = value.get("moveHotkey").and_then(Value::as_str) {
            config.move_hotkey = MoveHotkey::parse_or_default(text);
        }
        let modules = value.get("modules");
        let module = |name: &str| modules.and_then(|m| m.get(name));
        let enabled = |name: &str| module(name).and_then(|m| m.get("enabled")).and_then(Value::as_bool);
        if let Some(on) = enabled("xpPenalty") {
            config.xp_penalty.enabled = on;
        }
        if let Some(on) = enabled("actTimer") {
            config.act_timer.enabled = on;
        }
        let defaults = ActTimerHotkeys::default().all();
        let mut keys = defaults;
        for action in HotkeyAction::ALL {
            let i = action.index();
            let raw = module("actTimer").and_then(|m| m.get(action.config_key()));
            keys[i] = match raw {
                None => defaults[i],
                Some(Value::String(text)) => ActionHotkey::parse(text).unwrap_or_else(|e| {
                    logln!("config.json {}: {e} Using the default.", action.config_key());
                    defaults[i]
                }),
                Some(_) => defaults[i],
            };
        }
        config.act_timer.hotkeys = ActTimerHotkeys {
            pause: keys[0],
            reset: keys[1],
            finish: keys[2],
        }
        .deduplicated();
        config.layout = LayoutConfig::from_value(value.get("layout"));

        let pc = module("priceCheck");
        if let Some(on) = enabled("priceCheck") {
            config.price_check.enabled = on;
        }
        match pc.and_then(|m| m.get("hotkey")) {
            Some(Value::String(text)) => match ActionHotkey::parse(text) {
                Ok(key) => config.price_check.hotkey = key,
                Err(e) => logln!("config.json priceCheck hotkey: {e} Using the default."),
            },
            _ => {}
        }
        // An Act Timer hotkey wins: the Price Check then has none.
        if config.price_check.hotkey.is_some() && config.act_timer.hotkeys.all().contains(&config.price_check.hotkey) {
            config.price_check.hotkey = None;
        }
        if let Some(league) = pc.and_then(|m| m.get("league")).and_then(Value::as_str) {
            config.price_check.league = league.trim().to_string();
        }
        if pc.and_then(|m| m.get("listings")).and_then(Value::as_u64) == Some(20) {
            config.price_check.listings = 20;
        }
        if let Some(position) = pc.and_then(|m| m.get("position")).and_then(Value::as_str).and_then(PriceCheckPosition::parse) {
            config.price_check.position = position;
        }
        let ticks = |key: &str, magic: bool| pc.and_then(|m| m.get(key)).and_then(Value::as_str).and_then(|text| first_ticks(text, magic));
        if let Some(preset) = ticks("firstTicks", false) {
            config.price_check.first_ticks = preset;
        }
        if let Some(preset) = ticks("firstTicksMagic", true) {
            config.price_check.first_ticks_magic = preset;
        }
        if let Some(on) = pc.and_then(|m| m.get("currencyPrices")).and_then(Value::as_bool) {
            config.price_check.currency_prices = on;
        }

        let crafting = module("crafting");
        if let Some(on) = enabled("crafting") {
            config.crafting.enabled = on;
        }
        match crafting.and_then(|m| m.get("hotkey")) {
            Some(Value::String(text)) => match ActionHotkey::parse(text) {
                Ok(key) => config.crafting.hotkey = key,
                Err(e) => logln!("config.json crafting hotkey: {e} Using the default."),
            },
            _ => {}
        }
        // An Act Timer hotkey and the Price Check hotkey win: Crafting then has none.
        if config.crafting.hotkey.is_some()
            && (config.act_timer.hotkeys.all().contains(&config.crafting.hotkey) || config.crafting.hotkey == config.price_check.hotkey)
        {
            config.crafting.hotkey = None;
        }
        if let Some(on) = crafting.and_then(|m| m.get("showChances")).and_then(Value::as_bool) {
            config.crafting.show_chances = on;
        }
        if let Some(on) = crafting.and_then(|m| m.get("wide")).and_then(Value::as_bool) {
            config.crafting.wide = on;
        }
        if let Some(on) = enabled("siegePlanner") {
            config.siege_planner.enabled = on;
        }
        if let Some(Value::String(text)) = module("siegePlanner").and_then(|m| m.get("hotkey")) {
            match ActionHotkey::parse(text) {
                Ok(key) => config.siege_planner.hotkey = key,
                Err(e) => logln!("config.json siegePlanner hotkey: {e} Using the default."),
            }
        }
        // The other Modules' hotkeys win: the Siege Planner then has none.
        let sp = config.siege_planner.hotkey;
        if sp.is_some() && (config.act_timer.hotkeys.all().contains(&sp) || config.price_check.hotkey == sp || config.crafting.hotkey == sp) {
            config.siege_planner.hotkey = None;
        }
        config
    }
}

fn parse_object(text: &str) -> Result<Value, String> {
    let text = text.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Value>(text) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => Err("config.json is not a JSON object".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Validates a hotkey typed in Settings: `Ok(text to store)` (canonical
/// form, `""` to disable) or an error message. Refuses a hotkey that another
/// action already uses.
pub fn validate_hotkey(config: &Config, action: HotkeyAction, value: &str) -> Result<String, String> {
    let Some(key) = ActionHotkey::parse(value)? else {
        return Ok(String::new());
    };
    for other in HotkeyAction::ALL {
        if other != action && config.act_timer.hotkeys.all()[other.index()] == Some(key) {
            return Err(format!("Already used for {}.", other.label()));
        }
    }
    Ok(key.to_string())
}

/// Validates the Price Check hotkey typed in Settings: `Ok(text to store)`
/// (canonical form, `""` to disable) or an error message. Refuses a hotkey
/// an Act Timer action or the Crafting Module uses.
pub fn validate_price_check_hotkey(config: &Config, value: &str) -> Result<String, String> {
    validate_module_hotkey(config, value, &[(config.crafting.hotkey, "Crafting"), (config.siege_planner.hotkey, "the Siege Planner")])
}

/// Validates the Crafting hotkey typed in Settings, as
/// [`validate_price_check_hotkey`]: it must differ from the Act Timer
/// hotkeys and the Price Check hotkey.
pub fn validate_crafting_hotkey(config: &Config, value: &str) -> Result<String, String> {
    validate_module_hotkey(config, value, &[(config.price_check.hotkey, "Price Check"), (config.siege_planner.hotkey, "the Siege Planner")])
}

fn validate_module_hotkey(config: &Config, value: &str, others: &[(Option<ActionHotkey>, &str)]) -> Result<String, String> {
    let Some(key) = ActionHotkey::parse(value)? else {
        return Ok(String::new());
    };
    for action in HotkeyAction::ALL {
        if config.act_timer.hotkeys.all()[action.index()] == Some(key) {
            return Err(format!("Already used for {}.", action.label()));
        }
    }
    if let Some((_, name)) = others.iter().find(|(other, _)| *other == Some(key)) {
        return Err(format!("Already used for {name}."));
    }
    Ok(key.to_string())
}

/// Validates the Siege Planner hotkey typed in Settings: `Ok(text to store)`
/// (canonical form, `""` to disable) or an error message. Refuses a hotkey
/// an Act Timer action or the Price Check uses.
pub fn validate_siege_planner_hotkey(config: &Config, value: &str) -> Result<String, String> {
    validate_module_hotkey(config, value, &[(config.price_check.hotkey, "the Price Check"), (config.crafting.hotkey, "Crafting")])
}

/// Sets keys in `config.json` text: `existing` is the current file content
/// (`None` = no file, treated as `{}`). Each edit is a key path and the
/// value to put there; intermediate objects are created (a non-object in the
/// way is replaced). All other keys and their order are kept. Returns the
/// new pretty-printed text, or an error if the existing file is malformed
/// (it must then not be overwritten).
pub fn set_keys(existing: Option<&str>, edits: &[(&[&str], Value)]) -> Result<String, String> {
    let mut root = match existing {
        Some(text) => parse_object(text).map_err(|_| CONFIG_MALFORMED_MESSAGE.to_string())?,
        None => Value::Object(Map::new()),
    };
    for (path, value) in edits {
        let Some((last, parents)) = path.split_last() else {
            continue;
        };
        let mut node = &mut root;
        for key in parents {
            let map = node.as_object_mut().expect("objects all the way down");
            let child = map.entry(key.to_string()).or_insert_with(|| Value::Object(Map::new()));
            if !child.is_object() {
                *child = Value::Object(Map::new());
            }
            node = child;
        }
        node.as_object_mut()
            .expect("objects all the way down")
            .insert(last.to_string(), value.clone());
    }
    let mut text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(text: &str) -> Config {
        Config::parse(text).unwrap()
    }

    #[test]
    fn defaults_for_a_new_install() {
        let c = parse("{}");
        assert_eq!(c, Config::default());
        assert!(c.xp_penalty.enabled && c.act_timer.enabled);
        assert!(ModuleId::ALL.iter().all(|&m| c.module_enabled(m)));
        assert_eq!(c.hotkey_text(HotkeyAction::Pause), "Ctrl+Shift+P");
        assert_eq!(c.hotkey_text(HotkeyAction::Reset), "Ctrl+Shift+R");
        assert_eq!(c.hotkey_text(HotkeyAction::Finish), "Ctrl+Shift+F");
    }

    #[test]
    fn spec_example_config() {
        let c = parse(
            r#"{
              "clientLogPath": "E:\\Games\\Path of Exile 2\\logs\\Client.txt",
              "moveHotkey": "Ctrl+Shift",
              "modules": {
                "xpPenalty": { "enabled": true },
                "actTimer": { "enabled": false, "pauseHotkey": "Ctrl+Shift+P", "resetHotkey": "ctrl + alt + f9", "finishHotkey": "" }
              }
            }"#,
        );
        assert_eq!(c.client_log_path, Some(PathBuf::from(r"E:\Games\Path of Exile 2\logs\Client.txt")));
        assert!(c.xp_penalty.enabled && !c.act_timer.enabled);
        assert!(c.module_enabled(ModuleId::XpPenalty) && !c.module_enabled(ModuleId::ActTimer));
        assert_eq!(c.hotkey_text(HotkeyAction::Reset), "Ctrl+Alt+F9");
        assert_eq!(c.hotkey_text(HotkeyAction::Finish), "");
    }

    #[test]
    fn module_ids_match_their_config_keys() {
        for m in ModuleId::ALL {
            assert_eq!(serde_json::to_value(m).unwrap(), json!(m.key()));
            assert_eq!(ModuleId::parse(m.key()), Some(m));
        }
        assert_eq!(ModuleId::parse("overlay"), None);
    }

    #[test]
    fn every_key_is_lenient_on_its_own() {
        let c = parse(
            r#"{"clientLogPath": 5, "moveHotkey": "x", "modules": {"xpPenalty": {"enabled": "no"},
                "actTimer": {"enabled": false, "pauseHotkey": "P", "resetHotkey": 7, "finishHotkey": "Alt+F"}}}"#,
        );
        assert_eq!(c.client_log_path, None);
        assert_eq!(c.move_hotkey, MoveHotkey::default());
        assert!(c.xp_penalty.enabled); // wrong type: default
        assert!(!c.act_timer.enabled); // still read
        assert_eq!(c.hotkey_text(HotkeyAction::Pause), "Ctrl+Shift+P"); // invalid: default
        assert_eq!(c.hotkey_text(HotkeyAction::Reset), "Ctrl+Shift+R");
        assert_eq!(c.hotkey_text(HotkeyAction::Finish), "Alt+F");
        assert_eq!(parse(r#"{"modules": 3}"#), Config::default());
        assert_eq!(parse(r#"{"modules": {"actTimer": null}}"#), Config::default());
    }

    #[test]
    fn layout_is_read_without_touching_the_other_keys() {
        use crate::core::layout::{Align, Direction};
        let c = parse(r#"{"moveHotkey": "Alt", "layout": {"grouped": true, "align": "right", "order": ["actTimer"]}}"#);
        assert!(c.layout.grouped);
        assert_eq!((c.layout.direction, c.layout.align), (Direction::Vertical, Align::Right));
        assert_eq!(c.layout.order, vec![ModuleId::ActTimer, ModuleId::XpPenalty]);
        assert_eq!(c.move_hotkey, MoveHotkey::parse("Alt").unwrap());
        // A broken layout block means the default layout, nothing else changes.
        let c = parse(r#"{"modules": {"actTimer": {"enabled": false}}, "layout": [1]}"#);
        assert_eq!(c.layout, LayoutConfig::default());
        assert!(!c.act_timer.enabled);
        assert_eq!(ModuleId::XpPenalty.name(), "XP Penalty");
        assert_eq!(ModuleId::ActTimer.name(), "Act Timer");
    }

    #[test]
    fn duplicate_hotkeys_in_config_keep_the_first() {
        let c = parse(r#"{"modules": {"actTimer": {"resetHotkey": "Ctrl+Shift+P"}}}"#);
        assert_eq!(c.hotkey_text(HotkeyAction::Pause), "Ctrl+Shift+P");
        assert_eq!(c.hotkey_text(HotkeyAction::Reset), "");
        assert_eq!(c.hotkey_text(HotkeyAction::Finish), "Ctrl+Shift+F");
    }

    #[test]
    fn malformed_config_is_an_error_and_bom_is_tolerated() {
        assert!(Config::parse("{ nope").is_err());
        assert!(Config::parse("[1, 2]").is_err());
        assert_eq!(parse("\u{feff}{\"moveHotkey\": \"alt\"}").move_hotkey, MoveHotkey::parse("Alt").unwrap());
    }

    #[test]
    fn settings_validates_hotkeys() {
        let c = Config::default();
        assert_eq!(validate_hotkey(&c, HotkeyAction::Pause, "shift+ctrl+o"), Ok("Ctrl+Shift+O".into()));
        assert_eq!(validate_hotkey(&c, HotkeyAction::Pause, ""), Ok(String::new()));
        // Its own current value is fine; another action's is not.
        assert_eq!(validate_hotkey(&c, HotkeyAction::Pause, "Ctrl+Shift+P"), Ok("Ctrl+Shift+P".into()));
        assert_eq!(validate_hotkey(&c, HotkeyAction::Pause, "ctrl+shift+r"), Err("Already used for Reset.".into()));
        assert!(validate_hotkey(&c, HotkeyAction::Finish, "Ctrl+Q+W").is_err());
    }

    #[test]
    fn writing_preserves_unknown_keys_and_order() {
        let existing = "{\n  \"zeta\": 1,\n  \"clientLogPath\": \"C:\\\\x.txt\",\n  \"alpha\": {\"b\": 2, \"a\": 1},\n  \"modules\": {\"actTimer\": {\"custom\": true, \"enabled\": true}}\n}";
        let out = set_keys(
            Some(existing),
            &[(&["modules", "actTimer", "enabled"], json!(false)), (&["modules", "xpPenalty", "enabled"], json!(true))],
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["zeta", "clientLogPath", "alpha", "modules"]);
        let alpha: Vec<&String> = v["alpha"].as_object().unwrap().keys().collect();
        assert_eq!(alpha, ["b", "a"]);
        assert_eq!(v["modules"]["actTimer"], json!({"custom": true, "enabled": false}));
        assert_eq!(v["modules"]["xpPenalty"], json!({"enabled": true}));
        assert_eq!(v["clientLogPath"], "C:\\x.txt");
        // Pretty-printed with 2-space indentation.
        assert!(out.starts_with("{\n  \"zeta\": 1,"));
    }

    #[test]
    fn writing_without_a_file_creates_one() {
        let out = set_keys(None, &[(&["modules", "actTimer", "pauseHotkey"], json!("Alt+P"))]).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), json!({"modules": {"actTimer": {"pauseHotkey": "Alt+P"}}}));
        // A BOM in an existing file is tolerated (and not written back).
        let out = set_keys(Some("\u{feff}{\"a\": 1}"), &[(&["b"], json!(2))]).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), json!({"a": 1, "b": 2}));
    }

    #[test]
    fn writing_refuses_a_malformed_file() {
        assert_eq!(set_keys(Some("{ nope"), &[(&["a"], json!(1))]), Err(CONFIG_MALFORMED_MESSAGE.into()));
        assert_eq!(set_keys(Some("[]"), &[(&["a"], json!(1))]), Err(CONFIG_MALFORMED_MESSAGE.into()));
    }

    #[test]
    fn writing_replaces_a_non_object_in_the_way() {
        let out = set_keys(Some(r#"{"modules": 5}"#), &[(&["modules", "actTimer", "enabled"], json!(true))]).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), json!({"modules": {"actTimer": {"enabled": true}}}));
    }

    #[test]
    fn siege_planner_defaults_to_off_with_alt_b() {
        let c = Config::default().siege_planner;
        assert!(!c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Alt+B"));
        assert_eq!(Config::parse("{}").unwrap().siege_planner, c);
        let c = Config::parse(r#"{"modules":{"siegePlanner":{"enabled":true,"hotkey":"ctrl+g"}}}"#).unwrap().siege_planner;
        assert!(c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+G"));
        // Wrong types and nonsense fall back to the defaults; "" disables the hotkey.
        let c = Config::parse(r#"{"modules":{"siegePlanner":{"enabled":"yes","hotkey":"nonsense"}}}"#).unwrap().siege_planner;
        assert_eq!(c, SiegePlannerConfig::default());
        assert_eq!(Config::parse(r#"{"modules":{"siegePlanner":{"hotkey":""}}}"#).unwrap().siege_planner.hotkey, None);
    }

    #[test]
    fn siege_planner_hotkey_must_differ_from_the_other_hotkeys() {
        // Same as the Price Check's default or an Act Timer's: the Siege Planner has none.
        for taken in ["Alt+F", "Ctrl+Shift+P"] {
            let c = Config::parse(&format!(r#"{{"modules":{{"siegePlanner":{{"hotkey":"{taken}"}}}}}}"#)).unwrap();
            assert_eq!(c.siege_planner.hotkey, None, "{taken}");
        }
        let config = Config::default();
        assert_eq!(validate_siege_planner_hotkey(&config, "alt+f"), Err("Already used for the Price Check.".into()));
        assert_eq!(validate_siege_planner_hotkey(&config, "ctrl+shift+p"), Err("Already used for Pause/Resume.".into()));
        assert_eq!(validate_siege_planner_hotkey(&config, "alt+v"), Err("Already used for Crafting.".into()));
        assert_eq!(validate_crafting_hotkey(&config, "alt+b"), Err("Already used for the Siege Planner.".into()));
        assert_eq!(validate_price_check_hotkey(&config, "alt+b"), Err("Already used for the Siege Planner.".into()));
        assert_eq!(validate_siege_planner_hotkey(&config, " alt + b "), Ok("Alt+B".into()));
        assert_eq!(validate_siege_planner_hotkey(&config, ""), Ok(String::new()));
        assert!(validate_siege_planner_hotkey(&config, "B").is_err());
    }

    #[test]
    fn price_check_defaults_to_off_with_alt_f() {
        let c = Config::default().price_check;
        assert!(!c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Alt+F"));
        assert_eq!((c.league.as_str(), c.listings), ("", 10));
        assert_eq!(Config::parse("{}").unwrap().price_check, c);
    }

    #[test]
    fn price_check_keys_are_read_leniently() {
        let c = Config::parse(
            r#"{"modules":{"priceCheck":{"enabled":true,"hotkey":"ctrl+d","league":" Standard ","listings":20}}}"#,
        )
        .unwrap()
        .price_check;
        assert!(c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+D"));
        assert_eq!((c.league.as_str(), c.listings), ("Standard", 20));

        let c = Config::parse(r#"{"modules":{"priceCheck":{"enabled":"yes","hotkey":"nonsense","league":5,"listings":15}}}"#)
            .unwrap()
            .price_check;
        assert_eq!(c, PriceCheckConfig::default());

        // Empty text disables the hotkey.
        let c = Config::parse(r#"{"modules":{"priceCheck":{"hotkey":""}}}"#).unwrap().price_check;
        assert_eq!(c.hotkey, None);
    }

    #[test]
    fn price_check_position_defaults_to_the_panel_slot() {
        assert_eq!(Config::default().price_check.position, PriceCheckPosition::Panel);
        let read = |json: &str| Config::parse(json).unwrap().price_check.position;
        assert_eq!(read(r#"{"modules":{"priceCheck":{"position":"cursor"}}}"#), PriceCheckPosition::Cursor);
        assert_eq!(read(r#"{"modules":{"priceCheck":{"position":"panel"}}}"#), PriceCheckPosition::Panel);
        assert_eq!(read(r#"{"modules":{"priceCheck":{"position":"left"}}}"#), PriceCheckPosition::Panel);
        assert_eq!(read(r#"{"modules":{"priceCheck":{"position":5}}}"#), PriceCheckPosition::Panel);
    }

    #[test]
    fn price_check_first_ticks_default_to_key_stats_and_the_base_for_magic() {
        let c = Config::default().price_check;
        assert_eq!((c.first_ticks, c.first_ticks_magic), ("keyStats", "base"));
        let c = Config::parse(r#"{"modules":{"priceCheck":{"firstTicks":"similar","firstTicksMagic":"keyStats"}}}"#).unwrap().price_check;
        assert_eq!((c.first_ticks, c.first_ticks_magic), ("similar", "keyStats"));
        // poe.ninja is asked only once it is switched on.
        assert!(!c.currency_prices);
        assert!(Config::parse(r#"{"modules":{"priceCheck":{"currencyPrices":true}}}"#).unwrap().price_check.currency_prices);
        assert!(!Config::parse(r#"{"modules":{"priceCheck":{"currencyPrices":"yes"}}}"#).unwrap().price_check.currency_prices);
        // The base preset is for Magic Items only; anything unknown means the default.
        let c = Config::parse(r#"{"modules":{"priceCheck":{"firstTicks":"base","firstTicksMagic":"exact"}}}"#).unwrap().price_check;
        assert_eq!((c.first_ticks, c.first_ticks_magic), ("keyStats", "base"));
    }

    #[test]
    fn price_check_hotkey_must_differ_from_the_act_timers() {
        // Ctrl+Shift+P is the Act Timer's Pause hotkey by default.
        let c = Config::parse(r#"{"modules":{"priceCheck":{"hotkey":"Ctrl+Shift+P"}}}"#).unwrap();
        assert_eq!(c.price_check.hotkey, None);
        let config = Config::default();
        assert_eq!(validate_price_check_hotkey(&config, "ctrl+shift+p"), Err("Already used for Pause/Resume.".into()));
        assert_eq!(validate_price_check_hotkey(&config, " alt + f "), Ok("Alt+F".into()));
        assert_eq!(validate_price_check_hotkey(&config, ""), Ok(String::new()));
        assert!(validate_price_check_hotkey(&config, "F").is_err());
    }

    #[test]
    fn crafting_defaults_to_off_with_alt_v_and_chances() {
        let c = Config::default().crafting;
        assert!(!c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Alt+V"));
        assert_eq!((c.show_chances, c.wide), (true, false));
        assert_eq!(Config::parse("{}").unwrap().crafting, c);
    }

    #[test]
    fn crafting_keys_are_read_leniently() {
        let c = Config::parse(r#"{"modules":{"crafting":{"enabled":true,"hotkey":"ctrl+g","showChances":false,"wide":true}}}"#)
            .unwrap()
            .crafting;
        assert!(c.enabled);
        assert_eq!(c.hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+G"));
        assert_eq!((c.show_chances, c.wide), (false, true));

        let c = Config::parse(r#"{"modules":{"crafting":{"enabled":1,"hotkey":"nonsense","showChances":"no","wide":0}}}"#)
            .unwrap()
            .crafting;
        assert_eq!(c, CraftingConfig::default());
        let c = Config::parse(r#"{"modules":{"crafting":{"hotkey":""}}}"#).unwrap().crafting;
        assert_eq!(c.hotkey, None);
    }

    #[test]
    fn crafting_hotkey_must_differ_from_the_other_hotkeys() {
        // The Act Timer's Pause hotkey, and the Price Check's default.
        for taken in ["Ctrl+Shift+P", "Alt+F"] {
            let c = Config::parse(&format!(r#"{{"modules":{{"crafting":{{"hotkey":"{taken}"}}}}}}"#)).unwrap();
            assert_eq!(c.crafting.hotkey, None, "{taken}");
        }
        // The Price Check keeps its hotkey when both name the same one.
        let c = Config::parse(r#"{"modules":{"priceCheck":{"hotkey":"Alt+V"}}}"#).unwrap();
        assert_eq!((c.price_check.hotkey.map(|k| k.to_string()).as_deref(), c.crafting.hotkey), (Some("Alt+V"), None));

        let config = Config::default();
        assert_eq!(validate_crafting_hotkey(&config, "alt+f"), Err("Already used for Price Check.".into()));
        assert_eq!(validate_crafting_hotkey(&config, "ctrl+shift+p"), Err("Already used for Pause/Resume.".into()));
        assert_eq!(validate_crafting_hotkey(&config, " alt + v "), Ok("Alt+V".into()));
        assert_eq!(validate_crafting_hotkey(&config, ""), Ok(String::new()));
        assert_eq!(validate_price_check_hotkey(&config, "Alt+V"), Err("Already used for Crafting.".into()));
    }
}
