//! Parsing of hotkeys written like `Ctrl+Alt+Shift+M`.

use serde::Deserialize;
use std::fmt;
use std::str::FromStr;

/// Same values as the Win32 `MOD_*` constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers(pub u32);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const ALT: Self = Self(1);
    pub const CTRL: Self = Self(2);
    pub const SHIFT: Self = Self(4);
    pub const WIN: Self = Self(8);

    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Hotkey {
    pub modifiers: Modifiers,
    /// Virtual key code.
    pub key: u16,
}

const VK_F1: u16 = 0x70;
const VK_F24: u16 = 0x87;

fn parse_key(token: &str) -> Option<u16> {
    let upper = token.to_ascii_uppercase();
    match upper.as_bytes() {
        // Virtual key codes of letters and digits equal their ASCII codes.
        [c @ (b'A'..=b'Z' | b'0'..=b'9')] => Some(u16::from(*c)),
        [b'F', ..] => match upper[1..].parse() {
            Ok(n @ 1..=24) => Some(VK_F1 + n - 1),
            _ => None,
        },
        _ => None,
    }
}

impl FromStr for Hotkey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        for token in s.split('+').map(str::trim) {
            let modifier = match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Some(Modifiers::CTRL),
                "alt" => Some(Modifiers::ALT),
                "shift" => Some(Modifiers::SHIFT),
                "win" => Some(Modifiers::WIN),
                _ => None,
            };
            if let Some(m) = modifier {
                modifiers = modifiers.with(m);
            } else if key.is_some() {
                return Err(format!("hotkey \"{s}\" has more than one non-modifier key"));
            } else {
                key =
                    Some(parse_key(token).ok_or_else(|| {
                        format!("hotkey \"{s}\" contains an unknown key: {token}")
                    })?);
            }
        }
        let key = key.ok_or_else(|| format!("hotkey \"{s}\" needs a non-modifier key"))?;
        let strong = modifiers.has(Modifiers::CTRL.with(Modifiers::ALT).with(Modifiers::WIN));
        if !strong && !(VK_F1..=VK_F24).contains(&key) {
            return Err(format!("hotkey \"{s}\" must include Ctrl, Alt or Win"));
        }
        Ok(Self { modifiers, key })
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (modifier, name) in [
            (Modifiers::CTRL, "Ctrl"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::SHIFT, "Shift"),
            (Modifiers::WIN, "Win"),
        ] {
            if self.modifiers.has(modifier) {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            VK_F1..=VK_F24 => write!(f, "F{}", self.key - VK_F1 + 1),
            key => write!(f, "{}", char::from(key as u8)),
        }
    }
}

impl TryFrom<String> for Hotkey {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAS: Modifiers = Modifiers::CTRL.with(Modifiers::ALT).with(Modifiers::SHIFT);

    #[test]
    fn parses_modifiers_and_key_ignoring_case_and_spaces() {
        let expected = Hotkey { modifiers: CAS, key: b'M' as u16 };
        assert_eq!("Ctrl+Alt+Shift+M".parse(), Ok(expected));
        assert_eq!(" shift + control+ALT + m ".parse(), Ok(expected));
    }

    #[test]
    fn parses_digits_and_function_keys() {
        assert_eq!("Win+1".parse(), Ok(Hotkey { modifiers: Modifiers::WIN, key: 0x31 }));
        assert_eq!("F13".parse(), Ok(Hotkey { modifiers: Modifiers::NONE, key: 0x7C }));
        assert_eq!("Alt+F24".parse(), Ok(Hotkey { modifiers: Modifiers::ALT, key: 0x87 }));
    }

    #[test]
    fn rejects_malformed_input() {
        for s in ["", "Ctrl", "Ctrl+", "Ctrl+M+S", "Hyper+M", "Ctrl+F25", "Ctrl+F0", "Ctrl+é"] {
            assert!(s.parse::<Hotkey>().is_err(), "{s:?}");
        }
    }

    #[test]
    fn plain_letters_need_a_modifier() {
        // Without a modifier they would swallow ordinary typing.
        assert!("M".parse::<Hotkey>().is_err());
        assert!("Shift+M".parse::<Hotkey>().is_err());
        assert!("5".parse::<Hotkey>().is_err());
    }

    #[test]
    fn display_round_trips() {
        for s in ["Ctrl+Alt+Shift+M", "Win+1", "F13", "Ctrl+F2"] {
            assert_eq!(s.parse::<Hotkey>().unwrap().to_string(), s);
        }
    }
}
