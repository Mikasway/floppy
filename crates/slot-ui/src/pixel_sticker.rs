//! The About label in the pixel style, drawn at the size it is shown: the label's own shape and
//! facts, every line in the menus' small capitals and nothing stretched to the screen.

use crate::icon::CHECK_INK;
use crate::lettering::{self, Size};
use crate::plate::UndoFace;
use crate::sticker::{
    head_rows, model_name, split_check, version_lines, Canvas, StickerFields, BLACK, COPYRIGHT,
    CREDITS, HOME, MADE, MAKERS, READY, STICKER_MARGIN, STICKER_W, UNKNOWN, WHITE,
};

const H: u32 = 376;
const MARGIN: u32 = 16;
/// The white panel's left edge, its top and its height.
const PANEL: (u32, u32, u32) = (202, 12, 114);
/// A line of the small print to the next one's.
const PITCH: u32 = 16;
/// Half the notch's flat, and its height: its sides go out a square a row.
const NOTCH: (u32, u32) = (60, 32);

pub struct Line {
    pub x: u32,
    pub y: u32,
    pub size: Size,
    pub text: String,
}

/// The label's width on a screen `canvas_w` wide.
fn width(canvas_w: u32) -> u32 {
    canvas_w.saturating_sub(2 * STICKER_MARGIN as u32).min(STICKER_W) & !1
}

/// `text` over as many lines as it takes, whole words, each within `room`.
fn wrapped(text: &str, room: u32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split_whitespace() {
        let last = out.last_mut().expect("starts with one line");
        let longer = format!("{last} {word}");
        let longer = longer.trim_start();
        match lettering::advance_px(Size::S2X2, longer) <= room || last.is_empty() {
            true => *last = longer.to_string(),
            false => out.push(word.to_string()),
        }
    }
    out
}

/// Every line of the label but the panel's serial, where it is printed.
pub fn pixel_sticker_layout(f: &StickerFields, canvas_w: u32) -> Vec<Line> {
    let w = width(canvas_w);
    let small = Size::S2X2;
    let right = w - MARGIN;
    let left = |y: u32, text: &str| Line { x: MARGIN, y, size: small, text: text.to_string() };
    let at_right = |y: u32, size: Size, text: &str| Line {
        x: right - lettering::pen_px(size, text),
        y,
        size,
        text: text.to_string(),
    };
    let mut out = Vec::new();
    // Beside the panel: each fact's name, its value under it.
    let mut y = PANEL.1 + 4;
    for row in head_rows(f) {
        let (name, value) = match row.split_once(" : ") {
            Some(parts) => parts,
            None => row.rsplit_once(' ').unwrap_or((&row, "")),
        };
        out.push(left(y, name));
        out.push(left(y + PITCH, value));
        y += 2 * PITCH + 6;
    }
    let mut y = PANEL.1 + PANEL.2 + 16;
    let ready = left(y + 6, READY);
    let room = right - ready.x - lettering::advance_px(small, READY) - 24;
    out.push(ready);
    let name = match model_name(f.model) {
        Some(name) => format!("ANBERNIC {name}"),
        None => UNKNOWN.to_string(),
    };
    let size = [Size::T3X2, Size::T2X2, small]
        .into_iter()
        .find(|s| lettering::advance_px(*s, &name) <= room)
        .unwrap_or(small);
    let name = lettering::fit_ellipsized(&name, room as f32, size).lines.concat();
    out.push(at_right(y, size, &name));
    y += 34;
    for (line, made) in MAKERS.into_iter().zip(MADE) {
        out.push(left(y, line));
        out.push(at_right(y, small, made));
        y += PITCH;
    }
    y += 10;
    for line in wrapped(&CREDITS.join(" "), w - 2 * MARGIN) {
        out.push(left(y, &line));
        y += PITCH;
    }
    y += 6;
    out.push(left(y, &format!("SLOT {}", COPYRIGHT.replace('\u{a9}', "(C)"))));
    out.push(left(y + PITCH, HOME));
    // On the two feet either side of the notch.
    let foot = (w / 2 - NOTCH.0 - NOTCH.1 - 2 * MARGIN) as f32;
    let mut feet = version_lines(f).into_iter();
    let mut next = || {
        let line = feet.next().unwrap_or_default();
        lettering::fit_ellipsized(&line, foot, small).lines.concat()
    };
    out.push(left(H - 26, &next()));
    out.push(at_right(H - 26, small, &next()));
    out.retain(|l| !l.text.is_empty());
    out
}

pub fn pixel_sticker_face(f: &StickerFields, canvas_w: u32) -> UndoFace {
    let w = width(canvas_w);
    let mut c = Canvas::blank(w, H);
    stepped_box(&mut c, 0, 0, w, H, BLACK);
    for row in (0..NOTCH.1).step_by(2) {
        let half = NOTCH.0 + row;
        for y in 0..2 {
            for x in w / 2 - half..w / 2 + half {
                c.set(x, H - NOTCH.1 + row + y, [0; 3], 0);
            }
        }
    }
    let (px, py, ph) = PANEL;
    let pw = w - MARGIN - px;
    stepped_box(&mut c, px, py, pw, ph, WHITE);
    c.barcode(px, pw, py + 12, 62, &format!("SLOT-{}", f.serial));
    for line in pixel_sticker_layout(f, canvas_w) {
        let ink = if MAKERS.contains(&line.text.as_str()) { CHECK_INK } else { WHITE };
        put(&mut c, &line, ink);
    }
    // The serial and its check digit in a box of its own.
    let (body, check) = split_check(f.serial);
    let size = Size::T3X2;
    let (bw, cw) = (lettering::advance_px(size, body), lettering::pen_px(size, check));
    let boxed = cw + 12;
    let x = (px + (pw - (bw + 10 + boxed).min(pw)) / 2) & !1;
    let y = py + 84;
    let line = |x: u32, text: &str| Line { x, y, size, text: text.to_string() };
    put(&mut c, &line(x, body), BLACK);
    c.outline((x + bw + 10) as f32, (y - 4) as f32, boxed as f32, 28.0, 2.0, BLACK);
    put(&mut c, &line(x + bw + 10 + 6, check), BLACK);
    UndoFace { rgba: c.px, w, h: H }
}

/// A box whose corners go in two of the lettering's squares.
fn stepped_box(c: &mut Canvas, x: u32, y: u32, w: u32, h: u32, ink: [u8; 3]) {
    for (inset, from) in [(4, 0), (2, 2), (0, 4)] {
        c.rect(x + inset, y + from, w - 2 * inset, h - 2 * from, ink);
    }
}

fn put(c: &mut Canvas, line: &Line, ink: [u8; 3]) {
    let layout = lettering::fit_verbatim_at(&line.text, f32::INFINITY, line.size);
    let (w, k) = (lettering::advance_px(line.size, &line.text), line.size.scale);
    // Room for an accent, a tail and the shadow; the capitals' top is where `cap_top` says.
    let h = line.size.cap_px() + 10 * k;
    let mut word = vec![0u8; (w * h * 4) as usize];
    lettering::draw(&mut word, w, h, &layout, line.size, ink, Some(0.0));
    let top = lettering::cap_top(line.size, h, 1) as u32;
    for y in 0..h {
        for x in 0..w {
            let at = ((y * w + x) * 4) as usize;
            if word[at + 3] > 0 {
                c.set(line.x + x, line.y + y - top, [word[at], word[at + 1], word[at + 2]], 255);
            }
        }
    }
}
