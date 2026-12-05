//! Module grouping (spec 0003): the Layout settings (`config.json`
//! `layout`) and the pure geometry of the Group window.
//!
//! When grouping is on, every enabled Module's badge is shown in one Group
//! window, in the configured order and direction, with a fixed gap. The page
//! measures the group's content and reports it; [`fit_group`] turns that into
//! the window's rectangle, keeping the top edge and the left or right edge
//! (the alignment) in place.

use super::config::ModuleId;
use serde::Serialize;
use serde_json::{json, Value};

/// Gap between two badges of the group, in logical pixels (as in
/// `styles.css`, `.group { gap }`).
pub const GROUP_GAP: f64 = 6.0;
/// Transparent margin around the group inside its window, in logical pixels
/// (as `.group { margin }`; the same 6 px as a Module window's margin).
pub const GROUP_MARGIN: f64 = 6.0;
/// Height of one badge in logical pixels (`.badge { max-height }`); used
/// only for the first size of a new Group window, before the page measured.
pub const BADGE_HEIGHT: f64 = 30.0;
/// Width of a Module window, also the first width of a new Group window.
pub const MODULE_WINDOW_WIDTH: f64 = 560.0;

/// How the badges of the group are arranged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Stacked, top to bottom.
    #[default]
    Vertical,
    /// Side by side, left to right.
    Horizontal,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Direction> {
        match s {
            "vertical" => Some(Direction::Vertical),
            "horizontal" => Some(Direction::Horizontal),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Direction::Vertical => "vertical",
            Direction::Horizontal => "horizontal",
        }
    }
}

/// Which edge of the group stays in place. Stacked badges of different
/// width are aligned on it; the Group window keeps that edge fixed when
/// its width changes (e.g. a longer Area Name), for both directions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Right,
}

impl Align {
    pub fn parse(s: &str) -> Option<Align> {
        match s {
            "left" => Some(Align::Left),
            "right" => Some(Align::Right),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Right => "right",
        }
    }
}

/// `config.json` `layout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutConfig {
    /// All enabled Modules in one Group window.
    pub grouped: bool,
    pub direction: Direction,
    pub align: Align,
    /// Every Module exactly once, first = top (stacked) or left (side by side).
    pub order: Vec<ModuleId>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        LayoutConfig {
            grouped: false,
            direction: Direction::default(),
            align: Align::default(),
            order: ModuleId::ALL.to_vec(),
        }
    }
}

impl LayoutConfig {
    /// Lenient per key: a missing key, a wrong type or an unknown value
    /// means that key's default.
    pub fn from_value(value: Option<&Value>) -> LayoutConfig {
        let mut layout = LayoutConfig::default();
        let Some(value) = value else {
            return layout;
        };
        if let Some(on) = value.get("grouped").and_then(Value::as_bool) {
            layout.grouped = on;
        }
        if let Some(d) = value.get("direction").and_then(Value::as_str).and_then(Direction::parse) {
            layout.direction = d;
        }
        if let Some(a) = value.get("align").and_then(Value::as_str).and_then(Align::parse) {
            layout.align = a;
        }
        if let Some(items) = value.get("order").and_then(Value::as_array) {
            let ids: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
            layout.order = normalize_order(&ids);
        }
        layout
    }

    /// The enabled Modules in group order.
    pub fn enabled_in_order(&self, enabled: impl Fn(ModuleId) -> bool) -> Vec<ModuleId> {
        self.order.iter().copied().filter(|&m| enabled(m)).collect()
    }
}

/// Makes a stored order complete: known Module ids in their given order,
/// unknown ids and repeats dropped, missing Modules (e.g. a Module added by
/// a later version) appended in their default order.
pub fn normalize_order(ids: &[&str]) -> Vec<ModuleId> {
    let mut order: Vec<ModuleId> = Vec::new();
    for module in ids.iter().filter_map(|id| ModuleId::parse(id)) {
        if !order.contains(&module) {
            order.push(module);
        }
    }
    for module in ModuleId::ALL {
        if !order.contains(&module) {
            order.push(module);
        }
    }
    order
}

/// A change of the Layout settings from the Settings window; `None` fields
/// stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutPatch {
    pub grouped: Option<bool>,
    pub direction: Option<String>,
    pub align: Option<String>,
    pub order: Option<Vec<String>>,
}

