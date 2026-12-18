// SPDX-License-Identifier: GPL-3.0-or-later

use std::io::{self, BufRead, BufReader, Read, Write};
use std::thread::{self, JoinHandle};

use anyhow::{Result, bail};
use futures_channel::mpsc::unbounded;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream};

use super::{Answer, Names, Serve, handle};

// windows has no session bus, so the same requests go over a named pipe. a
// request is the method and the pad name on one line, split by a tab, and
// the answer is whatever lines it needs.
const PIPE: &str = "io.github.sidharthify.voicenote";

pub type Server = JoinHandle<()>;

// the pipe can only have one listener, so failing to make it is how a
// second launch finds out voicenote is already running.
pub fn serve(names: Names) -> Result<Serve> {
    let name = PIPE.to_ns_name::<GenericNamespaced>()?;
    let listener = match ListenerOptions::new().name(name).create_sync() {
        Ok(listener) => listener,
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => return Ok(Serve::AlreadyRunning),
        Err(error) => return Err(error.into()),
    };
    let (requests, receiver) = unbounded();
    let server = thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            let mut connection = BufReader::new(connection);
            let mut line = String::new();
            if connection.read_line(&mut line).is_err() {
                continue;
            }
            let (method, name) = line
                .trim_end()
                .split_once('\t')
                .unwrap_or((line.trim_end(), ""));
            let reply = match handle(method, name.to_owned(), &requests, &names) {
                Answer::Done => String::new(),
                Answer::Known(known) => if known { "yes" } else { "no" }.to_owned(),
                Answer::Names(names) => names.join("\n"),
            };
            let _ = connection.get_mut().write_all(reply.as_bytes());
        }
    });
    Ok(Serve::Started(server, receiver))
}

pub fn request(method: &str, name: &str) -> Result<Answer> {
    let pipe = PIPE.to_ns_name::<GenericNamespaced>()?;
    let mut stream = match Stream::connect(pipe) {
        Ok(stream) => stream,
        Err(error) if error.kind() == io::ErrorKind::NotFound => bail!("voicenote isn't running"),
        Err(error) => return Err(error.into()),
    };
    stream.write_all(format!("{method}\t{name}\n").as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(match method {
        "List" => Answer::Names(reply.lines().map(str::to_owned).collect()),
        "Play" => Answer::Known(reply == "yes"),
        _ => Answer::Done,
    })
}
