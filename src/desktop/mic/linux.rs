// SPDX-License-Identifier: GPL-3.0-or-later

use anyhow::Result;

use super::{Change, State};
use crate::engine::Mics;

pub fn state(_mics: &Mics) -> State {
    State::BuiltIn
}

pub fn change(_change: Change) -> Result<()> {
    Ok(())
}
