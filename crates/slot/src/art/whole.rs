//! A picture of any shape made into a label that shows all of it: laid on a plain ground of the
//! label's own shape, where the cart's label would cut it to its size.

use slot_store::{Cart, Platform};

use super::make::{as_png, encoded};

/// How many times bigger than on the cart the label is drawn. A whole number: of the very shape
/// of its place, nothing of it is cut there.
const SCALE: u32 = 4;
/// The share of the label the picture may take, along the side it fills.
const SHARE: f32 = 0.95;

/// `picture` whole on the label of `cart`, as a PNG. None when it is no picture, one bigger than
/// the console decodes, or one where nothing is seen.
pub fn whole_label(picture: &[u8], cart: &Cart) -> Option<Vec<u8>> {
    let (mut art, w, h) = slot_ui::decode_png_bytes(&as_png(picture)?)?;
    let ground = ground_of(&art)?;
    flatten(&mut art, ground);
    // The place of a game without a label: the one it has now may have picked another cart.
    let (lw, lh) = slot_ui::label_size(&Cart {
        label: None,
        ..cart.clone()
    });
    let (lw, lh) = (lw * SCALE, lh * SCALE);
    let (aw, ah) = fitted((w, h), (lw, lh), matches!(cart.platform, Platform::Ps1 | Platform::Dc));
    let art = slot_ui::cover_lanczos(&art, w, h, aw, ah)?;
    let mut label = ground.repeat((lw * lh) as usize);
    let (x0, y0) = ((lw - aw) / 2, (lh - ah) / 2);
    let row = (aw * 3) as usize;
    for (y, line) in art.chunks_exact((aw * 4) as usize).enumerate() {
        let at = (((y0 + y as u32) * lw + x0) * 3) as usize;
        for (to, from) in label[at..at + row]
            .chunks_exact_mut(3)
            .zip(line.chunks_exact(4))
        {
            to.copy_from_slice(&from[..3]);
        }
    }
    encoded(lw, lh, png::ColorType::Rgb, &label)
}

/// The size of the picture on the label, its shape kept. On a disc, its corners are inside the
/// circle.
fn fitted((w, h): (u32, u32), (lw, lh): (u32, u32), disc: bool) -> (u32, u32) {
    let (fw, fh) = (w as f32, h as f32);
    let scale = match disc {
        true => lw as f32 / fw.hypot(fh),
        false => (lw as f32 / fw).min(lh as f32 / fh),
    } * SHARE;
    let side = |n: f32, most: u32| ((n * scale).round() as u32).clamp(1, most);
    (side(fw, lw), side(fh, lh))
}

/// The picture's own colour, darker: what is seen of it, on average.
fn ground_of(rgba: &[u8]) -> Option<[u8; 3]> {
    let mut sum = [0u64; 3];
    let mut seen = 0;
    for px in rgba.chunks_exact(4) {
        let a = u64::from(px[3]);
        for (s, c) in sum.iter_mut().zip(px) {
            *s += u64::from(*c) * a;
        }
        seen += a;
    }
    (seen > 0).then(|| sum.map(|s| (s * 9 / (seen * 20)) as u8))
}

/// Before it is shrunk: the colour hidden under see-through pixels would show around the rest.
fn flatten(rgba: &mut [u8], ground: [u8; 3]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        for (c, g) in px.iter_mut().zip(ground) {
            *c = ((u32::from(*c) * a + u32::from(g) * (255 - a) + 127) / 255) as u8;
        }
        px[3] = 255;
    }
}
