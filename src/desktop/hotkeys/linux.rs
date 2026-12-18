// SPDX-License-Identifier: GPL-3.0-or-later

use std::env;
use std::thread;

use anyhow::Result;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use iced::futures::StreamExt;
use iced::futures::executor::block_on;

use super::{Binding, Event, Grabs, portal};

pub struct Hotkeys(UnboundedSender<Vec<Binding>>);

impl Hotkeys {
    pub fn bind(&mut self, bindings: Vec<Binding>) {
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
            block_on(portal::run(bindings_rx, events.clone()))
        } else {
            grab(bindings_rx, events.clone())
        };
        if let Err(error) = result {
            let _ = events.unbounded_send(Event::Failed(format!("{error:#}")));
        }
    });
    (Hotkeys(bindings), events_rx)
}

fn grab(
    mut bindings: UnboundedReceiver<Vec<Binding>>,
    events: UnboundedSender<Event>,
) -> Result<()> {
    let mut grabs = Grabs::new(events)?;
    while let Some(list) = block_on(bindings.next()) {
        grabs.bind(&list)?;
    }
    Ok(())
}
