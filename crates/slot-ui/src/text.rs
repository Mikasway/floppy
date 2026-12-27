use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use fontdue::{Font, FontSettings, Metrics};

const LABEL_TTF: &[u8] = include_bytes!("../assets/label.ttf");
const PIXEL_TTF: &[u8] = include_bytes!("../assets/pixel.ttf");

static PIXEL: AtomicBool = AtomicBool::new(false);

/// Pixel mode draws every label in a pixel font with hard edges. Faces already drawn keep the
/// old letters, so slot starts again when the setting changes.
pub fn set_pixel(on: bool) {
    PIXEL.store(on, Ordering::Relaxed);
}

pub fn pixel() -> bool {
    PIXEL.load(Ordering::Relaxed)
}

/// The pixel font's em is this many of its pixels: drawn at this size each lands on one screen
/// pixel, every edge on the grid.
pub const PIXEL_EM: f32 = 14.0;

/// `px`, in pixel mode the nearest size at which every pixel of the font is a whole square.
pub fn whole_px(px: f32) -> f32 {
    match pixel() {
        true => (px / PIXEL_EM).round().max(1.0) * PIXEL_EM,
        false => px,
    }
}

/// A glyph of the label font. In pixel mode it is drawn at the font's own pixel size and blown
/// up square by square, so its edges stay hard at any size instead of blurring or closing up.
pub fn glyph(font: &Font, ch: char, px: f32) -> (Metrics, Vec<u8>) {
    if !pixel() {
        return font.rasterize(ch, px);
    }
    let (nm, native) = font.rasterize(ch, PIXEL_EM);
    let m = font.metrics(ch, px);
    (m, blown_up(&nm, &native, &m, px / PIXEL_EM))
}

fn blown_up(nm: &Metrics, native: &[u8], m: &Metrics, scale: f32) -> Vec<u8> {
    let mut cov = vec![0u8; m.width * m.height];
    for y in 0..m.height {
        // Up from the baseline, in the font's own pixels, then the native row from the top.
        let up = (m.ymin as f32 + (m.height - y) as f32 - 0.5) / scale - nm.ymin as f32;
        if up < 0.0 || up as usize >= nm.height {
            continue;
        }
        let row = nm.height - 1 - up as usize;
        for x in 0..m.width {
            let across = (m.xmin as f32 + x as f32 + 0.5) / scale - nm.xmin as f32;
            if across < 0.0 || across as usize >= nm.width {
                continue;
            }
            if native[row * nm.width + across as usize] >= 128 {
                cov[y * m.width + x] = 255;
            }
        }
    }
    cov
}

pub struct Layout {
    pub lines: Vec<String>,
    pub px: f32,
    pub tracking: f32,
    /// Set when the lines are in one of pixel mode's bitmap fonts ([`crate::lettering`]):
    /// they are then drawn and measured in it, `px` and `tracking` unused.
    pub lettering: Option<crate::lettering::Size>,
}

/// The pixel font whatever the label mode: the footer's clock and percent are always pixel art.
pub fn pixel_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| Font::from_bytes(PIXEL_TTF, FontSettings::default()).ok())
        .as_ref()
}

pub fn label_font() -> Option<&'static Font> {
    static PIXEL_FONT: OnceLock<Option<Font>> = OnceLock::new();
    match pixel() {
        true => PIXEL_FONT
            .get_or_init(|| Font::from_bytes(PIXEL_TTF, FontSettings::default()).ok())
            .as_ref(),
        false => plain_font(),
    }
}

/// The normal style's font whatever the style: it has letters the bitmap fonts lack.
pub(crate) fn plain_font() -> Option<&'static Font> {
    static LABEL: OnceLock<Option<Font>> = OnceLock::new();
    LABEL
        .get_or_init(|| Font::from_bytes(LABEL_TTF, FontSettings::default()).ok())
        .as_ref()
}

pub fn fit(
    font: &Font,
    text: &str,
    max_w: f32,
    max_lines: usize,
    max_px: f32,
    min_px: f32,
) -> Layout {
    fit_box(font, text, max_w, f32::INFINITY, max_lines, max_px, min_px)
}

