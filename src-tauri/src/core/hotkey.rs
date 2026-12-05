//! Hotkeys, all observed by polling (never registered or sent):
//! - the move hotkey (spec 0001, "Window behaviour"): the modifier keys that,
//!   while held, make the Overlay draggable. `moveHotkey` in `config.json`,
//!   e.g. `"Ctrl+Shift"` or `"alt"`.
//! - the Act Timer's action hotkeys (spec 0002, "Hotkeys"): modifiers plus
//!   one key, e.g. `"Ctrl+Shift+P"`, and [`HotkeyTracker`], the pure
//!   press/hold detector (hold feedback after 150 ms, fires at 1000 ms).

/// A set of modifier keys; at least one is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveHotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Default for MoveHotkey {
    /// `Ctrl+Shift`.
    fn default() -> Self {
        MoveHotkey {
            ctrl: true,
            shift: true,
            alt: false,
        }
    }
}

impl MoveHotkey {
    /// Parses a `+`-joined list of modifiers from `Ctrl`, `Shift` and `Alt`
    /// (case-insensitive, whitespace around names ignored, repeats allowed).
    /// Anything else, including an empty list or an empty name, is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut key = MoveHotkey {
            ctrl: false,
            shift: false,
            alt: false,
        };
        for name in text.split('+') {
            match name.trim().to_ascii_lowercase().as_str() {
                "ctrl" => key.ctrl = true,
                "shift" => key.shift = true,
                "alt" => key.alt = true,
                _ => return None,
            }
        }
        Some(key)
    }

    /// Like [`MoveHotkey::parse`], falling back to the default for invalid
    /// values.
    pub fn parse_or_default(text: &str) -> Self {
        Self::parse(text).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Action hotkeys (spec 0002, "Hotkeys"): one or more modifiers plus exactly
// one key, e.g. `Ctrl+Shift+P`. Observed by polling only.
// ---------------------------------------------------------------------------

/// The non-modifier key of an action hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// `A`–`Z` (stored upper case).
    Letter(u8),
    /// `0`–`9` (stored as the ASCII digit).
    Digit(u8),
    /// `F1`–`F24`.
    F(u8),
}

impl Key {
    fn parse(name: &str) -> Option<Key> {
        let upper = name.to_ascii_uppercase();
        let b = upper.as_bytes();
        match b {
            [c] if c.is_ascii_uppercase() => Some(Key::Letter(*c)),
            [c] if c.is_ascii_digit() => Some(Key::Digit(*c)),
            [b'F', rest @ ..] if !rest.is_empty() && rest.len() <= 2 && rest.iter().all(u8::is_ascii_digit) => {
                let n: u8 = upper[1..].parse().ok()?;
                (1..=24).contains(&n).then_some(Key::F(n))
            }
            _ => None,
        }
    }

    /// Windows virtual-key code.
    pub fn to_vk(self) -> u16 {
        match self {
            Key::Letter(c) | Key::Digit(c) => u16::from(c),
            Key::F(n) => 0x70 + u16::from(n) - 1, // VK_F1 = 0x70
        }
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Key::Letter(c) | Key::Digit(c) => write!(f, "{}", *c as char),
            Key::F(n) => write!(f, "F{n}"),
        }
    }
}

/// A Pause/Reset/Finish hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionHotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl ActionHotkey {
    /// Parses `Ctrl+Shift+P` style text: a `+`-joined list of one or more
    /// modifiers (`Ctrl`, `Shift`, `Alt`) and exactly one key (`A`–`Z`,
    /// `0`–`9`, `F1`–`F24`), case-insensitive, whitespace around parts
    /// ignored. An empty (or blank) text is `Ok(None)`: the hotkey is
    /// disabled. Errors are messages for the Settings window.
    pub fn parse(text: &str) -> Result<Option<ActionHotkey>, String> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        let mut key = None;
        for part in text.split('+') {
            let part = part.trim();
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                "" => return Err("Use Ctrl, Shift or Alt plus one key, e.g. Ctrl+Shift+P.".into()),
                _ => {
                    let k = Key::parse(part).ok_or_else(|| {
                        format!("Unknown key \u{201c}{part}\u{201d}: use A\u{2013}Z, 0\u{2013}9 or F1\u{2013}F24.")
                    })?;
                    if key.replace(k).is_some() {
                        return Err("Use exactly one key besides the modifiers.".into());
                    }
                }
            }
        }
        let key = key.ok_or("Add one key besides the modifiers, e.g. Ctrl+Shift+P.")?;
        if !(ctrl || shift || alt) {
            return Err("Add at least one modifier: Ctrl, Shift or Alt.".into());
        }
        Ok(Some(ActionHotkey { ctrl, shift, alt, key }))
    }
}

impl std::fmt::Display for ActionHotkey {
    /// Canonical form, e.g. `Ctrl+Shift+P`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")] {
            if on {
                f.write_str(name)?;
            }
        }
        write!(f, "{}", self.key)
    }
}

