//! Where a boxed cart's lid and board rest as the core picker opens it, so that neither is ever
//! stretched: each keeps the shape it is drawn at from the shelf to rest. A cart wider than tall
//! opens upward as the GBA's does, its front lifted above its board; a taller one (the NES's, the
//! Game Gear's) opens like a book, its front beside its board.
//!
//! Ported from slot-for-android (Baggio94/slot-for-android, GPL-3.0, crates/slot-ui/src/board.rs:
//! `opens_upward`, `fit_in`, `lid_rest_body`, `pak_rest_size`, `board_layout_body`, `lid_toward`,
//! `board_toward`), on Floppy's canvas and board sizes. A DS card keeps its own opening
//! (`board_from_card`), a GBA cart and a pak theirs.

use slot_gfx::Canvas;
use slot_store::Platform;

use crate::bitmaps::board_size;
use crate::board::{lerp, lift_of, slide_of, Placed, BOARD_Y, LID_TURN, SLIDE_UP};
use crate::cart::cart_box;
use crate::draw::OUT_H;

/// Room for the front of a cart that opens upward, above its board, and for the board under it
/// from the GBA board's top.
const UP_LID: (f32, f32) = (160.0, 81.0);
const UP_LID_Y: f32 = 30.0;
const UP_BOARD: (f32, f32) = (372.0, 220.0);

/// A cart that opens like a book: its front this wide, a gap, its board at most this big.
const BOOK_LID_W: f32 = 168.0;
const BOOK_GAP: f32 = 40.0;
const BOOK_BOARD: (f32, f32) = (360.0, 300.0);

/// A cart wider than tall opens upward, as the GBA's does; a taller one like a book.
pub fn opens_upward(platform: Platform) -> bool {
    let (w, h) = board_size(platform);
    w > h
}

/// The largest `(w, h)` of `size`'s shape that fits in `room`.
pub fn fit_in((cw, ch): (u32, u32), (w, h): (f32, f32)) -> (f32, f32) {
    let k = (w / cw as f32).min(h / ch as f32);
    (cw as f32 * k, ch as f32 * k)
}

/// Where a boxed cart's front rests, at the shut cart's own shape.
pub fn lid_rest_boxed(canvas: Canvas, platform: Platform) -> Placed {
    let (cw, ch) = cart_box(platform);
    if opens_upward(platform) {
        let (w, h) = fit_in((cw, ch), UP_LID);
        return Placed {
            x: canvas.centred(w),
            y: UP_LID_Y + canvas.inset_y(),
            w,
            h,
        };
    }
    let w = BOOK_LID_W;
    let h = w * ch as f32 / cw as f32;
    let (board_w, _) = fit_in(board_size(platform), BOOK_BOARD);
    Placed {
        x: (canvas.w - w - BOOK_GAP - board_w) / 2.0,
        y: (OUT_H as f32 - 120.0 - h) / 2.0 + 40.0 + canvas.inset_y(),
        w,
        h,
    }
}

/// Where a boxed cart's board (and what it lies in) rests, at the shape it is drawn at.
pub fn board_rest_boxed(canvas: Canvas, platform: Platform) -> Placed {
    let size = board_size(platform);
    if opens_upward(platform) {
        let (w, h) = fit_in(size, UP_BOARD);
        return Placed {
            x: canvas.centred(w),
            y: BOARD_Y + canvas.inset_y(),
            w,
            h,
        };
    }
    let (w, h) = fit_in(size, BOOK_BOARD);
    let lid = lid_rest_boxed(canvas, platform);
    Placed {
        x: lid.x + lid.w + BOOK_GAP,
        y: (OUT_H as f32 - 120.0 - h) / 2.0 + 30.0 + canvas.inset_y(),
        w,
        h,
    }
}

/// The front of a boxed cart, from the shelf toward its rest: it slides up, then lifts and turns.
pub fn lid_opening(canvas: Canvas, platform: Platform, shelf: Placed, progress: f32) -> (Placed, f32) {
    let slid = Placed {
        y: shelf.y - SLIDE_UP * slide_of(progress),
        ..shelf
    };
    let lift = lift_of(progress);
    (lerp(slid, lid_rest_boxed(canvas, platform), lift), LID_TURN * lift)
}

/// A boxed cart's board from the shelf toward its rest. It leaves the shelf as wide as the shelf
/// cart, standing at its foot, at the shape it is drawn at: a home cart's is its own shape, so
/// exactly the shut cart; a disc console's housing starts inside the disc.
pub fn board_opening(canvas: Canvas, platform: Platform, shelf: Placed, progress: f32) -> Placed {
    #[cfg(feature = "nds")]
    if platform == Platform::Nds {
        return crate::board::board_from_card(canvas, shelf, progress);
    }
    let (bw, bh) = board_size(platform);
    let h = shelf.w * bh as f32 / bw as f32;
    let start = Placed {
        y: shelf.y + shelf.h - h,
        h,
        ..shelf
    };
    lerp(start, board_rest_boxed(canvas, platform), lift_of(progress))
}
