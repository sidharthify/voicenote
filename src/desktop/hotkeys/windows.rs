// SPDX-License-Identifier: GPL-3.0-or-later

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::{Binding, Event, Grabs};

pub struct Hotkeys {
    grabs: Option<Grabs>,
    events: UnboundedSender<Event>,
}

impl Hotkeys {
    pub fn bind(&mut self, bindings: Vec<Binding>) {
        let Some(grabs) = &mut self.grabs else {
            return;
        };
        if let Err(error) = grabs.bind(&bindings) {
            let _ = self
                .events
                .unbounded_send(Event::Failed(format!("{error:#}")));
        }
    }
}

// windows delivers hotkeys to the thread that registered them, so this runs
// where the app boots, on the thread with the window's message loop.
pub fn start() -> (Hotkeys, UnboundedReceiver<Event>) {
    let (events, receiver) = unbounded();
    let grabs = Grabs::new(events.clone())
        .map_err(|error| {
            let _ = events.unbounded_send(Event::Failed(format!("{error:#}")));
        })
        .ok();
    (Hotkeys { grabs, events }, receiver)
}
