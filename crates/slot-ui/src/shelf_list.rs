//! A shelf as a list: its games by name on the left, the chosen one's cartridge on the right.

use slot_store::Cart;

use crate::cart::cart_box;
use crate::draw::{Canvas, Draw};
use crate::home::HomeMould;
use crate::hud::{Millis, HUD_INK};
use crate::icon::{check_face, heart_face};
use crate::list_parts::{draw_scrolling_label, LabelCuts, SCROLL_THUMB_MIN};
use crate::network_menu::NetFace;
use crate::plate::UndoFace;
use crate::power_menu::MENU_PAD;
use crate::quick_menu::{DIM_INK, SCROLL_W};
use crate::readable;
use crate::result_row::{chosen_faces, line_tops, list_row_face};
use crate::shelf::{box_size, Shelf, HEART_INK};

pub const LIST_ROWS: usize = 7;
/// From the header to the slot, on 480 lines.
const TOP: f32 = 54.0;
const PITCH: f32 = 53.0;
const FACE_DY: f32 = 2.0;
const LEFT: f32 = 40.0;
const POINTER_X: f32 = 14.0;
/// The cartridge's column, and the most the cartridge takes of it.
const SIDE: f32 = 212.0;
const CART: (f32, f32) = (188.0, 240.0);
const CART_Y: f32 = 230.0;
/// Between the words, the scroll bar and the column.
const GAP: f32 = 12.0;
/// What the two marks take beside a row's second line.
const MARKS_W: f32 = 60.0;
const MARK_GAP: f32 = 4.0;
/// The wall behind, darker for the words to read on any wallpaper.
const SCRIM: f32 = 0.72;
const CHOSEN: f32 = 0.07;

/// The chosen row's two lines, and when it was chosen: a long title scrolls from there.
#[derive(Copy, Clone, Debug)]
pub struct ChosenRow {
    pub lines: [NetFace; 2],
    pub since: Millis,
}

#[derive(Default)]
pub struct ShelfListFaces {
    /// The rows on screen, the first of them being the shelf's `first`, of `count` in all.
    pub rows: Vec<NetFace>,
    pub first: usize,
    pub count: usize,
    pub selected: usize,
    pub chosen: Option<ChosenRow>,
    /// The heart and the check.
    pub marks: Option<[NetFace; 2]>,
}

/// The rows shown of `count`: the first, and how many.
pub fn shelf_list_window(count: usize, selected: usize) -> (usize, usize) {
    let len = count.min(rows_shown());
    (selected.saturating_sub(rows_shown() / 2).min(count - len), len)
}

/// How much larger the rows are, all of them alike.
fn zoom() -> f32 {
    if readable::large() { readable::zoom() } else { 1.0 }
}

/// The most rows on screen: fewer when they are larger.
fn rows_shown() -> usize {
    (LIST_ROWS as f32 / zoom()) as usize
}

fn bar_x(canvas: Canvas) -> f32 {
    canvas.w - SIDE - GAP - SCROLL_W
}

/// The middle of the side the chosen game is on.
pub fn list_side_x(canvas: Canvas) -> f32 {
    canvas.w - SIDE / 2.0
}

/// The room of a title, and of the line under it, at the faces' own size.
pub fn shelf_list_rooms(canvas: Canvas) -> (f32, f32) {
    let room = (bar_x(canvas) - GAP) / zoom() - LEFT;
    (room, room - MARKS_W)
}

pub fn shelf_row_face(title: &str, place: &str, canvas: Canvas) -> UndoFace {
    list_row_face(title, place, shelf_list_rooms(canvas))
}

pub fn chosen_row_faces(title: &str, place: &str, canvas: Canvas, scroll: bool) -> [UndoFace; 2] {
    chosen_faces(title, place, shelf_list_rooms(canvas), scroll)
}

/// The heart and the check of a row, smaller than on a cartridge.
pub fn list_mark_faces() -> [UndoFace; 2] {
    [heart_face(2, HEART_INK), check_face(2)].map(|f| UndoFace { rgba: f.rgba, w: f.w, h: f.h })
}

/// Where the cartridge goes: whole, as large as its column lets it, what shows of it in the middle.
/// `mould` is the one its picture was drawn with, `boxed` a game still in its box.
pub fn list_cart_rect(canvas: Canvas, cart: &Cart, mould: Option<HomeMould>, boxed: bool) -> [f32; 4] {
    let (w, h) = if boxed { box_size(cart.platform) } else { cart_box(cart.platform) };
    let (w, h) = (w as f32, h as f32);
    // Above a home console's shorter cartridge, its picture is empty.
    let above = match boxed {
        true => 0.0,
        false => mould.map_or(0.0, |m| m.top_share()),
    };
    let scale = (CART.0 / w).min(CART.1 / (h * (1.0 - above)));
    let (w, h) = ((w * scale).round(), (h * scale).round());
    let x = list_side_x(canvas) - w / 2.0;
    let y = canvas.inset_y() + CART_Y - h * (1.0 + above) / 2.0;
    [x.round(), y.round(), w, h]
}

