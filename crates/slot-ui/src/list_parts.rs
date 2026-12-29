//! Pieces the menu lists share: a row's name squeezed into the room it has, and the scroll bar
//! of a list longer than the screen.

use std::sync::Arc;

use crate::draw::{Canvas, Draw};
use crate::label_dots::LabelDots;
use crate::hud::HUD_INK;
use crate::lettering;
use crate::network_menu::{net_row_top, net_window, NetFace};
use crate::power_menu::MENU_PAD;
use crate::quick_menu::{row_ink, DIM_INK, SCROLL_INSET, SCROLL_W, VALUE_MIN_SCALE};
use crate::{readable, text};

/// Where a row's name may be cut: the pen's width after each of its whole letters, at the size
/// its face was drawn. Worked out once with the face, read on every frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelCuts {
    size: Option<lettering::Size>,
    ends: Arc<[u16]>,
    /// The same outside the pixel mode, with the dots that follow.
    label: Option<LabelDots>,
    /// The player's own words, cut with the face: never scaled, and scrolled in both styles.
    typed: bool,
}

impl LabelCuts {
    /// The cuts of the one line `layout` holds.
    pub(crate) fn of(layout: &text::Layout) -> LabelCuts {
        let (Some(size), Some(line)) = (layout.lettering, layout.lines.first()) else {
            return LabelCuts { label: LabelDots::of(layout), ..LabelCuts::default() };
        };
        let ends = lettering::letter_ends(size, line)
            .map(|(_, pen)| pen.min(u32::from(u16::MAX)) as u16)
            .collect();
        LabelCuts {
            size: Some(size),
            ends,
            label: None,
            typed: false,
        }
    }

    /// The cuts of a [`crate::note_face`].
    pub fn typed() -> LabelCuts {
        LabelCuts { typed: true, ..LabelCuts::default() }
    }

    /// The widest whole letters that leave room for a gap and the three dots in `room`: their
    /// pen width, 0 when only the dots fit, `None` when not even they do.
    fn kept(&self, size: lettering::Size, room: f32) -> Option<u32> {
        if !lettering::fits_with_dots(size, 0, room) {
            return None;
        }
        let kept = self
            .ends
            .iter()
            .map(|&pen| u32::from(pen))
            .take_while(|&pen| lettering::fits_with_dots(size, pen, room))
            .last();
        Some(kept.unwrap_or(0))
    }
}

/// A row's name from `left` in `room`. In the label mode it is scaled down to fit; in pixel mode
/// it keeps its scale. Still too long, it ends after a whole letter with three dots.
pub(crate) fn draw_fitted_label(
    out: &mut Vec<Draw>,
    face @ (tex, w, h): NetFace,
    cuts: &LabelCuts,
    left: f32,
    y: f32,
    room: f32,
    lit: bool,
) {
    let pad = MENU_PAD as f32;
    let ink_w = w as f32 - 2.0 * pad;
    let size = match (crate::text::pixel(), cuts.size) {
        (true, Some(size)) => size,
        (true, None) => return draw_cut_label(out, face, left, y, (room / 2.0).floor() * 2.0, 1.0),
        (false, _) => {
            let s = (room / ink_w.max(1.0)).clamp(VALUE_MIN_SCALE, 1.0);
            if let Some(dots) = cuts.label.as_ref().filter(|_| ink_w * s > room + 0.5) {
                return dots.draw(out, face, left, y, room, s, row_ink(lit));
            }
            return draw_cut_label(out, face, left, y, room, s);
        }
    };
    let (x, y) = (left.round(), y.round());
    if ink_w <= room {
        return draw_cut_label(out, face, x, y, f32::INFINITY, 1.0);
    }
    let Some(kept) = cuts.kept(size, room) else {
        return;
    };
    let mut dots_x = x;
    if kept > 0 {
        let (shown, gap) = (pad + kept as f32, lettering::gap_px(size) as f32);
        out.push(Draw::Part {
            x: x - pad,
            y,
            w: shown,
            h: h as f32,
            tex,
            alpha: 1.0,
            uv: [0.0, 0.0, shown / w as f32, 1.0],
        });
        // The last letter's shadow fits in the one-cell gap before the dots; the gap's rows
        // above the capitals are left out, where the next letter's accent may reach back.
        let top = lettering::cap_top(size, h, 1).max(0) as f32;
        out.push(Draw::Part {
            x: x - pad + shown,
            y: y + top,
            w: gap,
            h: h as f32 - top,
            tex,
            alpha: 1.0,
            uv: [shown / w as f32, top / h as f32, gap / w as f32, 1.0 - top / h as f32],
        });
        dots_x = x - pad + shown + gap;
    }
    lettering::draw_dots(out, size, dots_x, y, h, row_ink(lit));
}

