// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::text::{Rich, Span};
use iced::widget::{
    Column, Row, button, column, container, mouse_area, pick_list, rich_text, row, rule,
    scrollable, slider, space, span, stack, svg, text, text_input, toggler, tooltip,
};
use iced::{Alignment, Element, Length, Point, mouse};

use crate::about;
use crate::app::Message;
use crate::board::Clip;
use std::fmt;

use crate::engine::{Mics, Mode, Output};
use crate::theme::{self, Choice, FontChoice, Fonts, PadState, Tone};

pub const PAD_WIDTH: f32 = 176.0;
pub const PAD_HEIGHT: f32 = 92.0;
pub const GAP: f32 = 10.0;
pub const PADDING: f32 = 16.0;
pub const RENAME: &str = "rename";

const SMALL: u32 = 12;
const BODY: u32 = 14;
const NAME: u32 = 15;
const TITLE: u32 = 18;
const MENU_WIDTH: f32 = 240.0;
const MENU_HEIGHT: f32 = 340.0;

const MODES: [(Mode, &str, &str); 4] = [
    (Mode::Restart, "Press again restarts", ""),
    (Mode::Overlap, "Press again layers", "Layers"),
    (Mode::Toggle, "Press again stops", "Toggles"),
    (Mode::Hold, "Plays while held", "Hold"),
];

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Stop,
    Plus,
    Settings,
    Mic,
    Volume,
    Close,
}

fn icon<'a>(icon: Icon, size: f32, tone: Tone) -> Element<'a, Message> {
    let bytes: &'static [u8] = match icon {
        Icon::Play => include_bytes!("../assets/icons/play.svg"),
        Icon::Stop => include_bytes!("../assets/icons/square.svg"),
        Icon::Plus => include_bytes!("../assets/icons/plus.svg"),
        Icon::Settings => include_bytes!("../assets/icons/settings.svg"),
        Icon::Mic => include_bytes!("../assets/icons/mic.svg"),
        Icon::Volume => include_bytes!("../assets/icons/volume-2.svg"),
        Icon::Close => include_bytes!("../assets/icons/x.svg"),
    };
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(theme::icon(tone))
        .into()
}

fn labeled<'a>(glyph: Icon, label: &'a str, tone: Tone, fonts: Fonts) -> Row<'a, Message> {
    row![
        icon(glyph, 16.0, tone),
        text(label).size(BODY).font(fonts.medium)
    ]
    .spacing(8)
    .align_y(Alignment::Center)
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicChoice {
    pub name: Option<String>,
    label: String,
}

impl fmt::Display for MicChoice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.label)
    }
}

// the first choice follows whatever input the system uses, and says which one
// that is right now, so nobody has to guess what voicenote picked up.
fn mic_choices(mics: &Mics) -> Vec<MicChoice> {
    let default = mics
        .default
        .as_deref()
        .and_then(|name| mics.sources.iter().find(|source| source.name == name));
    let system = MicChoice {
        name: None,
        label: match default {
            Some(source) => format!("System default ({})", source.description),
            None => "System default".to_owned(),
        },
    };
    std::iter::once(system)
        .chain(mics.sources.iter().map(|source| MicChoice {
            name: Some(source.name.clone()),
            label: source.description.clone(),
        }))
        .collect()
}

pub fn status_bar<'a>(mics: &Mics, chosen: Option<&str>, fonts: Fonts) -> Element<'a, Message> {
    let mic: Element<'a, Message> = if mics.sources.is_empty() {
        text("No mic detected, so only your sounds go out")
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted))
            .into()
    } else {
        let choices = mic_choices(mics);
        let selected = choices
            .iter()
            .find(|choice| choice.name.as_deref() == chosen)
            .unwrap_or(&choices[0])
            .clone();
        pick_list(choices, Some(selected), Message::SetMic)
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

pub struct Settings<'a> {
    pub theme: &'a Choice,
    pub font: &'a FontChoice,
    pub families: &'a [FontChoice],
    pub font_note: Option<&'a str>,
    pub keep_in_tray: bool,
    pub tray_missing: bool,
    pub contributors: Option<&'a Result<Vec<String>, String>>,
    pub author_link: &'a str,
    pub fonts: Fonts,
}

impl<'a> Settings<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let field = |label: &'a str, control: Element<'a, Message>| {
            row![
                text(label).size(BODY).font(fonts.regular).width(120),
                control
            ]
            .spacing(16)
            .align_y(Alignment::Center)
        };
        let link = move |label: String, url: String| -> Span<'a, String> {
            span(label).font(fonts.medium).underline(true).link(url)
        };
        let line = move |spans: Vec<Span<'a, String>>| -> Rich<'a, String, Message> {
            rich_text(spans)
                .size(BODY)
                .font(fonts.regular)
                .on_link_click(Message::Open)
        };
        let muted = |line: &'a str| -> Element<'a, Message> {
            text(line)
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted))
                .into()
        };

        let theme = pick_list(Choice::all(), Some(self.theme.clone()), Message::SetTheme)
            .font(fonts.regular)
            .style(theme::pick)
            .text_size(BODY)
            .width(280);
        let font = row![
            pick_list(self.families, Some(self.font), Message::SetFont)
                .font(fonts.regular)
                .style(theme::pick)
                .text_size(BODY)
                .width(280),
            button(text("Add font file").size(BODY).font(fonts.medium))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press(Message::AddFont),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let header = row![
            text("Settings").size(TITLE).font(fonts.medium),
            space().width(Length::Fill),
            button(text("Done").size(BODY).font(fonts.medium))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press(Message::ToggleSettings),
        ]
        .align_y(Alignment::Center);

        let about = column![
            text("About").size(NAME).font(fonts.medium),
            line(vec![
                span(format!("voicenote {}, made by ", env!("CARGO_PKG_VERSION"))),
                link(about::AUTHOR.to_owned(), self.author_link.to_owned()),
            ]),
            line(vec![link(
                "Source code on GitHub".to_owned(),
                about::REPO.to_owned(),
            )]),
            line(contributors(self.contributors, link)).style(theme::text(Tone::Muted)),
        ]
        .spacing(8);

        column![
            header,
            field("Theme", theme.into()),
            field("Font", font.into()),
        ]
        .extend(self.font_note.map(muted))
        .push(field(
            "Tray",
            toggler(self.keep_in_tray)
                .label("Keep running in the tray when the window closes")
                .text_size(BODY)
                .font(fonts.regular)
                .on_toggle(Message::SetTray)
                .into(),
        ))
        .extend(
            self.tray_missing
                .then(|| muted("No system tray found, so closing the window quits voicenote.")),
        )
        .push(rule::horizontal(1))
        .push(about)
        .spacing(20)
        .padding(PADDING * 2.0)
        .max_width(640)
        .into()
    }
}

fn contributors<'a>(
    contributors: Option<&'a Result<Vec<String>, String>>,
    link: impl Fn(String, String) -> Span<'a, String>,
) -> Vec<Span<'a, String>> {
    match contributors {
        None => vec![span("Loading contributors")],
        Some(Err(_)) => vec![span("Couldn't load contributors from GitHub")],
        Some(Ok(logins)) if logins.is_empty() => vec![span("No other contributors yet")],
        Some(Ok(logins)) => {
            let names = logins
                .iter()
                .map(|login| link(login.clone(), about::profile(login)));
            let mut spans = vec![span("Contributors: ")];
            for (index, name) in names.enumerate() {
                if index > 0 {
                    spans.push(span(", "));
                }
                spans.push(name);
            }
            spans
        }
    }
}
