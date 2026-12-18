// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use iced::keyboard;
use iced::theme::Mode as SystemMode;
use iced::widget::{Column, mouse_area, opaque, pin, space, stack};
use iced::{Element, Length, Point, Size, Subscription, Task, Theme, event, window};

use crate::board::config::{self, Config};
use crate::board::{Board, Clip};
use crate::desktop::{about, tray};
use crate::engine::clip::{CHANNELS, RATE};
use crate::engine::{Engine, Mics, Mode, Output};
use crate::ui::theme::{Choice, FONT_FILES, FontChoice, Fonts};
use crate::ui::{self, MicChoice, Status};

mod keys;
mod tasks;
mod update;

use keys::runtime_event;
use tasks::{custom_fonts, families, load, off_thread, start_engine, start_tray};

const AUDIO: &[&str] = &[
    "wav", "mp3", "ogg", "oga", "flac", "m4a", "aac", "caf", "mka", "webm",
];
const BAR_HEIGHT: f32 = 80.0;
const UNDO_TIME: Duration = Duration::from_secs(4);

pub fn run() -> iced::Result {
    let path = config::path();
    let (config, notice) = config::load(&path);
    let fonts = Fonts::new(&FontChoice(config.font.clone()));
    let mut app = iced::daemon(
        move || App::new(path.clone(), config.clone(), notice.clone()),
        App::update,
        App::view,
    )
    .title("voicenote")
    .theme(App::theme)
    .subscription(App::subscription)
    .default_font(fonts.regular);
    for file in FONT_FILES {
        app = app.font(file);
    }
    app.run()
}

