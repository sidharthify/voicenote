// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Column, button, column, container, row, rule, scrollable, slider, text, text_input,
};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, MODES, NAME, PADDING, PANEL_WIDTH, SMALL, hotkey_row, icon};
use crate::app::{Message, Target};
use crate::board::{Clip, Edge};
use crate::ui::theme::{self, Fonts, Tone};

pub const NAME_FIELD: &str = "pad-name";

// everything about one pad lives here instead of in a popup, so new options
// get a row of their own instead of crowding a menu.
pub struct Panel<'a> {
    pub clip: &'a Clip,
    pub hotkey: Option<String>,
    pub capturing: bool,
    pub length: Option<f32>,
    pub fonts: Fonts,
}

impl<'a> Panel<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let Self {
            clip,
            hotkey,
            capturing,
            length,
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
            text_input("Name", &clip.name)
                .id(NAME_FIELD)
                .size(NAME)
                .font(fonts.medium)
                .padding([6, 8])
                .on_input(move |name| Message::Rename(id, name))
                .on_submit(Message::Save),
            button(icon(Icon::Close, 16.0, Tone::Text))
                .padding(6)
                .style(theme::quiet)
                .on_press(Message::ClosePanel),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let file = clip.path.file_name().unwrap_or_default();
        let path = text(file.to_string_lossy().into_owned())
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted));

        let modes = MODES.map(|(mode, label, _)| {
            let tone = if clip.mode == mode {
                Tone::Accent
            } else {
                Tone::Text
            };
            button(
                text(label)
                    .size(BODY)
                    .font(fonts.regular)
                    .style(theme::text(tone)),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(theme::quiet)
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

        let trim = length.map(|length| {
            let fade = (length / 2.0).min(5.0);
            let rows = [
                ("Start", Edge::Start, clip.start, length),
                ("End", Edge::End, clip.end.unwrap_or(length), length),
                ("Fade in", Edge::FadeIn, clip.fade_in, fade),
                ("Fade out", Edge::FadeOut, clip.fade_out, fade),
            ];
            let rows = rows.map(|(label, edge, value, most)| {
                row![
                    text(label).size(SMALL).font(fonts.regular).width(64),
                    slider(0.0..=most, value.min(most), move |seconds| {
                        Message::SetTrim(id, edge, seconds)
                    })
                    .step(0.01_f32)
                    .style(theme::slider)
                    .on_release(Message::Save),
                    text(format!("{value:.2} s"))
                        .size(SMALL)
                        .font(fonts.regular)
                        .width(56),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            });
            column![heading("Trim")].extend(rows).spacing(8)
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
            column![heading("When pressed"), Column::from_iter(modes)].spacing(6),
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
        .extend(trim.map(Element::from))
        .push(rule::horizontal(1))
        .push(remove)
        .spacing(20)
        .padding(PADDING);

        row![
            rule::vertical(1),
            container(scrollable(body).direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )))
            .width(PANEL_WIDTH)
            .height(Length::Fill),
        ]
        .into()
    }
}
