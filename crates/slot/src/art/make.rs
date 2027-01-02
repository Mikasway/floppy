use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::house_label::{stops, Label};
use slot_ui::hue::{fallback_hue, logo_luma};

use super::index::Look;
use crate::save_backup::exclusive;

pub const STUDIO_CACHE: &str = "Cache/art/studio";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Real,
    Logo,
}

pub(super) fn encoded(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(pixels).ok()?;
    }
    Some(out)
}

fn webp_as_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let (width, height) = decoder.dimensions();
    if !slot_ui::decodable(width, height) {
        return None;
    }
    let color = match decoder.has_alpha() {
        true => png::ColorType::Rgba,
        false => png::ColorType::Rgb,
    };
    let mut pixels = vec![0; decoder.output_buffer_size()?];
    decoder.read_image(&mut pixels).ok()?;
    encoded(width, height, color, &pixels)
}

pub fn as_png(bytes: &[u8]) -> Option<Cow<'_, [u8]>> {
    if bytes.starts_with(b"RIFF") {
        return webp_as_png(bytes).map(Cow::Owned);
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Some(Cow::Borrowed(bytes));
    }
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    decoder.read_info().ok()?;
    let info = decoder.info()?;
    if !slot_ui::decodable(u32::from(info.width), u32::from(info.height)) {
        return None;
    }
    let pixels = decoder.decode().ok()?;
    let color = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => png::ColorType::Rgb,
        jpeg_decoder::PixelFormat::L8 => png::ColorType::Grayscale,
        _ => return None,
    };
    encoded(
        u32::from(info.width),
        u32::from(info.height),
        color,
        &pixels,
    )
    .map(Cow::Owned)
}

pub fn real_label(scan: &[u8], platform: Platform) -> Option<Vec<u8>> {
    Label::full(&as_png(scan)?, platform).map(|l| l.png())
}

pub fn logo_label(
    wheel: &[u8],
    look: Option<&Look>,
    stem: &str,
    platform: Platform,
) -> Option<Vec<u8>> {
    let wheel = as_png(wheel)?;
    let wheel = &wheel[..];
    let deep = automatic_ground(wheel, look, stem);
    Label::from_png(wheel, deep, platform, look.and_then(|l| l.band)).map(|l| l.png())
}

pub fn automatic_ground(wheel: &[u8], look: Option<&Look>, stem: &str) -> [u8; 3] {
    match look {
        Some(look) => look.ground,
        None => stops(fallback_hue(stem), logo_luma(wheel)).0,
    }
}

pub fn text_label(cart: &Cart, colour: [u8; 3]) -> Vec<u8> {
    let (w, h) = slot_ui::label_size(cart);
    slot_ui::house_label::text_png(&slot_ui::text_label(cart, colour), w, h, colour)
}

pub fn label_path(root: &Path, cart: &Cart) -> PathBuf {
    root.join("Labels")
        .join(cart.platform.dir_name())
        .join(format!("{}.png", cart.stem))
}

fn part_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

fn write_part(path: &Path, png: &[u8]) -> std::io::Result<PathBuf> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = part_of(path);
    let mut file = std::fs::File::create(&part)?;
    if let Err(e) = file.write_all(png).and_then(|()| file.sync_all()) {
        // A full card: the piece written would only take room.
        drop(file);
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(part)
}

pub fn write_new(path: &Path, png: &[u8]) -> std::io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    let part = write_part(path, png)?;
    if path.exists() {
        let _ = std::fs::remove_file(&part);
        return Ok(false);
    }
    std::fs::rename(&part, path)?;
    Ok(true)
}

pub fn keep_existing(root: &Path, cart: &Cart) -> std::io::Result<()> {
    let label = label_path(root, cart);
    let kept = root.join(STUDIO_CACHE).join("existing.png");
    if !label.is_file() || kept.is_file() {
        return Ok(());
    }
    write_replacing(&kept, &read_art(&label)?)
}

