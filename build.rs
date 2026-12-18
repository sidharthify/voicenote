// SPDX-License-Identifier: GPL-3.0-or-later

// windows takes an executable's icon from a resource inside it, which the
// tray reads too.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/windows/voicenote.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("couldn't embed the windows icon");
    }
}
