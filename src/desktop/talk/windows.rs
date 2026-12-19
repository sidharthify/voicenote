// SPDX-License-Identifier: GPL-3.0-or-later

use std::mem::size_of;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{XBUTTON1, XBUTTON2};

use super::Event;
use crate::board::{Input, TalkKey};

// the keys past the first 88 that windows tells apart by the extended flag,
// as their evdev code and scancode.
const EXTENDED: [(i32, u16); 13] = [
    (97, 0x1D),
    (100, 0x38),
    (102, 0x47),
    (103, 0x48),
    (104, 0x49),
    (105, 0x4B),
    (106, 0x4D),
    (107, 0x4F),
    (108, 0x50),
    (109, 0x51),
    (110, 0x52),
    (111, 0x53),
    (125, 0x5B),
];

pub struct Talk(Input);

impl Talk {
    pub fn hold(&self, down: bool) {
        if let Some(input) = input(self.0, down) {
            unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        }
    }
}

// the key would stay down if voicenote let go of it mid sound, and a stray
// release does nothing.
impl Drop for Talk {
    fn drop(&mut self) {
        self.hold(false);
    }
}

// windows lets any app send input with SendInput, so there's nothing to ask
// for. keys go by scancode, which is what games and voice apps read.
pub fn start(key: TalkKey, _token: Option<String>) -> (Talk, UnboundedReceiver<Event>) {
    let (events, events_rx) = unbounded();
    let key = key.input();
    if input(key, true).is_none() {
        let _ = events.unbounded_send(Event::Failed("Windows can't press that key".into()));
    }
    (Talk(key), events_rx)
}

fn input(key: Input, down: bool) -> Option<INPUT> {
    match key {
        Input::Key(code) => {
            let (scan, extended) = scancode(code)?;
            let up = if down { 0 } else { KEYEVENTF_KEYUP };
            let ki = KEYBDINPUT {
                wVk: 0,
                wScan: scan,
                dwFlags: KEYEVENTF_SCANCODE | extended | up,
                time: 0,
                dwExtraInfo: 0,
            };
            Some(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki },
            })
        }
        Input::Button(code) => {
            let (pressed, released, button) = match code {
                0x112 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                0x113 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
                0x114 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
                _ => return None,
            };
            let mi = MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: button.into(),
                dwFlags: if down { pressed } else { released },
                time: 0,
                dwExtraInfo: 0,
            };
            Some(INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi },
            })
        }
    }
}

// evdev codes up to F12 are the pc scancodes themselves, and F13 to F20 sit
// in one run further up.
fn scancode(code: i32) -> Option<(u16, u32)> {
    match code {
        1..=88 => Some((code as u16, 0)),
        183..=190 => Some((code as u16 - 183 + 0x64, 0)),
        _ => EXTENDED
            .iter()
            .find(|(evdev, _)| *evdev == code)
            .map(|&(_, scan)| (scan, KEYEVENTF_EXTENDEDKEY)),
    }
}
