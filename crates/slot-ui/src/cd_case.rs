//! A PC, PlayStation or Dreamcast game's CD case: what it looks like, shut and open, and how it
//! opens, lets its CD slide into the slot and shuts again. One case, its spine of each console's
//! colour. All drawn here, at one pixel for one of the 480-line screen.

use std::sync::OnceLock;

use slot_gfx::{Canvas, Draw, TexId};
use slot_store::{Cart, Platform};

use crate::art;
use crate::cart::{label_colour, label_text, CartFace};
use crate::lanczos::{cover_lanczos, cover_lanczos_within};
use crate::shelf_size::foot_y;
use crate::slot_chrome::{band_y, ease, seated_rect, travel, SlotChrome};
use crate::text;

pub const CASE_W: u32 = 212;
pub const CASE_H: u32 = 196;
/// A PC game's picture on the front, whole: 4:3.
pub const CASE_WELL: (u32, u32, u32, u32) = (SLEEVE_X, SLEEVE_Y, SLEEVE, 141);
const SLEEVE_X: u32 = 20;
const SLEEVE_Y: u32 = 4;
const SLEEVE: u32 = 188;
/// The side of a disc console's picture on the front: a square, the whole sleeve.
pub const FRONT: u32 = SLEEVE;
pub const CD: u32 = 180;

/// Where the lid turns: left of it is the spine, the same one shut and open.
const HINGE: u32 = 17;
const LID_W: u32 = CASE_W - HINGE;

/// How long the case takes to put its CD in the slot, and to take it back.
pub const CASE_INSERT_S: f32 = 1.75;
pub const CASE_EJECT_S: f32 = 1.7;
/// The seat at which the CD is home: the case shuts after it.
pub const CASE_CD_HOME: f32 = 1.4 / CASE_INSERT_S;

/// What tells a console's case from another's.
struct Skin {
    frame: [u8; 3],
    edge: [u8; 3],
    spine: [u8; 3],
    ridge: [u8; 3],
    /// The open case's rim.
    tray: [u8; 3],
    format: &'static str,
    spine_name: Option<&'static str>,
    matte_spine: bool,
}

const PC: Skin = Skin {
    frame: [196, 204, 214],
    edge: [92, 100, 112],
    spine: [26, 28, 34],
    ridge: [52, 56, 64],
    tray: [58, 62, 70],
    format: "PC CD-ROM",
    spine_name: None,
    matte_spine: false,
};
/// A game for a computer that never was: the PC's case, under its own name.
const TIC80: Skin = Skin { format: "TIC-80", ..PC };
const PS1: Skin = Skin {
    frame: [196, 204, 214],
    edge: [70, 76, 86],
    spine: [18, 18, 20],
    ridge: [44, 44, 50],
    tray: [18, 18, 20],
    format: "PLAYSTATION",
    spine_name: Some("PlayStation"),
    matte_spine: true,
};
const DC: Skin = Skin {
    frame: [206, 216, 228],
    edge: [74, 92, 118],
    spine: [28, 92, 176],
    ridge: [70, 138, 214],
    tray: [28, 92, 176],
    format: "DREAMCAST",
    spine_name: Some("Dreamcast"),
    matte_spine: false,
};

fn skin(platform: Platform) -> &'static Skin {
    match platform {
        Platform::Ps1 => &PS1,
        Platform::Dc => &DC,
        Platform::Tic80 => &TIC80,
        _ => &PC,
    }
}

/// Whether the console's games come in the CD case.
pub fn in_case(platform: Platform) -> bool {
    matches!(platform, Platform::Port | Platform::Tic80) || disc_case(platform)
}

/// Whether they do and have a picture for the case and another for the disc: a PC game has one
/// for both.
pub fn disc_case(platform: Platform) -> bool {
    matches!(platform, Platform::Ps1 | Platform::Dc)
}

const SLEEVE_INK: [u8; 3] = [20, 24, 34];
const WHITE: [u8; 3] = [240, 240, 240];

/// What the case holds, side by side in one texture with room between: the tray with the spine,
/// the lid's back, the CD and its shadow.
const TRAY_AT: (u32, u32) = (0, 0);
const BACK_AT: (u32, u32) = (CASE_W + 2, 0);
const CD_AT: (u32, u32) = (0, CASE_H + 2);
const SHADOW_AT: (u32, u32) = (CD + 2, CASE_H + 2);
/// How far the shadow's blur reaches past the CD.
const BLUR: u32 = 12;
const SHADOW: u32 = CD + 2 * BLUR;
/// Both shadows are kept at half their size: the blur hides it.
const HALF_SHADOW: u32 = SHADOW / 2;
const SHADOW_ALPHA: f32 = 110.0;
/// How far the case's shadow is drawn past the case, on each side.
const CASE_BLUR: u32 = 10;
const CASE_SHADOW: (u32, u32) = (CASE_W / 2 + CASE_BLUR, CASE_H / 2 + CASE_BLUR);
const INSIDE_W: u32 = BACK_AT.0 + LID_W;
const INSIDE_H: u32 = CD_AT.1 + CD;

fn sheet(w: u32, h: u32) -> CartFace {
    CartFace {
        rgba: vec![0; (w * h * 4) as usize],
        w,
        h,
    }
}

/// `colour` over the pixel, `cover` of it (0..1); an opaque pixel stays opaque.
fn over(face: &mut CartFace, x: u32, y: u32, colour: [u8; 3], cover: f32) {
    let i = ((y * face.w + x) * 4) as usize;
    for (px, c) in face.rgba[i..i + 3].iter_mut().zip(colour) {
        let under = *px as f32;
        *px = (under + (c as f32 - under) * cover).round() as u8;
    }
}

