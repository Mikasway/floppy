//! Real labels for the NES / Famicom, SNES, Mega Drive, Master System and Game Gear carts, and
//! real PlayStation and Dreamcast disc and PSP UMD prints, cut out of the pictures of the carts and discs in
//! the LaunchBox Games Database.
//!
//! Ported from Slot. for the TrimUI Brick (github.com/LordNordyx/slot-brick, GPL-3.0): the
//! lists of pictures (System/*-labels.txt, built from LaunchBox's metadata) ship on the card,
//! a game is found in them by its name, and only a picture of the standard cart is cut, at
//! the place its label always sits, so what lands on the shelf is the label as it was printed.
//! The PSP, Mega Drive, Master System and Game Gear lists and cuts are Floppy's own
//! (tools/make-cart-labels.py), measured on LaunchBox's pictures the same way.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use slot_store::{same_title_match, Cart, Platform};
use slot_ui::HomeMould;

use super::source::{self, Source};
use crate::update::UpdateFail;

pub const PHOTOS: &str = "https://images.launchbox-app.com/";
/// Pictures tried per game before giving up: the first may be a gold or odd cart.
const PHOTO_TRIES: usize = 3;
/// A cut label's longer side at most.
const LABEL_MAX: u32 = 512;

/// A cart (or disc) whose label is cut from pictures of it: its picture list, its outline's
/// shape (height / width), where its label sits, where its art surely is, and where plain
/// plastic shows (beside the label, to learn the plastic's colour, and where it must be that
/// colour), all as fractions of the outline.
pub struct CartPhoto {
    pub index: &'static str,
    aspect: (f32, f32),
    label: [f32; 4],
    art: [f32; 4],
    side: [f32; 4],
    plain: [[f32; 4]; 2],
    /// The cut's shape (width / height) where the photos vary around a label's: the cut is
    /// trimmed to it, centred, so the shelf reads the right cart from it.
    shape: Option<f32>,
    disc: bool,
}

/// The NES cart: label top right of a full-height grip.
const NES_PHOTO: CartPhoto = CartPhoto {
    index: "System/nes-cart-labels.txt",
    aspect: (1.08, 1.16),
    label: [0.405, 0.006, 0.865, 0.680],
    art: [0.405, 0.006, 0.865, 0.680],
    side: [0.02, 0.3, 0.065, 0.6],
    plain: [[0.42, 0.73, 0.85, 0.80], [0.885, 0.1, 0.93, 0.6]],
    shape: None,
    disc: false,
};

/// The US SNES cart: label across the top of the middle, ridged wings either side.
const SNES_PHOTO: CartPhoto = CartPhoto {
    index: "System/snes-cart-labels.txt",
    aspect: (0.62, 0.67),
    label: [0.200, 0.008, 0.807, 0.432],
    art: [0.200, 0.008, 0.807, 0.432],
    side: [0.04, 0.35, 0.10, 0.65],
    plain: [[0.25, 0.47, 0.75, 0.55], [0.88, 0.2, 0.97, 0.8]],
    shape: None,
    disc: false,
};

/// The Super Famicom and PAL SNES cart: rounder, the label wide across the top of the front.
const SNES_PAL_PHOTO: CartPhoto = CartPhoto {
    index: "System/snes-pal-cart-labels.txt",
    aspect: (0.64, 0.78),
    label: [0.085, 0.085, 0.915, 0.42],
    art: [0.3, 0.15, 0.7, 0.38],
    side: [0.25, 0.52, 0.75, 0.58],
    plain: [[0.2, 0.75, 0.8, 0.85], [0.04, 0.55, 0.12, 0.85]],
    shape: None,
    disc: false,
};

