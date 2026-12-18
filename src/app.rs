// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use iced::futures::channel::oneshot;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{Column, mouse_area, opaque, operation, pin, space, stack};
use iced::{Element, Event, Length, Point, Size, Subscription, Task, event, window};

use crate::board::{Board, Clip};
use crate::clip::{CHANNELS, RATE};
use crate::config::{self, Config};
use crate::engine::{Command, Engine, Mode, Output};
use crate::{clip, ui};

const AUDIO: &[&str] = &[
    "wav", "mp3", "ogg", "oga", "flac", "m4a", "aac", "caf", "mka", "webm",
];
const BAR_HEIGHT: f32 = 80.0;

pub fn run() -> iced::Result {
    let path = config::path();
    let (config, notice) = config::load(&path);
    let [width, height] = config.window;
    iced::application(
        move || App::new(path.clone(), config.clone(), notice.clone()),
        App::update,
        App::view,
    )
    .title("voicenote")
    .subscription(App::subscription)
    .window(window::Settings {
        size: Size::new(width, height),
        min_size: Some(Size::new(420.0, 340.0)),
        exit_on_close_request: false,
        platform_specific: window::settings::PlatformSpecific {
            application_id: "voicenote".into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .run()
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
    Undo,
    StopAll,
    SetVolume(Output, f32),
    Save,
    Retry,
    Dismiss,
    Escape,
    Key(keyboard::Event),
    Resized(Size),
    Frame,
    Quit,
}

struct Notice {
    text: String,
    action: &'static str,
    message: Message,
}

pub struct App {
    config_path: PathBuf,
    board: Board,
    audio: HashMap<u64, Audio>,
    playing: HashMap<u64, Instant>,
    engine: Result<Engine, String>,
    mic_volume: f32,
    monitor_volume: f32,
    window: Size,
    selected: Option<u64>,
    menu: Option<(u64, Point)>,
    renaming: Option<(u64, String)>,
    cursor: Point,
    scroll: f32,
    notice: Option<Notice>,
}

impl App {
    fn new(config_path: PathBuf, config: Config, notice: Option<String>) -> (Self, Task<Message>) {
        let board = Board::new(config.clips);
        let loads = Task::batch(board.clips.iter().map(load));
        let app = Self {
            config_path,
            board,
            audio: HashMap::new(),
            playing: HashMap::new(),
            engine: start_engine(config.mic_volume, config.monitor_volume),
            mic_volume: config.mic_volume,
            monitor_volume: config.monitor_volume,
            window: Size::new(config.window[0], config.window[1]),
            selected: None,
            menu: None,
            renaming: None,
            cursor: Point::ORIGIN,
            scroll: 0.0,
            notice: notice.map(|text| Notice {
                text,
                action: "Dismiss",
                message: Message::Dismiss,
            }),
        };
        (app, loads)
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
                self.selected = Some(id);
                self.menu = None;
                self.play(id);
            }
            Message::Release(id) => self.release(id),
            Message::Step(step) => self.selected = self.neighbour(step).or(self.selected),
            Message::OpenMenu(id) => {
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
            Message::FinishRename => {
                if let Some((id, name)) = self.renaming.take()
                    && let Some(clip) = self.board.get_mut(id)
                    && !name.trim().is_empty()
                {
                    clip.name = name.trim().to_owned();
                    self.save();
                }
            }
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
            Message::Remove(id) => self.remove(id),
            Message::Undo => {
                if let Some(id) = self.board.undo() {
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
            Message::Save => self.save(),
            Message::Retry => self.engine = start_engine(self.mic_volume, self.monitor_volume),
            Message::Dismiss => self.notice = None,
            Message::Escape => {
                if self.menu.is_some() {
                    self.menu = None;
                } else if self.renaming.is_some() {
                    self.renaming = None;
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
            Message::Quit => {
                self.save();
                return iced::exit();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let mut layout = Column::new().push(ui::top_bar(self.mic_volume, self.monitor_volume));
        if let Err(error) = &self.engine {
            let text = format!("Can't reach PipeWire, so sounds won't play. {error}");
            layout = layout.push(ui::banner(text, "Retry", Message::Retry));
        }
        if let Some(notice) = &self.notice {
            layout = layout.push(ui::banner(
                notice.text.clone(),
                notice.action,
                notice.message.clone(),
            ));
        }

        let board = if self.board.clips.is_empty() {
            ui::empty()
        } else {
            let pads = self.board.clips.iter().map(|clip| self.pad(clip)).collect();
            ui::board(pads, self.window.width)
        };
        let mut area = stack![mouse_area(board).on_move(Message::CursorMoved)];
        if let Some((id, at)) = self.menu
            && let Some(clip) = self.board.get(id)
        {
            let at = ui::menu_position(at, self.window.width, self.window.height - BAR_HEIGHT);
            let backdrop = mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseMenu)
                .on_right_press(Message::CloseMenu);
            area = area
                .push(opaque(backdrop))
                .push(pin(ui::menu(clip)).position(at));
        }
        layout.push(area.height(Length::Fill)).into()
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(runtime_event);
        if self.playing.is_empty() {
            return events;
        }
        Subscription::batch([events, window::frames().map(|_| Message::Frame)])
    }

    fn pad<'a>(&'a self, clip: &'a Clip) -> Element<'a, Message> {
        let status = match self.audio.get(&clip.id) {
            Some(Audio::Ready(_)) => None,
            Some(Audio::Missing) => Some("File missing"),
            Some(Audio::Broken) => Some("Can't play this file"),
            None => Some("Loading"),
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
            rename,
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
                (Key::Character("z"), true) => Message::Undo,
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
            self.save();
        }
        Task::batch(ids.iter().filter_map(|&id| self.board.get(id)).map(load))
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

    fn remove(&mut self, id: u64) {
        let index = self.board.index(id);
        let Some(clip) = self.board.remove(id) else {
            return;
        };
        let text = format!("Removed {}", clip.name);
        self.notice = Some(Notice {
            text,
            action: "Undo",
            message: Message::Undo,
        });
        self.playing.remove(&id);
        self.send(Command::Stop(id));
        self.menu = None;
        let clips = &self.board.clips;
        self.selected = index
            .and_then(|index| clips.get(index).or(clips.last()))
            .map(|clip| clip.id);
        self.save();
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
        let seconds = samples.len() as f32 / (CHANNELS as f32 * RATE as f32);
        Some(started.elapsed().as_secs_f32() / seconds)
    }

    fn send(&mut self, command: Command) {
        if let Ok(engine) = &mut self.engine {
            engine.send(command);
        }
    }

    fn save(&mut self) {
        let config = Config {
            mic_volume: self.mic_volume,
            monitor_volume: self.monitor_volume,
            window: [self.window.width, self.window.height],
            clips: self.board.clips.clone(),
        };
        if let Err(error) = config::save(&self.config_path, &config) {
            self.notice = Some(Notice {
                text: format!("Couldn't save the board. {error:#}"),
                action: "Dismiss",
                message: Message::Dismiss,
            });
        }
    }
}

fn start_engine(mic_volume: f32, monitor_volume: f32) -> Result<Engine, String> {
    let (mut engine, _) = Engine::start(None).map_err(|error| format!("{error:#}"))?;
    engine.set_volume(Output::Mic, mic_volume);
    engine.set_volume(Output::Monitor, monitor_volume);
    Ok(engine)
}

// escape always reaches the app, even from a text field, so it can cancel a
// rename. every other key only counts when no widget took it.
fn runtime_event(event: Event, status: event::Status, _window: window::Id) -> Option<Message> {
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
        Event::Window(window::Event::CloseRequested) => Some(Message::Quit),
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

// decoding is slow enough to stall the window, so it runs on its own thread.
async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.await.expect("worker thread panicked")
}
