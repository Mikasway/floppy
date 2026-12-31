use slot_retro::{GBA_H, GBA_W};

/// The picture kept with a state. Of a taller frame, a DS game's, the middle of the top screen:
/// its rows are longer than the picture's.
pub fn of(xrgb8888: &[u8], (w, h): (u32, u32)) -> Option<Vec<u8>> {
    if w <= GBA_W || h < 2 * GBA_H || xrgb8888.len() < (w * h * 4) as usize {
        return png(xrgb8888);
    }
    let (left, top) = ((w - GBA_W) / 2, (h / 2 - GBA_H) / 2);
    let rows = (top..top + GBA_H).flat_map(|y| {
        let from = ((y * w + left) * 4) as usize;
        &xrgb8888[from..from + (GBA_W * 4) as usize]
    });
    png(&rows.copied().collect::<Vec<u8>>())
}

pub fn png(xrgb8888: &[u8]) -> Option<Vec<u8>> {
    let n = (GBA_W * GBA_H) as usize;
    if xrgb8888.len() < n * 4 {
        return None;
    }
    let mut rgb = Vec::with_capacity(n * 3);
    for px in xrgb8888[..n * 4].chunks_exact(4) {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }

    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, GBA_W, GBA_H);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(&rgb).ok()?;
    writer.finish().ok()?;
    Some(out)
}