/// The Famicom cart (Slot. for the TrimUI Brick's cut): a landscape label over the connector
/// tab, read against the plastic under it and at its left edge.
const FAMICOM_PHOTO: CartPhoto = CartPhoto {
    index: "System/famicom-cart-labels.txt",
    aspect: (0.6, 0.7),
    label: [0.09, 0.125, 0.91, 0.74],
    art: [0.25, 0.25, 0.75, 0.65],
    side: [0.3, 0.9, 0.7, 0.95],
    plain: [[0.1, 0.9, 0.9, 0.97], [0.03, 0.3, 0.06, 0.6]],
    shape: None,
    disc: false,
};

/// The Mega Drive / Genesis cart sold in America and Europe: the label down the middle of the
/// front, black grips either side and plastic below it (EA's and Accolade's taller carts are
/// another shape and are left out).
const MD_PHOTO: CartPhoto = CartPhoto {
    index: "System/md-cart-labels.txt",
    aspect: (0.6, 0.72),
    label: [0.155, 0.0, 0.845, 0.85],
    art: [0.3, 0.2, 0.7, 0.7],
    side: [0.03, 0.3, 0.1, 0.7],
    plain: [[0.2, 0.9, 0.8, 0.97], [0.88, 0.2, 0.95, 0.8]],
    // A Genesis / European label scan's, 600x500: the photos cut 1.13 to 1.35 by the outline
    // the spec takes, most 1.20 to 1.30, across the line to the Japanese cart.
    shape: Some(1.2),
    disc: false,
};

/// The Japanese Mega Drive cart: a wider label, ridged grips.
const MD_JP_PHOTO: CartPhoto = CartPhoto {
    index: "System/md-jp-cart-labels.txt",
    aspect: (0.58, 0.7),
    label: [0.125, 0.0, 0.87, 0.835],
    art: [0.3, 0.2, 0.7, 0.7],
    side: [0.02, 0.3, 0.08, 0.7],
    plain: [[0.2, 0.88, 0.8, 0.97], [0.91, 0.2, 0.97, 0.8]],
    // A Japanese label scan's, 600x450: the photos cut about 1.41, wider than any scan.
    shape: Some(4.0 / 3.0),
    disc: false,
};

/// The Master System cart: its label is the strip across the top; the rest is black plastic.
const SMS_PHOTO: CartPhoto = CartPhoto {
    index: "System/sms-cart-labels.txt",
    aspect: (0.58, 0.7),
    label: [0.02, 0.02, 0.98, 0.235],
    art: [0.1, 0.05, 0.9, 0.2],
    side: [0.3, 0.6, 0.7, 0.8],
    plain: [[0.2, 0.45, 0.8, 0.9], [0.05, 0.5, 0.15, 0.9]],
    shape: None,
    disc: false,
};

/// The Game Gear cart: an almost square label in the middle of a black front.
const GG_PHOTO: CartPhoto = CartPhoto {
    index: "System/gg-cart-labels.txt",
    aspect: (0.95, 1.1),
    label: [0.09, 0.185, 0.91, 0.77],
    art: [0.25, 0.3, 0.75, 0.65],
    side: [0.02, 0.3, 0.06, 0.7],
    plain: [[0.2, 0.82, 0.8, 0.95], [0.2, 0.04, 0.8, 0.14]],
    shape: None,
    disc: false,
};

/// A PlayStation disc, printed side up: the picture is the disc, kept whole.
const PS1_DISC_PHOTO: CartPhoto = CartPhoto {
    index: "System/ps1-disc-labels.txt",
    aspect: (0.9, 1.1),
    label: [0.0, 0.0, 1.0, 1.0],
    art: [0.0, 0.0, 1.0, 1.0],
    side: [0.0, 0.0, 1.0, 1.0],
    plain: [[0.0, 0.0, 1.0, 1.0]; 2],
    shape: None,
    disc: true,
};

/// A Dreamcast disc: as a PlayStation's.
const DC_DISC_PHOTO: CartPhoto = CartPhoto { index: "System/dc-disc-labels.txt", ..PS1_DISC_PHOTO };