#[allow(clippy::too_many_arguments)]
pub fn fit_box(
    font: &Font,
    text: &str,
    max_w: f32,
    max_h: f32,
    max_lines: usize,
    max_px: f32,
    min_px: f32,
) -> Layout {
    let upper = crate::i18n::tr(text).to_uppercase();
    fit_upper(font, upper, max_w, max_h, max_lines, max_px, min_px)
}

/// [`fit`] for words that are never translated: a name the player typed.
pub fn fit_verbatim(
    font: &Font,
    text: &str,
    max_w: f32,
    max_lines: usize,
    max_px: f32,
    min_px: f32,
) -> Layout {
    let upper = text.to_uppercase();
    fit_upper(font, upper, max_w, f32::INFINITY, max_lines, max_px, min_px)
}

#[allow(clippy::too_many_arguments)]
fn fit_upper(
    font: &Font,
    upper: String,
    max_w: f32,
    max_h: f32,
    max_lines: usize,
    max_px: f32,
    min_px: f32,
) -> Layout {
    let mut px = max_px;
    while px > min_px {
        let tracking = tracking_for(px);
        let lines = wrap(font, &upper, px, tracking, max_w, false);
        if lines.len() <= max_lines
            && lines
                .iter()
                .all(|l| line_width(font, l, px, tracking) <= max_w)
            && block_height(font, px, lines.len()) <= max_h
        {
            return Layout {
                lines,
                px,
                tracking,
                lettering: None,
            };
        }
        px -= 1.0;
    }
    let tracking = tracking_for(min_px);
    Layout {
        lines: wrap(font, &upper, min_px, tracking, max_w, true)
            .into_iter()
            .take(max_lines)
            .collect(),
        px: min_px,
        tracking,
        lettering: None,
    }
}

