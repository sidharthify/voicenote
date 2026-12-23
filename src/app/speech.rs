// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use iced::Task;
use iced::widget::operation;

use super::tasks::off_thread;
use super::{App, Message, Playing, seconds};
use crate::engine::clip::{self, Samples};
use crate::engine::{Command, Mode, Span};
use crate::files::free_path;
use crate::tools::install::Feature;
use crate::tools::speech;
use crate::ui;

// spoken lines aren't pads, so they get an id no pad will ever have.
const SPEECH: u64 = u64::MAX;

#[derive(Default)]
pub struct SpeechState {
    pub text: String,
    pub speaking: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Spoken {
    Ready(Samples, f32),
    Saved(PathBuf),
}

impl App {
    pub(super) fn open_speech(&mut self) -> Task<Message> {
        self.add_menu = false;
        self.check(Feature::Speech);
        self.speech.get_or_insert_default();
        operation::focus(ui::SPEECH_FIELD)
    }

    // saying a line plays it straight into the mic. saving keeps it as a pad
    // named after what it says.
    pub(super) fn speak(&mut self, save: bool) -> Task<Message> {
        let dir = self.audio_dir("speech");
        let Some(state) = &mut self.speech else {
            return Task::none();
        };
        let text = state.text.trim().to_owned();
        if text.is_empty() || state.speaking {
            return Task::none();
        }
        state.speaking = true;
        state.error = None;
        let work = move || {
            let spoken = if save {
                saved(&text, &dir)
            } else {
                ready(&text)
            };
            spoken.map_err(|error| format!("{error:#}"))
        };
        Task::perform(off_thread(work), Message::Spoken)
    }

    pub(super) fn spoken(&mut self, spoken: Result<Spoken, String>) -> Task<Message> {
        if let Some(state) = &mut self.speech {
            state.speaking = false;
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
                // the next line can be typed right over the one just said.
                operation::focus(ui::SPEECH_FIELD).chain(operation::select_all(ui::SPEECH_FIELD))
            }
            Ok(Spoken::Saved(path)) => self.add(vec![path]),
            Err(_) => Task::none(),
        }
    }
}

fn say(text: &str) -> Result<PathBuf> {
    let path = dirs::cache_dir()
        .unwrap_or_default()
        .join("voicenote/speech.wav");
    speech::speak(text, &path)?;
    Ok(path)
}

fn ready(text: &str) -> Result<Spoken> {
    let samples = clip::decode(&say(text)?)?;
    let gain = clip::gain(&samples)?;
    Ok(Spoken::Ready(samples, gain))
}

// windows is the strict one about what a file name can have in it.
fn saved(text: &str, dir: &Path) -> Result<Spoken> {
    let name: String = text
        .chars()
        .filter(|&character| !character.is_control() && !r#"/\<>:"|?*"#.contains(character))
        .take(40)
        .collect();
    let name = match name.trim() {
        "" => "Speech",
        name => name,
    };
    let path = free_path(dir, name, "wav")?;
    fs::copy(say(text)?, &path)?;
    Ok(Spoken::Saved(path))
}
