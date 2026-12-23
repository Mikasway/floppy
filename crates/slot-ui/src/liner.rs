use crate::lettering::{self, Face, Size};
use crate::plate::{word_ink, UndoFace};

const PAPER: [u8; 3] = [0xf4, 0xf0, 0xe6];
const INK: [u8; 3] = [120, 108, 88];
const TILE_W: f32 = 46.0;
const TILE_H: f32 = 24.0;
const SHRINK: f32 = 0.6;

/// The pixel liner's side, wider and taller than any slip, and the height its pattern repeats at.
pub const PIXEL_SIDE: u32 = 400;
pub const PIXEL_PERIOD: u32 = 40;

/// The backing paper in the pixel style: the name in small capitals, level, every other row
/// shifted. Slips show a part of it at its own size.
pub fn pixel_liner_face() -> UndoFace {
    let size = Size { face: Face::Small, scale: 1 };
    let layout = lettering::fit_verbatim_at("FLOPPY.", f32::INFINITY, size);
    let (tw, th) = (56, PIXEL_PERIOD / 2);
    let word = lettering::mask(tw, th, &layout, size, None);
    let ink: [u8; 3] =
        std::array::from_fn(|c| (PAPER[c] as f32 + (INK[c] as f32 - PAPER[c] as f32) * 0.22) as u8);
    let mut rgba = Vec::with_capacity((PIXEL_SIDE * PIXEL_SIDE * 4) as usize);
    for y in 0..PIXEL_SIDE {
        for x in 0..PIXEL_SIDE {
            let tx = (x + y / th % 2 * tw / 2) % tw;
            let on = word[(y % th * tw + tx) as usize] > 0;
            let [r, g, b] = if on { ink } else { PAPER };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    UndoFace { rgba, w: PIXEL_SIDE, h: PIXEL_SIDE }
}

pub fn liner_face(w: u32, h: u32) -> UndoFace {
    let word = word_ink("floppy.", INK);
    let (sin, cos) = (-0.35f32).sin_cos();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (tx, ty) = (
                (x as f32).rem_euclid(TILE_W) - TILE_W / 2.0,
                (y as f32).rem_euclid(TILE_H) - TILE_H / 2.0,
            );
            let (rx, ry) = (tx * cos + ty * sin, -tx * sin + ty * cos);
            let (sx, sy) = (
                rx / SHRINK + word.w as f32 / 2.0,
                ry / SHRINK + word.h as f32 / 2.0,
            );
            let inside = sx >= 0.0 && sy >= 0.0 && sx < word.w as f32 && sy < word.h as f32;
            let cover = match inside {
                true => {
                    let i = (sy as u32 * word.w + sx as u32) as usize * 4 + 3;
                    word.rgba[i] as f32 / 255.0 * 0.22
                }
                false => 0.0,
            };
            for c in 0..3 {
                rgba.push((PAPER[c] as f32 + (INK[c] as f32 - PAPER[c] as f32) * cover) as u8);
            }
            rgba.push(255);
        }
    }
    UndoFace { rgba, w, h }
}
