//! A Super Nintendo label is shown whole: a scan taller than its mould's well grows down over
//! the shell instead of losing its top and foot; one within 3% of the well's shape fills it as
//! before; a picture too tall for the shell (a box cover) is shrunk whole, centred, the shell
//! showing either side; a flatter one sits whole at the well's top, the recess showing below.

use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::{cart_face, home_mould_of, CartFace, HomeMould};

const TOP: [u8; 3] = [0, 200, 0];
const MID: [u8; 3] = [0, 0, 220];
const FOOT: [u8; 3] = [230, 0, 0];

fn cart(stem: &str, label: &Path) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: stem.into(),
        rom: format!("Games/{stem}.sfc").into(),
        label: Some(label.to_path_buf()),
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

/// A scan whose first and last `band` rows are green and red, blue between.
fn scan(dir: &Path, name: &str, w: u32, h: u32, band: u32) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let c = match y {
            y if y < band => TOP,
            y if y >= h - band => FOOT,
            _ => MID,
        };
        for _ in 0..w {
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    path
}

fn px(face: &CartFace, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * face.w + x) * 4) as usize;
    [face.rgba[i], face.rgba[i + 1], face.rgba[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 40)
}

/// The rows of column `x` that show colour `c`.
fn rows_of(face: &CartFace, x: u32, c: [u8; 3]) -> Vec<u32> {
    (0..face.h).filter(|&y| near(px(face, x, y), c)).collect()
}

#[test]
fn a_taller_scan_keeps_its_last_row() {
    let dir = tempfile::tempdir().unwrap();
    // The hand-cut Super Mario World scan's shape: 600x230, 2.61, in the 269x92 well (2.92).
    let c = cart("Super Mario World (Europe)", &scan(dir.path(), "smw.png", 600, 230, 6));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
    let face = cart_face(&c);
    let (x, y, w, h) = HomeMould::Snes.label();
    let mid = x + w / 2;
    let top = rows_of(&face, mid, TOP);
    let foot = rows_of(&face, mid, FOOT);
    assert!(!top.is_empty(), "the scan's first rows are drawn");
    assert!(!foot.is_empty(), "the scan's last rows are drawn");
    assert_eq!(top[0], y, "the label starts at the well's top");
    // 269 * 230 / 600 = 103 rows, 11 past the well.
    assert_eq!(*foot.last().unwrap(), y + 103 - 1, "the label ends 103 rows down");
    assert!(*foot.last().unwrap() >= y + h, "the label runs past the well onto the shell");
}

#[test]
fn a_scan_within_three_percent_fills_the_well() {
    let dir = tempfile::tempdir().unwrap();
    // A PAL scan, 600x209: 269 * 209 / 600 = 94 rows, 2% off the well's 92.
    let c = cart("Super Mario World (Europe)", &scan(dir.path(), "pal.png", 600, 209, 0));
    let face = cart_face(&c);
    let (x, y, w, h) = HomeMould::Snes.label();
    for (cx, cy) in [(x, y), (x + w - 1, y), (x, y + h - 1), (x + w - 1, y + h - 1)] {
        assert!(near(px(&face, cx, cy), MID), "the well's corner ({cx}, {cy}) is the scan");
    }
    assert!(!near(px(&face, x + w / 2, y + h), MID), "nothing of it lies on the shell");
}

#[test]
fn a_box_cover_is_shrunk_whole_and_centred() {
    let dir = tempfile::tempdir().unwrap();
    let c = cart("Super Mario World (Europe)", &scan(dir.path(), "box.png", 600, 840, 20));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
    let face = cart_face(&c);
    let (x, y, w, _) = HomeMould::Snes.label();
    let mid = x + w / 2;
    let top = rows_of(&face, mid, TOP);
    let foot = rows_of(&face, mid, FOOT);
    assert!(!top.is_empty() && !foot.is_empty(), "the cover's top and foot are drawn");
    assert_eq!(top[0], y, "the cover hangs from the well's top");
    let row = y + 40;
    let cover: Vec<u32> = (0..face.w).filter(|&cx| near(px(&face, cx, row), MID)).collect();
    let (left, right) = (cover[0], *cover.last().unwrap());
    assert!(left > x + 10 && right + 10 < x + w, "the shell shows either side: {left}..={right}");
    let (l, r) = (left - x, x + w - 1 - right);
    assert!(l.abs_diff(r) <= 1, "centred: {l} px left, {r} px right");
}

#[test]
fn a_flatter_scan_sits_whole_at_the_well_top() {
    let dir = tempfile::tempdir().unwrap();
    let c = cart("Super Mario World (Europe)", &scan(dir.path(), "flat.png", 600, 60, 4));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
    let face = cart_face(&c);
    let (x, y, w, h) = HomeMould::Snes.label();
    let mid = x + w / 2;
    let top = rows_of(&face, mid, TOP);
    let foot = rows_of(&face, mid, FOOT);
    assert!(!top.is_empty() && !foot.is_empty(), "the scan's first and last rows are drawn");
    assert_eq!(top[0], y, "the label sits at the well's top");
    // 269 * 60 / 600 = 27 rows; the recess shows below.
    assert_eq!(*foot.last().unwrap(), y + 27 - 1);
    let below = px(&face, mid, y + h - 5);
    assert!(![TOP, MID, FOOT].iter().any(|&c| near(below, c)), "the recess shows below");
}

