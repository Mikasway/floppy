//! The cover of a collection as a poster stood in its crate: the whole picture on a sheet of paper.

use std::path::Path;

use crate::art::{box_average, decode};
use crate::plate::UndoFace;

/// The most the picture takes: with its paper it stands in the narrowest crate, under the header.
const MOST: (u32, u32) = (152, 68);
const RIM: u32 = 2;
const PAPER: u32 = 4;
/// What of the paper is down behind the front of the crate.
pub(crate) const FOOT: u32 = 8;

pub fn crate_poster_face(path: &Path) -> Option<UndoFace> {
    let (src, sw, sh) = decode(path)?;
    let scale = (MOST.0 as f32 / sw as f32).min(MOST.1 as f32 / sh as f32);
    // Even: it stands on pixels of two.
    let even = |side: u32, most: u32| ((side as f32 * scale / 2.0).round() as u32 * 2).clamp(2, most);
    let (pw, ph) = (even(sw, MOST.0), even(sh, MOST.1));
    let edge = RIM + PAPER;
    let (w, h) = (pw + 2 * edge, ph + edge + PAPER + FOOT);
    let (sx, sy) = (sw as f32 / pw as f32, sh as f32 / ph as f32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let paper = if x < RIM || x >= w - RIM || y < RIM { [0x12, 0x10, 0x18] } else { [0xf7, 0xed, 0xd0] };
            let picture = (edge..edge + pw).contains(&x) && (edge..edge + ph).contains(&y);
            let [r, g, b, a] = match picture {
                true => {
                    let (u, v) = ((x - edge) as f32 * sx, (y - edge) as f32 * sy);
                    box_average(&src, sw, sh, u, v, u + sx, v + sy)
                }
                false => [0; 4],
            };
            let over = |c: u8, p: u8| ((u32::from(c) * u32::from(a) + u32::from(p) * (255 - u32::from(a))) / 255) as u8;
            rgba.extend_from_slice(&[over(r, paper[0]), over(g, paper[1]), over(b, paper[2]), 0xff]);
        }
    }
    Some(UndoFace { rgba, w, h })
}
