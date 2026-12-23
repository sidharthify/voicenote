// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{Column, button, column, progress_bar, row, space, text};
use iced::{Alignment, Element, Length};

use super::{BODY, NAME, SMALL, close, problem, sheet};
use crate::app::{Install, Message};
use crate::tools::install::Feature;
use crate::ui::theme::{self, Fonts, Tone};

// shown the first time voicenote opens, so nobody finds out what a feature
// needs only once they try it.
pub fn setup(installs: &[Install], fonts: Fonts) -> Element<'_, Message> {
    let heading = row![
        text("Two features use programs that don't come with voicenote")
            .size(NAME)
            .font(fonts.medium),
        space().width(Length::Fill),
        button(text("Close").size(BODY).font(fonts.medium))
            .padding([6, 12])
            .style(theme::quiet)
            .on_press(Message::CloseSetup),
    ]
    .align_y(Alignment::Center);
    let note = text("Everything else works without them, and you can also get them later.")
        .size(SMALL)
        .font(fonts.regular)
        .style(theme::text(Tone::Muted));
    let rows = Column::from_iter(installs.iter().map(|install| offer(install, fonts))).spacing(16);
    sheet(column![heading, note, space().height(14), rows].padding([4, 0]))
}

// takes the place of a link or speech sheet until what it needs is there.
pub fn needs(install: &Install, message: Message, fonts: Fonts) -> Element<'_, Message> {
    sheet(
        row![offer(install, fonts), close(message, fonts),]
            .spacing(8)
            .align_y(Alignment::Center),
    )
}

fn offer(install: &Install, fonts: Fonts) -> Element<'_, Message> {
    let (name, purpose) = match install.feature {
        Feature::Links => ("Links", "Adds sounds from YouTube and other sites."),
        Feature::Speech => ("Text to speech", "Says what you type into the mic."),
    };
    let ready = install.missing.is_empty();
    let details = if ready {
        format!("{purpose} Ready to use.")
    } else {
        let downloads: Vec<String> = install
            .missing
            .iter()
            .map(|download| {
                format!(
                    "{} ({} MB from {})",
                    download.name, download.megabytes, download.source
                )
            })
            .collect();
        format!("{purpose} Needs {}.", downloads.join(" and "))
    };
    let label = match install.progress {
        Some(progress) => format!("Downloading {:.0}%", progress * 100.0),
        None => "Download".to_owned(),
    };
    let action = (!ready).then(|| {
        button(text(label).size(BODY).font(fonts.medium))
            .padding([6, 12])
            .style(theme::primary)
            .on_press_maybe(
                install
                    .progress
                    .is_none()
                    .then_some(Message::Install(install.feature)),
            )
            .into()
    });
    let words = column![
        text(name).size(BODY).font(fonts.medium),
        text(details)
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
    ]
    .spacing(2)
    .width(Length::Fill);
    let error = install
        .error
        .as_ref()
        .map(|error| problem(format!("Couldn't download it. {error}"), fonts));
    let progress = install
        .progress
        .map(|progress| progress_bar(0.0..=1.0, progress).girth(4).into());
    column![
        row![words]
            .extend(action)
            .spacing(12)
            .align_y(Alignment::Center)
    ]
    .extend(error)
    .extend(progress)
    .spacing(6)
    .into()
}
