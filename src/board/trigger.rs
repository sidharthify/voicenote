// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt;
use std::str::FromStr;

use iced::keyboard::Modifiers;
use iced::keyboard::key::{Code, Physical};
use serde::{Deserialize, Serialize};

// a key combination, stored as modifiers plus the physical key's code name,
// like "Ctrl+Shift+KeyA". that one string feeds the x11 backend as is and is
// turned into the xdg shortcut format for the portal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Trigger {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    code: String,
}

const NAMED: [(&str, &str, &str); 22] = [
    ("Space", "space", "Space"),
    ("Tab", "Tab", "Tab"),
    ("Enter", "Return", "Enter"),
    ("Backspace", "BackSpace", "Backspace"),
    ("Insert", "Insert", "Insert"),
    ("Delete", "Delete", "Delete"),
    ("Home", "Home", "Home"),
    ("End", "End", "End"),
    ("PageUp", "Page_Up", "Page Up"),
    ("PageDown", "Page_Down", "Page Down"),
    ("ArrowUp", "Up", "Up"),
    ("ArrowDown", "Down", "Down"),
    ("ArrowLeft", "Left", "Left"),
    ("ArrowRight", "Right", "Right"),
    ("Minus", "minus", "-"),
    ("Equal", "equal", "="),
    ("BracketLeft", "bracketleft", "["),
    ("BracketRight", "bracketright", "]"),
    ("Semicolon", "semicolon", ";"),
    ("Comma", "comma", ","),
    ("Period", "period", "."),
    ("Slash", "slash", "/"),
];

impl Trigger {
    // modifier keys on their own and keys with no portal name don't count,
    // so capture waits for a real key.
    pub fn from_key(modifiers: Modifiers, key: Physical) -> Option<Self> {
        let Physical::Code(code) = key else {
            return None;
        };
        if is_modifier(code) {
            return None;
        }
        let trigger = Self {
            ctrl: modifiers.control(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            logo: modifiers.logo(),
            code: format!("{code:?}"),
        };
        trigger.keysym().map(|_| trigger)
    }

    // the "shortcuts" xdg format the GlobalShortcuts portal takes.
    pub fn xdg(&self) -> String {
        let mut parts: Vec<&str> = self
            .modifiers()
            .into_iter()
            .map(|name| match name {
                "Ctrl" => "CTRL",
                "Alt" => "ALT",
                "Shift" => "SHIFT",
                _ => "LOGO",
            })
            .collect();
        let keysym = self.keysym().unwrap_or_default();
        parts.push(&keysym);
        parts.join("+")
    }

    fn modifiers(&self) -> Vec<&'static str> {
        [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.logo, "Super"),
        ]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect()
    }

    fn keysym(&self) -> Option<String> {
        let code = self.code.as_str();
        if let Some((_, keysym, _)) = NAMED.iter().find(|(name, _, _)| *name == code) {
            return Some((*keysym).to_owned());
        }
        if let Some(letter) = code.strip_prefix("Key") {
            return Some(letter.to_lowercase());
        }
        if let Some(digit) = code.strip_prefix("Digit") {
            return Some(digit.to_owned());
        }
        if let Some(digit) = code.strip_prefix("Numpad")
            && digit.len() == 1
        {
            return Some(format!("KP_{digit}"));
        }
        let function = code.strip_prefix('F')?;
        function
            .parse::<u8>()
            .is_ok_and(|number| (1..=24).contains(&number))
            .then(|| code.to_owned())
    }

    fn key_label(&self) -> String {
        let code = self.code.as_str();
        if let Some((_, _, label)) = NAMED.iter().find(|(name, _, _)| *name == code) {
            return (*label).to_owned();
        }
        ["Key", "Digit"]
            .iter()
            .find_map(|prefix| code.strip_prefix(prefix))
            .map(str::to_owned)
            .or_else(|| code.strip_prefix("Numpad").map(|key| format!("Num {key}")))
            .unwrap_or_else(|| code.to_owned())
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<String> = self.modifiers().into_iter().map(str::to_owned).collect();
        parts.push(self.key_label());
        parts.join("+")
    }
}

fn is_modifier(code: Code) -> bool {
    matches!(
        code,
        Code::ControlLeft
            | Code::ControlRight
            | Code::AltLeft
            | Code::AltRight
            | Code::ShiftLeft
            | Code::ShiftRight
            | Code::SuperLeft
            | Code::SuperRight
            | Code::Meta
    )
}

impl fmt::Display for Trigger {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut parts = self.modifiers();
        parts.push(&self.code);
        f.write_str(&parts.join("+"))
    }
}

impl FromStr for Trigger {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut parts: Vec<&str> = value.split('+').collect();
        let code = parts.pop().unwrap_or_default().to_owned();
        let trigger = Self {
            ctrl: parts.contains(&"Ctrl"),
            alt: parts.contains(&"Alt"),
            shift: parts.contains(&"Shift"),
            logo: parts.contains(&"Super"),
            code,
        };
        match trigger.keysym() {
            Some(_) => Ok(trigger),
            None => Err(format!("{value} isn't a key voicenote can bind")),
        }
    }
}

impl TryFrom<String> for Trigger {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Trigger> for String {
    fn from(trigger: Trigger) -> Self {
        trigger.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(modifiers: Modifiers, code: Code) -> Option<Trigger> {
        Trigger::from_key(modifiers, Physical::Code(code))
    }

    #[test]
    fn captures_combination() {
        let trigger = trigger(Modifiers::CTRL | Modifiers::SHIFT, Code::KeyA).unwrap();
        assert_eq!(trigger.to_string(), "Ctrl+Shift+KeyA");
        assert_eq!(trigger.xdg(), "CTRL+SHIFT+a");
        assert_eq!(trigger.label(), "Ctrl+Shift+A");
    }

    #[test]
    fn modifier_alone_is_not_a_trigger() {
        assert!(trigger(Modifiers::CTRL, Code::ControlLeft).is_none());
    }

    #[test]
    fn maps_digits_numpad_and_function_keys() {
        let keys = [
            (Code::Digit7, "7", "7"),
            (Code::Numpad3, "KP_3", "Num 3"),
            (Code::F9, "F9", "F9"),
            (Code::PageUp, "Page_Up", "Page Up"),
        ];
        for (code, xdg, label) in keys {
            let trigger = trigger(Modifiers::empty(), code).unwrap();
            assert_eq!(trigger.xdg(), xdg);
            assert_eq!(trigger.label(), label);
        }
    }

    #[test]
    fn round_trips_through_text() {
        let trigger = trigger(Modifiers::ALT | Modifiers::LOGO, Code::KeyQ).unwrap();
        assert_eq!(trigger.to_string().parse::<Trigger>(), Ok(trigger));
    }

    #[test]
    fn x11_backend_reads_same_text() {
        let trigger = trigger(Modifiers::CTRL | Modifiers::ALT, Code::Digit1).unwrap();
        assert!(
            trigger
                .to_string()
                .parse::<global_hotkey::hotkey::HotKey>()
                .is_ok()
        );
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!("Ctrl+Gibberish".parse::<Trigger>().is_err());
    }
}
