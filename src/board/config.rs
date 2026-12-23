// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::board::{Clip, TalkKey, Trigger};
use crate::engine::effects::Effect;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mic_volume: f32,
    pub monitor_volume: f32,
    pub window: [f32; 2],
    pub theme: String,
    pub font: Option<String>,
    pub mic: Option<String>,
    pub effect: Effect,
    pub audio_folder: Option<PathBuf>,
    pub tray: bool,
    pub setup_seen: bool,
    pub stop_hotkey: Option<Trigger>,
    pub replay_hotkey: Option<Trigger>,
    pub talk_key: Option<TalkKey>,
    pub talk_token: Option<String>,
    #[serde(rename = "clip")]
    pub clips: Vec<Clip>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mic_volume: 1.0,
            monitor_volume: 0.5,
            window: [960.0, 640.0],
            theme: "Follow system".to_owned(),
            font: None,
            mic: None,
            effect: Effect::None,
            audio_folder: None,
            tray: true,
            setup_seen: false,
            stop_hotkey: None,
            replay_hotkey: None,
            talk_key: None,
            talk_token: None,
            clips: Vec::new(),
        }
    }
}

pub fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_default()
        .join("voicenote/board.toml")
}

// a board that won't parse is moved aside rather than overwritten by the
// next save, so a bad hand edit never costs anyone their pads.
pub fn load(path: &Path) -> (Config, Option<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        return (Config::default(), None);
    };
    match toml::from_str(&text) {
        Ok(config) => (config, None),
        Err(error) => {
            let aside = path.with_extension("toml.broken");
            let _ = fs::rename(path, &aside);
            let notice = format!(
                "Couldn't read {}, so the board starts empty. The old file is at {}. {}",
                path.display(),
                aside.display(),
                error.message(),
            );
            (Config::default(), Some(notice))
        }
    }
}

pub fn save(path: &Path, config: &Config) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("toml.partial");
    fs::write(&partial, toml::to_string(config)?)?;
    fs::rename(partial, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Mode;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("voicenote-config-{name}"));
        let _ = fs::remove_dir_all(&dir);
        dir.join("board.toml")
    }

    #[test]
    fn round_trips() {
        let path = temp("round-trip");
        let config = Config {
            mic_volume: 0.8,
            clips: vec![Clip {
                name: "airhorn".into(),
                path: "/sounds/airhorn.ogg".into(),
                mode: Mode::Toggle,
                gain: Some(0.5),
                ..Clip::default()
            }],
            ..Config::default()
        };
        save(&path, &config).unwrap();
        assert_eq!(load(&path), (config, None));
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(load(&temp("missing")), (Config::default(), None));
    }

    #[test]
    fn broken_file_is_moved_aside() {
        let path = temp("broken");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "mic_volume = [").unwrap();
        let (config, notice) = load(&path);
        assert_eq!(config, Config::default());
        assert!(notice.is_some());
        assert!(!path.exists());
        assert!(path.with_extension("toml.broken").exists());
    }

    #[test]
    fn partial_file_fills_in_defaults() {
        let path = temp("partial");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[[clip]]\npath = \"/a.ogg\"\n").unwrap();
        let (config, _) = load(&path);
        assert_eq!(config.clips[0].volume, 1.0);
        assert_eq!(config.monitor_volume, 0.5);
    }
}
