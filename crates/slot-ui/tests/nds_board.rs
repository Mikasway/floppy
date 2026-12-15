#![cfg(feature = "nds")]
//! A DS card opens as the other carts do in the core picker: its lid lifts off its own board, a
//! green game-card PCB with its contacts along the bottom, lying in the card's own back shell,
//! not the GBA cart's.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Platform};
use slot_ui::{
    board_face, board_from, board_interior, cart_box, cart_face, cart_interior, lid_from_boxed,
    shelf_cart_boxed, Canvas, Draw, Placed, BOARD_H, BOARD_W, OUT_W,
};

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}.nds").into(),
        label: None,
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn px(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * BOARD_W + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn a_ds_card_opens_on_its_own_board_with_gold_contacts() {
    let ds = board_face(&cart(Platform::Nds, "Kart"));
    let gba = board_face(&cart(Platform::Gba, "Kart"));
    assert_eq!((ds.w, ds.h), (BOARD_W, BOARD_H));
    let differ = ds
        .rgba
        .chunks_exact(4)
        .zip(gba.rgba.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differ > (BOARD_W * BOARD_H / 4) as usize,
        "the DS card opens on the GBA cart's board ({differ} pixels differ)"
    );

    let gold = |p: [u8; 4]| p[3] > 200 && p[0] > 150 && p[1] > 100 && p[2] < 110;
    let green = |p: [u8; 4]| {
        let [r, g, b, a] = p.map(u16::from);
        a > 200 && g > r + 20 && g > b + 10
    };
    let contacts = (180..200)
        .flat_map(|y| (0..BOARD_W).map(move |x| (x, y)))
        .filter(|&(x, y)| gold(px(&ds.rgba, x, y)))
        .count();
    assert!(
        contacts > 1500,
        "only {contacts} gold contact pixels along the bottom"
    );
    let pcb = (60..150)
        .flat_map(|y| (150..330).map(move |x| (x, y)))
        .filter(|&(x, y)| green(px(&ds.rgba, x, y)))
        .count();
    assert!(
        pcb > 180 * 90 / 2,
        "only {pcb} green board pixels under the sockets"
    );
}

#[test]
fn a_ds_card_board_lies_in_its_own_back_shell() {
    let c = cart(Platform::Nds, "Kart");
    let own = board_interior(&c);
    let gba = cart_interior(&c);
    assert_eq!((own.w, own.h), (BOARD_W, BOARD_H));
    assert_ne!(
        own.rgba, gba.rgba,
        "the DS card lies in the GBA cart's back shell"
    );
}

/// The core picker's frame of a DS card opening, the lid drawn flat (the compositor turns it).
fn opening(progress: f32) -> (Vec<u8>, Placed, Placed) {
    let c = cart(Platform::Nds, "Kart");
    let canvas = Canvas::FRAMED;
    let b = cart_box(c.platform);
    let shelf = shelf_cart_boxed(canvas, b, (OUT_W - b.0) as f32 / 2.0, 1.0);
    let board = board_from(canvas, shelf, progress);
    let (lid, _) = lid_from_boxed(canvas, b, shelf, progress);
    let mut r = Raster::new();
    let interior = board_interior(&c);
    let pcb = board_face(&c);
    let face = cart_face(&c);
    let tex = |r: &mut Raster, f: slot_ui::CartFace| r.tex(f.w, f.h, f.rgba);
    let (interior, pcb, face) = (tex(&mut r, interior), tex(&mut r, pcb), tex(&mut r, face));
    let at = |p: Placed, tex| Draw::Tex {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
        tex,
        alpha: 1.0,
    };
    r.draw(&[at(board, interior), at(board, pcb), at(lid, face)]);
    (r.rgba8(), board, lid)
}

#[test]
fn the_ds_card_opening_frames_render() {
    for (name, progress) in [("0-shut", 0.0), ("1-lifting", 0.6), ("2-open", 1.0)] {
        let (px, board, lid) = opening(progress);
        write_png(&px, &format!("nds-case-{name}"));
        if progress == 1.0 {
            let (w, h) = cart_box(Platform::Nds);
            assert!(
                (lid.h / lid.w - h as f32 / w as f32).abs() < 0.01,
                "the open lid is {}x{}, not a DS card's {w}x{h}",
                lid.w,
                lid.h
            );
            assert_eq!(
                (board.w, board.h),
                (BOARD_W as f32, BOARD_H as f32),
                "the open board is not the boards' size"
            );
        }
    }
}
