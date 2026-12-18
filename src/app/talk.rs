// SPDX-License-Identifier: GPL-3.0-or-later

use std::time::Duration;

use iced::Task;

use super::tasks::off_thread;
use super::{App, Message};
use crate::board::TalkKey;
use crate::desktop::talk::{self, Event};

const TAIL: Duration = Duration::from_millis(150);

impl App {
    pub(super) fn set_talk_key(&mut self, key: Option<TalkKey>) -> Task<Message> {
        self.talk_key = key;
        self.talk_error = None;
        self.save();
        self.start_talk()
    }

    // dropping the old handle ends its portal session.
    pub(super) fn start_talk(&mut self) -> Task<Message> {
        self.talk = None;
        self.talking = false;
        let Some(key) = self.talk_key.clone() else {
            return Task::none();
        };
        let (talk, events) = talk::start(key, self.talk_token.clone());
        self.talk = Some(talk);
        Task::run(events, Message::Talk)
    }

    pub(super) fn talk_event(&mut self, event: Event) {
        match event {
            Event::Allowed(Some(token)) => {
                self.talk_token = Some(token);
                self.save();
            }
            Event::Allowed(None) => {}
            Event::Failed(error) => {
                self.talk = None;
                self.talk_error = Some(error);
            }
        }
    }

    // the key goes down with the first sound and comes up a moment after the
    // last one ends, so a voice app doesn't clip the end of it.
    pub(super) fn sync_talk(&mut self) -> Task<Message> {
        let Some(talk) = &self.talk else {
            return Task::none();
        };
        if !self.playing.is_empty() {
            self.releasing = false;
            if !self.talking {
                talk.hold(true);
                self.talking = true;
            }
            return Task::none();
        }
        if !self.talking || self.releasing {
            return Task::none();
        }
        self.releasing = true;
        Task::perform(off_thread(|| std::thread::sleep(TAIL)), |()| {
            Message::TalkTail
        })
    }

    pub(super) fn talk_tail(&mut self) {
        self.releasing = false;
        if let Some(talk) = &self.talk
            && self.talking
            && self.playing.is_empty()
        {
            talk.hold(false);
            self.talking = false;
        }
    }
}
