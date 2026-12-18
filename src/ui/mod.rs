// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Row, button, row, space, svg, text};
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
mod speech;
pub mod theme;

pub use add::{LINK_FIELD, Link, add_menu};
pub use bar::{banner, status_bar, top_bar};
pub use board::{Pad, Status, board, columns, empty};
pub use editor::Editor;
pub use panel::{NAME_FIELD, Panel};
pub use settings::Settings;
pub use speech::{Busy, SPEECH_FIELD, Speech};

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