fn rect(face: &mut CartFace, (x, y, w, h): (u32, u32, u32, u32), colour: [u8; 3]) {
    for py in y..y + h {
        for px in x..x + w {
            let i = ((py * face.w + px) * 4) as usize;
            face.rgba[i..i + 3].copy_from_slice(&colour);
            face.rgba[i + 3] = 255;
        }
    }
}

fn round(face: &mut CartFace, r: f32, colour: [u8; 3]) {
    let (cx, cy) = (114.0, CASE_H as f32 / 2.0);
    for y in 0..CASE_H {
        for x in 0..CASE_W {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            over(face, x, y, colour, (r - d + 0.5).clamp(0.0, 1.0));
        }
    }
}

/// The case's outline, its corners rounded, filled and edged.
fn plastic(fill: [u8; 3], rim: [u8; 3]) -> CartFace {
    const R: f32 = 4.0;
    let mut face = sheet(CASE_W, CASE_H);
    rect(&mut face, (0, 0, CASE_W, CASE_H), rim);
    for y in 0..CASE_H {
        for x in 0..CASE_W {
            let past = |p: u32, n: u32| {
                let p = p as f32 + 0.5;
                (R - p).max(p - (n as f32 - R)).max(0.0)
            };
            let d = past(x, CASE_W).hypot(past(y, CASE_H));
            let edge = x.min(y).min(CASE_W - 1 - x).min(CASE_H - 1 - y) == 0;
            if !edge {
                over(&mut face, x, y, fill, (R - 1.0 - d + 0.5).clamp(0.0, 1.0));
            }
            let i = ((y * CASE_W + x) * 4 + 3) as usize;
            face.rgba[i] = ((R - d + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    face
}

/// Letters with their ink centred in the box.
fn letters(
    face: &mut CartFace,
    (x, y, w, h): (u32, u32, u32, u32),
    layout: &text::Layout,
    colour: [u8; 3],
) {
    let cover = text::coverage(w, h, layout);
    let inked = |i: &usize| cover[*i] > 0;
    let all = || (0..cover.len()).filter(inked);
    let (Some(top), Some(bottom)) = (all().next(), all().next_back()) else {
        return;
    };
    let (top, bottom) = (top as u32 / w, bottom as u32 / w);
    let start = y + (h - (bottom + 1 - top)) / 2;
    for i in all() {
        let (cx, cy) = (i as u32 % w, i as u32 / w);
        over(
            face,
            x + cx,
            start + cy - top,
            colour,
            cover[i] as f32 / 255.0,
        );
    }
}

/// The game's title as big as the box takes it, ended with "…" where the box is full. The pixel
/// font keeps to its own whole sizes.
fn title_in(
    title: &str,
    (_, _, w, h): (u32, u32, u32, u32),
    lines: usize,
    _max_px: f32,
) -> Option<text::Layout> {
    let font = text::label_font()?;
    let w = w as f32;
    let fit = |max, min| text::fit_box(font, title, w, h as f32, lines, max, min);
    let big = 2.0 * text::PIXEL_EM;
    let mut layout = Some(fit(big, big - 1.0))
        .filter(|l| l.px == big)
        .unwrap_or_else(|| fit(text::PIXEL_EM, text::PIXEL_EM));
    let px = layout.px;
    let line = font.horizontal_line_metrics(px)?.new_line_size;
    let room = lines.min((h as f32 / line) as usize);
    let mut whole = text::fit_box(font, title, w, f32::INFINITY, usize::MAX, px, px).lines;
    if whole.len() > room {
        whole.truncate(room);
        let last = whole.last_mut()?;
        while text::line_width(font, &format!("{last}…"), px, layout.tracking) > w {
            last.pop()?;
        }
        last.truncate(last.trim_end().len());
        last.push('…');
        layout.lines = whole;
    }
    Some(layout)
}

fn format_name(face: &mut CartFace, name: &str, at: (u32, u32, u32, u32), _px: f32) {
    let Some(font) = text::label_font() else {
        return;
    };
    let px = text::PIXEL_EM;
    // On one line whatever the box, then without the wider spacing of the other labels.
    let mut layout = text::fit_verbatim(font, name, f32::INFINITY, 1, px, px);
    layout.tracking = 0.0;
    letters(face, at, &layout, WHITE);
}

/// The picture for the case's front, shown whole on the sleeve's dark ground, whatever its shape.
pub(crate) fn sleeve_art(path: &std::path::Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = art::decode(path)?;
    whole_on_sleeve(&src, (sw, sh), (w, h))
}

fn whole_on_sleeve(src: &[u8], (sw, sh): (u32, u32), (w, h): (u32, u32)) -> Option<Vec<u8>> {
    let scale = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let side = |n: u32, most: u32| ((n as f32 * scale).round() as u32).clamp(1, most);
    let (aw, ah) = (side(sw, w), side(sh, h));
    let whole = cover_lanczos(src, sw, sh, aw, ah)?;
    let mut face = sheet(w, h);
    rect(&mut face, (0, 0, w, h), SLEEVE_INK);
    lay(&mut face, ((w - aw) / 2, (h - ah) / 2), aw, &whole);
    Some(face.rgba)
}

/// A picture `w` wide laid on the face, its see-through parts too.
fn lay(face: &mut CartFace, (x0, y0): (u32, u32), w: u32, picture: &[u8]) {
    for (i, px) in picture.chunks_exact(4).enumerate() {
        let (x, y) = (x0 + i as u32 % w, y0 + i as u32 / w);
        over(face, x, y, [px[0], px[1], px[2]], px[3] as f32 / 255.0);
    }
}

/// The most of a picture, along the side it fills, that may go for it to fill the square.
const TRIM: f32 = 0.03;
/// How much narrower it may then be made, which does not show, for no thin dark band to be left.
const SQUEEZE: f32 = 0.01;

/// The picture of a disc console's box, for the case's front: it fills the square when it is one,
/// near enough, else it is shown whole on the sleeve's dark ground.
pub fn front_art(png: &[u8]) -> Option<Vec<u8>> {
    let (src, sw, sh) = art::decode_png_bytes(png)?;
    if sw.min(sh) as f32 >= sw.max(sh) as f32 * (1.0 - TRIM) * (1.0 - SQUEEZE) {
        let mut filled = sheet(FRONT, FRONT);
        rect(&mut filled, (0, 0, FRONT, FRONT), SLEEVE_INK);
        let picture = cover_lanczos_within(&src, (sw, sh), (FRONT, FRONT), TRIM)?;
        lay(&mut filled, (0, 0), FRONT, &picture);
        return Some(filled.rgba);
    }
    whole_on_sleeve(&src, (sw, sh), (FRONT, FRONT))
}

/// The case shut, as the shelf shows it. `art` is the front's picture, at `CASE_WELL`'s size for a
/// PC game and `FRONT` a side for a disc console's; without one the title is written there.
pub fn case_face(cart: &Cart, art: Option<Vec<u8>>) -> CartFace {
    case_shut(cart.platform, art, &label_text(cart))
}

/// A console's case with nothing in its sleeve, made once.
fn empty_case(skin: &'static Skin) -> &'static CartFace {
    static MADE: [OnceLock<CartFace>; 3] = [const { OnceLock::new() }; 3];
    let at = [&PC, &PS1, &DC].iter().position(|s| s.format == skin.format).unwrap_or(0);
    MADE[at].get_or_init(|| {
        let mut face = plastic(skin.frame, skin.edge);
        rect(&mut face, (2, 3, 14, CASE_H - 6), skin.spine);
        for y in (8..CASE_H - 8).step_by(4) {
            rect(&mut face, (4, y, 10, 1), skin.ridge);
        }
        if let Some(name) = skin.spine_name {
            spine_name(&mut face, skin, name);
        }
        rect(&mut face, (SLEEVE_X, SLEEVE_Y, SLEEVE, SLEEVE), SLEEVE_INK);
        face
    })
}

/// What is moulded into the left edge, read from bottom to top.
fn spine_name(face: &mut CartFace, skin: &Skin, name: &str) {
    let Some(font) = text::plain_font() else {
        return;
    };
    let px = 13.0;
    let name_width = text::line_width(font, name, px, 0.0);
    let panel_height = name_width.ceil() as u32 + 12;
    let panel_top = (CASE_H - panel_height) / 2;
    rect(face, (3, panel_top, HINGE - 5, panel_height), skin.spine);

    let mut pen = (CASE_H as f32 - name_width) / 2.0;
    let shadow = skin.spine.map(|c| c / 3);
    let shine = skin.ridge.map(|c| c.saturating_add(16));
    let mut ink = Vec::new();
    for ch in name.chars() {
        let (glyph, cover) = font.rasterize(ch, px);
        for (i, &cover) in cover.iter().enumerate().filter(|(_, cover)| **cover != 0) {
            let x = i as i32 / glyph.width as i32 - glyph.height as i32 - glyph.ymin;
            let y = CASE_H as i32 - 1 - pen.round() as i32 - glyph.xmin
                - (i % glyph.width) as i32;
            if (3..CASE_H as i32 - 4).contains(&y) {
                ink.push((x, y as u32, cover as f32 / 255.0));
            }
        }
        pen += glyph.advance_width;
    }
    let across = || ink.iter().map(|(x, _, _)| *x);
    let (Some(left), Some(right)) = (across().min(), across().max()) else {
        return;
    };
    // Centre the ink and its one-pixel highlight between the spine's outer edges.
    let shift = (HINGE as i32 - (left + right + 1)).div_euclid(2);
    let pixels = || {
        ink.iter()
            .map(|&(x, y, cover)| (x + shift, y, cover))
            .filter(|(x, _, _)| (2..HINGE as i32 - 1).contains(x))
    };
    let down = u32::from(!skin.matte_spine);
    for (x, y, cover) in pixels() {
        over(face, x as u32 + 1, y + down, shine, cover);
    }
    for (x, y, cover) in pixels() {
        over(face, x as u32, y, shadow, cover);
    }
}

fn case_shut(platform: Platform, art: Option<Vec<u8>>, title: &str) -> CartFace {
    let skin = skin(platform);
    let mut face = CartFace { w: CASE_W, h: CASE_H, rgba: empty_case(skin).rgba.clone() };
    let (x, y, w, h) = CASE_WELL;
    let printed = match disc_case(platform) {
        true => (FRONT, FRONT),
        false => (w, h),
    };
    let art = art.filter(|a| a.len() == (printed.0 * printed.1 * 4) as usize);
    // A box says its console itself.
    if art.is_none() || !disc_case(platform) {
        format_name(&mut face, skin.format, (x, y + h, w, SLEEVE - h), 18.0);
    }
    match art {
        Some(art) => lay(&mut face, (x, y), printed.0, &art),
        None => {
            let ground = label_colour(title);
            rect(&mut face, CASE_WELL, ground);
            let room = (x + 8, y + 6, w - 16, h - 12);
            if let Some(layout) = title_in(title, room, 8, 26.0) {
                letters(&mut face, room, &layout, title_ink(ground));
            }
        }
    }
    // Two slanted gleams on the plastic, then its lit edges.
    for y in 0..CASE_H {
        let down = y as f32 / CASE_H as f32;
        let wide = (60.0 - 60.0 * y as f32 / 150.0)..=(104.0 - 84.0 * down);
        let thin = (122.0 - 86.0 * down)..=(134.0 - 86.0 * down);
        // The PlayStation's black hinge is matte; only its clear lid catches these gleams.
        let first = if skin.matte_spine { HINGE } else { 0 };
        for x in first..CASE_W {
            let at = x as f32;
            match (wide.contains(&at), thin.contains(&at)) {
                (true, _) => over(&mut face, x, y, [255; 3], 34.0 / 255.0),
                (_, true) => over(&mut face, x, y, [255; 3], 26.0 / 255.0),
                _ => {}
            }
        }
    }
    rect(&mut face, (4, 1, CASE_W - 8, 1), [238, 242, 246]);
    rect(&mut face, (HINGE, 3, 1, CASE_H - 6), [236, 240, 246]);
    face
}

/// The case with no game's words or picture on it, for what asks a mould's paint and outline.
pub(crate) fn blank() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| plastic(PC.frame, PC.edge).rgba)
}

pub(crate) fn mask() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| blank().chunks_exact(4).map(|px| px[3]).collect())
}

/// The open case without its CD. Its spine is the shut case's own: it must not change as the
/// lid leaves.
fn tray(skin: &Skin, shut: &CartFace) -> CartFace {
    let mut face = plastic(skin.tray, skin.edge);
    rect(&mut face, (SLEEVE_X, 4, SLEEVE, SLEEVE), [30, 32, 38]);
    round(&mut face, 92.0, [48, 52, 60]);
    round(&mut face, 91.0, [20, 21, 26]);
    round(&mut face, 11.0, [70, 74, 84]);
    round(&mut face, 6.0, [36, 38, 44]);
    for y in 0..CASE_H as usize {
        let row = y * CASE_W as usize * 4;
        let spine = row..row + HINGE as usize * 4;
        face.rgba[spine.clone()].copy_from_slice(&shut.rgba[spine]);
    }
    face
}

/// The lid from inside, the hinge at its left: the booklet's white back under the plastic, or for a
/// disc console its front showing through the paper.
fn lid_back(platform: Platform, shut: &CartFace) -> CartFace {
    let skin = skin(platform);
    let mut face = sheet(LID_W, CASE_H);
    rect(&mut face, (0, 0, LID_W, CASE_H), skin.edge);
    rect(&mut face, (1, 1, LID_W - 2, CASE_H - 2), skin.frame);
    if disc_case(platform) {
        const PAPER: [u8; 3] = [232, 236, 242];
        let (w, h) = (LID_W - 14, CASE_H - 12);
        rect(&mut face, (7, 6, w, h), PAPER);
        for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
            // As far from the hinge on both sides of the lid.
            let (sx, sy) = (SLEEVE_X + x * SLEEVE / w, SLEEVE_Y + y * SLEEVE / h);
            let i = ((sy * shut.w + sx) * 4) as usize;
            let ink = [shut.rgba[i], shut.rgba[i + 1], shut.rgba[i + 2]];
            over(&mut face, 7 + x, 6 + y, ink, 0.14);
        }
        return face;
    }
    rect(&mut face, (4, 4, LID_W - 8, CASE_H - 8), [226, 228, 232]);
    for y in [60, 136] {
        rect(&mut face, (LID_W - 9, y, 7, 15), [170, 178, 190]);
    }
    for (y, w) in [(40, 121), (54, 97), (68, 111), (82, 71)] {
        rect(&mut face, (30, y, w, 4), [196, 200, 208]);
    }
    face
}

