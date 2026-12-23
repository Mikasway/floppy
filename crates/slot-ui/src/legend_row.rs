//! Where a footer's legends stand: one margin from both edges of the screen, two legends at most
//! on each side of the slot, always at their own size. The slot between them stays in sight.

use crate::draw::{Canvas, Draw, TexId};
use crate::plate::HINT_EDGE;
use crate::slot_chrome::MOUTH_H;

/// From the edge of the screen to the ink of the legend beside it.
pub const LEGEND_MARGIN: f32 = 14.0;
/// The ink between two legends on one side: wider than a button and its own word stand apart.
/// The normal style's words are wider, and leave less.
const PIXEL_GAP: f32 = 16.0;
const NORMAL_GAP: f32 = 10.0;

/// The clear columns a face keeps beyond the ink of the end it is parked on.
const CLEAR: f32 = HINT_EDGE as f32;

/// Draws one side of the footer: `legends` left to right, each with its width and its alpha,
/// parked on the left edge of the screen, or on the `right` one.
pub fn draw_legends(
    canvas: Canvas,
    legends: &[((TexId, u32), f32)],
    right: bool,
    y: f32,
    out: &mut Vec<Draw>,
) {
    let gap = match crate::text::pixel() {
        true => PIXEL_GAP,
        false => NORMAL_GAP,
    };
    // Each face ends on HINT_EDGE clear columns more than it starts with.
    let step = |w: u32| w as f32 - CLEAR + gap - CLEAR;
    let mut x = LEGEND_MARGIN - CLEAR;
    if right {
        let row: f32 = legends.iter().map(|((_, w), _)| step(*w)).sum();
        x = canvas.w - (LEGEND_MARGIN - CLEAR) - (row - (gap - CLEAR));
    }
    for &((tex, w), alpha) in legends {
        out.push(Draw::Tex {
            x: x.round(),
            y,
            w: w as f32,
            h: MOUTH_H,
            tex,
            alpha,
        });
        x += step(w);
    }
}
