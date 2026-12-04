//! The move hotkey (spec 0001, "Window behaviour" and "Persistence"): the
//! modifier keys that, while held, make the Overlay draggable. Configured as
//! `moveHotkey` in `config.json`, e.g. `"Ctrl+Shift"` or `"alt"`.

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

    /// Compact encoding for sharing between threads (e.g. in an atomic).
    pub fn to_bits(self) -> u8 {
        self.ctrl as u8 | (self.shift as u8) << 1 | (self.alt as u8) << 2
    }

    /// Inverse of [`MoveHotkey::to_bits`]; no modifier at all means the default.
    pub fn from_bits(bits: u8) -> Self {
        let key = MoveHotkey {
            ctrl: bits & 1 != 0,
            shift: bits & 2 != 0,
            alt: bits & 4 != 0,
        };
        if key.to_bits() == 0 {
            Self::default()
        } else {
            key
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

    #[test]
    fn bits_round_trip() {
        for text in ["Ctrl", "Shift", "Alt", "Ctrl+Shift", "Ctrl+Alt", "Shift+Alt", "Ctrl+Shift+Alt"] {
            let k = MoveHotkey::parse(text).unwrap();
            assert_eq!(MoveHotkey::from_bits(k.to_bits()), k, "{text}");
        }
        assert_eq!(MoveHotkey::from_bits(0), MoveHotkey::default());
    }
}
