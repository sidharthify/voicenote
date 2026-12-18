// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use futures_channel::mpsc::UnboundedSender;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::board::Trigger;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{Hotkeys, start};
#[cfg(windows)]
pub use windows::{Hotkeys, start};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub id: String,
    pub description: String,
    pub trigger: Trigger,
}

#[derive(Clone, Debug)]
pub enum Event {
    Pressed(String),
    Released(String),
    // what the desktop says each shortcut is bound to, which can differ from
    // what was asked for once the user changes it in the desktop's settings.
    Bound(HashMap<String, String>),
    Failed(String),
}

// keys voicenote grabs itself, which is how x11 and windows do it. on
// windows this has to live on the thread with the window's message loop.
struct Grabs {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    ids: Arc<Mutex<HashMap<u32, String>>>,
    events: UnboundedSender<Event>,
}

impl Grabs {
    fn new(events: UnboundedSender<Event>) -> Result<Self> {
        let ids: Arc<Mutex<HashMap<u32, String>>> = Arc::default();
        GlobalHotKeyEvent::set_event_handler(Some({
            let ids = ids.clone();
            let events = events.clone();
            move |event: GlobalHotKeyEvent| {
                let Some(id) = ids.lock().ok().and_then(|ids| ids.get(&event.id).cloned()) else {
                    return;
                };
                let event = match event.state {
                    HotKeyState::Pressed => Event::Pressed(id),
                    HotKeyState::Released => Event::Released(id),
                };
                let _ = events.unbounded_send(event);
            }
        }));
        Ok(Self {
            manager: GlobalHotKeyManager::new()?,
            registered: Vec::new(),
            ids,
            events,
        })
    }

    fn bind(&mut self, list: &[Binding]) -> Result<()> {
        self.manager.unregister_all(&self.registered)?;
        let hotkeys: Vec<(HotKey, &Binding)> = list
            .iter()
            .filter_map(|binding| Some((binding.trigger.to_string().parse().ok()?, binding)))
            .collect();
        self.registered = hotkeys.iter().map(|(hotkey, _)| *hotkey).collect();
        self.manager.register_all(&self.registered)?;
        if let Ok(mut ids) = self.ids.lock() {
            *ids = hotkeys
                .iter()
                .map(|(hotkey, binding)| (hotkey.id(), binding.id.clone()))
                .collect();
        }
        let labels = list
            .iter()
            .map(|binding| (binding.id.clone(), binding.trigger.label()))
            .collect();
        let _ = self.events.unbounded_send(Event::Bound(labels));
        Ok(())
    }
}
