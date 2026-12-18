// SPDX-License-Identifier: GPL-3.0-or-later

use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;

pub const REPO: &str = "https://github.com/sidharthify/voicenote";
pub const AUTHOR: &str = "sidharthify";
const SITE: &str = "https://sidharthify.tech";
const CONTRIBUTORS: &str = "https://api.github.com/repos/sidharthify/voicenote/contributors";

#[derive(Deserialize)]
struct Contributor {
    login: String,
}

pub fn profile(login: &str) -> String {
    format!("https://github.com/{login}")
}

// everyone github lists for the repo except the author, who gets their own
// badge. a repo github doesn't know yet simply has no contributors.
pub fn contributors() -> Result<Vec<String>> {
    let list: Vec<Contributor> = match agent()
        .get(CONTRIBUTORS)
        .header("User-Agent", "voicenote")
        .call()
    {
        Ok(mut response) => response.body_mut().read_json()?,
        Err(ureq::Error::StatusCode(404)) => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    Ok(list
        .into_iter()
        .map(|contributor| contributor.login)
        .filter(|login| login != AUTHOR)
        .collect())
}

// the author badge opens the personal site, or the github profile when the
// site doesn't answer.
pub fn author_link() -> String {
    match agent().head(SITE).call() {
        Ok(_) => SITE.to_owned(),
        Err(_) => profile(AUTHOR),
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into()
}
