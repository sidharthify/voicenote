// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Row, button, column, container, row, rule, scrollable, space, svg, text, text_input, tooltip,
};
use iced::{Alignment, Element, Length};

use crate::app::Message;
use crate::engine::Mode;
use theme::{Fonts, Tone};

mod add;
mod bar;
mod board;
mod editor;
mod panel;
mod settings;
mod setup;
mod speech;
pub mod theme;

pub use add::{LINK_FIELD, Link, add_menu};
pub use bar::{banner, status_bar, top_bar};
pub use board::{Pad, SEARCH_FIELD, Search, Status, board, columns, empty, no_match};
pub use editor::Editor;
pub use panel::{NAME_FIELD, Panel};
pub use settings::Settings;
pub use setup::{needs, setup};
pub use speech::{SPEECH_FIELD, Speech};

pub const PAD_WIDTH: f32 = 176.0;
pub const PAD_HEIGHT: f32 = 92.0;
pub const GAP: f32 = 10.0;
pub const PADDING: f32 = 16.0;

const SMALL: u32 = 12;
const BODY: u32 = 14;
const NAME: u32 = 15;
const TITLE: u32 = 18;
pub const PANEL_WIDTH: f32 = 300.0;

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
    Replay,
    Search,
}

fn icon<'a>(icon: Icon, size: f32, tone: Tone) -> Element<'a, Message> {
    let bytes: &'static [u8] = match icon {
        Icon::Play => include_bytes!("../../assets/icons/play.svg"),
        Icon::Stop => include_bytes!("../../assets/icons/square.svg"),
        Icon::Plus => include_bytes!("../../assets/icons/plus.svg"),
        Icon::Settings => include_bytes!("../../assets/icons/settings.svg"),
        Icon::Mic => include_bytes!("../../assets/icons/mic.svg"),
        Icon::Volume => include_bytes!("../../assets/icons/volume-2.svg"),
        Icon::Close => include_bytes!("../../assets/icons/x.svg"),
        Icon::Replay => include_bytes!("../../assets/icons/rotate-ccw.svg"),
        Icon::Search => include_bytes!("../../assets/icons/search.svg"),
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

// what a control does, for the ones that only show an icon or cut text short.
fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    words: &'a str,
    fonts: Fonts,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(words).size(SMALL).font(fonts.regular))
            .padding([4, 8])
            .max_width(320)
            .style(theme::surface),
        tooltip::Position::Bottom,
    )
    .into()
}

fn dismiss<'a>(message: Message) -> Element<'a, Message> {
    button(icon(Icon::Close, 16.0, Tone::Text))
        .padding(6)
        .style(theme::quiet)
        .on_press(message)
        .into()
}

fn close<'a>(message: Message, fonts: Fonts) -> Element<'a, Message> {
    tip(dismiss(message), "Close  Esc", fonts)
}

// a strip under the top bar.
fn sheet<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        container(content)
            .padding([10.0, PADDING])
            .width(Length::Fill)
            .style(theme::band),
        rule::horizontal(1),
    ]
    .into()
}

fn input<'a>(
    placeholder: &str,
    value: &str,
    id: &'static str,
    fonts: Fonts,
) -> text_input::TextInput<'a, Message> {
    text_input(placeholder, value)
        .id(id)
        .size(BODY)
        .font(fonts.regular)
        .padding([6, 8])
        .style(theme::input)
}

fn problem<'a>(words: String, fonts: Fonts) -> Element<'a, Message> {
    text(words)
        .size(SMALL)
        .font(fonts.regular)
        .style(theme::text(Tone::Danger))
        .into()
}

fn scroll<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let bar = scrollable::Scrollbar::new().width(6).scroller_width(6);
    scrollable(content)
        .direction(scrollable::Direction::Vertical(bar))
        .style(theme::scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

// the current key, or a prompt while the next combination is being caught,
// with buttons to set and clear it.
fn hotkey_row<'a>(
    label: Option<String>,
    capturing: bool,
    set: Message,
    clear: Message,
    fonts: Fonts,
) -> Element<'a, Message> {
    let (shown, tone) = match (&label, capturing) {
        (_, true) => ("Press keys, Esc cancels".to_owned(), Tone::Accent),
        (Some(label), false) => (label.clone(), Tone::Text),
        (None, false) => ("None".to_owned(), Tone::Muted),
    };
    let action = if label.is_some() { "Change" } else { "Set" };
    let clear = label.is_some().then(|| {
        button(text("Clear").size(BODY).font(fonts.regular))
            .padding([4, 8])
            .style(theme::quiet)
            .on_press(clear)
            .into()
    });
    row![
        text(shown)
            .size(BODY)
            .font(fonts.regular)
            .style(theme::text(tone)),
        space().width(Length::Fill),
        button(text(action).size(BODY).font(fonts.medium))
            .padding([4, 10])
            .style(theme::tonal)
            .on_press(set),
    ]
    .extend(clear)
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}
