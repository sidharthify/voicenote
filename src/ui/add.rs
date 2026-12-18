// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Column, button, column, container, progress_bar, row, rule, space, text, text_input,
};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, PADDING, SMALL, icon};
use crate::app::Message;
use crate::ui::theme::{self, Fonts, Tone};

pub const LINK_FIELD: &str = "link";

const ITEMS: [(&str, &str, Message); 3] = [
    ("Audio files", "Ctrl+O", Message::AddSounds),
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
        let busy = self.progress.is_some();
        let mut field = text_input("Paste a YouTube or other video link", self.url)
            .id(LINK_FIELD)
            .size(BODY)
            .font(fonts.regular)
            .padding([6, 8]);
        if !busy {
            field = field
                .on_input(Message::LinkInput)
                .on_submit(Message::FetchLink);
        }
        let fetch = button(
            text(if busy { "Downloading" } else { "Add" })
                .size(BODY)
                .font(fonts.medium),
        )
        .padding([6, 12])
        .style(theme::primary)
        .on_press_maybe((!busy && !self.url.trim().is_empty()).then_some(Message::FetchLink));
        let close = button(icon(Icon::Close, 16.0, Tone::Text))
            .padding(6)
            .style(theme::quiet)
            .on_press(Message::CloseLink);
        let note = match (self.error, self.progress) {
            (Some(error), _) => text(format!("Couldn't add it. {error}")),
            (None, Some(_)) => text("Downloading the audio with yt-dlp"),
            (None, None) => text("The audio is downloaded with yt-dlp and added as a pad"),
        };
        let mut line = column![
            row![field, fetch, close]
                .spacing(8)
                .align_y(Alignment::Center),
            note.size(SMALL)
                .font(fonts.regular)
                .style(theme::text(if self.error.is_some() {
                    Tone::Danger
                } else {
                    Tone::Muted
                })),
        ]
        .spacing(6);
        if let Some(progress) = self.progress {
            line = line.push(progress_bar(0.0..=1.0, progress).girth(4));
        }
        column![
            container(line.padding([10.0, PADDING]))
                .width(Length::Fill)
                .style(theme::band),
            rule::horizontal(1),
        ]
        .into()
    }
}
