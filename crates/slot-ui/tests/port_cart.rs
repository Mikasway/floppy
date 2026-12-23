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

/// A picture made at the label's own size is on the cart whole, to its four corners.
#[test]
fn a_ports_label_shows_whole_on_the_dark_cart() {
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
    let shell = at(20, 120);
    assert!(shell.iter().all(|c| *c < 70), "not the dark cart: {shell:?}");
}
