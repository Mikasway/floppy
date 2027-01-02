//! Lanczos3 resampling, for the label pictures: the same crop as `art::cover_rgba`, but sharper
//! than its block average.

use std::f32::consts::PI;

const A: f32 = 3.0;

fn lanczos(x: f32) -> f32 {
    if x == 0.0 {
        return 1.0;
    }
    if x.abs() >= A {
        return 0.0;
    }
    let px = PI * x;
    A * px.sin() * (px / A).sin() / (px * px)
}

/// For each output pixel along one axis, the source pixels it reads (edges repeated) and their
/// weights, which sum to 1. Shrinking widens the kernel by the scale factor.
fn taps(n_src: u32, n_out: u32, offset: f32, scale: f32) -> Vec<Vec<(usize, f32)>> {
    let stretch = (1.0 / scale).max(1.0);
    let reach = A * stretch;
    (0..n_out)
        .map(|o| {
            let c = offset + (o as f32 + 0.5) / scale;
            let (lo, hi) = ((c - reach).floor() as i64, (c + reach).ceil() as i64);
            let mut t: Vec<(usize, f32)> = (lo..=hi)
                .map(|i| {
                    let k = lanczos((i as f32 + 0.5 - c) / stretch);
                    (i.clamp(0, n_src as i64 - 1) as usize, k)
                })
                .filter(|&(_, k)| k != 0.0)
                .collect();
            let sum: f32 = t.iter().map(|&(_, k)| k).sum();
            t.iter_mut().for_each(|tap| tap.1 /= sum);
            t
        })
        .collect()
}

/// Sides past this are refused: the picture would cost too much to read.
const MAX_SIDE: u32 = 16384;
/// Per pixel between the passes: premultiplied RGB, alpha, then straight RGB (for the colour
/// of a pixel that comes out see-through, as the label cache keeps only RGB).
const N: usize = 7;

/// `src` (RGBA, `sw`x`sh`) scaled to fill `w`x`h`, centred and cropped like `art::cover_rgba`.
/// Two passes (across, then down) on alpha-premultiplied values, reading only the source rows
/// the output needs.
pub fn cover_lanczos(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) / 2.0;
    lanczos_rect(src, sw, sh, (ox, oy), (scale, scale), w, h)
}

/// `cover_lanczos`, but never more than `trim` of a side is cut: past that, the rest is squeezed in.
pub(crate) fn cover_lanczos_within(src: &[u8], (sw, sh): (u32, u32), (w, h): (u32, u32), trim: f32) -> Option<Vec<u8>> {
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let along = |n: u32, out: u32| scale.min(out as f32 / (n as f32 * (1.0 - trim)));
    let (sx, sy) = (along(sw, w), along(sh, h));
    let ox = (sw as f32 - w as f32 / sx) / 2.0;
    let oy = (sh as f32 - h as f32 / sy) / 2.0;
    lanczos_rect(src, sw, sh, (ox, oy), (sx, sy), w, h)
}

/// A cartridge's label picture at its sticker's size, cropped like `art::cover_rgba_at`. One smaller
/// than its sticker is filled as it always was: there is nothing to shrink.
pub(crate) fn label_rgba_at(src: &[u8], sw: u32, sh: u32, w: u32, h: u32, top: f32) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 {
        return None;
    }
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    if scale >= 1.0 {
        return crate::art::cover_rgba_at(src, sw, sh, w, h, top);
    }
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) * top;
    lanczos_rect(src, sw, sh, (ox, oy), (scale, scale), w, h)
}

/// `label_rgba_at` of a picture file, centred.
pub fn label_cover(path: &std::path::Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = crate::art::decode(path)?;
    label_rgba_at(&src, sw, sh, w, h, 0.5)
}

/// `src` (RGBA, `sw`x`sh`) read from `(ox, oy)` (source pixels) at `(sx, sy)`, into `w`x`h`;
/// past the source's edges its edge pixels are repeated.
pub(crate) fn lanczos_rect(
    src: &[u8],
    sw: u32,
    sh: u32,
    (ox, oy): (f32, f32),
    (sx, sy): (f32, f32),
    w: u32,
    h: u32,
) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 || sw > MAX_SIDE || sh > MAX_SIDE {
        return None;
    }
    if src.len() < (sw as usize).checked_mul(sh as usize)?.checked_mul(4)? {
        return None;
    }
    if w == 0 || h == 0 {
        return Some(Vec::new());
    }
    if ![sx, sy].iter().all(|s| s.is_finite() && *s > 0.0) || !(ox.is_finite() && oy.is_finite()) {
        return None;
    }
    let (xt, yt) = (taps(sw, w, ox, sx), taps(sh, h, oy, sy));
    let rows = yt.iter().flatten().map(|&(j, _)| j);
    let (y0, y1) = (rows.clone().min()?, rows.max()?);
    let (sw, w, h) = (sw as usize, w as usize, h as usize);

    let mut mid = vec![0f32; w * (y1 - y0 + 1) * N];
    let mut row = vec![0f32; sw * N];
    for y in y0..=y1 {
        for (x, p) in src[y * sw * 4..][..sw * 4].chunks_exact(4).enumerate() {
            let px = &mut row[x * N..][..N];
            for c in 0..3 {
                px[c] = p[c] as f32 * p[3] as f32 / 255.0;
                px[4 + c] = p[c] as f32;
            }
            px[3] = p[3] as f32;
        }
        let line = &mut mid[(y - y0) * w * N..][..w * N];
        for (x, t) in xt.iter().enumerate() {
            let acc = &mut line[x * N..][..N];
            for &(i, k) in t {
                for c in 0..N {
                    acc[c] += row[i * N + c] * k;
                }
            }
        }
    }

    let mut out = vec![0u8; w * h * 4];
    for (y, t) in yt.iter().enumerate() {
        for x in 0..w {
            let mut acc = [0f32; N];
            for &(j, k) in t {
                let p = &mid[((j - y0) * w + x) * N..][..N];
                for c in 0..N {
                    acc[c] += p[c] * k;
                }
            }
            let a = acc[3].round().clamp(0.0, 255.0);
            let px = &mut out[(y * w + x) * 4..][..4];
            for c in 0..3 {
                let v = if a == 0.0 {
                    acc[4 + c]
                } else {
                    acc[c] * 255.0 / acc[3]
                };
                px[c] = v.round().clamp(0.0, 255.0) as u8;
            }
            px[3] = a as u8;
        }
    }
    Some(out)
}
