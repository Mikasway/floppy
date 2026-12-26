//! Pixel style: the one frame every message, gauge, question and notice is read in. A dark plate,
//! a grey edge, a black outline, in squares of two pixels.

use slot_gfx::{Canvas, Draw};

use crate::hud::PLATE_H;
use crate::plate::{blit, UndoFace};
use crate::power_menu::{menu_detail_face, menu_face, DETAIL_PX, MENU_PAD, MENU_PX};
use crate::slot_chrome::{edge, recess, MOUTH_H};
use crate::{lettering, text};

const LINE: f32 = 2.0;
/// The outline and the edge, on each side.
pub const FRAME_BORDER: f32 = 2.0 * LINE;
/// From the outside of the frame to what it holds, left and right, then above and below.
pub const FRAME_SIDE: f32 = 20.0;
pub const FRAME_PAD: f32 = 16.0;
/// Kept clear between a frame and the sides of the screen.
pub const FRAME_MARGIN: f32 = 8.0;
/// The widest line a question's frame holds on the narrowest screen, 640 px: its faces are drawn
/// once, before any screen is known.
pub(crate) const LINE_ROOM: f32 = 640.0 - 2.0 * (FRAME_MARGIN + FRAME_SIDE);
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
    let w = (w + 2.0 * FRAME_SIDE).min(canvas.w - 2.0 * FRAME_MARGIN);
    let rect = (canvas.centred(w), top - FRAME_PAD, w, h + 2.0 * FRAME_PAD);
    draw_message_frame(rect, None, 1.0, out);
    top
}

/// The first line of a question or of a message over the whole screen.
pub fn message_title_face(label: &str) -> UndoFace {
    in_the_frame(label, MENU_PX, menu_face)
}

/// The smaller lines under it.
pub fn message_detail_face(label: &str) -> UndoFace {
    in_the_frame(label, DETAIL_PX, menu_detail_face)
}

/// More letters than two lines ever hold.
const LETTERS_MAX: usize = 200;

/// `label` on two lines at `px`. Longer than that, its end is cut with an ellipsis, never the
/// question mark: a network's name can be one word wider than the frame.
fn two_lines(font: &fontdue::Font, label: &str, px: f32) -> Vec<String> {
    let label = crate::i18n::tr(label);
    let set = |said: &str| lettering::fit_even(font, said, LINE_ROOM, px, px).lines;
    let letters = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
    let whole = |said: &str, lines: &[String]| {
        letters(&said.to_uppercase()) == lines.iter().map(|l| letters(l)).sum::<usize>()
    };
    let asks = if label.ends_with(" ?") { " ?" } else if label.ends_with('?') { "?" } else { "" };
    let head: Vec<char> = label[..label.len() - asks.len()].chars().take(LETTERS_MAX + 1).collect();
    if head.len() <= LETTERS_MAX {
        let lines = set(&label);
        if whole(&label, &lines) {
            return lines;
        }
    }
    let cut = |kept: usize| {
        let start: String = head[..kept].iter().collect();
        let said = format!("{}...{asks}", start.trim_end());
        let lines = set(&said);
        (whole(&said, &lines), lines)
    };
    let (mut holds, mut too_long) = (0, head.len());
    while too_long - holds > 1 {
        let middle = (holds + too_long) / 2;
        match cut(middle).0 {
            true => holds = middle,
            false => too_long = middle,
        }
    }
    cut(holds).1
}

/// `label` as `draw` sets it; in the pixel style over two lines when the frame is too narrow.
fn in_the_frame(label: &str, px: f32, draw: fn(&str) -> UndoFace) -> UndoFace {
    if !text::pixel() {
        return draw(label);
    }
    // A reason can come without an end: never drawn whole to learn that it is too wide.
    if label.chars().nth(LETTERS_MAX).is_none() {
        let whole = draw(label);
        if whole.w.saturating_sub(2 * MENU_PAD) as f32 <= LINE_ROOM {
            return whole;
        }
    }
    let Some(font) = text::label_font() else {
        return draw(label);
    };
    let lines = two_lines(font, label, px);
    let faces: Vec<UndoFace> = lines.iter().map(|l| draw(l)).collect();
    let w = faces.iter().map(|f| f.w).max().unwrap_or(0);
    let h = faces.iter().map(|f| f.h).sum::<u32>();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut top = 0;
    for f in &faces {
        blit(&mut rgba, w, &f.rgba, f.w, f.h, (w - f.w) / 2, top);
        top += f.h;
    }
    UndoFace { rgba, w, h }
}
