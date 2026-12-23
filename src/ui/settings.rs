// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::{
    Row, button, column, pick_list, rich_text, row, rule, space, span, text, toggler,
};
use iced::{Alignment, Element, Length};

use super::{BODY, NAME, PADDING, SMALL, TITLE, hotkey_row, scroll};
use crate::app::{Message, Target};
use crate::desktop::{about, mic};
use crate::ui::theme::{self, Choice, FontChoice, Fonts, Tone};

#[cfg(target_os = "linux")]
const TALK_NOTE: &str =
    "Held while a sound plays, so your voice app sends it. Your desktop asks once to allow this.";
#[cfg(windows)]
const TALK_NOTE: &str = "Held while a sound plays, so your voice app sends it.";

const MIC_NOTE: &str = "Setting it up needs admin rights, restarts Windows audio and lets Windows load audio plugins Microsoft hasn't signed. Removing it undoes all of that.";

const PICKER_WIDTH: u32 = 260;

pub struct Settings<'a> {
    pub theme: &'a Choice,
    pub font: &'a FontChoice,
    pub families: &'a [FontChoice],
    pub font_note: Option<&'a str>,
    pub mic: mic::State,
    pub mic_busy: bool,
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
            row![
                text(format!("voicenote {}, made by ", env!("CARGO_PKG_VERSION")))
                    .size(BODY)
                    .font(fonts.regular),
                link(about::AUTHOR, self.author_link.to_owned(), fonts),
            ],
            link("Source code on GitHub", about::REPO.to_owned(), fonts),
            contributors(self.contributors, fonts),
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
        .extend(mic(self.mic, self.mic_busy, fonts).map(|control| field("Mic", control).into()))
        .extend((self.mic != mic::State::BuiltIn).then(|| muted(MIC_NOTE)))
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

// where sounds go out on windows, and the way to change that. linux has its own
// mic, so there's nothing to show.
fn mic<'a>(state: mic::State, busy: bool, fonts: Fonts) -> Option<Element<'a, Message>> {
    let (words, action, change) = match state {
        mic::State::BuiltIn => return None,
        mic::State::Missing => ("Not set up", "Set up", mic::Change::Add),
        mic::State::Ready => ("Your sounds go out with it", "Remove", mic::Change::Remove),
    };
    let control = row![
        text(if busy { "Restarting audio" } else { words })
            .size(BODY)
            .font(fonts.regular)
            .width(Length::Fill),
        button(text(action).size(BODY).font(fonts.medium))
            .padding([4, 10])
            .style(theme::tonal)
            .on_press_maybe((!busy).then_some(Message::ChangeMic(change))),
    ]
    .align_y(Alignment::Center);
    Some(control.into())
}

fn link<'a>(label: &'a str, url: String, fonts: Fonts) -> Element<'a, Message> {
    let label: Element<'a, Message> = rich_text![span::<(), _>(label).underline(true)]
        .size(BODY)
        .font(fonts.medium)
        .into();
    button(label)
        .padding(0)
        .style(theme::link)
        .on_press(Message::Open(url))
        .into()
}

fn contributors<'a>(
    contributors: Option<&'a Result<Vec<String>, String>>,
    fonts: Fonts,
) -> Element<'a, Message> {
    let muted = |words: &'a str| {
        text(words)
            .size(BODY)
            .font(fonts.regular)
            .style(theme::text(Tone::Muted))
    };
    let logins = match contributors {
        None => return muted("Loading contributors").into(),
        Some(Err(_)) => return muted("Couldn't load contributors from GitHub").into(),
        Some(Ok(logins)) if logins.is_empty() => return muted("No other contributors yet").into(),
        Some(Ok(logins)) => logins,
    };
    let names = logins
        .iter()
        .map(|login| link(login, about::profile(login), fonts));
    Row::new()
        .push(muted("Contributors"))
        .extend(names)
        .spacing(10)
        .wrap()
        .into()
}
