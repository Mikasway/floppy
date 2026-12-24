//! A home console cart drawn on its console's tallest canvas (a Mega Drive cart on Virtua
//! Racing's, a Master System cart on the Mark III's) goes into the slot as far as a GBA cart
//! does and shows as much of itself above it, rather than vanishing into the slot with its
//! transparent top band. Drawn on the CPU so it runs on every host.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, cart_face, home_mould_of, slot_back, slot_front, Canvas, CartFace, Draw, HomeMould,
    SlotChrome, OUT_H, OUT_W, SLOT_H, SLOT_W,
};

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}.bin").into(),
        label: None,
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

const SHELLS_TSV: &str = include_str!("../assets/home/home_shells.tsv");
const FAMICOM_TSV: &str = include_str!("../assets/home/famicom.tsv");

/// The GBA cart, then one cart for every home mould, found among plain names for each system and
/// the titles the shell tables give their own mould.
fn carts() -> Vec<(String, Cart)> {
    let systems = [
        ("nes", Platform::Nes),
        ("snes", Platform::Snes),
        ("md", Platform::Md),
        ("sms", Platform::Sms),
        ("gg", Platform::Gg),
        ("neogeo", Platform::NeoGeo),
    ];
    let mut candidates = Vec::new();
    for (_, p) in systems {
        for region in ["USA", "Europe", "Japan"] {
            candidates.push(cart(p, &format!("Game ({region})")));
        }
    }
    for line in SHELLS_TSV.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        let Some((_, p)) = systems.iter().find(|(name, _)| Some(name) == cols.first()) else {
            continue;
        };
        let region = match cols.get(3) {
            Some(&"eu") => "Europe",
            _ => "USA",
        };
        candidates.push(cart(*p, &format!("{} ({region})", cols[2])));
    }
    for line in FAMICOM_TSV.lines() {
        if let Some(key) = line.split('\t').next() {
            candidates.push(cart(Platform::Nes, &format!("{key} (Japan)")));
        }
    }
    let mut out = vec![("gba".to_string(), cart(Platform::Gba, "Emerald"))];
    for m in HomeMould::ALL {
        let c = candidates
            .iter()
            .find(|c| home_mould_of(c) == Some(m))
            .unwrap_or_else(|| panic!("no name picks the {m:?} mould"));
        out.push((m.name().to_string(), c.clone()));
    }
    out
}

/// The rows the cart shows on, against the same frame with a see-through face.
fn frame(c: &Cart, face: &CartFace, seat: f32, see_through: bool, name: Option<&str>) -> Vec<u8> {
    let mut r = Raster::new();
    let (w, _) = cart_box(c.platform);
    let rgba = match see_through {
        true => vec![0; face.rgba.len()],
        false => face.rgba.clone(),
    };
    let tex = r.tex(face.w, face.h, rgba);
    let slot = Some((
        r.tex(SLOT_W, SLOT_H, slot_back().to_vec()),
        r.tex(SLOT_W, SLOT_H, slot_front().to_vec()),
    ));
    let mut out = Vec::new();
    SlotChrome {
        cart: c,
        face: Some(tex),
        rest: (OUT_W - w) as f32 / 2.0,
        scale: 1.0,
        seat,
        alert: None,
        dim: 0.0,
        screen: 0.0,
        game: false,
        over: true,
        behind: [None, None],
        slot,
        canvas: Canvas::FRAMED,
    }
    .draw(&mut out);
    r.draw(&out);
    let px = r.rgba8();
    if let Some(name) = name {
        write_png(&px, name);
    }
    px
}

fn shown_rows(c: &Cart, face: &CartFace, seat: f32, name: &str) -> Option<(usize, usize)> {
    let px = frame(c, face, seat, false, Some(name));
    let empty = frame(c, face, seat, true, None);
    let w = OUT_W as usize;
    let mut rows = (0..OUT_H as usize).filter(|y| {
        (0..w).any(|x| {
            let i = (y * w + x) * 4;
            // A black cart is only a few levels off the slot's own near-black.
            (0..3).any(|k| px[i + k].abs_diff(empty[i + k]) > 3)
        })
    });
    let first = rows.next()?;
    Some((first, rows.next_back().unwrap_or(first)))
}

#[test]
fn every_home_mould_seats_as_deep_and_shows_as_much_as_a_gba_cart() {
    let beats = [
        ("0", 0.0),
        ("1", 0.25),
        ("2", 0.42),
        ("3", 0.55),
        ("4", 0.80),
        ("5", 1.0),
    ];
    let mut seated = Vec::new();
    let mut wrong = Vec::new();
    let all = carts();
    for (name, c) in &all {
        let face = cart_face(c);
        for (beat, seat) in beats {
            match shown_rows(c, &face, seat, &format!("insert-{name}-{beat}")) {
                None => wrong.push(format!("{name} at seat {seat}: not on the screen at all")),
                Some((top, bottom)) if seat == 1.0 => {
                    seated.push((name, top as f32, bottom as f32))
                }
                Some(_) => {}
            }
        }
    }
    let gba = seated[0];
    for (name, top, bottom) in &seated[1..] {
        if (top - gba.1).abs() >= 1.5 || ((bottom - top) - (gba.2 - gba.1)).abs() >= 1.5 {
            wrong.push(format!(
                "{name} seats on rows {top}..{bottom}, the GBA cart on {}..{}",
                gba.1, gba.2
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The plain block a cart is drawn as before its face is ready covers the mould, not the
/// transparent band above a shorter one: seated, its top is where the GBA cart's is.
fn plain_block(c: &Cart, seat: f32) -> (f32, f32) {
    let (w, _) = cart_box(c.platform);
    let mut out = Vec::new();
    SlotChrome {
        cart: c,
        face: None,
        rest: (OUT_W - w) as f32 / 2.0,
        scale: 1.0,
        seat,
        alert: None,
        dim: 0.0,
        screen: 0.0,
        game: false,
        over: true,
        behind: [None, None],
        slot: None,
        canvas: Canvas::FRAMED,
    }
    .draw(&mut out);
    let ink = slot_ui::label_colour(&slot_ui::label_text(c)).map(|v| v as f32 / 255.0);
    out.iter()
        .find_map(|d| match *d {
            Draw::Rect { y, h, colour, .. }
                if (0..3).all(|k| (colour[k] - ink[k]).abs() < 0.002) =>
            {
                Some((y, h))
            }
            _ => None,
        })
        .expect("no plain block in the list")
}

#[test]
fn a_faceless_home_cart_seats_its_mould_not_its_canvas() {
    let all = carts();
    let gba = plain_block(&all[0].1, 1.0);
    for (name, c) in &all[1..] {
        let m = home_mould_of(c).expect("a home mould");
        let (y, h) = plain_block(c, 1.0);
        assert!(
            (y - gba.0).abs() < 0.5,
            "{name}'s plain block seats its top at {y}, the GBA cart's at {}",
            gba.0
        );
        let (_, ch) = cart_box(c.platform);
        let shelf = plain_block(c, 0.0);
        let mould_h = ch as f32 * (1.0 - m.top_share());
        assert!(
            (shelf.1 - mould_h).abs() < 0.5 && h > 0.0,
            "{name}'s plain block is {} tall on the shelf, its mould {mould_h}",
            shelf.1
        );
    }
}
