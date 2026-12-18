//! A UMD photo (`Labels/PSP/<stem>.card.png`), as the UMD's face, is cut by the UMD's own
//! silhouette and is not mirrored; without one, the UMD is drawn as before.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{cart_box, cart_face, umd_face};

fn umd(root: &Path) -> Cart {
    let games = root.join("Games/PSP");
    std::fs::create_dir_all(&games).unwrap();
    let rom = games.join("Loco.iso");
    std::fs::write(&rom, vec![0u8; 0x200]).unwrap();
    Cart {
        platform: Platform::Psp,
        stem: "Loco".into(),
        rom,
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A fully opaque 40x40 photo: left half red, right half blue.
fn write_photo(root: &Path) {
    let labels = root.join("Labels/PSP");
    std::fs::create_dir_all(&labels).unwrap();
    let mut rgba = vec![0u8; 40 * 40 * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let red = i % 40 < 20;
        px.copy_from_slice(if red {
            &[255, 0, 0, 255]
        } else {
            &[0, 0, 255, 255]
        });
    }
    let file = std::fs::File::create(labels.join("Loco.card.png")).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 40, 40);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

#[test]
fn a_umd_photo_is_cut_by_the_umd_silhouette_and_not_mirrored() {
    let d = tempfile::tempdir().unwrap();
    let cart = umd(d.path());
    write_photo(d.path());
    let face = cart_face(&cart);
    let (w, h) = cart_box(Platform::Psp);
    assert_eq!((face.w, face.h), (w, h));
    let px = |x: u32, y: u32| [0, 1, 2, 3].map(|c| face.rgba[((y * w + x) * 4 + c) as usize]);

    // The UMD's top is a half circle: its top corners are cut away.
    assert_eq!(px(1, 1)[3], 0, "the top-left corner is not cut");
    assert_eq!(px(w - 2, 1)[3], 0, "the top-right corner is not cut");
    assert_eq!(px(w / 2, h / 2)[3], 255, "the middle is not opaque");
    // Not mirrored: red on the left, blue on the right.
    let (l, r) = (px(w / 4, h / 2), px(3 * w / 4, h / 2));
    assert_eq!(l, [255, 0, 0, 255], "the photo's left half is not red");
    assert_eq!(r, [0, 0, 255, 255], "the photo's right half is not blue");
}

#[test]
fn without_a_photo_the_umd_is_drawn_as_before() {
    // Another game's photo beside it is not this game's.
    let d = tempfile::tempdir().unwrap();
    write_photo(d.path());
    std::fs::rename(
        d.path().join("Labels/PSP/Loco.card.png"),
        d.path().join("Labels/PSP/Other.card.png"),
    )
    .unwrap();
    let cart = umd(d.path());
    let face = cart_face(&cart);
    // The generic UMD, drawn straight by the UMD's own face, never through the photo's path.
    let before = umd_face(&cart, None);
    assert_eq!((face.w, face.h), cart_box(Platform::Psp));
    assert!(face.rgba == before.rgba, "the UMD without a photo changed");
    let px = |x: u32, y: u32| [0, 1, 2].map(|c| face.rgba[((y * face.w + x) * 4 + c) as usize]);
    assert_ne!(
        px(face.w / 4, face.h / 2),
        [255, 0, 0],
        "a photo was used without one"
    );
}

/// The disc drawn in `assets/umd.png`, filling the shell but for a thin rim (kept apart from
/// the crate's constants so a wrong constant fails here).
const WINDOW: (f32, f32, f32) = (112.0, 112.0, 104.0);

/// A 200x120 picture, see-through but for a green disc of radius 50 at (100, 60): a disc cut
/// out the way ScreenScraper's PSP disc pictures are.
fn write_disc(root: &Path) -> std::path::PathBuf {
    let labels = root.join("Labels/PSP");
    std::fs::create_dir_all(&labels).unwrap();
    let (w, h) = (200u32, 120u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5);
        if (x - 100.0).hypot(y - 60.0) <= 50.0 {
            px.copy_from_slice(&[0, 200, 0, 255]);
        }
    }
    let path = labels.join("Loco.png");
    let file = std::fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    path
}

#[test]
fn a_cut_out_disc_fills_the_umd_window_and_keeps_the_shell_around_it() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = umd(d.path());
    cart.label = Some(write_disc(d.path()));
    let face = cart_face(&cart);
    let bare = umd_face(&cart, None);
    assert_eq!((face.w, face.h), (bare.w, bare.h));
    let w = face.w;
    let px = |f: &slot_ui::CartFace, x: f32, y: f32| {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
    };
    let (cx, cy, r) = WINDOW;
    for step in 0..16 {
        let a = step as f32 * std::f32::consts::TAU / 16.0;
        let at = |d: f32| (cx + d * a.cos(), cy + d * a.sin());
        // The disc reaches the window's edge, all round.
        let (x, y) = at(r - 1.5);
        let p = px(&face, x, y);
        assert!(
            p[1] > 150 && p[0] < 60 && p[2] < 60 && p[3] == 255,
            "the disc stops short of the window at ({x}, {y}): {p:?}"
        );
        // The shell just past the window is the shell's own.
        let (x, y) = at(r + 2.0);
        assert_eq!(
            px(&face, x, y),
            px(&bare, x, y),
            "the disc spills over the shell at ({x}, {y})"
        );
    }
    assert_eq!(
        px(&face, cx, cy)[..3],
        [0, 200, 0],
        "the window's middle is not the disc's"
    );
    // The shell's rim, sides and foot are kept.
    for (x, y) in [(4.0, 112.0), (219.0, 112.0), (112.0, 221.0), (14.0, 200.0)] {
        assert_eq!(
            px(&face, x, y),
            px(&bare, x, y),
            "the shell at ({x}, {y}) is gone"
        );
    }
}

