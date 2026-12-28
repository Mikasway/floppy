use std::path::Path;

pub fn cover(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = decode(path)?;
    cover_rgba(&src, sw, sh, w, h)
}

pub fn cover_bytes(bytes: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = decode_png_bytes(bytes)?;
    cover_rgba(&src, sw, sh, w, h)
}

/// A whole picture centred on a soft, full-screen version of itself.
pub fn collection_cover(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || !decodable(w, h) {
        return None;
    }
    let (src, sw, sh) = decode(path)?;
    let (bw, bh) = (w.div_ceil(28), h.div_ceil(28));
    let blur = cover_rgba(&src, sw, sh, bw, bh)?;
    let scale = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let (fw, fh) = ((sw as f32 * scale).round() as u32, (sh as f32 * scale).round() as u32);
    let (fw, fh) = (fw.clamp(1, w), fh.clamp(1, h));
    let (left, top) = ((w - fw) / 2, (h - fh) / 2);
    let (sx, sy) = (sw as f32 / fw as f32, sh as f32 / fh as f32);
    let mut out = vec![0; (w * h * 4) as usize];
    let at = |x: u32, y: u32, c: usize| f32::from(blur[((y * bw + x) * 4) as usize + c]);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    for y in 0..h {
        let by = (((y as f32 + 0.5) * bh as f32 / h as f32) - 0.5).clamp(0.0, bh as f32 - 1.0);
        let (y0, y1) = (by.floor() as u32, by.ceil() as u32);
        for x in 0..w {
            let bx = (((x as f32 + 0.5) * bw as f32 / w as f32) - 0.5).clamp(0.0, bw as f32 - 1.0);
            let (x0, x1) = (bx.floor() as u32, bx.ceil() as u32);
            let front = if (left..left + fw).contains(&x) && (top..top + fh).contains(&y) {
                let (u, v) = ((x - left) as f32 * sx, (y - top) as f32 * sy);
                box_average(&src, sw, sh, u, v, u + sx, v + sy)
            } else {
                [0; 4]
            };
            let pixel = &mut out[((y * w + x) * 4) as usize..][..4];
            let alpha = f32::from(front[3]) / 255.0;
            for c in 0..3 {
                let upper = mix(at(x0, y0, c), at(x1, y0, c), bx.fract());
                let lower = mix(at(x0, y1, c), at(x1, y1, c), bx.fract());
                let back = mix(upper, lower, by.fract());
                pixel[c] = mix(back * 0.72, f32::from(front[c]), alpha).round() as u8;
            }
            pixel[3] = 255;
        }
    }
    Some(out)
}

pub(crate) fn cover_rgba(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    cover_rgba_at(src, sw, sh, w, h, 0.5)
}

/// `cover_rgba` with the rows it keeps placed by `top`: 0.5 centred, 0.0 from the top edge.
pub(crate) fn cover_rgba_at(
    src: &[u8],
    sw: u32,
    sh: u32,
    w: u32,
    h: u32,
    top: f32,
) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 {
        return None;
    }

    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) * top;

    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let y0 = oy + y as f32 / scale;
        let y1 = oy + (y + 1) as f32 / scale;
        for x in 0..w {
            let x0 = ox + x as f32 / scale;
            let x1 = ox + (x + 1) as f32 / scale;
            let px = box_average(src, sw, sh, x0, y0, x1, y1);
            out[((y * w + x) * 4) as usize..][..4].copy_from_slice(&px);
        }
    }
    Some(out)
}

pub(crate) fn box_average(
    src: &[u8],
    sw: u32,
    sh: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
) -> [u8; 4] {
    let xa = (x0.floor().max(0.0) as u32).min(sw - 1);
    let ya = (y0.floor().max(0.0) as u32).min(sh - 1);
    let xb = ((x1.ceil() as u32).max(xa + 1)).min(sw);
    let yb = ((y1.ceil() as u32).max(ya + 1)).min(sh);

    let mut acc = [0u32; 4];
    let mut n = 0u32;
    for y in ya..yb {
        for x in xa..xb {
            let i = ((y * sw + x) * 4) as usize;
            for c in 0..4 {
                acc[c] += src[i + c] as u32;
            }
            n += 1;
        }
    }
    let mut out = [0u8; 4];
    for c in 0..4 {
        out[c] = ((acc[c] + n / 2) / n) as u8;
    }
    out
}

/// The most a picture file may weigh: a wallpaper, a bezel or a label past it is no picture the
/// shelf draws, and none the studio keeps.
pub const MAX_PICTURE_BYTES: u64 = 64 << 20;