/// The Act Timer's three hotkeys; `None` = disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActTimerHotkeys {
    pub pause: Option<ActionHotkey>,
    pub reset: Option<ActionHotkey>,
    pub finish: Option<ActionHotkey>,
}

impl Default for ActTimerHotkeys {
    /// `Ctrl+Shift+P`, `Ctrl+Shift+R`, `Ctrl+Shift+F`.
    fn default() -> Self {
        let key = |c: u8| {
            Some(ActionHotkey {
                ctrl: true,
                shift: true,
                alt: false,
                key: Key::Letter(c),
            })
        };
        ActTimerHotkeys {
            pause: key(b'P'),
            reset: key(b'R'),
            finish: key(b'F'),
        }
    }
}

impl ActTimerHotkeys {
    /// If two actions have the same hotkey, the first in the order pause,
    /// reset, finish keeps it and the others are disabled.
    pub fn deduplicated(mut self) -> Self {
        if self.reset.is_some() && self.reset == self.pause {
            self.reset = None;
        }
        if self.finish.is_some() && (self.finish == self.pause || self.finish == self.reset) {
            self.finish = None;
        }
        self
    }

    /// In the order pause, reset, finish.
    pub fn all(&self) -> [Option<ActionHotkey>; 3] {
        [self.pause, self.reset, self.finish]
    }
}

/// How an action hotkey fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyKind {
    /// Fires on the transition from not matching to matching.
    Press,
    /// Fires once after being matched continuously for [`HOLD_FIRE_MS`].
    Hold,
}

/// Hold feedback is shown after this long.
pub const HOLD_FEEDBACK_MS: u64 = 150;
/// A hold hotkey fires after this long.
pub const HOLD_FIRE_MS: u64 = 1000;

/// What one poll of a hotkey produced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HotkeyPoll {
    pub fired: bool,
    /// Show the hold feedback (hold hotkeys only).
    pub holding: bool,
}

/// Press/hold timing for one action hotkey, fed with "does the hotkey match
/// now" every poll (pure, so it is unit-tested without key input).
#[derive(Debug, Clone)]
pub struct HotkeyTracker {
    kind: HotkeyKind,
    was_matching: bool,
    held_since: Option<u64>,
    fired: bool,
}

impl HotkeyTracker {
    pub fn new(kind: HotkeyKind) -> Self {
        HotkeyTracker {
            kind,
            was_matching: false,
            held_since: None,
            fired: false,
        }
    }

