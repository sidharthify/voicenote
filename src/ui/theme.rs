// SPDX-License-Identifier: GPL-3.0-or-later

// every color here is read from the active theme's palette, which is what
// lets any built-in or future custom theme work without touching the styles.

use std::fmt;

use iced::theme::Mode;
use iced::widget::{self, button, container, svg};
use iced::{Background, Border, Color, Font, Theme, font};

pub const CONTROL_RADIUS: f32 = 6.0;
pub const SURFACE_RADIUS: f32 = 10.0;

pub const DEFAULT_FAMILY: &str = "JetBrains Mono";
pub const FONT_FILES: [&[u8]; 2] = [
    include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../assets/fonts/JetBrainsMono-Medium.ttf"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Choice {
    #[default]
    System,
    Named(Theme),
}

impl Choice {
    pub fn all() -> Vec<Self> {
        std::iter::once(Self::System)
            .chain(Theme::ALL.iter().cloned().map(Self::Named))
            .collect()
    }

    pub fn from_name(name: &str) -> Self {
        Theme::ALL
            .iter()
            .find(|theme| theme.to_string() == name)
            .cloned()
            .map_or(Self::System, Self::Named)
    }

    pub fn theme(&self, system: Mode) -> Theme {
        match (self, system) {
            (Self::Named(theme), _) => theme.clone(),
            (Self::System, Mode::Light) => Theme::CatppuccinLatte,
            (Self::System, _) => Theme::CatppuccinMocha,
        }
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::System => f.write_str("Follow system"),
            Self::Named(theme) => theme.fmt(f),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontChoice(pub Option<String>);

impl fmt::Display for FontChoice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.0 {
            Some(family) => f.write_str(family),
            None => write!(f, "{DEFAULT_FAMILY} (default)"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fonts {
    pub regular: Font,
    pub medium: Font,
}

impl Fonts {
    // iced wants font names that live for the whole run. a family is only
    // leaked when the user picks one, so this costs a few bytes at most.
    pub fn new(choice: &FontChoice) -> Self {
        let family: &'static str = match &choice.0 {
            Some(family) => Box::leak(family.clone().into_boxed_str()),
            None => DEFAULT_FAMILY,
        };
        let regular = Font::with_name(family);
        Self {
            regular,
            medium: Font {
                weight: font::Weight::Medium,
                ..regular
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Text,
    Muted,
    Accent,
    OnAccent,
    Danger,
}

pub fn color(theme: &Theme, tone: Tone) -> Color {
    let palette = theme.extended_palette();
    match tone {
        Tone::Text => palette.background.base.text,
        Tone::Muted => Color {
            a: 0.7,
            ..palette.background.base.text
        },
        Tone::Accent => palette.primary.strong.color,
        Tone::OnAccent => palette.primary.base.text,
        Tone::Danger => palette.danger.base.color,
    }
}

pub fn text(tone: Tone) -> impl Fn(&Theme) -> widget::text::Style {
    move |theme| widget::text::Style {
        color: Some(color(theme, tone)),
    }
}

pub fn icon(tone: Tone) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |theme, _| svg::Style {
        color: Some(color(theme, tone)),
    }
}

fn control(background: Option<Color>, text: Color) -> button::Style {
    button::Style {
        background: background.map(Background::from),
        text_color: text,
        border: Border::default().rounded(CONTROL_RADIUS),
        ..button::Style::default()
    }
}

pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => palette.primary.strong,
        _ => palette.primary.base,
    };
    control(Some(background.color), background.text)
}

pub fn tonal(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Pressed => palette.background.strong,
        button::Status::Hovered => palette.background.weak,
        _ => palette.background.weaker,
    };
    control(Some(background.color), palette.background.base.text)
}

pub fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Pressed => Some(palette.background.weak.color),
        button::Status::Hovered => Some(palette.background.weaker.color),
        _ => None,
    };
    control(background, palette.background.base.text)
}

pub fn slider(theme: &Theme, status: widget::slider::Status) -> widget::slider::Style {
    let palette = theme.extended_palette();
    let handle = match status {
        widget::slider::Status::Active => palette.primary.base.color,
        _ => palette.primary.strong.color,
    };
    widget::slider::Style {
        rail: widget::slider::Rail {
            backgrounds: (
                palette.primary.base.color.into(),
                palette.background.strong.color.into(),
            ),
            width: 4.0,
            border: Border::default().rounded(2),
        },
        handle: widget::slider::Handle {
            shape: widget::slider::HandleShape::Circle { radius: 7.0 },
            background: handle.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PadState {
    pub selected: bool,
    pub hovered: bool,
    pub playing: bool,
    pub unavailable: bool,
}

pub fn pad(state: PadState) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let palette = theme.extended_palette();
        let background = if state.hovered && !state.unavailable {
            palette.background.weak.color
        } else {
            palette.background.weaker.color
        };
        let border = if state.selected || state.playing {
            palette.primary.base.color
        } else {
            palette.background.weak.color
        };
        container::Style {
            background: Some(background.into()),
            text_color: Some(if state.unavailable {
                color(theme, Tone::Muted)
            } else {
                palette.background.base.text
            }),
            border: Border {
                color: border,
                width: if state.selected { 2.0 } else { 1.0 },
                radius: SURFACE_RADIUS.into(),
            },
            ..container::Style::default()
        }
    }
}

pub fn progress(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(
            Color {
                a: 0.18,
                ..theme.extended_palette().primary.base.color
            }
            .into(),
        ),
        border: Border::default().rounded(SURFACE_RADIUS),
        ..container::Style::default()
    }
}

pub fn surface(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(palette.background.base.color.into()),
        text_color: Some(palette.background.base.text),
        border: Border {
            color: palette.background.weak.color,
            width: 1.0,
            radius: SURFACE_RADIUS.into(),
        },
        ..container::Style::default()
    }
}

pub fn band(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.extended_palette().background.weakest.color.into()),
        ..container::Style::default()
    }
}

pub fn pick(theme: &Theme, status: widget::pick_list::Status) -> widget::pick_list::Style {
    let palette = theme.extended_palette();
    let background = match status {
        widget::pick_list::Status::Active => palette.background.weaker.color,
        _ => palette.background.weak.color,
    };
    widget::pick_list::Style {
        text_color: palette.background.base.text,
        placeholder_color: color(theme, Tone::Muted),
        handle_color: color(theme, Tone::Muted),
        background: background.into(),
        border: Border {
            color: palette.background.weak.color,
            width: 1.0,
            radius: CONTROL_RADIUS.into(),
        },
    }
}