impl LayoutPatch {
    /// The `config.json` keys under `layout` to write, validated. The order
    /// is written complete and normalised; unknown values are refused.
    pub fn edits(&self) -> Result<Vec<(&'static str, Value)>, String> {
        let mut edits = Vec::new();
        if let Some(on) = self.grouped {
            edits.push(("grouped", json!(on)));
        }
        if let Some(d) = &self.direction {
            let d = Direction::parse(d).ok_or("Unknown direction.")?;
            edits.push(("direction", json!(d.key())));
        }
        if let Some(a) = &self.align {
            let a = Align::parse(a).ok_or("Unknown alignment.")?;
            edits.push(("align", json!(a.key())));
        }
        if let Some(order) = &self.order {
            if let Some(bad) = order.iter().find(|id| ModuleId::parse(id).is_none()) {
                return Err(format!("Unknown Module {bad}."));
            }
            let ids: Vec<&str> = order.iter().map(String::as_str).collect();
            let keys: Vec<&str> = normalize_order(&ids).into_iter().map(ModuleId::key).collect();
            edits.push(("order", json!(keys)));
        }
        if edits.is_empty() {
            return Err("Nothing to change.".into());
        }
        Ok(edits)
    }
}

// ---------------------------------------------------------------------------
// Group window geometry
// ---------------------------------------------------------------------------

/// A window's outer rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Size in logical pixels of a new Group window with `rows` badges, before
/// its page has measured the content: `width` (logical) if known, else a
/// Module window's width; the height of `rows` stacked badges or one row.
pub fn initial_group_size(direction: Direction, rows: usize, width: Option<f64>) -> (f64, f64) {
    let rows = rows.max(1) as f64;
    let content_height = match direction {
        Direction::Vertical => rows * BADGE_HEIGHT + (rows - 1.0) * GROUP_GAP,
        Direction::Horizontal => BADGE_HEIGHT,
    };
    (width.unwrap_or(MODULE_WINDOW_WIDTH), content_height + 2.0 * GROUP_MARGIN)
}

