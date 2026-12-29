//! The header of a shelf: a frame at the top of the wall holding its name (a collection's, or
//! the shelf's in a list). Drawn once into a texture by the frontend, again when the name, the
//! type (pixel mode) or the language changes.

use crate::cart::CartFace;
use crate::draw::{Canvas, Draw, TexId};
use crate::icon::{gold_ink, heart_face, CHECK_SHADE};
use crate::lettering::{self, Size};
use crate::plate::UndoFace;
use crate::shelf::HEART_INK;
use crate::text;

/// The frame hangs from the top of the screen: what shows of it, from the top edge down. It has
/// no top side: the ground runs up off the screen.
pub const HEADER_H: u32 = 40;
/// The ground the name sits in: the frame's height less its three bottom layers.
pub(crate) const GROUND_H: u32 = HEADER_H - 3 * look::LAYER;
/// From the frame's outer edge to the name.
const HEADER_PAD: u32 = 33;
/// The heart before the name of the favorites, each of its pixels on this many, and its room.
const HEART_SCALE: u32 = 2;
const HEART_GAP: u32 = 6;
/// The letters sit this far under the middle of the ground: the heart goes with them.
const HEART_DOWN: u32 = 2;
/// The label font's capitals are 0.714 of its size: 31 px sets them 22 px tall (24 would push
/// an accent off the top edge), 17 px 12 tall, as the pixel style's smallest.
/// The pixel style's letters, the titles', largest first: capitals 20, 16, else 12 px tall.
const PIXEL_NAME_SIZES: [Size; 3] = [Size::T3X2, Size::T2X2, Size::S2X2];
/// The name's black shadow, down and right of it.
const SHADOW: i32 = 2;
/// The frame stays this far inside the canvas, both sides together.
const CANVAS_ROOM: f32 = 32.0;
const NAME_INK: [u8; 3] = [0xff, 0xff, 0xff];

/// The frame's look, outside in: every layer is a rectangle with its corners cut. One place, so
/// another look is one change here.
mod look {
    pub const CUT: u32 = 2;
    pub const LAYER: u32 = 2;
    pub const RIM: [u8; 3] = [0x00, 0x00, 0x00];
    /// The normal style's gold; the pixel style's is the finished check's.
    pub const GOLD: [u8; 3] = [0xf0, 0xc8, 0x50];
    /// The gold's lowest rows, in shade.
    pub const GOLD_SHADE_H: u32 = 4;
    pub const FILLET: [u8; 3] = [0x00, 0x00, 0x00];
    pub const GROUND: [u8; 3] = [0x1a, 0x1a, 0x1d];
}

/// The header: the frame and the name (upper case, as given: already in the player's language).
/// The name shrinks, then is cut, to keep the frame `CANVAS_ROOM` inside the canvas.
pub fn shelf_header_face(name: &str, canvas_w: f32) -> UndoFace {
    header_face(name, canvas_w, None)
}

/// The header of the favorites: their heart, then the name.
pub fn favorites_header_face(name: &str, canvas_w: f32) -> UndoFace {
    header_face(name, canvas_w, Some(heart_face(HEART_SCALE, HEART_INK)))
}

fn header_face(name: &str, canvas_w: f32, mark: Option<CartFace>) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let mark_w = mark.as_ref().map_or(0, |m| m.w + HEART_GAP);
    let layout = shown_name(font, name, canvas_w - mark_w as f32);
    // The pads run to the name's own ink.
    let set = SetName::of(font, &layout);
    let (w, h) = (2 * HEADER_PAD + mark_w + set.ink_w(), HEADER_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    frame(&mut rgba, w, h);
    if let Some(mark) = mark {
        lay(&mut rgba, w, &mark, HEADER_PAD, (GROUND_H - mark.h) / 2 + HEART_DOWN);
    }
    set.stamp(&mut rgba, w, h, (HEADER_PAD + mark_w) as i32);
    UndoFace { rgba, w, h }
}

/// `mark` over what is there, its corner at `(x, y)`.
fn lay(rgba: &mut [u8], w: u32, mark: &CartFace, x: u32, y: u32) {
    for (i, px) in mark.rgba.chunks_exact(4).enumerate() {
        let (mx, my, a) = (i as u32 % mark.w, i as u32 / mark.w, u32::from(px[3]));
        let d = (((y + my) * w + x + mx) * 4) as usize;
        for c in 0..3 {
            rgba[d + c] = ((u32::from(px[c]) * a + u32::from(rgba[d + c]) * (255 - a)) / 255) as u8;
        }
    }
}

/// The name as set on a canvas `canvas_w` wide. The one place both the face and
/// [`shelf_header_name`] take the name from.
fn shown_name(font: &fontdue::Font, name: &str, canvas_w: f32) -> text::Layout {
    name_layout(font, name, (canvas_w - CANVAS_ROOM - (2 * HEADER_PAD) as f32).max(1.0))
}

