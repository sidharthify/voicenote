// SPDX-License-Identifier: GPL-3.0-or-later

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use zbus::blocking::{Connection, connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use crate::APP_ID;

const PATH: &str = "/io/github/sidharthify/voicenote";
const INTERFACE: &str = "io.github.sidharthify.voicenote1";

#[derive(Clone, Debug)]
pub enum Request {
    Play(String),
    Stop(String),
    StopAll,
    SaveReplay,
    Show,
}

// pad names the running app keeps up to date, so listing them and checking a
// name doesn't need a round trip through the ui.
pub type Names = Arc<Mutex<Vec<String>>>;

struct Remote {
    requests: UnboundedSender<Request>,
    names: Names,
}

impl Remote {
    fn send(&self, request: Request) {
        let _ = self.requests.unbounded_send(request);
    }

    fn known(&self, name: &str) -> bool {
        self.names
            .lock()
            .is_ok_and(|names| names.iter().any(|pad| pad.eq_ignore_ascii_case(name)))
    }
}

#[zbus::interface(name = "io.github.sidharthify.voicenote1")]
impl Remote {
    fn play(&self, name: String) -> bool {
        let known = self.known(&name);
        self.send(Request::Play(name));
        known
    }

    fn stop(&self, name: String) {
        self.send(Request::Stop(name));
    }

    fn stop_all(&self) {
        self.send(Request::StopAll);
    }

    fn save_replay(&self) {
        self.send(Request::SaveReplay);
    }

    fn show(&self) {
        self.send(Request::Show);
    }

    fn list(&self) -> Vec<String> {
        self.names
            .lock()
            .map(|names| names.clone())
            .unwrap_or_default()
    }
}

pub enum Serve {
    Started(Connection, UnboundedReceiver<Request>),
    AlreadyRunning,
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

const COMMANDS: [(&str, &str, &str); 6] = [
    ("play", "Play", "play the pad with this name"),
    ("stop", "Stop", "stop the pad with this name"),
    ("stop-all", "StopAll", "stop every sound"),
    ("replay", "SaveReplay", "save the last 40 seconds as a pad"),
    ("show", "Show", "open the window"),
    ("list", "List", "print the pad names"),
];

fn call<B>(method: &str, body: &B) -> Result<zbus::message::Message>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let connection = Connection::session()?;
    match connection.call_method(Some(APP_ID), PATH, Some(INTERFACE), method, body) {
        Ok(reply) => Ok(reply),
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
        {
            bail!("voicenote isn't running")
        }
        Err(error) => Err(error.into()),
    }
}

pub fn show() -> Result<()> {
    call("Show", &())?;
    Ok(())
}

fn usage() -> String {
    let lines: Vec<String> = COMMANDS
        .iter()
        .map(|(command, _, help)| format!("  {command:<10} {help}"))
        .collect();
    format!(
        "usage: voicenote [command] [pad name]\n\nwith no command it opens the app.\n\n{}",
        lines.join("\n")
    )
}

fn run(args: &[String]) -> Result<()> {
    let Some((command, rest)) = args.split_first() else {
        bail!(usage());
    };
    let Some((_, method, _)) = COMMANDS.iter().find(|(name, _, _)| name == command) else {
        bail!(usage());
    };
    let name = rest.join(" ");
    match *method {
        "List" => {
            let names: Vec<String> = call(method, &())?.body().deserialize()?;
            for name in names {
                println!("{name}");
            }
        }
        "Play" | "Stop" if name.is_empty() => bail!("{command} needs a pad name"),
        "Play" => {
            let known: bool = call(method, &(name.as_str(),))?.body().deserialize()?;
            if !known {
                bail!("there's no pad called {name}");
            }
        }
        "Stop" => {
            call(method, &(name.as_str(),))?;
        }
        _ => {
            call(method, &())?;
        }
    }
    Ok(())
}

pub fn cli(args: &[String]) -> ExitCode {
    if matches!(args, [help] if help == "help" || help == "--help" || help == "-h") {
        println!("{}", usage());
        return ExitCode::SUCCESS;
    }
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
