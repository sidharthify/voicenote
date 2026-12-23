// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Result;
use iced::keyboard;
use iced::theme::Mode as SystemMode;
use iced::widget::{Column, mouse_area, opaque, pin, row, space, stack};
use iced::{Element, Length, Point, Size, Subscription, Task, Theme, event, window};

use futures_channel::mpsc::UnboundedReceiver;

use crate::board::config::{self, Config};
use crate::board::{Board, Clip};
use crate::board::{TalkKey, Trigger};
use crate::desktop::control::{self, Names, Request, Serve};
use crate::desktop::hotkeys::{self as global, Binding, Hotkeys};
use crate::desktop::talk::{self as push_to_talk, Talk};
use crate::desktop::{about, mic, tray};
use crate::engine::clip::{CHANNELS, RATE, Samples};
use crate::engine::edit::Edge;
use crate::engine::effects::Effect;
use crate::engine::{Engine, Mics, Mode, Output};
use crate::tools::download;
use crate::tools::install::{self, Feature};
use crate::ui::theme::{Choice, FONT_FILES, FontChoice, Fonts};
use crate::ui::{self, Status};
use speech::{SpeechState, Spoken};

mod editor;
mod hotkeys;
mod keys;
mod setup;
mod speech;
mod talk;
mod tasks;
mod update;

pub use editor::Save;
use editor::{EditorState, Loaded};
pub use hotkeys::{Capture, Target};
use keys::runtime_event;
pub use setup::Install;
use tasks::{custom_fonts, families, load, off_thread, start_engine, start_tray};

const AUDIO: &[&str] = &[
    "wav", "mp3", "ogg", "oga", "opus", "flac", "m4a", "aac", "caf", "mka",
];
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm"];
const MIC_MISSING: &str = "Others can't hear your sounds until voicenote is added to your mic. It needs admin rights, restarts audio and lets Windows load unsigned audio plugins.";
const UNDO_TIME: Duration = Duration::from_secs(4);

