// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Element, Length, mouse};

use super::{
    BODY, GAP, Icon, MODES, NAME, PAD_HEIGHT, PAD_WIDTH, PADDING, SMALL, close, icon, input,
    labeled, scroll, sheet, tip,
};
use crate::app::Message;
use crate::board::Clip;
use crate::engine::Mode;
use crate::ui::theme::{self, Fonts, PadState, Tone};

pub const SEARCH_FIELD: &str = "search";

const NAME_LINE: f32 = 1.3;
// two lines of the narrowest pad hold about this many characters.
const LONG_NAME: usize = 32;

pub fn columns(width: f32) -> usize {
    (((width - 2.0 * PADDING + GAP) / (PAD_WIDTH + GAP)) as usize).max(1)
}

pub fn empty<'a>(fonts: Fonts) -> Element<'a, Message> {
    let other = |label, message| {
        button(text(label).size(BODY).font(fonts.medium))
            .padding([8, 14])
            .style(theme::tonal)
            .on_press(message)
    };
    column![
        text("Drop audio or video files here, or press Ctrl+O")
            .size(NAME)
            .font(fonts.medium),
        row![
            button(labeled(Icon::Plus, "Pick files", Tone::OnAccent, fonts))
                .padding([8, 14])
                .style(theme::primary)
                .on_press(Message::AddSounds),
            other("From a link", Message::OpenLink),
            other("Text to speech", Message::OpenSpeech),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .padding(PADDING * 2.0)
    .into()
}

pub struct Search<'a> {
    pub words: &'a str,
    pub found: usize,
    pub fonts: Fonts,
}

impl<'a> Search<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let field = input("Find a sound", self.words, SEARCH_FIELD, fonts)
            .on_input(Message::SearchInput)
            .on_submit(Message::PressFound);
        let hint = if self.found == 0 {
            "No matches"
        } else {
            "Enter plays it"
        };
        let hint = text(hint)
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted));
        let line = row![field, hint, close(Message::CloseSearch, fonts)]
            .spacing(12)
            .align_y(Alignment::Center);
        sheet(line)
    }
}

pub fn no_match<'a>(words: &str, fonts: Fonts) -> Element<'a, Message> {
    container(
        text(format!("No sound has \u{201c}{words}\u{201d} in its name"))
            .size(NAME)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
    )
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
    scroll(container(rows).padding(PADDING))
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
        // long names stop at two lines and a long footer is cut short, so
        // everything stays on the pad.
        let name = text(&self.clip.name)
            .size(NAME)
            .line_height(NAME_LINE)
            .font(fonts.medium);
        let name = container(name)
            .height(2.0 * NAME as f32 * NAME_LINE)
            .clip(true);
        let (meta, tone) = match self.status {
            Status::Ready { seconds } => (meta(seconds, self.clip.mode), Tone::Muted),
            Status::Loading => ("Loading".to_owned(), Tone::Muted),
            Status::Missing => ("File missing".to_owned(), Tone::Danger),
            Status::Broken => ("Can't play this file".to_owned(), Tone::Danger),
        };
        let play_tone = if playing { Tone::Accent } else { Tone::Muted };
        let meta = text(meta)
            .size(SMALL)
            .font(fonts.regular)
            .wrapping(Wrapping::None)
            .style(theme::text(tone));
        let footer = row![container(meta).width(Length::Fill).clip(true)]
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
        let pad = mouse_area(pad)
            .on_press(Message::Press(id))
            .on_release(Message::Release(id))
            .on_right_press(Message::OpenPanel(id))
            .on_enter(Message::Hover(Some(id)))
            .on_exit(Message::Hover(None))
            .interaction(mouse::Interaction::Pointer);
        if self.clip.name.chars().count() > LONG_NAME {
            tip(pad, &self.clip.name, fonts)
        } else {
            pad.into()
        }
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
        .join(" · ")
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
