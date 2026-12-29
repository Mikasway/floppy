//! Writes what PPSSPP needs to look like Floppy, from Floppy's own letters and pictures:
//! `FloppyFont.inc` (the three bitmap faces and their shades, for C++) and `floppy-menu.png` (the
//! bar and its slot, dark then light, and the buttons). Both are committed. The other folders here hold PPSSPP files too, laid out as in its tree.
//!
//!   cargo run -p slot-ui --example export_ppsspp

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;

use slot_ui::lettering::{self, Face, Size};
use slot_ui::{StudioGlyph, UndoFace, CHECK_INK};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/ppsspp/floppy");
const FACES: [(&str, Face); 3] =
    [("Small", Face::Small), ("Title", Face::Title), ("Tall", Face::Tall)];
/// An unchosen row's grey, `DIM_INK` in quick_menu.rs.
const DIM: [u8; 3] = [0x9a, 0x9a, 0xa4];
/// The bar is as wide as the widest screen, and this tall.
const BAR: (u32, u32) = (720, 52);
/// A round button's width at the left of its legend, and the bolt's square.
const BUTTON_W: u32 = 30;
const BOLT: u32 = 14;

/// Every character a face draws, the small letters on their capitals, and the wide spaces.
fn chars(face: Face) -> BTreeMap<char, char> {
    let mut map: BTreeMap<char, char> =
        lettering::supported_chars(face).into_iter().map(|c| (c, c)).collect();
    for small in ('a'..='\u{17f}').filter(|c| c.is_lowercase()) {
        let mut up = small.to_uppercase();
        if let (Some(cap), None) = (up.next(), up.next()) {
            if lettering::has_glyph(face, cap) {
                map.insert(small, cap);
            }
        }
    }
    map.extend(['\u{a0}', '\u{202f}'].map(|c| (c, ' ')));
    map
}

/// The eight shades, top to bottom, that `ink` takes in the shaded faces.
fn shades(ink: [u8; 3]) -> Vec<[u8; 3]> {
    let size = Size { face: Face::Title, scale: 1 };
    let layout = lettering::fit_verbatim_at("H", f32::INFINITY, size);
    let (w, h) = (16, 16);
    let mut rgba = vec![0; (w * h * 4) as usize];
    lettering::draw(&mut rgba, w, h, &layout, size, ink, Some(0.0));
    let top = lettering::cap_top(size, h, 1) as u32;
    (top..top + 8)
        .map(|y| {
            let at = (y * w * 4) as usize;
            assert_eq!(rgba[at + 3], 255, "H stands on its first column");
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        })
        .collect()
}

fn font() -> Result<String, Box<dyn Error>> {
    let mut out = String::from(
        "// Generated from Floppy's letters by export.rs: do not edit.\n// Runs: x, y, width. Glyphs: character, advance, first run, runs.\n",
    );
    for (name, face) in FACES {
        let one = Size { face, scale: 1 };
        let mut runs = Vec::new();
        let mut placed = BTreeMap::new();
        let mut glyphs = String::new();
        for (ch, drawn) in chars(face) {
            let (first, count) = *placed.entry(drawn).or_insert_with(|| {
                let mut px = lettering::glyph_pixels(face, drawn);
                px.sort_by_key(|&(x, y)| (y, x));
                px.dedup();
                let first = runs.len();
                for (x, y) in px {
                    match runs[first..].last_mut() {
                        Some((rx, ry, w)) if *ry == y && *rx + *w == x => *w += 1,
                        _ => runs.push((x, y, 1)),
                    }
                }
                (first, runs.len() - first)
            });
            let advance = lettering::pen_px(one, &drawn.to_string());
            write!(glyphs, "{{0x{:X},{advance},{first},{count}}},", ch as u32)?;
        }
        write!(out, "static const FloppyRun k{name}Runs[] = {{")?;
        for (x, y, w) in &runs {
            write!(out, "{{{x},{y},{w}}},")?;
        }
        writeln!(out, "}};\nstatic const FloppyGlyph k{name}Glyphs[] = {{{glyphs}}};")?;
        writeln!(
            out,
            "static const FloppyFace k{name} = {{{}, {}, k{name}Runs, k{name}Glyphs, ARRAY_SIZE(k{name}Glyphs)}};",
            one.cap_px(),
            lettering::gap_px(one),
        )?;
    }
    for (name, ink) in [("White", [0xff; 3]), ("Dim", DIM), ("Gold", CHECK_INK)] {
        write!(out, "static const uint32_t k{name}[8] = {{")?;
        for [r, g, b] in shades(ink) {
            write!(out, "0xFF{b:02X}{g:02X}{r:02X},")?;
        }
        writeln!(out, "}};")?;
    }
    Ok(out)
}

/// The bar's back and front, dark then light, one under the other; under them A, B, the bolt.
fn sheet() -> Result<Vec<u8>, Box<dyn Error>> {
    let (w, bar_h) = BAR;
    let mut rgba: Vec<u8> = [
        slot_ui::slot_back_pixel(),
        slot_ui::slot_front_pixel(),
        slot_ui::slot_back_light_pixel(),
        slot_ui::slot_front_light_pixel(),
    ]
    .concat();
    let h = 5 * bar_h;
    assert_eq!(rgba.len(), (w * 4 * bar_h * 4) as usize);
    rgba.resize((w * h * 4) as usize, 0);
    let mut put = |face: &UndoFace, fw: u32, x: u32| {
        for y in 0..face.h.min(bar_h) {
            let from = (y * face.w * 4) as usize;
            let to = (((4 * bar_h + y) * w + x) * 4) as usize;
            let n = (fw * 4) as usize;
            rgba[to..to + n].copy_from_slice(&face.rgba[from..from + n]);
        }
    };
    for (i, glyph) in [StudioGlyph::A, StudioGlyph::B].into_iter().enumerate() {
        put(&slot_ui::studio_legend(glyph, "I", [0xff; 3], true), BUTTON_W, i as u32 * BUTTON_W);
    }
    let bolt = slot_ui::bolt_face(slot_ui::HUD_INK);
    assert_eq!((bolt.w, bolt.h), (BOLT, BOLT));
    put(&UndoFace { rgba: bolt.rgba, w: bolt.w, h: bolt.h }, BOLT, 2 * BUTTON_W);
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rgba)?;
    Ok(png)
}

type Output = (&'static str, Vec<u8>);

fn files() -> Result<[Output; 2], Box<dyn Error>> {
    slot_ui::text::set_pixel(true);
    Ok([("Common/Render/Text/FloppyFont.inc", font()?.into_bytes()), ("assets/floppy-menu.png", sheet()?)])
}

fn main() -> Result<(), Box<dyn Error>> {
    for (name, data) in files()? {
        std::fs::write(Path::new(DIR).join(name), data)?;
    }
    Ok(())
}

#[test]
fn committed_files_match_floppy() -> Result<(), Box<dyn Error>> {
    for (name, data) in files()? {
        assert!(
            std::fs::read(Path::new(DIR).join(name))? == data,
            "{name} is stale; run cargo run -p slot-ui --example export_ppsspp"
        );
    }
    Ok(())
}