pub fn kept_label(root: &Path, cart: &Cart) -> std::io::Result<Option<PathBuf>> {
    let kept = root.join(STUDIO_CACHE).join("existing.png");
    if kept.is_file() {
        return Ok(Some(kept));
    }
    match cart.label {
        // A patched cartridge that wore its original's: that label was never its own to keep.
        Some(_) if crate::patch::shelf::borrowed_label(cart).is_some() => Ok(None),
        Some(_) => Err(std::io::ErrorKind::NotFound.into()),
        None => Ok(None),
    }
}

pub fn apply_label(root: &Path, cart: &Cart, src: Option<&Path>) -> std::io::Result<()> {
    let label = label_path(root, cart);
    let _one = exclusive();
    super::kept::keep_current(root, cart)?;
    let done = match src {
        Some(src) => write_replacing(&label, &read_art(src)?),
        None if label.exists() => {
            // No write_replacing here: a label taken away forgets its size itself.
            let gone = std::fs::remove_file(&label);
            slot_ui::forget_label_dims(&label);
            gone
        }
        None => Ok(()),
    };
    forget_cached(root, cart);
    done
}

pub fn relabel(root: &Path, cart: &Cart, png: &[u8]) -> std::io::Result<()> {
    let label = label_path(root, cart);
    let _one = exclusive();
    super::kept::keep_current(root, cart)?;
    let done = write_replacing(&label, png);
    forget_cached(root, cart);
    done
}

fn forget_cached(root: &Path, cart: &Cart) {
    let _ = std::fs::remove_file(crate::label_cache::cache_path(root, cart));
}

/// A label, wheel or studio picture read back from the card: a plain file no heavier than a
/// picture the shelf draws, so a label on show can always be kept and put back.
pub fn read_art(path: &Path) -> std::io::Result<Vec<u8>> {
    slot_ui::plain_file::read(path, slot_ui::MAX_PICTURE_BYTES)
}

pub fn write_replacing(path: &Path, png: &[u8]) -> std::io::Result<()> {
    let part = write_part(path, png)?;
    let done = std::fs::rename(&part, path);
    if remembered_picture(path) {
        slot_ui::forget_label_dims(path);
        // Only a card label is dated by the label cache: forgetting anything else would drop
        // every learned date for nothing.
        if crate::label_cache::is_card_label(path) {
            crate::label_cache::forget_stamp(path);
        }
    }
    done
}

/// A picture the shelf remembers between drawings: rewriting it must make the shelf forget it.
/// Labels/<platform>/*.png and the studio's pictures (Cache/art/studio/*.png, read back by
/// size for every game); any other file (CRC cache, json index) keeps what was learned.
fn remembered_picture(path: &Path) -> bool {
    crate::label_cache::is_card_label(path) || studio_picture(path)
}

fn studio_picture(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        && path.parent().is_some_and(|dir| dir.ends_with(STUDIO_CACHE))
}

#[cfg(test)]
mod decode_bound_tests {
    use super::*;

    /// 742 bytes of webp, one colour, 4200x4200: 70 MB once decoded.
    const MANY_PIXELS: &[u8] = include_bytes!("../../tests/fixtures/label_bomb_pixels.webp");
    /// 8200x8: too wide, however few its pixels.
    const TOO_WIDE: &[u8] = include_bytes!("../../tests/fixtures/label_bomb_side.webp");
    /// 3830x2123, the size of the biggest label in the floppy-art set.
    const BIGGEST_REAL: &[u8] = include_bytes!("../../tests/fixtures/label_biggest_real.webp");
    /// A grey JPEG of 8200x8: too wide, however few its pixels.
    const TOO_WIDE_JPEG: &[u8] = include_bytes!("../../tests/fixtures/label_bomb_side.jpg");

    #[test]
    fn a_jpeg_too_wide_is_not_decoded() {
        assert!(as_png(TOO_WIDE_JPEG).is_none());
    }

    #[test]
    fn a_webp_claiming_too_many_pixels_is_not_decoded() {
        assert!(webp_as_png(MANY_PIXELS).is_none());
    }

    #[test]
    fn a_webp_too_wide_is_not_decoded() {
        assert!(webp_as_png(TOO_WIDE).is_none());
    }

    #[test]
    fn the_biggest_real_label_still_decodes() {
        let png = webp_as_png(BIGGEST_REAL).expect("a real label size decodes");
        let header = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        assert_eq!((header.info().width, header.info().height), (3830, 2123));
    }
}