/// The name as the header shows it on a canvas `canvas_w` wide: whole, else cut with an ellipsis.
pub fn shelf_header_name(name: &str, canvas_w: f32) -> String {
    let Some(font) = text::label_font() else {
        return String::new();
    };
    shown_name(font, name, canvas_w).lines.into_iter().next().unwrap_or_default()
}

/// The name on one line: in pixel mode at the largest of its whole sizes that fits; in the
/// label font shrunk as far as it must. Still too long at the smallest size, it is cut and ends
/// in an ellipsis: never wider than `room`.
fn name_layout(_font: &fontdue::Font, name: &str, room: f32) -> text::Layout {
    let upper = name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    let wide = |size: Size, line: &str| lettering::advance_px(size, line) as f32;
    let [.., least] = PIXEL_NAME_SIZES;
    let size = PIXEL_NAME_SIZES.into_iter().find(|s| wide(*s, &upper) <= room).unwrap_or(least);
    let shown = cut_to(&upper, room, |line| wide(size, line));
    lettering::fit_verbatim_at(&shown, f32::INFINITY, size)
}

/// `line` as it is when it fits `room`, else as many of its letters as fit with an ellipsis.
pub(crate) fn cut_to(line: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    if width(line) <= room {
        return line.to_string();
    }
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len())
        .rev()
        .map(|n| format!("{}\u{2026}", chars[..n].iter().collect::<String>().trim_end()))
        .find(|cut| width(cut) <= room)
        .unwrap_or_default()
}

/// The frame, outside in: rim, gold (its lowest rows in shade), fillet, ground. Each layer is
/// drawn whole as if the frame went on above the top edge, which cuts its top side and top
/// corners off: only the sides and the bottom show, its bottom corners cut.
pub(crate) fn frame(rgba: &mut [u8], w: u32, h: u32) {
    use look::*;
    let (w, h) = (w as i32, h as i32);
    let (cut, l, shade) = (CUT as i32, LAYER as i32, GOLD_SHADE_H as i32);
    // Where the frame would start above the screen (far enough that even the ground's cut
    // corners are off it), and its whole height.
    let top = -3 * l - cut;
    let whole = h - top;
    let mut cut_rect = |x: i32, y: i32, rw: i32, rh: i32, c: [u8; 3]| {
        fill(rgba, w, h, x + cut, y, rw - 2 * cut, rh, c);
        fill(rgba, w, h, x, y + cut, rw, rh - 2 * cut, c);
    };
    cut_rect(0, top, w, whole, RIM);
    let gold_shade = CHECK_SHADE;
    cut_rect(l, top + l, w - 2 * l, whole - 2 * l, gold_ink(GOLD));
    cut_rect(l, h - l - shade, w - 2 * l, shade, gold_shade);
    cut_rect(2 * l, top + 2 * l, w - 4 * l, whole - 4 * l, FILLET);
    cut_rect(3 * l, top + 3 * l, w - 6 * l, whole - 6 * l, GROUND);
}

/// A rectangle of `c`, what of it is inside the face.
#[allow(clippy::too_many_arguments)]
fn fill(rgba: &mut [u8], w: i32, h: i32, x: i32, y: i32, rw: i32, rh: i32, c: [u8; 3]) {
    for yy in y.max(0)..(y + rh).min(h) {
        for xx in x.max(0)..(x + rw).min(w) {
            let i = ((yy * w + xx) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 0xff]);
        }
    }
}

/// The name is set in a strip this tall first, so nothing of it (an accent) is clipped before
/// it is placed.
const SET_H: u32 = 96;

/// The name set once, ready to go into the frame.
enum SetName<'a> {
    /// The titles' letters, drawn straight into the ground.
    Lettered(&'a text::Layout, Size),
    Soft(SoftName),
}

impl SetName<'_> {
    fn of<'a>(font: &fontdue::Font, layout: &'a text::Layout) -> SetName<'a> {
        match layout.lettering {
            Some(size) => SetName::Lettered(layout, size),
            None => SetName::Soft(SoftName::of(font, layout)),
        }
    }

    fn ink_w(&self) -> u32 {
        match self {
            SetName::Lettered(layout, size) => {
                layout.lines.first().map_or(0, |line| lettering::advance_px(*size, line))
            }
            SetName::Soft(name) => name.ink_w,
        }
    }

    /// The name, its ink from `x`, over its black shadow.
    fn stamp(&self, rgba: &mut [u8], w: u32, h: u32, x: i32) {
        match self {
            // As a face as tall as the ground: the accents are kept inside it.
            SetName::Lettered(layout, size) => {
                lettering::draw(rgba, w, GROUND_H, layout, *size, NAME_INK, Some(x as f32))
            }
            SetName::Soft(name) => name.stamp(rgba, w, h, x),
        }
    }
}

