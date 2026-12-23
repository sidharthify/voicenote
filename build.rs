// SPDX-License-Identifier: GPL-3.0-or-later

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

// windows takes an executable's icon from a resource inside it, which the
// tray reads too.
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/windows/voicenote.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("couldn't embed the windows icon");
        build_mic_plugin();
    }
}

// the mic plugin is a dll that goes inside the executable. it gets a target
// folder of its own since cargo holds the lock on the usual one right now, and
// it can't rely on a c runtime being installed, because windows' audio process
// is what loads it.
fn build_mic_plugin() {
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let target = env::var("TARGET").expect("cargo sets TARGET");
    let built = Path::new(&out).join("mic");
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let flags: Vec<&str> = flags
        .split('\x1f')
        .filter(|flag| !flag.is_empty())
        .chain(["-Ctarget-feature=+crt-static"])
        .collect();
    let status = Command::new(env::var("CARGO").expect("cargo sets CARGO"))
        .args([
            "build",
            "--release",
            "--locked",
            "--package",
            "voicenote-mic",
        ])
        .args(["--target", &target, "--target-dir"])
        .arg(&built)
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .status()
        .expect("couldn't run cargo for the mic plugin");
    assert!(status.success(), "the mic plugin didn't build");
    fs::copy(
        built.join(target).join("release/voicenote_mic.dll"),
        Path::new(&out).join("voicenote_mic.dll"),
    )
    .expect("couldn't copy the mic plugin");
    for path in [
        "mic",
        "src/engine/effects.rs",
        "src/engine/shared.rs",
        "assets/windows",
        "build.rs",
        "Cargo.lock",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
}
