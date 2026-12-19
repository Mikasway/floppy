//! The header of an automatic collection's shelf (a series, or Finished): a frame at the top of
//! the wall holding the series' emblem, when it has one, and the shelf's name. Drawn once into a
//! texture by the frontend, again when the name, the type (pixel mode) or the language changes.

use crate::draw::{Canvas, Draw, TexId};
use crate::plate::UndoFace;
use crate::text;

/// The frame's height, its black rim included, and its middle, from the top of the canvas.
pub const HEADER_H: u32 = 60;
const HEADER_MID_Y: f32 = 46.0;
/// From the frame's outer edge to the emblem (or the name), and from the emblem to the name.
const HEADER_PAD: u32 = 30;
const EMBLEM_GAP: u32 = 14;
/// The label font's capitals are 0.714 of its size: 34 px sets them 24 px tall, 20 px 14 tall.
const NAME_PX: f32 = 34.0;
const NAME_MIN_PX: f32 = 20.0;
/// The pixel font only at whole multiples of its own pixel size, so every edge stays hard:
/// twice (capitals 20 px tall), else once.
const PIXEL_NAME_PX: f32 = 2.0 * text::PIXEL_EM;
const PIXEL_NAME_MIN_PX: f32 = text::PIXEL_EM;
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
    pub const GOLD: [u8; 3] = [0xf0, 0xc8, 0x50];
    /// The gold's lowest rows, in shade.
    pub const GOLD_SHADE: [u8; 3] = [0xb0, 0x7a, 0x20];
    pub const GOLD_SHADE_H: u32 = 4;
    pub const FILLET: [u8; 3] = [0x00, 0x00, 0x00];
    pub const GROUND: [u8; 3] = [0x1a, 0x1a, 0x1d];
}

/// A series' emblem, or Finished's.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Emblem {
    FinalFantasy,
    Castlevania,
    Zelda,
    Mario,
    Pokemon,
    MegaMan,
    Finished,
}

/// The series with an emblem, by the name `series.txt` gives them.
const SERIES_EMBLEMS: [(&str, Emblem); 6] = [
    ("Final Fantasy", Emblem::FinalFantasy),
    ("Castlevania", Emblem::Castlevania),
    ("The Legend of Zelda", Emblem::Zelda),
    ("Mario", Emblem::Mario),
    ("Pokémon", Emblem::Pokemon),
    ("Mega Man", Emblem::MegaMan),
];

pub fn series_emblem(series: &str) -> Option<Emblem> {
    SERIES_EMBLEMS
        .iter()
        .find(|(name, _)| *name == series)
        .map(|(_, e)| *e)
}

fn emblem_png(emblem: Emblem) -> &'static [u8] {
    match emblem {
        Emblem::FinalFantasy => include_bytes!("../../../assets/series/final-fantasy.png"),
        Emblem::Castlevania => include_bytes!("../../../assets/series/castlevania.png"),
        Emblem::Zelda => include_bytes!("../../../assets/series/the-legend-of-zelda.png"),
        Emblem::Mario => include_bytes!("../../../assets/series/mario.png"),
        Emblem::Pokemon => include_bytes!("../../../assets/series/pokemon.png"),
        Emblem::MegaMan => include_bytes!("../../../assets/series/mega-man.png"),
        Emblem::Finished => include_bytes!("../../../assets/series/finished.png"),
    }
}

/// The emblem at its own size, never scaled: RGBA, width, height.
pub fn emblem_pixels(emblem: Emblem) -> Option<(Vec<u8>, u32, u32)> {
    crate::decode_png_bytes(emblem_png(emblem))
}

