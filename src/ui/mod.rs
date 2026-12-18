// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Row, row, svg, text};
use iced::{Alignment, Element};

use crate::app::Message;
use crate::engine::Mode;
use theme::{Fonts, Tone};

mod bar;
mod board;
mod menu;
mod settings;
pub mod theme;

pub use bar::{MicChoice, banner, status_bar, top_bar};
pub use board::{Pad, Status, board, columns, empty, menu_position, pad_center};
pub use menu::menu;
pub use settings::Settings;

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
        Icon::Play => include_bytes!("../../assets/icons/play.svg"),
        Icon::Stop => include_bytes!("../../assets/icons/square.svg"),
        Icon::Plus => include_bytes!("../../assets/icons/plus.svg"),
        Icon::Settings => include_bytes!("../../assets/icons/settings.svg"),
        Icon::Mic => include_bytes!("../../assets/icons/mic.svg"),
        Icon::Volume => include_bytes!("../../assets/icons/volume-2.svg"),
        Icon::Close => include_bytes!("../../assets/icons/x.svg"),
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
