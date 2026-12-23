// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use iced::widget::operation;
use iced::{Task, clipboard, font, window};

use super::editor;
use super::tasks::{
    convert, is_video, load, off_thread, pick, pick_font, save_replay, start_engine, start_tray,
};
use super::{Audio, Capture, Message, Notice, Playing, UNDO_TIME, open_window, seconds};
use crate::board::config::{self, Config};
use crate::desktop::control::Request;
use crate::desktop::{about, mic, tray};
use crate::engine::{Command, Mode, Output, Span};
use crate::tools::download;
use crate::tools::install::Feature;
use crate::ui;
use crate::ui::theme::{DEFAULT_FAMILY, FontChoice, Fonts};

impl super::App {
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        Task::batch([task, self.sync_talk()])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AddSounds => {
                self.add_menu = false;
                return Task::perform(pick("Add sounds"), Message::Picked);
            }
            Message::ToggleAddMenu => self.add_menu = !self.add_menu,
            Message::OpenLink => {
                self.add_menu = false;
                self.check(Feature::Links);
                let link = self.link.get_or_insert_default();
                let paste = if link.url.is_empty() {
                    clipboard::read().map(Message::PasteLink)
                } else {
                    Task::none()
                };
                return Task::batch([operation::focus(ui::LINK_FIELD), paste]);
            }
            Message::LinkInput(url) => {
                if let Some(link) = &mut self.link {
                    link.url = url;
                    link.error = None;
                }
            }
            // a link that was just copied is almost always the one to add.
            Message::PasteLink(copied) => {
                let copied = copied.unwrap_or_default();
                let copied = copied.trim();
                if let Some(link) = &mut self.link
                    && link.url.is_empty()
                    && copied.starts_with("http")
                    && !copied.contains(char::is_whitespace)
                {
                    link.url = copied.to_owned();
                    return operation::select_all(ui::LINK_FIELD);
                }
            }
            Message::FetchLink => {
                let dir = self.audio_dir("downloads");
                let Some(link) = &mut self.link else {
                    return Task::none();
                };
                if link.progress.is_some() || link.url.trim().is_empty() {
                    return Task::none();
                }
                link.progress = Some(0.0);
                link.error = None;
                return Task::run(
                    download::start(link.url.trim().to_owned(), dir),
                    Message::Download,
                );
            }
            Message::Download(download::Event::Progress(progress)) => {
                if let Some(link) = &mut self.link {
                    link.progress = Some(progress);
                }
            }
            Message::Download(download::Event::Done(path)) => {
                self.link = None;
                return editor::load_download(path);
            }
            Message::Download(download::Event::Failed(error)) => {
                if let Some(link) = &mut self.link {
                    link.progress = None;
                    link.error = Some(error);
                }
            }
            Message::CloseLink => self.link = None,
            Message::OpenSpeech => return self.open_speech(),
            Message::SpeechInput(text) => {
                if let Some(state) = &mut self.speech {
                    state.text = text;
                    state.error = None;
                }
            }
            Message::Speak => return self.speak(false),
            Message::SaveSpeech => return self.speak(true),
            Message::Spoken(spoken) => return self.spoken(spoken),
            Message::CloseSpeech => self.speech = None,
            Message::Install(feature) => return self.start_install(feature),
            Message::Installing(feature, event) => return self.install_event(feature, event),
            Message::CloseSetup => self.close_setup(),
            Message::Picked(paths) => return self.add(paths),
            Message::Dropped(path) => {
                self.dragging = false;
                return self.add(vec![path]);
            }
            Message::Dragging(dragging) => self.dragging = dragging,
            Message::Locate(id) => {
                return Task::future(pick("Pick another file"))
                    .then(|paths| Task::batch(paths.into_iter().next().map(Task::done)))
                    .map(move |path| Message::Located(id, path));
            }
            Message::Located(id, path) => return self.replace(id, path),
            Message::OpenSearch => {
                self.settings = false;
                self.search.get_or_insert_default();
                return operation::focus(ui::SEARCH_FIELD)
                    .chain(operation::select_all(ui::SEARCH_FIELD));
            }
            Message::SearchInput(words) => {
                self.search = Some(words);
                let first = self.shown().next().map(|clip| clip.id);
                if let Some(id) = first {
                    self.select(id);
                }
            }
            Message::PressFound => {
                let found = self
                    .shown()
                    .map(|clip| clip.id)
                    .find(|&id| self.selected == Some(id));
                if let Some(id) = found {
                    self.play(id);
                }
            }
            Message::CloseSearch => self.search = None,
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
            Message::Converted(id, Ok(path)) => return self.replace(id, path),
            Message::Converted(id, Err(error)) => {
                self.audio.insert(id, Audio::Broken);
                self.notice = Some(Notice::plain(format!(
                    "Couldn't get the audio out of that video. {error}"
                )));
            }
            Message::Press(id) => {
                self.select(id);
                self.play(id);
            }
            Message::Release(id) => self.release(id),
            Message::Hover(id) => self.hovered = id,
            Message::Step(step) => self.selected = self.neighbour(step).or(self.selected),
            Message::OpenPanel(id) => {
                self.select(id);
                self.panel = true;
            }
            Message::ClosePanel => {
                self.settle_name();
                self.panel = false;
            }
            Message::StartRename(id) => {
                self.select(id);
                self.panel = true;
                return operation::focus(ui::NAME_FIELD)
                    .chain(operation::select_all(ui::NAME_FIELD));
            }
            Message::Rename(id, name) => {
                if let Some(clip) = self.board.get_mut(id) {
                    clip.name = name;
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
            Message::EditPad(id) => self.edit_pad(id),
            Message::EditorLoaded(loaded) => self.editor_loaded(loaded),
            Message::EditorSet(edge, seconds) => self.set_edit(edge, seconds),
            Message::Preview => self.toggle_preview(),
            Message::SaveEdit(save) => return self.save_edit(save),
            Message::EditSaved(saved) => return self.edit_saved(saved),
            Message::CloseEditor => self.close_editor(),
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
            Message::SaveReplay => {
                let Ok(engine) = &self.engine else {
                    return Task::none();
                };
                let samples = engine.replay();
                let dir = self.audio_dir("replays");
                let save = off_thread(move || {
                    save_replay(&samples, &dir).map_err(|error| format!("{error:#}"))
                });
                return Task::perform(save, Message::ReplaySaved);
            }
            Message::ReplaySaved(Ok(path)) => return self.add(vec![path]),
            Message::ReplaySaved(Err(error)) => {
                self.notice = Some(Notice::plain(format!("Couldn't save the replay. {error}")));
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
            Message::Mics(mics) => {
                self.mics = mics;
                self.mic_state = mic::state(&self.mics);
            }
            Message::ChangeMic(change) => {
                self.mic_busy = true;
                let work = move || mic::change(change).map_err(|error| format!("{error:#}"));
                return Task::perform(off_thread(work), Message::MicChanged);
            }
            Message::MicChanged(changed) => {
                self.mic_busy = false;
                self.mic_state = mic::state(&self.mics);
                if let Err(error) = changed {
                    let text = format!("Couldn't change your mic. {error}");
                    self.notice = Some(Notice::plain(text));
                }
            }
            Message::SetMic(name) => {
                if let Ok(engine) = &self.engine {
                    engine.use_mic(Some(name.clone()));
                }
                self.mic = Some(name);
                self.save();
            }
            Message::PickAudioFolder => {
                let pick = rfd::AsyncFileDialog::new()
                    .set_title("Folder for saved audio")
                    .pick_folder();
                return Task::perform(pick, |folder| {
                    Message::AudioFolder(folder.map(|folder| folder.path().to_owned()))
                });
            }
            Message::AudioFolder(folder) => {
                if folder.is_some() {
                    self.audio_folder = folder;
                    self.save();
                }
            }
            Message::SetEffect(effect) => {
                if let Ok(engine) = &mut self.engine {
                    engine.set_effect(effect);
                }
                self.effect = effect;
                self.save();
            }
            Message::ToggleSettings => {
                self.settings = !self.settings;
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
            Message::FontAdded(None) => {}
            Message::FontAdded(Some(Ok((bytes, family)))) => {
                let choice = FontChoice(Some(family));
                if !self.families.contains(&choice) {
                    self.families.push(choice.clone());
                }
                let load = font::load(bytes).discard();
                return load.chain(Task::done(Message::SetFont(choice)));
            }
            Message::FontAdded(Some(Err(error))) => self.font_note = Some(error),
            Message::Save => self.save(),
            Message::Retry => {
                let (engine, mics) = start_engine(
                    self.mic_volume,
                    self.monitor_volume,
                    self.mic.clone(),
                    self.effect,
                );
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
                if self.add_menu {
                    self.add_menu = false;
                } else if self.editor.is_some() {
                    self.close_editor();
                } else if self.link.is_some() {
                    self.link = None;
                } else if self.speech.is_some() {
                    self.speech = None;
                } else if self.search.is_some() {
                    self.search = None;
                } else if self.setup {
                    self.close_setup();
                } else if self.settings {
                    self.settings = false;
                } else if self.panel {
                    return self.update(Message::ClosePanel);
                } else {
                    return self.update(Message::StopAll);
                }
            }
            Message::Key(event) => {
                if let Some(capture) = self.capturing {
                    return self.capture(capture, event);
                } else if let Some(message) = self.shortcut(event) {
                    return self.update(message);
                }
            }
            Message::Hotkey(event) => return self.hotkey_event(event),
            Message::CaptureHotkey(target) => self.capturing = Some(Capture::Hotkey(target)),
            Message::CaptureTalk => self.capturing = Some(Capture::Talk),
            Message::ClearTalk => return self.set_talk_key(None),
            Message::Talk(event) => self.talk_event(event),
            Message::TalkTail => self.talk_tail(),
            Message::Mouse(button) => return self.capture_button(button),
            Message::ClearHotkey(target) => self.set_hotkey(target, None),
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
            Message::Tray(tray::Action::Show) | Message::Control(Request::Show) => {
                return self.show_window();
            }
            Message::Control(Request::Play(name)) => {
                if let Some(id) = self.find(&name) {
                    self.play(id);
                }
            }
            Message::Control(Request::Stop(name)) => {
                if let Some(id) = self.find(&name) {
                    self.playing.remove(&id);
                    self.send(Command::Stop(id));
                }
            }
            Message::Control(Request::StopAll) => return self.update(Message::StopAll),
            Message::Control(Request::SaveReplay) => return self.update(Message::SaveReplay),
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
                return window::close(id);
            }
            Message::Quit => {
                self.save();
                return iced::exit();
            }
        }
        Task::none()
    }

    // a video's pad shows up right away and moves over to the extracted audio
    // once that's written.
    pub(super) fn add(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let ids: Vec<u64> = paths.into_iter().map(|path| self.board.add(path)).collect();
        if let Some(&first) = ids.first() {
            self.selected = Some(first);
            self.settings = false;
            self.search = None;
            self.save();
        }
        Task::batch(ids.into_iter().map(|id| self.bring_in(id)))
    }

    fn bring_in(&self, id: u64) -> Task<Message> {
        match self.board.get(id) {
            Some(clip) if is_video(&clip.path) => convert(clip, self.audio_dir("converted")),
            Some(clip) => load(clip),
            None => Task::none(),
        }
    }

    // points a pad at a different file and keeps everything else about it.
    pub(super) fn replace(&mut self, id: u64, path: PathBuf) -> Task<Message> {
        let Some(clip) = self.board.get_mut(id) else {
            return Task::none();
        };
        clip.path = path;
        clip.gain = None;
        self.audio.remove(&id);
        self.save();
        self.bring_in(id)
    }

    // the name field edits the pad as you type, so its name is tidied once the
    // pad stops being the one in the panel. an empty name goes back to the file's.
    pub(super) fn settle_name(&mut self) {
        let Some(clip) = self.selected.and_then(|id| self.board.get_mut(id)) else {
            return;
        };
        let name = clip.name.trim();
        clip.name = if name.is_empty() {
            clip.path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            name.to_owned()
        };
        self.save();
    }

    pub(super) fn select(&mut self, id: u64) {
        if self.selected != Some(id) {
            self.settle_name();
            self.selected = Some(id);
        }
    }

    pub(super) fn play(&mut self, id: u64) {
        let (Some(clip), Some(Audio::Ready(samples))) = (self.board.get(id), self.audio.get(&id))
        else {
            return;
        };
        let command = Command::Play {
            id,
            samples: samples.clone(),
            gain: clip.gain.unwrap_or(1.0) * clip.volume,
            mode: clip.mode,
            span: Span::whole(samples.len() / 2),
        };
        let seconds = seconds(samples);
        if clip.mode == Mode::Toggle && self.playing.contains_key(&id) {
            self.playing.remove(&id);
        } else {
            self.playing.insert(id, Playing::now(seconds));
        }
        self.send(command);
    }

    pub(super) fn release(&mut self, id: u64) {
        if self
            .board
            .get(id)
            .is_some_and(|clip| clip.mode == Mode::Hold)
        {
            self.playing.remove(&id);
            self.send(Command::Stop(id));
        }
    }

    pub(super) fn remove(&mut self, id: u64) -> Task<Message> {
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
        let clips = &self.board.clips;
        self.selected = index
            .and_then(|index| clips.get(index).or(clips.last()))
            .map(|clip| clip.id);
        self.save();
        let wait = off_thread(|| std::thread::sleep(UNDO_TIME));
        Task::perform(wait, move |()| Message::Expire(expiry))
    }

    pub(super) fn neighbour(&self, step: isize) -> Option<u64> {
        let ids: Vec<u64> = self.shown().map(|clip| clip.id).collect();
        let index = match ids.iter().position(|&id| self.selected == Some(id)) {
            Some(index) => index.checked_add_signed(step)?,
            None => 0,
        };
        ids.get(index).copied()
    }

    pub(super) fn progress(&self, id: u64) -> Option<f32> {
        self.playing.get(&id).map(Playing::progress)
    }

    pub(super) fn send(&mut self, command: Command) {
        if let Ok(engine) = &mut self.engine {
            engine.send(command);
        }
    }

    fn show_window(&mut self) -> Task<Message> {
        if let Some(id) = self.window_id {
            return window::gain_focus(id);
        }
        let (id, open) = open_window(self.window);
        self.window_id = Some(id);
        open
    }

    fn find(&self, name: &str) -> Option<u64> {
        self.board
            .clips
            .iter()
            .find(|clip| clip.name.eq_ignore_ascii_case(name))
            .map(|clip| clip.id)
    }

    // what d-bus and the cli see when they list pads.
    pub(super) fn publish_names(&self) {
        if let Ok(mut names) = self.names.lock() {
            *names = self
                .board
                .clips
                .iter()
                .map(|clip| clip.name.clone())
                .collect();
        }
    }

    pub(super) fn save(&mut self) {
        self.publish_names();
        let config = Config {
            mic_volume: self.mic_volume,
            mic: self.mic.clone(),
            effect: self.effect,
            audio_folder: self.audio_folder.clone(),
            monitor_volume: self.monitor_volume,
            window: [self.window.width, self.window.height],
            theme: self.theme.to_string(),
            font: self.font.0.clone(),
            tray: self.keep_in_tray,
            setup_seen: !self.setup,
            stop_hotkey: self.stop_hotkey.clone(),
            replay_hotkey: self.replay_hotkey.clone(),
            talk_key: self.talk_key.clone(),
            talk_token: self.talk_token.clone(),
            clips: self.board.clips.clone(),
        };
        self.rebind();
        if let Err(error) = config::save(&self.config_path, &config) {
            self.notice = Some(Notice::plain(format!("Couldn't save the board. {error:#}")));
        }
    }
}
