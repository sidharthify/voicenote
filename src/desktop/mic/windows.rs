// SPDX-License-Identifier: GPL-3.0-or-later

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{self, ExitCode};
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_NOT_FOUND, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows_sys::core::w;
use winreg::enums::{KEY_READ, KEY_SET_VALUE};
use winreg::{HKLM, RegKey};

use super::{Change, State};
use crate::engine::Mics;
use crate::engine::shared::{CLSID, VERSION};
use crate::tools;

static PLUGIN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/voicenote_mic.dll"));
const FILE: &str = "voicenote_mic.dll";

const OURS: &str = r"SOFTWARE\voicenote";
const CLASSES: &str = r"SOFTWARE\Classes\CLSID";
const OBJECTS: &str = r"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects";
const AUDIO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Audio";
const CAPTURE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture";
const OBJECT_INTERFACE: &str = "{FD7F2B29-24D0-4B5C-B177-592C39F9CA10}";

// what a mic's effect settings call the effects on the whole mic. the list came
// later and wins over the single one, so a driver's own effect can stay.
const EFFECTS: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},15";
const EFFECT: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7";
const MODES: &str = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},7";
const DISABLED: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";
const DEFAULT_MODE: &str = "{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}";
const NO_EFFECT: &str = "{00000000-0000-0000-0000-000000000000}";

// windows refuses plugins that microsoft hasn't signed unless this is on.
const ALLOW_UNSIGNED: &str = "DisableProtectedAudioDG";
const ALLOWED_BY_US: &str = "AllowedUnsigned";
const ENABLED_BY_US: &str = "EnabledEffects";

const ACTIVE: u32 = 1;

pub fn state(mics: &Mics) -> State {
    let current = HKLM
        .open_subkey(OURS)
        .and_then(|ours| ours.get_value::<u32, _>("Version"))
        .is_ok_and(|version| version == VERSION);
    // cpal names a mic by its full id, which ends in the name of its key.
    let ready = current
        && mics
            .default
            .as_deref()
            .and_then(|id| id.rsplit("}.").next())
            .and_then(|key| effect_settings(key, KEY_READ).ok())
            .is_some_and(|settings| has(&effects(&settings), CLSID));
    if ready { State::Ready } else { State::Missing }
}

// changes need admin rights, so without them voicenote asks for them by running
// itself again.
pub fn change(change: Change) -> Result<()> {
    if change == Change::Remove && HKLM.open_subkey(OURS).is_err() {
        return Ok(());
    }
    if HKLM
        .open_subkey_with_flags("SOFTWARE", KEY_READ | KEY_SET_VALUE)
        .is_err()
    {
        return ask_for_admin(change);
    }
    let system: String = HKLM
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")?
        .get_value("SystemRoot")?;
    // the audio service has the old plugin open, so it's stopped for the swap
    // and started again whatever happens.
    let service = |action: &str| {
        tools::command(format!(r"{system}\System32\net.exe"))
            .args([action, "Audiosrv", "/y"])
            .output()
    };
    service("stop")?;
    let changed = match change {
        Change::Add => add(),
        Change::Remove => remove(),
    };
    service("start")?;
    Ok(changed?)
}

fn command(change: Change) -> &'static str {
    match change {
        Change::Add => "mic-setup",
        Change::Remove => "mic-remove",
    }
}

// runs a change asked for on the command line, which is also how the copy with
// admin rights gets told what to do. it answers with a windows error code.
pub fn cli(args: &[String]) -> Option<ExitCode> {
    let wanted = [Change::Add, Change::Remove]
        .into_iter()
        .find(|&change| args == [command(change)])?;
    let Err(error) = change(wanted) else {
        return Some(ExitCode::SUCCESS);
    };
    eprintln!("{error:#}");
    let code = error
        .downcast_ref::<io::Error>()
        .and_then(io::Error::raw_os_error);
    process::exit(code.unwrap_or(1));
}