/// The face scaled by `s` from `left`, cut after `room` of its letters.
fn draw_cut_label(out: &mut Vec<Draw>, (tex, w, h): NetFace, left: f32, y: f32, room: f32, s: f32) {
    let pad = MENU_PAD as f32;
    let (sw, sh) = (w as f32 * s, h as f32 * s);
    let ly = (y + (h as f32 - sh) / 2.0).round();
    let lx = left - pad * s;
    let shown = (room + pad * s).min(sw).max(0.0);
    match shown < sw {
        true => out.push(Draw::Part {
            x: lx.round(),
            y: ly,
            w: shown,
            h: sh,
            tex,
            alpha: 1.0,
            uv: [0.0, 0.0, shown / sw, 1.0],
        }),
        false => out.push(Draw::Tex {
            x: lx.round(),
            y: ly,
            w: sw,
            h: sh,
            tex,
            alpha: 1.0,
        }),
    }
}

/// `face` `s` times as large from `x`, its middle where it was from `y` at its own size.
pub(crate) fn draw_grown(out: &mut Vec<Draw>, (tex, w, h): NetFace, x: f32, y: f32, s: f32) {
    let (w, h) = (w as f32, h as f32);
    let y = (y + (h - h * s) / 2.0).round();
    out.push(Draw::Tex { x: x.round(), y, w: w * s, h: h * s, tex, alpha: 1.0 });
}

/// A row's name, larger when that is asked for and fits, else as the lists have it: the one in
/// hand scrolls from `focused_ms`, when there is one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_row_label(
    out: &mut Vec<Draw>,
    face @ (_, w, h): NetFace,
    cuts: &LabelCuts,
    left: f32,
    y: f32,
    room: f32,
    lit: bool,
    focused_ms: Option<u64>,
) {
    let pad = MENU_PAD as f32;
    let tall = readable::row_room(readable::pitch());
    let s = readable::scale(w as f32 - 2.0 * pad, h as f32, room, tall);
    match (lit, focused_ms) {
        _ if s > 1.0 => draw_grown(out, face, left - pad * s, y, s),
        (true, Some(ms)) => draw_scrolling_label(out, face, cuts, left, y, room, ms),
        _ => draw_fitted_label(out, face, cuts, left, y, room, lit),
    }
}

/// A row's value, its letters ending at `right`, larger when that is asked for and `room` lets
/// it. Where its letters start comes back.
pub(crate) fn draw_row_value(out: &mut Vec<Draw>, face: NetFace, right: f32, y: f32, room: f32) -> f32 {
    let (pad, w) = (MENU_PAD as f32, face.1 as f32);
    let tall = readable::row_room(readable::pitch());
    let s = readable::scale(w - 2.0 * pad, face.2 as f32, room, tall);
    let x = right - (w - pad) * s;
    draw_grown(out, face, x, y, s);
    x + pad * s
}

/// The letters of a face, its clear margins aside.
pub(crate) fn ink_w(face: NetFace) -> f32 {
    face.1 as f32 - 2.0 * MENU_PAD as f32
}

