use crate::draw::{Draw, TexId};
use crate::icon::{haloed, HALO_PX};
use crate::lettering;
use crate::text;

pub const HINT_H: u32 = 24;
pub const CAP: u32 = 20;
const CAP_PAD: u32 = 4;
const CAP_MAX_W: f32 = 64.0;
pub const HINT_GAP: f32 = 14.0;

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
const LABEL_MAX_W: f32 = 140.0;
const WORD_MAX_W: f32 = 320.0;

pub const TITLE_W: u32 = 360;
pub const TITLE_H: u32 = 24;

const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
const CAP_INK: [u8; 3] = [0x1a, 0x19, 0x17];
const KEY_PX: f32 = 14.0;
const LABEL_PX: f32 = 16.0;
const LABEL_MIN_PX: f32 = 10.0;
const TITLE_PX: f32 = 20.0;
const TITLE_MIN_PX: f32 = 12.0;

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

pub fn cap_width(key: &str) -> u32 {
    let Some(font) = text::label_font() else {
        return CAP;
    };
    let layout = text::fit(font, key, CAP_MAX_W, 1, KEY_PX, KEY_PX);
    let ink = layout
        .lines
        .iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max);
    CAP.max(ink.ceil() as u32 + 2 * CAP_PAD)
}

pub fn hint_width(key: &str, label: &str) -> u32 {
    cap_width(key) + CAP_GAP + band_width(label) + EDGE
}

pub fn hint_face(key: &str, label: &str) -> UndoFace {
    hint_coloured(key, label, INK)
}

pub fn hint_coloured(key: &str, label: &str, ink: [u8; 3]) -> UndoFace {
    let w = hint_width(key, label);
    let mut rgba = vec![0u8; (w * HINT_H * 4) as usize];

    let cap_w = cap_width(key);
    let mut cap = Vec::with_capacity((cap_w * CAP * 4) as usize);
    for _ in 0..cap_w * CAP {
        cap.extend_from_slice(&[INK[0], INK[1], INK[2], 255]);
    }
    if let Some(font) = text::label_font() {
        let layout = text::fit(font, key, cap_w as f32, 1, KEY_PX, KEY_PX);
        text::draw_centred(&mut cap, cap_w, CAP, &layout, CAP_INK);
    }
    blit(&mut rgba, w, &cap, cap_w, CAP, 0, (HINT_H - CAP) / 2);

    let text_w = band_width(label);
    let mut band = vec![0u8; (text_w * HINT_H * 4) as usize];
    if let Some(font) = text::label_font() {
        let layout = lettering::fit(font, label, text_w as f32, 1, LABEL_PX, LABEL_MIN_PX);
        text::draw_centred(&mut band, text_w, HINT_H, &layout, ink);
    }
    blit(&mut rgba, w, &band, text_w, HINT_H, cap_w + CAP_GAP, 0);

    UndoFace { rgba, w, h: HINT_H }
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
    let w = lettering::advance_px(size, line).max(1) + size.scale;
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

pub fn hint_quad(x: f32, y: f32, w: f32, face: Option<TexId>) -> Draw {
    let h = HINT_H as f32;
    match face {
        Some(tex) => Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: 1.0,
        },
        None => Draw::Rect {
            x,
            y,
            w,
            h,
            colour: [1.0, 1.0, 1.0, 0.12],
        },
    }
}

fn band_width(label: &str) -> u32 {
    capped_width(label, LABEL_MAX_W)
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
    if text::pixel() {
        return title_letters(text, 0);
    }
    let letters = title_letters(text, HALO_PX);
    let cover: Vec<u8> = letters.rgba.chunks_exact(4).map(|px| px[3]).collect();
    let face = haloed(&cover, letters.w, letters.h, [0xff, 0xff, 0xff]);
    UndoFace { rgba: face.rgba, w: face.w, h: face.h }
}

