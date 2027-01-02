//! The label of a game whose cartridge form the player chose: it may have been printed for another
//! one, and is laid whole in the well rather than cut to it. What it leaves bare takes its own
//! colour, darker.

use std::path::Path;

use crate::art;
use crate::lanczos::{cover_lanczos, label_rgba_at};

/// The share of a label its well may cut and still show it all: a scan's own edge.
const CUT_MAX: f32 = 0.03;

pub fn whole_cover(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (rgba, sw, sh) = art::decode(path)?;
    whole_rgba(rgba, (sw, sh), (w, h))
}

/// `whole_cover` of a label already read.
pub fn whole_cover_bytes(png: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let (rgba, sw, sh) = art::decode_png_bytes(png)?;
    whole_rgba(rgba, (sw, sh), (w, h))
}

pub fn whole_rgba(mut rgba: Vec<u8>, (sw, sh): (u32, u32), (w, h): (u32, u32)) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 || w == 0 || h == 0 {
        return None;
    }
    let (across, down) = (w as f32 / sw as f32, h as f32 / sh as f32);
    if 1.0 - across.min(down) / across.max(down) <= CUT_MAX {
        return label_rgba_at(&rgba, sw, sh, w, h, 0.5);
    }
    let ground = ground_of(&rgba)?;
    flatten(&mut rgba, ground);
    let scale = across.min(down);
    let side = |n: u32, most: u32| ((n as f32 * scale).round() as u32).clamp(1, most);
    let (aw, ah) = (side(sw, w), side(sh, h));
    let picture = cover_lanczos(&rgba, sw, sh, aw, ah)?;
    let mut out = [ground[0], ground[1], ground[2], 255].repeat((w * h) as usize);
    let (x0, y0) = ((w - aw) / 2, (h - ah) / 2);
    let row = (aw * 4) as usize;
    for (y, line) in picture.chunks_exact(row).enumerate() {
        let at = (((y0 + y as u32) * w + x0) * 4) as usize;
        out[at..at + row].copy_from_slice(line);
    }
    Some(out)
}

/// The picture's own colour, darker: what is seen of it, on average.
pub fn ground_of(rgba: &[u8]) -> Option<[u8; 3]> {
    let mut sum = [0u64; 3];
    let mut seen = 0;
    for px in rgba.chunks_exact(4) {
        let a = u64::from(px[3]);
        for (s, c) in sum.iter_mut().zip(px) {
            *s += u64::from(*c) * a;
        }
        seen += a;
    }
    (seen > 0).then(|| sum.map(|s| (s * 9 / (seen * 20)) as u8))
}

/// Before it is shrunk: the colour hidden under see-through pixels would show around the rest.
pub fn flatten(rgba: &mut [u8], ground: [u8; 3]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        for (c, g) in px.iter_mut().zip(ground) {
            *c = ((u32::from(*c) * a + u32::from(g) * (255 - a) + 127) / 255) as u8;
        }
        px[3] = 255;
    }
}
