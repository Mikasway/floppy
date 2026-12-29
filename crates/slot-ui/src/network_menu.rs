use std::sync::OnceLock;

use crate::draw::{Canvas, Draw, TexId};
use crate::icon::symbols_font;
use crate::list_parts::{draw_grown, draw_row_label, draw_row_value, ink_w};
use crate::plate::UndoFace;
use crate::power_menu::{MENU_H, MENU_INK};
use crate::quick_menu::{
    draw_menu_ground, legend_y, row_ink, visible_rows, DIM_INK, POINTER_BLEED, POINTER_GAP, QUICK_EDGE,
    QUICK_LABEL_X, QUICK_PITCH, QUICK_VALUE_GAP, TYPE_DROP,
};
use crate::readable;
use crate::slot_chrome::MOUTH_H;

pub type NetFace = (TexId, u32, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct NetLine {
    pub label: [NetFace; 2],
    /// Where the label may be cut short.
    pub cuts: crate::LabelCuts,
    pub value: Option<[NetFace; 2]>,
    pub lock: bool,
    pub bars: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetIcons {
    pub bars: [[NetFace; 2]; 4],
    pub lock: [NetFace; 2],
}

pub struct NetworkList<'a> {
    pub lines: &'a [NetLine],
    pub icons: Option<NetIcons>,
    pub selected: usize,
    pub message: Option<NetFace>,
    pub pointer: Option<NetFace>,
    pub ground: Option<crate::MenuGround>,
    pub canvas: Canvas,
}

pub const GLYPH_GAP: f32 = 12.0;
pub const NET_ICON_PX: f32 = 30.0;

const BAR_GLYPHS: [char; 4] = ['\u{f092f}', '\u{f091f}', '\u{f0925}', '\u{f0928}'];
const LOCK: char = '\u{f033e}';
const NET_GLYPHS: [char; 5] = [
    BAR_GLYPHS[0],
    BAR_GLYPHS[1],
    BAR_GLYPHS[2],
    BAR_GLYPHS[3],
    LOCK,
];

#[derive(Clone, Copy)]
struct Frame {
    w: u32,
    h: u32,
    left: i32,
    top: i32,
}

fn frame_at(px: f32, glyphs: &[char]) -> Option<Frame> {
    let font = symbols_font()?;
    let (mut left, mut right, mut top, mut bottom) = (i32::MAX, i32::MIN, i32::MIN, i32::MAX);
    for &ch in glyphs {
        let m = font.metrics(ch, px);
        left = left.min(m.xmin);
        right = right.max(m.xmin + m.width as i32);
        top = top.max(m.ymin + m.height as i32);
        bottom = bottom.min(m.ymin);
    }
    Some(Frame {
        w: (right - left).max(1) as u32,
        h: (top - bottom).max(1) as u32,
        left,
        top,
    })
}

fn frame() -> Option<Frame> {
    static FRAME: OnceLock<Option<Frame>> = OnceLock::new();
    *FRAME.get_or_init(|| frame_at(NET_ICON_PX, &NET_GLYPHS))
}

fn glyph_face(ch: char, px: f32, glyphs: &[char], ink: [u8; 3]) -> UndoFace {
    let (Some(font), Some(f)) = (symbols_font(), frame_at(px, glyphs)) else {
        return UndoFace {
            rgba: vec![0; 4],
            w: 1,
            h: 1,
        };
    };
    let (m, cov) = font.rasterize(ch, px);
    let x0 = m.xmin - f.left;
    let y0 = f.top - (m.ymin + m.height as i32);
    let mut rgba = vec![0u8; (f.w * f.h * 4) as usize];
    for gy in 0..m.height {
        for gx in 0..m.width {
            let (dx, dy) = (x0 + gx as i32, y0 + gy as i32);
            if dx < 0 || dy < 0 || dx >= f.w as i32 || dy >= f.h as i32 {
                continue;
            }
            let at = ((dy as u32 * f.w + dx as u32) * 4) as usize;
            rgba[at..at + 3].copy_from_slice(&ink);
            rgba[at + 3] = cov[gy * m.width + gx];
        }
    }
    UndoFace {
        rgba,
        w: f.w,
        h: f.h,
    }
}

pub fn net_bars_face(bars: u8, lit: bool) -> UndoFace {
    let ink = row_ink(lit);
    if crate::text::pixel() {
        return pixel_bars(bars, ink);
    }
    glyph_face(
        BAR_GLYPHS[bars.min(3) as usize],
        NET_ICON_PX,
        &NET_GLYPHS,
        ink,
    )
}

/// The footer's Wi-Fi: three stepped bars in pixel art, the ones out of reach faded, every
/// pixel of the art a HUD_SCALE square as the footer's type is.
pub fn wifi_face(bars: u8, ink: [u8; 3]) -> UndoFace {
    use crate::plate::HUD_SCALE;
    const ART_W: u32 = 11;
    const ART_H: u32 = 9;
    let (w, h) = (ART_W * HUD_SCALE, ART_H * HUD_SCALE);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for bar in 0..3u32 {
        let tall = 3 + bar * 3;
        let alpha = if bar < u32::from(bars.min(3)) { 255 } else { 80 };
        for ay in ART_H - tall..ART_H {
            for ax in bar * 4..bar * 4 + 3 {
                for dy in 0..HUD_SCALE {
                    for dx in 0..HUD_SCALE {
                        let at = (((ay * HUD_SCALE + dy) * w + ax * HUD_SCALE + dx) * 4) as usize;
                        rgba[at..at + 3].copy_from_slice(&ink);
                        rgba[at + 3] = alpha;
                    }
                }
            }
        }
    }
    UndoFace { rgba, w, h }
}

pub fn net_lock_face(lit: bool) -> UndoFace {
    let ink = row_ink(lit);
    if crate::text::pixel() {
        let (w, h) = pixel_box();
        let cov = crate::pixel_icon::coverage(crate::pixel_icon::LOCK, w, h);
        let rgba = cov.iter().flat_map(|a| [ink[0], ink[1], ink[2], *a]).collect();
        return UndoFace { rgba, w, h };
    }
    glyph_face(LOCK, NET_ICON_PX, &NET_GLYPHS, ink)
}

/// The list's icons in the pixel style: an even box, so they land on whole pixels.
fn pixel_box() -> (u32, u32) {
    frame().map_or((32, 32), |f| (f.w.next_multiple_of(2), f.h.next_multiple_of(2)))
}

/// The footer's stepped bars in the list's box, against its right edge as the values are: the
/// ones out of reach in a darker ink, whole like the rest.
fn pixel_bars(bars: u8, ink: [u8; 3]) -> UndoFace {
    let art = wifi_face(bars, ink);
    let (w, h) = pixel_box();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let (x0, y0) = (w - art.w, (h - art.h) / 4 * 2);
    for y in 0..art.h {
        for x in 0..art.w {
            let from = ((y * art.w + x) * 4) as usize;
            let a = u32::from(art.rgba[from + 3]);
            if a == 0 {
                continue;
            }
            let at = (((y0 + y) * w + x0 + x) * 4) as usize;
            for k in 0..3 {
                rgba[at + k] = (u32::from(ink[k]) * a / 255) as u8;
            }
            rgba[at + 3] = 255;
        }
    }
    UndoFace { rgba, w, h }
}

fn icon_size() -> (f32, f32) {
    if crate::text::pixel() {
        let (w, h) = pixel_box();
        return (w as f32, h as f32);
    }
    frame().map_or((0.0, 0.0), |f| (f.w as f32, f.h as f32))
}

pub fn bars_rect(canvas: Canvas, row_top: f32) -> [f32; 4] {
    let right = canvas.w - QUICK_EDGE;
    let (w, h) = icon_size();
    [right - w, glyph_top(row_top, h), w, h]
}

pub fn lock_rect(canvas: Canvas, row_top: f32) -> [f32; 4] {
    let [bx, ..] = bars_rect(canvas, row_top);
    let (w, h) = icon_size();
    [bx - GLYPH_GAP - w, glyph_top(row_top, h), w, h]
}

fn glyph_top(row_top: f32, h: f32) -> f32 {
    (row_top + TYPE_DROP + (MENU_H as f32 - h) / 2.0).round()
}

pub fn net_window(canvas: Canvas, count: usize, selected: usize) -> (usize, usize) {
    let fits = ((visible_rows(canvas) as f32 * QUICK_PITCH / readable::pitch()) as usize).max(1);
    if count <= fits {
        return (0, count);
    }
    let start = selected.saturating_sub(fits / 2).min(count - fits);
    (start, fits)
}

pub fn net_row_top(canvas: Canvas, count: usize, selected: usize, at: usize) -> f32 {
    let (start, len) = net_window(canvas, count, selected);
    let pitch = readable::pitch();
    let rows = pitch * len as f32;
    (legend_y(canvas) - rows) / 2.0 + pitch * (at as f32 - start as f32)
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

impl NetworkList<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        self.draw_rows(out, None, 0, self.lines.len());
    }

    /// A long list of which `lines` holds only some rows, from `first`; it has `count` in all.
    pub fn draw_part(&self, first: usize, count: usize, out: &mut Vec<Draw>) {
        self.draw_rows(out, None, first, count);
    }

    /// Draw a list with the selected name scrolling when it is too wide.
    pub fn draw_with_scrolling_label(&self, out: &mut Vec<Draw>, focused_ms: u64) {
        self.draw_rows(out, Some(focused_ms), 0, self.lines.len());
    }

    /// [`Self::draw_part`], with the selected name scrolling when it is too wide.
    pub fn draw_part_with_scrolling_label(
        &self,
        first: usize,
        count: usize,
        focused_ms: u64,
        out: &mut Vec<Draw>,
    ) {
        self.draw_rows(out, Some(focused_ms), first, count);
    }

    fn draw_rows(&self, out: &mut Vec<Draw>, focused_ms: Option<u64>, first: usize, rows: usize) {
        draw_menu_ground(self.canvas, self.ground, out);
        let right = self.canvas.w - QUICK_EDGE;
        let count = rows + self.message.is_some() as usize;
        let (start, len) = net_window(self.canvas, count, self.selected);
        for at in start..start + len {
            let top = net_row_top(self.canvas, count, self.selected, at) + readable::lead(readable::pitch());
            let Some(line) = at.checked_sub(first).and_then(|at| self.lines.get(at)) else {
                if let Some(message) = self.message {
                    let y = top + TYPE_DROP + (MENU_H as f32 - message.2 as f32) / 2.0;
                    let tall = readable::row_room(readable::pitch());
                    let room = self.canvas.w - 2.0 * QUICK_EDGE;
                    let s = readable::scale(message.1 as f32, message.2 as f32, room, tall);
                    draw_grown(out, message, self.canvas.centred(message.1 as f32 * s), y, s);
                }
                continue;
            };
            let lit = at == self.selected;
            let y = top + TYPE_DROP;
            let mut end = right;
            if let (Some(bars), Some(icons)) = (line.bars, self.icons) {
                let [x, gy, _, _] = bars_rect(self.canvas, top);
                push(out, icons.bars[bars.min(3) as usize][lit as usize], x, gy);
                end = x;
            }
            if let (true, Some(icons)) = (line.lock, self.icons) {
                let [x, gy, _, _] = lock_rect(self.canvas, top);
                push(out, icons.lock[lit as usize], x, gy);
                end = x;
            }
            if let Some(value) = line.value {
                let room = right - QUICK_LABEL_X - ink_w(line.label[lit as usize]) - QUICK_VALUE_GAP;
                end = draw_row_value(out, value[lit as usize], right, y, room);
            }
            let label = line.label[lit as usize];
            // One taller than the row's words (two lines) is centred on them.
            let label_y = y + (MENU_H as f32 - label.2 as f32) / 2.0;
            let room = match end < right {
                true => end - QUICK_VALUE_GAP - QUICK_LABEL_X,
                false => right - QUICK_LABEL_X,
            };
            draw_row_label(out, label, &line.cuts, QUICK_LABEL_X, label_y, room, lit, focused_ms);
            if lit {
                if let Some(pointer) = self.pointer {
                    let px = QUICK_LABEL_X - POINTER_GAP - pointer.1 as f32;
                    push(out, pointer, px, y - POINTER_BLEED as f32);
                }
            }
        }
        crate::list_parts::draw_list_scroll(self.canvas, count, self.selected, out);
    }
}

