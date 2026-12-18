// SPDX-License-Identifier: GPL-3.0-or-later

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, row, slider, space, text};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

use super::{BODY, Icon, PADDING, SMALL, TITLE, icon, labeled};
use crate::app::{Message, Save};
use crate::engine::edit::{Edge, Edit};
use crate::ui::theme::{self, Fonts, Tone};

const WAVE_HEIGHT: f32 = 180.0;
const LONGEST_FADE: f32 = 5.0;

pub struct Editor<'a> {
    pub name: &'a str,
    pub peaks: &'a [f32],
    pub edit: Edit,
    pub playhead: Option<f32>,
    pub saving: bool,
    pub error: Option<&'a str>,
    pub is_pad: bool,
    pub fonts: Fonts,
}

impl<'a> Editor<'a> {
    pub fn view(self) -> Element<'a, Message> {
        let fonts = self.fonts;
        let edit = self.edit;
        let seconds = |value: f32| format!("{value:.2} s");
        let label = |words: String| {
            text(words)
                .size(SMALL)
                .font(fonts.regular)
                .style(theme::text(Tone::Muted))
        };

        let header = row![
            text(format!("Edit {}", self.name))
                .size(TITLE)
                .font(fonts.medium),
            space().width(Length::Fill),
            button(icon(Icon::Close, 16.0, Tone::Text))
                .padding(6)
                .style(theme::quiet)
                .on_press(Message::CloseEditor),
        ]
        .align_y(Alignment::Center);

        let wave = Canvas::new(Waveform {
            peaks: self.peaks,
            edit,
            playhead: self.playhead,
        })
        .width(Length::Fill)
        .height(WAVE_HEIGHT);

        let times = row![
            label(format!("Start {}", seconds(edit.start))),
            label(format!("End {}", seconds(edit.end))),
            label(format!("Keeps {}", seconds(edit.end - edit.start))),
        ]
        .spacing(24);

        let longest = LONGEST_FADE.min((edit.end - edit.start) / 2.0);
        let fade = |name: &'a str, edge: Edge, value: f32| {
            row![
                text(name).size(BODY).font(fonts.regular).width(76),
                slider(0.0..=longest, value.min(longest), move |seconds| {
                    Message::EditorSet(edge, seconds)
                })
                .step(0.01_f32)
                .style(theme::slider),
                text(seconds(value))
                    .size(SMALL)
                    .font(fonts.regular)
                    .width(56),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
        };
        let fades = row![
            fade("Fade in", Edge::FadeIn, edit.fade_in),
            fade("Fade out", Edge::FadeOut, edit.fade_out),
        ]
        .spacing(32);

        let (glyph, preview) = match self.playhead {
            Some(_) => (Icon::Stop, "Stop"),
            None => (Icon::Play, "Preview"),
        };
        let action = |label: &'a str, message: Message, primary: bool| {
            button(text(label).size(BODY).font(fonts.medium))
                .padding([8, 14])
                .style(if primary {
                    theme::primary
                } else {
                    theme::tonal
                })
                .on_press_maybe((!self.saving).then_some(message))
        };
        let saves = if self.is_pad {
            row![
                action("Save as new", Message::SaveEdit(Save::New), false),
                action("Replace existing", Message::SaveEdit(Save::Replace), true),
            ]
        } else {
            row![action("Add as pad", Message::SaveEdit(Save::New), true)]
        };
        let buttons = row![
            button(labeled(glyph, preview, Tone::Text, fonts))
                .padding([8, 14])
                .style(theme::tonal)
                .on_press(Message::Preview),
            space().width(Length::Fill),
            saves.spacing(8),
        ]
        .align_y(Alignment::Center);

        column![header, wave, times, fades, buttons]
            .extend(self.error.map(|error| {
                text(format!("Couldn't save it. {error}"))
                    .size(SMALL)
                    .font(fonts.regular)
                    .style(theme::text(Tone::Danger))
                    .into()
            }))
            .spacing(20)
            .padding(PADDING * 2.0)
            .into()
    }
}

