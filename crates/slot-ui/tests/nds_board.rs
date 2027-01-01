#![cfg(feature = "nds")]
//! A DS card opens as the other carts do in the core picker: its lid lifts off its own board, a
//! light green, near-square game-card PCB with its contacts along the bottom, lying in the card's
//! own light grey back shell, not the GBA cart's. The card is drawn at its own shape, centred on
//! the boards' canvas.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Core, Platform};
use slot_ui::{
    board_face, board_from_card, board_interior, cart_box, cart_face, cart_interior, chip_face,
    ds_cart_mask, grown, lid_from_boxed, shelf_cart_boxed, socket_face, Canvas, Draw, Placed,
    BOARD_H, BOARD_W, CARD_SEATS, DS_CART_H, DS_CART_W, DS_LABEL_H, DS_LABEL_W, DS_LABEL_X,
    DS_LABEL_Y, OUT_W, TURN_PAD,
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
/// A render generator only: it redraws the picker's layers by hand, so it proves nothing about
/// the picker's own drawing code.
fn opening(progress: f32) -> (Vec<u8>, Placed, Placed, Placed) {
    let c = cart(Platform::Nds, "Kart");
    let canvas = Canvas::FRAMED;
    let b = cart_box(c.platform);
    let shelf = shelf_cart_boxed(canvas, c.platform, (OUT_W - b.0) as f32 / 2.0, 1.0);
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
    let mut list = vec![at(board, interior), at(board, pcb)];
    // The two core sockets, the chip seated in the first, as the picker draws them.
    let (s, zoom) = (CARD_SEATS, CARD_SEATS.zoom(board));
    for (place, core) in [Core::Dsperate, Core::MelonDs].into_iter().enumerate() {
        let (x, y) = s.at(board, s.socket_u[place], s.socket_v);
        let socket = tex(&mut r, socket_face(core));
        let (w, h) = (s.socket_size.0 * zoom, s.socket_size.1 * zoom);
        list.push(at(Placed { x, y, w, h }, socket));
    }
    let (x, y) = s.at(board, s.chip_u[0], s.chip_v);
    let chip = tex(&mut r, chip_face(Some(Core::Dsperate)));
    let (w, h) = (s.chip_size.0 * zoom, s.chip_size.1 * zoom);
    // The chip face carries a turn pad round it, as the picker draws it.
    let body = grown(Placed { x, y, w, h }, TURN_PAD as f32 * zoom);
    list.push(at(body, chip));
    list.push(at(lid, face));
    r.draw(&list);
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

/// Every pixel's alpha over a region.
fn alphas(rgba: &[u8], w: u32, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> Vec<u8> {
    ys.flat_map(move |y| xs.clone().map(move |x| (x, y)))
        .map(|(x, y)| rgba[((y * w + x) * 4 + 3) as usize])
        .collect()
}

/// The DS card as the photos show it: its left edge has the side notch a little above the foot
/// and, below it, the lower piece one pixel proud with a round bottom-left corner; the
/// bottom-right corner is near square. The shelf card (and so the lid), its board and its shell
/// all cut alike.
#[test]
fn the_ds_card_has_its_notch_and_round_foot_on_the_left() {
    let c = cart(Platform::Nds, "Kart");
    let (fw, _) = cart_box(Platform::Nds);
    type R = std::ops::Range<u32>;
    // Name, pixels, width, the card's left column, its round foot, its square foot.
    type Case = (&'static str, Vec<u8>, u32, u32, (R, R), (R, R));
    let cases: [Case; 3] = [
        (
            "shelf card",
            cart_face(&c).rgba,
            fw,
            0,
            (0..4, 208..212),
            (195..199, 202..208),
        ),
        (
            "shell",
            board_interior(&c).rgba,
            BOARD_W,
            80,
            (0..4, 208..212),
            (195..199, 202..208),
        ),
        (
            "board",
            board_face(&c).rgba,
            BOARD_W,
            80,
            (6..16, 205..212),
            (188..192, 196..202),
        ),
    ];
    for (name, rgba, w, x0, round, square) in cases {
        let shift = |r: R| r.start + x0..r.end + x0;
        assert!(
            alphas(&rgba, w, shift(round.0), round.1)
                .iter()
                .all(|a| *a < 32),
            "the DS {name}'s bottom-left corner is not round"
        );
        assert!(
            alphas(&rgba, w, shift(square.0), square.1)
                .iter()
                .all(|a| *a > 200),
            "the DS {name}'s bottom-right corner is cut"
        );
        assert!(
            alphas(&rgba, w, shift(10..16), 10..16)
                .iter()
                .all(|a| *a > 200),
            "the DS {name}'s top-left corner is cut"
        );
    }
    // On the shelf card and its shell: the notch, cut into the left edge's second column with whole
    // plastic six rows above and below it; then the lower piece stepping out one pixel, on the
    // left under the notch and on the right lower down.
    for (name, rgba, w, x) in [
        ("shelf card", cart_face(&c).rgba, fw, 0),
        ("shell", board_interior(&c).rgba, BOARD_W, 80),
    ] {
        let a = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
        let notch = |y: u32| a(x + 1, y);
        assert!(
            notch(179) < 32 && notch(173) >= 200 && notch(185) >= 200,
            "the DS {name} has no notch in its left edge: {} {} {}",
            notch(173),
            notch(179),
            notch(185)
        );
        for (side, col, above, below) in [("left", x, 176, 182), ("right", x + 199, 192, 194)] {
            assert!(
                a(col, above) < 128 && a(col, below) > 200,
                "the DS {name}'s {side} edge does not step out between rows {above} and {below}: \
                 {} {}",
                a(col, above),
                a(col, below)
            );
        }
    }
}

/// The shut card's shell lies exactly under its shelf card: the shell's alpha over the card's
/// columns is the card's mask, give or take a pixel of anti-aliasing at the edge, so no grey
/// plastic shows round the shut card.
#[test]
fn the_ds_shell_is_cut_as_the_shelf_card() {
    let shell = board_interior(&cart(Platform::Nds, "Kart")).rgba;
    let mask = ds_cart_mask();
    let x0 = (BOARD_W - DS_CART_W) / 2;
    assert_eq!(x0, 80);
    let m = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= DS_CART_W as i64 || y >= DS_CART_H as i64 {
            0
        } else {
            mask[(y as u32 * DS_CART_W + x as u32) as usize] as i32
        }
    };
    const SLACK: i32 = 48;
    let mut off = Vec::new();
    for y in 0..DS_CART_H {
        for x in 0..DS_CART_W {
            let a = px(&shell, x0 + x, y)[3] as i32;
            let want = m(x as i64, y as i64);
            if (a - want).abs() <= SLACK {
                continue;
            }
            // Within a pixel of the edge, anything between the mask's neighbours passes.
            let near: Vec<i32> = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .map(|(dx, dy)| m(x as i64 + dx, y as i64 + dy))
                .collect();
            let (lo, hi) = (*near.iter().min().unwrap(), *near.iter().max().unwrap());
            if a < lo - SLACK || a > hi + SLACK {
                off.push((x0 + x, y, a, want));
            }
        }
    }
    assert!(
        off.is_empty(),
        "{} shell pixels stray from the card's mask, e.g. (x, y, alpha, mask) {:?}",
        off.len(),
        &off[..off.len().min(8)]
    );
}

/// The DS board's two core sockets sit on the card, side by side, clear of its ROM and its
/// contacts, as the GBA board's two do.
#[test]
fn the_ds_board_seats_two_cores_on_the_card() {
    let canvas = Placed {
        x: 0.0,
        y: 0.0,
        w: BOARD_W as f32,
        h: BOARD_H as f32,
    };
    let s = CARD_SEATS;
    let at = |place: usize| {
        let (x, y) = s.at(canvas, s.socket_u[place], s.socket_v);
        (x, y, x + s.socket_size.0, y + s.socket_size.1)
    };
    let (a, b) = (at(0), at(1));
    assert!(a.2 <= b.0, "the sockets overlap: {a:?} {b:?}");
    let ds = board_face(&cart(Platform::Nds, "Kart"));
    for (x0, y0, x1, y1) in [a, b] {
        assert!(
            x0 >= 86.0 && x1 <= 274.0 && y0 >= 88.0 && y1 <= 176.0,
            "a socket at {x0}..{x1}, {y0}..{y1} is off the card's free board"
        );
        let mid = px(&ds.rgba, ((x0 + x1) / 2.0) as u32, ((y0 + y1) / 2.0) as u32);
        assert!(mid[3] > 200, "a socket is not over the board");
    }
    for place in 0..2 {
        let (cx, cy) = s.at(canvas, s.chip_u[place], s.chip_v);
        let (sx, sy, sx1, sy1) = at(place);
        assert!(
            cx >= sx
                && cy >= sy
                && cx + s.chip_size.0 <= sx1 + 1.0
                && cy + s.chip_size.1 <= sy1 + 1.0,
            "chip {place} is not seated on its socket"
        );
    }
}

/// The shut DS card as the shelf shows it, twice its size, to see its outline.
#[test]
fn the_shelf_ds_card_renders() {
    let face = cart_face(&cart(Platform::Nds, "Kart"));
    let mut r = Raster::new();
    let (w, h) = (face.w as f32 * 2.0, face.h as f32 * 2.0);
    let tex = r.tex(face.w, face.h, face.rgba);
    r.draw(&[Draw::Tex {
        x: (OUT_W as f32 - w) / 2.0,
        y: 28.0,
        w,
        h,
        tex,
        alpha: 1.0,
    }]);
    write_png(&r.rgba8(), "nds-shelf-card");
}

fn luma(p: [u8; 4]) -> i32 {
    (p[0] as i32 * 77 + p[1] as i32 * 150 + p[2] as i32 * 29) >> 8
}

/// The shut DS card as a real one's front, from photos: dark plastic, a flat frame round the
/// label well (thin at the top, deeper at the foot), the well's top wall in shadow.
#[test]
fn the_shelf_ds_card_is_a_framed_label_well() {
    let face = cart_face(&cart(Platform::Nds, "Kart"));
    let (w, h) = (face.w as f32, face.h as f32);
    let at = |x: u32, y: u32| {
        let i = ((y * face.w + x) * 4) as usize;
        [
            face.rgba[i],
            face.rgba[i + 1],
            face.rgba[i + 2],
            face.rgba[i + 3],
        ]
    };
    let (lx, ly, lw, lh) = (DS_LABEL_X, DS_LABEL_Y, DS_LABEL_W, DS_LABEL_H);
    let share = |v: u32, of: f32| v as f32 / of;
    assert!(
        (0.07..0.10).contains(&share(lx, w))
            && (0.07..0.10).contains(&share(face.w - lx - lw, w))
            && (0.03..0.06).contains(&share(ly, h))
            && (0.12..0.16).contains(&share(face.h - ly - lh, h)),
        "the label well {lx},{ly} {lw}x{lh} is not inset as a DS card's"
    );

    let frame = at(lx / 2, ly + lh / 2);
    assert!(luma(frame) < 90, "the frame is not dark plastic: {frame:?}");
    for x in [lx / 2, face.w - lx / 2] {
        let side: Vec<i32> = (ly + 10..ly + lh - 10).map(|y| luma(at(x, y))).collect();
        assert!(
            side.iter().all(|l| (l - luma(frame)).abs() <= 3),
            "the frame's side at x {x} is not flat plastic: {side:?}"
        );
    }
    let wall = (ly.saturating_sub(4)..ly)
        .map(|y| luma(at(face.w / 2, y)))
        .min()
        .unwrap();
    assert!(
        wall < luma(frame),
        "the well's top wall is not in shadow: {wall} by {frame:?}"
    );

    let foot = ly + lh + (face.h - ly - lh) / 2;
    assert_eq!(at(face.w / 2, foot)[3], 255);
}
