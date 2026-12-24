use slot_store::{Cart, Platform};
use slot_ui::{cart_face, label_geometry};

fn cart(label: Option<std::path::PathBuf>) -> Cart {
    Cart {
        platform: Platform::Port,
        stem: "Blobby Volley 2".into(),
        rom: "Games/PORTS/Blobby Volley 2.port".into(),
        label,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A picture made at the label's own size is on the CD case whole, to its four corners.
#[test]
fn a_ports_label_shows_whole_on_its_cd_case() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("label.png");
    let ((w, _), (x, y, lw, lh)) = label_geometry(&cart(None));
    // Four quarters of four colours: cropped or moved, a corner changes.
    let colour = |px: u32, py: u32| [40 + 180 * u8::from(px < lw / 2), 40 + 180 * u8::from(py < lh / 2), 90];
    let rgb: Vec<u8> = (0..lh).flat_map(|py| (0..lw).flat_map(move |px| colour(px, py))).collect();
    let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), lw, lh);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();

    let face = cart_face(&cart(Some(path)));
    let at = |px: u32, py: u32| {
        let i = ((py * w + px) * 4) as usize;
        [face.rgba[i], face.rgba[i + 1], face.rgba[i + 2]]
    };
    for (px, py) in [(8, 8), (lw - 9, 8), (8, lh - 9), (lw - 9, lh - 9)] {
        let (got, want) = (at(x + px, y + py), colour(px, py));
        let near = got.iter().zip(want).all(|(g, w)| g.abs_diff(w) < 40);
        assert!(near, "at {px},{py}: {got:?} for {want:?}");
    }
    let spine = at(3, 6);
    assert!(spine.iter().all(|c| *c < 70), "no black spine: {spine:?}");
}

fn png_of(path: &std::path::Path, w: u32, h: u32, colour: impl Fn(u32, u32) -> [u8; 3]) {
    let rgb: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| colour(x, y)).collect();
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// PortMaster's pictures are 640x480, others are not: none loses an edge.
#[test]
fn a_picture_of_any_shape_is_never_cropped() {
    let dir = tempfile::tempdir().unwrap();
    let ((fw, _), (x, y, lw, lh)) = label_geometry(&cart(None));
    for (w, h) in [(640, 480), (400, 600), (900, 300)] {
        let path = dir.path().join(format!("{w}.png"));
        // A red border round the picture, a fortieth of it thick.
        png_of(&path, w, h, |px, py| {
            let near = px.min(w - 1 - px) < w / 20 || py.min(h - 1 - py) < h / 20;
            if near { [220, 0, 0] } else { [0, 160, 0] }
        });
        let face = cart_face(&cart(Some(path)));
        let red = |px: u32, py: u32| {
            let i = (((y + py) * fw + x + px) * 4) as usize;
            face.rgba[i] > 150 && face.rgba[i + 1] < 90
        };
        let k = (lw as f32 / w as f32).min(lh as f32 / h as f32);
        let (aw, ah) = ((w as f32 * k).round() as u32, (h as f32 * k).round() as u32);
        let (x0, y0) = ((lw - aw) / 2, (lh - ah) / 2);
        let edges = [(lw / 2, y0 + 1), (lw / 2, y0 + ah - 2), (x0 + 1, lh / 2), (x0 + aw - 2, lh / 2)];
        for (px, py) in edges {
            assert!(red(px, py), "{w}x{h}: its edge is not at {px},{py}");
        }
    }
}

/// What the case holds follows its picture, and a picture that cannot be read leaves the title.
#[test]
fn the_cd_is_printed_with_the_games_picture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    png_of(&path, 640, 480, |_, _| [200, 40, 40]);
    let open = |c: &Cart| slot_ui::case_inside(c, &cart_face(c), c.label.as_deref().and_then(slot_ui::cd_print));
    let (with, without) = (open(&cart(Some(path.clone()))), open(&cart(None)));
    assert_eq!((with.w, with.h), (without.w, without.h));
    assert_ne!(with.rgba, without.rgba);
    std::fs::write(&path, b"not a png").unwrap();
    assert_eq!(open(&cart(Some(path))).rgba, without.rgba);
}
