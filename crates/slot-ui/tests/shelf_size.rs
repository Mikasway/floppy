//! The four rules of the row: how large, how high, clear of the name, and into the slot from there.

use slot_store::{Cart, Platform};
use slot_ui::{
    band_y, cart_box, foot_y, home_mould_of, seated_box, shelf_scale, Canvas, Draw, HomeMould, Shelf,
    SlotChrome, TexId, HEADER_H,
};

/// Where the shelf's name ends.
const NAME_FOOT: f32 = 50.0;

const SCREENS: [Canvas; 3] = [
    Canvas { w: 720.0, h: 480.0 },
    Canvas { w: 640.0, h: 480.0 },
    Canvas { w: 720.0, h: 720.0 },
];

const CONSOLES: [Platform; 14] = [
    Platform::Gba,
    Platform::Gbav,
    Platform::Gb,
    Platform::Gbc,
    Platform::Nes,
    Platform::Snes,
    Platform::Md,
    Platform::Sms,
    Platform::Gg,
    Platform::NeoGeo,
    Platform::Ps1,
    Platform::Dc,
    Platform::Psp,
    Platform::Port,
];

/// Every game there is a picture of, by its console and its mould: its size on the shelf.
fn sizes() -> Vec<(Platform, Option<HomeMould>, f32, f32)> {
    let mut all: Vec<_> = HomeMould::ALL.iter().map(|m| (m.platform(), Some(*m), m.own_size())).collect();
    all.extend(CONSOLES.iter().filter(|p| HomeMould::default_for(**p).is_none()).map(|p| (*p, None, cart_box(*p))));
    #[cfg(feature = "nds")]
    all.push((Platform::Nds, None, cart_box(Platform::Nds)));
    all.into_iter()
        .map(|(p, m, (w, h))| (p, m, w as f32 * shelf_scale(p, m), h as f32 * shelf_scale(p, m)))
        .collect()
}

#[test]
fn no_game_is_smaller_than_a_playstation_case_nor_larger_than_a_game_boy_advance_cart() {
    let longest = |(w, h): (u32, u32)| w.max(h) as f32;
    let (least, most) = (longest(cart_box(Platform::Ps1)), longest(cart_box(Platform::Gba)));
    for (p, m, w, h) in sizes() {
        assert!((least..=most).contains(&w.max(h)), "{p:?} {m:?}: {w}x{h}");
        let tall = matches!(p, Platform::Nes | Platform::Gb | Platform::Gbc | Platform::Gg) || h > 250.0;
        assert!(!tall || (w - 240.0).abs() < 0.01, "{p:?} {m:?}: {w} wide");
    }
    for p in [Platform::Snes, Platform::Md, Platform::NeoGeo, Platform::Sms] {
        assert_eq!(shelf_scale(p, HomeMould::default_for(p)), 1.0, "{p:?}");
    }
}

#[test]
fn a_console_s_usual_game_is_halfway_between_the_name_and_the_bar() {
    for canvas in SCREENS {
        let middle = (HEADER_H as f32 + band_y(canvas)) / 2.0;
        for (p, m, _, h) in sizes() {
            if m == HomeMould::default_for(p) {
                let at = foot_y(canvas, p) - h / 2.0;
                assert!((at - middle).abs() <= 1.0, "{p:?} at {canvas:?}: {at}, not {middle}");
            }
        }
    }
}

#[test]
fn no_game_reaches_the_name_nor_the_bar() {
    for canvas in SCREENS {
        for (p, m, _, h) in sizes() {
            let foot = foot_y(canvas, p);
            assert!(foot - h > NAME_FOOT, "{p:?} {m:?} at {canvas:?}: top at {}", foot - h);
            assert!(foot < band_y(canvas), "{p:?} {m:?} at {canvas:?}: foot at {foot}");
        }
    }
}

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}").into(),
        label: None,
        code: String::new(),
        shell: None,
        title: stem.into(),
        tags: Vec::new(),
    }
}

#[test]
fn a_game_goes_in_from_the_very_place_and_size_the_row_shows() {
    let vr = cart(Platform::Md, "Virtua Racing (USA)");
    assert_eq!(home_mould_of(&vr), Some(HomeMould::MegaDriveVr));
    let games = [
        cart(Platform::Nes, "Tetris (USA)"),
        cart(Platform::Gb, "Tetris"),
        cart(Platform::Gba, "Emerald"),
        cart(Platform::Snes, "F-Zero (USA)"),
        cart(Platform::Md, "Ristar (USA)"),
        vr,
    ];
    let face = TexId::from_raw(3);
    let rect = |out: &[Draw]| {
        out.iter().find_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if tex == face => Some([x, y, w, h]),
            _ => None,
        })
    };
    for canvas in SCREENS {
        for c in &games {
            let mut shelf = Shelf::new(vec![c.clone()]);
            shelf.set_face(0, face);
            let mut row = Vec::new();
            shelf.draw_row(canvas, None, 0.0, 0.0, 1.0, &mut row);
            let (rest, scale) = shelf.selected_at(canvas);
            let going = |seat| {
                let mut out = Vec::new();
                SlotChrome {
                    cart: c,
                    face: Some(face),
                    rest,
                    scale,
                    seat,
                    alert: None,
                    dim: 0.0,
                    screen: 0.0,
                    game: false,
                    over: true,
                    behind: [None, None],
                    slot: None,
                    canvas,
                }
                .draw(&mut out);
                rect(&out).expect("the game")
            };
            let (stood, start) = (rect(&row).expect("the game"), going(0.0));
            for (a, b) in stood.iter().zip(start) {
                assert!((a - b).abs() < 0.01, "{} at {canvas:?}: {stood:?} then {start:?}", c.stem);
            }
            let (sw, sh) = seated_box(c.platform);
            let end = going(1.0);
            assert!((end[2] - sw as f32).abs() < 0.01 && (end[3] - sh as f32).abs() < 0.01, "{}: {end:?}", c.stem);
        }
    }
}
