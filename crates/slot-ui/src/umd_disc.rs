//! A PSP game's disc picture (the disc cut out on a see-through ground) set in the UMD's round
//! window: the disc is scaled to fill the window exactly, cut to the window with a soft edge,
//! and the UMD's shell stays all round it. A UMD is never a bare disc.

use crate::console::{umd_paint, UMD_H, UMD_W, UMD_WINDOW_CX, UMD_WINDOW_CY, UMD_WINDOW_R};

/// The UMD's face (`UMD_W`x`UMD_H`) with the disc of `src` (RGBA, `sw`x`sh`) in its window.
/// The disc is the box around the source's opaque pixels; it is neither stretched nor cropped,
/// only scaled (Lanczos3) so its rim lands on the window's. None without an opaque pixel.
pub(crate) fn disc_in_window(src: &[u8], sw: u32, sh: u32) -> Option<Vec<u8>> {
    if src.len() < (sw as usize).checked_mul(sh as usize)?.checked_mul(4)? {
        return None;
    }
    // The disc's box: its pixels at least half opaque, the middle of its rim's soft edge.
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (i, px) in src
        .chunks_exact(4)
        .take(sw as usize * sh as usize)
        .enumerate()
    {
        if px[3] >= 128 {
            let (x, y) = (i as u32 % sw, i as u32 / sw);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x0 > x1 {
        return None;
    }
    let (dcx, dcy) = ((x0 + x1 + 1) as f32 / 2.0, (y0 + y1 + 1) as f32 / 2.0);
    let side = (x1 - x0 + 1).max(y1 - y0 + 1) as f32;
    let (cx, cy, r) = (UMD_WINDOW_CX, UMD_WINDOW_CY, UMD_WINDOW_R);
    let scale = 2.0 * r / side;
    // The face's pixels over the window, and the source point under their corner.
    let (fx0, fy0) = ((cx - r).floor() as u32, (cy - r).floor() as u32);
    let (fx1, fy1) = (
        ((cx + r).ceil() as u32).min(UMD_W),
        ((cy + r).ceil() as u32).min(UMD_H),
    );
    let (n, m) = (fx1 - fx0, fy1 - fy0);
    let origin = (
        dcx + (fx0 as f32 - cx) / scale,
        dcy + (fy0 as f32 - cy) / scale,
    );
    let disc = crate::lanczos::lanczos_rect(src, sw, sh, origin, (scale, scale), n, m)?;

    let mut face = umd_paint().to_vec();
    for y in 0..m {
        for x in 0..n {
            let (px, py) = ((fx0 + x) as f32 + 0.5, (fy0 + y) as f32 + 0.5);
            let window = (r - (px - cx).hypot(py - cy) + 0.5).clamp(0.0, 1.0);
            let s = ((y * n + x) * 4) as usize;
            let a = disc[s + 3] as f32 / 255.0 * window;
            if a <= 0.0 {
                continue;
            }
            let d = (((fy0 + y) * UMD_W + fx0 + x) * 4) as usize;
            for c in 0..3 {
                let v = disc[s + c] as f32 * a + face[d + c] as f32 * (1.0 - a);
                face[d + c] = v.round().clamp(0.0, 255.0) as u8;
            }
            face[d + 3] = face[d + 3].max((a * 255.0).round() as u8);
        }
    }
    Some(face)
}
