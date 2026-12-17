//! A card photo as a card's face: the picture of the whole card (`Labels/<platform>/<stem>.card.png`)
//! cut to the card's outline and stretched to the card's size. Each photo is decoded once and kept,
//! at the card's size, for as long as its file is unchanged.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use slot_store::Cart;

/// Photos kept ready, the oldest dropped first: a card face is up to ~200 KB (a UMD, 224x224 RGBA).
const KEPT: usize = 32;
/// A larger file is no card photo and is not read.
const MAX_BYTES: u64 = 8 << 20;

struct Kept {
    path: PathBuf,
    stamp: (u64, u64),
    size: (u32, u32),
    rgba: Arc<Vec<u8>>,
}

fn kept() -> &'static Mutex<VecDeque<Kept>> {
    static KEPT_PHOTOS: OnceLock<Mutex<VecDeque<Kept>>> = OnceLock::new();
    KEPT_PHOTOS.get_or_init(Mutex::default)
}

/// The cart's card photo at `w`x`h`, when it has one: not yet cut to the card's silhouette.
pub(crate) fn card_photo_rgba(cart: &Cart, w: u32, h: u32) -> Option<Vec<u8>> {
    let path = slot_store::card_photo(cart)?;
    photo_at(&path, w, h)
}

fn photo_at(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_BYTES {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64);
    let stamp = (meta.len(), mtime);
    {
        let list = kept().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = list
            .iter()
            .find(|k| k.path == path && k.stamp == stamp && k.size == (w, h))
        {
            return Some(k.rgba.to_vec());
        }
    }
    let (src, sw, sh) = crate::art::decode(path)?;
    let rgba = Arc::new(fit_card(&src, sw, sh, w, h)?);
    let mut list = kept().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|k| !(k.path == path && k.size == (w, h)));
    if list.len() >= KEPT {
        list.pop_front();
    }
    list.push_back(Kept {
        path: path.to_path_buf(),
        stamp,
        size: (w, h),
        rgba: rgba.clone(),
    });
    Some(rgba.to_vec())
}

/// The photo's card (what is not see-through), stretched to `w`x`h`.
fn fit_card(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    let (mut x0, mut y0, mut x1, mut y1) = (sw, sh, 0, 0);
    for (i, px) in src.chunks_exact(4).enumerate() {
        if px[3] < 128 {
            continue;
        }
        let (x, y) = (i as u32 % sw, i as u32 / sw);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + 1);
        y1 = y1.max(y + 1);
    }
    if x1 <= x0 || y1 <= y0 || w == 0 || h == 0 {
        return None;
    }
    let (sx, sy) = ((x1 - x0) as f32 / w as f32, (y1 - y0) as f32 / h as f32);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let px = crate::art::box_average(
                src,
                sw,
                sh,
                x0 as f32 + x as f32 * sx,
                y0 as f32 + y as f32 * sy,
                x0 as f32 + (x + 1) as f32 * sx,
                y0 as f32 + (y + 1) as f32 * sy,
            );
            out[((y * w + x) * 4) as usize..][..4].copy_from_slice(&px);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png data");
    }

    #[test]
    fn the_photo_is_cut_to_its_card_and_stretched_to_the_size() {
        // A 4x4 picture whose card is its red middle 2x2, the rest see-through.
        let mut src = vec![0u8; 4 * 4 * 4];
        for (i, px) in src.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % 4, i / 4);
            if (1..3).contains(&x) && (1..3).contains(&y) {
                px.copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        let out = fit_card(&src, 4, 4, 6, 8).expect("a card");
        assert!(out.chunks_exact(4).all(|px| px == [255, 0, 0, 255]));
        assert!(
            fit_card(&[0u8; 16], 2, 2, 6, 8).is_none(),
            "an empty picture is no card"
        );
    }

    #[test]
    fn a_photo_is_kept_and_read_again_once_changed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("Game.card.png");
        write_png(&path, 1, 1, &[0, 255, 0, 255]);
        let green = photo_at(&path, 3, 3).expect("a photo");
        assert_eq!(&green[..4], &[0, 255, 0, 255]);
        write_png(&path, 2, 1, &[0, 0, 255, 255, 0, 0, 255, 255]);
        let blue = photo_at(&path, 3, 3).expect("a photo");
        assert_eq!(
            &blue[..4],
            &[0, 0, 255, 255],
            "a changed photo was not read again"
        );
    }
}
