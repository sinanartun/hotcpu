//! The shortcut that hides and shows the widgets, written like "Ctrl+Alt+H" in the settings.

use std::fmt;

/// A key by its Windows virtual key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Programs commonly use it themselves.
    NotAllowed,
    /// It types a character on one of the keyboards.
    TypesCharacter,
}

const F1: u16 = 0x70;
const F4: u16 = 0x73;
const F12: u16 = 0x7B;
const F13: u16 = 0x7C;
const F24: u16 = 0x87;
const PAUSE: u16 = 0x13;
const SCROLL_LOCK: u16 = 0x91;

const NAMED: [(u16, &str); 11] = [
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (PAUSE, "Pause"),
    (SCROLL_LOCK, "ScrollLock"),
    (0x2D, "Insert"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x26, "Up"),
    (0x28, "Down"),
    (0x25, "Left"),
    (0x27, "Right"),
];

/// The name of a key that can be in a shortcut.
fn name(key: u16) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(key as u8).into()),
        F1..=F24 => Some(format!("F{}", key - F1 + 1)),
        _ => NAMED.iter().find(|(k, _)| *k == key).map(|(_, n)| (*n).into()),
    }
}

impl Hotkey {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<_> = text.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
        let last = parts.pop()?;
        let mut hotkey = Hotkey::default();
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => hotkey.ctrl = true,
                "alt" => hotkey.alt = true,
                "shift" => hotkey.shift = true,
                _ => return None,
            }
        }
        hotkey.key = (0..=0xFF).find(|&k| name(k).is_some_and(|n| n.eq_ignore_ascii_case(last)))?;
        Some(hotkey)
    }

    /// A global shortcut takes the keys away from every other program, so combinations that
    /// programs commonly use themselves are refused: Ctrl+C, Ctrl+Shift+T, Alt+F4 and so on.
    pub fn check(&self, types_character: impl Fn(&Hotkey) -> bool) -> Result<(), Problem> {
        name(self.key).ok_or(Problem::NotAllowed)?;
        match self.key {
            PAUSE | SCROLL_LOCK | F13..=F24 => Ok(()),
            F1..=F12 => {
                let closes_windows = self.key == F4 && !(self.ctrl && self.alt);
                if (self.ctrl || self.alt) && !closes_windows { Ok(()) } else { Err(Problem::NotAllowed) }
            }
            _ if !self.alt || !(self.ctrl || self.shift) => Err(Problem::NotAllowed),
            // Ctrl+Alt is AltGr: on a Turkish keyboard Ctrl+Alt+Q types "@".
            _ if self.ctrl && types_character(self) => Err(Problem::TypesCharacter),
            _ => Ok(()),
        }
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, modifier) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if held {
                f.write_str(modifier)?;
            }
        }
        f.write_str(&name(self.key).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str, types_character: bool) -> Result<(), Problem> {
        Hotkey::parse(text).unwrap().check(|_| types_character)
    }

    #[test]
    fn allowed_shortcuts_round_trip_as_text() {
        for text in
            ["Ctrl+Alt+H", "Ctrl+Alt+Shift+7", "Alt+Shift+W", "Ctrl+F9", "Ctrl+Alt+PageDown", "ScrollLock", "F13"]
        {
            assert_eq!(Hotkey::parse(text).unwrap().to_string(), text);
            assert_eq!(check(text, false), Ok(()), "{text}");
        }
        assert_eq!(Hotkey::parse(" shift + CTRL+ctrl + pagedown").unwrap().to_string(), "Ctrl+Shift+PageDown");
    }

    #[test]
    fn common_shortcuts_are_refused() {
        for text in ["H", "Ctrl+C", "Ctrl+Shift+T", "Alt+Left", "F5", "Shift+F10", "Alt+F4", "Ctrl+F4"] {
            assert_eq!(check(text, false), Err(Problem::NotAllowed), "{text}");
        }
    }

    #[test]
    fn altgr_characters_are_refused_only_with_ctrl_alt() {
        assert_eq!(check("Ctrl+Alt+Q", true), Err(Problem::TypesCharacter));
        assert_eq!(check("Alt+Shift+Q", true), Ok(()));
    }

    #[test]
    fn unreadable_text_means_off() {
        for text in ["", "+", "Ctrl", "Win+H", "Ctrl+Alt+Banana"] {
            assert_eq!(Hotkey::parse(text), None, "{text}");
        }
    }
}