pub fn fit_even(font: &Font, text: &str, max_w: f32, max_px: f32, min_px: f32) -> Layout {
    let text = &*crate::i18n::tr(text);
    let upper = text.to_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    let mut px = max_px;
    while px >= min_px {
        let tracking = tracking_for(px);
        let width = |ws: &[&str]| line_width(font, &ws.join(" "), px, tracking);
        if width(&words) <= max_w {
            return Layout {
                lines: vec![words.join(" ")],
                px,
                tracking,
                lettering: None,
            };
        }
        let alone = |i: usize| words.len() > 2 && i == words.len() - 1;
        let split = (1..words.len())
            .filter(|&i| width(&words[..i]) <= max_w && width(&words[i..]) <= max_w)
            .min_by(|&a, &b| {
                let longer = |i: usize| width(&words[..i]).max(width(&words[i..]));
                (alone(a), longer(a))
                    .partial_cmp(&(alone(b), longer(b)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(i) = split {
            return Layout {
                lines: vec![words[..i].join(" "), words[i..].join(" ")],
                px,
                tracking,
                lettering: None,
            };
        }
        px -= 1.0;
    }
    fit(font, text, max_w, 2, min_px, min_px)
}

pub fn draw_centred(dst: &mut [u8], dst_w: u32, dst_h: u32, layout: &Layout, colour: [u8; 3]) {
    if let Some(size) = layout.lettering {
        return crate::lettering::draw(dst, dst_w, dst_h, layout, size, colour, None);
    }
    for (i, a) in coverage(dst_w, dst_h, layout).into_iter().enumerate() {
        if a > 0 {
            blend(&mut dst[i * 4..i * 4 + 4], a as u32, colour);
        }
    }
}

pub fn draw_left(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    layout: &Layout,
    pen: f32,
    colour: [u8; 3],
) {
    if let Some(size) = layout.lettering {
        return crate::lettering::draw(dst, dst_w, dst_h, layout, size, colour, Some(pen));
    }
    for (i, a) in coverage_left(dst_w, dst_h, layout, pen)
        .into_iter()
        .enumerate()
    {
        if a > 0 {
            blend(&mut dst[i * 4..i * 4 + 4], a as u32, colour);
        }
    }
}

pub fn coverage(dst_w: u32, dst_h: u32, layout: &Layout) -> Vec<u8> {
    coverage_from(dst_w, dst_h, layout, None)
}

pub fn coverage_left(dst_w: u32, dst_h: u32, layout: &Layout, pen: f32) -> Vec<u8> {
    coverage_from(dst_w, dst_h, layout, Some(pen))
}

fn coverage_from(dst_w: u32, dst_h: u32, layout: &Layout, left: Option<f32>) -> Vec<u8> {
    if let Some(size) = layout.lettering {
        return crate::lettering::mask(dst_w, dst_h, layout, size, left);
    }
    let mut out = vec![0u8; (dst_w * dst_h) as usize];
    let Some(font) = label_font() else { return out };
    let Some(vm) = font.horizontal_line_metrics(layout.px) else {
        return out;
    };
    let line_h = vm.new_line_size;
    let block_h = line_h * layout.lines.len() as f32;
    let mut baseline = (dst_h as f32 - block_h) / 2.0 + vm.ascent;

    for line in &layout.lines {
        let mut pen = left.unwrap_or_else(|| {
            (dst_w as f32 - line_width(font, line, layout.px, layout.tracking)) / 2.0
        });
        for ch in line.chars() {
            let (m, cov) = glyph(font, ch, layout.px);
            stamp(
                &mut out,
                dst_w,
                dst_h,
                (pen + m.xmin as f32).round() as i32,
                (baseline - (m.height as f32 + m.ymin as f32)).round() as i32,
                &cov,
                m.width as u32,
                m.height as u32,
            );
            pen += m.advance_width + layout.tracking;
        }
        baseline += line_h;
    }
    out
}

fn block_height(font: &Font, px: f32, lines: usize) -> f32 {
    match font.horizontal_line_metrics(px) {
        Some(vm) => vm.new_line_size * lines as f32,
        None => 0.0,
    }
}

pub fn line_width(font: &Font, line: &str, px: f32, tracking: f32) -> f32 {
    let mut w = 0.0;
    let mut n = 0;
    for ch in line.chars() {
        w += font.metrics(ch, px).advance_width;
        n += 1;
    }
    w + tracking * (n as f32 - 1.0).max(0.0)
}

pub(crate) fn tracking_for(px: f32) -> f32 {
    (px * 0.10).round()
}

fn wrap(
    font: &Font,
    text: &str,
    px: f32,
    tracking: f32,
    max_w: f32,
    break_words: bool,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let parts = if break_words {
            break_word(font, word, px, tracking, max_w)
        } else {
            vec![word.to_string()]
        };
        for part in parts {
            let joined = if line.is_empty() {
                part.clone()
            } else {
                format!("{line} {part}")
            };
            if line.is_empty() || line_width(font, &joined, px, tracking) <= max_w {
                line = joined;
            } else {
                lines.push(std::mem::take(&mut line));
                line = part;
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn break_word(font: &Font, word: &str, px: f32, tracking: f32, max_w: f32) -> Vec<String> {
    if line_width(font, word, px, tracking) <= max_w {
        return vec![word.to_string()];
    }
    let mut parts = Vec::new();
    let mut part = String::new();
    for ch in word.chars() {
        part.push(ch);
        if line_width(font, &part, px, tracking) > max_w && part.chars().count() > 1 {
            part.pop();
            parts.push(std::mem::take(&mut part));
            part.push(ch);
        }
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

#[allow(clippy::too_many_arguments)]
fn stamp(dst: &mut [u8], dst_w: u32, dst_h: u32, x: i32, y: i32, cov: &[u8], gw: u32, gh: u32) {
    for gy in 0..gh {
        let dy = y + gy as i32;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        for gx in 0..gw {
            let dx = x + gx as i32;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let i = (dy as u32 * dst_w + dx as u32) as usize;
            dst[i] = dst[i].max(cov[(gy * gw + gx) as usize]);
        }
    }
}

fn blend(px: &mut [u8], a: u32, colour: [u8; 3]) {
    let under = px[3] as u32 * (255 - a) / 255;
    let out = a + under;
    for c in 0..3 {
        px[c] = ((colour[c] as u32 * a + px[c] as u32 * under + out / 2) / out) as u8;
    }
    px[3] = out as u8;
}
