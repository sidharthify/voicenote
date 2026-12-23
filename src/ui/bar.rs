// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, pick_list, row, rule, slider, space, text};
use iced::{Alignment, Element, Length};

use super::{BODY, Icon, PADDING, SMALL, dismiss, icon, labeled, sheet, tip};
use crate::app::Message;
use crate::engine::effects::Effect;
use crate::engine::{Mics, Output};
use crate::ui::theme::{self, Fonts, Tone};

// below these the tools drop their labels, then the volume labels get shorter.
const COMPACT_WIDTH: f32 = 1040.0;
const NARROW_WIDTH: f32 = 720.0;

pub fn top_bar<'a>(
    mic_volume: f32,
    monitor_volume: f32,
    width: f32,
    fonts: Fonts,
) -> Element<'a, Message> {
    let compact = width < COMPACT_WIDTH;
    let narrow = width < NARROW_WIDTH;
    let (others, you) = if narrow {
        ("Others", "You")
    } else {
        ("What others hear", "What you hear")
    };
    let bar = row![
        button(labeled(Icon::Plus, "Add sounds", Tone::OnAccent, fonts))
            .padding([8, 14])
            .style(theme::primary)
            .on_press(Message::ToggleAddMenu),
        volume(Icon::Mic, others, mic_volume, Output::Mic, fonts),
        volume(Icon::Volume, you, monitor_volume, Output::Monitor, fonts),
        space().width(if narrow { Length::Shrink } else { Length::Fill }),
        tool(
            Icon::Search,
            None,
            "Find a sound  Ctrl+F",
            Message::OpenSearch,
            fonts,
        ),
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
    .spacing(if narrow { 10 } else { 20 })
    .padding([12.0, PADDING])
    .align_y(Alignment::Center);
    column![bar, rule::horizontal(1)].into()
}

// a button with an icon, a label when there's room for one, and a tooltip that
// says what it does either way.
fn tool<'a>(
    glyph: Icon,
    label: Option<&'a str>,
    words: &'a str,
    message: Message,
    fonts: Fonts,
) -> Element<'a, Message> {
    let face: Element<'a, Message> = match label {
        Some(label) => labeled(glyph, label, Tone::Text, fonts).into(),
        None => icon(glyph, 18.0, Tone::Text),
    };
    let padding = if label.is_some() { [8, 14] } else { [9, 9] };
    let button = button(face)
        .padding(padding)
        .style(theme::tonal)
        .on_press(message);
    tip(button, words, fonts)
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
    let line = row![
        text(message)
            .size(BODY)
            .font(fonts.regular)
            .width(Length::Fill),
    ]
    .extend(actions)
    .extend(close.map(dismiss))
    .spacing(8)
    .align_y(Alignment::Center);
    sheet(line)
}

pub fn status_bar<'a>(
    mics: &'a Mics,
    chosen: Option<&'a str>,
    effect: Effect,
    fonts: Fonts,
) -> Element<'a, Message> {
    let current = |chosen: Option<&'a str>| {
        chosen
            .into_iter()
            .chain(mics.default.as_deref())
            .find_map(|name| mics.sources.iter().find(|source| source.name == name))
    };
    let mic: Element<'a, Message> = if mics.sources.is_empty() {
        text("No mic detected, so only your sounds go out")
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted))
            .into()
    } else if cfg!(windows) {
        let name = current(None).map_or("", |source| source.description.as_str());
        text(name).size(SMALL).font(fonts.regular).into()
    } else {
        pick_list(mics.sources.as_slice(), current(chosen), |source| {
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
            container(
                text(mic_hint(effect))
                    .size(SMALL)
                    .font(fonts.regular)
                    .style(theme::text(Tone::Muted)),
            )
            .align_right(Length::Fill),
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

// sounds are added to the mic itself on windows, so nothing has to change.
#[cfg(windows)]
fn mic_hint(_effect: Effect) -> &'static str {
    "Keep using your usual mic in your voice app"
}