/// A PSP UMD, printed side up in its shell: the picture is the whole UMD, kept whole.
const PSP_UMD_PHOTO: CartPhoto = CartPhoto {
    index: "System/psp-umd-labels.txt",
    aspect: (0.95, 1.1),
    label: [0.0, 0.0, 1.0, 1.0],
    art: [0.0, 0.0, 1.0, 1.0],
    side: [0.0, 0.0, 1.0, 1.0],
    plain: [[0.0, 0.0, 1.0, 1.0]; 2],
    shape: None,
    disc: true,
};

/// The pictures a game's label is cut from, its own cart's first.
pub fn specs(cart: &Cart) -> &'static [&'static CartPhoto] {
    match cart.platform {
        Platform::Ps1 => &[&PS1_DISC_PHOTO],
        Platform::Dc => &[&DC_DISC_PHOTO],
        Platform::Psp => &[&PSP_UMD_PHOTO],
        _ => match slot_ui::home_mould_of(cart) {
            Some(HomeMould::Nes) => &[&NES_PHOTO, &FAMICOM_PHOTO],
            Some(HomeMould::Famicom | HomeMould::FamicomNamco | HomeMould::FamicomKonami) => {
                &[&FAMICOM_PHOTO, &NES_PHOTO]
            }
            Some(HomeMould::SnesUs) => &[&SNES_PHOTO, &SNES_PAL_PHOTO],
            Some(HomeMould::Snes) => &[&SNES_PAL_PHOTO, &SNES_PHOTO],
            Some(HomeMould::MegaDriveJp) => &[&MD_JP_PHOTO, &MD_PHOTO],
            Some(HomeMould::MegaDrive) => &[&MD_PHOTO, &MD_JP_PHOTO],
            Some(HomeMould::MasterSystem) => &[&SMS_PHOTO],
            Some(HomeMould::GameGear) => &[&GG_PHOTO],
            // A publisher's own cart (EA, Accolade, Codemasters, the My Card...) has its label
            // elsewhere: its title is printed instead.
            _ => &[],
        },
    }
}

// LaunchBox lists files in UUID order, including soundtracks and bonus discs.
// Keep verified numbers separate so regenerating the indexes preserves them.
static DISC_PRINTS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    include_str!("disc-prints.txt")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

/// Cart pictures by name, "Title (Region)".
#[derive(Default)]
pub struct PhotoIndex {
    names: Vec<String>,
    files: HashMap<String, Vec<String>>,
}

impl PhotoIndex {
    pub fn load(root: &Path, spec: &CartPhoto) -> PhotoIndex {
        PhotoIndex::parse(&std::fs::read_to_string(root.join(spec.index)).unwrap_or_default())
    }

    pub fn parse(text: &str) -> PhotoIndex {
        let mut index = PhotoIndex::default();
        for (name, file) in text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
        {
            if !index.files.contains_key(name) {
                index.names.push(name.to_string());
            }
            index
                .files
                .entry(name.to_string())
                .or_default()
                .push(file.to_string());
        }
        index
    }

    /// The pictures of the game `stem` names: the same title only, as the lists hold many
    /// hacks whose names begin with a real game's.
    pub fn files_for(&self, stem: &str) -> Option<(&str, &[String])> {
        let mut name = same_title_match(stem, &self.names)?;
        if stem.contains("(France)") && !name.contains("(France)") {
            let pal = stem.replace("(France)", "(Europe)");
            if let Some(europe) = same_title_match(&pal, &self.names) {
                if europe.contains("(Europe)") && self.has_prints(europe) {
                    name = europe;
                }
            }
        }
        let files = self.files.get(name)?.as_slice();
        if !self.has_prints(name) {
            return Some((name, files));
        }
        // A playlist has no number. Use the first game disc for it.
        let tag = stem
            .split('(')
            .filter_map(|part| part.split_once(')').map(|(tag, _)| tag))
            .find(|tag| tag.starts_with("Disc ") || *tag == "Shenmue Passport")
            .unwrap_or("Disc 1");
        let file = files
            .iter()
            .find(|f| DISC_PRINTS.get(f.as_str()) == Some(&tag))?;
        Some((name, std::slice::from_ref(file)))
    }

