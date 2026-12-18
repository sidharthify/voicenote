// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use iced::Task;
use iced::widget::operation;

use super::tasks::off_thread;
use super::{App, Message, Playing, seconds};
use crate::engine::clip;
use crate::engine::{Command, Mode, Span};
use crate::tools::speech::{self, Event};
use crate::ui::{self, Busy};

// spoken lines aren't pads, so they get an id no pad will ever have.
const SPEECH: u64 = u64::MAX;

#[derive(Default)]
pub struct SpeechState {
    pub text: String,
    pub voice: bool,
    pub busy: Option<Busy>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Spoken {
    Ready(Arc<[f32]>, f32),
    Saved(PathBuf),
}

impl App {
    pub(super) fn open_speech(&mut self) -> Task<Message> {
        self.add_menu = false;
        self.speech.get_or_insert_default().voice = speech::has_voice();
        operation::focus(ui::SPEECH_FIELD)
    }

    pub(super) fn download_voice(&mut self) -> Task<Message> {
        let Some(state) = &mut self.speech else {
            return Task::none();
        };
        state.busy = Some(Busy::Voice(0.0));
        state.error = None;
        Task::run(speech::download_voice(), Message::Voice)
    }

    pub(super) fn voice_event(&mut self, event: Event) {
        let Some(state) = &mut self.speech else {
            return;
        };
        match event {
            Event::Progress(progress) => state.busy = Some(Busy::Voice(progress)),
            Event::Done => {
                state.busy = None;
                state.voice = true;
            }
            Event::Failed(error) => {
                state.busy = None;
                state.error = Some(error);
            }
        }
    }

    // saying a line plays it straight into the mic. saving keeps it as a pad
    // named after what it says.
    pub(super) fn speak(&mut self, save: bool) -> Task<Message> {
        let Some(state) = &mut self.speech else {
            return Task::none();
        };
        let text = state.text.trim().to_owned();
        if text.is_empty() || state.busy.is_some() {
            return Task::none();
        }
        state.busy = Some(Busy::Speaking);
        state.error = None;
        let work = move || {
            let spoken = if save { saved(&text) } else { ready(&text) };
            spoken.map_err(|error| format!("{error:#}"))
        };
        Task::perform(off_thread(work), Message::Spoken)
    }

    pub(super) fn spoken(&mut self, spoken: Result<Spoken, String>) -> Task<Message> {
        if let Some(state) = &mut self.speech {
            state.busy = None;
            state.error = spoken.as_ref().err().cloned();
        }
        match spoken {
            Ok(Spoken::Ready(samples, gain)) => {
                self.playing.insert(SPEECH, Playing::now(seconds(&samples)));
                let span = Span::whole(samples.len() / 2);
                self.send(Command::Play {
                    id: SPEECH,
                    samples,
                    gain,
                    mode: Mode::Restart,
                    span,
                });
                Task::none()
            }
            Ok(Spoken::Saved(path)) => self.add(vec![path]),
            Err(_) => Task::none(),
        }
    }
}

fn ready(text: &str) -> Result<Spoken> {
    let path = dirs::cache_dir()
        .unwrap_or_default()
        .join("voicenote/speech.wav");
    speech::speak(text, &path)?;
    let samples = clip::decode(&path)?;
    let gain = clip::gain(&samples)?;
    Ok(Spoken::Ready(samples, gain))
}

fn saved(text: &str) -> Result<Spoken> {
    let dir = dirs::data_dir()
        .unwrap_or_default()
        .join("voicenote/speech");
    let name: String = text
        .chars()
        .filter(|character| !matches!(character, '/' | '\\' | '\0'))
        .take(40)
        .collect();
    let path = (1..)
        .map(|number| match number {
            1 => dir.join(format!("{name}.wav")),
            _ => dir.join(format!("{name} {number}.wav")),
        })
        .find(|path: &PathBuf| !Path::exists(path))
        .context("no free name for the line")?;
    speech::speak(text, &path)?;
    Ok(Spoken::Saved(path))
}
