// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::Arc;

use anyhow::Result;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Action, ITEMS};

// the icon is the one embedded in the executable by the build script.
const ICON: u16 = 1;

pub struct Running {
    _tray: TrayIcon,
}

// has to run on the thread with the window's message loop, which is where
// the app boots.
pub fn start() -> Result<(Running, UnboundedReceiver<Action>)> {
    let (actions, receiver) = unbounded();
    let items: Vec<MenuItem> = ITEMS
        .iter()
        .enumerate()
        .map(|(index, (label, _))| MenuItem::with_id(index.to_string(), *label, true, None))
        .collect();
    let menu = Menu::new();
    for item in &items {
        menu.append(item)?;
    }

    let clicks = actions.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = clicks.unbounded_send(Action::Show);
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let picked = event
            .id
            .0
            .parse::<usize>()
            .ok()
            .and_then(|index| ITEMS.get(index));
        if let Some((_, action)) = picked {
            let _ = actions.unbounded_send(*action);
        }
    })));

    let tray = TrayIconBuilder::new()
        .with_tooltip("voicenote")
        .with_icon(Icon::from_resource(ICON, None)?)
        .with_menu(Box::new(menu))
        .build()?;
    Ok((Running { _tray: tray }, receiver))
}