/// Black or white, whichever reads best on this ground: Floppy's two inks, a little off both, fall
/// under 4.5:1 on some purples and greens.
fn title_ink(ground: [u8; 3]) -> [u8; 3] {
    let lin = |v: u8| match v as f32 / 255.0 {
        v if v <= 0.040_45 => v / 12.92,
        v => ((v + 0.055) / 1.055).powf(2.4),
    };
    let lum = 0.2126 * lin(ground[0]) + 0.7152 * lin(ground[1]) + 0.0722 * lin(ground[2]) + 0.05;
    match lum / 0.05 >= 1.05 / lum {
        true => [0; 3],
        false => [255; 3],
    }
}

/// The CD, printed from its hole to its rim. Without a picture, the title is over the hole. A disc
/// console's picture is the disc's own: nothing is added to it.
fn cd(platform: Platform, art: Option<Vec<u8>>, title: &str) -> CartFace {
    const BAND: u32 = 142;
    let mut face = sheet(CD, CD);
    let ground = label_colour(title);
    rect(&mut face, (0, 0, CD, CD), ground);
    let banded = art.is_none() || !disc_case(platform);
    match art {
        Some(rgba) => face.rgba = rgba,
        None => {
            // Three lines of the pixel font fill the room between the rim and the hole.
            let room = (42, 18, 96, 60);
            if let Some(layout) = title_in(title, room, 3, 20.0) {
                letters(&mut face, room, &layout, title_ink(ground));
            }
        }
    }
    if banded {
        rect(&mut face, (0, BAND, CD, CD - BAND), SLEEVE_INK);
        format_name(&mut face, skin(platform).format, (40, BAND, 100, 26), 15.0);
    }
    let c = CD as f32 / 2.0;
    let rim = c - 1.0;
    let hole = rim * 0.125 + 1.0;
    for y in 0..CD {
        for x in 0..CD {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = dx.hypot(dy);
            let gleam = (-((dx - dy) / rim * 2.6).powi(2)).exp() * 0.08;
            over(&mut face, x, y, [255; 3], gleam);
            if r > rim - 1.6 {
                over(&mut face, x, y, [200, 205, 212], 140.0 / 255.0);
            }
            let cover = (rim - r + 0.5).clamp(0.0, 1.0) * (r - hole + 0.5).clamp(0.0, 1.0);
            face.rgba[((y * CD + x) * 4 + 3) as usize] = (cover * 255.0).round() as u8;
        }
    }
    face
}

