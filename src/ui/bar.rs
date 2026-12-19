// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, pick_list, row, rule, slider, space, text, tooltip};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, PADDING, SMALL, icon, labeled};
use crate::app::Message;
use crate::engine::effects::Effect;
use crate::engine::{Mics, Output};
use crate::ui::theme::{self, Fonts, Tone};

pub fn top_bar<'a>(
    mic_volume: f32,
    monitor_volume: f32,
    compact: bool,
    fonts: Fonts,
) -> Element<'a, Message> {
    let bar = row![
        button(labeled(Icon::Plus, "Add sounds", Tone::OnAccent, fonts))
            .padding([8, 14])
            .style(theme::primary)
            .on_press(Message::ToggleAddMenu),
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
        tool(
            Icon::Replay,
            (!compact).then_some("Replay"),
            "Saves the last 40 seconds of desktop audio as a pad",
            Message::SaveReplay,
            fonts,
        ),
        tool(
            Icon::Stop,
            (!compact).then_some("Stop all"),
            "Stop all  Esc",
            Message::StopAll,
            fonts,
        ),
        tool(
            Icon::Settings,
            None,
            "Settings  Ctrl+,",
            Message::ToggleSettings,
            fonts,
        ),
    ]
    .spacing(20)
    .padding([12.0, PADDING])
    .align_y(Alignment::Center);
    column![bar, rule::horizontal(1)].into()
}

// a button with an icon, a label when there's room for one, and a tooltip that
// says what it does either way.
fn tool<'a>(
    glyph: Icon,
    label: Option<&'a str>,
    tip: &'a str,
    message: Message,
    fonts: Fonts,
) -> Element<'a, Message> {
    let face: Element<'a, Message> = match label {
        Some(label) => labeled(glyph, label, Tone::Text, fonts).into(),
        None => icon(glyph, 18.0, Tone::Text),
    };
    let padding = if label.is_some() { [8, 14] } else { [9, 9] };
    tooltip(
        button(face)
            .padding(padding)
            .style(theme::tonal)
            .on_press(message),
        container(text(tip).size(SMALL).font(fonts.regular))
            .padding([4, 8])
            .style(theme::surface),
        tooltip::Position::Bottom,
    )
    .into()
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
            .wrapping(Wrapping::None)
            .style(theme::text(Tone::Muted)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let control = row![
        slider(0.0..=1.0, value, move |value| Message::SetVolume(
            output, value
        ))
        .step(0.01_f32)
        .style(theme::slider)
        .on_release(Message::Save),
        text(format!("{:.0}%", value * 100.0))
            .size(SMALL)
            .font(fonts.regular)
            .width(34)
            .style(theme::text(Tone::Muted)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    column![header, control]
        .spacing(6)
        .width(Length::Fill)
        .max_width(200)
        .into()
}

pub fn banner<'a>(
    message: String,
    actions: impl IntoIterator<Item = (&'a str, Message)>,
    close: Option<Message>,
    fonts: Fonts,
) -> Element<'a, Message> {
    let actions = actions.into_iter().map(|(label, message)| {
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
    .extend(actions)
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
    effect: Effect,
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
            pick_list(Effect::ALL, Some(effect), Message::SetEffect)
                .font(fonts.regular)
                .text_size(SMALL)
                .padding([3, 8])
                .style(theme::pick),
            space().width(Length::Fill),
            text(mic_hint(effect))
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

#[cfg(target_os = "linux")]
fn mic_hint(effect: Effect) -> &'static str {
    if effect == Effect::None {
        "Set default input as voicenote"
    } else {
        "With an effect on, your mic runs through voicenote, about 20 ms later"
    }
}

// windows always runs the mic through voicenote, so an effect changes nothing
// about where the voice app should listen.
#[cfg(windows)]
fn mic_hint(_effect: Effect) -> &'static str {
    "Set default input as CABLE Output"
}
