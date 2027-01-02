use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::{
    cart_face_with, cover, cover_lanczos, decode_png_bytes, label_art_from, DISC_H, DISC_W,
};

fn cart(platform: Platform, label: &Path) -> Cart {
    Cart {
        platform,
        stem: "Disc".into(),
        rom: label.with_extension("bin"),
        label: Some(label.to_path_buf()),
        title: "Disc".into(),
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

/// A horizontal ramp, `w`x`h`, opaque.
fn ramp(w: u32, h: u32) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let v = ((i % w) * 255 / (w - 1)) as u8;
            [v, v, v, 255]
        })
        .collect()
}

#[test]
fn a_plain_picture_stays_plain() {
    for px in [
        [0u8, 0, 0, 255],
        [255, 255, 255, 255],
        [37, 140, 201, 255],
        [90, 10, 200, 128],
    ] {
        let src: Vec<u8> = px.repeat(1024 * 1024);
        let out = cover_lanczos(&src, 1024, 1024, DISC_W, DISC_H).unwrap();
        assert!(out.chunks_exact(4).all(|p| p == px), "{px:?} changed");
    }
}

#[test]
fn the_output_has_the_asked_size() {
    for (sw, sh, w, h) in [
        (1024, 1024, 212, 212),
        (640, 480, 212, 212),
        (300, 900, 50, 70),
        (10, 10, 40, 30),
    ] {
        let src = vec![128u8; (sw * sh * 4) as usize];
        let out = cover_lanczos(&src, sw, sh, w, h).unwrap();
        assert_eq!(out.len(), (w * h * 4) as usize, "{sw}x{sh} -> {w}x{h}");
    }
    assert_eq!(cover_lanczos(&[], 0, 0, 212, 212), None);
}

#[test]
fn a_ramp_stays_monotonic() {
    let out = cover_lanczos(&ramp(1024, 1024), 1024, 1024, DISC_W, DISC_H).unwrap();
    for y in [0, DISC_H / 2, DISC_H - 1] {
        let row: Vec<u8> = (0..DISC_W)
            .map(|x| out[((y * DISC_W + x) * 4) as usize])
            .collect();
        assert!(row.windows(2).all(|p| p[0] <= p[1]), "row {y}: {row:?}");
        assert!(
            row[0] < 8 && row[DISC_W as usize - 1] > 247,
            "row {y} lost its ends"
        );
    }
}

#[test]
fn every_label_takes_lanczos_but_a_psp_title_screen() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("label.png");
    let src = ramp(320, 240);
    write_png(&path, &src, 320, 240);
    let (w, h) = (DISC_W, DISC_H);
    assert_eq!(
        label_art_from(&cart(Platform::Ps1, &path), &path, w, h),
        cover_lanczos(&src, 320, 240, w, h)
    );
    for platform in [Platform::Gba, Platform::Snes] {
        assert_eq!(
            label_art_from(&cart(platform, &path), &path, w, h),
            cover_lanczos(&src, 320, 240, w, h),
            "{platform:?}"
        );
        // A picture smaller than its label has nothing to shrink: filled as before.
        assert_eq!(
            label_art_from(&cart(platform, &path), &path, 400, 300),
            cover(&path, 400, 300),
            "{platform:?}"
        );
    }
    assert_eq!(
        label_art_from(&cart(Platform::Psp, &path), &path, w, h),
        cover(&path, w, h)
    );
    // The block average is untouched: a 2x2 block of 0, 0, 255, 255 still gives 128.
    let tiny = [[0u8, 0, 0, 255], [255, 255, 255, 255]].concat().repeat(2);
    let tiny_path = d.path().join("tiny.png");
    write_png(&tiny_path, &tiny, 2, 2);
    assert_eq!(cover(&tiny_path, 1, 1), Some(vec![128, 128, 128, 255]));
}

#[test]
fn an_opaque_edge_does_not_bleed_into_a_see_through_one() {
    // Left half opaque red, right half see-through white.
    let (sw, sh) = (640u32, 640u32);
    let src: Vec<u8> = (0..sw * sh)
        .flat_map(|i| {
            if i % sw < sw / 2 {
                [255, 0, 0, 255]
            } else {
                [255, 255, 255, 0]
            }
        })
        .collect();
    let out = cover_lanczos(&src, sw, sh, DISC_W, DISC_H).unwrap();
    for p in out.chunks_exact(4) {
        if p[3] > 0 {
            assert_eq!(
                &p[..3],
                &[255, 0, 0],
                "no dark or white fringe on red: {p:?}"
            );
        } else {
            assert!(
                p[..3].iter().any(|&c| c > 0),
                "a see-through pixel went black"
            );
        }
    }
    let y = DISC_H / 2;
    let px = |x: u32| &out[((y * DISC_W + x) * 4) as usize..][..4];
    assert_eq!(px(0), &[255, 0, 0, 255]);
    assert_eq!(
        px(DISC_W - 1),
        &[255, 255, 255, 0],
        "far from the edge, the see-through colour"
    );
}