/// The letters of [`title_line_face`] alone, `edge` pixels short of its box on each side.
pub(crate) fn title_letters(text: &str, edge: u32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = lettering::fit_title(
        font,
        text,
        TITLE_LINE_MAX_W - 2.0 * edge as f32,
        TITLE_LINE_PX,
        TITLE_LINE_MIN_PX,
    );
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

pub const ARROW_GAP: u32 = 3;

const LEFT_CARET: char = '\u{f0d9}';
const RIGHT_CARET: char = '\u{f0da}';

pub fn arrows_hint_width(label: &str) -> u32 {
    2 * CAP + ARROW_GAP + CAP_GAP + band_width(label) + EDGE
}

pub fn arrows_hint_face(label: &str) -> UndoFace {
    arrows_hint_coloured(label, INK)
}

pub fn arrows_hint_coloured(label: &str, ink: [u8; 3]) -> UndoFace {
    let w = arrows_hint_width(label);
    let mut rgba = vec![0u8; (w * HINT_H * 4) as usize];
    for (i, glyph) in [LEFT_CARET, RIGHT_CARET].into_iter().enumerate() {
        blit(
            &mut rgba,
            w,
            &glyph_cap(glyph),
            CAP,
            CAP,
            i as u32 * (CAP + ARROW_GAP),
            (HINT_H - CAP) / 2,
        );
    }
    let text_w = band_width(label);
    let mut band = vec![0u8; (text_w * HINT_H * 4) as usize];
    if let Some(font) = text::label_font() {
        let layout = lettering::fit(font, label, text_w as f32, 1, LABEL_PX, LABEL_MIN_PX);
        text::draw_centred(&mut band, text_w, HINT_H, &layout, ink);
    }
    blit(
        &mut rgba,
        w,
        &band,
        text_w,
        HINT_H,
        2 * CAP + ARROW_GAP + CAP_GAP,
        0,
    );
    UndoFace { rgba, w, h: HINT_H }
}

fn glyph_cap(glyph: char) -> Vec<u8> {
    let mut cap = Vec::with_capacity((CAP * CAP * 4) as usize);
    for _ in 0..CAP * CAP {
        cap.extend_from_slice(&[INK[0], INK[1], INK[2], 255]);
    }
    let Some(font) = crate::icon::symbols_font() else {
        return cap;
    };
    let (m, cov) = font.rasterize(glyph, KEY_PX);
    let x0 = (CAP as i32 - m.width as i32) / 2;
    let y0 = (CAP as i32 - m.height as i32) / 2;
    for gy in 0..m.height {
        for gx in 0..m.width {
            let (dx, dy) = (x0 + gx as i32, y0 + gy as i32);
            if dx < 0 || dy < 0 || dx >= CAP as i32 || dy >= CAP as i32 {
                continue;
            }
            let a = cov[gy * m.width + gx] as u32;
            let at = ((dy as u32 * CAP + dx as u32) * 4) as usize;
            for k in 0..3 {
                cap[at + k] =
                    ((CAP_INK[k] as u32 * a + cap[at + k] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
    cap
}

const PAD_GLYPH: char = '\u{f047}';
const TICK_GLYPH: char = '\u{f00c}';

pub fn pad_hint_width(label: &str) -> u32 {
    CAP + CAP_GAP + band_width(label) + EDGE
}

pub fn pad_hint_face(label: &str) -> UndoFace {
    let w = pad_hint_width(label);
    let mut rgba = vec![0u8; (w * HINT_H * 4) as usize];
    blit(
        &mut rgba,
        w,
        &glyph_cap(PAD_GLYPH),
        CAP,
        CAP,
        0,
        (HINT_H - CAP) / 2,
    );
    let text_w = band_width(label);
    let mut band = vec![0u8; (text_w * HINT_H * 4) as usize];
    if let Some(font) = text::label_font() {
        let layout = lettering::fit(font, label, text_w as f32, 1, LABEL_PX, LABEL_MIN_PX);
        text::draw_centred(&mut band, text_w, HINT_H, &layout, INK);
    }
    blit(&mut rgba, w, &band, text_w, HINT_H, CAP + CAP_GAP, 0);
    UndoFace { rgba, w, h: HINT_H }
}

pub fn tick_cap_face() -> UndoFace {
    UndoFace {
        rgba: glyph_cap(TICK_GLYPH),
        w: CAP,
        h: CAP,
    }
}
