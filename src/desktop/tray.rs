// SPDX-License-Identifier: GPL-3.0-or-later

use std::env;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use ksni::{Category, MenuItem};

use crate::APP_ID;

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Show,
    StopAll,
    Quit,
}

const ITEMS: [(&str, Action); 3] = [
    ("Show voicenote", Action::Show),
    ("Stop all", Action::StopAll),
    ("Quit", Action::Quit),
];

struct Tray {
    actions: UnboundedSender<Action>,
    icons: String,
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        APP_ID.to_owned()
    }

    fn title(&self) -> String {
        "voicenote".to_owned()
    }

    fn icon_name(&self) -> String {
        APP_ID.to_owned()
    }

    fn icon_theme_path(&self) -> String {
        self.icons.clone()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.actions.unbounded_send(Action::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        ITEMS
            .map(|(label, action)| {
                StandardItem {
                    label: label.to_owned(),
                    activate: Box::new(move |tray: &mut Self| {
                        let _ = tray.actions.unbounded_send(action);
                    }),
                    ..StandardItem::default()
                }
                .into()
            })
            .into()
    }
}

// the icon is looked up by name, which works once voicenote is installed.
// pointing the tray at the share dir next to the binary covers a nix result
// or any other install that isn't on the icon theme path yet.
fn icons() -> String {
    env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("share/icons")))
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub struct Running(Handle<Tray>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.shutdown().wait();
    }
}

// fails when the desktop has no tray host, so the caller can fall back to
// quitting on close instead of leaving an invisible app running.
pub fn start() -> Result<(Running, UnboundedReceiver<Action>), ksni::Error> {
    let (actions, receiver) = unbounded();
    let handle = Tray {
        actions,
        icons: icons(),
    }
    .spawn()?;
    Ok((Running(handle), receiver))
}
