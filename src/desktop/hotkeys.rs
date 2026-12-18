// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::env;
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use ashpd::desktop::Session;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use iced::futures::executor::block_on;
use iced::futures::{StreamExt, select};

use crate::APP_ID;
use crate::board::Trigger;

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

pub struct Hotkeys(UnboundedSender<Vec<Binding>>);

impl Hotkeys {
    pub fn bind(&self, bindings: Vec<Binding>) {
        let _ = self.0.unbounded_send(bindings);
    }
}

// wayland only allows global shortcuts through the portal. a plain x11
// session grabs the keys itself.
pub fn start() -> (Hotkeys, UnboundedReceiver<Event>) {
    let (bindings, bindings_rx) = unbounded();
    let (events, events_rx) = unbounded();
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some();
    thread::spawn(move || {
        let result = if wayland {
            block_on(portal(bindings_rx, events.clone()))
        } else {
            x11(bindings_rx, events.clone())
        };
        if let Err(error) = result {
            let _ = events.unbounded_send(Event::Failed(format!("{error:#}")));
        }
    });
    (Hotkeys(bindings), events_rx)
}

fn bound(shortcuts: &[Shortcut]) -> Event {
    Event::Bound(
        shortcuts
            .iter()
            .map(|shortcut| {
                (
                    shortcut.id().to_owned(),
                    shortcut.trigger_description().to_owned(),
                )
            })
            .collect(),
    )
}

async fn portal(
    mut bindings: UnboundedReceiver<Vec<Binding>>,
    events: UnboundedSender<Event>,
) -> Result<()> {
    let connection = ashpd::zbus::Connection::session().await?;
    let _ = ashpd::register_host_app_with_connection(connection.clone(), APP_ID.parse()?).await;
    let portal = GlobalShortcuts::with_connection(connection).await?;
    let mut activated = portal.receive_activated().await?.fuse();
    let mut deactivated = portal.receive_deactivated().await?.fuse();
    let mut changed = portal.receive_shortcuts_changed().await?.fuse();
    let mut session: Option<Session<GlobalShortcuts>> = None;
    loop {
        select! {
            list = bindings.next() => {
                let Some(mut list) = list else {
                    return Ok(());
                };
                while let Ok(newer) = bindings.try_recv() {
                    list = newer;
                }
                // a session can only bind once, so every change starts a new one.
                if let Some(old) = session.take() {
                    let _ = old.close().await;
                }
                let new = portal.create_session(Default::default()).await?;
                let shortcuts: Vec<NewShortcut> = list
                    .iter()
                    .map(|binding| {
                        NewShortcut::new(&binding.id, &binding.description)
                            .preferred_trigger(binding.trigger.xdg().as_str())
                    })
                    .collect();
                let request = portal
                    .bind_shortcuts(&new, &shortcuts, None, Default::default())
                    .await?;
                let _ = events.unbounded_send(bound(request.response()?.shortcuts()));
                session = Some(new);
            }
            event = activated.next() => {
                if let Some(event) = event {
                    let _ = events.unbounded_send(Event::Pressed(event.shortcut_id().to_owned()));
                }
            }
            event = deactivated.next() => {
                if let Some(event) = event {
                    let _ = events.unbounded_send(Event::Released(event.shortcut_id().to_owned()));
                }
            }
            event = changed.next() => {
                if let Some(event) = event {
                    let _ = events.unbounded_send(bound(event.shortcuts()));
                }
            }
        }
    }
}

fn x11(
    mut bindings: UnboundedReceiver<Vec<Binding>>,
    events: UnboundedSender<Event>,
) -> Result<()> {
    let manager = GlobalHotKeyManager::new()?;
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
    let mut registered: Vec<HotKey> = Vec::new();
    while let Some(list) = block_on(bindings.next()) {
        manager.unregister_all(&registered)?;
        let hotkeys: Vec<(HotKey, &Binding)> = list
            .iter()
            .filter_map(|binding| Some((binding.trigger.to_string().parse().ok()?, binding)))
            .collect();
        registered = hotkeys.iter().map(|(hotkey, _)| *hotkey).collect();
        manager.register_all(&registered)?;
        if let Ok(mut ids) = ids.lock() {
            *ids = hotkeys
                .iter()
                .map(|(hotkey, binding)| (hotkey.id(), binding.id.clone()))
                .collect();
        }
        let labels = list
            .iter()
            .map(|binding| (binding.id.clone(), binding.trigger.label()))
            .collect();
        let _ = events.unbounded_send(Event::Bound(labels));
    }
    Ok(())
}
