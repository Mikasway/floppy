use crate::icon::{haloed, HALO_PX};
use crate::lettering;
use crate::text;

pub const HINT_H: u32 = 24;

pub const CAP_GAP: u32 = 5;
/// Gap between a footer button and its word, tighter so two French legends fit beside the slot on
/// a 640 screen. The V3 buttons serve both styles, so does the gap.
pub const FOOTER_GAP: u32 = 3;

/// Gap between a footer legend's button and its word: [`FOOTER_GAP`] beside a V3 footer
/// button, in either style, else [`CAP_GAP`].
pub(crate) fn footer_gap(button_h: u32) -> u32 {
    match button_h == crate::bitmaps::SLOT_H {
        true => FOOTER_GAP,
        false => CAP_GAP,
    }
}
const EDGE: u32 = 2;
pub const HINT_EDGE: u32 = EDGE;
const WORD_MAX_W: f32 = 320.0;

pub const TITLE_W: u32 = 360;
pub const TITLE_H: u32 = 24;

pub(crate) const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
pub(crate) const LABEL_PX: f32 = 16.0;
pub(crate) const LABEL_MIN_PX: f32 = 10.0;
pub(crate) const TITLE_PX: f32 = 20.0;
pub(crate) const TITLE_MIN_PX: f32 = 12.0;

pub const TITLE_LINE_H: u32 = 32;
const TITLE_LINE_PX: f32 = 24.0;
const TITLE_LINE_MIN_PX: f32 = 14.0;
const TITLE_LINE_MAX_W: f32 = 560.0;