// the app runs as a daemon so the window can close while the tray keeps it
// going. wayland can't hide a window, so it's closed and opened again.
fn window_settings(size: Size) -> window::Settings {
    window::Settings {
        size,
        min_size: Some(Size::new(560.0, 380.0)),
        exit_on_close_request: false,
        platform_specific: window::settings::PlatformSpecific {
            application_id: "voicenote".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[derive(Clone, Debug)]
pub enum Audio {
    Ready(Arc<[f32]>),
    Missing,
    Broken,
}

#[derive(Clone, Debug)]
pub enum Message {
    AddSounds,
    Picked(Vec<PathBuf>),
    Dropped(PathBuf),
    Loaded(u64, Audio, Option<f32>),
    Press(u64),
    Release(u64),
    Hover(Option<u64>),
    Step(isize),
    OpenMenu(u64),
    MenuFromKeyboard,
    CloseMenu,
    CursorMoved(Point),
    Scrolled(f32),
    StartRename(u64),
    RenameInput(String),
    FinishRename,
    SetMode(u64, Mode),
    SetClipVolume(u64, f32),
    Shift(u64, isize),
    Remove(u64),
    Undo(usize),
    StopAll,
    SetVolume(Output, f32),
    Mics(Mics),
    SetMic(MicChoice),
    ToggleSettings,
    Contributors(Result<Vec<String>, String>),
    AuthorLink(String),
    Open(String),
    SetTheme(Choice),
    SystemTheme(SystemMode),
    SetFont(FontChoice),
    Families(Vec<String>),
    AddFont,
    FontAdded(Result<(Vec<u8>, String), String>),
    Save,
    Retry,
    Dismiss,
    Expire(u64),
    Escape,
    Key(keyboard::Event),
    Resized(Size),
    Frame,
    Tray(tray::Action),
    SetTray(bool),
    CloseRequested(window::Id),
    Quit,
}

// removed counts the pads taken off while this notice showed, and its undo
// brings all of them back. a notice with an expiry goes away by itself once
// the timer with the same number fires, so an older timer leaves it be.
struct Notice {
    text: String,
    removed: usize,
    expiry: Option<u64>,
}

impl Notice {
    fn plain(text: String) -> Self {
        Self {
            text,
            removed: 0,
            expiry: None,
        }
    }
}

pub struct App {
    config_path: PathBuf,
    board: Board,
    audio: HashMap<u64, Audio>,
    playing: HashMap<u64, Instant>,
    engine: Result<Engine, String>,
    mic: Option<String>,
    mics: Mics,
    mic_volume: f32,
    monitor_volume: f32,
    theme: Choice,
    system: SystemMode,
    font: FontChoice,
    fonts: Fonts,
    families: Vec<FontChoice>,
    font_note: Option<String>,
    settings: bool,
    contributors: Option<Result<Vec<String>, String>>,
    author_link: String,
    about_requested: bool,
    window: Size,
    window_id: Option<window::Id>,
    tray: Option<tray::Running>,
    keep_in_tray: bool,
    selected: Option<u64>,
    hovered: Option<u64>,
    menu: Option<(u64, Point)>,
    renaming: Option<(u64, String)>,
    cursor: Point,
    scroll: f32,
    notice: Option<Notice>,
    expiries: u64,
}

impl App {
    fn new(config_path: PathBuf, config: Config, notice: Option<String>) -> (Self, Task<Message>) {
        let board = Board::new(config.clips);
        let font = FontChoice(config.font);
        let window = Size::new(config.window[0], config.window[1]);
        let (window_id, open) = window::open(window_settings(window));
        let (tray, tray_actions) = if config.tray {
            start_tray()
        } else {
            (None, Task::none())
        };
        let (engine, mics) =
            start_engine(config.mic_volume, config.monitor_volume, config.mic.clone());
        let tasks = Task::batch(board.clips.iter().map(load).chain([
            open.discard(),
            tray_actions,
            mics,
            iced::system::theme().map(Message::SystemTheme),
            Task::perform(off_thread(families), Message::Families),
            custom_fonts(),
        ]));
        let app = Self {
            config_path,
            board,
            audio: HashMap::new(),
            playing: HashMap::new(),
            engine,
            mic: config.mic,
            mics: Mics::default(),
            mic_volume: config.mic_volume,
            monitor_volume: config.monitor_volume,
            theme: Choice::from_name(&config.theme),
            system: SystemMode::None,
            fonts: Fonts::new(&font),
            font,
            families: vec![FontChoice::default()],
            font_note: None,
            settings: false,
            contributors: None,
            author_link: about::profile(about::AUTHOR),
            about_requested: false,
            window,
            window_id: Some(window_id),
            tray,
            keep_in_tray: config.tray,
            selected: None,
            hovered: None,
            menu: None,
            renaming: None,
            cursor: Point::ORIGIN,
            scroll: 0.0,
            notice: notice.map(Notice::plain),
            expiries: 0,
        };
        (app, tasks)
    }

    fn view(&self, _window: window::Id) -> Element<'_, Message> {
        let fonts = self.fonts;
        let mut layout =
            Column::new().push(ui::top_bar(self.mic_volume, self.monitor_volume, fonts));
        if let Err(error) = &self.engine {
            let text = format!("Can't reach PipeWire, so sounds won't play. {error}");
            layout = layout.push(ui::banner(
                text,
                Some(("Retry", Message::Retry)),
                None,
                fonts,
            ));
        }
        if let Some(notice) = &self.notice {
            let undo = (notice.removed > 0).then_some(("Undo", Message::Undo(notice.removed)));
            let close = Some(Message::Dismiss);
            layout = layout.push(ui::banner(notice.text.clone(), undo, close, fonts));
        }

        let content = if self.settings {
            ui::Settings {
                theme: &self.theme,
                font: &self.font,
                families: &self.families,
                font_note: self.font_note.as_deref(),
                keep_in_tray: self.keep_in_tray,
                tray_missing: self.keep_in_tray && self.tray.is_none(),
                contributors: self.contributors.as_ref(),
                author_link: &self.author_link,
                fonts,
            }
            .view()
        } else if self.board.clips.is_empty() {
            ui::empty(fonts)
        } else {
            let pads = self.board.clips.iter().map(|clip| self.pad(clip)).collect();
            ui::board(pads, self.window.width)
        };
        let mut area = stack![
            mouse_area(content)
                .on_move(Message::CursorMoved)
                .on_press(Message::FinishRename)
        ];
        if let Some((id, at)) = self.menu
            && let Some(clip) = self.board.get(id)
        {
            let at = ui::menu_position(at, self.window.width, self.window.height - BAR_HEIGHT);
            let backdrop = mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseMenu)
                .on_right_press(Message::CloseMenu);
            area = area
                .push(opaque(backdrop))
                .push(pin(ui::menu(clip, fonts)).position(at));
        }
        layout = layout.push(area.height(Length::Fill));
        if self.engine.is_ok() {
            layout = layout.push(ui::status_bar(&self.mics, self.mic.as_deref(), fonts));
        }
        layout.into()
    }

    fn theme(&self, _window: window::Id) -> Theme {
        self.theme.theme(self.system)
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = Subscription::batch([
            event::listen_with(runtime_event),
            iced::system::theme_changes().map(Message::SystemTheme),
        ]);
        if self.playing.is_empty() {
            return events;
        }
        Subscription::batch([events, window::frames().map(|_| Message::Frame)])
    }

    fn pad<'a>(&'a self, clip: &'a Clip) -> Element<'a, Message> {
        let status = match self.audio.get(&clip.id) {
            Some(Audio::Ready(samples)) => Status::Ready {
                seconds: seconds(samples),
            },
            Some(Audio::Missing) => Status::Missing,
            Some(Audio::Broken) => Status::Broken,
            None => Status::Loading,
        };
        let rename = self
            .renaming
            .as_ref()
            .filter(|(id, _)| *id == clip.id)
            .map(|(_, name)| name.as_str());
        ui::Pad {
            clip,
            status,
            progress: self.progress(clip.id),
            selected: self.selected == Some(clip.id),
            hovered: self.hovered == Some(clip.id),
            rename,
            fonts: self.fonts,
        }
        .view()
    }
}

fn seconds(samples: &[f32]) -> f32 {
    samples.len() as f32 / (CHANNELS as f32 * RATE as f32)
}
