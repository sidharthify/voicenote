// SPDX-License-Identifier: GPL-3.0-or-later

use anyhow::{Result, bail};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use zbus::blocking::{Connection, connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use super::{Answer, Names, Request, Serve, handle};
use crate::APP_ID;

const PATH: &str = "/io/github/sidharthify/voicenote";
const INTERFACE: &str = "io.github.sidharthify.voicenote1";

pub type Server = Connection;

struct Remote {
    requests: UnboundedSender<Request>,
    names: Names,
}

impl Remote {
    fn handle(&self, method: &str, name: String) -> Answer {
        handle(method, name, &self.requests, &self.names)
    }
}

#[zbus::interface(name = "io.github.sidharthify.voicenote1")]
impl Remote {
    fn play(&self, name: String) -> bool {
        matches!(self.handle("Play", name), Answer::Known(true))
    }

    fn stop(&self, name: String) {
        self.handle("Stop", name);
    }

    fn stop_all(&self) {
        self.handle("StopAll", String::new());
    }

    fn save_replay(&self) {
        self.handle("SaveReplay", String::new());
    }

    fn show(&self) {
        self.handle("Show", String::new());
    }

    fn list(&self) -> Vec<String> {
        match self.handle("List", String::new()) {
            Answer::Names(names) => names,
            _ => Vec::new(),
        }
    }
}

// owning the bus name is also how a second launch finds out voicenote is
// already running.
pub fn serve(names: Names) -> Result<Serve> {
    let (requests, receiver) = unbounded();
    let connection = connection::Builder::session()?
        .serve_at(PATH, Remote { requests, names })?
        .build()?;
    match connection.request_name_with_flags(APP_ID, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
            Ok(Serve::Started(connection, receiver))
        }
        Ok(_) | Err(zbus::Error::NameTaken) => Ok(Serve::AlreadyRunning),
        Err(error) => Err(error.into()),
    }
}

pub fn request(method: &str, name: &str) -> Result<Answer> {
    let connection = Connection::session()?;
    let reply = if matches!(method, "Play" | "Stop") {
        connection.call_method(Some(APP_ID), PATH, Some(INTERFACE), method, &(name,))
    } else {
        connection.call_method(Some(APP_ID), PATH, Some(INTERFACE), method, &())
    };
    let reply = match reply {
        Err(zbus::Error::MethodError(error, _, _))
            if error.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
        {
            bail!("voicenote isn't running")
        }
        reply => reply?,
    };
    Ok(match method {
        "List" => Answer::Names(reply.body().deserialize()?),
        "Play" => Answer::Known(reply.body().deserialize()?),
        _ => Answer::Done,
    })
}