/// Scroll a selected pixel label, or a note in either style, inside its column, pausing at both
/// ends. Without movement a name is cut short, and a note, which is read whole nowhere else,
/// turns its pages. The source and
/// destination spans have the same size, so the glyphs keep their native scale.
pub(crate) fn draw_scrolling_label(
    out: &mut Vec<Draw>,
    face @ (tex, w, h): NetFace,
    cuts: &LabelCuts,
    left: f32,
    y: f32,
    room: f32,
    focused_ms: u64,
) {
    let pad = MENU_PAD as f32;
    let ink_w = w as f32 - 2.0 * pad;
    let still = readable::still();
    if !(crate::text::pixel() && !still || cuts.typed) || room < 2.0 || ink_w <= room {
        draw_fitted_label(out, face, cuts, left, y, room, true);
        return;
    }
    let shown = (room / 2.0).floor() * 2.0;
    let steps = ((ink_w - shown) / 2.0).ceil() as u64;
    const PAUSE_MS: u64 = 850;
    const STEP_MS: u64 = 50;
    let half = PAUSE_MS + steps * STEP_MS;
    let at = focused_ms % (2 * half);
    let distance = (at % half).saturating_sub(PAUSE_MS) / STEP_MS;
    let step = if at < half { distance } else { steps - distance };
    let offset = match still {
        true => page_offset(ink_w, shown, focused_ms),
        false => (step as f32 * 2.0).min(ink_w - shown),
    };
    // Narrow accented capitals can start one font cell to the left of the pen; once the name
    // moves, that cell belongs to the letter scrolled out.
    let bleed = if offset == 0.0 { 2.0 } else { 0.0 };
    out.push(Draw::Part {
        x: left.round() - bleed,
        y: y.round(),
        w: shown + bleed,
        h: h as f32,
        tex,
        alpha: 1.0,
        uv: [
            (pad - bleed + offset) / w as f32,
            0.0,
            (shown + bleed) / w as f32,
            1.0,
        ],
    });
}

/// Where the page on show starts, in a line of `ink_w` seen through `shown`: each keeps the end
/// of the one before.
fn page_offset(ink_w: f32, shown: f32, focused_ms: u64) -> f32 {
    const PAGE_MS: u64 = 3000;
    let turn = (shown * 0.8 / 2.0).floor() * 2.0;
    let pages = 1 + ((ink_w - shown) / turn.max(2.0)).ceil() as u64;
    let page = focused_ms / PAGE_MS % pages;
    (page as f32 * turn.max(2.0)).min(ink_w - shown)
}

/// The shortest the scroll bar's thumb gets: the guide's `BAR_MIN`.
pub(crate) const SCROLL_THUMB_MIN: f32 = 16.0;

/// The scroll bar of a list of `count` rows, when they do not all fit.
pub(crate) fn draw_list_scroll(canvas: Canvas, count: usize, selected: usize, out: &mut Vec<Draw>) {
    let (start, len) = net_window(canvas, count, selected);
    if len >= count {
        return;
    }
    let x = canvas.w - SCROLL_INSET - SCROLL_W;
    let y = net_row_top(canvas, count, selected, start);
    let h = readable::pitch() * len as f32;
    // Never thinner than the guide's (a long list made it a 4 px sliver).
    let thumb_h = (h / count as f32).max(SCROLL_THUMB_MIN).min(h);
    let along = selected as f32 / (count - 1) as f32;
    let ink = DIM_INK.map(|c| f32::from(c) / 255.0);
    out.push(Draw::Rect {
        x,
        y,
        w: SCROLL_W,
        h,
        colour: [ink[0], ink[1], ink[2], 0.3],
    });
    let lit = HUD_INK.map(|c| f32::from(c) / 255.0);
    out.push(Draw::Rect {
        x,
        y: y + (h - thumb_h) * along,
        w: SCROLL_W,
        h: thumb_h,
        colour: [lit[0], lit[1], lit[2], 1.0],
    });
}
