use crate::cart::cart_box;
use crate::draw::{Canvas, Draw};
use crate::shelf::{box_size, Shelf};

pub const GRID_COLUMNS: usize = 4;
const GRID_ROWS: usize = 3;
const CELLS: usize = GRID_COLUMNS * GRID_ROWS;
const TOP: f32 = 54.0;
const HEIGHT: f32 = 318.0;
const EDGE: f32 = 20.0;
const GAP: f32 = 12.0;

pub fn shelf_grid_window(count: usize, selected: usize) -> std::ops::Range<usize> {
    let first = selected.min(count.saturating_sub(1)) / CELLS * CELLS;
    first..count.min(first + CELLS)
}

pub fn draw_shelf_grid(canvas: Canvas, shelf: &Shelf, out: &mut Vec<Draw>) {
    out.push(Draw::Rect {
        x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: [0.0, 0.0, 0.0, 0.72],
    });
    let cell_w = (canvas.w - 2.0 * EDGE) / GRID_COLUMNS as f32;
    let cell_h = HEIGHT / GRID_ROWS as f32;
    for (offset, i) in shelf_grid_window(shelf.carts.len(), shelf.index).enumerate() {
        let cart = &shelf.carts[i];
        let x = EDGE + (offset % GRID_COLUMNS) as f32 * cell_w;
        let y = TOP + canvas.inset_y() + (offset / GRID_COLUMNS) as f32 * cell_h;
        if i == shelf.index {
            let ink = if crate::text::pixel() {
                crate::hud::HUD_INK.map(|c| f32::from(c) / 255.0)
            } else {
                [0.92; 3]
            };
            let [r, g, b] = ink;
            let colour = [r, g, b, 0.85];
            let (w, h) = (cell_w - 6.0, cell_h - 6.0);
            for [dx, dy, w, h] in [
                [0.0, 0.0, w, 2.0], [0.0, h - 2.0, w, 2.0],
                [0.0, 2.0, 2.0, h - 4.0], [w - 2.0, 2.0, 2.0, h - 4.0],
            ] {
                out.push(Draw::Rect { x: x + 3.0 + dx, y: y + 3.0 + dy, w, h, colour });
            }
        }
        let boxed = shelf.wrapped(i);
        let (w, h) = if boxed.is_some() { box_size(cart.platform) } else { cart_box(cart.platform) };
        let (w, h) = (w as f32, h as f32);
        let above = if boxed.is_some() { 0.0 } else { crate::home::home_mould_of(cart).map_or(0.0, |m| m.top_share()) };
        let scale = ((cell_w - 2.0 * GAP) / w).min((cell_h - 2.0 * GAP) / (h * (1.0 - above)));
        let (w, h) = ((w * scale).round(), (h * scale).round());
        let x = (x + (cell_w - w) / 2.0).round();
        let y = (y + (cell_h - h * (1.0 + above)) / 2.0).round();
        if let Some(tex) = boxed {
            out.push(Draw::Tex { x, y, w, h, tex, alpha: 1.0 });
        } else {
            shelf.draw_cart_at(i, [x, y, w, h], out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_page_stays_aligned_and_can_end_with_one_game() {
        assert_eq!(shelf_grid_window(0, 0), 0..0);
        assert_eq!(shelf_grid_window(13, 11), 0..12);
        assert_eq!(shelf_grid_window(13, 12), 12..13);
        assert_eq!(shelf_grid_window(24, 23), 12..24);
    }
}