/// A label Floppy made, `w`x`h`, carrying its `slot-label` mark.
fn house(dir: &Path, name: &str, w: u32, h: u32, tag: &str) -> PathBuf {
    let path = dir.join(name);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let c = if y < h / 2 { TOP } else { FOOT };
        for _ in 0..w {
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let png = match tag {
        "text" => slot_ui::house_label::text_png(&rgba, w, h, [1, 2, 3]),
        _ => {
            let mut out = Vec::new();
            {
                let mut enc = png::Encoder::new(&mut out, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.add_text_chunk("slot-label".into(), "logo 112233".into()).unwrap();
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
            }
            out
        }
    };
    std::fs::write(&path, png).unwrap();
    path
}

#[test]
fn a_label_floppy_made_fills_the_well_as_before() {
    let dir = tempfile::tempdir().unwrap();
    // A logo label is made 1280x661 for any Super Nintendo cart, a printed one at its well's size.
    for (stem, tag) in [
        ("Super Mario World (Europe)", "logo"),
        ("Super Mario World (USA)", "logo"),
        ("Super Mario World (Europe)", "text"),
        ("Super Mario World (USA)", "text"),
    ] {
        let name = format!("{stem} {tag}.png");
        let path = house(dir.path(), &name, 1280, 661, tag);
        let c = cart(stem, &path);
        let mould = home_mould_of(&c).unwrap();
        let (_, _, w, h) = mould.label();
        assert_eq!(slot_ui::label_size(&c), (w, h), "{name}: cut to the well");
        // As before: the picture cut centred to the well, pasted on it.
        let before = slot_ui::cart_face_for(&c, slot_ui::cover(&path, w, h), None);
        assert!(cart_face(&c).rgba == before.rgba, "{name}: drawn as before");
    }
}

#[test]
fn art_cut_for_another_rectangle_is_not_pasted() {
    let dir = tempfile::tempdir().unwrap();
    // A box cover cut 81x113, then the file replaced by a label Floppy made: its rectangle is now
    // the 269x92 well, which the 81x113 cut cannot fill.
    let path = house(dir.path(), "Super Mario World (Europe).png", 1280, 661, "logo");
    let c = cart("Super Mario World (Europe)", &path);
    let (x, y, w, h) = HomeMould::Snes.label();
    assert_eq!(slot_ui::label_rect_for(&c, Some(&path)), (x, y, w, h));
    let stale: Vec<u8> = (0..81 * 113).flat_map(|_| [0, 255, 0, 255]).collect();
    let face = slot_ui::cart_face_for(&c, Some(stale), Some(&path));
    assert!(!near(px(&face, x + w / 2, y + h / 2), [0, 255, 0]), "the printed label stands in");
}

#[test]
fn the_us_cart_shows_a_box_cover_shrunk_to_its_floor() {
    let dir = tempfile::tempdir().unwrap();
    let c = cart("Super Mario World (USA)", &scan(dir.path(), "box.png", 600, 840, 20));
    assert_eq!(home_mould_of(&c), Some(HomeMould::SnesUs));
    let (x, y, w, h) = HomeMould::SnesUs.label();
    // 112 rows to the US floor; 112 * 600 / 840 = 80 wide, centred in the 193 px well.
    let rect = (x + (w - 80) / 2, y, 80, 112);
    assert_eq!(HomeMould::SnesUs.label_for(c.label.as_deref()), rect);
    assert_eq!(slot_ui::label_rect_for(&c, c.label.as_deref()), rect);
    assert_eq!(HomeMould::SnesUs.floor(), Some(y + 112));
    let face = cart_face(&c);
    let foot = rows_of(&face, x + w / 2, FOOT);
    assert_eq!(*foot.last().unwrap(), y + 112 - 1, "the cover reaches the floor");
    assert!(y + 112 > y + h, "past the well");
    assert!(!near(px(&face, x + 5, y + 40), MID), "the recess shows beside it");
}

#[test]
fn a_label_past_the_well_casts_a_one_pixel_shadow() {
    let dir = tempfile::tempdir().unwrap();
    let c = cart("Super Mario World (Europe)", &scan(dir.path(), "smw.png", 600, 230, 6));
    let face = cart_face(&c);
    let (x, y, w, _) = HomeMould::Snes.label();
    let luma = |cx: u32, cy: u32| px(&face, cx, cy).iter().map(|&v| v as u32).sum::<u32>();
    let mid = x + w / 2;
    // The label ends on row y + 102; its shadow is the next row, the shell plain below.
    let (shade, shell) = (luma(mid, y + 103), luma(mid, y + 105));
    assert!(shade * 10 < shell * 6, "the row under the label is shaded: {shade} vs {shell}");
    assert!(luma(x - 3, y + 103) * 10 > shell * 9, "only under the label");
    // A label inside its well casts none.
    let pal = cart("Super Mario World (Europe)", &scan(dir.path(), "pal.png", 600, 209, 0));
    let (face, (_, _, _, h)) = (cart_face(&pal), HomeMould::Snes.label());
    let l = |cy: u32| px(&face, mid, cy).iter().map(|&v| v as u32).sum::<u32>();
    assert!(l(y + h + 1) * 10 > l(y + h + 3) * 9, "no shadow under a well-sized label");
}
