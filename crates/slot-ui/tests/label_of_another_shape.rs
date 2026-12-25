//! A label picture drawn for one mould and handed over once the cart has another (its picture was
//! replaced meanwhile) is neither read past its end nor drawn out of shape: the cart gets the face
//! it has without a picture.

use slot_store::{Cart, Platform, ShellChoice};
use slot_ui::{cart_face_with, home_mould_of, label_size, HomeMould};

fn cart(platform: Platform, stem: &str, shell: Option<&str>) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}.rom").into(),
        label: None,
        code: String::new(),
        shell: shell.map(|s| ShellChoice::parse(s).unwrap()),
        title: String::new(),
        tags: Vec::new(),
    }
}

/// A cart for each mould a console has, and one for each platform with a single shape.
fn carts() -> Vec<Cart> {
    let home = [
        (HomeMould::Nes, "Gradius (USA)"),
        (HomeMould::Famicom, "Gradius (Japan)"),
        (HomeMould::FamicomNamco, "Babel no Tou (Japan)"),
        (HomeMould::FamicomKonami, "Esper Dream 2 - Aratanaru Tatakai (Japan)"),
        (HomeMould::Snes, "Super Mario World (Europe)"),
        (HomeMould::SnesUs, "Super Mario World (USA)"),
        (HomeMould::MegaDrive, "Sonic the Hedgehog (USA, Europe)"),
        (HomeMould::MegaDriveJp, "Sonic the Hedgehog (Japan)"),
        (HomeMould::MegaDriveEa, "Road Rash (USA, Europe)"),
        (HomeMould::MegaDriveAccolade, "HardBall! (USA)"),
        (HomeMould::MegaDriveCodemasters, "Micro Machines (USA, Europe)"),
        (HomeMould::MegaDriveVr, "Virtua Racing (USA)"),
        (HomeMould::MegaDriveSk, "Sonic & Knuckles (World)"),
        (HomeMould::MasterSystem, "Alex Kidd in Miracle World (USA, Europe)"),
        (HomeMould::MasterSystemJp, "Alex Kidd no Miracle World (Japan)"),
        (HomeMould::GameGear, "Sonic the Hedgehog (World)"),
        (HomeMould::GameGearCodemasters, "Micro Machines (Europe)"),
        (HomeMould::NeoGeo, "mslug"),
    ];
    let home = home.map(|(mould, stem)| {
        let c = cart(mould.platform(), stem, None);
        assert_eq!(home_mould_of(&c), Some(mould), "{stem}");
        c
    });
    for mould in HomeMould::ALL {
        let listed = home.iter().any(|c| home_mould_of(c) == Some(mould));
        assert!(listed, "{mould:?} has no cart here");
    }
    let mut out = home.to_vec();
    for p in Platform::ALL {
        if !out.iter().any(|c| c.platform == p) {
            out.push(cart(p, "Game", None));
        }
    }
    out
}

fn picture((w, h): (u32, u32)) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| [(i % w) as u8, (i / w) as u8, 200, 255])
        .collect()
}

#[test]
fn a_picture_for_any_other_shape_leaves_the_face_a_cart_has_without_one() {
    let carts = carts();
    std::panic::set_hook(Box::new(|_| {}));
    let (mut pairs, mut bad) = (0, Vec::new());
    for on in &carts {
        let plain = cart_face_with(on, None).rgba;
        for from in &carts {
            let (made, needed) = (label_size(from), label_size(on));
            if made == needed {
                continue;
            }
            pairs += 1;
            let draw = || cart_face_with(on, Some(picture(made))).rgba;
            let what = match std::panic::catch_unwind(draw) {
                Err(_) => "panic",
                Ok(face) if face != plain => "out of shape",
                Ok(_) => continue,
            };
            bad.push(format!("{what}: {:?} {made:?} on {:?} {needed:?}", from.stem, on.stem));
        }
    }
    let _ = std::panic::take_hook();
    println!("{pairs} pairs");
    assert!(bad.is_empty(), "{} of {pairs}:\n{}", bad.len(), bad.join("\n"));
}

/// A picture carries no size of its own: its length tells the shapes apart only if this holds.
#[test]
fn no_two_shapes_have_labels_of_the_same_length() {
    let carts = carts();
    for a in &carts {
        for b in &carts {
            let ((aw, ah), (bw, bh)) = (label_size(a), label_size(b));
            assert!((aw, ah) == (bw, bh) || aw * ah != bw * bh, "{} and {}", a.stem, b.stem);
        }
    }
}

#[test]
fn a_picture_of_the_right_shape_is_drawn() {
    for c in carts() {
        let with = cart_face_with(&c, Some(picture(label_size(&c)))).rgba;
        assert!(with != cart_face_with(&c, None).rgba, "{}", c.stem);
    }
}