/// The widest or tallest picture decoded: twice the biggest label of the floppy-art set
/// (3830x2123).
const MAX_SIDE: u32 = 8192;
/// The most pixels decoded, 64 MB once in RGBA: twice that same label (8.1 million). A picture of
/// a few hundred bytes can claim 65535x65535, gigabytes the console does not have.
const MAX_PIXELS: u64 = 16 * 1024 * 1024;

/// Whether a picture of this size may be decoded, read from its header before any pixel is.
pub fn decodable(width: u32, height: u32) -> bool {
    width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Whether this picture's colour table holds 1 to 256 whole colours: the `png` crate panics on
/// one that is cut short or longer. It reads an empty one as none at all.
pub fn sound_palette(info: &png::Info) -> bool {
    info.color_type != png::ColorType::Indexed
        || info
            .palette
            .as_ref()
            .is_some_and(|p| p.len().is_multiple_of(3) && p.len() <= 256 * 3)
}

pub fn decode(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = crate::plain_file::read(path, MAX_PICTURE_BYTES).ok()?;
    decode_png_bytes(&bytes)
}

pub fn decode_png_bytes(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let orientation = exif_chunk(bytes).and_then(exif_orientation).unwrap_or(1);
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::normalize_to_color8());
    dec.set_limits(png::Limits { bytes: 64 << 20 });

    let mut reader = dec.read_info().ok()?;
    // The decoder's limits hold its own buffers, not the picture: its size is checked here.
    let info = reader.info();
    if !decodable(info.width, info.height) || !sound_palette(info) {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let n = (info.width * info.height) as usize;

    let mut rgba = vec![255u8; n * 4];
    match info.color_type {
        png::ColorType::Rgba => rgba.copy_from_slice(src),
        png::ColorType::Rgb => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].copy_from_slice(&src[i * 3..i * 3 + 3]);
            }
        }
        png::ColorType::Grayscale => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].fill(src[i]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].fill(src[i * 2]);
                rgba[i * 4 + 3] = src[i * 2 + 1];
            }
        }
        png::ColorType::Indexed => return None,
    }
    Some(orient(rgba, info.width, info.height, orientation))
}

fn exif_chunk(png: &[u8]) -> Option<&[u8]> {
    let mut at = 8;
    loop {
        let len = u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = png.get(at + 4..at + 8)?;
        match kind {
            b"eXIf" => return png.get(at + 8..at + 8 + len),
            b"IDAT" | b"IEND" => return None,
            _ => at += 12 + len,
        }
    }
}

/// A picture turned the way its Exif says the camera was held.
pub fn upright(rgba: Vec<u8>, w: u32, h: u32, exif: &[u8]) -> (Vec<u8>, u32, u32) {
    orient(rgba, w, h, exif_orientation(exif).unwrap_or(1))
}

fn exif_orientation(exif: &[u8]) -> Option<u16> {
    let big = match exif.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |i: usize| {
        let b: [u8; 2] = exif.get(i..i + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |i: usize| {
        let b: [u8; 4] = exif.get(i..i + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let ifd = u32_at(4)? as usize;
    let count = u16_at(ifd)? as usize;
    (0..count)
        .map(|n| ifd + 2 + n * 12)
        .find(|&e| u16_at(e) == Some(0x0112))
        .and_then(|e| u16_at(e + 8))
}

fn orient(src: Vec<u8>, w: u32, h: u32, orientation: u16) -> (Vec<u8>, u32, u32) {
    if !(2..=8).contains(&orientation) {
        return (src, w, h);
    }
    let (dw, dh) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; src.len()];
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * dw + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    (out, dw, dh)
}

pub(crate) fn render_svg(svg: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let scale =
        resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    let mut rgba = pixmap.data().to_vec();
    unpremultiply(&mut rgba);
    Some(rgba)
}

fn unpremultiply(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 || a == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = ((*c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod read_bound_tests {
    use super::*;

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[200u8; 16])
                .unwrap();
        }
        out
    }

    #[test]
    fn a_picture_file_past_the_bound_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallpaper.png");
        std::fs::write(&path, tiny_png()).unwrap();
        assert!(decode(&path).is_some(), "control: a small picture decodes");
        // Zeros after the picture: the decoder stops at its end, only the read's bound sees them.
        let mut bytes = tiny_png();
        bytes.resize((64 << 20) + 1, 0);
        std::fs::write(&path, &bytes).unwrap();
        assert!(decode(&path).is_none());
    }

    #[test]
    fn a_picture_too_wide_is_not_decoded() {
        // 8200x8: few pixels, but wider than any picture is decoded.
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 8200, 8);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[0u8; 8200 * 8 * 4])
                .unwrap();
        }
        assert!(decode_png_bytes(&out).is_none());
    }
}
