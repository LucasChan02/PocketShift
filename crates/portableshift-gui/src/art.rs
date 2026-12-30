//! The dashed outline of the drop zone, drawn with the canvas.

use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke};
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::theme::token;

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
