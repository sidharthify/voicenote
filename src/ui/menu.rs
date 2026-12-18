// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Column, button, column, container, row, rule, slider, space, text};
use iced::{Alignment, Element, Length};

use super::{BODY, MENU_WIDTH, MODES, SMALL};
use crate::app::Message;
use crate::board::Clip;
use crate::ui::theme::{self, Fonts, Tone};

pub fn menu<'a>(clip: &'a Clip, fonts: Fonts) -> Element<'a, Message> {
    let id = clip.id;
    let item = |label: &'a str, shortcut: &'a str, message: Message| {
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
    };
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
        .padding([6, 10])
        .style(theme::quiet)
        .on_press(Message::SetMode(id, mode))
        .into()
    });
    let volume = column![
        row![
            text("Volume").size(SMALL).font(fonts.regular),
            space().width(Length::Fill),
            text(format!("{:.0}%", clip.volume * 100.0))
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted)),
        ],
        slider(0.0..=1.0, clip.volume, move |volume| {
            Message::SetClipVolume(id, volume)
        })
        .step(0.01_f32)
        .style(theme::slider)
        .on_release(Message::Save),
    ]
    .spacing(6)
    .padding([6, 10]);
    let items = column![
        item("Rename", "F2", Message::StartRename(id)),
        item("Move left", "Ctrl+Left", Message::Shift(id, -1)),
        item("Move right", "Ctrl+Right", Message::Shift(id, 1)),
        rule::horizontal(1),
        Column::from_iter(modes),
        rule::horizontal(1),
        volume,
        rule::horizontal(1),
        item("Remove", "Delete", Message::Remove(id)),
    ]
    .spacing(2);
    container(items)
        .width(MENU_WIDTH)
        .padding(6)
        .style(theme::surface)
        .into()
}
