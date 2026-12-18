// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{button, column, container, progress_bar, row, rule, text, text_input};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, PADDING, SMALL, icon};
use crate::app::Message;
use crate::tools::speech::VOICE_SIZE;
use crate::ui::theme::{self, Fonts, Tone};

pub const SPEECH_FIELD: &str = "speech";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Busy {
    Voice(f32),
    Speaking,
}

pub struct Speech<'a> {
    pub text: &'a str,
    pub voice: bool,
    pub busy: Option<Busy>,
    pub error: Option<&'a str>,
    pub fonts: Fonts,
}

impl<'a> Speech<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let label = |words: &'a str| text(words).size(BODY).font(fonts.medium);
        let close = button(icon(Icon::Close, 16.0, Tone::Text))
            .padding(6)
            .style(theme::quiet)
            .on_press(Message::CloseSpeech);
        let idle = self.busy.is_none();
        let line: Element<'a, Message> =
            if self.voice {
                let mut field = text_input("Type what voicenote should say", self.text)
                    .id(SPEECH_FIELD)
                    .size(BODY)
                    .font(fonts.regular)
                    .padding([6, 8]);
                if idle {
                    field = field
                        .on_input(Message::SpeechInput)
                        .on_submit(Message::Speak);
                }
                let ready = idle && !self.text.trim().is_empty();
                row![
                    field,
                    button(label(if idle { "Say it" } else { "Speaking" }))
                        .padding([6, 12])
                        .style(theme::primary)
                        .on_press_maybe(ready.then_some(Message::Speak)),
                    button(label("Save as pad"))
                        .padding([6, 12])
                        .style(theme::tonal)
                        .on_press_maybe(ready.then_some(Message::SaveSpeech)),
                    close,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            } else {
                row![
                text(format!(
                    "Text to speech needs a {VOICE_SIZE} voice from Hugging Face, downloaded once."
                ))
                .size(BODY)
                .font(fonts.regular)
                .width(Length::Fill),
                button(label(if idle { "Download voice" } else { "Downloading" }))
                    .padding([6, 12])
                    .style(theme::primary)
                    .on_press_maybe(idle.then_some(Message::DownloadVoice)),
                close,
            ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            };
        let note = match (self.error, self.voice) {
            (Some(error), _) => Some((format!("Couldn't do that. {error}"), Tone::Danger)),
            (None, true) => Some((
                "Say it plays into the mic now. Save as pad keeps it.".to_owned(),
                Tone::Muted,
            )),
            (None, false) => None,
        };
        let mut sheet = column![line].spacing(6);
        if let Some((note, tone)) = note {
            sheet = sheet.push(
                text(note)
                    .size(SMALL)
                    .font(fonts.regular)
                    .style(theme::text(tone)),
            );
        }
        if let Some(Busy::Voice(progress)) = self.busy {
            sheet = sheet.push(progress_bar(0.0..=1.0, progress).girth(4));
        }
        column![
            container(sheet.padding([10.0, PADDING]))
                .width(Length::Fill)
                .style(theme::band),
            rule::horizontal(1),
        ]
        .into()
    }
}