fn cd_shadow() -> CartFace {
    let mut face = sheet(HALF_SHADOW, HALF_SHADOW);
    let c = SHADOW as f32 / 2.0;
    let reach = c - 2.0;
    for (i, px) in face.rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % HALF_SHADOW, i as u32 / HALF_SHADOW);
        let r = (x as f32 * 2.0 + 1.0 - c).hypot(y as f32 * 2.0 + 1.0 - c);
        px[3] = (SHADOW_ALPHA * ease(((reach - r) / 18.0).clamp(0.0, 1.0))).round() as u8;
    }
    face
}

/// The case's shadow on the wall, the same under every case.
pub fn case_shadow() -> CartFace {
    let mut face = sheet(CASE_SHADOW.0, CASE_SHADOW.1);
    let cover = |at: u32, side: u32| {
        let p = at as f32 * 2.0 + 1.0 - CASE_BLUR as f32;
        ease(((p.min(side as f32 - p) + 8.0) / 16.0).clamp(0.0, 1.0))
    };
    for (i, px) in face.rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % CASE_SHADOW.0, i as u32 / CASE_SHADOW.0);
        px[3] = (SHADOW_ALPHA * cover(x, CASE_W) * cover(y, CASE_H)).round() as u8;
    }
    face
}

/// The game's picture as the CD is printed with it, `CD` pixels a side.
pub fn cd_print(path: &std::path::Path) -> Option<Vec<u8>> {
    let (src, sw, sh) = art::decode(path)?;
    // Printed on black where the picture is see-through: the CD has no hole but its own.
    let mut disc = cover_lanczos(&src, sw, sh, CD, CD)?;
    for px in disc.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[..3]
            .iter_mut()
            .for_each(|c| *c = (*c as u32 * a / 255) as u8);
    }
    Some(disc)
}

