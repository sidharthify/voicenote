// SPDX-License-Identifier: GPL-3.0-or-later

use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::engine::clip::RATE;
use crate::engine::{Mode, Span};

pub mod config;
mod talk;
mod trigger;

pub use talk::{Input, TalkKey};
pub use trigger::Trigger;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    #[serde(skip)]
    pub id: u64,
    pub key: String,
    pub name: String,
    pub path: PathBuf,
    pub volume: f32,
    pub mode: Mode,
    pub gain: Option<f32>,
    pub hotkey: Option<Trigger>,
    pub start: f32,
    pub end: Option<f32>,
    pub fade_in: f32,
    pub fade_out: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
    FadeIn,
    FadeOut,
}

const SHORTEST: f32 = 0.05;

impl Clip {
    // what part of a clip this many frames long plays, in frames.
    pub fn span(&self, frames: usize) -> Span {
        let to_frames = |seconds: f32| (seconds.max(0.0) * RATE as f32) as usize;
        Span {
            start: to_frames(self.start),
            end: self.end.map_or(frames, to_frames),
            fade_in: to_frames(self.fade_in),
            fade_out: to_frames(self.fade_out),
        }
        .within(frames)
    }

    // start stays a little before end, and an end at the clip's length means
    // no trim, so a clip that gets replaced by a longer file still plays out.
    pub fn set(&mut self, edge: Edge, seconds: f32, length: f32) {
        let seconds = seconds.clamp(0.0, length);
        let end = self.end.unwrap_or(length);
        match edge {
            Edge::Start => self.start = seconds.min(end - SHORTEST).max(0.0),
            Edge::End => {
                let end = seconds.max(self.start + SHORTEST);
                self.end = (end < length).then_some(end);
            }
            Edge::FadeIn => self.fade_in = seconds,
            Edge::FadeOut => self.fade_out = seconds,
        }
    }
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            id: 0,
            key: String::new(),
            name: String::new(),
            path: PathBuf::new(),
            volume: 1.0,
            mode: Mode::Restart,
            gain: None,
            hotkey: None,
            start: 0.0,
            end: None,
            fade_in: 0.0,
            fade_out: 0.0,
        }
    }
}

// ids only live for one run. they let the ui and the mixers agree on which
// clip is which while pads get reordered and removed. keys are saved with the
// clip and stay the same across runs, which global shortcuts need.
#[derive(Default)]
pub struct Board {
    pub clips: Vec<Clip>,
    removed: Vec<(usize, Clip)>,
    next_id: u64,
}

impl Board {
    pub fn new(clips: Vec<Clip>) -> Self {
        let mut board = Self::default();
        for clip in clips {
            board.push(clip);
        }
        board
    }

    pub fn add(&mut self, path: PathBuf) -> u64 {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.push(Clip {
            name,
            path,
            ..Clip::default()
        })
    }

    pub fn index(&self, id: u64) -> Option<usize> {
        self.clips.iter().position(|clip| clip.id == id)
    }

    pub fn get(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|clip| clip.id == id)
    }

    pub fn remove(&mut self, id: u64) -> Option<&Clip> {
        let index = self.index(id)?;
        self.removed.push((index, self.clips.remove(index)));
        self.removed.last().map(|(_, clip)| clip)
    }

    pub fn undo(&mut self) -> Option<u64> {
        let (index, clip) = self.removed.pop()?;
        let id = clip.id;
        self.clips.insert(index.min(self.clips.len()), clip);
        Some(id)
    }

    pub fn shift(&mut self, id: u64, by: isize) {
        let Some(from) = self.index(id) else {
            return;
        };
        let to = from
            .saturating_add_signed(by)
            .min(self.clips.len().saturating_sub(1));
        let clip = self.clips.remove(from);
        self.clips.insert(to, clip);
    }

    fn push(&mut self, clip: Clip) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let key = if clip.key.is_empty() {
            format!("{:016x}", RandomState::new().hash_one(id))
        } else {
            clip.key
        };
        self.clips.push(Clip { id, key, ..clip });
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(names: &[&str]) -> Board {
        let mut board = Board::default();
        for name in names {
            board.add(PathBuf::from(format!("/sounds/{name}.ogg")));
        }
        board
    }

    fn names(board: &Board) -> Vec<&str> {
        board.clips.iter().map(|clip| clip.name.as_str()).collect()
    }

    #[test]
    fn names_clips_after_their_file() {
        assert_eq!(names(&board(&["airhorn", "bruh"])), ["airhorn", "bruh"]);
    }

    #[test]
    fn ids_stay_unique_after_removal() {
        let mut board = board(&["a", "b"]);
        board.remove(1);
        let id = board.add(PathBuf::from("c.ogg"));
        assert_ne!(id, 0);
        assert_ne!(id, 1);
    }

    #[test]
    fn undo_puts_clip_back_in_place() {
        let mut board = board(&["a", "b", "c"]);
        board.remove(1);
        board.remove(0);
        assert_eq!(names(&board), ["c"]);
        assert_eq!(board.undo(), Some(0));
        assert_eq!(board.undo(), Some(1));
        assert_eq!(names(&board), ["a", "b", "c"]);
        assert_eq!(board.undo(), None);
    }

    #[test]
    fn trim_keeps_start_before_end() {
        let mut clip = Clip::default();
        clip.set(Edge::End, 1.0, 4.0);
        clip.set(Edge::Start, 3.0, 4.0);
        assert_eq!(clip.end, Some(1.0));
        assert!(clip.start < 1.0);
        clip.set(Edge::End, 4.0, 4.0);
        assert_eq!(clip.end, None);
    }

    #[test]
    fn span_is_in_frames() {
        let clip = Clip {
            start: 0.5,
            end: Some(1.0),
            fade_in: 0.1,
            ..Clip::default()
        };
        let span = clip.span(RATE as usize * 2);
        assert_eq!(span.start, RATE as usize / 2);
        assert_eq!(span.end, RATE as usize);
        assert_eq!(span.fade_in, RATE as usize / 10);
    }

    #[test]
    fn keys_are_unique_and_kept() {
        let board = board(&["a", "b"]);
        assert_ne!(board.clips[0].key, board.clips[1].key);
        let reloaded = Board::new(board.clips.clone());
        assert_eq!(reloaded.clips[0].key, board.clips[0].key);
    }

    #[test]
    fn shift_moves_and_stops_at_edges() {
        let mut board = board(&["a", "b", "c"]);
        board.shift(0, 1);
        assert_eq!(names(&board), ["b", "a", "c"]);
        board.shift(0, 5);
        assert_eq!(names(&board), ["b", "c", "a"]);
        board.shift(1, -5);
        assert_eq!(names(&board), ["b", "c", "a"]);
    }
}
