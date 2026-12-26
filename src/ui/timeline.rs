use crate::{
    editor::{
        Editor,
        filmstrip::{self, Filmstrip},
    },
    message::Message,
    theme,
};
use iced::advanced::Renderer as _;
use iced::advanced::image::Renderer as _;
use iced::advanced::{
    Clipboard, Layout, Shell, Widget, image, layout, mouse, renderer,
    widget::{Tree, tree},
};
use iced::{Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, window};

const HEIGHT: f32 = 123.0;
const HANDLE: f32 = 27.0;
const RAIL_HEIGHT: f32 = 30.0;
const GAP: f32 = 5.0;
const INSET: f32 = HANDLE + 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Start,
    End,
    Playhead,
}

#[derive(Default)]
struct Drag {
    hovered: Option<Target>,
    active: Option<(Target, f32)>,
}

pub struct Timeline<'a> {
    editor: &'a Editor,
}

impl<'a> Timeline<'a> {
    pub fn view(editor: &'a Editor) -> Element<'a, Message> {
        Element::new(Self { editor })
    }

    fn track(bounds: Rectangle) -> Rectangle {
        Rectangle {
            x: bounds.x + INSET,
            width: (bounds.width - INSET * 2.0).max(1.0),
            ..bounds
        }
    }

    fn x(&self, track: Rectangle, time: f64) -> f32 {
        track.x
            + track.width
                * ((time - self.editor.offset) / self.editor.span().max(0.001)).clamp(0.0, 1.0)
                    as f32
    }

    fn visible(&self, t: f64) -> bool {
        t >= self.editor.offset - 0.00001 && t <= self.editor.offset + self.editor.span() + 0.00001
    }

    fn target(&self, track: Rectangle, point: Point) -> Target {
        // The filmstrip is for seeking. The prominent handles in the lower lane trim the clip.
        if point.y < track.y + track.height - RAIL_HEIGHT - GAP / 2.0 {
            return Target::Playhead;
        }
        let start = self.x(track, self.editor.start);
        let end = self.x(track, self.editor.end);
        if self.visible(self.editor.start)
            && point.x >= start - HANDLE - 4.0
            && point.x <= start + 5.0
            && point.x <= (start + end) / 2.0
        {
            Target::Start
        } else if self.visible(self.editor.end)
            && point.x >= end - 5.0
            && point.x <= end + HANDLE + 4.0
        {
            Target::End
        } else {
            Target::Playhead
        }
    }

    fn message(&self, track: Rectangle, x: f32, target: Target) -> Message {
        let seconds = self.editor.offset
            + f64::from(((x - track.x) / track.width).clamp(0.0, 1.0)) * self.editor.span();
        match target {
            Target::Start => Message::EditorStart(seconds),
            Target::End => Message::EditorEnd(seconds),
            Target::Playhead => Message::EditorScrub(seconds),
        }
    }
}

fn rect(renderer: &mut Renderer, x: f32, y: f32, width: f32, height: f32, color: Color) {
    if width > 0.0 && height > 0.0 {
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x,
                    y,
                    width,
                    height,
                },
                ..Default::default()
            },
            color,
        );
    }
}

fn rounded_rect(
    renderer: &mut Renderer,
    bounds: Rectangle,
    color: Color,
    radius: f32,
    border: Color,
) {
    if bounds.width > 0.0 && bounds.height > 0.0 {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: iced::Border {
                    color: border,
                    width: if border == Color::TRANSPARENT {
                        0.0
                    } else {
                        1.0
                    },
                    radius: radius.into(),
                },
                ..Default::default()
            },
            color,
        );
    }
}