pub fn run() -> iced::Result {
    let names = Names::default();
    let control = match control::serve(names.clone()) {
        Ok(Serve::AlreadyRunning) => {
            let _ = control::show();
            return Ok(());
        }
        Ok(Serve::Started(connection, requests)) => Some((connection, requests)),
        Err(_) => None,
    };
    // boot is called once, but iced takes it as Fn, so the parts it hands over
    // sit in a mutex it can take them out of.
    let control = Mutex::new(control);
    let path = config::path();
    let (config, notice) = config::load(&path);
    let fonts = Fonts::new(&FontChoice(config.font.clone()));
    let mut app = iced::daemon(
        move || {
            let control = control.lock().ok().and_then(|mut control| control.take());
            App::new(
                path.clone(),
                config.clone(),
                notice.clone(),
                names.clone(),
                control,
            )
        },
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
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: crate::APP_ID.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn open_window(size: Size) -> (window::Id, Task<Message>) {
    let (id, open) = window::open(window_settings(size));
    #[cfg(windows)]
    let open = open
        .then(window::raw_id::<Message>)
        .map(crate::desktop::icon::show);
    (id, open.discard())
}

#[derive(Clone, Debug)]
pub enum Audio {
    Ready(Samples),
    Missing,
    Broken,
}

#[derive(Clone, Debug)]
pub enum Message {
    AddSounds,
    ToggleAddMenu,
    OpenLink,
    LinkInput(String),
    PasteLink(Option<String>),
    FetchLink,
    Download(download::Event),
    CloseLink,
    OpenSpeech,
    SpeechInput(String),
    Speak,
    SaveSpeech,
    Spoken(Result<Spoken, String>),
    CloseSpeech,
    Install(Feature),
    Installing(Feature, install::Event),
    CloseSetup,
    Picked(Vec<PathBuf>),
    Dropped(PathBuf),
    Dragging(bool),
    Locate(u64),
    Located(u64, PathBuf),
    OpenSearch,
    SearchInput(String),
    PressFound,
    CloseSearch,
    Loaded(u64, Audio, Option<f32>),
    Converted(u64, Result<PathBuf, String>),
    Press(u64),
    Release(u64),
    Hover(Option<u64>),
    Step(isize),
    OpenPanel(u64),
    ClosePanel,
    StartRename(u64),
    Rename(u64, String),
    SetMode(u64, Mode),
    SetClipVolume(u64, f32),
    EditPad(u64),
    EditorLoaded(Loaded),
    EditorSet(Edge, f32),
    Preview,
    SaveEdit(Save),
    EditSaved(Result<PathBuf, String>),
    CloseEditor,
    Shift(u64, isize),
    Remove(u64),
    Undo(usize),
    StopAll,
    SaveReplay,
    ReplaySaved(Result<PathBuf, String>),
    SetVolume(Output, f32),
    Mics(Mics),
    SetMic(String),
    ChangeMic(mic::Change),
    MicChanged(Result<(), String>),
    SetEffect(Effect),
    PickAudioFolder,
    AudioFolder(Option<PathBuf>),
    ToggleSettings,
    Contributors(Result<Vec<String>, String>),
    AuthorLink(String),
    Open(String),
    SetTheme(Choice),
    SystemTheme(SystemMode),
    SetFont(FontChoice),
    Families(Vec<String>),
    AddFont,
    FontAdded(Option<Result<(Vec<u8>, String), String>>),
    Save,
    Retry,
    Dismiss,
    Expire(u64),
    Escape,
    Key(keyboard::Event),
    Resized(Size),
    Frame,
    Tray(tray::Action),
    Control(Request),
    SetTray(bool),
    Hotkey(global::Event),
    CaptureHotkey(Target),
    ClearHotkey(Target),
    CaptureTalk,
    ClearTalk,
    Talk(push_to_talk::Event),
    TalkTail,
    Mouse(iced::mouse::Button),
    CloseRequested(window::Id),
    Quit,
}

// a sound that's playing, with how long it runs once trimmed.
struct Playing {
    started: Instant,
    seconds: f32,
}

impl Playing {
    fn now(seconds: f32) -> Self {
        Self {
            started: Instant::now(),
            seconds,
        }
    }

    fn progress(&self) -> f32 {
        self.started.elapsed().as_secs_f32() / self.seconds
    }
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

#[derive(Default)]
struct LinkState {
    url: String,
    progress: Option<f32>,
    error: Option<String>,
}

pub struct App {
    config_path: PathBuf,
    board: Board,
    audio: HashMap<u64, Audio>,
    playing: HashMap<u64, Playing>,
    engine: Result<Engine, String>,
    mic: Option<String>,
    mics: Mics,
    mic_state: mic::State,
    mic_busy: bool,
    effect: Effect,
    audio_folder: Option<PathBuf>,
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
    panel: bool,
    add_menu: bool,
    installs: [Install; 2],
    setup: bool,
    dragging: bool,
    search: Option<String>,
    link: Option<LinkState>,
    speech: Option<SpeechState>,
    editor: Option<EditorState>,
    notice: Option<Notice>,
    expiries: u64,
    hotkeys: Hotkeys,
    bindings: Vec<(Binding, Target)>,
    bound: HashMap<String, String>,
    hotkey_error: Option<String>,
    capturing: Option<Capture>,
    stop_hotkey: Option<Trigger>,
    replay_hotkey: Option<Trigger>,
    talk_key: Option<TalkKey>,
    talk_token: Option<String>,
    talk: Option<Talk>,
    talk_error: Option<String>,
    talking: bool,
    releasing: bool,
    names: Names,
    _control: Option<control::Server>,
}

impl App {
    fn new(
        config_path: PathBuf,
        config: Config,
        notice: Option<String>,
        names: Names,
        control: Option<(control::Server, UnboundedReceiver<Request>)>,
    ) -> (Self, Task<Message>) {
        let (control, requests) = match control {
            Some((connection, requests)) => {
                (Some(connection), Task::run(requests, Message::Control))
            }
            None => (None, Task::none()),
        };
        let board = Board::new(config.clips);
        let font = FontChoice(config.font);
        let window = Size::new(config.window[0], config.window[1]);
        let (window_id, open) = open_window(window);
        let (tray, tray_actions) = if config.tray {
            start_tray()
        } else {
            (None, Task::none())
        };
        let (hotkeys, hotkey_events) = global::start();
        let (engine, mics) = start_engine(
            config.mic_volume,
            config.monitor_volume,
            config.mic.clone(),
            config.effect,
        );
        let tasks = Task::batch(board.clips.iter().map(load).chain([
            open,
            requests,
            tray_actions,
            mics,
            Task::run(hotkey_events, Message::Hotkey),
            iced::system::theme().map(Message::SystemTheme),
            Task::perform(off_thread(families), Message::Families),
            custom_fonts(),
        ]));
        let installs = Feature::ALL.map(Install::new);
        let setup =
            !config.setup_seen && installs.iter().any(|install| !install.missing.is_empty());
        let mut app = Self {
            config_path,
            board,
            audio: HashMap::new(),
            playing: HashMap::new(),
            engine,
            mic: config.mic,
            mics: Mics::default(),
            mic_state: mic::State::BuiltIn,
            mic_busy: false,
            effect: config.effect,
            audio_folder: config.audio_folder,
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
            panel: false,
            add_menu: false,
            installs,
            setup,
            dragging: false,
            search: None,
            link: None,
            speech: None,
            editor: None,
            notice: notice.map(Notice::plain),
            expiries: 0,
            hotkeys,
            bindings: Vec::new(),
            bound: HashMap::new(),
            hotkey_error: None,
            capturing: None,
            stop_hotkey: config.stop_hotkey,
            replay_hotkey: config.replay_hotkey,
            talk_key: config.talk_key,
            talk_token: config.talk_token,
            talk: None,
            talk_error: None,
            talking: false,
            releasing: false,
            names,
            _control: control,
        };
        app.rebind();
        app.publish_names();
        let talk = app.start_talk();
        (app, Task::batch([tasks, talk]))
    }

    fn view(&self, _window: window::Id) -> Element<'_, Message> {
        let fonts = self.fonts;
        let mut layout = Column::new().push(ui::top_bar(
            self.mic_volume,
            self.monitor_volume,
            self.window.width,
            fonts,
        ));
        if let Err(failed) = &self.engine {
            let text = format!("Sounds won't play. {failed}");
            let retry = [("Retry", Message::Retry)];
            layout = layout.push(ui::banner(text, retry, None, fonts));
        } else if self.mic_state == mic::State::Missing {
            let set_up = ("Set up mic", Message::ChangeMic(mic::Change::Add));
            let (text, action) = if self.mic_busy {
                ("Setting up your mic. Audio stops for a moment.", None)
            } else {
                (MIC_MISSING, Some(set_up))
            };
            layout = layout.push(ui::banner(text.to_owned(), action, None, fonts));
        }
        if self.dragging {
            let text = "Drop it to add it to the board".to_owned();
            layout = layout.push(ui::banner(text, None, None, fonts));
        }
        if self.setup {
            layout = layout.push(ui::setup(&self.installs, fonts));
        }
        if let Some(feature) = self.wanted() {
            let close = match feature {
                Feature::Links => Message::CloseLink,
                Feature::Speech => Message::CloseSpeech,
            };
            layout = layout.push(ui::needs(self.install(feature), close, fonts));
        }
        if let Some(link) = &self.link
            && self.install(Feature::Links).missing.is_empty()
        {
            layout = layout.push(
                ui::Link {
                    url: &link.url,
                    progress: link.progress,
                    error: link.error.as_deref(),
                    fonts,
                }
                .view(),
            );
        }
        if let Some(state) = &self.speech
            && self.install(Feature::Speech).missing.is_empty()
        {
            layout = layout.push(
                ui::Speech {
                    text: &state.text,
                    speaking: state.speaking,
                    error: state.error.as_deref(),
                    fonts,
                }
                .view(),
            );
        }
        if let Some(words) = &self.search {
            layout = layout.push(
                ui::Search {
                    words,
                    found: self.shown().count(),
                    fonts,
                }
                .view(),
            );
        }
        if let Some(notice) = &self.notice {
            let undo = (notice.removed > 0).then_some(("Undo", Message::Undo(notice.removed)));
            let close = Some(Message::Dismiss);
            layout = layout.push(ui::banner(notice.text.clone(), undo, close, fonts));
        }

        let content = if let Some(state) = &self.editor {
            ui::Editor {
                name: &state.name,
                peaks: &state.peaks,
                edit: state.edit,
                playhead: self.preview_position(),
                saving: state.saving.is_some(),
                error: state.error.as_deref(),
                is_pad: matches!(state.origin, editor::Origin::Pad(_)),
                fonts,
            }
            .view()
        } else if self.settings {
            ui::Settings {
                theme: &self.theme,
                font: &self.font,
                families: &self.families,
                font_note: self.font_note.as_deref(),
                mic: self.mic_state,
                mic_busy: self.mic_busy,
                keep_in_tray: self.keep_in_tray,
                tray_missing: self.keep_in_tray && self.tray.is_none(),
                contributors: self.contributors.as_ref(),
                author_link: &self.author_link,
                stop_hotkey: self.hotkey_label(Target::StopAll),
                capturing_stop: self.capturing == Some(Capture::Hotkey(Target::StopAll)),
                replay_hotkey: self.hotkey_label(Target::Replay),
                capturing_replay: self.capturing == Some(Capture::Hotkey(Target::Replay)),
                talk_key: self.talk_key.as_ref().map(|key| key.label().to_owned()),
                capturing_talk: self.capturing == Some(Capture::Talk),
                talk_error: self.talk_error.as_deref(),
                hotkey_error: self.hotkey_error.as_deref(),
                audio_folder: self.audio_root().display().to_string(),
                fonts,
            }
            .view()
        } else if self.board.clips.is_empty() {
            ui::empty(fonts)
        } else if let Some(words) = &self.search
            && self.shown().next().is_none()
        {
            ui::no_match(words, fonts)
        } else {
            let pads = self.shown().map(|clip| self.pad(clip)).collect();
            ui::board(pads, self.board_width())
        };
        let panel = self
            .selected
            .filter(|_| self.panel_open())
            .and_then(|id| self.board.get(id))
            .map(|clip| {
                let target = Target::Pad(clip.id);
                ui::Panel {
                    clip,
                    hotkey: self.hotkey_label(target),
                    capturing: self.capturing == Some(Capture::Hotkey(target)),
                    status: self.status(clip.id),
                    fonts,
                }
                .view()
            });
        layout = layout.push(row![content].extend(panel).height(Length::Fill));
        if self.engine.is_ok() {
            layout = layout.push(ui::status_bar(
                &self.mics,
                self.mic.as_deref(),
                self.effect,
                fonts,
            ));
        }
        if !self.add_menu {
            return layout.into();
        }
        let backdrop = mouse_area(space().width(Length::Fill).height(Length::Fill))
            .on_press(Message::ToggleAddMenu)
            .on_right_press(Message::ToggleAddMenu);
        stack![
            layout,
            opaque(backdrop),
            pin(ui::add_menu(fonts)).position(Point::new(ui::PADDING, 58.0)),
        ]
        .into()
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
        ui::Pad {
            clip,
            status: self.status(clip.id),
            progress: self.progress(clip.id),
            selected: self.selected == Some(clip.id),
            hovered: self.hovered == Some(clip.id),
            hotkey: self.hotkey_label(Target::Pad(clip.id)),
            fonts: self.fonts,
        }
        .view()
    }
}

impl App {
    fn panel_open(&self) -> bool {
        self.panel && !self.settings && self.editor.is_none() && self.selected.is_some()
    }

    // the board shares the window with the panel when one is open.
    fn board_width(&self) -> f32 {
        let panel = if self.panel_open() {
            ui::PANEL_WIDTH + 1.0
        } else {
            0.0
        };
        self.window.width - panel
    }

    // downloads, replays, speech and edits each get a folder inside the one the
    // user picked, or the data dir when they haven't.
    fn audio_root(&self) -> PathBuf {
        self.audio_folder
            .clone()
            .unwrap_or_else(|| dirs::data_dir().unwrap_or_default().join("voicenote"))
    }

    fn audio_dir(&self, kind: &str) -> PathBuf {
        self.audio_root().join(kind)
    }

    fn status(&self, id: u64) -> Status {
        match self.audio.get(&id) {
            Some(Audio::Ready(samples)) => Status::Ready {
                seconds: seconds(samples),
            },
            Some(Audio::Missing) => Status::Missing,
            Some(Audio::Broken) => Status::Broken,
            None => Status::Loading,
        }
    }

    // the pads on screen, which is all of them until a search narrows it down.
    fn shown(&self) -> impl Iterator<Item = &Clip> {
        let words = self.search.as_deref().unwrap_or_default().to_lowercase();
        self.board
            .clips
            .iter()
            .filter(move |clip| clip.name.to_lowercase().contains(&words))
    }
}

fn seconds(samples: &[i16]) -> f32 {
    samples.len() as f32 / (CHANNELS as f32 * RATE as f32)
}
