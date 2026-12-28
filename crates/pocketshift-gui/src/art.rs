//! Vector decorations drawn with the canvas: the hero waves, the glow behind
//! them, and the dashed outline of the drop zone.

use iced::widget::canvas::{self, Cache, Frame, Geometry, LineDash, Path, Stroke, gradient};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

use crate::theme::token;

/// Two families of 35 flowing Bézier strands, as in the web design.
#[derive(Default)]
pub struct Waves {
    cache: Cache,
}

impl<Message> canvas::Program<Message> for Waves {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let geometry = self.cache.draw(renderer, bounds.size(), |frame| {
            let size = frame.size();
            // A soft blue glow under the console, standing in for the CSS
            // radial gradient.
            for step in 0..12 {
                let t = step as f32 / 12.0;
                let radius =
                    Size::new(size.width * 0.34 * (1.0 - t), size.height * 0.5 * (1.0 - t));
                let center = Point::new(size.width * 0.74, size.height * 0.5);
                let glow = Path::new(|p| {
                    p.ellipse(canvas::path::arc::Elliptical {
                        center,
                        radii: Vector::new(radius.width, radius.height),
                        rotation: iced::Radians(0.0),
                        start_angle: iced::Radians(0.0),
                        end_angle: iced::Radians(std::f32::consts::TAU),
                    });
                });
                frame.fill(&glow, Color::from_rgba8(0x00, 0x43, 0xce, 0.022));
            }

            // The strands occupy the right part of the hero.
            let left = size.width * 0.33;
            let width = (size.width * 0.95).min(size.width * 0.5 + size.width * 0.17);
            let scale_x = width / 960.0;
            let scale_y = size.height / 230.0;
            let at = |x: f32, y: f32| Point::new(left + x * scale_x, y * scale_y);
            let colors = gradient::Linear::new(at(0.0, 0.0), at(960.0, 0.0))
                .add_stop(0.0, Color::from_rgba8(0x0f, 0x62, 0xfe, 0.0))
                .add_stop(0.35, Color::from_rgb8(0x45, 0x89, 0xff))
                .add_stop(0.7, Color::from_rgb8(0x78, 0xa9, 0xff))
                .add_stop(1.0, Color::from_rgba8(0x0f, 0x62, 0xfe, 0.0));

            for family in 0..2 {
                for i in 0..35 {
                    let y = i as f32 * 1.7;
                    let path = Path::new(|p| {
                        if family == 0 {
                            p.move_to(at(0.0, 173.0 - y * 0.7));
                            p.bezier_curve_to(
                                at(250.0, 202.0 - y * 2.4),
                                at(290.0, 23.0 + y * 2.1),
                                at(488.0, 91.0 + y * 0.9),
                            );
                            // The SVG "S" command mirrors the previous control point.
                            let mirror = (
                                2.0 * 488.0 - 290.0,
                                2.0 * (91.0 + y * 0.9) - (23.0 + y * 2.1),
                            );
                            p.bezier_curve_to(
                                at(mirror.0, mirror.1),
                                at(790.0, 247.0 - y * 3.8),
                                at(960.0, 34.0 + y * 1.6),
                            );
                        } else {
                            p.move_to(at(0.0, 46.0 + y * 2.0));
                            p.bezier_curve_to(
                                at(165.0, 85.0 + y * 1.9),
                                at(294.0, 268.0 - y * 1.4),
                                at(491.0, 127.0 - y),
                            );
                            let mirror =
                                (2.0 * 491.0 - 294.0, 2.0 * (127.0 - y) - (268.0 - y * 1.4));
                            p.bezier_curve_to(
                                at(mirror.0, mirror.1),
                                at(715.0, -13.0 + y * 3.3),
                                at(960.0, 120.0 - y),
                            );
                        }
                    });
                    let opacity = (0.13 + (i as f32 / 35.0).powi(3) * 0.44)
                        * if family == 1 { 0.58 } else { 1.0 };
                    let mut strand = colors;
                    for stop in strand.stops.iter_mut().flatten() {
                        stop.color.a *= opacity;
                    }
                    frame.stroke(
                        &path,
                        Stroke {
                            style: canvas::Style::Gradient(strand.into()),
                            width: 0.85,
                            ..Stroke::default()
                        },
                    );
                }
            }
        });
        vec![geometry]
    }
}

/// Carbon's dashed one-pixel outline of the drop zone.
pub struct DashedBorder {
    pub highlighted: bool,
}

impl<Message> canvas::Program<Message> for DashedBorder {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let outline = Path::rectangle(
            Point::new(0.5, 0.5),
            Size::new(bounds.width - 1.0, bounds.height - 1.0),
        );
        let color = if self.highlighted {
            token::LINK
        } else {
            token::BORDER_STRONG
        };
        frame.stroke(
            &outline,
            Stroke {
                line_dash: LineDash {
                    segments: &[4.0, 4.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(color).with_width(1.0)
            },
        );
        vec![frame.into_geometry()]
    }
}