fn ask_for_admin(change: Change) -> Result<()> {
    let wide = |text: &OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
    let program = wide(std::env::current_exe()?.as_os_str());
    let argument = wide(OsStr::new(command(change)));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: program.as_ptr(),
        lpParameters: argument.as_ptr(),
        nShow: SW_HIDE,
        ..unsafe { std::mem::zeroed() }
    };
    let mut code = 0;
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                bail!("Windows didn't get permission.");
            }
            return Err(error.into());
        }
        let finished = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        if !finished {
            return Err(io::Error::last_os_error().into());
        }
    }
    match code {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32).into()),
    }
}

fn folder() -> io::Result<PathBuf> {
    let programs: String = HKLM
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion")?
        .get_value("ProgramFilesDir")?;
    Ok(PathBuf::from(programs).join("voicenote"))
}

fn add() -> io::Result<()> {
    let folder = folder()?;
    fs::create_dir_all(&folder)?;
    let file = folder.join(FILE);
    once_let_go(|| fs::write(&file, PLUGIN))?;

    let (class, _) = HKLM.create_subkey(format!(r"{CLASSES}\{CLSID}\InprocServer32"))?;
    class.set_value("", &file.as_os_str())?;
    class.set_value("ThreadingModel", &"Both")?;
    let (object, _) = HKLM.create_subkey(format!(r"{OBJECTS}\{CLSID}"))?;
    for (name, value) in [
        ("FriendlyName", "voicenote"),
        ("Copyright", "voicenote"),
        ("APOInterface0", OBJECT_INTERFACE),
    ] {
        object.set_value(name, &value)?;
    }
    for (name, value) in [
        ("MajorVersion", 1_u32),
        ("MinorVersion", 0),
        ("Flags", 15),
        ("MinInputConnections", 1),
        ("MaxInputConnections", 1),
        ("MinOutputConnections", 1),
        ("MaxOutputConnections", 1),
        ("MaxInstances", u32::MAX),
        ("NumAPOInterfaces", 1),
    ] {
        object.set_value(name, &value)?;
    }

    let (ours, _) = HKLM.create_subkey(OURS)?;
    let audio = HKLM.open_subkey_with_flags(AUDIO, KEY_READ | KEY_SET_VALUE)?;
    if audio.get_value::<u32, _>(ALLOW_UNSIGNED).unwrap_or(0) == 0 {
        ours.set_value(ALLOWED_BY_US, &1_u32)?;
        audio.set_value(ALLOW_UNSIGNED, &1_u32)?;
    }

    let mics = HKLM.open_subkey(CAPTURE)?;
    let mut enabled: Vec<String> = ours.get_value(ENABLED_BY_US).unwrap_or_default();
    let mut added = 0;
    for mic in mics.enum_keys().flatten() {
        let active = mics
            .open_subkey(&mic)?
            .get_value::<u32, _>("DeviceState")
            .is_ok_and(|state| state == ACTIVE);
        // a mic without effect settings can't have any plugin.
        let Ok(settings) = effect_settings(&mic, KEY_READ | KEY_SET_VALUE) else {
            continue;
        };
        if !active {
            continue;
        }
        attach(&settings)?;
        if settings.get_value::<u32, _>(DISABLED).unwrap_or(0) != 0 {
            settings.set_value(DISABLED, &0_u32)?;
            enabled.push(mic);
        }
        added += 1;
    }
    ours.set_value(ENABLED_BY_US, &enabled)?;
    ours.set_value("Version", &VERSION)?;
    if added == 0 {
        return Err(io::Error::from_raw_os_error(ERROR_NOT_FOUND as i32));
    }
    Ok(())
}

fn remove() -> io::Result<()> {
    let ours = HKLM.open_subkey(OURS)?;
    let mics = HKLM.open_subkey(CAPTURE)?;
    let enabled: Vec<String> = ours.get_value(ENABLED_BY_US).unwrap_or_default();
    for mic in mics.enum_keys().flatten() {
        let Ok(settings) = effect_settings(&mic, KEY_READ | KEY_SET_VALUE) else {
            continue;
        };
        detach(&settings)?;
        if enabled.contains(&mic) {
            settings.set_value(DISABLED, &1_u32)?;
        }
    }
    if ours.get_value::<u32, _>(ALLOWED_BY_US).is_ok() {
        HKLM.open_subkey_with_flags(AUDIO, KEY_SET_VALUE)?
            .delete_value(ALLOW_UNSIGNED)?;
    }
    HKLM.delete_subkey_all(format!(r"{CLASSES}\{CLSID}"))?;
    HKLM.delete_subkey_all(format!(r"{OBJECTS}\{CLSID}"))?;
    HKLM.delete_subkey_all(OURS)?;
    let folder = folder()?;
    once_let_go(|| fs::remove_file(folder.join(FILE)))?;
    fs::remove_dir(folder)
}