// the clip's loudness over time, with the kept part lit and two handles that
// drag its start and end.
struct Waveform<'a> {
    peaks: &'a [f32],
    edit: Edit,
    playhead: Option<f32>,
}

const GRAB: f32 = 12.0;

impl Waveform<'_> {
    fn x(&self, seconds: f32, bounds: Rectangle) -> f32 {
        seconds / self.edit.length.max(f32::EPSILON) * bounds.width
    }

    fn seconds(&self, x: f32, bounds: Rectangle) -> f32 {
        (x / bounds.width).clamp(0.0, 1.0) * self.edit.length
    }

    // whichever handle is closer to where the press landed.
    fn nearest(&self, x: f32, bounds: Rectangle) -> Edge {
        let start = (self.x(self.edit.start, bounds) - x).abs();
        let end = (self.x(self.edit.end, bounds) - x).abs();
        if start <= end { Edge::Start } else { Edge::End }
    }

    fn near_handle(&self, x: f32, bounds: Rectangle) -> bool {
        [self.edit.start, self.edit.end]
            .iter()
            .any(|&seconds| (self.x(seconds, bounds) - x).abs() < GRAB)
    }
}

impl canvas::Program<Message> for Waveform<'_> {
    type State = Option<Edge>;

    fn update(
        &self,
        dragging: &mut Option<Edge>,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let at = |cursor: mouse::Cursor| cursor.position_in(bounds).map(|point| point.x);
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let x = at(cursor)?;
                let edge = self.nearest(x, bounds);
                *dragging = Some(edge);
                let message = Message::EditorSet(edge, self.seconds(x, bounds));
                Some(canvas::Action::publish(message).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let edge = (*dragging)?;
                let message = Message::EditorSet(edge, self.seconds(position.x - bounds.x, bounds));
                Some(canvas::Action::publish(message).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                dragging.take().map(|_| canvas::Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _dragging: &Option<Edge>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let palette = theme.extended_palette();
        let ink = palette.background.base.text;
        let accent = palette.primary.base.color;
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();
        let (start, end) = (
            self.x(self.edit.start, bounds),
            self.x(self.edit.end, bounds),
        );

        frame.fill_rectangle(Point::ORIGIN, size, palette.background.weaker.color);
        frame.fill_rectangle(
            Point::new(start, 0.0),
            Size::new(end - start, size.height),
            Color { a: 0.14, ..accent },
        );

        let middle = size.height / 2.0;
        let width = size.width / self.peaks.len().max(1) as f32;
        for (index, peak) in self.peaks.iter().enumerate() {
            let x = index as f32 * width;
            let kept = x >= start && x <= end;
            let height = (peak * middle * 0.95).max(0.5);
            frame.fill_rectangle(
                Point::new(x, middle - height),
                Size::new(width.max(1.0), height * 2.0),
                Color {
                    a: if kept { 0.85 } else { 0.25 },
                    ..ink
                },
            );
        }

        let ramps = Path::new(|path| {
            let fade_in = self.x(self.edit.start + self.edit.fade_in, bounds);
            let fade_out = self.x(self.edit.end - self.edit.fade_out, bounds);
            path.move_to(Point::new(start, size.height));
            path.line_to(Point::new(fade_in, 0.0));
            path.move_to(Point::new(fade_out, 0.0));
            path.line_to(Point::new(end, size.height));
        });
        frame.stroke(&ramps, Stroke::default().with_color(accent).with_width(1.5));

        for x in [start, end] {
            let handle = Path::rectangle(Point::new(x - 1.5, 0.0), Size::new(3.0, size.height));
            frame.fill(&handle, palette.primary.strong.color);
        }
        if let Some(playhead) = self.playhead {
            let x = self.x(playhead, bounds);
            let line = Path::line(Point::new(x, 0.0), Point::new(x, size.height));
            frame.stroke(&line, Stroke::default().with_color(ink).with_width(1.0));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        dragging: &Option<Edge>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let near = cursor
            .position_in(bounds)
            .is_some_and(|point| self.near_handle(point.x, bounds));
        if dragging.is_some() || near {
            mouse::Interaction::ResizingHorizontally
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}
