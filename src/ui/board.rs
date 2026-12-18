// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Column, Row, button, column, container, mouse_area, row, scrollable, space, stack, text,
    text_input,
};
use iced::{Alignment, Element, Length, Point, mouse};

use super::{
    BODY, GAP, Icon, MENU_HEIGHT, MENU_WIDTH, MODES, NAME, PAD_HEIGHT, PAD_WIDTH, PADDING, RENAME,
    SMALL, icon, labeled,
};
use crate::app::Message;
use crate::board::Clip;
use crate::engine::Mode;
use crate::ui::theme::{self, Fonts, PadState, Tone};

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

pub fn empty<'a>(fonts: Fonts) -> Element<'a, Message> {
    column![
        text("Drop audio files here, or press Ctrl+O")
            .size(NAME)
            .font(fonts.medium),
        text("Each file becomes a pad. Click a pad to play it to the people you're talking to.")
            .size(BODY)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
        button(labeled(Icon::Plus, "Add sounds", Tone::OnAccent, fonts))
            .padding([8, 14])
            .style(theme::primary)
            .on_press(Message::AddSounds),
    ]
    .spacing(12)
    .padding(PADDING * 2.0)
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Ready { seconds: f32 },
    Loading,
    Missing,
    Broken,
}

pub struct Pad<'a> {
    pub clip: &'a Clip,
    pub status: Status,
    pub progress: Option<f32>,
    pub selected: bool,
    pub hovered: bool,
    pub rename: Option<&'a str>,
    pub fonts: Fonts,
}

impl<'a> Pad<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let id = self.clip.id;
        let fonts = self.fonts;
        let playing = self.progress.is_some();
        let ready = matches!(self.status, Status::Ready { .. });
        let name: Element<'a, Message> = match self.rename {
            Some(value) => text_input("Name", value)
                .id(RENAME)
                .size(NAME)
                .font(fonts.medium)
                .on_input(Message::RenameInput)
                .on_submit(Message::FinishRename)
                .into(),
            None => text(&self.clip.name).size(NAME).font(fonts.medium).into(),
        };
        let (meta, tone) = match self.status {
            Status::Ready { seconds } => (meta(seconds, self.clip.mode), Tone::Muted),
            Status::Loading => ("Loading".to_owned(), Tone::Muted),
            Status::Missing => ("File missing".to_owned(), Tone::Danger),
            Status::Broken => ("Can't play this file".to_owned(), Tone::Danger),
        };
        let play_tone = if playing { Tone::Accent } else { Tone::Muted };
        let footer = row![
            text(meta)
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(tone)),
            space().width(Length::Fill),
        ]
        .extend(ready.then(|| icon(Icon::Play, 14.0, play_tone)))
        .align_y(Alignment::Center);
        let content = column![name, space().height(Length::Fill), footer].padding(12);
        let body = stack![]
            .extend(self.progress.map(progress))
            .push(content)
            .width(Length::Fill)
            .height(Length::Fill);
        let state = PadState {
            selected: self.selected,
            hovered: self.hovered,
            playing,
            unavailable: !ready,
        };
        let pad = container(body)
            .width(Length::Fill)
            .height(PAD_HEIGHT)
            .style(theme::pad(state));
        if self.rename.is_some() {
            return pad.into();
        }
        mouse_area(pad)
            .on_press(Message::Press(id))
            .on_release(Message::Release(id))
            .on_right_press(Message::OpenMenu(id))
            .on_enter(Message::Hover(Some(id)))
            .on_exit(Message::Hover(None))
            .interaction(mouse::Interaction::Pointer)
            .into()
    }
}

fn meta(seconds: f32, mode: Mode) -> String {
    let length = if seconds < 10.0 {
        format!("{seconds:.1} s")
    } else {
        let seconds = seconds.round() as u32;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    };
    match MODES.iter().find(|(each, _, _)| *each == mode) {
        Some((_, _, tag)) if !tag.is_empty() => format!("{length}  ·  {tag}"),
        _ => length,
    }
}

fn progress<'a>(progress: f32) -> Element<'a, Message> {
    let done = (progress.clamp(0.0, 1.0) * 1000.0) as u16;
    row![
        container(space())
            .width(Length::FillPortion(done.max(1)))
            .height(Length::Fill)
            .style(theme::progress),
        space().width(Length::FillPortion((1000 - done).max(1))),
    ]
    .into()
}
