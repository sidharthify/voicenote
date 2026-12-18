// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Column, Row, button, column, container, mouse_area, row, rule, scrollable, slider, space,
    stack, text, text_input,
};
use iced::{Border, Color, Element, Length, Point, Theme, mouse};

use crate::app::Message;
use crate::board::Clip;
use crate::engine::{Mode, Output};

pub const PAD_WIDTH: f32 = 168.0;
pub const PAD_HEIGHT: f32 = 88.0;
pub const GAP: f32 = 8.0;
pub const PADDING: f32 = 16.0;
pub const RENAME: &str = "rename";

const SMALL: u32 = 13;
const RADIUS: f32 = 8.0;
const MENU_WIDTH: f32 = 232.0;
const MENU_HEIGHT: f32 = 360.0;

const MODES: [(Mode, &str); 4] = [
    (Mode::Restart, "Press again restarts"),
    (Mode::Overlap, "Press again layers"),
    (Mode::Toggle, "Press again stops"),
    (Mode::Hold, "Plays while held"),
];

pub fn columns(width: f32) -> usize {
    (((width - 2.0 * PADDING + GAP) / (PAD_WIDTH + GAP)) as usize).max(1)
}

// where a pad's menu opens when it's asked for from the keyboard. it mirrors
// the layout in board() so the menu lands on the pad.
pub fn pad_center(index: usize, width: f32, scroll: f32) -> Point {
    let columns = columns(width);
    let pad_width = (width - 2.0 * PADDING - GAP * (columns - 1) as f32) / columns as f32;
    let (row, column) = (index / columns, index % columns);
    Point::new(
        PADDING + column as f32 * (pad_width + GAP) + pad_width / 2.0,
        PADDING + row as f32 * (PAD_HEIGHT + GAP) + PAD_HEIGHT / 2.0 - scroll,
    )
}

pub fn menu_position(at: Point, width: f32, height: f32) -> Point {
    Point::new(
        at.x.min(width - MENU_WIDTH - GAP).max(GAP),
        at.y.min(height - MENU_HEIGHT - GAP).max(GAP),
    )
}

pub fn top_bar<'a>(mic_volume: f32, monitor_volume: f32) -> Element<'a, Message> {
    let bar = row![
        button("Add sounds")
            .style(button::primary)
            .on_press(Message::AddSounds),
        volume("What others hear", mic_volume, Output::Mic),
        volume("What you hear", monitor_volume, Output::Monitor),
        space().width(Length::Fill),
        button("Stop all")
            .style(button::secondary)
            .on_press(Message::StopAll),
    ]
    .spacing(24)
    .padding(PADDING)
    .align_y(iced::Center);
    column![bar, rule::horizontal(1)].into()
}

fn volume<'a>(label: &'a str, value: f32, output: Output) -> Element<'a, Message> {
    column![
        text(label).size(SMALL),
        slider(0.0..=1.0, value, move |value| Message::SetVolume(
            output, value
        ))
        .step(0.01_f32)
        .on_release(Message::Save)
        .width(160),
    ]
    .spacing(4)
    .into()
}

pub fn banner<'a>(message: String, action: &'a str, on_press: Message) -> Element<'a, Message> {
    let line = row![
        text(message).width(Length::Fill),
        button(action).style(button::secondary).on_press(on_press),
    ]
    .spacing(16)
    .padding([8.0, PADDING])
    .align_y(iced::Center);
    column![
        container(line)
            .width(Length::Fill)
            .style(|theme: &Theme| container::Style {
                background: Some(theme.extended_palette().background.weak.color.into()),
                ..container::Style::default()
            }),
        rule::horizontal(1),
    ]
    .into()
}

pub fn empty<'a>() -> Element<'a, Message> {
    column![
        text("Drop audio files here, or press Ctrl+O"),
        button("Add sounds")
            .style(button::primary)
            .on_press(Message::AddSounds),
    ]
    .spacing(12)
    .padding(PADDING)
    .into()
}

pub fn board<'a>(pads: Vec<Element<'a, Message>>, width: f32) -> Element<'a, Message> {
    let columns = columns(width);
    let mut pads = pads.into_iter().peekable();
    let mut rows = Column::new().spacing(GAP).width(Length::Fill);
    while pads.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = pads.by_ref().take(columns).collect();
        line.resize_with(columns, || space().width(Length::Fill).into());
        rows = rows.push(Row::from_vec(line).spacing(GAP).width(Length::Fill));
    }
    scrollable(container(rows).padding(PADDING))
        .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
        .height(Length::Fill)
        .into()
}

