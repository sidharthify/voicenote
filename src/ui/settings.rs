// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::text::{Rich, Span};
use iced::widget::{button, column, pick_list, rich_text, row, rule, space, span, text, toggler};
use iced::{Alignment, Element, Length};

use super::{BODY, NAME, PADDING, SMALL, TITLE, hotkey_row, scroll};
use crate::app::{Message, Target};
use crate::desktop::about;
use crate::ui::theme::{self, Choice, FontChoice, Fonts, Tone};

#[cfg(target_os = "linux")]
const TALK_NOTE: &str =
    "Held while a sound plays, so your voice app sends it. Your desktop asks once to allow this.";
#[cfg(windows)]
const TALK_NOTE: &str = "Held while a sound plays, so your voice app sends it.";

const PICKER_WIDTH: u32 = 260;

pub struct Settings<'a> {
    pub theme: &'a Choice,
    pub font: &'a FontChoice,
    pub families: &'a [FontChoice],
    pub font_note: Option<&'a str>,
    pub keep_in_tray: bool,
    pub tray_missing: bool,
    pub contributors: Option<&'a Result<Vec<String>, String>>,
    pub author_link: &'a str,
    pub stop_hotkey: Option<String>,
    pub capturing_stop: bool,
    pub replay_hotkey: Option<String>,
    pub capturing_replay: bool,
    pub talk_key: Option<String>,
    pub capturing_talk: bool,
    pub talk_error: Option<&'a str>,
    pub hotkey_error: Option<&'a str>,
    pub audio_folder: String,
    pub fonts: Fonts,
}

impl<'a> Settings<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let field = |label: &'a str, control: Element<'a, Message>| {
            row![
                text(label).size(BODY).font(fonts.regular).width(120),
                control
            ]
            .spacing(16)
            .align_y(Alignment::Center)
        };
        let link = move |label: String, url: String| -> Span<'a, String> {
            span(label).font(fonts.medium).underline(true).link(url)
        };
        let line = move |spans: Vec<Span<'a, String>>| -> Rich<'a, String, Message> {
            rich_text(spans)
                .size(BODY)
                .font(fonts.regular)
                .on_link_click(Message::Open)
        };
        let muted = |line: &'a str| -> Element<'a, Message> {
            text(line)
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted))
                .into()
        };

        let theme = pick_list(Choice::all(), Some(self.theme.clone()), Message::SetTheme)
            .font(fonts.regular)
            .style(theme::pick)
            .text_size(BODY)
            .width(PICKER_WIDTH);
        let font = row![
            pick_list(self.families, Some(self.font), Message::SetFont)
                .font(fonts.regular)
                .style(theme::pick)
                .text_size(BODY)
                .width(PICKER_WIDTH),
            button(text("Add file").size(BODY).font(fonts.medium))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press(Message::AddFont),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let header = row![
            text("Settings").size(TITLE).font(fonts.medium),
            space().width(Length::Fill),
            button(text("Done").size(BODY).font(fonts.medium))
                .padding([6, 12])
                .style(theme::tonal)
                .on_press(Message::ToggleSettings),
        ]
        .align_y(Alignment::Center);

        let about = column![
            text("About").size(NAME).font(fonts.medium),
            line(vec![
                span(format!("voicenote {}, made by ", env!("CARGO_PKG_VERSION"))),
                link(about::AUTHOR.to_owned(), self.author_link.to_owned()),
            ]),
            line(vec![link(
                "Source code on GitHub".to_owned(),
                about::REPO.to_owned(),
            )]),
            line(contributors(self.contributors, link)).style(theme::text(Tone::Muted)),
        ]
        .spacing(8);

        let content = column![
            header,
            field("Theme", theme.into()),
            field("Font", font.into()),
        ]
        .extend(self.font_note.map(muted))
        .push(field(
            "Tray",
            toggler(self.keep_in_tray)
                .label("Keep running in the tray when the window closes")
                .text_size(BODY)
                .font(fonts.regular)
                .on_toggle(Message::SetTray)
                .into(),
        ))
        .extend(
            self.tray_missing
                .then(|| muted("No system tray found, so closing the window quits voicenote.")),
        )
        .push(field(
            "Stop all key",
            hotkey_row(
                self.stop_hotkey,
                self.capturing_stop,
                Message::CaptureHotkey(Target::StopAll),
                Message::ClearHotkey(Target::StopAll),
                fonts,
            ),
        ))
        .push(field(
            "Replay key",
            hotkey_row(
                self.replay_hotkey,
                self.capturing_replay,
                Message::CaptureHotkey(Target::Replay),
                Message::ClearHotkey(Target::Replay),
                fonts,
            ),
        ))
        .extend(self.hotkey_error.map(|error| {
            text(format!("Global shortcuts aren't available here. {error}"))
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted))
                .into()
        }))
        .push(field(
            "Push-to-talk",
            hotkey_row(
                self.talk_key,
                self.capturing_talk,
                Message::CaptureTalk,
                Message::ClearTalk,
                fonts,
            ),
        ))
        .push(
            text(match self.talk_error {
                Some(error) => format!("Couldn't hold the key. {error}"),
                None => TALK_NOTE.to_owned(),
            })
            .size(SMALL)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted)),
        )
        .push(field(
            "Saved audio",
            row![
                text(self.audio_folder)
                    .size(BODY)
                    .font(fonts.regular)
                    .width(Length::Fill),
                button(text("Change").size(BODY).font(fonts.medium))
                    .padding([4, 10])
                    .style(theme::tonal)
                    .on_press(Message::PickAudioFolder),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        ))
        .push(muted(
            "Downloads, replays, saved speech, edits and audio from videos go here.",
        ))
        .push(rule::horizontal(1))
        .push(about)
        .spacing(20)
        .padding(PADDING * 2.0)
        .max_width(640);
        scroll(content)
    }
}

fn contributors<'a>(
    contributors: Option<&'a Result<Vec<String>, String>>,
    link: impl Fn(String, String) -> Span<'a, String>,
) -> Vec<Span<'a, String>> {
    match contributors {
        None => vec![span("Loading contributors")],
        Some(Err(_)) => vec![span("Couldn't load contributors from GitHub")],
        Some(Ok(logins)) if logins.is_empty() => vec![span("No other contributors yet")],
        Some(Ok(logins)) => {
            let names = logins
                .iter()
                .map(|login| link(login.clone(), about::profile(login)));
            let mut spans = vec![span("Contributors: ")];
            for (index, name) in names.enumerate() {
                if index > 0 {
                    spans.push(span(", "));
                }
                spans.push(name);
            }
            spans
        }
    }
}
