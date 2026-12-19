//! Regenerate the reusable Floppy Tall assets from the UI's bitmap glyphs.

use std::error::Error;
use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::Path;

use serde_json::{json, Map, Value};
use slot_ui::lettering::{self, Face, Size};

const SIZE: Size = Size {
    face: Face::Tall,
    scale: 1,
};
// The accents on narrow letters such as Î can extend to the left of the pen.
const LEFT: i32 = -1;
const TOP: i32 = -4;
const BASELINE: i32 = 14;
const LINE_HEIGHT: i32 = 18;
const COLUMNS: u32 = 8;

fn assets() -> Result<[Vec<u8>; 3], Box<dyn Error>> {
    let chars = lettering::supported_chars(SIZE.face);
    let gap = lettering::gap_px(SIZE);
    let cell_w = chars
        .iter()
        .map(|&ch| lettering::pen_px(SIZE, &ch.to_string()))
        .max()
        .unwrap_or(0)
        + gap
        + LEFT.unsigned_abs();
    let w = COLUMNS * cell_w;
    let h = (chars.len() as u32).div_ceil(COLUMNS) * LINE_HEIGHT as u32;
    let mut rgba = vec![0; (w * h * 4) as usize];
    let mut metrics = Map::<String, Value>::new();
    let mut bdf = format!(
        "STARTFONT 2.1\nFONT -Floppy-Tall-Medium-R-Normal--10-100-75-75-P-80-ISO10646-1\n\
         SIZE 10 75 75\nFONTBOUNDINGBOX {cell_w} {LINE_HEIGHT} {LEFT} {}\n\
         STARTPROPERTIES 3\nFONT_ASCENT {BASELINE}\nFONT_DESCENT {}\nDEFAULT_CHAR 63\nENDPROPERTIES\n\
         CHARS {}\n",
        BASELINE - LINE_HEIGHT, LINE_HEIGHT - BASELINE, chars.len()
    );
    for (i, ch) in chars.into_iter().enumerate() {
        let px = lettering::glyph_pixels(SIZE.face, ch);
        let advance = lettering::pen_px(SIZE, &ch.to_string()) + gap;
        let left = px.iter().map(|&(x, _)| x).min().unwrap_or(0);
        let top = px.iter().map(|&(_, y)| y).min().unwrap_or(0);
        let right = px.iter().map(|&(x, _)| x + 1).max().unwrap_or(0);
        let bottom = px.iter().map(|&(_, y)| y + 1).max().unwrap_or(0);
        let gw = right - left;
        let gh = bottom - top;
        let x = (i as u32 % COLUMNS * cell_w) as i32 - LEFT;
        let y = (i as u32 / COLUMNS) as i32 * LINE_HEIGHT;
        assert!(
            left >= LEFT
                && right - LEFT <= cell_w as i32
                && top >= TOP
                && bottom <= TOP + LINE_HEIGHT,
            "{ch}: ({left}, {top}) to ({right}, {bottom})"
        );
        for &(gx, gy) in &px {
            let at = (((y + gy - TOP) as u32 * w + (x + gx) as u32) * 4) as usize;
            rgba[at..at + 4].fill(255);
        }
        metrics.insert(
            ch.to_string(),
            json!({
                "x": x + left, "y": y + top - TOP, "width": gw, "height": gh,
                "offsetX": left, "offsetY": top - TOP, "advance": advance
            }),
        );
        let code = u32::from(ch);
        let swidth = (advance * 72_000 + 375) / 750;
        let y_offset = if px.is_empty() {
            0
        } else {
            SIZE.cap_px() as i32 - bottom
        };
        writeln!(
            bdf,
            "STARTCHAR U+{code:04X}\nENCODING {code}\nSWIDTH {swidth} 0\nDWIDTH {advance} 0\n\
             BBX {gw} {gh} {left} {y_offset}\nBITMAP"
        )?;
        let bits = (gw as u32).div_ceil(8) * 8;
        for gy in top..bottom {
            let mut row = 0u32;
            for &(gx, _) in px.iter().filter(|&&(_, py)| py == gy) {
                row |= 1 << (bits - 1 - (gx - left) as u32);
            }
            writeln!(bdf, "{row:0width$X}", width = (bits / 4) as usize)?;
        }
        writeln!(bdf, "ENDCHAR")?;
    }
    writeln!(bdf, "ENDFONT")?;
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&rgba)?;
    }
    let mut json = serde_json::to_vec_pretty(&json!({
        "atlas": "floppy-tall.png", "atlasWidth": w, "atlasHeight": h,
        "capitalHeight": SIZE.cap_px(), "capitalTop": -TOP,
        "baseline": BASELINE, "lineHeight": LINE_HEIGHT, "glyphs": metrics
    }))?;
    json.push(b'\n');
    Ok([png, json, bdf.into_bytes()])
}

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/floppy-tall"
);
const NAMES: [&str; 3] = ["floppy-tall.png", "floppy-tall.json", "floppy-tall.bdf"];

fn main() -> Result<(), Box<dyn Error>> {
    let dir = Path::new(DIR);
    std::fs::create_dir_all(dir)?;
    let stage =
        |data: &[u8], mode: Option<&std::fs::Permissions>| -> io::Result<tempfile::NamedTempFile> {
            #[allow(unused_mut)]
            let mut options = tempfile::Builder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                options.permissions(std::fs::Permissions::from_mode(0o666));
            }
            let mut file = options.tempfile_in(dir)?;
            file.write_all(data)?;
            if let Some(mode) = mode {
                file.as_file().set_permissions(mode.clone())?;
            }
            file.as_file().sync_all()?;
            Ok(file)
        };
    let mut changes = Vec::new();
    for (name, data) in NAMES.into_iter().zip(assets()?) {
        let path = dir.join(name);
        let (previous, mode) = match std::fs::metadata(&path) {
            Ok(meta) => {
                let mode = meta.permissions();
                (
                    Some(stage(&std::fs::read(&path)?, Some(&mode))?),
                    Some(mode),
                )
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
            Err(e) => return Err(e.into()),
        };
        changes.push((path, stage(&data, mode.as_ref())?, previous));
    }
    let mut published: Vec<(std::path::PathBuf, Option<tempfile::NamedTempFile>)> = Vec::new();
    for (path, new, previous) in changes {
        if let Err(failure) = new.persist(&path) {
            let mut rollback_errors = Vec::new();
            for (dest, previous) in published.into_iter().rev() {
                if let Some(backup) = previous {
                    if let Err(mut e) = backup.persist(&dest) {
                        e.file.disable_cleanup(true);
                        rollback_errors.push(format!(
                            "{}: {} (previous copy: {})",
                            dest.display(),
                            e.error,
                            e.file.path().display()
                        ));
                    }
                } else if let Err(e) = std::fs::remove_file(&dest) {
                    if e.kind() != io::ErrorKind::NotFound {
                        rollback_errors.push(format!("{}: {e}", dest.display()));
                    }
                }
            }
            if !rollback_errors.is_empty() {
                return Err(io::Error::other(format!(
                    "Could not publish {}: {}\nRollback: {}",
                    path.display(),
                    failure.error,
                    rollback_errors.join("\n")
                ))
                .into());
            }
            return Err(failure.into());
        }
        published.push((path, previous));
    }
    Ok(())
}

#[test]
fn committed_assets_match_the_font() -> Result<(), Box<dyn Error>> {
    for (name, data) in NAMES.into_iter().zip(assets()?) {
        assert!(
            std::fs::read(Path::new(DIR).join(name))? == data,
            "{name} is stale; run cargo run -p slot-ui --example export_font"
        );
    }
    Ok(())
}
