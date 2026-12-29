//! A name in the label font cut short beside a value: its whole letters, then three dots.

use std::sync::Arc;

use crate::text;

const DOTS: char = '\u{2026}';

/// Where a name's face may end, and the ellipsis of its font, in the face's pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LabelDots {
    /// The pen after each whole letter, never after a space.
    ends: Arc<[f32]>,
    tracking: f32,
    /// The ellipsis from the pen, and all the pen moves for it.
    left: f32,
    wide: f32,
    advance: f32,
    /// One dot, as tall as it is wide, and its top from the line's middle.
    dot: f32,
    top: f32,
}

impl LabelDots {
    pub(crate) fn of(layout: &text::Layout) -> Option<LabelDots> {
        let font = text::label_font()?;
        let line = layout.lines.first()?;
        let row = font.horizontal_line_metrics(layout.px)?;
        let dots = font.metrics(DOTS, layout.px);
        let mut pen = 0.0;
        let mut ends = Vec::new();
        for ch in line.chars() {
            pen += font.metrics(ch, layout.px).advance_width;
            if !ch.is_whitespace() {
                ends.push(pen);
            }
            pen += layout.tracking;
        }
        Some(LabelDots {
            ends: ends.into(),
            tracking: layout.tracking,
            left: dots.xmin as f32,
            wide: dots.width as f32,
            advance: dots.advance_width,
            dot: dots.height as f32,
            top: row.ascent - row.new_line_size / 2.0 - (dots.height as f32 + dots.ymin as f32),
        })
    }
}
