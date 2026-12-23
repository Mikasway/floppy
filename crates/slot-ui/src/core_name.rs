//! The emulator's name on a core socket or chip in the pixel style: a face of its own over the
//! part's picture, so its letters are drawn at a whole scale whatever size the board makes it.

use crate::bitmaps::{GB_CHIP_H, GB_CHIP_W};
use crate::board::{Seats, CHIP_H, CHIP_W, SOCKET_H, SOCKET_W};
use crate::cart::CartFace;
use crate::lettering::{self, Face, Size};
use crate::text::Layout;

/// The sizes a name steps down through, the tallest capitals first.
const SIZES: [Size; 4] = [
    Size::S2X2,
    Size { face: Face::Tall, scale: 1 },
    Size { face: Face::Title, scale: 1 },
    Size { face: Face::Small, scale: 1 },
];
const INK: [u8; 3] = [0xf2, 0xf2, 0xf2];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CorePart {
    Socket,
    Chip,
}

/// `name` for a part of `seats` drawn at `zoom`, in a face the size of the part there. On a Game
/// Boy board (`turned`) the name reads upwards along the chip.
pub fn core_name_face(name: &str, seats: &Seats, zoom: f32, part: CorePart, turned: bool) -> CartFace {
    let (size, art, room, mid) = match (turned, part) {
        // The room and the middle of the part's flat, on its bitmap.
        (true, _) => (seats.chip_size, (GB_CHIP_W, GB_CHIP_H), (40.0, 82.0), 46.0),
        (false, CorePart::Socket) => (seats.socket_size, (SOCKET_W, SOCKET_H), (56.0, 37.0), 22.5),
        (false, CorePart::Chip) => (seats.chip_size, (CHIP_W, CHIP_H), (53.0, 34.0), 21.0),
    };
    let (w, h) = ((size.0 * zoom).round() as u32, (size.1 * zoom).round() as u32);
    let (kx, ky) = (w as f32 / art.0 as f32, h as f32 / art.1 as f32);
    let (mut rw, mut rh) = (room.0 * kx, room.1 * ky);
    if turned {
        std::mem::swap(&mut rw, &mut rh);
    }
    let (size, lines) = fit(name, rw, rh);
    let k = size.scale;
    let lw = lines.iter().map(|l| lettering::advance_px(size, l)).max().unwrap_or(0).max(1);
    let lh = size.cap_px() + (lines.len() as u32 - 1) * size.line_pitch() + 2 * k;
    let mut word = vec![0u8; (lw * lh * 4) as usize];
    let layout = Layout {
        lines,
        px: size.cap_px() as f32,
        tracking: 0.0,
        lettering: Some(size),
    };
    lettering::draw(&mut word, lw, lh, &layout, size, INK, None);
    let (fw, fh) = if turned { (lh, lw) } else { (lw, lh) };
    let x0 = (w as i32 - fw as i32) / 2;
    let y0 = (mid * ky).round() as i32 - fh as i32 / 2;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..lh {
        for x in 0..lw {
            let from = ((y * lw + x) * 4) as usize;
            let (px, py) = match turned {
                true => (x0 + y as i32, y0 + (lw - 1 - x) as i32),
                false => (x0 + x as i32, y0 + y as i32),
            };
            if word[from + 3] == 0 || px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                continue;
            }
            let at = ((py as u32 * w + px as u32) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&word[from..from + 4]);
        }
    }
    CartFace { rgba, w, h }
}

/// The biggest size `name` fits `w` x `h` at, whole or split in two at a space.
fn fit(name: &str, w: f32, h: f32) -> (Size, Vec<String>) {
    let words: Vec<String> = name.split_whitespace().map(str::to_uppercase).collect();
    let splits = (1..words.len()).map(|i| vec![words[..i].join(" "), words[i..].join(" ")]);
    let mut ways = vec![vec![words.join(" ")]];
    ways.extend(splits);
    let wide = |size: Size, lines: &[String]| {
        lines.iter().map(|l| lettering::advance_px(size, l)).max().unwrap_or(0)
    };
    for size in SIZES {
        let tall = |n: usize| size.cap_px() + (n as u32 - 1) * size.line_pitch();
        let best = ways
            .iter()
            .filter(|l| wide(size, l) as f32 <= w && tall(l.len()) as f32 <= h)
            .min_by_key(|l| (l.len(), wide(size, l)));
        if let Some(lines) = best {
            return (size, lines.clone());
        }
    }
    let size = SIZES[SIZES.len() - 1];
    let line = lettering::fit_ellipsized(name, w, size).lines;
    (size, if line.is_empty() { vec![String::new()] } else { line })
}