    pub fn update(&mut self, matching: bool, now_ms: u64) -> HotkeyPoll {
        let was = std::mem::replace(&mut self.was_matching, matching);
        match self.kind {
            HotkeyKind::Press => HotkeyPoll {
                fired: matching && !was,
                holding: false,
            },
            HotkeyKind::Hold => {
                if !matching {
                    self.held_since = None;
                    self.fired = false;
                    return HotkeyPoll::default();
                }
                let since = *self.held_since.get_or_insert(now_ms);
                if self.fired {
                    return HotkeyPoll::default(); // release before it fires again
                }
                let held = now_ms.saturating_sub(since);
                if held >= HOLD_FIRE_MS {
                    self.fired = true;
                    return HotkeyPoll {
                        fired: true,
                        holding: false,
                    };
                }
                HotkeyPoll {
                    fired: false,
                    holding: held >= HOLD_FEEDBACK_MS,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ctrl: bool, shift: bool, alt: bool) -> MoveHotkey {
        MoveHotkey { ctrl, shift, alt }
    }

    #[test]
    fn default_is_ctrl_shift() {
        assert_eq!(MoveHotkey::default(), key(true, true, false));
    }

    #[test]
    fn parses_modifier_lists_case_insensitively() {
        assert_eq!(MoveHotkey::parse("Ctrl+Shift"), Some(key(true, true, false)));
        assert_eq!(MoveHotkey::parse("shift+CTRL"), Some(key(true, true, false)));
        assert_eq!(MoveHotkey::parse("Alt"), Some(key(false, false, true)));
        assert_eq!(MoveHotkey::parse(" ctrl + alt "), Some(key(true, false, true)));
        assert_eq!(MoveHotkey::parse("Ctrl+Shift+Alt"), Some(key(true, true, true)));
        assert_eq!(MoveHotkey::parse("Ctrl+ctrl"), Some(key(true, false, false)));
    }

    #[test]
    fn rejects_invalid_values() {
        for text in ["", " ", "+", "Ctrl+", "+Shift", "Ctrl++Shift", "Control", "Win", "Ctrl+A", "Ctrl Shift"] {
            assert_eq!(MoveHotkey::parse(text), None, "{text:?}");
            assert_eq!(MoveHotkey::parse_or_default(text), MoveHotkey::default(), "{text:?}");
        }
    }

    // Action hotkeys.

    fn hk(text: &str) -> ActionHotkey {
        ActionHotkey::parse(text).unwrap().unwrap()
    }

    #[test]
    fn action_hotkey_valid_values() {
        let p = hk("Ctrl+Shift+P");
        assert_eq!((p.ctrl, p.shift, p.alt, p.key), (true, true, false, Key::Letter(b'P')));
        assert_eq!(p.to_string(), "Ctrl+Shift+P");
        assert_eq!(hk("Alt+5").key, Key::Digit(b'5'));
        assert_eq!(hk("Shift+F12").key, Key::F(12));
        assert_eq!(hk("Ctrl+F24").key, Key::F(24));
        assert_eq!(hk("Ctrl+Shift+Alt+Z").to_string(), "Ctrl+Shift+Alt+Z");
    }

    #[test]
    fn action_hotkey_case_and_whitespace() {
        assert_eq!(hk("ctrl + alt + f9"), hk("Ctrl+Alt+F9"));
        assert_eq!(hk("  SHIFT+ctrl +p "), hk("Ctrl+Shift+P"));
        assert_eq!(hk("shift+ctrl+p").to_string(), "Ctrl+Shift+P");
    }

    #[test]
    fn action_hotkey_empty_is_disabled() {
        assert_eq!(ActionHotkey::parse(""), Ok(None));
        assert_eq!(ActionHotkey::parse("   "), Ok(None));
    }

    #[test]
    fn action_hotkey_invalid_values() {
        for text in [
            "P",              // missing modifier
            "Ctrl+Shift",     // no key
            "Ctrl+P+Q",       // two keys
            "Ctrl+F25",       // unknown key
            "Ctrl+F0",
            "Ctrl+Space",
            "Win+P",
            "Ctrl++P",
            "Ctrl+",
            "Ctrl+Shift+PP",
        ] {
            assert!(ActionHotkey::parse(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn action_hotkey_virtual_keys() {
        assert_eq!(hk("Ctrl+P").key.to_vk(), 0x50);
        assert_eq!(hk("Ctrl+0").key.to_vk(), 0x30);
        assert_eq!(hk("Ctrl+F1").key.to_vk(), 0x70);
        assert_eq!(hk("Ctrl+F24").key.to_vk(), 0x87);
    }

    #[test]
    fn duplicates_keep_the_first_in_order() {
        let p = Some(hk("Ctrl+Shift+P"));
        let r = Some(hk("Ctrl+Shift+R"));
        let d = ActTimerHotkeys { pause: p, reset: p, finish: p }.deduplicated();
        assert_eq!(d.all(), [p, None, None]);
        let d = ActTimerHotkeys { pause: None, reset: r, finish: r }.deduplicated();
        assert_eq!(d.all(), [None, r, None]);
        let d = ActTimerHotkeys { pause: None, reset: None, finish: None }.deduplicated();
        assert_eq!(d.all(), [None, None, None]);
        assert_eq!(ActTimerHotkeys::default().deduplicated(), ActTimerHotkeys::default());
    }

    #[test]
    fn press_fires_on_transition_only() {
        let mut t = HotkeyTracker::new(HotkeyKind::Press);
        assert!(!t.update(false, 0).fired);
        assert!(t.update(true, 50).fired);
        assert!(!t.update(true, 100).fired); // still held
        assert!(!t.update(false, 150).fired);
        assert!(t.update(true, 200).fired);
    }

    #[test]
    fn hold_shows_feedback_then_fires_once() {
        let mut t = HotkeyTracker::new(HotkeyKind::Hold);
        assert_eq!(t.update(true, 0), HotkeyPoll { fired: false, holding: false });
        assert_eq!(t.update(true, 100), HotkeyPoll { fired: false, holding: false });
        assert_eq!(t.update(true, 150), HotkeyPoll { fired: false, holding: true });
        assert_eq!(t.update(true, 950), HotkeyPoll { fired: false, holding: true });
        assert_eq!(t.update(true, 1000), HotkeyPoll { fired: true, holding: false });
        // Held on: nothing more until released.
        assert_eq!(t.update(true, 3000), HotkeyPoll::default());
        assert_eq!(t.update(false, 3050), HotkeyPoll::default());
        assert_eq!(t.update(true, 3100), HotkeyPoll::default());
        assert!(t.update(true, 4100).fired);
    }

    #[test]
    fn hold_released_early_is_cancelled_silently() {
        let mut t = HotkeyTracker::new(HotkeyKind::Hold);
        t.update(true, 0);
        assert!(t.update(true, 900).holding);
        assert_eq!(t.update(false, 950), HotkeyPoll::default());
        // A new hold starts from zero.
        assert!(!t.update(true, 1000).holding);
        assert!(!t.update(true, 1950).fired);
        assert!(t.update(true, 2000).fired);
    }
}