pub struct Pad<'a> {
    pub clip: &'a Clip,
    pub status: Option<&'static str>,
    pub progress: Option<f32>,
    pub selected: bool,
    pub rename: Option<&'a str>,
}

impl<'a> Pad<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let id = self.clip.id;
        let muted = self.status.is_some();
        let selected = self.selected;
        let name: Element<'a, Message> = match self.rename {
            Some(value) => text_input("Name", value)
                .id(RENAME)
                .on_input(Message::RenameInput)
                .on_submit(Message::FinishRename)
                .into(),
            None => text(&self.clip.name).into(),
        };
        let label = column![name]
            .extend(self.status.map(|status| text(status).size(SMALL).into()))
            .spacing(4);
        let body = stack![container(label).padding(12)]
            .push_under(self.progress.map(progress_fill))
            .width(Length::Fill)
            .height(Length::Fill);
        let pad = container(body)
            .width(Length::Fill)
            .height(PAD_HEIGHT)
            .style(move |theme| pad_style(theme, selected, muted));
        if self.rename.is_some() {
            return pad.into();
        }
        mouse_area(pad)
            .on_press(Message::Press(id))
            .on_release(Message::Release(id))
            .on_right_press(Message::OpenMenu(id))
            .interaction(mouse::Interaction::Pointer)
            .into()
    }
}

fn progress_fill<'a>(progress: f32) -> Element<'a, Message> {
    let done = (progress.clamp(0.0, 1.0) * 1000.0) as u16;
    row![
        container(space())
            .width(Length::FillPortion(done.max(1)))
            .height(Length::Fill)
            .style(|theme: &Theme| container::Style {
                background: Some(
                    Color {
                        a: 0.35,
                        ..theme.extended_palette().primary.base.color
                    }
                    .into(),
                ),
                border: Border::default().rounded(RADIUS),
                ..container::Style::default()
            }),
        space().width(Length::FillPortion((1000 - done).max(1))),
    ]
    .into()
}

fn pad_style(theme: &Theme, selected: bool, muted: bool) -> container::Style {
    let palette = theme.extended_palette();
    let text = palette.background.weak.text;
    container::Style {
        background: Some(palette.background.weak.color.into()),
        text_color: Some(if muted {
            Color { a: 0.6, ..text }
        } else {
            text
        }),
        border: Border {
            color: if selected {
                palette.primary.strong.color
            } else {
                palette.background.strong.color
            },
            width: if selected { 2.0 } else { 1.0 },
            radius: RADIUS.into(),
        },
        ..container::Style::default()
    }
}

pub fn menu<'a>(clip: &'a Clip) -> Element<'a, Message> {
    let id = clip.id;
    let item = |label: &'a str, shortcut: &'a str, message: Message| {
        button(row![
            text(label),
            space().width(Length::Fill),
            text(shortcut).size(SMALL).style(text::secondary),
        ])
        .width(Length::Fill)
        .style(button::text)
        .on_press(message)
    };
    let modes = MODES.map(|(mode, label)| {
        button(text(label))
            .width(Length::Fill)
            .style(if clip.mode == mode {
                button::primary
            } else {
                button::text
            })
            .on_press(Message::SetMode(id, mode))
            .into()
    });
    let items = column![
        item("Rename", "F2", Message::StartRename(id)),
        item("Move left", "Ctrl+Left", Message::Shift(id, -1)),
        item("Move right", "Ctrl+Right", Message::Shift(id, 1)),
        rule::horizontal(1),
        Column::from_iter(modes),
        rule::horizontal(1),
        column![
            text("Volume").size(SMALL),
            slider(0.0..=1.0, clip.volume, move |volume| {
                Message::SetClipVolume(id, volume)
            })
            .step(0.01_f32)
            .on_release(Message::Save),
        ]
        .spacing(4)
        .padding([4, 10]),
        rule::horizontal(1),
        item("Remove", "Delete", Message::Remove(id)),
    ]
    .spacing(4);
    container(items)
        .width(MENU_WIDTH)
        .padding(6)
        .style(|theme: &Theme| {
            let palette = theme.extended_palette();
            container::Style {
                background: Some(palette.background.base.color.into()),
                text_color: Some(palette.background.base.text),
                border: Border {
                    color: palette.background.strong.color,
                    width: 1.0,
                    radius: RADIUS.into(),
                },
                ..container::Style::default()
            }
        })
        .into()
}