pub struct UndoFace {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hint {
    pub key: &'static str,
    pub label: String,
}

pub fn hint_row(legend: &[(&'static str, &'static str)]) -> Vec<Hint> {
    legend
        .iter()
        .map(|(key, label)| Hint {
            key,
            label: label.to_string(),
        })
        .collect()
}

pub fn word_width(text: &str) -> u32 {
    capped_width(text, WORD_MAX_W)
}

pub fn word_face(text: &str) -> UndoFace {
    word_ink(text, INK)
}

pub fn word_ink(text: &str, ink: [u8; 3]) -> UndoFace {
    let w = word_width(text);
    let mut rgba = vec![0u8; (w * HINT_H * 4) as usize];
    if let Some(font) = text::label_font() {
        let layout = lettering::fit(font, text, w as f32, 1, LABEL_PX, LABEL_MIN_PX);
        text::draw_centred(&mut rgba, w, HINT_H, &layout, ink);
    }
    UndoFace { rgba, w, h: HINT_H }
}

/// Each pixel of the footer's type is this many screen pixels square, as in the menus' titles.
pub const HUD_SCALE: u32 = 2;

/// The footer's clock and battery percent, in a HINT_H-tall face: in the pixel style in the
/// titles' letters, which leave it no room for an accent; else [`old_word`].
pub fn hud_word(text: &str, ink: [u8; 3]) -> UndoFace {
    if !text::pixel() {
        return old_word(text, ink);
    }
    title_word(text, ink, HINT_H)
}

/// `text` in the pixel style's title letters, in a face `h` tall holding their shadow.
pub(crate) fn title_word(text: &str, ink: [u8; 3], h: u32) -> UndoFace {
    let size = lettering::Size::T3X2;
    let layout = lettering::fit_verbatim_at(text, f32::INFINITY, size);
    let line = layout.lines.first().map_or("", String::as_str);
    let w = lettering::advance_px(size, line).max(1);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    lettering::draw(&mut rgba, w, h, &layout, size, ink, Some(0.0));
    UndoFace { rgba, w, h }
}

/// The pixel font at its own size, every one of its pixels blown up to a HUD_SCALE square,
/// centred in a HINT_H-tall face.
pub(crate) fn old_word(text: &str, ink: [u8; 3]) -> UndoFace {
    let Some(font) = text::pixel_font() else {
        return word_ink(text, ink);
    };
    hud_raster(font, text, ink, HINT_H)
}

/// The size of a pixel footer legend: capitals 12 px tall, smaller than the menu's rows.
const FOOTER_SIZE: lettering::Size = lettering::Size::S2X2;

/// A footer legend's word in the pixel style, its capitals centred on the footer's buttons
/// whatever stands over them.
pub(crate) fn pixel_footer_word(text: &str, ink: [u8; 3]) -> UndoFace {
    use crate::bitmaps::{SLOT_H, SLOT_TRIM_H};
    let layout = lettering::fit_at(text, f32::INFINITY, FOOTER_SIZE);
    let w = lettering::advance_px(FOOTER_SIZE, text).max(1);
    // Centred in the bar's height and its trim's, the capitals stand in the middle below the trim.
    let h = SLOT_H + SLOT_TRIM_H;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    lettering::draw(&mut rgba, w, h, &layout, FOOTER_SIZE, ink, Some(0.0));
    rgba.truncate((w * SLOT_H * 4) as usize);
    UndoFace { rgba, w, h: SLOT_H }
}

fn hud_raster(font: &fontdue::Font, text: &str, ink: [u8; 3], height: u32) -> UndoFace {
    let glyphs: Vec<_> = text
        .chars()
        .map(|c| font.rasterize(c, text::PIXEL_EM))
        .collect();
    let scale = HUD_SCALE as i32;
    let base = {
        let visible = glyphs.iter().map(|(m, _)| m).filter(|m| m.height > 0);
        let top = visible
            .clone()
            .map(|m| m.ymin + m.height as i32)
            .max()
            .unwrap_or(0);
        let bottom = visible.map(|m| m.ymin).min().unwrap_or(0);
        ((height as i32 / scale - (top - bottom)) / 2 + top) * scale
    };
    let mut pen = glyphs.first().map_or(0, |(m, _)| (-m.xmin).max(0));
    let mut placed = Vec::new();
    for (m, cov) in &glyphs {
        placed.push((
            pen + m.xmin,
            base - (m.ymin + m.height as i32) * scale,
            m,
            cov,
        ));
        pen += m.advance_width.round() as i32;
    }
    let cols = placed
        .iter()
        .map(|(x, _, m, _)| x + m.width as i32)
        .max()
        .unwrap_or(0)
        .max(1);
    let (w, h) = (cols as u32 * HUD_SCALE, height);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (gx, gy, m, cov) in placed {
        for y in 0..m.height {
            for x in 0..m.width {
                if cov[y * m.width + x] < 128 {
                    continue;
                }
                let (nx, ny) = (gx + x as i32, gy + y as i32 * scale);
                if nx < 0 || ny < 0 || ny + scale > h as i32 {
                    continue;
                }
                for dy in 0..HUD_SCALE {
                    for dx in 0..HUD_SCALE {
                        let px = nx as u32 * HUD_SCALE + dx;
                        let py = ny as u32 + dy;
                        let at = ((py * w + px) * 4) as usize;
                        rgba[at..at + 3].copy_from_slice(&ink);
                        rgba[at + 3] = 255;
                    }
                }
            }
        }
    }
    UndoFace { rgba, w, h }
}

fn capped_width(label: &str, max_w: f32) -> u32 {
    let Some(font) = text::label_font() else {
        return max_w as u32;
    };
    let layout = lettering::fit(font, label, max_w, 1, LABEL_PX, LABEL_MIN_PX);
    let ink = layout
        .lines
        .iter()
        .map(|l| lettering::width(font, &layout, l))
        .fold(0.0, f32::max);
    (ink.ceil() as u32).clamp(1, max_w as u32)
}

/// A title on its line. The normal letters wear the messages' dark edge, one pixel all round, so
/// they read on a light wallpaper; the pixel ones have their shadow.
pub fn title_line_face(text: &str) -> UndoFace {
    title_line(text, false)
}

fn title_line(text: &str, over_reason: bool) -> UndoFace {
    let edge = if text::pixel() { 0 } else { HALO_PX };
    edged(title_letters(text, edge, over_reason), [0xff, 0xff, 0xff])
}

/// [`title_line_face`] with the reason's line under it.
pub fn title_over_reason_face(text: &str) -> UndoFace {
    title_line(text, true)
}

/// Why the game is where it is on its shelf: the small line under its title.
pub fn reason_face(text: &str) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace { rgba: Vec::new(), w: 0, h: 0 };
    };
    let (text, pixel) = (text.to_uppercase(), text::pixel());
    let edge = if pixel { 0 } else { HALO_PX };
    let max_w = TITLE_LINE_MAX_W - 2.0 * edge as f32;
    let layout = lettering::fit_verbatim(font, &text, max_w, 1, REASON_PX, REASON_MIN_PX);
    let line = layout.lines.first().map_or("", String::as_str);
    let w = (lettering::width(font, &layout, line).ceil() as u32).clamp(1, max_w as u32);
    let h = REASON_H - 2 * edge;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    text::draw_centred(&mut rgba, w, h, &layout, REASON_INK);
    edged(UndoFace { rgba, w, h }, REASON_INK)
}

