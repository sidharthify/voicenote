// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{button, column, row, text};
use iced::{Alignment, Element};

use super::{BODY, close, input, problem, sheet};
use crate::app::Message;
use crate::ui::theme::{self, Fonts};

pub const SPEECH_FIELD: &str = "speech";

pub struct Speech<'a> {
    pub text: &'a str,
    pub speaking: bool,
    pub error: Option<&'a str>,
    pub fonts: Fonts,
}

impl<'a> Speech<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let label = |words: &'a str| text(words).size(BODY).font(fonts.medium);
        let mut field = input(
            "Type what voicenote should say",
            self.text,
            SPEECH_FIELD,
            fonts,
        );
        if !self.speaking {
            field = field
                .on_input(Message::SpeechInput)
                .on_submit(Message::Speak);
        }
        let ready = !self.speaking && !self.text.trim().is_empty();
        let line = row![
            field,
            button(label(if self.speaking { "Speaking" } else { "Say it" }))
                .padding([6, 12])
                .style(theme::primary)
                .on_press_maybe(ready.then_some(Message::Speak)),
            button(label("Save as pad"))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press_maybe(ready.then_some(Message::SaveSpeech)),
            close(Message::CloseSpeech, fonts),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let error = self
            .error
            .map(|error| problem(format!("Couldn't say that. {error}"), fonts));
        sheet(column![line].extend(error).spacing(6))
    }
}
