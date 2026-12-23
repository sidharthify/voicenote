// SPDX-License-Identifier: GPL-3.0-or-later

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender};

#[cfg(target_os = "linux")]
mod dbus;
#[cfg(windows)]
mod pipe;

#[cfg(target_os = "linux")]
use dbus as transport;
#[cfg(windows)]
use pipe as transport;

pub use transport::{Server, serve};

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

pub enum Serve {
    Started(Server, UnboundedReceiver<Request>),
    AlreadyRunning,
}

pub enum Answer {
    Done,
    Known(bool),
    Names(Vec<String>),
}

// what the running app does for each method, whichever way the request
// arrived.
fn handle(
    method: &str,
    name: String,
    requests: &UnboundedSender<Request>,
    names: &Names,
) -> Answer {
    let request = match method {
        "List" => {
            let names = names.lock().map(|names| names.clone()).unwrap_or_default();
            return Answer::Names(names);
        }
        "Play" => {
            let known = names
                .lock()
                .is_ok_and(|names| names.iter().any(|pad| pad.eq_ignore_ascii_case(&name)));
            let _ = requests.unbounded_send(Request::Play(name));
            return Answer::Known(known);
        }
        "Stop" => Request::Stop(name),
        "StopAll" => Request::StopAll,
        "SaveReplay" => Request::SaveReplay,
        "Show" => Request::Show,
        _ => return Answer::Done,
    };
    let _ = requests.unbounded_send(request);
    Answer::Done
}

const COMMANDS: [(&str, &str, &str); 6] = [
    ("play", "Play", "play the pad with this name"),
    ("stop", "Stop", "stop the pad with this name"),
    ("stop-all", "StopAll", "stop every sound"),
    ("replay", "SaveReplay", "save the last 40 seconds as a pad"),
    ("show", "Show", "open the window"),
    ("list", "List", "print the pad names"),
];

pub fn show() -> Result<()> {
    transport::request("Show", "")?;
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
    if matches!(*method, "Play" | "Stop") && name.is_empty() {
        bail!("{command} needs a pad name");
    }
    match transport::request(method, &name)? {
        Answer::Names(names) => {
            for name in names {
                println!("{name}");
            }
        }
        Answer::Known(false) => bail!("there's no pad called {name}"),
        Answer::Known(true) | Answer::Done => {}
    }
    Ok(())
}

pub fn cli(args: &[String]) -> ExitCode {
    #[cfg(windows)]
    if let Some(code) = crate::desktop::mic::cli(args) {
        return code;
    }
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