/// The messages' dark edge round the normal letters; the pixel ones have their shadow.
fn edged(letters: UndoFace, ink: [u8; 3]) -> UndoFace {
    if text::pixel() {
        return letters;
    }
    let cover: Vec<u8> = letters.rgba.chunks_exact(4).map(|px| px[3]).collect();
    let face = haloed(&cover, letters.w, letters.h, ink);
    UndoFace { rgba: face.rgba, w: face.w, h: face.h }
}

/// The letters of [`title_line_face`] alone, `edge` pixels short of its box on each side.
pub(crate) fn title_letters(text: &str, edge: u32, over_reason: bool) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let max_w = TITLE_LINE_MAX_W - 2.0 * edge as f32;
    let two = if over_reason { lettering::Size::S2X2 } else { lettering::Size::T2X2 };
    let layout =
        lettering::fit_title_two(font, text, max_w, TITLE_LINE_PX, TITLE_LINE_MIN_PX, two);
    let ink = layout
        .lines
        .iter()
        .map(|l| lettering::width(font, &layout, l))
        .fold(0.0, f32::max);
    let w = (ink.ceil() as u32).clamp(1, TITLE_LINE_MAX_W as u32 - 2 * edge);
    // In pixel mode the face holds the accents over the first line and the tails (Q, comma,
    // cedilla) under the last with their shadow: nothing of the letters or shadow is cut.
    let h = match layout.lines.len() {
        _ if !text::pixel() => TITLE_LINE_H - 2 * edge,
        1 => PIXEL_TITLE_LINE_H,
        _ if over_reason => PIXEL_SMALL_LINES_H,
        _ => PIXEL_TITLE_LINES_H,
    };
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    text::draw_centred(&mut rgba, w, h, &layout, [0xff, 0xff, 0xff]);
    UndoFace { rgba, w, h }
}

/// One line of T3 x2 with four font pixels under it: a cedilla's three rows and its shadow's
/// row. The capitals are centred, so the same room is above (an accent and its free row).
const PIXEL_TITLE_LINE_H: u32 = 8 + 20 + 8;
/// Two lines of T2 x2, a line's pitch apart, with the same four font pixels above and under.
const PIXEL_TITLE_LINES_H: u32 = 8 + 16 + 20 + 8;
/// Two lines of S2 x2 over a reason, for the first to stay off the cart.
const PIXEL_SMALL_LINES_H: u32 = 8 + 12 + 16 + 8;

/// Holds an accent over the capitals; as much under them.
const REASON_H: u32 = 28;
const REASON_PX: f32 = 14.0;
const REASON_MIN_PX: f32 = 10.0;
const REASON_INK: [u8; 3] = [0xc2, 0xc0, 0xc8];

pub fn title_face(text: &str) -> UndoFace {
    let mut rgba = vec![0u8; (TITLE_W * TITLE_H * 4) as usize];
    if let Some(font) = text::label_font() {
        let layout = lettering::fit(font, text, TITLE_W as f32, 1, TITLE_PX, TITLE_MIN_PX);
        text::draw_centred(&mut rgba, TITLE_W, TITLE_H, &layout, INK);
    }
    UndoFace {
        rgba,
        w: TITLE_W,
        h: TITLE_H,
    }
}

pub(crate) fn blit(dst: &mut [u8], dst_w: u32, src: &[u8], src_w: u32, src_h: u32, x: u32, y: u32) {
    for row in 0..src_h {
        let from = ((row * src_w) * 4) as usize;
        let to = (((y + row) * dst_w + x) * 4) as usize;
        dst[to..to + (src_w * 4) as usize].copy_from_slice(&src[from..from + (src_w * 4) as usize]);
    }
}