#[test]
fn the_bare_umd_carries_no_playstation_logo_under_its_disc() {
    let d = tempfile::tempdir().unwrap();
    let bare = umd_face(&umd(d.path()), None);
    // Where the shell's PlayStation logo was, below the disc's mark: the disc's plain white.
    for y in 164..197u32 {
        for x in 97..128u32 {
            let i = ((y * bare.w + x) * 4) as usize;
            let sum: u32 = bare.rgba[i..i + 3].iter().map(|&v| v as u32).sum();
            assert!(sum >= 750, "a mark at ({x}, {y}): {:?}", &bare.rgba[i..i + 4]);
        }
    }
}

#[test]
fn the_bare_umd_carries_no_psp_mark_or_pad_pictogram_on_its_shell() {
    let d = tempfile::tempdir().unwrap();
    let bare = umd_face(&umd(d.path()), None);
    // Where the shell's "PSP" (bottom left) and pad pictogram (bottom right) were. The disc's
    // grey edge line (RGB sum 648 at the lowest) may cross them; a dark mark would go lower.
    for (xs, ys) in [(5..40u32, 180..195u32), (185..210, 180..200)] {
        for y in ys {
            for x in xs.clone() {
                let i = ((y * bare.w + x) * 4) as usize;
                if bare.rgba[i + 3] == 0 {
                    continue;
                }
                let sum: u32 = bare.rgba[i..i + 3].iter().map(|&v| v as u32).sum();
                assert!(sum >= 500, "a mark at ({x}, {y}): {:?}", &bare.rgba[i..i + 4]);
            }
        }
    }
}

#[test]
fn a_long_title_without_a_scan_stays_inside_the_disc() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = umd(d.path());
    cart.stem = "A Very Long Portable Adventure Title Of Many Words Indeed".into();
    let face = umd_face(&cart, None);
    // A game with no name prints nothing: that face is the bare shell.
    let mut nameless = umd(d.path());
    nameless.stem = String::new();
    let bare = umd_face(&nameless, None).rgba;
    let mut inked = 0;
    for y in 0..face.h {
        for x in 0..face.w {
            let i = ((y * face.w + x) * 4) as usize;
            if face.rgba[i..i + 4] == bare[i..i + 4] {
                continue;
            }
            inked += 1;
            let (dx, dy) = (x as f32 + 0.5 - WINDOW.0, y as f32 + 0.5 - WINDOW.1);
            assert!(dx.hypot(dy) <= WINDOW.2, "title ink outside the disc at ({x}, {y})");
        }
    }
    assert!(inked > 0, "the title was not drawn");
}
