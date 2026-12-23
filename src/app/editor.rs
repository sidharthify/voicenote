// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use anyhow::Result;
use iced::Task;

use super::tasks::{load, off_thread, write_wav};
use super::{App, Audio, Message, Playing};
use crate::engine::clip::{self, Samples};
use crate::engine::edit::{Edge, Edit, peaks};
use crate::engine::{Command, Mode};
use crate::files::free_path;

// the preview isn't a pad, so it gets an id no pad will ever have.
const PREVIEW: u64 = u64::MAX - 1;
const PEAKS: usize = 1200;

// where the audio being edited came from decides how it can be saved.
#[derive(Clone, Debug)]
pub enum Origin {
    Pad(u64),
    Download(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    New,
    Replace,
}

pub struct EditorState {
    pub origin: Origin,
    pub name: String,
    pub samples: Samples,
    pub gain: f32,
    pub peaks: Vec<f32>,
    pub edit: Edit,
    pub saving: Option<Save>,
    pub error: Option<String>,
}

impl EditorState {
    fn new(origin: Origin, name: String, samples: Samples, gain: f32) -> Self {
        Self {
            origin,
            name,
            peaks: peaks(&samples, PEAKS),
            edit: Edit::new(&samples),
            samples,
            gain,
            saving: None,
            error: None,
        }
    }
}

// a downloaded file, decoded and measured so it can be edited.
pub type Loaded = Result<(PathBuf, Samples, f32), String>;

pub fn load_download(path: PathBuf) -> Task<Message> {
    let work = move || {
        let samples = clip::decode(&path).map_err(|error| format!("{error:#}"))?;
        let gain = clip::gain(&samples).unwrap_or(1.0);
        Ok((path, samples, gain))
    };
    Task::perform(off_thread(work), Message::EditorLoaded)
}

impl App {
    pub(super) fn edit_pad(&mut self, id: u64) {
        let (Some(clip), Some(Audio::Ready(samples))) = (self.board.get(id), self.audio.get(&id))
        else {
            return;
        };
        let gain = clip.gain.unwrap_or(1.0) * clip.volume;
        let state = EditorState::new(Origin::Pad(id), clip.name.clone(), samples.clone(), gain);
        self.panel = false;
        self.editor = Some(state);
    }

    pub(super) fn editor_loaded(&mut self, loaded: Loaded) {
        match loaded {
            Ok((path, samples, gain)) => {
                let name = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.editor = Some(EditorState::new(
                    Origin::Download(path),
                    name,
                    samples,
                    gain,
                ));
            }
            Err(error) => {
                self.notice = Some(super::Notice::plain(format!(
                    "Couldn't open the download. {error}"
                )));
            }
        }
    }

    pub(super) fn set_edit(&mut self, edge: Edge, seconds: f32) {
        if let Some(state) = &mut self.editor {
            state.edit.set(edge, seconds);
        }
    }

    // where the preview is, in seconds into the clip.
    pub(super) fn preview_position(&self) -> Option<f32> {
        let state = self.editor.as_ref()?;
        let progress = self.playing.get(&PREVIEW)?.progress().min(1.0);
        Some(state.edit.start + progress * (state.edit.end - state.edit.start))
    }

    pub(super) fn toggle_preview(&mut self) {
        if self.playing.remove(&PREVIEW).is_some() {
            self.send(Command::Stop(PREVIEW));
            return;
        }
        let Some(state) = &self.editor else {
            return;
        };
        let command = Command::Play {
            id: PREVIEW,
            samples: state.samples.clone(),
            gain: state.gain,
            mode: Mode::Restart,
            span: state.edit.span(),
        };
        let seconds = state.edit.end - state.edit.start;
        self.playing.insert(PREVIEW, Playing::now(seconds));
        self.send(command);
    }

    pub(super) fn close_editor(&mut self) {
        if self.playing.remove(&PREVIEW).is_some() {
            self.send(Command::Stop(PREVIEW));
        }
        self.editor = None;
    }

    // an untouched download is added as it is and an untouched pad needs no
    // new file. anything else is written out, so the original never changes.
    pub(super) fn save_edit(&mut self, save: Save) -> Task<Message> {
        let dir = self.audio_dir("edits");
        let Some(state) = &self.editor else {
            return Task::none();
        };
        if state.edit.is_untouched() {
            let origin = state.origin.clone();
            self.close_editor();
            return match (origin, save) {
                (Origin::Download(path), _) => self.add(vec![path]),
                (Origin::Pad(id), Save::New) => self.duplicate(id),
                (Origin::Pad(_), Save::Replace) => Task::none(),
            };
        }
        let rendered = state.edit.render(&state.samples);
        let name = state.name.clone();
        if let Some(state) = &mut self.editor {
            state.saving = Some(save);
            state.error = None;
        }
        let work = move || write_edit(&dir, &name, &rendered).map_err(|error| format!("{error:#}"));
        Task::perform(off_thread(work), Message::EditSaved)
    }

    pub(super) fn edit_saved(&mut self, saved: Result<PathBuf, String>) -> Task<Message> {
        let Some(state) = &mut self.editor else {
            return Task::none();
        };
        let path = match saved {
            Ok(path) => path,
            Err(error) => {
                state.saving = None;
                state.error = Some(error);
                return Task::none();
            }
        };
        let (origin, save) = (state.origin.clone(), state.saving);
        self.close_editor();
        match (origin, save) {
            (Origin::Pad(id), Some(Save::Replace)) => self.replace(id, path),
            _ => self.add(vec![path]),
        }
    }

    pub(super) fn replace(&mut self, id: u64, path: PathBuf) -> Task<Message> {
        let Some(clip) = self.board.get_mut(id) else {
            return Task::none();
        };
        clip.path = path;
        clip.gain = None;
        let task = load(clip);
        self.audio.remove(&id);
        self.save();
        task
    }

    fn duplicate(&mut self, id: u64) -> Task<Message> {
        let Some(clip) = self.board.get(id) else {
            return Task::none();
        };
        self.add(vec![clip.path.clone()])
    }
}

fn write_edit(dir: &Path, name: &str, samples: &[i16]) -> Result<PathBuf> {
    let path = free_path(dir, name, "wav")?;
    write_wav(&path, samples)?;
    Ok(path)
}