    fn has_prints(&self, name: &str) -> bool {
        self.files[name]
            .iter()
            .any(|f| DISC_PRINTS.contains_key(f.as_str()))
    }
}

/// A file name on the picture host, nothing that could leave its root.
fn photo_file_ok(file: &str) -> bool {
    file.len() <= 64
        && file.ends_with(".png")
        && !file.starts_with('.')
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub enum Cut {
    Saved(PathBuf),
    NoMatch,
    Lost(UpdateFail),
}

/// Finds the game in the spec's list, fetches its pictures and saves the first good cut.
pub fn fetch_label(
    root: &Path,
    cart: &Cart,
    spec: &CartPhoto,
    index: &PhotoIndex,
    replace: bool,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Cut {
    let label = match cut_label(root, cart, spec, index, fetch) {
        Ok(Some(label)) => label,
        Ok(None) => return Cut::NoMatch,
        Err(e) => return Cut::Lost(e),
    };
    match super::kept::write(root, cart, &label, replace) {
        Ok(_) => Cut::Saved(super::make::label_path(root, cart)),
        Err(_) => Cut::Lost(UpdateFail::Space),
    }
}

/// The first good cut of the game's pictures in the spec's list, as a PNG: none when the game
/// is not in it or no picture cuts cleanly.
pub fn cut_label(
    root: &Path,
    cart: &Cart,
    spec: &CartPhoto,
    index: &PhotoIndex,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    let Some((name, files)) = index.files_for(&cart.stem) else {
        return Ok(None);
    };
    for file in files.iter().filter(|f| photo_file_ok(f)).take(PHOTO_TRIES) {
        let png = match fetch(&format!("{PHOTOS}{file}")) {
            Ok(png) => png,
            Err(UpdateFail::Download) => continue,
            Err(e) => return Err(e),
        };
        let made = match spec.disc {
            true => disc_from_photo(&png, spec),
            false => label_from_photo(&png, spec),
        };
        if let Ok(label) = made {
            eprintln!("slot: art: {} <- {name} {file}", cart.stem);
            source::note(root, &label, Source::LaunchBox, source::region_named(name).as_deref());
            return Ok(Some(label));
        }
    }
    Ok(None)
}

/// A disc picture, cut to the disc: what is not see-through around it, which must be round
/// and large enough to print on a disc on the shelf.
pub fn disc_from_photo(png: &[u8], spec: &CartPhoto) -> Result<Vec<u8>, &'static str> {
    let (rgba, w, h) = decode_rgba(png).ok_or("not a readable PNG")?;
    let (x0, y0, x1, y1) = outline(&rgba, w, h).ok_or("an empty picture")?;
    let (dw, dh) = (x1 - x0, y1 - y0);
    let (lo, hi) = spec.aspect;
    if dw < 120 || !(lo..=hi).contains(&(dh as f32 / dw as f32)) {
        return Err("not a disc");
    }
    cut_out(
        &rgba,
        w,
        h,
        Frame {
            x: x0,
            y: y0,
            w: dw,
            h: dh,
        },
    )
}

/// The label on a picture of the standard cart; any other cart or a box is refused.
pub fn label_from_photo(png: &[u8], spec: &CartPhoto) -> Result<Vec<u8>, &'static str> {
    let (rgba, w, h) = decode_rgba(png).ok_or("not a readable PNG")?;
    let frame = label_frame(&rgba, w, h, spec)?;
    cut_out(&rgba, w, h, frame)
}