/// The normal style's name in a strip `SET_H` tall: its coverage, where its ink starts and how
/// wide it is, and how far down it goes for its capitals to sit in the middle of the ground
/// (placed by a capital H's ink, so an accent above a letter does not push the name down).
struct SoftName {
    cov: Vec<u8>,
    cov_w: u32,
    ink_x: i32,
    ink_w: u32,
    shift: i32,
}

impl SoftName {
    fn of(font: &fontdue::Font, layout: &text::Layout) -> SoftName {
        let line = layout.lines.first().map_or("", String::as_str);
        // Room around the line for a letter reaching out of its advance.
        let margin = layout.px.ceil() as u32;
        let cov_w = text::line_width(font, line, layout.px, layout.tracking).ceil() as u32 + 2 * margin;
        let cov = text::coverage_left(cov_w, SET_H, layout, margin as f32);
        let column = |x: u32| (0..SET_H).any(|y| cov[(y * cov_w + x) as usize] > 0);
        let (ink_x, ink_w) = match ((0..cov_w).find(|x| column(*x)), (0..cov_w).rev().find(|x| column(*x))) {
            (Some(a), Some(b)) => (a as i32, b - a + 1),
            _ => (0, 0),
        };
        let cap = text::Layout {
            lines: vec!["H".into()],
            px: layout.px,
            tracking: layout.tracking,
            lettering: None,
        };
        let rows = text::coverage_left(cov_w, SET_H, &cap, 0.0);
        // A row half inked or more: where the eye puts the edge of a soft letter.
        let inked = |y: &u32| (0..cov_w).any(|x| rows[(*y * cov_w + x) as usize] >= 128);
        let shift = match ((0..SET_H).find(inked), (0..SET_H).rev().find(inked)) {
            (Some(t), Some(b)) => (GROUND_H as i32 - (b - t + 1) as i32) / 2 - t as i32,
            _ => 0,
        };
        SoftName {
            cov,
            cov_w,
            ink_x,
            ink_w,
            shift,
        }
    }

    /// The name, its ink from `x`, over its black shadow.
    fn stamp(&self, rgba: &mut [u8], w: u32, h: u32, x: i32) {
        let dx = x - self.ink_x;
        self.put(rgba, w, h, (dx + SHADOW, self.shift + SHADOW), [0, 0, 0]);
        self.put(rgba, w, h, (dx, self.shift), NAME_INK);
    }

    /// The coverage moved by `(dx, dy)`, in `ink`, over what is there.
    fn put(&self, rgba: &mut [u8], w: u32, h: u32, (dx, dy): (i32, i32), ink: [u8; 3]) {
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (fx, fy) = (x - dx, y - dy);
                if fx < 0 || fy < 0 || fx >= self.cov_w as i32 || fy >= SET_H as i32 {
                    continue;
                }
                let a = self.cov[(fy as u32 * self.cov_w + fx as u32) as usize] as u32;
                if a == 0 {
                    continue;
                }
                let d = ((y as u32 * w + x as u32) * 4) as usize;
                for c in 0..3 {
                    rgba[d + c] = ((ink[c] as u32 * a + rgba[d + c] as u32 * (255 - a)) / 255) as u8;
                }
            }
        }
    }
}

/// The least room between the header and the trophy counter at the top right.
const COUNTER_GAP: f32 = 6.0;

/// The width to set the header for on a canvas `canvas_w` wide: the canvas', or, with the
/// trophy counter shown (`counter`: how far in from the right edge it reaches), less what keeps
/// the centred header clear of it on both sides. A long name is then
/// cut, never covered.
pub fn shelf_header_room(canvas_w: f32, counter: Option<f32>) -> f32 {
    counter.map_or(canvas_w, |taken| {
        (canvas_w - 2.0 * (taken + COUNTER_GAP) + CANVAS_ROOM).min(canvas_w)
    })
}

/// Where the header goes: centred, hanging from the top edge.
pub fn shelf_header_rect(canvas: Canvas, w: u32, h: u32) -> [f32; 4] {
    [canvas.centred(w as f32).round(), 0.0, w as f32, h as f32]
}

/// `alpha` dims it with the row (under the core picker).
pub fn draw_shelf_header(
    canvas: Canvas,
    face: Option<(TexId, u32, u32)>,
    alpha: f32,
    out: &mut Vec<Draw>,
) {
    let Some((tex, w, h)) = face else {
        return;
    };
    let [x, y, w, h] = shelf_header_rect(canvas, w, h);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: alpha.clamp(0.0, 1.0),
    });
}
