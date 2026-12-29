//! The tag on the photo of a saved state: START protects it, and a gold padlock says it is.
//! The bottom plate has no room left for it, so it stands just over it.

use crate::achievements::padlock_face;
use crate::album_legend::album_legend_face;
use crate::draw::{Canvas, Draw, TexId};
use crate::hud::{plate_colour, PLATE_H};
use crate::icon::CHECK_INK;
use crate::legend_row::LEGEND_MARGIN;
use crate::plate::{blit, UndoFace};

const PAD: u32 = 6;
const GAP: u32 = 6;
/// Between the tag and the bottom plate.
const LIFT: f32 = 8.0;

/// What the tag says of a state, `protected` or not.
pub fn protect_tag_face(protected: bool) -> UndoFace {
    let label = if protected { "Protected" } else { "Protect" };
    let legend = trimmed(album_legend_face("START", label, true));
    let lock = protected.then(|| padlock_face(CHECK_INK));
    let lead = lock.as_ref().map_or(0, |l| l.w + GAP);
    let tall = lock.as_ref().map_or(0, |l| l.h).max(legend.h);
    let (w, h) = (lead + legend.w + 2 * PAD, tall + 2 * PAD);
    let mut rgba = vec![0; (w * h * 4) as usize];
    if let Some(l) = &lock {
        blit(&mut rgba, w, &l.rgba, l.w, l.h, PAD, (h - l.h) / 2);
    }
    blit(&mut rgba, w, &legend.rgba, legend.w, legend.h, PAD + lead, (h - legend.h) / 2);
    UndoFace { rgba, w, h }
}

/// Over the right end of the bottom plate, on a plate of its own: the photo may be any colour.
pub fn draw_protect_tag(canvas: Canvas, (tex, w, h): (TexId, u32, u32), out: &mut Vec<Draw>) {
    let (w, h) = (w as f32, h as f32);
    let (x, y) = (canvas.w - LEGEND_MARGIN - w, canvas.h - PLATE_H - LIFT - h);
    out.push(Draw::Rect { x, y, w, h, colour: plate_colour() });
    out.push(Draw::Tex { x, y, w, h, tex, alpha: 1.0 });
}

/// A face cut to its ink: the legends keep the room of a shelf's foot around them.
fn trimmed(face: UndoFace) -> UndoFace {
    let lit = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0;
    let rows: Vec<u32> = (0..face.h).filter(|&y| (0..face.w).any(|x| lit(x, y))).collect();
    let cols: Vec<u32> = (0..face.w).filter(|&x| (0..face.h).any(|y| lit(x, y))).collect();
    let (Some(&top), Some(&left)) = (rows.first(), cols.first()) else {
        return face;
    };
    let (w, h) = (cols[cols.len() - 1] + 1 - left, rows[rows.len() - 1] + 1 - top);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in top..top + h {
        let from = ((y * face.w + left) * 4) as usize;
        rgba.extend_from_slice(&face.rgba[from..from + (w * 4) as usize]);
    }
    UndoFace { rgba, w, h }
}