fn put(out: &mut Vec<Draw>, (tex, w, h): NetFace, x: f32, y: f32) {
    out.push(Draw::Tex { x: x.round(), y: y.round(), w: w as f32, h: h as f32, tex, alpha: 1.0 });
}

/// Over the wall and under the slot, `shake` px aside while the shelf refuses something.
/// Without a clock, the chosen title has already been fitted and stays still.
pub fn draw_shelf_list(
    canvas: Canvas,
    faces: &ShelfListFaces,
    shelf: &Shelf,
    pointer: Option<NetFace>,
    shake: f32,
    scroll_at: Option<Millis>,
    out: &mut Vec<Draw>,
) {
    out.push(Draw::Rect { x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: [0.0, 0.0, 0.0, readable::veil(SCRIM)] });
    let (top, left, room) = (canvas.inset_y() + TOP, LEFT + shake.round(), shelf_list_rooms(canvas).0);
    let from = out.len();
    for (i, face) in faces.rows.iter().enumerate() {
        let (at, y) = (faces.first + i, top + PITCH * i as f32);
        match faces.chosen.filter(|_| at == faces.selected) {
            Some(chosen) => {
                let colour = [1.0, 1.0, 1.0, CHOSEN];
                out.push(Draw::Rect { x: 0.0, y, w: (bar_x(canvas) - SCROLL_W) / zoom(), h: PITCH - 1.0, colour });
                let ([title, place], (title_y, place_y)) = (chosen.lines, line_tops());
                let y = y + FACE_DY;
                if let Some(face) = pointer {
                    put(out, face, POINTER_X + shake.round(), y + (title_y * 2 + title.2) as f32 / 2.0 - face.2 as f32 / 2.0);
                }
                let ty = y + title_y as f32;
                if let Some(now) = scroll_at {
                    let since = now.saturating_sub(chosen.since);
                    draw_scrolling_label(out, title, &LabelCuts::typed(), left, ty, room, since);
                } else {
                    put(out, title, left - MENU_PAD as f32, ty);
                }
                put(out, place, left - MENU_PAD as f32, y + place_y as f32);
            }
            None => put(out, *face, left - MENU_PAD as f32, y + FACE_DY),
        }
        let mut right = left + room;
        for (mark, on) in faces.marks.into_iter().flatten().zip(shelf.marks(at)) {
            if on {
                put(out, mark, right - mark.1 as f32, y + PITCH - 2.0 - mark.2 as f32);
                right -= mark.1 as f32 + MARK_GAP;
            }
        }
    }
    if zoom() > 1.0 {
        enlarge(&mut out[from..], top, zoom());
    }
    draw_bar(canvas, top, faces, out);
    let Some(cart) = shelf.carts.get(shelf.index) else {
        return;
    };
    let boxed = shelf.wrapped(shelf.index);
    let mut rect = list_cart_rect(canvas, cart, shelf.mould(shelf.index), boxed.is_some());
    rect[0] += shake.round();
    match boxed {
        Some(tex) => out.push(Draw::Tex { x: rect[0], y: rect[1], w: rect[2], h: rect[3], tex, alpha: 1.0 }),
        None => shelf.draw_cart_at(shelf.index, rect, out),
    }
}

/// The rows as they were laid at their own size, `z` times as large from `top` down.
fn enlarge(rows: &mut [Draw], top: f32, z: f32) {
    for draw in rows {
        if let Draw::Rect { x, y, w, h, .. } | Draw::Tex { x, y, w, h, .. } | Draw::Part { x, y, w, h, .. } = draw {
            (*x, *y) = ((*x * z).round(), (top + (*y - top) * z).round());
            (*w, *h) = (*w * z, *h * z);
        }
    }
}

/// Where the list is, when it does not all fit.
fn draw_bar(canvas: Canvas, top: f32, faces: &ShelfListFaces, out: &mut Vec<Draw>) {
    if faces.rows.len() >= faces.count {
        return;
    }
    let (x, h) = (bar_x(canvas), PITCH * zoom() * rows_shown() as f32 - 1.0);
    let thumb = (h * rows_shown() as f32 / faces.count as f32).max(SCROLL_THUMB_MIN);
    let along = faces.selected as f32 / (faces.count - 1) as f32;
    let ink = |c: [u8; 3], alpha: f32| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, alpha];
    out.push(Draw::Rect { x, y: top, w: SCROLL_W, h, colour: ink(DIM_INK, 0.3) });
    let y = (top + (h - thumb) * along).round();
    out.push(Draw::Rect { x, y, w: SCROLL_W, h: thumb.round(), colour: ink(HUD_INK, 1.0) });
}
