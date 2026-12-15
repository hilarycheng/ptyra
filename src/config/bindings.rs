use super::{ConfigError, error};
use crate::keymap::Modifiers;
use kbvm::{Keysym, ModifierMask};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingAction {
    Copy,
    Paste,
    ImeToggle,
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
    FontIncrease,
    FontDecrease,
    FontReset,
}
pub(super) const NAMES: [&str; 14] = [
    "copy",
    "paste",
    "ime_toggle",
    "new_tab",
    "close_tab",
    "next_tab",
    "previous_tab",
    "scroll_page_up",
    "scroll_page_down",
    "scroll_top",
    "scroll_bottom",
    "font_increase",
    "font_decrease",
    "font_reset",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    modifiers: u32,
    keysym: u32,
}

impl Shortcut {
    pub(super) fn parse(text: &str) -> Result<Self, ConfigError> {
        let invalid = || error("bindings", "invalid shortcut");
        if text.len() > 128 {
            return Err(invalid());
        }
        let mut parts = text.split('+').map(str::trim).peekable();
        let mut modifiers = 0;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                let name = part.to_ascii_lowercase();
                let symbol = Keysym::from_str_insensitive(&name).ok_or_else(invalid)?;
                return Ok(Self {
                    modifiers,
                    keysym: symbol.to_lowercase().0,
                });
            }
            let mask = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ModifierMask::CONTROL.0,
                "shift" => ModifierMask::SHIFT.0,
                "alt" => ModifierMask::ALT.0,
                "super" => ModifierMask::SUPER.0,
                _ => return Err(invalid()),
            };
            if modifiers & mask != 0 {
                return Err(invalid());
            }
            modifiers |= mask;
        }
        Err(invalid())
    }

    pub fn matches(&self, modifiers: Modifiers, keysym: u32) -> bool {
        let mask = ModifierMask::CONTROL.0
            | ModifierMask::SHIFT.0
            | ModifierMask::ALT.0
            | ModifierMask::SUPER.0;
        let canonical = Keysym(keysym).to_lowercase().0;
        modifiers.effective() & mask == self.modifiers && canonical == self.keysym
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (modifier, label) in [
            (ModifierMask::CONTROL, "Ctrl+"),
            (ModifierMask::SHIFT, "Shift+"),
            (ModifierMask::ALT, "Alt+"),
            (ModifierMask::SUPER, "Super+"),
        ] {
            if self.modifiers & modifier.0 != 0 {
                f.write_str(label)?;
            }
        }
        write!(f, "{}", Keysym(self.keysym))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcuts(Vec<Shortcut>);

impl Shortcuts {
    pub(super) fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut keys = Vec::new();
        for part in text.split(',') {
            let key = Shortcut::parse(part.trim())?;
            if keys.len() == 8 || keys.contains(&key) {
                return Err(error("bindings", "expected 1 to 8 distinct shortcuts"));
            }
            keys.push(key);
        }
        Ok(Self(keys))
    }

    pub fn matches(&self, modifiers: Modifiers, keysym: u32) -> bool {
        self.0.iter().any(|key| key.matches(modifiers, keysym))
    }
}

impl std::fmt::Display for Shortcuts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, key) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{key}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bindings(pub(super) [Shortcuts; NAMES.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Self(
            [
                "Ctrl+Shift+c, Ctrl+Insert",
                "Ctrl+Shift+v, Shift+Insert",
                "Ctrl+space",
                "Ctrl+Shift+t",
                "Ctrl+Shift+w",
                "Ctrl+Tab, Ctrl+Page_Down",
                "Ctrl+Shift+Tab, Ctrl+Page_Up",
                "Shift+Page_Up",
                "Shift+Page_Down",
                "Shift+Home",
                "Shift+End",
                "Ctrl+equal, Ctrl+plus, Ctrl+KP_Add",
                "Ctrl+minus, Ctrl+KP_Subtract",
                "Ctrl+0, Ctrl+KP_0",
            ]
            .map(|text| Shortcuts::parse(text).expect("built-in shortcut")),
        )
    }
}

impl Bindings {
    pub(crate) fn action(
        &self,
        modifiers: Modifiers,
        symbols: &[u32],
        base: &[u32],
    ) -> Option<BindingAction> {
        let matches = |action, symbols: &[u32]| {
            symbols
                .iter()
                .any(|symbol| self.get(action).matches(modifiers, *symbol))
        };
        if matches(BindingAction::ImeToggle, symbols) || matches(BindingAction::ImeToggle, base) {
            return None;
        }
        let actions = [
            BindingAction::Copy,
            BindingAction::Paste,
            BindingAction::NewTab,
            BindingAction::CloseTab,
            BindingAction::NextTab,
            BindingAction::PreviousTab,
            BindingAction::ScrollPageUp,
            BindingAction::ScrollPageDown,
            BindingAction::ScrollTop,
            BindingAction::ScrollBottom,
            BindingAction::FontIncrease,
            BindingAction::FontDecrease,
            BindingAction::FontReset,
        ];
        actions
            .iter()
            .copied()
            .find(|action| matches(*action, symbols))
            .or_else(|| {
                actions
                    .iter()
                    .copied()
                    .find(|action| matches(*action, base))
            })
            .or_else(|| {
                // 部分鍵盤需要 Shift 先打到 +，明確綁定先於呢個別名。
                if !modifiers.shift() || !modifiers.ctrl() || !symbols.contains(&u32::from(b'+')) {
                    return None;
                }
                let unshifted = Modifiers {
                    depressed: modifiers.effective() & !ModifierMask::SHIFT.0,
                    ..Default::default()
                };
                self.get(BindingAction::FontIncrease)
                    .matches(unshifted, u32::from(b'+'))
                    .then_some(BindingAction::FontIncrease)
            })
    }