/// The Group window's rectangle for group content of `content` logical
/// pixels (width, height, as measured by the page) at `scale`: content plus
/// the margin all round, rounded up to whole physical pixels. The top edge
/// stays; the left edge stays, except with right alignment when
/// `keep_right` (the current width is meaningful, i.e. not a first guess),
/// where the right edge stays.
pub fn fit_group(current: WindowRect, content: (f64, f64), scale: f64, align: Align, keep_right: bool) -> WindowRect {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let size = |logical: f64| {
        let logical = if logical.is_finite() { logical.clamp(1.0, 8000.0) } else { 1.0 };
        ((logical + 2.0 * GROUP_MARGIN) * scale).ceil() as i32
    };
    let (width, height) = (size(content.0), size(content.1));
    let x = if align == Align::Right && keep_right {
        current.x.saturating_add(current.width).saturating_sub(width)
    } else {
        current.x
    };
    WindowRect { x, y: current.y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ModuleId::{ActTimer, XpPenalty};

    fn parse(json: &str) -> LayoutConfig {
        let v: Value = serde_json::from_str(json).unwrap();
        LayoutConfig::from_value(v.get("layout"))
    }

    #[test]
    fn defaults_keep_the_modules_apart() {
        let d = LayoutConfig::default();
        assert!(!d.grouped);
        assert_eq!((d.direction, d.align), (Direction::Vertical, Align::Left));
        assert_eq!(d.order, vec![XpPenalty, ActTimer]);
        assert_eq!(parse("{}"), d);
        assert_eq!(parse(r#"{"layout": 5}"#), d);
        assert_eq!(parse(r#"{"layout": null}"#), d);
    }

    #[test]
    fn spec_example_layout() {
        let l = parse(r#"{"layout": {"grouped": true, "direction": "horizontal", "order": ["actTimer", "xpPenalty"], "align": "right"}}"#);
        assert_eq!(
            l,
            LayoutConfig { grouped: true, direction: Direction::Horizontal, align: Align::Right, order: vec![ActTimer, XpPenalty] }
        );
    }

    #[test]
    fn every_layout_key_is_lenient_on_its_own() {
        let l = parse(r#"{"layout": {"grouped": "yes", "direction": "diagonal", "align": 1, "order": "actTimer"}}"#);
        assert_eq!(l, LayoutConfig::default());
        let l = parse(r#"{"layout": {"grouped": true, "direction": "Vertical", "align": "right"}}"#);
        assert!(l.grouped);
        assert_eq!(l.direction, Direction::Vertical); // case-sensitive: default
        assert_eq!(l.align, Align::Right);
    }

    #[test]
    fn order_tolerates_unknown_repeated_and_missing_modules() {
        assert_eq!(normalize_order(&["actTimer", "xpPenalty"]), vec![ActTimer, XpPenalty]);
        // Unknown ids (e.g. from a later version) and non-strings are dropped.
        assert_eq!(normalize_order(&["mapTracker", "actTimer"]), vec![ActTimer, XpPenalty]);
        // Repeats count once, at their first place.
        assert_eq!(normalize_order(&["actTimer", "actTimer", "xpPenalty"]), vec![ActTimer, XpPenalty]);
        // Missing Modules are appended in their default order.
        assert_eq!(normalize_order(&[]), vec![XpPenalty, ActTimer]);
        assert_eq!(normalize_order(&["actTimer"]), vec![ActTimer, XpPenalty]);
        let l = parse(r#"{"layout": {"order": [3, "actTimer", null, "nope"]}}"#);
        assert_eq!(l.order, vec![ActTimer, XpPenalty]);
    }

    #[test]
    fn enabled_modules_in_group_order() {
        let l = LayoutConfig { order: vec![ActTimer, XpPenalty], ..LayoutConfig::default() };
        assert_eq!(l.enabled_in_order(|_| true), vec![ActTimer, XpPenalty]);
        assert_eq!(l.enabled_in_order(|m| m == XpPenalty), vec![XpPenalty]);
        assert_eq!(l.enabled_in_order(|_| false), vec![]);
    }

    #[test]
    fn settings_patch_is_validated_and_normalised() {
        let patch = LayoutPatch { grouped: Some(true), ..LayoutPatch::default() };
        assert_eq!(patch.edits(), Ok(vec![("grouped", json!(true))]));
        let patch = LayoutPatch {
            direction: Some("horizontal".into()),
            align: Some("right".into()),
            order: Some(vec!["actTimer".into()]),
            ..LayoutPatch::default()
        };
        assert_eq!(
            patch.edits(),
            Ok(vec![("direction", json!("horizontal")), ("align", json!("right")), ("order", json!(["actTimer", "xpPenalty"]))])
        );
        assert!(LayoutPatch { direction: Some("up".into()), ..LayoutPatch::default() }.edits().is_err());
        assert!(LayoutPatch { align: Some("center".into()), ..LayoutPatch::default() }.edits().is_err());
        assert!(LayoutPatch { order: Some(vec!["nope".into()]), ..LayoutPatch::default() }.edits().is_err());
        assert!(LayoutPatch::default().edits().is_err());
        // The page's JSON shape.
        let p: LayoutPatch = serde_json::from_str(r#"{"order": ["xpPenalty", "actTimer"]}"#).unwrap();
        assert_eq!(p.order.as_deref(), Some(&["xpPenalty".to_string(), "actTimer".to_string()][..]));
    }

    #[test]
    fn first_size_of_a_group_window() {
        // Two stacked badges: 6 + 30 + 6 + 30 + 6.
        assert_eq!(initial_group_size(Direction::Vertical, 2, None), (560.0, 78.0));
        assert_eq!(initial_group_size(Direction::Vertical, 1, None), (560.0, 42.0));
        assert_eq!(initial_group_size(Direction::Vertical, 3, Some(400.0)), (400.0, 114.0));
        assert_eq!(initial_group_size(Direction::Horizontal, 2, None), (560.0, 42.0));
        assert_eq!(initial_group_size(Direction::Horizontal, 0, None), (560.0, 42.0));
    }

    #[test]
    fn group_window_fits_its_content_and_keeps_its_anchor_edge() {
        let r = |x, y, width, height| WindowRect { x, y, width, height };
        let current = r(1000, 500, 840, 117);
        // Content plus 6 px margin all round, rounded up at the scale.
        assert_eq!(fit_group(current, (300.0, 64.0), 1.0, Align::Left, true), r(1000, 500, 312, 76));
        assert_eq!(fit_group(current, (300.4, 64.0), 1.5, Align::Left, true), r(1000, 500, 469, 114));
        // Right alignment keeps the right edge (1840).
        assert_eq!(fit_group(current, (300.0, 64.0), 1.0, Align::Right, true), r(1528, 500, 312, 76));
        assert_eq!(fit_group(current, (600.0, 29.0), 1.5, Align::Right, true), r(922, 500, 918, 62));
        // ...but not while the current width is only a first guess.
        assert_eq!(fit_group(current, (300.0, 64.0), 1.0, Align::Right, false), r(1000, 500, 312, 76));
        // Nonsense from the page cannot make the window vanish or explode.
        assert_eq!(fit_group(current, (f64::NAN, -5.0), 0.0, Align::Left, true), r(1000, 500, 13, 13));
        assert_eq!(fit_group(current, (1e9, 30.0), 1.0, Align::Left, true).width, 8012);
    }
}
