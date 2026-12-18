// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, key::Named};
use iced::theme::Mode as SystemMode;
use iced::widget::{Column, mouse_area, opaque, operation, pin, space, stack};
use iced::{Element, Event, Length, Point, Size, Subscription, Task, Theme, event, font, window};

use crate::board::{Board, Clip};
use crate::clip::{CHANNELS, RATE};
use crate::config::{self, Config};
use crate::engine::{Command, Engine, Mics, Mode, Output};
use crate::theme::{Choice, DEFAULT_FAMILY, FONT_FILES, FontChoice, Fonts};
use crate::ui::{self, MicChoice, Status};
use crate::{about, clip, tray};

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

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AddSounds => return Task::perform(pick(), Message::Picked),
            Message::Picked(paths) => return self.add(paths),
            Message::Dropped(path) => return self.add(vec![path]),
            Message::Loaded(id, audio, gain) => {
                if let Some(clip) = self.board.get_mut(id)
                    && clip.gain.is_none()
                    && gain.is_some()
                {
                    clip.gain = gain;
                    self.save();
                }
                self.audio.insert(id, audio);
            }
            Message::Press(id) => {
                self.finish_rename();
                self.selected = Some(id);
                self.menu = None;
                self.play(id);
            }
            Message::Release(id) => self.release(id),
            Message::Hover(id) => self.hovered = id,
            Message::Step(step) => self.selected = self.neighbour(step).or(self.selected),
            Message::OpenMenu(id) => {
                self.finish_rename();
                self.selected = Some(id);
                self.menu = Some((id, self.cursor));
            }
            Message::MenuFromKeyboard => {
                if let Some(id) = self.selected
                    && let Some(index) = self.board.index(id)
                {
                    let at = ui::pad_center(index, self.window.width, self.scroll);
                    self.menu = Some((id, at));
                }
            }
            Message::CloseMenu => self.menu = None,
            Message::CursorMoved(point) => self.cursor = point,
            Message::Scrolled(offset) => self.scroll = offset,
            Message::StartRename(id) => {
                self.finish_rename();
                let Some(clip) = self.board.get(id) else {
                    return Task::none();
                };
                self.menu = None;
                self.selected = Some(id);
                self.renaming = Some((id, clip.name.clone()));
                return operation::focus(ui::RENAME).chain(operation::select_all(ui::RENAME));
            }
            Message::RenameInput(value) => {
                if let Some((_, name)) = &mut self.renaming {
                    *name = value;
                }
            }
            Message::FinishRename => self.finish_rename(),
            Message::SetMode(id, mode) => {
                if let Some(clip) = self.board.get_mut(id) {
                    clip.mode = mode;
                    self.save();
                }
            }
            Message::SetClipVolume(id, volume) => {
                if let Some(clip) = self.board.get_mut(id) {
                    clip.volume = volume;
                }
            }
            Message::Shift(id, by) => {
                self.board.shift(id, by);
                self.save();
            }
            Message::Remove(id) => return self.remove(id),
            Message::Undo(count) => {
                let restored: Vec<u64> = (0..count).map_while(|_| self.board.undo()).collect();
                if let Some(&id) = restored.last() {
                    self.selected = Some(id);
                    self.notice = None;
                    self.save();
                }
            }
            Message::StopAll => {
                self.playing.clear();
                self.send(Command::StopAll);
            }
            Message::SetVolume(output, volume) => {
                match output {
                    Output::Mic => self.mic_volume = volume,
                    Output::Monitor => self.monitor_volume = volume,
                }
                if let Ok(engine) = &mut self.engine {
                    engine.set_volume(output, volume);
                }
            }
            Message::Mics(mics) => self.mics = mics,
            Message::SetMic(choice) => {
                if let Ok(engine) = &self.engine {
                    engine.use_mic(choice.name.clone());
                }
                self.mic = choice.name;
                self.save();
            }
            Message::ToggleSettings => {
                self.settings = !self.settings;
                self.menu = None;
                if self.settings && !self.about_requested {
                    self.about_requested = true;
                    let contributors =
                        off_thread(|| about::contributors().map_err(|error| format!("{error:#}")));
                    return Task::batch([
                        Task::perform(contributors, Message::Contributors),
                        Task::perform(off_thread(about::author_link), Message::AuthorLink),
                    ]);
                }
            }
            Message::Contributors(contributors) => self.contributors = Some(contributors),
            Message::AuthorLink(link) => self.author_link = link,
            Message::Open(url) => {
                if let Err(error) = open::that_detached(&url) {
                    self.notice = Some(Notice::plain(format!("Couldn't open {url}. {error}")));
                }
            }
            Message::SetTheme(theme) => {
                self.theme = theme;
                self.save();
            }
            Message::SystemTheme(mode) => self.system = mode,
            Message::SetFont(font) => {
                self.fonts = Fonts::new(&font);
                self.font = font;
                self.font_note = None;
                self.save();
            }
            Message::Families(names) => {
                if let Some(family) = &self.font.0
                    && !names.contains(family)
                {
                    self.font_note = Some(format!(
                        "{family} isn't installed anymore, so voicenote uses {DEFAULT_FAMILY}."
                    ));
                    self.font = FontChoice::default();
                    self.fonts = Fonts::new(&self.font);
                }
                self.families = std::iter::once(FontChoice::default())
                    .chain(names.into_iter().map(|name| FontChoice(Some(name))))
                    .collect();
            }
            Message::AddFont => return Task::perform(pick_font(), Message::FontAdded),
            Message::FontAdded(Ok((bytes, family))) => {
                let choice = FontChoice(Some(family));
                if !self.families.contains(&choice) {
                    self.families.push(choice.clone());
                }
                let load = font::load(bytes).discard();
                return load.chain(Task::done(Message::SetFont(choice)));
            }
            Message::FontAdded(Err(error)) => self.font_note = Some(error),
            Message::Save => self.save(),
            Message::Retry => {
                let (engine, mics) =
                    start_engine(self.mic_volume, self.monitor_volume, self.mic.clone());
                self.engine = engine;
                return mics;
            }
            Message::Dismiss => self.notice = None,
            Message::Expire(expiry) => {
                if self
                    .notice
                    .as_ref()
                    .is_some_and(|notice| notice.expiry == Some(expiry))
                {
                    self.notice = None;
                }
            }
            Message::Escape => {
                if self.menu.is_some() {
                    self.menu = None;
                } else if self.renaming.is_some() {
                    self.renaming = None;
                } else if self.settings {
                    self.settings = false;
                } else {
                    return self.update(Message::StopAll);
                }
            }
            Message::Key(event) => {
                if let Some(message) = self.shortcut(event) {
                    return self.update(message);
                }
            }
            Message::Resized(size) => self.window = size,
            Message::Frame => {
                let finished: Vec<u64> = self
                    .playing
                    .keys()
                    .copied()
                    .filter(|&id| self.progress(id).is_none_or(|progress| progress >= 1.0))
                    .collect();
                for id in finished {
                    self.playing.remove(&id);
                }
            }
            Message::Tray(tray::Action::Show) => {
                if let Some(id) = self.window_id {
                    return window::gain_focus(id);
                }
                let (id, open) = window::open(window_settings(self.window));
                self.window_id = Some(id);
                return open.discard();
            }
            Message::Tray(tray::Action::StopAll) => return self.update(Message::StopAll),
            Message::Tray(tray::Action::Quit) => return self.update(Message::Quit),
            Message::SetTray(on) => {
                self.keep_in_tray = on;
                let mut actions = Task::none();
                if on && self.tray.is_none() {
                    (self.tray, actions) = start_tray();
                } else if !on {
                    self.tray = None;
                }
                self.save();
                return actions;
            }
            Message::CloseRequested(id) => {
                if self.tray.is_none() {
                    return self.update(Message::Quit);
                }
                self.save();
                self.window_id = None;
                self.menu = None;
                return window::close(id);
            }
            Message::Quit => {
                self.save();
                return iced::exit();
            }
        }
        Task::none()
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

    fn shortcut(&self, event: keyboard::Event) -> Option<Message> {
        let selected = self.selected;
        let columns = ui::columns(self.window.width) as isize;
        match event {
            keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            } => Some(match (key.as_ref(), modifiers.command()) {
                (Key::Character("o"), true) => Message::AddSounds,
                (Key::Character("q"), true) => Message::Quit,
                (Key::Character("z"), true) => Message::Undo(1),
                (Key::Character(","), true) => Message::ToggleSettings,
                (Key::Named(Named::ArrowLeft), true) => Message::Shift(selected?, -1),
                (Key::Named(Named::ArrowRight), true) => Message::Shift(selected?, 1),
                (Key::Named(Named::Escape), _) => Message::Escape,
                (Key::Named(Named::ArrowLeft), false) => Message::Step(-1),
                (Key::Named(Named::ArrowRight), false) => Message::Step(1),
                (Key::Named(Named::ArrowUp), false) => Message::Step(-columns),
                (Key::Named(Named::ArrowDown), false) => Message::Step(columns),
                (Key::Named(Named::Enter | Named::Space), false) if !repeat => {
                    Message::Press(selected?)
                }
                (Key::Named(Named::F2), false) => Message::StartRename(selected?),
                (Key::Named(Named::Delete), false) => Message::Remove(selected?),
                (Key::Named(Named::ContextMenu), false) => Message::MenuFromKeyboard,
                (Key::Named(Named::F10), false) if modifiers.shift() => Message::MenuFromKeyboard,
                _ => return None,
            }),
            keyboard::Event::KeyReleased {
                key: Key::Named(Named::Enter | Named::Space),
                ..
            } => Some(Message::Release(selected?)),
            _ => None,
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let ids: Vec<u64> = paths.into_iter().map(|path| self.board.add(path)).collect();
        if let Some(&first) = ids.first() {
            self.selected = Some(first);
            self.settings = false;
            self.save();
        }
        Task::batch(ids.iter().filter_map(|&id| self.board.get(id)).map(load))
    }

    fn finish_rename(&mut self) {
        if let Some((id, name)) = self.renaming.take()
            && let Some(clip) = self.board.get_mut(id)
            && !name.trim().is_empty()
        {
            clip.name = name.trim().to_owned();
            self.save();
        }
    }

    fn play(&mut self, id: u64) {
        let (Some(clip), Some(Audio::Ready(samples))) = (self.board.get(id), self.audio.get(&id))
        else {
            return;
        };
        let command = Command::Play {
            id,
            samples: samples.clone(),
            gain: clip.gain.unwrap_or(1.0) * clip.volume,
            mode: clip.mode,
        };
        if clip.mode == Mode::Toggle && self.playing.contains_key(&id) {
            self.playing.remove(&id);
        } else {
            self.playing.insert(id, Instant::now());
        }
        self.send(command);
    }

    fn release(&mut self, id: u64) {
        if self
            .board
            .get(id)
            .is_some_and(|clip| clip.mode == Mode::Hold)
        {
            self.playing.remove(&id);
            self.send(Command::Stop(id));
        }
    }

    fn remove(&mut self, id: u64) -> Task<Message> {
        let index = self.board.index(id);
        let Some(clip) = self.board.remove(id) else {
            return Task::none();
        };
        let removed = self.notice.as_ref().map_or(0, |notice| notice.removed) + 1;
        let text = if removed == 1 {
            format!("Removed {}", clip.name)
        } else {
            format!("Removed {removed} sounds")
        };
        self.expiries += 1;
        let expiry = self.expiries;
        self.notice = Some(Notice {
            text,
            removed,
            expiry: Some(expiry),
        });
        self.playing.remove(&id);
        self.send(Command::Stop(id));
        self.menu = None;
        let clips = &self.board.clips;
        self.selected = index
            .and_then(|index| clips.get(index).or(clips.last()))
            .map(|clip| clip.id);
        self.save();
        let wait = off_thread(|| std::thread::sleep(UNDO_TIME));
        Task::perform(wait, move |()| Message::Expire(expiry))
    }

    fn neighbour(&self, step: isize) -> Option<u64> {
        let index = match self.selected.and_then(|id| self.board.index(id)) {
            Some(index) => index.checked_add_signed(step)?,
            None => 0,
        };
        self.board.clips.get(index).map(|clip| clip.id)
    }

    fn progress(&self, id: u64) -> Option<f32> {
        let started = self.playing.get(&id)?;
        let Some(Audio::Ready(samples)) = self.audio.get(&id) else {
            return None;
        };
        Some(started.elapsed().as_secs_f32() / seconds(samples))
    }

    fn send(&mut self, command: Command) {
        if let Ok(engine) = &mut self.engine {
            engine.send(command);
        }
    }

    fn save(&mut self) {
        let config = Config {
            mic_volume: self.mic_volume,
            mic: self.mic.clone(),
            monitor_volume: self.monitor_volume,
            window: [self.window.width, self.window.height],
            theme: self.theme.to_string(),
            font: self.font.0.clone(),
            tray: self.keep_in_tray,
            clips: self.board.clips.clone(),
        };
        if let Err(error) = config::save(&self.config_path, &config) {
            self.notice = Some(Notice::plain(format!("Couldn't save the board. {error:#}")));
        }
    }
}

