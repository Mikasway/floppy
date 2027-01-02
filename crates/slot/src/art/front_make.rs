//! A front made from the picture its card names: checked against the card before any pixel is
//! decoded, then cut and shrunk. One that is whole and small enough already is kept byte for byte.

use sha2::{Digest, Sha256};

use super::front_card::Picture;
use super::make;
use crate::cart_build::caught;

/// The width and height a PNG's header says.
fn header(png: &[u8]) -> Option<(u32, u32)> {
    let side = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((side(16)?, side(20)?))
}

fn is_the_cards(bytes: &[u8], card: &Picture) -> bool {
    bytes.len() as u64 == card.bytes
        && format!("{:x}", Sha256::digest(bytes)) == card.sha256
        && header(bytes) == Some(card.size)
}

/// None when the picture is not the card's, or does not read.
pub fn front(bytes: &[u8], card: &Picture) -> Option<Vec<u8>> {
    if !is_the_cards(bytes, card) {
        return None;
    }
    let (src, w, h) = caught(|| slot_ui::decode_png_bytes(bytes)).flatten()?;
    // A picture its Exif turns is not the one the card measured.
    if (w, h) != card.size {
        return None;
    }
    let ([x, y, cw, ch], (fw, fh)) = (card.crop, card.fit);
    if card.crop == [0, 0, w, h] && card.fit == (w, h) {
        return Some(bytes.to_vec());
    }
    // Cut first: what is around the crop must not bleed into its edges.
    let row = |line: u32| {
        let at = ((line * w + x) * 4) as usize;
        &src[at..at + cw as usize * 4]
    };
    let cut: Vec<u8> = (y..y + ch).flat_map(row).copied().collect();
    let small = slot_ui::cover_lanczos(&cut, cw, ch, fw, fh)?;
    make::encoded(fw, fh, png::ColorType::Rgba, &small)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::front_card::{tests::{cards, good}, FrontCard, FrontCards};
    use crate::cart_workers_tests::png_of;
    use serde_json::{json, Value};

    fn read(card: Value) -> Picture {
        match FrontCards::parse(&cards(json!({"a": card}))).unwrap().get("a") {
            Some(FrontCard::Good(picture)) => picture.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn card(png: &[u8], size: (u32, u32), fit: (u32, u32)) -> Picture {
        read(good("a.png", png, size, fit))
    }

    fn sides(png: &[u8]) -> (u32, u32) {
        let (_, w, h) = slot_ui::decode_png_bytes(png).unwrap();
        (w, h)
    }

    #[test]
    fn a_whole_picture_small_enough_is_kept_byte_for_byte() {
        for side in [256, 512] {
            let png = png_of((side, side));
            assert_eq!(front(&png, &card(&png, (side, side), (side, side))), Some(png));
        }
    }

    #[test]
    fn a_larger_one_is_shrunk() {
        let png = png_of((1024, 900));
        let made = front(&png, &card(&png, (1024, 900), (512, 450))).unwrap();
        assert_eq!(sides(&made), (512, 450));
    }

    /// Red all around a blue square: only blue is left, to the edges.
    #[test]
    fn what_is_around_the_crop_does_not_show() {
        let pixel = |i: u32| match (20..120).contains(&(i % 140)) && (10..110).contains(&(i / 140)) {
            true => [0, 0, 255, 255],
            false => [255, 0, 0, 255],
        };
        let pixels: Vec<u8> = (0..140 * 130).flat_map(pixel).collect();
        let png = make::encoded(140, 130, png::ColorType::Rgba, &pixels).unwrap();
        for fit in [100, 50] {
            let mut raw = good("a.png", &png, (140, 130), (fit, fit));
            raw["crop"] = json!([20, 10, 100, 100]);
            let made = front(&png, &read(raw)).unwrap();
            let (rgba, w, h) = slot_ui::decode_png_bytes(&made).unwrap();
            assert_eq!((w, h), (fit, fit));
            assert!(rgba.chunks_exact(4).all(|p| p == [0, 0, 255, 255]), "{fit}");
        }
    }

    #[test]
    fn a_picture_that_is_not_the_cards_is_dropped() {
        let png = png_of((60, 60));
        let good = card(&png, (60, 60), (60, 60));
        assert!(front(&png, &good).is_some());
        let mut other = png.clone();
        *other.last_mut().unwrap() ^= 1;
        assert_eq!(front(&other, &good), None, "the same weight, another print");
        assert_eq!(front(&png, &Picture { bytes: 1, ..good.clone() }), None);
        assert_eq!(front(&png, &Picture { size: (61, 60), ..good }), None);
    }

    /// Their prints are right: the card itself was made from a bad file.
    #[test]
    fn a_bad_file_with_the_right_print_is_dropped() {
        let png = png_of((60, 60));
        let mut huge = png.clone();
        huge[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
        let cut = png[..png.len() / 2].to_vec();
        for bad in [huge, cut, b"GIF89a".to_vec(), Vec::new()] {
            let mut card = card(&png, (60, 60), (60, 60));
            card.bytes = bad.len() as u64;
            card.sha256 = format!("{:x}", Sha256::digest(&bad));
            assert_eq!(front(&bad, &card), None, "{} bytes", bad.len());
        }
    }
}