/// Everything the case shows once open, in one texture. `shut` is its own shut face, `print` its
/// CD's picture (`cd_print`).
pub fn case_inside(cart: &Cart, shut: &CartFace, print: Option<Vec<u8>>) -> CartFace {
    let mut out = sheet(INSIDE_W, INSIDE_H);
    let parts = [
        (TRAY_AT, tray(skin(cart.platform), shut)),
        (BACK_AT, lid_back(cart.platform, shut)),
        (CD_AT, cd(cart.platform, print, &label_text(cart))),
        (SHADOW_AT, cd_shadow()),
    ];
    for ((x, y), part) in parts {
        let row = (part.w * 4) as usize;
        for (i, line) in part.rgba.chunks_exact(row).enumerate() {
            let at = (((y + i as u32) * out.w + x) * 4) as usize;
            out.rgba[at..at + row].copy_from_slice(line);
        }
    }
    out
}

/// How the case stands at a seat: 0 on the shelf, 1 with its CD in the slot. Taking the CD back
/// is the same way walked backwards, from wherever it was.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CasePose {
    /// The lid, 0 shut to 1 flat open.
    pub open: f32,
    /// The CD off its hub.
    pub lift: f32,
    /// The CD from the tray to the slot.
    pub slide: f32,
    /// The other games out of the lid's way.
    pub part: f32,
}

pub fn case_pose(seat: f32) -> CasePose {
    let t = seat.clamp(0.0, 1.0) * CASE_INSERT_S;
    let span = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0.0, 1.0);
    CasePose {
        open: ease(span(0.0, 0.5)) * (1.0 - ease(span(1.3, CASE_INSERT_S))),
        lift: ease(span(0.45, 0.62)),
        slide: span(0.62, CASE_CD_HOME * CASE_INSERT_S),
        part: ease(span(0.0, 0.3)),
    }
}

/// Where the case and its CD are drawn: each one's centre, then the scale and the CD's side.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Placed {
    case: [f32; 3],
    cd: [f32; 3],
    /// The CD's shadow on the tray, gone as it leaves it.
    shadow: f32,
}

/// `rest` and `scale` are the case's left edge and scale on the shelf, as it was picked.
fn placed(canvas: Canvas, rest: f32, scale: f32, pose: CasePose) -> Placed {
    let (w, h) = (CASE_W as f32, CASE_H as f32);
    let on_shelf = rest + w * scale / 2.0;
    let cx = on_shelf + (canvas.w / 2.0 - on_shelf) * pose.part;
    let scale = scale + (1.0 - scale) * pose.part;
    let cy = foot_y(canvas, Platform::Ps1) - h * scale / 2.0;

    let side = CD as f32 * scale;
    let (from_x, from_y) = (cx + 8.0 * scale, cy);
    let [slot_x, slot_y, _, slot_h] = seated_rect(canvas, Platform::Port);
    let way = slot_y + slot_h / 2.0 - from_y;
    let catch = (band_y(canvas) - (from_y + side / 2.0)) / way;
    let gone = travel(pose.slide, catch);
    let near = (gone * 3.0).min(1.0);
    let air = pose.lift * (1.0 - near);
    let to_x = slot_x + slot_h / 2.0;
    Placed {
        case: [cx, cy, scale],
        cd: [
            from_x + (to_x - from_x) * near,
            from_y - 8.0 * scale * air + way * gone,
            side * (1.0 + 0.05 * air),
        ],
        shadow: air,
    }
}