/// The header: the frame, the emblem on the left, the name (upper case, as given: already in
/// the player's language). The name shrinks to keep the frame `CANVAS_ROOM` inside the canvas.
pub fn series_header_face(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> UndoFace {
    let emblem = emblem.and_then(emblem_pixels);
    let ew = emblem.as_ref().map_or(0, |(_, w, _)| *w);
    let lead = HEADER_PAD + emblem.as_ref().map_or(0, |_| ew + EMBLEM_GAP);
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = name_layout(font, name, name_room(lead, canvas_w));
    let line = layout.lines.first().map_or("", String::as_str);
    let tw = text::line_width(font, line, layout.px, layout.tracking).ceil() as u32;
    let (w, h) = (lead + tw + HEADER_PAD, HEADER_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    frame(&mut rgba, w, h);
    if let Some((px, pw, ph)) = &emblem {
        put(&mut rgba, w, px, *pw, *ph, HEADER_PAD, (h - ph) / 2);
    }
    name_ink(&mut rgba, w, h, &layout, lead as f32);
    UndoFace { rgba, w, h }
}

/// The room the name has on a canvas `canvas_w` wide, after `lead` (the pad and the emblem).
fn name_room(lead: u32, canvas_w: f32) -> f32 {
    (canvas_w - CANVAS_ROOM - (lead + HEADER_PAD) as f32).max(1.0)
}

/// The name as the header shows it on a canvas `canvas_w` wide: whole, or cut with an ellipsis.
pub fn series_header_name(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> String {
    let Some(font) = text::label_font() else {
        return String::new();
    };
    let ew = emblem.and_then(emblem_pixels).map_or(0, |(_, w, _)| w + EMBLEM_GAP);
    let layout = name_layout(font, name, name_room(HEADER_PAD + ew, canvas_w));
    layout.lines.into_iter().next().unwrap_or_default()
}

/// The name on one line: in pixel mode at twice the font's pixel size, or once when that does
/// not fit (never a size in between); in the label font shrunk as far as it must. Still too
/// long at the smallest size, it is cut and ends in an ellipsis: never wider than `room`.
fn name_layout(font: &fontdue::Font, name: &str, room: f32) -> text::Layout {
    let upper = name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    let (px, tracking) = if text::pixel() {
        // Two of the font's pixels between letters, on its grid.
        let tracking = |px: f32| 2.0 * px / text::PIXEL_EM;
        let px = match text::line_width(font, &upper, PIXEL_NAME_PX, tracking(PIXEL_NAME_PX)) <= room {
            true => PIXEL_NAME_PX,
            false => PIXEL_NAME_MIN_PX,
        };
        (px, tracking(px))
    } else {
        let layout = text::fit_verbatim(font, name, room, 1, NAME_PX, NAME_MIN_PX);
        if layout.lines.first() == Some(&upper) {
            return layout;
        }
        (NAME_MIN_PX, text::tracking_for(NAME_MIN_PX))
    };
    text::Layout {
        lines: vec![cut_to(font, &upper, px, tracking, room)],
        px,
        tracking,
    }
}

/// `line` as it is when it fits `room`, else as many of its letters as fit with an ellipsis.
fn cut_to(font: &fontdue::Font, line: &str, px: f32, tracking: f32, room: f32) -> String {
    if text::line_width(font, line, px, tracking) <= room {
        return line.to_string();
    }
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len())
        .rev()
        .map(|n| format!("{}\u{2026}", chars[..n].iter().collect::<String>().trim_end()))
        .find(|cut| text::line_width(font, cut, px, tracking) <= room)
        .unwrap_or_default()
}

/// The frame, outside in: rim, gold (its lowest rows in shade), fillet, ground.
fn frame(rgba: &mut [u8], w: u32, h: u32) {
    use look::*;
    let mut cut_rect = |x: u32, y: u32, rw: u32, rh: u32, c: [u8; 3]| {
        fill(rgba, w, x + CUT, y, rw - 2 * CUT, rh, c);
        fill(rgba, w, x, y + CUT, rw, rh - 2 * CUT, c);
    };
    let l = LAYER;
    cut_rect(0, 0, w, h, RIM);
    cut_rect(l, l, w - 2 * l, h - 2 * l, GOLD);
    cut_rect(l, h - l - GOLD_SHADE_H, w - 2 * l, GOLD_SHADE_H, GOLD_SHADE);
    cut_rect(2 * l, 2 * l, w - 4 * l, h - 4 * l, FILLET);
    cut_rect(3 * l, 3 * l, w - 6 * l, h - 6 * l, GROUND);
}

fn fill(rgba: &mut [u8], w: u32, x: u32, y: u32, rw: u32, rh: u32, c: [u8; 3]) {
    for yy in y..y + rh {
        for xx in x..x + rw {
            let i = ((yy * w + xx) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 0xff]);
        }
    }
}

/// The emblem over the ground, by its own alpha.
fn put(rgba: &mut [u8], w: u32, src: &[u8], sw: u32, sh: u32, x: u32, y: u32) {
    for yy in 0..sh {
        for xx in 0..sw {
            let s = ((yy * sw + xx) * 4) as usize;
            let d = (((y + yy) * w + x + xx) * 4) as usize;
            let a = src[s + 3] as u32;
            for c in 0..3 {
                rgba[d + c] = ((src[s + c] as u32 * a + rgba[d + c] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The name from `pen`, its capitals in the frame's middle: placed by a capital H's ink, so an
/// accent above a letter does not push the name down.
fn name_ink(rgba: &mut [u8], w: u32, h: u32, layout: &text::Layout, pen: f32) {
    let cap = text::Layout {
        lines: vec!["H".into()],
        px: layout.px,
        tracking: layout.tracking,
    };
    let rows = text::coverage_left(w, h, &cap, 0.0);
    let inked = |y: &u32| rows[(*y * w) as usize..((*y + 1) * w) as usize].iter().any(|a| *a > 0);
    let (top, bottom) = match ((0..h).find(inked), (0..h).rev().find(inked)) {
        (Some(t), Some(b)) => (t as i32, b as i32 + 1),
        _ => (0, h as i32),
    };
    let shift = (h as i32 - (bottom - top)) / 2 - top;
    let cov = text::coverage_left(w, h, layout, pen);
    stamp(rgba, w, h, &cov, (SHADOW, shift + SHADOW), [0, 0, 0]);
    stamp(rgba, w, h, &cov, (0, shift), NAME_INK);
}

/// `cov` moved by `(dx, dy)`, in `ink`, over what is there.
fn stamp(rgba: &mut [u8], w: u32, h: u32, cov: &[u8], (dx, dy): (i32, i32), ink: [u8; 3]) {
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let (fx, fy) = (x - dx, y - dy);
            if fx < 0 || fy < 0 || fx >= w as i32 || fy >= h as i32 {
                continue;
            }
            let a = cov[(fy as u32 * w + fx as u32) as usize] as u32;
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

/// Where the header goes: centred, its middle `HEADER_MID_Y` from the top.
pub fn series_header_rect(canvas: Canvas, w: u32, h: u32) -> [f32; 4] {
    let (w, h) = (w as f32, h as f32);
    [
        canvas.centred(w).round(),
        (HEADER_MID_Y - h / 2.0).round(),
        w,
        h,
    ]
}

/// `alpha` dims it with the row (under the core picker).
pub fn draw_series_header(
    canvas: Canvas,
    face: Option<(TexId, u32, u32)>,
    alpha: f32,
    out: &mut Vec<Draw>,
) {
    let Some((tex, w, h)) = face else {
        return;
    };
    let [x, y, w, h] = series_header_rect(canvas, w, h);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: alpha.clamp(0.0, 1.0),
    });
}
