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

/// The clear columns a face keeps beyond the ink of the end it is parked on.
const CLEAR: f32 = HINT_EDGE as f32;

/// Half of the widest slot with what stands beside its mouth: the PlayStation's two buttons.
const SLOT_REACH: f32 = 154.0;
/// The bar's own lines at its top, which go on over a legend's ground.
const BAR_LINES: f32 = 6.0;

/// [`draw_legends`] on the slot's bar. On a 640 screen the longest reach the edge of the widest
/// slots: there the bar's own colour goes under the words, or they are lost on the slot.
pub fn draw_bar_legends(
    canvas: Canvas,
    light: bool,
    legends: &[((TexId, u32), f32)],
    right: bool,
    y: f32,
    out: &mut Vec<Draw>,
) {
    let from = out.len();
    draw_legends(canvas, legends, right, y, out);
    let near = |d: &Draw| match *d {
        Draw::Tex { x, .. } if right => x + CLEAR - canvas.w / 2.0,
        Draw::Tex { x, w, .. } => canvas.w / 2.0 - (x + w - CLEAR),
        _ => f32::INFINITY,
    };
    // Never closer than the middle: a mouth is not covered from one side to the other.
    let start = (out[from..].iter().map(near).fold(f32::INFINITY, f32::min) - 3.0).max(0.0);
    if start >= SLOT_REACH || y < canvas.h - MOUTH_H {
        return;
    }
    let [r, g, b] = crate::bitmaps::slot_bar_colour(light).map(|c| c as f32 / 255.0);
    let w = SLOT_REACH - start;
    let ground = Draw::Rect {
        x: canvas.w / 2.0 + if right { start } else { -SLOT_REACH },
        y: y + BAR_LINES,
        w,
        h: MOUTH_H - BAR_LINES,
        colour: [r, g, b, legends.iter().map(|l| l.1).fold(0.0, f32::max)],
    };
    out.insert(from, ground);
}

/// Draws one side of the footer: `legends` left to right, each with its width and its alpha,
/// parked on the left edge of the screen, or on the `right` one.
pub fn draw_legends(
    canvas: Canvas,
    legends: &[((TexId, u32), f32)],
    right: bool,
    y: f32,
    out: &mut Vec<Draw>,
) {
    let gap = PIXEL_GAP;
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
