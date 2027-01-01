//! The cartridge form the player chose: the mould it gives, whatever the game's name and label
//! say, and a label that is whole on it.

use slot_store::{with_form, Cart, CartForm, Platform};
use slot_ui::{cart_face, home_mould_of, label_geometry, shell_for, CartFace, HomeMould};
use std::path::{Path, PathBuf};

fn cart(platform: Platform, stem: &str, form: Option<CartForm>, label: Option<PathBuf>) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("{stem}.rom").into(),
        label,
        code: String::new(),
        shell: with_form(None, form),
        title: String::new(),
        tags: Vec::new(),
    }
}

const EDGES: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 255]];

/// Grey, a band of its own colour along each edge: top, right, bottom, left.
fn framed(dir: &Path, (w, h): (u32, u32)) -> PathBuf {
    let band = w.min(h) / 9;
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let away = [y, w - 1 - x, h - 1 - y, x];
            let near = (0..4).min_by_key(|&e| away[e]).unwrap();
            if away[near] < band { EDGES[near] } else { [120, 120, 120] }
        })
        .collect();
    let path = dir.join(format!("{w}x{h}.png"));
    let mut e = png::Encoder::new(std::fs::File::create(&path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    path
}

/// The box of each edge's colour in the well: x0, y0, x1, y1.
fn edges(face: &CartFace, (x, y, w, h): (u32, u32, u32, u32)) -> [Option<[u32; 4]>; 4] {
    EDGES.map(|edge| {
        let mut found: Option<[u32; 4]> = None;
        for (px, py) in (y..y + h).flat_map(|py| (x..x + w).map(move |px| (px, py))) {
            let at = ((py * face.w + px) * 4) as usize;
            if face.rgba[at..at + 3].iter().zip(edge).all(|(a, b)| a.abs_diff(b) < 90) {
                let f = found.get_or_insert([px, py, px, py]);
                *f = [f[0].min(px), f[1].min(py), f[2].max(px), f[3].max(py)];
            }
        }
        found
    })
}

#[test]
fn a_form_wins_over_the_name_and_the_label() {
    let d = tempfile::tempdir().unwrap();
    use CartForm as F;
    use HomeMould as M;
    for (platform, form, want, other) in [
        (Platform::Nes, F::Nes, M::Nes, (600, 288)),
        (Platform::Nes, F::Famicom, M::Famicom, (365, 600)),
        (Platform::Snes, F::SnesUs, M::SnesUs, (600, 209)),
        (Platform::Snes, F::Snes, M::Snes, (600, 257)),
        (Platform::Md, F::MegaDrive, M::MegaDrive, (600, 450)),
        (Platform::Md, F::MegaDriveJp, M::MegaDriveJp, (600, 500)),
        (Platform::Sms, F::MasterSystem, M::MasterSystem, (300, 300)),
        (Platform::Sms, F::MasterSystemJp, M::MasterSystemJp, (600, 90)),
    ] {
        let label = framed(d.path(), other);
        for stem in ["Game (USA)", "Game (Japan)", "Game (Europe)", "Game"] {
            for label in [None, Some(label.clone())] {
                let c = cart(platform, stem, Some(form), label);
                assert_eq!(home_mould_of(&c), Some(want), "{stem} {form:?}");
            }
        }
    }
}

#[test]
fn a_publishers_cart_stays_in_its_own_region_only() {
    let konami = "Esper Dream 2 - Aratanaru Tatakai (Japan)";
    let ea = "Road Rash (USA, Europe)";
    for (platform, stem, form, want) in [
        (Platform::Nes, konami, CartForm::Famicom, HomeMould::FamicomKonami),
        (Platform::Nes, konami, CartForm::Nes, HomeMould::Nes),
        (Platform::Md, ea, CartForm::MegaDrive, HomeMould::MegaDriveEa),
        (Platform::Md, ea, CartForm::MegaDriveJp, HomeMould::MegaDriveJp),
    ] {
        assert_eq!(home_mould_of(&cart(platform, stem, Some(form), None)), Some(want), "{stem}");
    }
}

#[test]
fn a_form_alone_leaves_the_games_own_colour() {
    let zelda = "Legend of Zelda, The (USA)";
    let auto = shell_for(&cart(Platform::Nes, zelda, None, None));
    assert_eq!(shell_for(&cart(Platform::Nes, zelda, Some(CartForm::Nes), None)), auto);
}

#[test]
fn a_form_of_another_console_changes_nothing() {
    for (platform, form) in [(Platform::Gg, CartForm::Nes), (Platform::Snes, CartForm::Famicom)] {
        let [with, without] = [Some(form), None].map(|f| home_mould_of(&cart(platform, "Game", f, None)));
        assert_eq!(with, without);
    }
}

/// Each edge of the label is on the cart, as long as the label is, and the label keeps its shape.
#[test]
fn a_label_is_whole_on_every_form() {
    let d = tempfile::tempdir().unwrap();
    let shapes = [(365, 600), (600, 288), (600, 257), (600, 209), (600, 500), (600, 450), (512, 371), (600, 90)];
    for platform in Platform::ALL {
        for form in CartForm::of(platform) {
            for (w, h) in shapes {
                let c = cart(platform, "Game (USA)", Some(*form), Some(framed(d.path(), (w, h))));
                let ((..), well) = label_geometry(&c);
                let found = edges(&cart_face(&c), well);
                let what = format!("{form:?} {w}x{h}: {found:?}");
                let [Some(top), Some(right), Some(bottom), Some(left)] = found else {
                    panic!("{what}");
                };
                let (wide, high) = ((right[2] - left[0] + 1) as f32, (bottom[3] - top[1] + 1) as f32);
                let shape = (wide / high) / (w as f32 / h as f32);
                assert!((0.93..1.07).contains(&shape), "{what} {shape}");
                // A cart rounds its label's corners, on any label.
                const ROUND: u32 = 12;
                assert!((top[2] - top[0] + ROUND) as f32 >= wide && (left[3] - left[1] + ROUND) as f32 >= high, "{what}");
            }
        }
    }
}
