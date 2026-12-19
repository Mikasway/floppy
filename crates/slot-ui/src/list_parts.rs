//! Pieces the menu lists share: a row's name squeezed into the room it has, and the scroll bar
//! of a list longer than the screen.

use crate::draw::{Canvas, Draw};
use crate::hud::HUD_INK;
use crate::network_menu::{net_row_top, net_window, NetFace};
use crate::power_menu::MENU_PAD;
use crate::quick_menu::{DIM_INK, QUICK_PITCH, SCROLL_INSET, SCROLL_W, VALUE_MIN_SCALE};

/// A row's name from `left`, scaled down to fit `room`, cut at its end when even that is not
/// enough (in pixel mode only cut, on a whole pixel).
pub(crate) fn draw_fitted_label(
    out: &mut Vec<Draw>,
    (tex, w, h): NetFace,
    left: f32,
    y: f32,
    room: f32,
) {
    let pad = MENU_PAD as f32;
    let ink_w = w as f32 - 2.0 * pad;
    let pixel = crate::text::pixel();
    let s = if pixel {
        1.0
    } else {
        (room / ink_w.max(1.0)).clamp(VALUE_MIN_SCALE, 1.0)
    };
    let (sw, sh) = (w as f32 * s, h as f32 * s);
    let ly = (y + (h as f32 - sh) / 2.0).round();
    let lx = left - pad * s;
    let shown = (room + pad * s).min(sw);
    let shown = match pixel {
        true => shown.floor().max(0.0),
        false => shown,
    };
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

/// The shortest the scroll bar's thumb gets: the guide's `BAR_MIN`.
const SCROLL_THUMB_MIN: f32 = 16.0;

/// The scroll bar of a list of `count` rows, when they do not all fit.
pub(crate) fn draw_list_scroll(canvas: Canvas, count: usize, selected: usize, out: &mut Vec<Draw>) {
    let (start, len) = net_window(canvas, count, selected);
    if len >= count {
        return;
    }
    let x = canvas.w - SCROLL_INSET - SCROLL_W;
    let y = net_row_top(canvas, count, selected, start);
    let h = QUICK_PITCH * len as f32;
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
