#![cfg(feature = "nds")]
//! A DS card opens as the other carts do in the core picker: its lid lifts off its own board, a
//! light green, near-square game-card PCB with its contacts along the bottom, lying in the card's
//! own light grey back shell, not the GBA cart's. The card is drawn at its own shape, centred on
//! the boards' canvas.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Platform};
use slot_ui::{
    board_face, board_from_card, board_interior, cart_box, cart_face, cart_interior,
    lid_from_boxed, shelf_cart_boxed, Canvas, Draw, Placed, BOARD_H, BOARD_W, OUT_W,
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
    let pcb = (90..170)
        .flat_map(|y| (90..270).map(move |x| (x, y)))
        .filter(|&(x, y)| green(px(&ds.rgba, x, y)))
        .count();
    assert!(
        pcb > 180 * 80 / 2,
        "only {pcb} green board pixels under the ROM"
    );
    let light = |p: [u8; 4]| p[1] > 140;
    assert!(
        light(px(&ds.rgba, 120, 140)) && light(px(&ds.rgba, 240, 120)),
        "the board is not a light PCB green"
    );
}

/// The columns of a canvas that hold something.
fn drawn_columns(rgba: &[u8]) -> (u32, u32) {
    let cols: Vec<u32> = (0..BOARD_W)
        .filter(|&x| (0..BOARD_H).any(|y| px(rgba, x, y)[3] > 32))
        .collect();
    (cols[0], *cols.last().unwrap())
}

#[test]
fn the_ds_board_and_shell_are_the_cards_shape_centred() {
    let c = cart(Platform::Nds, "Kart");
    let (w, h) = cart_box(Platform::Nds);
    let card_w = BOARD_H as f32 * w as f32 / h as f32;
    let (left, right) = (
        (BOARD_W as f32 - card_w) / 2.0,
        (BOARD_W as f32 + card_w) / 2.0,
    );
    for (name, rgba) in [
        ("shell", board_interior(&c).rgba),
        ("board", board_face(&c).rgba),
    ] {
        let (x0, x1) = drawn_columns(&rgba);
        assert!(
            x0 as f32 >= left - 1.0 && x1 as f32 <= right + 1.0,
            "the DS {name} spans x {x0}..{x1}, past the card's {left}..{right}"
        );
    }
    let (x0, x1) = drawn_columns(&board_interior(&c).rgba);
    assert!(
        x0 as f32 <= left + 1.0 && x1 as f32 >= right - 2.0,
        "the DS shell spans x {x0}..{x1}, not the card's {left}..{right}"
    );
    let shell = board_interior(&c);
    let p = px(&shell.rgba, 182, 2);
    assert!(
        p[3] > 200 && p[0] > 170 && p[1] > 170 && p[2] > 160,
        "the DS shell is not light grey plastic: {p:?}"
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
fn opening(progress: f32) -> (Vec<u8>, Placed, Placed, Placed) {
    let c = cart(Platform::Nds, "Kart");
    let canvas = Canvas::FRAMED;
    let b = cart_box(c.platform);
    let shelf = shelf_cart_boxed(canvas, b, (OUT_W - b.0) as f32 / 2.0, 1.0);
    let board = board_from_card(canvas, shelf, progress);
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
    (r.rgba8(), shelf, board, lid)
}

#[test]
fn the_ds_card_opening_frames_render() {
    for (name, progress) in [("0-shut", 0.0), ("1-lifting", 0.6), ("2-open", 1.0)] {
        let (px, shelf, board, lid) = opening(progress);
        write_png(&px, &format!("nds-case-{name}"));
        if progress == 0.0 {
            let card =
                board.h * cart_box(Platform::Nds).0 as f32 / cart_box(Platform::Nds).1 as f32;
            assert!(
                (board.y - shelf.y).abs() < 0.01
                    && (board.h - shelf.h).abs() < 0.01
                    && (card - shelf.w).abs() < 0.5
                    && (board.x + board.w / 2.0 - shelf.x - shelf.w / 2.0).abs() < 0.01,
                "the shut card's board {board:?} is not under its shelf card {shelf:?}"
            );
        }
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

#[test]
fn the_ds_card_has_its_notch_at_the_top_left() {
    let c = cart(Platform::Nds, "Kart");
    let region = |rgba: &[u8], xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| {
        ys.flat_map(move |y| xs.clone().map(move |x| (x, y)))
            .map(|(x, y)| px(rgba, x, y)[3])
            .collect::<Vec<u8>>()
    };
    for (name, rgba, notch, corner) in [
        (
            "board",
            board_face(&c).rgba,
            (86..104, 6..18),
            (266..274, 8..14),
        ),
        (
            "shell",
            board_interior(&c).rgba,
            (81..102, 0..14),
            (262..276, 0..12),
        ),
    ] {
        assert!(
            region(&rgba, notch.0, notch.1).iter().all(|a| *a < 32),
            "the DS {name}'s top-left corner is not cut off"
        );
        assert!(
            region(&rgba, corner.0, corner.1).iter().all(|a| *a > 200),
            "the DS {name}'s top-right corner is cut off too"
        );
    }
}
