//! The emulator's name printed on a core socket or chip: as big as the part allows, condensed as
//! chip markings are, on two lines when the name has two words and that prints it bigger.

use crate::text;

/// Glyphs drawn this narrow, as a chip's marking is printed.
const CONDENSE: f32 = 0.82;
/// From one line's baseline to the next, in ems: tight, as a marking's lines are.
const LEAD: f32 = 1.0;
/// Room under the last baseline for descenders, in ems.
const DESCENT: f32 = 0.24;

pub struct Marking {
    pub lines: Vec<String>,
    pub px: f32,
}

fn cap(px: f32) -> f32 {
    text::label_font().map_or(px * 0.71, |f| f.metrics('H', px).height as f32)
}

fn wide(line: &str, px: f32) -> f32 {
    text::label_font().map_or(f32::INFINITY, |f| {
        text::line_width(f, line, px, 0.0) * CONDENSE
    })
}

fn block(px: f32, lines: usize) -> f32 {
    cap(px) + LEAD * px * (lines as f32 - 1.0) + DESCENT * px
}

/// The biggest marking of `name` in `max_w` x `max_h`, one line or, split at a space, two.
pub fn fit(name: &str, max_w: f32, max_h: f32, max_px: f32, min_px: f32) -> Marking {
    let words: Vec<&str> = name.split_whitespace().collect();
    let mut px = max_px;
    while px > min_px {
        if wide(name, px) <= max_w && block(px, 1) <= max_h {
            return Marking {
                lines: vec![name.to_string()],
                px,
            };
        }
        if block(px, 2) <= max_h {
            let split = (1..words.len())
                .map(|i| (words[..i].join(" "), words[i..].join(" ")))
                .filter(|(a, b)| wide(a, px) <= max_w && wide(b, px) <= max_w)
                .min_by(|a, b| {
                    let longer = |s: &(String, String)| wide(&s.0, px).max(wide(&s.1, px));
                    longer(a).total_cmp(&longer(b))
                });
            if let Some((a, b)) = split {
                return Marking {
                    lines: vec![a, b],
                    px,
                };
            }
        }
        px -= 1.0;
    }
    Marking {
        lines: vec![name.to_string()],
        px: min_px,
    }
}

/// The marking's coverage on a `w` x `h` box, its block centred in it as `fit` measures it: the
/// capitals, the lines' lead and the room for descenders under the last.
pub fn coverage(w: u32, h: u32, m: &Marking) -> Vec<u8> {
    let mut out = vec![0u8; (w * h) as usize];
    let Some(font) = text::label_font() else {
        return out;
    };
    let Some(vm) = font.horizontal_line_metrics(m.px) else {
        return out;
    };
    let ww = (w as f32 / CONDENSE).ceil() as u32;
    let th = vm.new_line_size.ceil() as u32 + 2;
    let tmp_base = (th as f32 - vm.new_line_size) / 2.0 + vm.ascent;
    let lines = m.lines.len();
    let top = (h as f32 - block(m.px, lines)) / 2.0;
    for (i, line) in m.lines.iter().enumerate() {
        let layout = text::Layout {
            lines: vec![line.clone()],
            px: m.px,
            tracking: 0.0,
            lettering: None,
        };
        let cov = text::coverage(ww, th, &layout);
        let base = top + cap(m.px) + LEAD * m.px * i as f32;
        let shift = (base - tmp_base).round() as i32;
        for ty in 0..th as i32 {
            let y = ty + shift;
            if y < 0 || y >= h as i32 {
                continue;
            }
            for x in 0..w {
                // A box filter over the wide line's columns this narrow column covers.
                let (x0, x1) = (x as f32 / CONDENSE, (x + 1) as f32 / CONDENSE);
                let (mut sum, mut n) = (0.0f32, 0.0f32);
                let mut sx = x0.floor() as u32;
                while (sx as f32) < x1 && sx < ww {
                    let lo = x0.max(sx as f32);
                    let hi = x1.min(sx as f32 + 1.0);
                    let k = hi - lo;
                    sum += cov[(ty as u32 * ww + sx) as usize] as f32 * k;
                    n += k;
                    sx += 1;
                }
                if n > 0.0 {
                    let at = (y as u32 * w + x) as usize;
                    out[at] = out[at].max((sum / n).round() as u8);
                }
            }
        }
    }
    out
}