// the audio process can take a moment to close the plugin after its service has
// stopped.
fn once_let_go(change: impl Fn() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..20 {
        if change().is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    change()
}

fn effect_settings(mic: &str, access: u32) -> io::Result<RegKey> {
    HKLM.open_subkey_with_flags(format!(r"{CAPTURE}\{mic}\FxProperties"), access)
}

fn has(effects: &[String], effect: &str) -> bool {
    effects.iter().any(|each| each.eq_ignore_ascii_case(effect))
}

fn single(settings: &RegKey) -> Vec<String> {
    settings
        .get_value(EFFECT)
        .into_iter()
        .filter(|effect| effect != NO_EFFECT)
        .collect()
}

fn effects(settings: &RegKey) -> Vec<String> {
    settings
        .get_value(EFFECTS)
        .unwrap_or_else(|_| single(settings))
}

fn attach(settings: &RegKey) -> io::Result<()> {
    let mut effects = effects(settings);
    if !has(&effects, CLSID) {
        effects.push(CLSID.to_owned());
    }
    settings.set_value(EFFECTS, &effects)?;
    if settings.get_raw_value(MODES).is_err() {
        settings.set_value(MODES, &vec![DEFAULT_MODE])?;
    }
    Ok(())
}

// puts the settings back to what the driver had. a list that only repeats the
// single effect is one voicenote made.
fn detach(settings: &RegKey) -> io::Result<()> {
    let mut effects = effects(settings);
    if !has(&effects, CLSID) {
        return Ok(());
    }
    effects.retain(|effect| !effect.eq_ignore_ascii_case(CLSID));
    if effects.is_empty() {
        settings.delete_value(MODES)?;
    }
    if effects == single(settings) {
        settings.delete_value(EFFECTS)
    } else {
        settings.set_value(EFFECTS, &effects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::HKCU;

    const VENDOR: &str = "{11111111-2222-3333-4444-555555555555}";

    fn settings(name: &str) -> RegKey {
        let path = format!(r"SOFTWARE\voicenote-test\{name}");
        let _ = HKCU.delete_subkey_all(&path);
        HKCU.create_subkey(path).unwrap().0
    }

    fn values(settings: &RegKey) -> Vec<String> {
        let mut values: Vec<String> = settings
            .enum_values()
            .flatten()
            .map(|(name, value)| format!("{name} {value:?}"))
            .collect();
        values.sort_unstable();
        values
    }

    // each case is a mic as some driver leaves it.
    #[test]
    fn removing_puts_everything_back() {
        for (name, single, list) in [
            ("plain", None, None),
            ("single", Some(VENDOR), None),
            ("list", Some(NO_EFFECT), Some(VENDOR)),
        ] {
            let settings = settings(name);
            if let Some(effect) = single {
                settings.set_value(EFFECT, &effect).unwrap();
                settings.set_value(MODES, &vec![DEFAULT_MODE]).unwrap();
            }
            if let Some(effect) = list {
                settings.set_value(EFFECTS, &vec![effect]).unwrap();
            }
            let before = values(&settings);
            attach(&settings).unwrap();
            attach(&settings).unwrap();
            let mut expected: Vec<&str> = single.into_iter().chain(list).collect();
            expected.retain(|effect| *effect != NO_EFFECT);
            expected.push(CLSID);
            assert_eq!(effects(&settings), expected, "{name}");
            detach(&settings).unwrap();
            assert_eq!(values(&settings), before, "{name}");
        }
        HKCU.delete_subkey_all(r"SOFTWARE\voicenote-test").unwrap();
    }
}
