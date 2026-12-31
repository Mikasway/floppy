//! The bar of the shelves with no game to put in: Music and the collections have no slot there.

use slot_gfx::{Canvas, Draw, TexId};

use crate::bitmaps::SLOT_W;
use crate::slot_chrome::{band_y, housing, MOUTH_H};

/// From the left edge of every console's slot picture, the bar is plain this far.
pub const PLAIN_W: u32 = 200;

/// `slot`: the slot's back and front, whichever console's. The bar is its plain end, laid side by
/// side.
pub fn draw_bare_bar(canvas: Canvas, slot: Option<(TexId, TexId)>, out: &mut Vec<Draw>) {
    let y = band_y(canvas);
    let Some((_, tex)) = slot else {
        return out.push(Draw::Rect { x: 0.0, y, w: canvas.w, h: MOUTH_H, colour: housing() });
    };
    let mut x = 0.0;
    while x < canvas.w {
        let w = (canvas.w - x).min(PLAIN_W as f32);
        let uv = [0.0, 0.0, w / SLOT_W as f32, 1.0];
        out.push(Draw::Part { x, y, w, h: MOUTH_H, tex, alpha: 1.0, uv });
        x += w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitmaps::SLOT_H;
    use crate::console_slot::ConsoleSlot;

    #[test]
    fn every_console_s_bar_is_plain_as_far_as_it_is_laid() {
        for (slot, light) in ConsoleSlot::ALL.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let [_, front] = slot.faces(light);
            for y in 0..SLOT_H as usize {
                let row = &front[y * SLOT_W as usize * 4..][..PLAIN_W as usize * 4];
                assert!(row.chunks_exact(4).all(|px| px == &row[..4]), "{slot:?} {light} row {y}");
            }
        }
    }
}