fn seconds(samples: &[f32]) -> f32 {
    samples.len() as f32 / (CHANNELS as f32 * RATE as f32)
}

fn start_tray() -> (Option<tray::Running>, Task<Message>) {
    match tray::start() {
        Ok((running, actions)) => (Some(running), Task::run(actions, Message::Tray)),
        Err(_) => (None, Task::none()),
    }
}

fn start_engine(
    mic_volume: f32,
    monitor_volume: f32,
    mic: Option<String>,
) -> (Result<Engine, String>, Task<Message>) {
    match Engine::start(mic) {
        Ok((mut engine, mics)) => {
            engine.set_volume(Output::Mic, mic_volume);
            engine.set_volume(Output::Monitor, monitor_volume);
            (Ok(engine), Task::run(mics, Message::Mics))
        }
        Err(error) => (Err(format!("{error:#}")), Task::none()),
    }
}

// escape always reaches the app, even from a text field, so it can cancel a
// rename. every other key only counts when no widget took it.
fn runtime_event(event: Event, status: event::Status, window: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(event) => {
            let escape = matches!(
                &event,
                keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }
            );
            (status == event::Status::Ignored || escape).then_some(Message::Key(event))
        }
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested(window)),
        _ => None,
    }
}

fn load(clip: &Clip) -> Task<Message> {
    let (id, path, gain) = (clip.id, clip.path.clone(), clip.gain);
    Task::perform(
        off_thread(move || decode(&path, gain)),
        move |(audio, gain)| Message::Loaded(id, audio, gain),
    )
}

