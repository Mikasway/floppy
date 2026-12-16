//! The core sockets and chips drawn bigger than their bitmaps: each part's face is drawn `FACE_K`
//! times its bitmap's size, so its name stays sharp on the board's bigger seats.

use crate::cart::CartFace;

/// How many times its bitmap's size a socket's or a chip's face is drawn.
pub const FACE_K: f32 = 1.5;

/// `face` resampled `k` times its size, bilinear on premultiplied texels.
pub fn upscale(face: &CartFace, k: f32) -> CartFace {
    let (w, h) = (
        (face.w as f32 * k).round() as u32,
        (face.h as f32 * k).round() as u32,
    );
    let px = |x: i64, y: i64| -> [f32; 4] {
        let x = x.clamp(0, face.w as i64 - 1) as u32;
        let y = y.clamp(0, face.h as i64 - 1) as u32;
        let i = ((y * face.w + x) * 4) as usize;
        let a = face.rgba[i + 3] as f32 / 255.0;
        [
            face.rgba[i] as f32 * a,
            face.rgba[i + 1] as f32 * a,
            face.rgba[i + 2] as f32 * a,
            a,
        ]
    };
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let sx = (x as f32 + 0.5) * face.w as f32 / w as f32 - 0.5;
            let sy = (y as f32 + 0.5) * face.h as f32 / h as f32 - 0.5;
            let (x0, y0) = (sx.floor() as i64, sy.floor() as i64);
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let mut c = [0.0f32; 4];
            for (dx, dy, wgt) in [
                (0, 0, (1.0 - fx) * (1.0 - fy)),
                (1, 0, fx * (1.0 - fy)),
                (0, 1, (1.0 - fx) * fy),
                (1, 1, fx * fy),
            ] {
                let p = px(x0 + dx, y0 + dy);
                for k in 0..4 {
                    c[k] += p[k] * wgt;
                }
            }
            let a = c[3];
            let un = |v: f32| match a > 0.0 {
                true => (v / a).round().clamp(0.0, 255.0) as u8,
                false => 0,
            };
            rgba.extend_from_slice(&[un(c[0]), un(c[1]), un(c[2]), (a * 255.0).round() as u8]);
        }
    }
    CartFace { rgba, w, h }
}
