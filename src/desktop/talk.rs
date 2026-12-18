// SPDX-License-Identifier: GPL-3.0-or-later

use std::thread;

use anyhow::Result;
use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions};
use ashpd::desktop::{PersistMode, Session};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use iced::futures::StreamExt;
use iced::futures::executor::block_on;

use crate::APP_ID;
use crate::board::{Input, TalkKey};

#[derive(Clone, Debug)]
pub enum Event {
    // the portal hands this out once it's allowed, so the next start skips
    // the dialog.
    Allowed(Option<String>),
    Failed(String),
}

pub struct Talk(UnboundedSender<bool>);

impl Talk {
    pub fn hold(&self, down: bool) {
        let _ = self.0.unbounded_send(down);
    }
}

// presses the voice app's push-to-talk key through the RemoteDesktop portal,
// which is the one way a wayland app may send input to others.
pub fn start(key: TalkKey, token: Option<String>) -> (Talk, UnboundedReceiver<Event>) {
    let (holds, holds_rx) = unbounded();
    let (events, events_rx) = unbounded();
    thread::spawn(move || {
        if let Err(error) = block_on(run(key, token, holds_rx, events.clone())) {
            let _ = events.unbounded_send(Event::Failed(format!("{error:#}")));
        }
    });
    (Talk(holds), events_rx)
}

async fn run(
    key: TalkKey,
    token: Option<String>,
    mut holds: UnboundedReceiver<bool>,
    events: UnboundedSender<Event>,
) -> Result<()> {
    let connection = ashpd::zbus::Connection::session().await?;
    let _ = ashpd::register_host_app_with_connection(connection.clone(), APP_ID.parse()?).await;
    let portal = RemoteDesktop::with_connection(connection).await?;
    let session = portal.create_session(Default::default()).await?;
    let devices = SelectDevicesOptions::default()
        .set_devices(DeviceType::KEYBOARD | DeviceType::POINTER)
        .set_persist_mode(PersistMode::ExplicitlyRevoked)
        .set_restore_token(token.as_deref());
    portal.select_devices(&session, devices).await?.response()?;
    let started = portal
        .start(&session, None, Default::default())
        .await?
        .response()?;
    let _ = events.unbounded_send(Event::Allowed(started.restore_token().map(str::to_owned)));

    // holds that piled up while the dialog was open only matter for where
    // they ended up, so just the last one is replayed.
    let mut latest = false;
    while let Ok(down) = holds.try_recv() {
        latest = down;
    }
    if latest {
        press(&portal, &session, &key, true).await?;
    }
    while let Some(down) = holds.next().await {
        press(&portal, &session, &key, down).await?;
    }
    let _ = session.close().await;
    Ok(())
}

async fn press(
    portal: &RemoteDesktop,
    session: &Session<RemoteDesktop>,
    key: &TalkKey,
    down: bool,
) -> Result<()> {
    let state = if down {
        KeyState::Pressed
    } else {
        KeyState::Released
    };
    match key.input() {
        Input::Key(code) => {
            portal
                .notify_keyboard_keycode(session, code, state, Default::default())
                .await?
        }
        Input::Button(code) => {
            portal
                .notify_pointer_button(session, code, state, Default::default())
                .await?
        }
    }
    Ok(())
}
