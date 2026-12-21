//! The configuration file (`config.toml`).

use crate::hotkey::{Hotkey, Modifiers};
use serde::Deserialize;

/// Written when no configuration file exists. Must match the defaults.
pub const TEMPLATE: &str = "\
# ScreenShift configuration
# After editing, choose \"Reload settings\" from the tray menu to apply the changes.

[hotkeys]
# Press the hotkey, then type two monitor numbers (Esc cancels).
# Available keys: Ctrl, Alt, Shift, Win combined with A-Z, 0-9, F1-F24
move = \"Ctrl+Alt+Shift+M\"  # move all windows: from, to
swap = \"Ctrl+Alt+Shift+S\"  # swap all windows: first, second
";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub hotkeys: Hotkeys,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    #[serde(rename = "move")]
    pub move_all: Hotkey,
    pub swap: Hotkey,
}

impl Default for Hotkeys {
    fn default() -> Self {
        let modifiers = Modifiers::CTRL.with(Modifiers::ALT).with(Modifiers::SHIFT);
        Self {
            move_all: Hotkey { modifiers, key: u16::from(b'M') },
            swap: Hotkey { modifiers, key: u16::from(b'S') },
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}');
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if config.hotkeys.move_all == config.hotkeys.swap {
            return Err(format!("move and swap are both assigned to {}", config.hotkeys.swap));
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_means_defaults() {
        assert_eq!(Config::parse(""), Ok(Config::default()));
    }

    #[test]
    fn template_matches_defaults() {
        assert_eq!(Config::parse(TEMPLATE), Ok(Config::default()));
    }

    #[test]
    fn partial_file_overrides_only_what_it_names() {
        let c = Config::parse("[hotkeys]\nswap = \"Win+F9\"").unwrap();
        assert_eq!(c.hotkeys.swap.to_string(), "Win+F9");
        assert_eq!(c.hotkeys.move_all, Config::default().hotkeys.move_all);
    }

    #[test]
    fn utf8_bom_is_accepted() {
        assert_eq!(Config::parse(&format!("\u{feff}{TEMPLATE}")), Ok(Config::default()));
    }

    #[test]
    fn typos_bad_keys_and_duplicates_are_reported() {
        assert!(Config::parse("[hotkeys]\nmvoe = \"Win+F9\"").unwrap_err().contains("mvoe"));
        assert!(Config::parse("[hotkeys]\nmove = \"Hyper+M\"").unwrap_err().contains("Hyper"));
        assert!(Config::parse("[hotkeys]\nmove = \"Win+F9\"\nswap = \"Win+F9\"").is_err());
    }
}
