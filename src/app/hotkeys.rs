// SPDX-License-Identifier: GPL-3.0-or-later

use iced::keyboard::{self, Key, key::Named};
use iced::{Task, mouse};

use super::{App, Message};
use crate::board::{TalkKey, Trigger};
use crate::desktop::hotkeys::{Binding, Event};

// something a key combination can be set for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Pad(u64),
    StopAll,
}

// what the next key press goes to while a key is being set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    Hotkey(Target),
    Talk,
}

impl App {
    // the portal only uses the preferred trigger for a shortcut it hasn't seen,
    // so the trigger is part of the id and a changed key counts as a new one.
    fn bindings(&self) -> Vec<(Binding, Target)> {
        let pads = self.board.clips.iter().filter_map(|clip| {
            let trigger = clip.hotkey.clone()?;
            let binding = Binding {
                id: format!("pad-{}-{trigger}", clip.key),
                description: format!("Play {}", clip.name),
                trigger,
            };
            Some((binding, Target::Pad(clip.id)))
        });
        let stop = self.stop_hotkey.clone().map(|trigger| {
            let binding = Binding {
                id: format!("stop-all-{trigger}"),
                description: "Stop all sounds".to_owned(),
                trigger,
            };
            (binding, Target::StopAll)
        });
        pads.chain(stop).collect()
    }

    pub(super) fn rebind(&mut self) {
        let bindings = self.bindings();
        if bindings == self.bindings {
            return;
        }
        self.hotkeys.bind(
            bindings
                .iter()
                .map(|(binding, _)| binding.clone())
                .collect(),
        );
        self.bindings = bindings;
    }

    fn target(&self, id: &str) -> Option<Target> {
        self.bindings
            .iter()
            .find(|(binding, _)| binding.id == id)
            .map(|(_, target)| *target)
    }

    pub(super) fn hotkey_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Pressed(id) => match self.target(&id) {
                Some(Target::Pad(clip)) => self.play(clip),
                Some(Target::StopAll) => return self.update(Message::StopAll),
                None => {}
            },
            Event::Released(id) => {
                if let Some(Target::Pad(clip)) = self.target(&id) {
                    self.release(clip);
                }
            }
            Event::Bound(bound) => self.bound = bound,
            Event::Failed(error) => self.hotkey_error = Some(error),
        }
        Task::none()
    }

    // what the desktop says the key is, falling back to what was asked for.
    pub(super) fn hotkey_label(&self, target: Target) -> Option<String> {
        let (binding, _) = self.bindings.iter().find(|(_, each)| *each == target)?;
        self.bound
            .get(&binding.id)
            .filter(|label| !label.is_empty())
            .cloned()
            .or_else(|| Some(binding.trigger.label()))
    }

    pub(super) fn set_hotkey(&mut self, target: Target, trigger: Option<Trigger>) {
        match target {
            Target::Pad(id) => {
                if let Some(clip) = self.board.get_mut(id) {
                    clip.hotkey = trigger;
                }
            }
            Target::StopAll => self.stop_hotkey = trigger,
        }
        self.save();
    }

    // while a key is being set, the next press goes to it and nothing else.
    // escape gives up.
    pub(super) fn capture(&mut self, capture: Capture, event: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } = event
        else {
            return Task::none();
        };
        if key == Key::Named(Named::Escape) {
            self.capturing = None;
            return Task::none();
        }
        match capture {
            Capture::Hotkey(target) => {
                if let Some(trigger) = Trigger::from_key(modifiers, physical_key) {
                    self.capturing = None;
                    self.set_hotkey(target, Some(trigger));
                }
                Task::none()
            }
            Capture::Talk => match TalkKey::from_key(physical_key) {
                Some(key) => {
                    self.capturing = None;
                    self.set_talk_key(Some(key))
                }
                None => Task::none(),
            },
        }
    }

    pub(super) fn capture_button(&mut self, button: mouse::Button) -> Task<Message> {
        if self.capturing != Some(Capture::Talk) {
            return Task::none();
        }
        let Some(key) = TalkKey::from_button(button) else {
            return Task::none();
        };
        self.capturing = None;
        self.set_talk_key(Some(key))
    }
}
