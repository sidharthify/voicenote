// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Column, Row, button, column, container, mouse_area, row, scrollable, space, stack, text,
};
use iced::{Alignment, Element, Length, mouse};

use super::{BODY, GAP, Icon, MODES, NAME, PAD_HEIGHT, PAD_WIDTH, PADDING, SMALL, icon, labeled};
use crate::app::Message;
use crate::board::Clip;
use crate::engine::Mode;
use crate::ui::theme::{self, Fonts, PadState, Tone};

pub fn columns(width: f32) -> usize {
    (((width - 2.0 * PADDING + GAP) / (PAD_WIDTH + GAP)) as usize).max(1)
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
    pub hotkey: Option<String>,
    pub fonts: Fonts,
}

impl<'a> Pad<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let id = self.clip.id;
        let fonts = self.fonts;
        let playing = self.progress.is_some();
        let ready = matches!(self.status, Status::Ready { .. });
        let name = text(&self.clip.name).size(NAME).font(fonts.medium);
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
        .spacing(8)
        .extend(ready.then(|| {
            match &self.hotkey {
                Some(hotkey) => text(hotkey.clone())
                    .size(SMALL)
                    .font(fonts.medium)
                    .style(theme::text(play_tone))
                    .into(),
                None => icon(Icon::Play, 14.0, play_tone),
            }
        }))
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
        mouse_area(pad)
            .on_press(Message::Press(id))
            .on_release(Message::Release(id))
            .on_right_press(Message::OpenPanel(id))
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
    let tag = MODES
        .iter()
        .find(|(each, _, _)| *each == mode)
        .map(|(_, _, tag)| *tag)
        .filter(|tag| !tag.is_empty());
    [Some(length.as_str()), tag]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ·  ")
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
