//! A label picture bigger than its sticker is shrunk as close to an ideal reduction as the
//! PlayStation's disc is: fine lines keep their strength and their place.

use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::{cover, label_art_from, label_size};

fn cart(platform: Platform, label: &Path) -> Cart {
    Cart {
        platform,
        stem: "Game".into(),
        rom: label.with_extension("rom"),
        label: Some(label.to_path_buf()),
        title: "Game".into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

/// Every console whose label is a sticker on a cartridge.
fn cartridges() -> Vec<Platform> {
    Platform::ALL
        .into_iter()
        .filter(|p| !slot_ui::in_case(*p) && !slot_ui::disc_case(*p) && *p != Platform::Psp)
        .collect()
}

/// Waves 4 label pixels long, across and down: an ideal reduction keeps them as they are.
fn wave(x: f32, y: f32) -> f32 {
    let turn = std::f32::consts::TAU / 4.0;
    128.0 + 50.0 * (x * turn).sin() + 50.0 * (y * turn).sin()
}

#[test]
fn a_label_is_shrunk_close_to_an_ideal_reduction() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("label.png");
    let mut blurred = Vec::new();
    for platform in cartridges() {
        // The mould of some carts comes from the picture's own shape: settled before it is drawn.
        let c = cart(platform, &path);
        let _ = std::fs::remove_file(&path);
        slot_ui::forget_label_dims(&path);
        let (mut w, mut h) = label_size(&c);
        for _ in 0..3 {
            let (sw, sh) = (w * 13 / 5, h * 13 / 5);
            let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
            let (ox, oy) = ((sw as f32 - w as f32 / scale) / 2.0, (sh as f32 - h as f32 / scale) / 2.0);
            let src: Vec<u8> = (0..sw * sh)
                .flat_map(|i| {
                    let at = |n: u32, o: f32| (n as f32 + 0.5 - o) * scale;
                    let v = wave(at(i % sw, ox), at(i / sw, oy)).round() as u8;
                    [v, v, v, 255]
                })
                .collect();
            write_png(&path, &src, sw, sh);
            slot_ui::forget_label_dims(&path);
            let worn = label_size(&c);
            if worn == (w, h) {
                break;
            }
            (w, h) = worn;
        }
        assert_eq!(label_size(&c), (w, h), "{platform:?}: no settled mould");
        let out = label_art_from(&c, &path, w, h).unwrap();
        // Away from the edges, where the picture has no neighbour.
        let (mut sum, mut n) = (0.0, 0);
        for y in 4..h - 4 {
            for x in 4..w - 4 {
                let ideal = wave(x as f32 + 0.5, y as f32 + 0.5);
                sum += (f32::from(out[((y * w + x) * 4) as usize]) - ideal).abs();
                n += 1;
            }
        }
        let gap = sum / n as f32;
        println!("{platform:?} {w}x{h}: {gap:.2}");
        if gap > 2.0 {
            blurred.push(format!("{platform:?} {gap:.2}"));
        }
    }
    assert!(blurred.is_empty(), "far from an ideal reduction: {blurred:?}");
}

/// For each `LABEL_SHRINK_IN/<console>/*.png`, writes its label as the shelf draws it and as the
/// block average did, alone and on its cart, raw RGBA, to `LABEL_SHRINK_OUT`, with the time each took (read included in
/// neither).
#[test]
#[ignore]
fn dump_labels_before_and_after() {
    let from = PathBuf::from(std::env::var("LABEL_SHRINK_IN").expect("LABEL_SHRINK_IN"));
    let to = PathBuf::from(std::env::var("LABEL_SHRINK_OUT").expect("LABEL_SHRINK_OUT"));
    for platform in Platform::ALL {
        let name = platform.dir_name();
        let Ok(files) = std::fs::read_dir(from.join(name)) else { continue };
        for path in files.flatten().map(|e| e.path()) {
            let c = cart(platform, &path);
            let (w, h) = label_size(&c);
            let best = |f: &dyn Fn() -> Option<Vec<u8>>| {
                let mut least = f64::MAX;
                let mut out = None;
                for _ in 0..3 {
                    let t = std::time::Instant::now();
                    out = f();
                    least = least.min(t.elapsed().as_secs_f64() * 1e3);
                }
                (out.unwrap(), least)
            };
            let (src, sw, sh) = slot_ui::decode_png(&path).unwrap();
            let (read, read_ms) = best(&|| Some(slot_ui::decode_png(&path)?.0));
            drop(read);
            let (before, before_ms) = best(&|| cover(&path, w, h));
            let (after, after_ms) = best(&|| label_art_from(&c, &path, w, h));
            let (lanczos, lanczos_ms) = best(&|| slot_ui::cover_lanczos(&src, sw, sh, w, h));
            let stem = path.file_stem().unwrap().to_string_lossy();
            for (kind, art) in [("before", &before), ("after", &after)] {
                let face = slot_ui::cart_face_with(&c, Some(art.clone()));
                let to = to.join(format!("{name}~{stem}~{}x{}~face-{kind}.rgba", face.w, face.h));
                std::fs::write(to, face.rgba).unwrap();
            }
            for (kind, art) in [("before", before), ("after", after), ("lanczos", lanczos)] {
                std::fs::write(to.join(format!("{name}~{stem}~{w}x{h}~{kind}.rgba")), art).unwrap();
            }
            println!("TIME,{name},{stem},{sw}x{sh},{w}x{h},{read_ms:.2},{before_ms:.2},{after_ms:.2},{lanczos_ms:.2}");
        }
    }
}
