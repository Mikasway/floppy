use crate::pixel_brand::FLOPPY;
use crate::plate::UndoFace;

const PAPER: [u8; 3] = [0xf4, 0xf0, 0xe6];
const INK: [u8; 3] = [120, 108, 88];
/// How much of the ink the paper takes.
const FAINT: f32 = 0.22;

/// The pixel liner's side, wider and taller than any slip, and the height its pattern repeats at.
pub const PIXEL_SIDE: u32 = 400;
pub const PIXEL_PERIOD: u32 = 40;

/// Whether the mark has ink at this square, counted from its top left.
fn inked(x: f32, y: f32) -> bool {
    x >= 0.0
        && y >= 0.0
        && FLOPPY.get(y as usize).and_then(|row| row.as_bytes().get(x as usize)) == Some(&b'#')
}

fn paper(cover: f32) -> [u8; 4] {
    let [r, g, b] = std::array::from_fn(|c| {
        (PAPER[c] as f32 + (INK[c] as f32 - PAPER[c] as f32) * FAINT * cover) as u8
    });
    [r, g, b, 255]
}

/// The backing paper in the pixel style: the mark, level, every other row shifted. Slips show a
/// part of it at its own size.
pub fn pixel_liner_face() -> UndoFace {
    let (tw, th) = (56, PIXEL_PERIOD / 2);
    let (left, top) = ((tw - FLOPPY[0].len() as u32) / 2, (th - FLOPPY.len() as u32) / 2);
    let mut rgba = Vec::with_capacity((PIXEL_SIDE * PIXEL_SIDE * 4) as usize);
    for y in 0..PIXEL_SIDE {
        for x in 0..PIXEL_SIDE {
            let tx = (x + y / th % 2 * tw / 2) % tw;
            let on = inked(tx as f32 - left as f32, (y % th) as f32 - top as f32);
            rgba.extend_from_slice(&paper(if on { 1.0 } else { 0.0 }));
        }
    }
    UndoFace { rgba, w: PIXEL_SIDE, h: PIXEL_SIDE }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first mark of the pixel liner reads as the mark, with nothing after it.
    #[test]
    fn the_pixel_paper_shows_the_mark_without_a_dot() {
        let f = pixel_liner_face();
        let row = |y: u32| -> String {
            let inked = |x: u32| f.rgba[((y * f.w + x) * 4) as usize] != PAPER[0];
            (0..56).map(|x| if inked(x) { '#' } else { '.' }).collect()
        };
        for y in 0..20 {
            let word = (y as usize).checked_sub(6).and_then(|r| FLOPPY.get(r));
            assert_eq!(row(y).get(7..48), Some(word.copied().unwrap_or(&".".repeat(41))), "row {y}");
            assert_eq!(row(y)[48..], ".".repeat(8), "row {y}");
        }
    }

}
