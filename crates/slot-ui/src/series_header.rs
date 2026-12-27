//! The header of an automatic collection's shelf (a series, or Finished): a frame at the top of
//! the wall holding the series' emblem, when it has one, and the shelf's name. Drawn once into a
//! texture by the frontend, again when the name, the type (pixel mode) or the language changes.

use crate::draw::{Canvas, Draw, TexId};
use crate::icon::{gold_ink, CHECK_SHADE};
use crate::lettering::{self, Size};
use crate::plate::UndoFace;
use crate::series_short::short_names;
use crate::text;

/// The frame hangs from the top of the screen: what shows of it, from the top edge down. It has
/// no top side: the ground runs up off the screen.
pub const HEADER_H: u32 = 40;
/// The ground the emblem and the name sit in: the frame's height less its three bottom layers.
pub(crate) const GROUND_H: u32 = HEADER_H - 3 * look::LAYER;
/// From the frame's outer edge to the emblem (or the name), and from the emblem to the name.
const HEADER_PAD: u32 = 33;
const EMBLEM_GAP: u32 = 14;
/// The label font's capitals are 0.714 of its size: 31 px sets them 22 px tall (24 would push
/// an accent off the top edge), 17 px 12 tall, as the pixel style's smallest.
const NAME_PX: f32 = 31.0;
const NAME_MIN_PX: f32 = 17.0;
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

/// The emblem at its own size, never scaled: RGBA, width, height. Finished's check in the gold
/// of a finished game's check, on its grid of 2-pixel squares.
pub fn emblem_pixels(emblem: Emblem) -> Option<(Vec<u8>, u32, u32)> {
    let (mut rgba, w, h) = crate::decode_png_bytes(emblem_png(emblem))?;
    if emblem == Emblem::Finished {
        crate::icon::gild(&mut rgba, w, h, 2);
    }
    Some((rgba, w, h))
}

/// The header: the frame, the emblem on the left, the name (upper case, as given: already in
/// the player's language). The name shrinks, then gives way to a short one, to keep the frame
/// `CANVAS_ROOM` inside the canvas.
pub fn series_header_face(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> UndoFace {
    let emblem = emblem.and_then(emblem_pixels);
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let (layout, lead) = shown_name(font, name, emblem.as_ref().map(|e| e.1), canvas_w);
    // The pads run to the name's own ink, so emblem and name sit in the middle of the ground.
    let set = SetName::of(font, &layout);
    let (w, h) = (lead + set.ink_w() + HEADER_PAD, HEADER_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    frame(&mut rgba, w, h);
    if let Some((px, pw, ph)) = &emblem {
        let y = set.middle().saturating_sub(*ph / 2);
        put(&mut rgba, w, px, *pw, *ph, HEADER_PAD, y);
    }
    set.stamp(&mut rgba, w, h, lead as i32);
    UndoFace { rgba, w, h }
}

/// The name as set on a canvas `canvas_w` wide (or the series' short name, when the whole one
/// would be cut), after an emblem `emblem_w` wide if there is one, and where it starts (`lead`:
/// the pad, and the emblem and its gap). The one place both the face and [`series_header_name`]
/// take the name from.
fn shown_name(
    font: &fontdue::Font,
    name: &str,
    emblem_w: Option<u32>,
    canvas_w: f32,
) -> (text::Layout, u32) {
    let lead = HEADER_PAD + emblem_w.map_or(0, |w| w + EMBLEM_GAP);
    let room = (canvas_w - CANVAS_ROOM - (lead + HEADER_PAD) as f32).max(1.0);
    let whole = name_layout(font, name, room);
    if !is_cut(&whole) {
        return (whole, lead);
    }
    let mut short = short_names(name).iter().map(|s| name_layout(font, s, room));
    (short.find(|l| !is_cut(l)).unwrap_or(whole), lead)
}

fn is_cut(layout: &text::Layout) -> bool {
    layout.lines.first().is_none_or(|line| line.ends_with('\u{2026}'))
}

/// The name as the header shows it on a canvas `canvas_w` wide: whole, else its short name, else
/// cut with an ellipsis (a name with no short one that fits).
pub fn series_header_name(name: &str, emblem: Option<Emblem>, canvas_w: f32) -> String {
    let Some(font) = text::label_font() else {
        return String::new();
    };
    let emblem_w = emblem.and_then(emblem_pixels).map(|e| e.1);
    let (layout, _) = shown_name(font, name, emblem_w, canvas_w);
    layout.lines.into_iter().next().unwrap_or_default()
}

/// The name on one line: in pixel mode at the largest of its whole sizes that fits; in the
/// label font shrunk as far as it must. Still too long at the smallest size, it is cut and ends
/// in an ellipsis: never wider than `room`.
fn name_layout(font: &fontdue::Font, name: &str, room: f32) -> text::Layout {
    let upper = name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    if text::pixel() {
        let wide = |size: Size, line: &str| lettering::advance_px(size, line) as f32;
        let [.., least] = PIXEL_NAME_SIZES;
        let size = PIXEL_NAME_SIZES.into_iter().find(|s| wide(*s, &upper) <= room).unwrap_or(least);
        let shown = cut_to(&upper, room, |line| wide(size, line));
        return lettering::fit_verbatim_at(&shown, f32::INFINITY, size);
    }
    let layout = text::fit_verbatim(font, name, room, 1, NAME_PX, NAME_MIN_PX);
    if layout.lines.first() == Some(&upper) {
        return layout;
    }
    let (px, tracking) = (NAME_MIN_PX, text::tracking_for(NAME_MIN_PX));
    text::Layout {
        lines: vec![cut_to(&upper, room, |line| text::line_width(font, line, px, tracking))],
        px,
        tracking,
        lettering: None,
    }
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
    let gold_shade = if text::pixel() { CHECK_SHADE } else { GOLD_SHADE };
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

    /// The row the capitals' middle is on, the emblem's too.
    fn middle(&self) -> u32 {
        match self {
            SetName::Lettered(_, size) => lettering::cap_centre(*size, GROUND_H) as u32,
            SetName::Soft(_) => GROUND_H / 2,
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
/// the centred header clear of it on both sides. A long name is then said
/// short, never covered.
pub fn series_header_room(canvas_w: f32, counter: Option<f32>) -> f32 {
    counter.map_or(canvas_w, |taken| {
        (canvas_w - 2.0 * (taken + COUNTER_GAP) + CANVAS_ROOM).min(canvas_w)
    })
}

/// Where the header goes: centred, hanging from the top edge.
pub fn series_header_rect(canvas: Canvas, w: u32, h: u32) -> [f32; 4] {
    [canvas.centred(w as f32).round(), 0.0, w as f32, h as f32]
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
