//! A list of rows to tick: a check box, the row's name and a count on the right, in the quick
//! menu's type, pointer, rows and scroll bar (the Auto Collections screen).

use crate::draw::{Canvas, Draw};
use crate::icon::gold_ink;
use crate::list_parts::{draw_row_label, draw_row_value, ink_w};
use crate::network_menu::{net_row_top, net_window, NetFace};
use crate::plate::UndoFace;
use crate::power_menu::{MENU_H, MENU_PAD};
use crate::readable;
use crate::quick_menu::{
    draw_menu_ground, row_ink, POINTER_BLEED, POINTER_GAP, QUICK_VALUE_GAP, TYPE_DROP,
};

/// The check box's left edge.
pub const CHECK_BOX_X: f32 = 124.0;
/// The row's name starts here.
pub const CHECK_LABEL_X: f32 = 164.0;
/// The count's right edge, this far from the canvas's right (its ink ends 80 px in).
pub const CHECK_COUNT_EDGE: f32 = 77.0;
pub const CHECK_BOX: u32 = 22;
const CHECK_RIM: u32 = 3;
const CHECK_MARK: [u8; 3] = [240, 196, 40];
/// The tick: five 4×5 steps from the box's top left.
const TICK: [(u32, u32); 5] = [(5, 10), (8, 13), (11, 10), (14, 7), (17, 4)];

#[derive(Clone, Debug, PartialEq)]
pub struct CheckLine {
    pub label: [NetFace; 2],
    /// Where the label may be cut short.
    pub cuts: crate::LabelCuts,
    pub count: Option<[NetFace; 2]>,
    /// None for a row with nothing to tick: its name takes the place of the box.
    pub on: Option<bool>,
}

pub struct CheckList<'a> {
    pub lines: &'a [CheckLine],
    /// Off then on, each dim then lit.
    pub boxes: [[NetFace; 2]; 2],
    pub selected: usize,
    pub pointer: Option<NetFace>,
    pub ground: Option<crate::MenuGround>,
    pub canvas: Canvas,
}

/// The check box, ticked or not, in the row's ink.
pub fn check_box_face(on: bool, lit: bool) -> UndoFace {
    let ink = row_ink(lit);
    let mark = gold_ink(CHECK_MARK);
    let side = CHECK_BOX;
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    let mut put = |x: u32, y: u32, c: [u8; 3]| {
        let at = ((y * side + x) * 4) as usize;
        rgba[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 0xff]);
    };
    for y in 0..side {
        for x in 0..side {
            let rim = x < CHECK_RIM || y < CHECK_RIM || x >= side - CHECK_RIM || y >= side - CHECK_RIM;
            if rim {
                put(x, y, ink);
            }
        }
    }
    if on {
        for (dx, dy) in TICK {
            for y in dy..dy + 5 {
                for x in dx..dx + 4 {
                    put(x, y, mark);
                }
            }
        }
    }
    UndoFace {
        rgba,
        w: side,
        h: side,
    }
}

fn push(out: &mut Vec<Draw>, (tex, w, h): NetFace, x: f32, y: f32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

impl CheckList<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        draw_menu_ground(self.canvas, self.ground, out);
        let pad = MENU_PAD as f32;
        let right = self.canvas.w - CHECK_COUNT_EDGE;
        let count = self.lines.len();
        let (start, len) = net_window(self.canvas, count, self.selected);
        for at in start..start + len {
            let line = &self.lines[at];
            let top = net_row_top(self.canvas, count, self.selected, at) + readable::lead(readable::pitch());
            let lit = at == self.selected;
            let y = top + TYPE_DROP;
            let label = line.label[lit as usize];
            let count_x = match line.count {
                Some(count) => {
                    let room = right - CHECK_LABEL_X - ink_w(label) - QUICK_VALUE_GAP;
                    draw_row_value(out, count[lit as usize], right, y, room)
                }
                None => right + pad,
            };
            let label_x = match line.on {
                Some(on) => {
                    let check = self.boxes[on as usize][lit as usize];
                    let box_y = y + (MENU_H as f32 - check.2 as f32) / 2.0;
                    push(out, check, CHECK_BOX_X, box_y);
                    CHECK_LABEL_X
                }
                None => CHECK_BOX_X,
            };
            let room = count_x - QUICK_VALUE_GAP - label_x;
            draw_row_label(out, label, &line.cuts, label_x, y, room, lit, None);
            if let (true, Some(pointer)) = (lit, self.pointer) {
                let px = CHECK_BOX_X - POINTER_GAP - pointer.1 as f32;
                push(out, pointer, px, y - POINTER_BLEED as f32);
            }
        }
        crate::list_parts::draw_list_scroll(self.canvas, count, self.selected, out);
    }
}
