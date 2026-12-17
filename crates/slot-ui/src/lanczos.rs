//! Lanczos3 resampling, for the PlayStation disc's label photo: the same crop as
//! `art::cover_rgba`, but sharper than its block average.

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

/// `src` (RGBA, `sw`x`sh`) scaled to fill `w`x`h`, centred and cropped like `art::cover_rgba`.
/// Two passes (across, then down) on alpha-premultiplied values.
pub fn cover_lanczos(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 || src.len() < (sw * sh * 4) as usize {
        return None;
    }
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) / 2.0;
    let (xt, yt) = (taps(sw, w, ox, scale), taps(sh, h, oy, scale));
    let (sw, w) = (sw as usize, w as usize);

    let mut mid = vec![0f32; w * sh as usize * 4];
    for y in 0..sh as usize {
        for (x, t) in xt.iter().enumerate() {
            let acc = &mut mid[(y * w + x) * 4..][..4];
            for &(i, k) in t {
                let p = &src[(y * sw + i) * 4..][..4];
                let a = p[3] as f32 / 255.0;
                for c in 0..3 {
                    acc[c] += p[c] as f32 * a * k;
                }
                acc[3] += p[3] as f32 * k;
            }
        }
    }

    let mut out = vec![0u8; w * h as usize * 4];
    for (y, t) in yt.iter().enumerate() {
        for x in 0..w {
            let mut acc = [0f32; 4];
            for &(j, k) in t {
                let p = &mid[(j * w + x) * 4..][..4];
                for c in 0..4 {
                    acc[c] += p[c] * k;
                }
            }
            let a = acc[3].round().clamp(0.0, 255.0);
            if a == 0.0 {
                continue;
            }
            let px = &mut out[(y * w + x) * 4..][..4];
            for c in 0..3 {
                px[c] = (acc[c] * 255.0 / acc[3]).round().clamp(0.0, 255.0) as u8;
            }
            px[3] = a as u8;
        }
    }
    Some(out)
}
