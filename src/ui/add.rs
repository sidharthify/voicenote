// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Column, button, column, container, progress_bar, row, space, text};
use iced::{Alignment, Element, Length};

use super::{BODY, SMALL, close, input, problem, sheet};
use crate::app::Message;
use crate::ui::theme::{self, Fonts, Tone};

pub const LINK_FIELD: &str = "link";

const ITEMS: [(&str, &str, Message); 3] = [
    ("Audio or video", "Ctrl+O", Message::AddSounds),
    ("From a link", "Ctrl+L", Message::OpenLink),
    ("Text to speech", "Ctrl+T", Message::OpenSpeech),
];

// the ways to add a pad, shown under the add button.
pub fn add_menu<'a>(fonts: Fonts) -> Element<'a, Message> {
    let items = ITEMS.map(|(label, shortcut, message)| {
        button(
            row![
                text(label).size(BODY).font(fonts.regular),
                space().width(Length::Fill),
                text(shortcut)
                    .size(SMALL)
                    .font(fonts.regular)
                    .style(theme::text(Tone::Muted)),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 10])
        .style(theme::quiet)
        .on_press(message)
        .into()
    });
    container(Column::from_iter(items).spacing(2))
        .width(220)
        .padding(6)
        .style(theme::surface)
        .into()
}

pub struct Link<'a> {
    pub url: &'a str,
    pub progress: Option<f32>,
    pub error: Option<&'a str>,
    pub fonts: Fonts,
}

impl<'a> Link<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let mut field = input(
            "Paste a YouTube or other video link",
            self.url,
            LINK_FIELD,
            fonts,
        );
        if self.progress.is_none() {
            field = field
                .on_input(Message::LinkInput)
                .on_submit(Message::FetchLink);
        }
        let label = match self.progress {
            Some(progress) => format!("Downloading {:.0}%", progress * 100.0),
            None => "Add".to_owned(),
        };
        let ready = self.progress.is_none() && !self.url.trim().is_empty();
        let fetch = button(text(label).size(BODY).font(fonts.medium))
            .padding([6, 12])
            .style(theme::primary)
            .on_press_maybe(ready.then_some(Message::FetchLink));
        let line = row![field, fetch, close(Message::CloseLink, fonts)]
            .spacing(8)
            .align_y(Alignment::Center);
        let error = self
            .error
            .map(|error| problem(format!("Couldn't add it. {error}"), fonts));
        let progress = self
            .progress
            .map(|progress| progress_bar(0.0..=1.0, progress).girth(4).into());
        sheet(column![line].extend(error).extend(progress).spacing(6))
    }
}
