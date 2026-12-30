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
/// The sizes of the heart and of the check beside the row's: the list's, their pixels stay whole.
const MARKS: [f32; 2] = [0.5, 0.5];
/// The marks keep off the frame of the chosen cell, and touch the cart beside them.
const MARK_EDGE: f32 = 6.0;
const MARK_OVER: f32 = 4.0;
/// A gift whose box is not drawn yet, and how much of a box's picture is empty at its top.
const VEIL: [f32; 4] = [0.22, 0.22, 0.24, 1.0];
const OVER_BOX: f32 = 0.146;

pub fn shelf_grid_window(count: usize, selected: usize) -> std::ops::Range<usize> {
    let first = selected.min(count.saturating_sub(1)) / CELLS * CELLS;
    first..count.min(first + CELLS)
}

/// The pages next to the one of `selected`, past the ends too: the next first.
pub fn shelf_grid_beside(count: usize, selected: usize) -> [std::ops::Range<usize>; 2] {
    let here = shelf_grid_window(count, selected);
    let next = if here.end < count { here.end } else { 0 };
    let before = here.start.checked_sub(1).unwrap_or(count.saturating_sub(1));
    [next, before].map(|at| shelf_grid_window(count, at))
}

/// The game a row further down, or up, in the same column: round past the ends, and the last game
/// where the last row stops short of the column.
pub fn shelf_grid_step(count: usize, selected: usize, down: bool) -> usize {
    let rows = count.div_ceil(GRID_COLUMNS).max(1);
    let row = (selected / GRID_COLUMNS + if down { 1 } else { rows - 1 }) % rows;
    (row * GRID_COLUMNS + selected % GRID_COLUMNS).min(count.saturating_sub(1))
}

/// `shake` px aside while the shelf refuses something. `gift` says which games are still to be
/// unwrapped: nothing of them shows before their box is there.
pub fn draw_shelf_grid(canvas: Canvas, shelf: &Shelf, shake: f32, gift: &dyn Fn(usize) -> bool, out: &mut Vec<Draw>) {
    out.push(Draw::Rect {
        x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: [0.0, 0.0, 0.0, crate::readable::veil(0.72)],
    });
    let cell_w = (canvas.w - 2.0 * EDGE) / GRID_COLUMNS as f32;
    let cell_h = HEIGHT / GRID_ROWS as f32;
    for (offset, i) in shelf_grid_window(shelf.carts.len(), shelf.index).enumerate() {
        let cart = &shelf.carts[i];
        let x = EDGE + shake.round() + (offset % GRID_COLUMNS) as f32 * cell_w;
        let y = TOP + canvas.inset_y() + (offset / GRID_COLUMNS) as f32 * cell_h;
        if i == shelf.index {
            let ink = crate::quick_menu::row_ink(true).map(|c| f32::from(c) / 255.0);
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
        let gift = boxed.is_some() || gift(i);
        let (w, h) = if gift { box_size(cart.platform) } else { cart_box(cart.platform) };
        let (w, h) = (w as f32, h as f32);
        let above = if gift { 0.0 } else { shelf.mould(i).map_or(0.0, |m| m.top_share()) };
        let scale = ((cell_w - 2.0 * GAP) / w).min((cell_h - 2.0 * GAP) / (h * (1.0 - above)));
        let (w, h) = ((w * scale).round(), (h * scale).round());
        let cell_x = x;
        let x = (x + (cell_w - w) / 2.0).round();
        let y = (y + (cell_h - h * (1.0 + above)) / 2.0).round();
        if let Some(tex) = boxed {
            out.push(Draw::Tex { x, y, w, h, tex, alpha: 1.0 });
        } else if gift {
            let over = (h * OVER_BOX).round();
            out.push(Draw::Rect { x, y: y + over, w, h: h - over, colour: VEIL });
        } else {
            shelf.draw_cart_at(i, [x, y, w, h], out);
            draw_marks(shelf, i, [x, y + h, w], [cell_x, cell_x + cell_w], out);
        }
    }
}

/// The heart at the foot of the cart on its left, the check on its right, as far out as the cell
/// lets them: a title is never down there.
fn draw_marks(shelf: &Shelf, i: usize, [x, foot, w]: [f32; 3], [left, right]: [f32; 2], out: &mut Vec<Draw>) {
    let marks = shelf.marks(i).into_iter().zip(shelf.mark_faces()).zip(MARKS);
    for (n, ((has, face), size)) in marks.enumerate() {
        let (true, Some((tex, mw, mh))) = (has, face) else {
            continue;
        };
        let (mw, mh) = (mw * size, mh * size);
        let x = match n {
            0 => (x + MARK_OVER - mw).max(left + MARK_EDGE),
            _ => (x + w - MARK_OVER).min(right - MARK_EDGE - mw),
        };
        out.push(Draw::Tex { x: x.round(), y: (foot + MARK_EDGE - mh).round(), w: mw, h: mh, tex, alpha: 1.0 });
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

    #[test]
    fn the_pages_beside_go_round_the_shelf() {
        assert_eq!(shelf_grid_beside(0, 0), [0..0, 0..0]);
        assert_eq!(shelf_grid_beside(5, 3), [0..5, 0..5]);
        assert_eq!(shelf_grid_beside(30, 11), [12..24, 24..30]);
        assert_eq!(shelf_grid_beside(30, 29), [0..12, 12..24]);
    }

    #[test]
    fn a_step_never_leaves_the_shelf_and_only_a_short_last_row_moves_the_column() {
        assert_eq!(shelf_grid_step(0, 0, true), 0);
        for count in 1..30 {
            for (from, down) in (0..count).flat_map(|i| [(i, true), (i, false)]) {
                let to = shelf_grid_step(count, from, down);
                assert!(to < count);
                assert!(to % 4 == from % 4 || to == count - 1, "{from} of {count} to {to}");
            }
        }
    }
}
