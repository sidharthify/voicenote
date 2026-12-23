// SPDX-License-Identifier: GPL-3.0-or-later

use iced::Task;
use iced::widget::operation;

use super::{App, Message};
use crate::tools::install::{self, Download, Event, Feature};
use crate::ui;

// what a feature still needs downloaded, and how that's going.
pub struct Install {
    pub feature: Feature,
    pub missing: Vec<Download>,
    pub progress: Option<f32>,
    pub error: Option<String>,
}

impl Install {
    pub fn new(feature: Feature) -> Self {
        Self {
            feature,
            missing: feature.missing(),
            progress: None,
            error: None,
        }
    }
}

impl App {
    pub(super) fn install(&self, feature: Feature) -> &Install {
        &self.installs[feature as usize]
    }

    // the user can install or remove these behind voicenote's back, so it looks
    // again every time a sheet opens.
    pub(super) fn check(&mut self, feature: Feature) {
        let install = &mut self.installs[feature as usize];
        if install.progress.is_none() {
            install.missing = feature.missing();
        }
    }

    // what enter downloads, which is whatever the open sheet is waiting for.
    pub(super) fn wanted(&self) -> Option<Feature> {
        let open = [
            (Feature::Links, self.link.is_some()),
            (Feature::Speech, self.speech.is_some()),
        ];
        open.into_iter()
            .find(|&(feature, open)| open && !self.install(feature).missing.is_empty())
            .map(|(feature, _)| feature)
    }

    pub(super) fn start_install(&mut self, feature: Feature) -> Task<Message> {
        let install = &mut self.installs[feature as usize];
        if install.progress.is_some() {
            return Task::none();
        }
        install.progress = Some(0.0);
        install.error = None;
        Task::run(install::start(install.missing.clone()), move |event| {
            Message::Installing(feature, event)
        })
    }

    pub(super) fn install_event(&mut self, feature: Feature, event: Event) -> Task<Message> {
        let install = &mut self.installs[feature as usize];
        match event {
            Event::Progress(progress) => {
                install.progress = Some(progress);
                return Task::none();
            }
            Event::Done => install.progress = None,
            Event::Failed(error) => {
                install.progress = None;
                install.error = Some(error);
            }
        }
        self.check(feature);
        match feature {
            Feature::Links if self.link.is_some() => operation::focus(ui::LINK_FIELD),
            Feature::Speech if self.speech.is_some() => operation::focus(ui::SPEECH_FIELD),
            _ => Task::none(),
        }
    }

    pub(super) fn close_setup(&mut self) {
        self.setup = false;
        self.save();
    }
}
