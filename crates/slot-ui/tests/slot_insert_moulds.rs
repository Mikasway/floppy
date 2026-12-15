//! A home console cart drawn on its console's tallest canvas (a Mega Drive cart on Virtua
//! Racing's, a Master System cart on the Mark III's) goes into the slot as far as a GBA cart
//! does and shows as much of itself above it, rather than vanishing into the slot with its
//! transparent top band. Drawn on the CPU so it runs on every host.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, cart_face, slot_back, slot_front, Canvas, SlotChrome, OUT_H, OUT_W, SLOT_H, SLOT_W,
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

fn carts() -> Vec<(&'static str, Cart)> {
    vec![
        ("gba", cart(Platform::Gba, "Emerald")),
        ("snes", cart(Platform::Snes, "Super Mario World (Europe)")),
        ("nes", cart(Platform::Nes, "Gradius (USA)")),
        ("famicom", cart(Platform::Nes, "Gradius (Japan)")),
        ("md", cart(Platform::Md, "Sonic the Hedgehog (USA, Europe)")),
        ("md-jp", cart(Platform::Md, "Sonic the Hedgehog (Japan)")),
        (
            "sms",
            cart(Platform::Sms, "Alex Kidd in Miracle World (USA, Europe)"),
        ),
        ("gg", cart(Platform::Gg, "Sonic the Hedgehog (World)")),
    ]
}

/// The rows the cart shows on, against the same frame with a see-through face.
fn frame(c: &Cart, seat: f32, see_through: bool, name: Option<&str>) -> Vec<u8> {
    let mut r = Raster::new();
    let face = cart_face(c);
    let (w, _) = cart_box(c.platform);
    let rgba = match see_through {
        true => vec![0; face.rgba.len()],
        false => face.rgba,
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

fn shown_rows(c: &Cart, seat: f32, name: &str) -> Option<(usize, usize)> {
    let px = frame(c, seat, false, Some(name));
    let empty = frame(c, seat, true, None);
    let w = OUT_W as usize;
    let mut rows = (0..OUT_H as usize).filter(|y| {
        (0..w).any(|x| {
            let i = (y * w + x) * 4;
            (0..3).any(|k| px[i + k].abs_diff(empty[i + k]) > 8)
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
    for (name, c) in carts() {
        for (beat, seat) in beats {
            match shown_rows(&c, seat, &format!("insert-{name}-{beat}")) {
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
