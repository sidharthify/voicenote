// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{button, column, container, pick_list, row, rule, slider, space, text, tooltip};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, PADDING, SMALL, icon, labeled};
use crate::app::Message;
use crate::engine::{Mics, Output};
use crate::ui::theme::{self, Fonts, Tone};

pub fn top_bar<'a>(mic_volume: f32, monitor_volume: f32, fonts: Fonts) -> Element<'a, Message> {
    let bar = row![
        button(labeled(Icon::Plus, "Add sounds", Tone::OnAccent, fonts))
            .padding([8, 14])
            .style(theme::primary)
            .on_press(Message::AddSounds),
        volume(
            Icon::Mic,
            "What others hear",
            mic_volume,
            Output::Mic,
            fonts
        ),
        volume(
            Icon::Volume,
            "What you hear",
            monitor_volume,
            Output::Monitor,
            fonts
        ),
        space().width(Length::Fill),
        tooltip(
            button(labeled(Icon::Replay, "Save replay", Tone::Text, fonts))
                .padding([8, 14])
                .style(theme::tonal)
                .on_press(Message::SaveReplay),
            container(
                text("Saves the last 40 seconds of desktop audio as a pad")
                    .size(SMALL)
                    .font(fonts.regular),
            )
            .padding([4, 8])
            .style(theme::surface),
            tooltip::Position::Bottom,
        ),
        button(labeled(Icon::Stop, "Stop all", Tone::Text, fonts))
            .padding([8, 14])
            .style(theme::tonal)
            .on_press(Message::StopAll),
        tooltip(
            button(icon(Icon::Settings, 18.0, Tone::Text))
                .padding(9)
                .style(theme::quiet)
                .on_press(Message::ToggleSettings),
            container(text("Settings  Ctrl+,").size(SMALL).font(fonts.regular))
                .padding([4, 8])
                .style(theme::surface),
            tooltip::Position::Bottom,
        ),
    ]
    .spacing(20)
    .padding([12.0, PADDING])
    .align_y(Alignment::Center);
    column![bar, rule::horizontal(1)].into()
}

fn volume<'a>(
    glyph: Icon,
    label: &'a str,
    value: f32,
    output: Output,
    fonts: Fonts,
) -> Element<'a, Message> {
    let header = row![
        icon(glyph, 14.0, Tone::Muted),
        text(label)
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
        space().width(Length::Fill),
        text(format!("{:.0}%", value * 100.0))
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    column![
        header,
        slider(0.0..=1.0, value, move |value| Message::SetVolume(
            output, value
        ))
        .step(0.01_f32)
        .style(theme::slider)
        .on_release(Message::Save),
    ]
    .spacing(6)
    .width(200)
    .into()
}

pub fn banner<'a>(
    message: String,
    action: Option<(&'a str, Message)>,
    close: Option<Message>,
    fonts: Fonts,
) -> Element<'a, Message> {
    let action = action.map(|(label, message)| {
        button(text(label).size(BODY).font(fonts.medium))
            .padding([6, 12])
            .style(theme::tonal)
            .on_press(message)
            .into()
    });
    let close = close.map(|message| {
        button(icon(Icon::Close, 16.0, Tone::Text))
            .padding(6)
            .style(theme::quiet)
            .on_press(message)
            .into()
    });
    let line = row![
        text(message)
            .size(BODY)
            .font(fonts.regular)
            .width(Length::Fill),
    ]
    .extend(action)
    .extend(close)
    .spacing(8)
    .padding([8.0, PADDING])
    .align_y(Alignment::Center);
    column![
        container(line).width(Length::Fill).style(theme::band),
        rule::horizontal(1),
    ]
    .into()
}

pub fn status_bar<'a>(
    mics: &'a Mics,
    chosen: Option<&'a str>,
    fonts: Fonts,
) -> Element<'a, Message> {
    let mic: Element<'a, Message> = if mics.sources.is_empty() {
        text("No mic detected, so only your sounds go out")
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted))
            .into()
    } else {
        let linked = chosen
            .into_iter()
            .chain(mics.default.as_deref())
            .find_map(|name| mics.sources.iter().find(|source| source.name == name));
        pick_list(mics.sources.as_slice(), linked, |source| {
            Message::SetMic(source.name)
        })
        .placeholder("Pick a mic")
        .font(fonts.regular)
        .text_size(SMALL)
        .padding([3, 8])
        .style(theme::pick)
        .into()
    };
    column![
        rule::horizontal(1),
        row![
            icon(Icon::Mic, 14.0, Tone::Muted),
            mic,
            space().width(Length::Fill),
            text("Set default input as voicenote")
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted)),
        ]
        .spacing(8)
        .padding([8.0, PADDING])
        .align_y(Alignment::Center),
    ]
    .into()
}
