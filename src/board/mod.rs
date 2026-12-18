// SPDX-License-Identifier: GPL-3.0-or-later

use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::engine::Mode;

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