    pub fn get(&self, action: BindingAction) -> &Shortcuts {
        &self.0[action as usize]
    }

    pub(super) fn from_value(value: &toml::Value) -> Result<Self, ConfigError> {
        let table = value
            .as_table()
            .ok_or_else(|| error("bindings", "expected table"))?;
        let mut bindings = Self::default();
        for (name, value) in table {
            let index = NAMES
                .iter()
                .position(|known| *known == name)
                .ok_or_else(|| error("bindings", "unknown action"))?;
            bindings.0[index] = match value {
                toml::Value::String(text) => Shortcuts(vec![Shortcut::parse(text)?]),
                toml::Value::Array(values) if (1..=8).contains(&values.len()) => {
                    let mut keys = Vec::new();
                    for value in values {
                        let key = Shortcut::parse(
                            value
                                .as_str()
                                .ok_or_else(|| error("bindings", "expected shortcut string"))?,
                        )?;
                        if keys.contains(&key) {
                            return Err(error("bindings", "duplicate shortcut"));
                        }
                        keys.push(key);
                    }
                    Shortcuts(keys)
                }
                _ => return Err(error("bindings", "expected 1 to 8 shortcuts")),
            };
        }
        bindings.validate()?;
        Ok(bindings)
    }

    pub(super) fn validate(&self) -> Result<(), ConfigError> {
        if self.conflict().is_some() {
            return Err(error(
                "bindings",
                "duplicate shortcut including reserved IME toggle",
            ));
        }
        Ok(())
    }

    pub(super) fn conflict(&self) -> Option<(usize, usize)> {
        self.0.iter().enumerate().find_map(|(index, shortcut)| {
            self.0[..index]
                .iter()
                .position(|other| shortcut.0.iter().any(|key| other.0.contains(key)))
                .map(|other| (other, index))
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::config::Config;
    #[test]
    fn multiple_shortcuts_per_action() {
        let parse = |list: &str| Config::from_toml(Some(&format!("[bindings]\ncopy={list}")));
        let bindings = parse("['Alt+x','Alt+y']").unwrap().bindings;
        let mods = crate::keymap::Modifiers {
            depressed: kbvm::ModifierMask::ALT.0,
            ..Default::default()
        };
        for ch in b"xy" {
            assert_eq!(
                bindings.action(mods, &[u32::from(*ch)], &[]),
                Some(super::BindingAction::Copy)
            );
        }
        for invalid in [
            "[]",
            "[1]",
            "['Alt+x','alt+X']",
            "['Alt+x','Ctrl+Space']",
            "['a','b','c','d','e','f','g','h','i']",
        ] {
            assert!(parse(invalid).is_err());
        }
        assert!(parse("'Alt+x'").is_ok());
    }
    #[test]
    fn config_detects_duplicate_shortcuts() {
        assert!(Config::from_toml(Some("[bindings]\nscroll_top=\"Alt+Home\"")).is_ok());
        assert!(Config::from_toml(Some("[bindings]\nscroll_bottom=\"Ctrl+Space\"")).is_err());
        let defaults = super::Bindings::default();
        let binding = defaults.get(super::BindingAction::Paste);
        let mods = crate::keymap::Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0 | kbvm::ModifierMask::SHIFT.0,
            ..Default::default()
        };
        assert!(binding.matches(mods, b'V' as u32));
        assert!(!binding.matches(Default::default(), b'v' as u32));
        for source in [
            "[bindings]\nnew_tab='Shift+Control+v'",
            "[bindings]\npaste='Ctrl+Space'",
            "[bindings]\ncopy='Alt+x'\nclose_tab='alt+X'",
        ] {
            assert_eq!(
                Config::from_toml(Some(source)).unwrap_err().field,
                "bindings"
            );
        }
        assert!(
            Config::from_toml(Some(
                "[bindings]\npaste='Ctrl+Alt+p'\nime_toggle='Alt+Space'"
            ))
            .is_ok()
        );
        for source in [
            "[bindings]\npaste='Ctrl+Ctrl+v'",
            "[bindings]\npaste='Ctrl+NotAKey'",
            "[bindings]\nunknown='Alt+x'",
            "bindings=42",
        ] {
            assert!(Config::from_toml(Some(source)).is_err());
        }
    }
}