/// The bounds of what is not see-through: a cut-out picture is transparent around the cart.
fn outline(rgba: &[u8], w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if rgba[((y * w + x) * 4 + 3) as usize] > 128 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

fn label_frame(rgba: &[u8], w: u32, h: u32, spec: &CartPhoto) -> Result<Frame, &'static str> {
    let (x0, y0, x1, y1) = outline(rgba, w, h).ok_or("an empty picture")?;
    let (cw, ch) = ((x1 - x0) as f32, (y1 - y0) as f32);
    if cw < 120.0 || !(spec.aspect.0..=spec.aspect.1).contains(&(ch / cw)) {
        return Err("not the cart's shape");
    }
    let at = |fx: f32, fy: f32| {
        let x = (x0 + (cw * fx) as u32).min(x1 - 1);
        let y = (y0 + (ch * fy) as u32).min(y1 - 1);
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    let grid = |[fx0, fy0, fx1, fy1]: [f32; 4], n: usize| {
        (0..n * n).map(move |i| {
            (
                fx0 + (fx1 - fx0) * (i % n) as f32 / (n - 1) as f32,
                fy0 + (fy1 - fy0) * (i / n) as f32 / (n - 1) as f32,
            )
        })
    };
    // The plastic beside the label.
    let mut side: Vec<[u8; 4]> = grid(spec.side, 4).map(|(fx, fy)| at(fx, fy)).collect();
    side.sort_by_key(|p| p[0] as u32 + p[1] as u32 + p[2] as u32);
    let shell = side[side.len() / 2];
    let share = |region: [f32; 4]| {
        let same = grid(region, 12)
            .map(|(fx, fy)| at(fx, fy))
            .filter(|p| p[3] >= 128 && (0..3).all(|c| p[c].abs_diff(shell[c]) <= 40))
            .count();
        same as f32 / 144.0
    };
    if spec.plain.iter().any(|r| share(*r) < 0.7) {
        return Err("not the standard cart");
    }
    if share(spec.art) > 0.5 {
        return Err("no label on the cart");
    }
    // Rounded inward, so no sliver of plastic rides along the label's edge.
    let [fx0, fy0, fx1, fy1] = spec.label;
    let (lx, ly) = (x0 + (cw * fx0).ceil() as u32, y0 + (ch * fy0).ceil() as u32);
    let (lw, lh) = (x0 + (cw * fx1) as u32 - lx, y0 + (ch * fy1) as u32 - ly);
    let frame = Frame {
        x: lx,
        y: ly,
        w: lw,
        h: lh,
    };
    Ok(spec.shape.map_or(frame, |shape| trimmed(frame, shape)))
}

/// The middle of a frame at the given shape (width / height), trimming only the side too long
/// for it.
fn trimmed(f: Frame, shape: f32) -> Frame {
    if f.w as f32 > f.h as f32 * shape {
        let w = ((f.h as f32 * shape).round() as u32).clamp(1, f.w);
        Frame {
            x: f.x + (f.w - w) / 2,
            w,
            ..f
        }
    } else {
        let h = ((f.w as f32 / shape).round() as u32).clamp(1, f.h);
        Frame {
            y: f.y + (f.h - h) / 2,
            h,
            ..f
        }
    }
}

fn cut_out(rgba: &[u8], w: u32, h: u32, f: Frame) -> Result<Vec<u8>, &'static str> {
    if f.w == 0 || f.h == 0 || f.x + f.w > w || f.y + f.h > h {
        return Err("an empty picture");
    }
    let mut out = Vec::with_capacity((f.w * f.h * 4) as usize);
    for y in f.y..f.y + f.h {
        let from = ((y * w + f.x) * 4) as usize;
        out.extend_from_slice(&rgba[from..from + (f.w * 4) as usize]);
    }
    let (out, nw, nh) = shrink(out, f.w, f.h, LABEL_MAX);
    encode(&out, nw, nh)
}