pub const PAIR_X: f32 = 40.0;
pub const PAIR_TOP: f32 = 50.0;
pub const PAIR_QR: u32 = 300;
pub const PAIR_GAP: f32 = 32.0;
pub const PAIR_EDGE: f32 = 20.0;
pub const PAIR_LABEL_PX: f32 = 24.0;
pub const PAIR_CODE_PX: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PairSlot {
    Scan,
    Phone,
    Enter,
    Code,
    Status,
}

impl PairSlot {
    fn y(self) -> f32 {
        match self {
            PairSlot::Scan => 58.0,
            PairSlot::Phone => 92.0,
            PairSlot::Enter => 152.0,
            PairSlot::Code => 186.0,
            PairSlot::Status => 316.0,
        }
    }

    pub fn px(self) -> f32 {
        match self {
            PairSlot::Code => PAIR_CODE_PX,
            _ => PAIR_LABEL_PX,
        }
    }

    pub fn ink(self) -> [u8; 3] {
        match self {
            PairSlot::Code => MENU_INK,
            _ => DIM_INK,
        }
    }
}

pub fn pair_text_width(canvas: Canvas) -> f32 {
    canvas.w - PAIR_X - PAIR_QR as f32 - PAIR_GAP - PAIR_EDGE
}

pub fn pair_face(text: &str, slot: PairSlot, max_w: f32) -> UndoFace {
    let Some(font) = crate::text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let px = slot.px();
    let layout = crate::text::fit(font, text, max_w, 1, px, 12.0);
    let ink = crate::text::line_width(font, &layout.lines.join(""), layout.px, layout.tracking)
        .ceil() as u32;
    let (w, h) = (ink.max(1), (px * 1.4).ceil() as u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    crate::text::draw_centred(&mut rgba, w, h, &layout, slot.ink());
    UndoFace { rgba, w, h }
}

pub struct PairScreen<'a> {
    pub qr: Option<NetFace>,
    pub lines: &'a [(PairSlot, NetFace)],
    pub ground: Option<crate::MenuGround>,
    pub canvas: Canvas,
}

impl PairScreen<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        draw_menu_ground(self.canvas, self.ground, out);
        if let Some(face) = self.qr {
            let inset = (PAIR_QR.saturating_sub(face.1) / 2) as f32;
            push(
                out,
                face,
                PAIR_X + inset,
                PAIR_TOP + self.canvas.inset_y() + inset,
            );
        }
        let Some(first) = self.lines.first() else {
            return;
        };
        if self.qr.is_some() {
            let x = PAIR_X + PAIR_QR as f32 + PAIR_GAP;
            for (slot, face) in self.lines {
                push(out, *face, x, slot.y() + self.canvas.inset_y());
            }
            return;
        }
        let top = first.0.y();
        let bottom = self
            .lines
            .iter()
            .map(|(slot, face)| slot.y() + face.2 as f32)
            .fold(top, f32::max);
        let shift = (self.canvas.h - MOUTH_H - (bottom - top)) / 2.0 - top;
        for (slot, face) in self.lines {
            push(
                out,
                *face,
                self.canvas.centred(face.1 as f32),
                slot.y() + shift,
            );
        }
    }
}
