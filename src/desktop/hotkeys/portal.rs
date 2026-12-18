// SPDX-License-Identifier: GPL-3.0-or-later

use anyhow::Result;
use ashpd::desktop::Session;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender};
use iced::futures::{StreamExt, select};

use super::{Binding, Event};
use crate::APP_ID;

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

pub async fn run(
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