fn encode(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut e = png::Encoder::new(&mut bytes, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .map_err(|_| "cannot encode the label")?;
    Ok(bytes)
}

/// Scaled down so the longer side is at most `max`, each pixel the average of those it covers.
fn shrink(rgba: Vec<u8>, w: u32, h: u32, max: u32) -> (Vec<u8>, u32, u32) {
    if w.max(h) <= max {
        return (rgba, w, h);
    }
    let scale = |v: u32| ((v as u64 * max as u64) / w.max(h) as u64).max(1) as u32;
    let (nw, nh) = (scale(w), scale(h));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        let (sy0, sy1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (sx0, sx1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0u64; 4];
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = ((sy * w + sx) * 4) as usize;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += rgba[i + c] as u64;
                    }
                }
            }
            let n = ((sy1 - sy0) * (sx1 - sx0)) as u64;
            out.extend(sum.map(|v| (v / n) as u8));
        }
    }
    (out, nw, nh)
}

fn decode_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    if !slot_ui::decodable(reader.info().width, reader.info().height) {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let n = (info.width as usize).checked_mul(info.height as usize)?;
    let src = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == n * 4).then_some((rgba, info.width, info.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
        encode(rgba, w, h).unwrap()
    }

    /// A US SNES cart drawn as the spec expects: grey plastic, a coloured label where its
    /// label sits, transparent around it.
    fn snes_cart() -> Vec<u8> {
        let (w, h) = (400u32, 260u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                let [lx0, ly0, lx1, ly1] = SNES_PHOTO.label;
                let p = match (lx0..lx1).contains(&fx) && (ly0..ly1).contains(&fy) {
                    true => [200, 40, 30, 255],
                    false => [150, 150, 155, 255],
                };
                rgba[((y * w + x) * 4) as usize..][..4].copy_from_slice(&p);
            }
        }
        png_of(&rgba, w, h)
    }

    #[test]
    fn the_label_is_cut_from_a_standard_cart() {
        let label = label_from_photo(&snes_cart(), &SNES_PHOTO).expect("no label cut");
        let (rgba, w, h) = decode_rgba(&label).unwrap();
        assert!(w > h, "a SNES label is wide: {w}x{h}");
        let red = rgba.chunks(4).filter(|p| p[0] > 180 && p[1] < 80).count();
        assert!(red * 10 > (w * h) as usize * 9, "the cut is not the label");
    }

    /// A cart photo `w` x `h` drawn as the spec expects: dark plastic, a coloured label.
    fn cart_photo(spec: &CartPhoto, w: u32, h: u32) -> Vec<u8> {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                let [lx0, ly0, lx1, ly1] = spec.label;
                let p = match (lx0..lx1).contains(&fx) && (ly0..ly1).contains(&fy) {
                    true => [200, 40, 30, 255],
                    false => [30, 30, 32, 255],
                };
                rgba[((y * w + x) * 4) as usize..][..4].copy_from_slice(&p);
            }
        }
        png_of(&rgba, w, h)
    }

    /// The shelf's Mega Drive mould for a game whose label is this cut.
    fn mould_of_cut(dir: &Path, stem: &str, label: &[u8]) -> Option<slot_ui::HomeMould> {
        let path = dir.join(format!("{stem}.png"));
        std::fs::write(&path, label).unwrap();
        slot_ui::home_mould_of(&Cart {
            platform: Platform::Md,
            stem: stem.into(),
            rom: format!("Games/{stem}.md").into(),
            label: Some(path),
            code: String::new(),
            shell: None,
            title: String::new(),
            tags: Vec::new(),
        })
    }

    #[test]
    fn a_mega_drive_cut_keeps_the_cart_of_the_photo_it_came_from() {
        let dir = tempfile::tempdir().unwrap();
        // LaunchBox's usual Japanese photo (outline 0.634) cut 596x423, 1.41: wider than any
        // Japanese scan, so the name chose the cart.
        let jp = label_from_photo(&cart_photo(&MD_JP_PHOTO, 940, 596), &MD_JP_PHOTO).unwrap();
        assert_eq!(
            mould_of_cut(dir.path(), "Sonic The Hedgehog (USA, Europe)", &jp),
            Some(slot_ui::HomeMould::MegaDriveJp)
        );
        // A western photo a little flatter than most (outline 0.61, as low as the spec takes)
        // cut at 1.33, a Japanese label's shape.
        let us = label_from_photo(&cart_photo(&MD_PHOTO, 1000, 610), &MD_PHOTO).unwrap();
        assert_eq!(
            mould_of_cut(dir.path(), "Sonic The Hedgehog (Japan)", &us),
            Some(slot_ui::HomeMould::MegaDrive)
        );
    }

    /// LaunchBox's Dreamcast discs: see-through around, a few of them in a palette.
    #[test]
    fn a_dreamcast_disc_in_a_palette_is_cut_whole() {
        let (side, r) = (800u32, 380.0f32);
        let shown = |x: u32, y: u32| (x as f32 - 400.0).hypot(y as f32 - 408.0) < r;
        let pixels: Vec<u8> = (0..side * side).map(|i| shown(i % side, i / side) as u8).collect();
        let mut png = Vec::new();
        let mut e = png::Encoder::new(&mut png, side, side);
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette(vec![0, 0, 0, 230, 120, 30]);
        e.set_trns(vec![0, 255]);
        e.write_header().unwrap().write_image_data(&pixels).unwrap();
        let (rgba, w, h) = decode_rgba(&disc_from_photo(&png, &DC_DISC_PHOTO).unwrap()).unwrap();
        assert!(w.abs_diff(h) <= 2 && w > 400, "{w}x{h}");
        assert_eq!(rgba[3], 0, "the corner is see-through");
        let middle = ((h / 2 * w + w / 2) * 4) as usize;
        assert_eq!(rgba[middle..middle + 4], [230, 120, 30, 255]);
    }

    #[test]
    fn a_photo_too_wide_is_not_decoded() {
        // 8200x8: few pixels, but wider than any picture is decoded.
        let wide = png_of(&[0u8; 8200 * 8 * 4], 8200, 8);
        assert!(decode_rgba(&wide).is_none());
    }

    #[test]
    fn a_box_is_not_taken_for_a_cart() {
        let (w, h) = (300u32, 400u32);
        let rgba = vec![90u8; (w * h * 4) as usize];
        assert!(label_from_photo(&png_of(&rgba, w, h), &SNES_PHOTO).is_err());
    }

    #[test]
    fn disc_prints_follow_the_disc_number_and_skip_bonus_audio() {
        let ps = PhotoIndex::parse(include_str!("../../../../card/System/ps1-disc-labels.txt"));
        let dc = PhotoIndex::parse(include_str!("../../../../card/System/dc-disc-labels.txt"));
        for (index, stem, prefix) in [
            (&ps, "Final Fantasy IX (France) (Disc 2)", "60c85e85"),
            (&ps, "Driver 2 - Back on the Streets (France) (Disc 2)", "r2_908c31"),
            (&dc, "Shenmue (Europe) (En,Fr,De,Es)", "a065a4a1"),
            (&dc, "Grandia II (Europe)", "ef27afdc"),
            (&dc, "Shenmue (Europe) (En,Fr,De,Es) (Shenmue Passport)", "acc9015d"),
        ] {
            let (_, files) = index.files_for(stem).unwrap();
            assert_eq!(files.len(), 1);
            assert!(files[0].starts_with(prefix), "{stem}: {files:?}");
        }
        assert!(ps.files_for("Metal Gear Solid (France) (Disc 2)").is_none());
    }

    #[test]
    fn a_game_is_found_by_its_own_title_only() {
        let index = PhotoIndex::parse(
            "# list\nSuper Metroid (USA)\ta.png\nSuper Metroid Redesign (USA)\tb.png\n",
        );
        assert_eq!(
            index.files_for("Super Metroid (Europe)").map(|(n, _)| n),
            Some("Super Metroid (USA)")
        );
        assert!(index.files_for("Super Mario World (USA)").is_none());
        assert!(photo_file_ok("r2_15bf93fc-54bc-4c8e.png"));
        assert!(!photo_file_ok("../etc/passwd.png"));
    }
}