fn decode(path: &Path, gain: Option<f32>) -> (Audio, Option<f32>) {
    match clip::decode(path) {
        Ok(samples) => {
            let gain = gain.or_else(|| clip::gain(&samples).ok());
            (Audio::Ready(samples), gain)
        }
        Err(_) if !path.exists() => (Audio::Missing, gain),
        Err(_) => (Audio::Broken, gain),
    }
}

async fn pick() -> Vec<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Add sounds")
        .add_filter("Audio", AUDIO)
        .pick_files()
        .await
        .unwrap_or_default()
        .iter()
        .map(|file| file.path().to_owned())
        .collect()
}

fn fonts_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("voicenote/fonts")
}

fn families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    db.load_fonts_dir(fonts_dir());
    let mut names: Vec<String> = db
        .faces()
        .filter_map(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .filter(|name| name != DEFAULT_FAMILY)
        .collect();
    names.sort_unstable_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

// fonts the user added live in the data dir, so they keep working after the
// original file moves. they're loaded into iced on every start.
fn custom_fonts() -> Task<Message> {
    let read = off_thread(|| {
        fs::read_dir(fonts_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| fs::read(entry.path()).ok())
            .collect::<Vec<_>>()
    });
    Task::future(read).then(|files| Task::batch(files.into_iter().map(font::load)).discard())
}

async fn pick_font() -> Result<(Vec<u8>, String), String> {
    let file = rfd::AsyncFileDialog::new()
        .set_title("Add font file")
        .add_filter("Font", &["ttf", "otf"])
        .pick_file()
        .await
        .ok_or_else(|| "No font file picked.".to_owned())?;
    let path = file.path().to_owned();
    off_thread(move || install_font(&path))
        .await
        .map_err(|error| format!("Couldn't add that font. {error:#}"))
}

fn install_font(path: &Path) -> Result<(Vec<u8>, String)> {
    let bytes = fs::read(path)?;
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.clone());
    let family = db
        .faces()
        .find_map(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .context("it isn't a font file")?;
    let dir = fonts_dir();
    fs::create_dir_all(&dir)?;
    fs::copy(path, dir.join(path.file_name().context("no file name")?))?;
    Ok((bytes, family))
}

// decoding is slow enough to stall the window, so it runs on its own thread.
async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.await.expect("worker thread panicked")
}