/// How far the eye is, for the lid's perspective.
const EYE: f32 = 900.0;
/// The lid stops just before a half-turn.
const LID_TURN: f32 = 0.97;
/// The lid is drawn in upright strips: a strip's picture is stretched flat, all of it would bend.
const STRIPS: u32 = 13;

/// The lid turned about its hinge, `open` of the way round.
fn draw_lid(
    open: f32,
    [cx, cy, scale]: [f32; 3],
    front: TexId,
    inside: TexId,
    alpha: f32,
    out: &mut Vec<Draw>,
) {
    let (sin, cos) = (open * std::f32::consts::PI * LID_TURN).sin_cos();
    let hinge = cx + (HINGE as f32 - CASE_W as f32 / 2.0) * scale;
    let edge = |u: f32| {
        let near = EYE / (EYE - u * sin);
        let (x, half) = (
            hinge + u * cos * near * scale,
            CASE_H as f32 / 2.0 * near * scale,
        );
        [[x, cy - half], [x, cy + half]]
    };
    let (iw, ih) = (INSIDE_W as f32, INSIDE_H as f32);
    let (tex, from, size) = match cos > 0.0 {
        true => (front, (HINGE, 0), (CASE_W as f32, CASE_H as f32)),
        false => (inside, BACK_AT, (iw, ih)),
    };
    let strip = LID_W / STRIPS;
    // The middle of the CD's shadow: black at the shadow's alpha, all the lid turned from the
    // light needs. Any darker and the white booklet seems to change colour.
    let dark = [
        (SHADOW_AT.0 + HALF_SHADOW / 2) as f32 / iw,
        (SHADOW_AT.1 + HALF_SHADOW / 2) as f32 / ih,
        1.0 / iw,
        1.0 / ih,
    ];
    for i in 0..STRIPS {
        let (a, b) = (edge((i * strip) as f32), edge(((i + 1) * strip) as f32));
        let corners = [a[0], b[0], b[1], a[1]];
        let uv = [
            (from.0 + i * strip) as f32 / size.0,
            from.1 as f32 / size.1,
            strip as f32 / size.0,
            CASE_H as f32 / size.1,
        ];
        out.push(Draw::Quad {
            corners,
            tex,
            uv,
            alpha,
        });
        let shade = 0.08 * sin * 255.0 / SHADOW_ALPHA * alpha;
        out.push(Draw::Quad {
            corners,
            tex: inside,
            uv: dark,
            alpha: shade,
        });
    }
}

/// A part of the case's texture (`case_inside`) in a rectangle of the screen.
fn part(
    inside: TexId,
    [x, y, w, h]: [f32; 4],
    (u, v): (u32, u32),
    (pw, ph): (u32, u32),
    alpha: f32,
) -> Draw {
    let (iw, ih) = (INSIDE_W as f32, INSIDE_H as f32);
    let uv = [u as f32 / iw, v as f32 / ih, pw as f32 / iw, ph as f32 / ih];
    Draw::Part {
        x,
        y,
        w,
        h,
        tex: inside,
        alpha,
        uv,
    }
}

/// The shadow of the case drawn in this rectangle, on the shelf as on its way to the slot: `tex` is
/// `case_shadow`.
pub(crate) fn case_shade(tex: TexId, [x, y, w, h]: [f32; 4], alpha: f32) -> Draw {
    let s = w / CASE_W as f32;
    let out = CASE_BLUR as f32 * s;
    Draw::Tex {
        x: x - out + 3.0 * s,
        y: y - out + 5.0 * s,
        w: w + 2.0 * out,
        h: h + 2.0 * out,
        tex,
        alpha,
    }
}

/// The case and its CD, between the slot's back and its front. `chrome.behind` is what the case holds
/// (`case_inside`) and its shadow (`case_shadow`).
pub(crate) fn draw_case(chrome: &SlotChrome, alpha: f32, out: &mut Vec<Draw>) {
    let pose = case_pose(chrome.seat);
    let at = placed(
        chrome.canvas,
        chrome.rest,
        chrome.scale.clamp(0.0, 1.0),
        pose,
    );
    let [cx, cy, scale] = at.case;
    let (w, h) = (CASE_W as f32 * scale, CASE_H as f32 * scale);
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    let Some(front) = chrome.face else {
        let c = label_colour(&label_text(chrome.cart)).map(|c| c as f32 / 255.0);
        let colour = [c[0], c[1], c[2], alpha];
        return out.push(Draw::Rect { x, y, w, h, colour });
    };
    if let Some(shadow) = chrome.behind[1] {
        out.push(case_shade(shadow, [x, y, w, h], alpha));
    }
    let Some(inside) = chrome.behind[0] else {
        return out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex: front,
            alpha,
        });
    };
    let part = |rect, from, size, alpha| part(inside, rect, from, size, alpha);
    let disc = disc_at(inside, at.cd, alpha);
    if pose.open <= 0.0 {
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex: front,
            alpha,
        });
        if pose.slide > 0.0 {
            out.push(disc);
        }
        return;
    }
    // Once the lid swings to the left, the moulded spine sits in front of it.
    let lid_behind_spine = disc_case(chrome.cart.platform) && pose.open * LID_TURN > 0.5;
    if lid_behind_spine {
        draw_lid(pose.open, at.case, front, inside, alpha, out);
    }
    out.push(part([x, y, w, h], TRAY_AT, (CASE_W, CASE_H), alpha));
    if pose.lift <= 0.0 {
        out.push(disc);
        if !lid_behind_spine {
            draw_lid(pose.open, at.case, front, inside, alpha, out);
        }
        return;
    }
    if !lid_behind_spine {
        draw_lid(pose.open, at.case, front, inside, alpha, out);
    }
    if at.shadow > 0.0 {
        let [dx, dy, side] = at.cd;
        let n = side * SHADOW as f32 / CD as f32;
        let under = [dx - n / 2.0 + 3.0, dy - n / 2.0 + 5.0, n, n];
        out.push(part(under, SHADOW_AT, (HALF_SHADOW, HALF_SHADOW), at.shadow * alpha));
    }
    out.push(disc);
}

