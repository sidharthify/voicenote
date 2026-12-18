// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::time::Instant;

use iced::widget::operation;
use iced::{Task, font, window};

use super::tasks::{load, off_thread, pick, pick_font, start_engine, start_tray};
use super::{Audio, Message, Notice, UNDO_TIME, seconds, window_settings};
use crate::board::config::{self, Config};
use crate::desktop::{about, tray};
use crate::engine::{Command, Mode, Output};
use crate::ui;
use crate::ui::theme::{DEFAULT_FAMILY, FontChoice, Fonts};

impl super::App {
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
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

    pub(super) fn add(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let ids: Vec<u64> = paths.into_iter().map(|path| self.board.add(path)).collect();
        if let Some(&first) = ids.first() {
            self.selected = Some(first);
            self.settings = false;
            self.save();
        }
        Task::batch(ids.iter().filter_map(|&id| self.board.get(id)).map(load))
    }

    pub(super) fn finish_rename(&mut self) {
        if let Some((id, name)) = self.renaming.take()
            && let Some(clip) = self.board.get_mut(id)
            && !name.trim().is_empty()
        {
            clip.name = name.trim().to_owned();
            self.save();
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
        };
        if clip.mode == Mode::Toggle && self.playing.contains_key(&id) {
            self.playing.remove(&id);
        } else {
            self.playing.insert(id, Instant::now());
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
        self.menu = None;
        let clips = &self.board.clips;
        self.selected = index
            .and_then(|index| clips.get(index).or(clips.last()))
            .map(|clip| clip.id);
        self.save();
        let wait = off_thread(|| std::thread::sleep(UNDO_TIME));
        Task::perform(wait, move |()| Message::Expire(expiry))
    }

    pub(super) fn neighbour(&self, step: isize) -> Option<u64> {
        let index = match self.selected.and_then(|id| self.board.index(id)) {
            Some(index) => index.checked_add_signed(step)?,
            None => 0,
        };
        self.board.clips.get(index).map(|clip| clip.id)
    }

    pub(super) fn progress(&self, id: u64) -> Option<f32> {
        let started = self.playing.get(&id)?;
        let Some(Audio::Ready(samples)) = self.audio.get(&id) else {
            return None;
        };
        Some(started.elapsed().as_secs_f32() / seconds(samples))
    }

    pub(super) fn send(&mut self, command: Command) {
        if let Ok(engine) = &mut self.engine {
            engine.send(command);
        }
    }

    pub(super) fn save(&mut self) {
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
