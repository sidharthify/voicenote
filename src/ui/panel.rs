// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Column, button, column, container, row, rule, slider, text};
use iced::{Alignment, Element, Length};

use super::{
    BODY, MODES, NAME, PADDING, PANEL_WIDTH, SMALL, Status, close, hotkey_row, input, scroll,
};
use crate::app::{Message, Target};
use crate::board::Clip;
use crate::ui::theme::{self, Fonts, Tone};

pub const NAME_FIELD: &str = "pad-name";

// everything about one pad lives here instead of in a popup, so new options
// get a row of their own instead of crowding a menu.
pub struct Panel<'a> {
    pub clip: &'a Clip,
    pub hotkey: Option<String>,
    pub capturing: bool,
    pub status: Status,
    pub fonts: Fonts,
}

impl<'a> Panel<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let Self {
            clip,
            hotkey,
            capturing,
            status,
            fonts,
        } = self;
        let id = clip.id;
        let heading = |label: &'a str| {
            text(label)
                .size(SMALL)
                .font(fonts.medium)
                .style(theme::text(Tone::Muted))
        };

        let header = row![
            input("Name", &clip.name, NAME_FIELD, fonts)
                .size(NAME)
                .font(fonts.medium)
                .on_input(move |name| Message::Rename(id, name))
                .on_submit(Message::Save),
            close(Message::ClosePanel, fonts),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let file = clip.path.file_name().unwrap_or_default();
        let path = text(file.to_string_lossy().into_owned())
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted));

        let modes = MODES.map(|(mode, label, _)| {
            let chosen = clip.mode == mode;
            let tone = if chosen { Tone::Accent } else { Tone::Text };
            button(
                text(label)
                    .size(BODY)
                    .font(fonts.regular)
                    .style(theme::text(tone)),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(theme::option(chosen))
            .on_press(Message::SetMode(id, mode))
            .into()
        });

        let volume = row![
            slider(0.0..=1.0, clip.volume, move |volume| {
                Message::SetClipVolume(id, volume)
            })
            .step(0.01_f32)
            .style(theme::slider)
            .on_release(Message::Save),
            text(format!("{:.0}%", clip.volume * 100.0))
                .size(SMALL)
                .font(fonts.regular)
                .width(40),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let edit = matches!(status, Status::Ready { .. }).then(|| {
            button(text("Edit audio").size(BODY).font(fonts.medium))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press(Message::EditPad(id))
        });

        let remove = button(
            text("Remove pad")
                .size(BODY)
                .font(fonts.medium)
                .style(theme::text(Tone::Danger)),
        )
        .padding([6, 8])
        .style(theme::quiet)
        .on_press(Message::Remove(id));

        let body = column![
            column![header, path].spacing(4),
            column![heading("When pressed"), Column::from_iter(modes).spacing(2)].spacing(6),
            column![
                heading("Hotkey"),
                hotkey_row(
                    hotkey,
                    capturing,
                    Message::CaptureHotkey(Target::Pad(id)),
                    Message::ClearHotkey(Target::Pad(id)),
                    fonts,
                ),
            ]
            .spacing(8),
            column![heading("Volume"), volume].spacing(8),
        ]
        .extend(edit.map(Element::from))
        .push(rule::horizontal(1))
        .push(remove)
        .spacing(20)
        .padding(PADDING);

        row![
            rule::vertical(1),
            container(scroll(body)).width(PANEL_WIDTH),
        ]
        .into()
    }
}
