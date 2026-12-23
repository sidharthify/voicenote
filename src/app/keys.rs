// SPDX-License-Identifier: GPL-3.0-or-later

use iced::keyboard::{self, Key, key::Named};
use iced::{Event, event, mouse, window};

use super::Message;
use crate::ui;

impl super::App {
    pub(super) fn shortcut(&self, event: keyboard::Event) -> Option<Message> {
        let selected = self.selected;
        let wanted = self.wanted();
        let columns = ui::columns(self.board_width()) as isize;
        match event {
            keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            } => Some(match (key.as_ref(), modifiers.command()) {
                (Key::Character("o"), true) => Message::AddSounds,
                (Key::Character("l"), true) => Message::OpenLink,
                (Key::Character("f"), true) => Message::OpenSearch,
                (Key::Character("t"), true) => Message::OpenSpeech,
                (Key::Character("q"), true) => Message::Quit,
                (Key::Character("z"), true) => Message::Undo(1),
                (Key::Character(","), true) => Message::ToggleSettings,
                (Key::Named(Named::ArrowLeft), true) => Message::Shift(selected?, -1),
                (Key::Named(Named::ArrowRight), true) => Message::Shift(selected?, 1),
                (Key::Named(Named::Escape), _) => Message::Escape,
                (Key::Named(Named::ArrowLeft), false) => Message::Step(-1),
                (Key::Named(Named::ArrowRight), false) => Message::Step(1),
                (Key::Named(Named::ArrowUp), false) => Message::Step(-columns),
                (Key::Named(Named::ArrowDown), false) => Message::Step(columns),
                (Key::Named(Named::Enter), false) if wanted.is_some() => Message::Install(wanted?),
                (Key::Named(Named::Enter | Named::Space), false) if !repeat => {
                    Message::Press(selected?)
                }
                (Key::Named(Named::F2), false) => Message::StartRename(selected?),
                (Key::Named(Named::Delete), false) => Message::Remove(selected?),
                (Key::Named(Named::ContextMenu), false) => Message::OpenPanel(selected?),
                (Key::Named(Named::F10), false) if modifiers.shift() => {
                    Message::OpenPanel(selected?)
                }
                _ => return None,
            }),
            keyboard::Event::KeyReleased {
                key: Key::Named(Named::Enter | Named::Space),
                ..
            } => Some(Message::Release(selected?)),
            _ => None,
        }
    }
}

// escape always reaches the app, even from a text field, so it can cancel a
// rename. every other key only counts when no widget took it.
pub(super) fn runtime_event(
    event: Event,
    status: event::Status,
    window: window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(event) => {
            let escape = matches!(
                &event,
                keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }
            );
            (status == event::Status::Ignored || escape).then_some(Message::Key(event))
        }
        Event::Window(window::Event::FileHovered(_)) => Some(Message::Dragging(true)),
        Event::Window(window::Event::FilesHoveredLeft) => Some(Message::Dragging(false)),
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested(window)),
        Event::Mouse(mouse::Event::ButtonPressed(
            button @ (mouse::Button::Middle | mouse::Button::Back | mouse::Button::Forward),
        )) => Some(Message::Mouse(button)),
        _ => None,
    }
}
