//! A name in the label font cut short beside a value: its whole letters, then three dots.

use std::sync::Arc;

use crate::draw::Draw;
use crate::network_menu::NetFace;
use crate::power_menu::MENU_PAD;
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

    /// The face scaled by `s` from `left`: the letters that leave room for the dots, and the dots.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        out: &mut Vec<Draw>,
        (tex, w, h): NetFace,
        left: f32,
        y: f32,
        room: f32,
        s: f32,
        ink: [u8; 3],
    ) {
        let after = |end: f32| end + self.tracking;
        let fits = |end: &f32| (after(*end) + self.advance) * s <= room;
        let Some(end) = self.ends.iter().copied().take_while(fits).last() else {
            return;
        };
        let pad = MENU_PAD as f32;
        let x = (left - pad * s).round();
        let middle = y + h as f32 / 2.0;
        let shown = pad + end + self.tracking / 2.0;
        out.push(Draw::Part {
            x,
            y: (middle - h as f32 * s / 2.0).round(),
            w: shown * s,
            h: h as f32 * s,
            tex,
            alpha: 1.0,
            uv: [0.0, 0.0, shown / w as f32, 1.0],
        });
        let dot = (self.dot * s).round().max(2.0);
        let step = ((self.wide - self.dot) / 2.0 * s).round();
        let first = (x + (pad + after(end) + self.left) * s).round();
        let top = (middle + self.top * s).round();
        let [r, g, b] = ink.map(|c| f32::from(c) / 255.0);
        for i in 0..3 {
            let x = first + i as f32 * step;
            let mut rect = |x, y, w, h, a| out.push(Draw::Rect { x, y, w, h, colour: [r, g, b, a] });
            // Round, as the font's: the corners are half inked.
            rect(x, top, dot, dot, 0.5);
            rect(x + 1.0, top, dot - 2.0, dot, 1.0);
            rect(x, top + 1.0, dot, dot - 2.0, 1.0);
        }
    }
}