impl Widget<Message, Theme, Renderer> for Timeline<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(
            Length::Fill,
            Length::Fixed(HEIGHT),
            Size::new(0.0, HEIGHT),
        ))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Drag::default())
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let track = Self::track(bounds);
        let y = track.y;
        let h = track.height - RAIL_HEIGHT - GAP;
        let waveform = self
            .editor
            .audio
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .filter(|a| !a.peaks.is_empty());
        let film_h = if waveform.is_some() { h - 30. } else { h };
        let tile = track.width / filmstrip::COUNT as f32;
        rect(renderer, track.x, y, track.width, h, theme::CARD);
        for index in 0..filmstrip::COUNT {
            let x = track.x + index as f32 * tile;
            let cell = Rectangle {
                x,
                y,
                width: tile,
                height: film_h,
            };
            if let Filmstrip::Ready(frames) = &self.editor.filmstrip
                && let Some(frame) = frames.get(index)
            {
                // Cover each cell without distorting its aspect ratio.
                let scale = (tile / filmstrip::WIDTH as f32).max(film_h / filmstrip::HEIGHT as f32);
                let w = filmstrip::WIDTH as f32 * scale;
                let height = filmstrip::HEIGHT as f32 * scale;
                let image_bounds = Rectangle {
                    x: x + (tile - w) / 2.0,
                    y: y + (film_h - height) / 2.0,
                    width: w,
                    height,
                };
                renderer.draw_image(image::Image::new(frame.clone()), image_bounds, cell);
            }
            rect(
                renderer,
                x,
                y,
                1.0,
                h,
                Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            );
        }
        let start = self.x(track, self.editor.start);
        let end = self.x(track, self.editor.end);
        if let Some(audio) = waveform {
            let peaks = &audio.peaks;
            let bars = (track.width / 3.).floor().max(1.) as usize;
            let map = |i: usize| {
                (((self.editor.offset + self.editor.span() * i as f64 / bars as f64)
                    / self.editor.duration.max(0.001))
                    * peaks.len() as f64) as usize
            };
            rect(
                renderer,
                track.x,
                y + film_h,
                track.width,
                30.,
                theme::BACKGROUND,
            );
            for i in 0..bars {
                let first = map(i).min(peaks.len() - 1);
                let last = map(i + 1).clamp(first + 1, peaks.len());
                let amp = peaks[first..last].iter().copied().max().unwrap_or(0);
                let height = 1. + 23. * (f32::from(amp) / 255.).sqrt();
                rect(
                    renderer,
                    track.x + i as f32 * track.width / bars as f32,
                    y + film_h + 14. - height / 2.,
                    2.,
                    height,
                    theme::SUCCESS,
                );
            }
        }
        let dim = Color::from_rgba(0.02, 0.02, 0.04, 0.74);
        rect(renderer, track.x, y, start - track.x, h, dim);
        rect(renderer, end, y, track.x + track.width - end, h, dim);
        rect(renderer, start, y, end - start, 3.0, theme::HOVER);
        rect(renderer, start, y + h - 3.0, end - start, 3.0, theme::HOVER);
        rect(renderer, start - 1.0, y, 3.0, h, theme::HOVER);
        rect(renderer, end - 2.0, y, 3.0, h, theme::HOVER);

        let rail_y = y + h + GAP;
        let rail_center = rail_y + RAIL_HEIGHT / 2.0;
        rounded_rect(
            renderer,
            Rectangle {
                x: track.x,
                y: rail_center - 5.0,
                width: track.width,
                height: 10.0,
            },
            theme::BORDER,
            5.0,
            Color::TRANSPARENT,
        );
        rounded_rect(
            renderer,
            Rectangle {
                x: start,
                y: rail_center - 5.0,
                width: end - start,
                height: 10.0,
            },
            theme::ACCENT,
            5.0,
            Color::TRANSPARENT,
        );
        let drag = tree.state.downcast_ref::<Drag>();
        let hovered = cursor.position_over(bounds).map(|p| self.target(track, p));
        for (target, x) in [(Target::Start, start), (Target::End, end)] {
            if !self.visible(if target == Target::Start {
                self.editor.start
            } else {
                self.editor.end
            }) {
                continue;
            }
            let active =
                drag.active.is_some_and(|(active, _)| active == target) || hovered == Some(target);
            let left = if target == Target::Start {
                x - HANDLE
            } else {
                x
            };
            rounded_rect(
                renderer,
                Rectangle {
                    x: left,
                    y: rail_y,
                    width: HANDLE,
                    height: RAIL_HEIGHT,
                },
                if active { theme::TEXT } else { theme::HOVER },
                6.0,
                theme::TEXT,
            );
            // High-contrast double grip, centered on the entire draggable handle.
            for offset in [-3.0, 3.0] {
                rounded_rect(
                    renderer,
                    Rectangle {
                        x: left + HANDLE / 2.0 + offset - 1.5,
                        y: rail_center - 8.0,
                        width: 3.0,
                        height: 16.0,
                    },
                    theme::BACKGROUND,
                    1.5,
                    Color::TRANSPARENT,
                );
            }
        }
        // Ten major divisions align with the strip samples. Minor marks sit
        // inside the selected range to keep the trim grips unobstructed.
        for n in 1..50 {
            let x = track.x + track.width * n as f32 / 50.;
            let tick = if n % 5 == 0 { 9. } else { 4. };
            if x > start && x < end {
                rect(
                    renderer,
                    x,
                    rail_center - tick / 2.,
                    1.,
                    tick,
                    Color::from_rgba(1., 1., 1., 0.6),
                );
            }
        }
        if !self.visible(self.editor.position) {
            return;
        }
        let playhead = self.x(track, self.editor.position);
        rect(
            renderer,
            playhead - 3.,
            y,
            6.,
            h,
            Color::from_rgba(0., 0., 0., 0.36),
        );
        rounded_rect(
            renderer,
            Rectangle {
                x: playhead - 5.,
                y: rail_center - 5.,
                width: 10.,
                height: 10.,
            },
            theme::TEXT,
            5.,
            theme::ACCENT,
        );
        rect(renderer, playhead - 1.0, y, 2.0, h, theme::TEXT);
        rounded_rect(
            renderer,
            Rectangle {
                x: playhead - 5.0,
                y,
                width: 10.0,
                height: 7.0,
            },
            theme::TEXT,
            2.0,
            Color::TRANSPARENT,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if self.editor.duration <= 0.0 {
            return;
        }
        let bounds = layout.bounds();
        let track = Self::track(bounds);
        let drag = tree.state.downcast_mut::<Drag>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(point) = cursor.position_over(bounds) {
                    let target = self.target(track, point);
                    let offset = match target {
                        Target::Start => point.x - self.x(track, self.editor.start),
                        Target::End => point.x - self.x(track, self.editor.end),
                        Target::Playhead => 0.0,
                    };
                    drag.active = Some((target, offset));
                    shell.publish(Message::FinishChange);
                    if target == Target::Playhead {
                        shell.publish(self.message(track, point.x, target));
                    }
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((target, offset)) = drag.active {
                    shell.publish(self.message(track, position.x - offset, target));
                    shell.capture_event();
                    shell.request_redraw();
                } else {
                    let hovered = cursor.position_over(bounds).map(|p| self.target(track, p));
                    if drag.hovered != hovered {
                        drag.hovered = hovered;
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused) => {
                if let Some((target, _)) = drag.active.take() {
                    if target == Target::Playhead {
                        shell.publish(Message::EditorSeek);
                    } else {
                        shell.publish(Message::FinishChange);
                    }
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if drag.hovered.take().is_some() => {
                shell.request_redraw()
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.editor.duration <= 0.0 {
            return mouse::Interaction::None;
        }
        let bounds = layout.bounds();
        let drag = tree.state.downcast_ref::<Drag>();
        let target = drag.active.map(|(target, _)| target).or_else(|| {
            cursor
                .position_over(bounds)
                .map(|p| self.target(Self::track(bounds), p))
        });
        match target {
            Some(Target::Start | Target::End) => mouse::Interaction::ResizingHorizontally,
            Some(Target::Playhead) => mouse::Interaction::Crosshair,
            None => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_preserves_absolute_time_and_stays_inside_clip() {
        let mut ed = Editor::new("clip".into(), 60.);
        ed.position = 30.;
        ed.window(4, 0);
        assert_eq!(ed.offset, 22.5);
        let track = Timeline::track(Rectangle {
            x: 0.,
            y: 0.,
            width: 640.,
            height: HEIGHT,
        });
        let timeline = Timeline { editor: &ed };
        assert!(matches!(
            timeline.message(track, track.x, Target::Playhead),
            Message::EditorScrub(22.5)
        ));
        assert_eq!(timeline.x(track, 30.), 320.);
        for _ in 0..10 {
            ed.window(4, 1);
        }
        assert_eq!(ed.offset + ed.span(), 60.);
        ed.window(1, 0);
        assert_eq!(ed.offset, 0.);
    }
    #[test]
    fn handles_and_playhead_map_to_clip_time() {
        let mut editor = Editor::new("clip.mp4".into(), 60.0);
        editor.set_start(10.0);
        editor.set_end(50.0);
        let timeline = Timeline { editor: &editor };
        let track = Timeline::track(Rectangle {
            x: 20.0,
            y: 30.0,
            width: 624.0,
            height: HEIGHT,
        });
        let start = timeline.x(track, 10.0);
        let rail = track.y + track.height - RAIL_HEIGHT / 2.0;
        let end = timeline.x(track, 50.0);
        assert!(timeline.target(track, Point::new(start - 20.0, rail)) == Target::Start);
        assert!(timeline.target(track, Point::new(end + 20.0, rail)) == Target::End);
        assert!(
            timeline.target(track, Point::new(track.x + track.width / 2.0, rail))
                == Target::Playhead
        );
        assert!(timeline.target(track, Point::new(start, track.y + 10.0)) == Target::Playhead);
        assert!(
            matches!(timeline.message(track, track.x + track.width / 2.0, Target::Playhead), Message::EditorScrub(t) if (t - 30.0).abs() < 0.001)
        );
        assert!(matches!(
            timeline.message(track, track.x - 100.0, Target::Start),
            Message::EditorStart(0.0)
        ));
        assert!(matches!(
            timeline.message(track, track.x + 700.0, Target::End),
            Message::EditorEnd(60.0)
        ));
    }
}
