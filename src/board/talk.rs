// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt;
use std::str::FromStr;

use iced::keyboard::key::Physical;
use iced::mouse;
use serde::{Deserialize, Serialize};

// the key a voice app listens to for push-to-talk. unlike a hotkey it can be
// a lone modifier or a mouse side button, since that's what people bind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TalkKey(&'static Entry);

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    name: &'static str,
    label: &'static str,
    input: Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Key(i32),
    Button(i32),
}

macro_rules! keys {
    ($($name:literal $label:literal $input:expr),* $(,)?) => {
        &[$(Entry { name: $name, label: $label, input: $input }),*]
    };
}

use Input::{Button, Key};

// physical key code names and their linux evdev codes. letters follow the
// key's position, so this matches what a voice app sees on any layout.
const KEYS: &[Entry] = keys![
    "Backquote" "`" Key(41), "Digit1" "1" Key(2), "Digit2" "2" Key(3), "Digit3" "3" Key(4),
    "Digit4" "4" Key(5), "Digit5" "5" Key(6), "Digit6" "6" Key(7), "Digit7" "7" Key(8),
    "Digit8" "8" Key(9), "Digit9" "9" Key(10), "Digit0" "0" Key(11), "Minus" "-" Key(12),
    "Equal" "=" Key(13), "Tab" "Tab" Key(15), "KeyQ" "Q" Key(16), "KeyW" "W" Key(17),
    "KeyE" "E" Key(18), "KeyR" "R" Key(19), "KeyT" "T" Key(20), "KeyY" "Y" Key(21),
    "KeyU" "U" Key(22), "KeyI" "I" Key(23), "KeyO" "O" Key(24), "KeyP" "P" Key(25),
    "BracketLeft" "[" Key(26), "BracketRight" "]" Key(27), "ControlLeft" "Left Ctrl" Key(29),
    "KeyA" "A" Key(30), "KeyS" "S" Key(31), "KeyD" "D" Key(32), "KeyF" "F" Key(33),
    "KeyG" "G" Key(34), "KeyH" "H" Key(35), "KeyJ" "J" Key(36), "KeyK" "K" Key(37),
    "KeyL" "L" Key(38), "Semicolon" ";" Key(39), "Quote" "'" Key(40),
    "ShiftLeft" "Left Shift" Key(42), "Backslash" "\\" Key(43), "KeyZ" "Z" Key(44),
    "KeyX" "X" Key(45), "KeyC" "C" Key(46), "KeyV" "V" Key(47), "KeyB" "B" Key(48),
    "KeyN" "N" Key(49), "KeyM" "M" Key(50), "Comma" "," Key(51), "Period" "." Key(52),
    "Slash" "/" Key(53), "ShiftRight" "Right Shift" Key(54), "AltLeft" "Left Alt" Key(56),
    "Space" "Space" Key(57), "CapsLock" "Caps Lock" Key(58), "F1" "F1" Key(59),
    "F2" "F2" Key(60), "F3" "F3" Key(61), "F4" "F4" Key(62), "F5" "F5" Key(63),
    "F6" "F6" Key(64), "F7" "F7" Key(65), "F8" "F8" Key(66), "F9" "F9" Key(67),
    "F10" "F10" Key(68), "Numpad7" "Num 7" Key(71), "Numpad8" "Num 8" Key(72),
    "Numpad9" "Num 9" Key(73), "Numpad4" "Num 4" Key(75), "Numpad5" "Num 5" Key(76),
    "Numpad6" "Num 6" Key(77), "Numpad1" "Num 1" Key(79), "Numpad2" "Num 2" Key(80),
    "Numpad3" "Num 3" Key(81), "Numpad0" "Num 0" Key(82), "F11" "F11" Key(87),
    "F12" "F12" Key(88), "ControlRight" "Right Ctrl" Key(97), "AltRight" "Right Alt" Key(100),
    "Home" "Home" Key(102), "ArrowUp" "Up" Key(103), "PageUp" "Page Up" Key(104),
    "ArrowLeft" "Left" Key(105), "ArrowRight" "Right" Key(106), "End" "End" Key(107),
    "ArrowDown" "Down" Key(108), "PageDown" "Page Down" Key(109), "Insert" "Insert" Key(110),
    "Delete" "Delete" Key(111), "SuperLeft" "Left Super" Key(125), "F13" "F13" Key(183),
    "F14" "F14" Key(184), "F15" "F15" Key(185), "F16" "F16" Key(186), "F17" "F17" Key(187),
    "F18" "F18" Key(188), "F19" "F19" Key(189), "F20" "F20" Key(190),
    "MouseMiddle" "Middle mouse" Button(0x112), "MouseBack" "Mouse back" Button(0x113),
    "MouseForward" "Mouse forward" Button(0x114),
];

impl TalkKey {
    fn find(name: &str) -> Option<Self> {
        KEYS.iter().find(|entry| entry.name == name).map(Self)
    }

    pub fn from_key(key: Physical) -> Option<Self> {
        let Physical::Code(code) = key else {
            return None;
        };
        Self::find(&format!("{code:?}"))
    }

    pub fn from_button(button: mouse::Button) -> Option<Self> {
        let name = match button {
            mouse::Button::Middle => "MouseMiddle",
            mouse::Button::Back => "MouseBack",
            mouse::Button::Forward => "MouseForward",
            _ => return None,
        };
        Self::find(name)
    }

    pub fn input(&self) -> Input {
        self.0.input
    }

    pub fn label(&self) -> &'static str {
        self.0.label
    }
}

impl fmt::Display for TalkKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0.name)
    }
}

impl FromStr for TalkKey {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::find(name).ok_or_else(|| format!("{name} isn't a push-to-talk key voicenote knows"))
    }
}

impl TryFrom<String> for TalkKey {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        name.parse()
    }
}

impl From<TalkKey> for String {
    fn from(key: TalkKey) -> Self {
        key.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Code;

    #[test]
    fn maps_keys_to_evdev_codes() {
        let cases = [
            (Code::KeyV, 47),
            (Code::KeyQ, 16),
            (Code::Digit0, 11),
            (Code::F12, 88),
            (Code::AltLeft, 56),
            (Code::CapsLock, 58),
        ];
        for (code, evdev) in cases {
            let key = TalkKey::from_key(Physical::Code(code)).unwrap();
            assert_eq!(key.input(), Input::Key(evdev), "{code:?}");
        }
    }

    #[test]
    fn mouse_side_buttons_are_pointer_buttons() {
        let key = TalkKey::from_button(mouse::Button::Back).unwrap();
        assert_eq!(key.input(), Input::Button(0x113));
        assert!(TalkKey::from_button(mouse::Button::Left).is_none());
    }

    #[test]
    fn round_trips_through_text() {
        let key = TalkKey::from_key(Physical::Code(Code::ControlRight)).unwrap();
        assert_eq!(key.to_string().parse::<TalkKey>(), Ok(key.clone()));
        assert_eq!(key.label(), "Right Ctrl");
    }

    #[test]
    fn names_are_unique() {
        for (index, entry) in KEYS.iter().enumerate() {
            assert!(
                KEYS[index + 1..]
                    .iter()
                    .all(|other| other.name != entry.name)
            );
        }
    }
}
