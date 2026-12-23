//! Pixel style: the one frame every message, gauge, question and notice is read in. A dark plate,
//! a grey edge, a black outline, in squares of two pixels.

use slot_gfx::{Canvas, Draw};

use crate::hud::PLATE_H;
use crate::slot_chrome::{edge, recess, MOUTH_H};

const LINE: f32 = 2.0;
/// The outline and the edge, on each side.
pub const FRAME_BORDER: f32 = 2.0 * LINE;
/// From the outside of the frame to what it holds, left and right, then above and below.
pub const FRAME_SIDE: f32 = 20.0;
pub const FRAME_PAD: f32 = 16.0;
/// Where the frame of a toast or a gauge starts, and how tall it is on one line.
pub const TOP_FRAME_Y: f32 = 6.0;
pub const TOP_FRAME_H: f32 = PLATE_H + FRAME_BORDER;

/// The frame over `rect`, its outside. `fill` is the plate's own dark unless given. No piece
/// covers another, so it fades as one.
pub fn draw_message_frame(
    (x, y, w, h): (f32, f32, f32, f32),
    fill: Option<[f32; 4]>,
    alpha: f32,
    out: &mut Vec<Draw>,
) {
    let (x, y, w, h) = (x.round(), y.round(), w.round(), h.round());
    for (i, colour) in [[0.0, 0.0, 0.0, 1.0], edge()].into_iter().enumerate() {
        let d = i as f32 * LINE;
        ring((x + d, y + d, w - 2.0 * d, h - 2.0 * d), faded(colour, alpha), out);
    }
    let b = FRAME_BORDER;
    let colour = faded(fill.unwrap_or_else(recess), alpha);
    out.push(Draw::Rect { x: x + b, y: y + b, w: w - 2.0 * b, h: h - 2.0 * b, colour });
}

fn ring((x, y, w, h): (f32, f32, f32, f32), colour: [f32; 4], out: &mut Vec<Draw>) {
    for (x, y, w, h) in [
        (x, y, w, LINE),
        (x, y + h - LINE, w, LINE),
        (x, y + LINE, LINE, h - 2.0 * LINE),
        (x + w - LINE, y + LINE, LINE, h - 2.0 * LINE),
    ] {
        out.push(Draw::Rect { x, y, w, h, colour });
    }
}

fn faded([r, g, b, a]: [f32; 4], alpha: f32) -> [f32; 4] {
    [r, g, b, a * alpha]
}

/// The frame around a block of `w` by `h` in the middle of the screen, above the slot bar. The
/// block's own top comes back.
pub fn draw_middle_frame(canvas: Canvas, w: f32, h: f32, out: &mut Vec<Draw>) -> f32 {
    let top = ((canvas.h - MOUTH_H - h) / 2.0).round();
    let w = w + 2.0 * FRAME_SIDE;
    let rect = (canvas.centred(w), top - FRAME_PAD, w, h + 2.0 * FRAME_PAD);
    draw_message_frame(rect, None, 1.0, out);
    top
}