#[test]
fn a_tiny_picture_is_blown_up() {
    let one = cover_lanczos(&[12, 34, 56, 255], 1, 1, DISC_W, DISC_H).unwrap();
    assert!(one.chunks_exact(4).all(|p| p == [12, 34, 56, 255]));

    // 10x10: left half black, right half white.
    let src: Vec<u8> = (0..100u32)
        .flat_map(|i| {
            if i % 10 < 5 {
                [0, 0, 0, 255]
            } else {
                [255, 255, 255, 255]
            }
        })
        .collect();
    let out = cover_lanczos(&src, 10, 10, DISC_W, DISC_H).unwrap();
    assert_eq!(out.len(), (DISC_W * DISC_H * 4) as usize);
    let y = DISC_H / 2;
    let v = |x: u32| out[((y * DISC_W + x) * 4) as usize];
    assert_eq!((v(0), v(DISC_W - 1)), (0, 255));
    assert!(
        v(DISC_W / 2 - 1) < 128 && v(DISC_W / 2) >= 128,
        "the step moved"
    );
    assert!(out
        .chunks_exact(4)
        .all(|p| p[3] == 255 && p[0] == p[1] && p[1] == p[2]));
}

#[test]
fn a_very_tall_strip_is_refused_or_drawn_right() {
    let tall = vec![200u8; 200_000 * 4];
    assert_eq!(cover_lanczos(&tall, 1, 200_000, DISC_W, DISC_H), None);
    assert_eq!(cover_lanczos(&tall, 200_000, 1, DISC_W, DISC_H), None);
    // At the largest side allowed, the strip is drawn right; a short buffer is refused.
    let strip = vec![200u8; 16_384 * 4];
    let out = cover_lanczos(&strip, 1, 16_384, DISC_W, DISC_H).unwrap();
    assert!(out.chunks_exact(4).all(|p| p == [200, 200, 200, 200]));
    assert_eq!(cover_lanczos(&strip[..8], 1, 16_384, DISC_W, DISC_H), None);
}

/// Writes the PS1 disc with its label shrunk both ways, side by side (block average, Lanczos3),
/// to `PS1_DISC_OUT`, for each PNG in `PS1_DISC_LABELS` (the first 3).
#[test]
#[ignore]
fn render_ps1_disc_box_vs_lanczos() {
    let labels = PathBuf::from(std::env::var("PS1_DISC_LABELS").expect("PS1_DISC_LABELS"));
    let out_dir = PathBuf::from(std::env::var("PS1_DISC_OUT").expect("PS1_DISC_OUT"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&labels)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    for (n, path) in files.iter().take(3).enumerate() {
        let c = cart(Platform::Ps1, path);
        let (src, sw, sh) = decode_png_bytes(&std::fs::read(path).unwrap()).unwrap();
        let faces = [
            cart_face_with(&c, cover(path, DISC_W, DISC_H)),
            cart_face_with(&c, cover_lanczos(&src, sw, sh, DISC_W, DISC_H)),
        ];
        // Each face drawn 2x (nearest), side by side, on grey.
        let (fw, fh) = (DISC_W * 2, DISC_H * 2);
        let (w, h) = (fw * 2 + 24, fh + 16);
        let mut img = [96u8, 96, 96, 255].repeat((w * h) as usize);
        for (k, face) in faces.iter().enumerate() {
            for y in 0..fh {
                for x in 0..fw {
                    let s = (((y / 2) * DISC_W + x / 2) * 4) as usize;
                    let a = face.rgba[s + 3] as u32;
                    let d = (((y + 8) * w + 8 + k as u32 * (fw + 8) + x) * 4) as usize;
                    for c in 0..3 {
                        img[d + c] =
                            ((face.rgba[s + c] as u32 * a + img[d + c] as u32 * (255 - a) + 127)
                                / 255) as u8;
                    }
                }
            }
        }
        write_png(
            &out_dir.join(format!("ps1-disc-{n}-box-vs-lanczos.png")),
            &img,
            w,
            h,
        );
        println!("{} -> ps1-disc-{n}-box-vs-lanczos.png", path.display());
    }
}