fn disc_at(inside: TexId, [x, y, side]: [f32; 3], alpha: f32) -> Draw {
    let rect = [x - side / 2.0, y - side / 2.0, side, side];
    part(inside, rect, CD_AT, (CD, CD), alpha)
}

/// The CD home in the slot, its case away: under a question asked during the game.
pub(crate) fn draw_seated_cd(chrome: &SlotChrome, out: &mut Vec<Draw>) {
    if let Some(inside) = chrome.behind[0] {
        let at = placed(chrome.canvas, chrome.rest, 1.0, case_pose(1.0));
        out.push(disc_at(inside, at.cd, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::Shelf;

    const REST: f32 = 254.0;

    fn at(seat: f32) -> Placed {
        placed(Canvas::FRAMED, REST, 1.0, case_pose(seat))
    }

    fn seat(s: f32) -> f32 {
        s / CASE_INSERT_S
    }

    #[test]
    fn the_case_opens_gives_its_cd_and_shuts() {
        let shelf = case_pose(0.0);
        assert_eq!(
            shelf,
            CasePose {
                open: 0.0,
                lift: 0.0,
                slide: 0.0,
                part: 0.0
            }
        );
        let open = case_pose(seat(0.62));
        assert_eq!(
            open,
            CasePose {
                open: 1.0,
                lift: 1.0,
                slide: 0.0,
                part: 1.0
            }
        );
        let home = case_pose(CASE_CD_HOME);
        assert_eq!(home.slide, 1.0, "the CD is not home when it clicks");
        assert!(home.open > 0.5, "the case shut on its CD: {home:?}");
        let seated = case_pose(1.0);
        assert_eq!((seated.open, seated.slide), (0.0, 1.0));
        // Never moving before the lid is out of its way.
        for i in 0..=1000 {
            let p = case_pose(i as f32 / 1000.0);
            assert!(p.lift == 0.0 || p.open > 0.9 || p.slide > 0.7, "{p:?}");
        }
    }

    #[test]
    fn nothing_jumps_on_the_way() {
        // A frame of the screen.
        let step = seat(1.0 / 60.0);
        let mut last = at(0.0);
        for i in 1..=(1.0 / step) as u32 + 1 {
            let now = at((i as f32 * step).min(1.0));
            for (a, b) in last
                .cd
                .iter()
                .zip(now.cd)
                .chain(last.case.iter().zip(now.case))
            {
                assert!((a - b).abs() < 24.0, "{last:?} to {now:?}");
            }
            assert!((last.shadow - now.shadow).abs() < 0.3);
            last = now;
        }
    }

    #[test]
    fn it_leaves_the_shelf_where_it_was_and_the_cd_ends_in_the_slot() {
        for (canvas, rest, scale) in [(Canvas::FRAMED, 300.0, 0.9), (Canvas::FRAMED, REST, 1.0)] {
            let on = placed(canvas, rest, scale, case_pose(0.0));
            let foot = foot_y(canvas, Platform::Ps1);
            assert!((on.case[0] - on.case[2] * CASE_W as f32 / 2.0 - rest).abs() < 0.01);
            assert!((on.case[1] + on.case[2] * CASE_H as f32 / 2.0 - foot).abs() < 0.01);
            let end = placed(canvas, rest, scale, case_pose(1.0));
            let [x, y, w, h] = seated_rect(canvas, Platform::Port);
            assert_eq!(end.case, [canvas.w / 2.0, foot - CASE_H as f32 / 2.0, 1.0]);
            for (got, want) in end.cd.iter().zip([x + w / 2.0, y + h / 2.0, w]) {
                assert!((got - want).abs() < 0.01, "{end:?}");
            }
        }
    }

    #[test]
    fn the_spine_is_the_same_shut_and_open() {
        for platform in [Platform::Port, Platform::Tic80, Platform::Ps1, Platform::Dc] {
            let shut = case_shut(platform, None, "Game");
            let open = tray(skin(platform), &shut);
            for y in 0..CASE_H as usize {
                let row = y * CASE_W as usize * 4;
                let spine = row..row + HINGE as usize * 4;
                assert_eq!(shut.rgba[spine.clone()], open.rgba[spine], "{platform:?}, row {y}");
            }
        }
        // And the lid does not cross it before it stands up.
        let mut out = Vec::new();
        let tex = TexId::from_raw(1);
        for i in 0..=50 {
            draw_lid(
                i as f32 / 100.0,
                [360.0, 248.0, 1.0],
                tex,
                tex,
                1.0,
                &mut out,
            );
        }
        let hinge = 360.0 - CASE_W as f32 / 2.0 + HINGE as f32;
        for d in &out {
            let Draw::Quad { corners, .. } = d else {
                panic!("{d:?}")
            };
            assert!(corners.iter().all(|c| c[0] > hinge - 0.01), "{corners:?}");
        }
    }

    #[test]
    fn a_title_of_any_length_stays_on_its_sleeve_and_its_cd() {
        for title in [
            "X",
            "Blobby Volley 2",
            &"A Very Long Title Indeed ".repeat(9),
            &"W".repeat(200),
        ] {
            // Only the middle of the well is written on: its rows and columns at the edges are bare.
            let face = case_shut(Platform::Port, None, title);
            let (x, y, w, h) = CASE_WELL;
            // Clear of the gleams: the well's right edge.
            let px = |x: u32, y: u32| &face.rgba[((y * CASE_W + x) * 4) as usize..][..3];
            for row in y..y + h {
                assert_eq!(px(x + w - 1, row), label_colour(title), "{title} at {row}");
            }
            assert_eq!(cd(Platform::Port, None, title).rgba.len(), (CD * CD * 4) as usize);
        }
    }

    // In pixel mode: tests/port_title_pixel.rs, a process of its own.
    #[test]
    fn a_title_too_long_keeps_its_start_and_ends_on_an_ellipsis() {
        let long = "Très long voyage à l'île ÉÀÙ of a game ".repeat(6);
        for (room, lines, px) in [((28, 10, 172, 129), 8, 26.0), ((42, 26, 96, 48), 3, 20.0)] {
            let layout = title_in(&long, room, lines, px).unwrap();
            assert!(layout.lines[0].starts_with("TRÈS"), "{:?}", layout.lines);
            assert!(layout.lines.last().unwrap().ends_with('…'), "{:?}", layout.lines);
            let font = text::label_font().unwrap();
            for line in &layout.lines {
                let w = text::line_width(font, line, layout.px, layout.tracking);
                assert!(w <= room.2 as f32, "{line} is {w} wide");
            }
            // As many inked rows as with room to spare: no letter lost its head or its foot.
            let rows = |h: u32| {
                let cover = text::coverage(room.2, h, &layout);
                cover.chunks(room.2 as usize).filter(|r| r.iter().any(|c| *c > 0)).count()
            };
            assert_eq!(rows(room.3), rows(room.3 + 40), "cut in {room:?}");
            assert_eq!(title_in("Doom", room, lines, px).unwrap().lines, ["DOOM"]);
        }
    }

    #[test]
    fn a_title_is_read_on_every_ground() {
        let lum = |c: [u8; 3]| {
            let lin = |v: u8| match v as f32 / 255.0 {
                v if v <= 0.040_45 => v / 12.92,
                v => ((v + 0.055) / 1.055).powf(2.4),
            };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        for i in 0..2000 {
            let ground = label_colour(&format!("game {i}"));
            let (a, b) = (lum(ground), lum(title_ink(ground)));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(contrast >= 4.5, "{contrast} on {ground:?}");
        }
    }

    #[test]
    fn the_case_has_a_shadow_under_its_foot_open_or_shut() {
        let shadow = case_shadow();
        let at = |x: u32, y: u32| shadow.rgba[((y * shadow.w + x) * 4 + 3) as usize];
        assert_eq!(at(0, 0), 0, "the shadow ends on an edge");
        assert_eq!(at(shadow.w / 2, shadow.h / 2), SHADOW_ALPHA as u8);
        let Draw::Tex { x, y, w, h, .. } = case_shade(TexId::from_raw(1), [100.0, 50.0, 212.0, 196.0], 1.0)
        else {
            panic!("no shadow")
        };
        assert_eq!([x, y, w, h], [93.0, 45.0, 232.0, 216.0]);
    }

    #[test]
    fn the_shadow_is_drawn_behind_the_case_on_the_shelf_and_on_its_way() {
        let (front, inside, shade) = (TexId::from_raw(1), TexId::from_raw(2), TexId::from_raw(3));
        let (case_w, case_h) = (CASE_W as f32, CASE_H as f32);
        let behind = |out: &[Draw], what: &str| {
            let shadow = out.iter().position(|d| {
                matches!(d, Draw::Tex { w, h, tex, .. } if *tex == shade && *w > case_w && *h > case_h)
            });
            // The case itself: its shut face, or its tray.
            let case = out.iter().position(|d| match d {
                Draw::Tex { tex, .. } => *tex == front,
                Draw::Part { w, h, tex, .. } => *tex == inside && (*w, *h) == (case_w, case_h),
                _ => false,
            });
            let case = case.unwrap_or_else(|| panic!("no case {what}"));
            assert!(shadow.is_some_and(|s| s < case), "no shadow behind the case {what}");
        };
        let game = Cart {
            platform: Platform::Port,
            stem: "Doom".into(),
            rom: "Games/PORTS/Doom.port".into(),
            label: None,
            code: String::new(),
            shell: None,
            title: "DOOM".into(),
            tags: Vec::new(),
        };
        let mut shelf = Shelf::new(vec![game.clone()]);
        shelf.set_face(0, front);
        shelf.set_case_shadow(shade);
        let mut out = Vec::new();
        shelf.draw_cart_at(0, [100.0, 50.0, case_w, case_h], &mut out);
        behind(&out, "on the shelf");
        for (at, what) in [(0.0, "shut on its way"), (seat(0.62), "open on its way")] {
            let chrome = SlotChrome {
                cart: &game,
                face: Some(front),
                rest: REST,
                scale: 1.0,
                seat: at,
                alert: None,
                dim: 0.0,
                screen: 0.0,
                game: false,
                over: false,
                behind: [Some(inside), Some(shade)],
                slot: None,
                canvas: Canvas::FRAMED,
            };
            let mut out = Vec::new();
            draw_case(&chrome, 1.0, &mut out);
            behind(&out, what);
        }
    }
}
