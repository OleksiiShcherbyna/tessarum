//! The size of one character cell for the chosen font.

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Shaping, Text, Wrapping};
use iced::{Font, Pixels, Size, alignment};

/// Pixel size of a cell. Rows and columns are laid out on this grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    /// Cell width.
    pub width: f32,
    /// Cell height (also the line height).
    pub height: f32,
    /// Font size in pixels.
    pub font_size: f32,
}

impl CellMetrics {
    /// Measures a monospace font by shaping a run of `M`.
    /// The same cell with `extra` points added to its height (line spacing); negative values
    /// are ignored.
    pub fn with_line_padding(mut self, extra: f32) -> Self {
        if extra.is_finite() && extra > 0.0 {
            self.height += extra.round();
        }
        self
    }

    /// Measures one cell of `font` at `font_size`: the grid is laid out in these cells.
    pub fn measure(font: Font, font_size: f32) -> Self {
        const SAMPLE: &str = "MMMMMMMMMMMMMMMMMMMM";
        let height = (font_size * 1.3).ceil();
        let paragraph = Paragraph::with_text(Text {
            content: SAMPLE,
            bounds: Size::INFINITE,
            size: Pixels(font_size),
            line_height: LineHeight::Absolute(Pixels(height)),
            font,
            align_x: Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Basic,
            wrapping: Wrapping::None,
        });
        let width = paragraph.min_bounds().width / SAMPLE.len() as f32;
        Self {
            width: if width.is_finite() && width > 1.0 {
                width
            } else {
                font_size * 0.6
            },
            height,
            font_size,
        }
    }

    /// How many whole columns and rows fit in a pixel area (at least 1x1).
    pub fn grid_for(&self, width: f32, height: f32) -> (u16, u16) {
        let cols = (width / self.width).floor().clamp(1.0, f32::from(u16::MAX));
        let rows = (height / self.height)
            .floor()
            .clamp(1.0, f32::from(u16::MAX));
        (cols as u16, rows as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_fits_whole_cells() {
        let m = CellMetrics {
            width: 8.0,
            height: 16.0,
            font_size: 13.0,
        };
        assert_eq!(m.grid_for(800.0, 480.0), (100, 30));
        assert_eq!(m.grid_for(807.0, 495.0), (100, 30));
        assert_eq!(m.grid_for(1.0, 1.0), (1, 1));
    }

    #[test]
    fn measuring_gives_sane_cells() {
        let m = CellMetrics::measure(Font::MONOSPACE, 14.0);
        assert!(m.width > 4.0 && m.width < 14.0, "{m:?}");
        assert!(m.height >= 14.0);
    }
}
