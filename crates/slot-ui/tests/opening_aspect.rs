//! A cart opens without stretching: its board and what the board lies in keep the shape they are
//! drawn at all the way from the shelf to rest, as a Game Boy pak's always have, and a home cart's
//! are drawn at the shut cart's own shape, so the shell leaves the shelf as the cart itself.

#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_store::{Cart, Core, Platform};
use slot_ui::{
    board_face, board_from_shaped, board_interior, board_opening, board_size, cart_box,
    cart_face, cart_interior, chip_face, console_seats, lid_from_shaped, lid_opening, seats,
    shelf_cart_boxed, shelf_cart_shaped, socket_face, Canvas, Draw, GbShell, HomeMould, Placed,
    OUT_W,
};

const STEPS: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];

fn cart(platform: Platform) -> Cart {
    Cart {
        platform,
        stem: "Kart".into(),
        rom: "Games/Kart.bin".into(),
        label: None,
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn boxed() -> Vec<Platform> {
    #[cfg_attr(not(feature = "nds"), allow(unused_mut))]
    let mut all = vec![
        Platform::Ps1,
        Platform::Dc,
        Platform::Psp,
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
        Platform::NeoGeo,
    ];
    #[cfg(feature = "nds")]
    all.push(Platform::Nds);
    all
}

fn shelf_of(canvas: Canvas, p: Platform) -> Placed {
    let b = cart_box(p);
    shelf_cart_boxed(canvas, p, (OUT_W - b.0) as f32 / 2.0, 1.0)
}

/// Within one pixel, the board's height for its width at the shape it is drawn at.
fn keeps(board: Placed, (w, h): (u32, u32)) -> bool {
    (board.h - board.w * h as f32 / w as f32).abs() <= 1.0
}

#[test]
fn every_cart_opens_at_its_own_shape_all_the_way() {
    let canvas = Canvas::FRAMED;
    for p in boxed() {
        let shelf = shelf_of(canvas, p);
        let size = board_size(p);
        #[cfg(feature = "nds")]
        let size = match p {
            // The DS card is drawn at its own shape, centred on the boards' canvas.
            Platform::Nds => (slot_ui::BOARD_W, slot_ui::BOARD_H),
            _ => size,
        };
        for t in STEPS {
            let board = board_opening(canvas, p, shelf, t);
            assert!(keeps(board, size), "{p:?} at {t}: the board is stretched: {board:?}");
        }
    }
    // The Game Boy pak, which always did.
    for shell in [GbShell::Notched, GbShell::Rounded] {
        let shelf = shelf_cart_shaped(canvas, Some(shell), 100.0, 1.0);
        for t in STEPS {
            let board = board_from_shaped(canvas, Some(shell), shelf, t);
            assert!(keeps(board, (312, 337)), "a pak at {t}: {board:?}");
        }
    }
}

/// A home cart's board and shell are drawn at its shelf cart's own size (its console's default
/// mould), so the open shell starts as the shut cart: as wide, as tall, at its foot.
#[test]
fn a_home_cart_opens_from_the_shut_carts_own_outline() {
    let canvas = Canvas::FRAMED;
    for p in [
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
        Platform::NeoGeo,
    ] {
        let own = HomeMould::default_for(p).unwrap().own_size();
        assert_eq!(board_size(p), own, "{p:?}: the board is not the cart's shape");
        let c = cart(p);
        assert_eq!((board_face(&c).w, board_face(&c).h), own);
        assert_eq!((board_interior(&c).w, board_interior(&c).h), own);
        for kind in ["board", "interior"] {
            let path = format!(
                "{}/../../assets/{}_{kind}.png",
                env!("CARGO_MANIFEST_DIR"),
                match p {
                    Platform::Nes => "nes",
                    Platform::Snes => "snes",
                    Platform::Md => "md",
                    Platform::Sms => "sms",
                    Platform::Gg => "gg",
                    _ => "neogeo",
                }
            );
            let file = std::fs::File::open(&path).unwrap_or_else(|_| panic!("no {path}"));
            let info = png::Decoder::new(std::io::BufReader::new(file)).read_info().unwrap();
            let (w, h) = (info.info().width, info.info().height);
            assert_eq!((w, h), own, "{path} is not drawn at the cart's own size");
        }
        let shelf = shelf_of(canvas, p);
        let shut = board_opening(canvas, p, shelf, 0.0);
        let cart_h = shelf.w * own.1 as f32 / own.0 as f32;
        assert!(
            (shut.w - shelf.w).abs() <= 1.0
                && (shut.h - cart_h).abs() <= 1.0
                && (shut.y + shut.h - shelf.y - shelf.h).abs() <= 1.0,
            "{p:?}: the shut board {shut:?} is not the shelf cart {shelf:?}"
        );
    }
}

/// The front keeps the shut cart's shape too, and rests clear of the board: above it for a cart
/// wider than tall, beside it for a taller one (the NES's, the Game Gear's).
#[test]
fn the_front_keeps_its_shape_and_clears_the_board() {
    let canvas = Canvas::FRAMED;
    for p in [
        Platform::Ps1,
        Platform::Dc,
        Platform::Psp,
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
        Platform::NeoGeo,
    ] {
        let shelf = shelf_of(canvas, p);
        for t in STEPS {
            let (lid, _) = lid_opening(canvas, p, shelf, t);
            assert!(keeps(lid, cart_box(p)), "{p:?} at {t}: the front is stretched: {lid:?}");
        }
        let (lid, _) = lid_opening(canvas, p, shelf, 1.0);
        let board = board_opening(canvas, p, shelf, 1.0);
        let clear = match slot_ui::opens_upward(p) {
            true => lid.y + lid.h <= board.y,
            false => lid.x + lid.w <= board.x,
        };
        assert!(clear, "{p:?}: the front {lid:?} rests over the board {board:?}");
        assert!(
            board.x >= 0.0 && board.x + board.w <= canvas.w && lid.x >= 0.0,
            "{p:?}: off the screen"
        );
    }
}

/// Every board's sockets lie on the board as it rests.
#[test]
fn the_sockets_rest_on_the_board() {
    let canvas = Canvas::FRAMED;
    for p in [
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
        Platform::NeoGeo,
    ] {
        let board = board_opening(canvas, p, shelf_of(canvas, p), 1.0);
        let s = console_seats(p).unwrap();
        let zoom = s.zoom(board);
        for u in s.socket_u {
            let (x, y) = s.at(board, u, s.socket_v);
            let (w, h) = (s.socket_size.0 * zoom, s.socket_size.1 * zoom);
            assert!(
                x >= board.x && y >= board.y && x + w <= board.x + board.w && y + h <= board.y + board.h,
                "{p:?}: a socket at {x},{y} lies off the board {board:?}"
            );
        }
    }
}

/// The core picker's frame of a cart opening, the lid drawn flat. A render generator only: it
/// redraws the picker's layers by hand.
fn opening(p: Platform, progress: f32) -> Vec<u8> {
    let canvas = Canvas::FRAMED;
    let c = cart(p);
    let mut r = Raster::new();
    let tex = |r: &mut Raster, f: slot_ui::CartFace| r.tex(f.w, f.h, f.rgba);
    let at = |p: Placed, tex| Draw::Tex {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
        tex,
        alpha: 1.0,
    };
    let (board, lid, interior, s) = match p {
        Platform::Gb => {
            let shell = Some(GbShell::Notched);
            let shelf = shelf_cart_shaped(canvas, shell, (OUT_W - 312) as f32 / 2.0, 1.0);
            let board = board_from_shaped(canvas, shell, shelf, progress);
            let (lid, _) = lid_from_shaped(canvas, shell, shelf, progress);
            (board, lid, cart_interior(&c), seats(shell))
        }
        _ => {
            let shelf = shelf_of(canvas, p);
            let board = board_opening(canvas, p, shelf, progress);
            let (lid, _) = lid_opening(canvas, p, shelf, progress);
            (board, lid, board_interior(&c), console_seats(p).unwrap())
        }
    };
    let (interior, pcb, face) = (
        tex(&mut r, interior),
        tex(&mut r, board_face(&c)),
        tex(&mut r, cart_face(&c)),
    );
    let mut list = vec![at(board, interior), at(board, pcb)];
    let [a, b] = Core::pair(p);
    let zoom = s.zoom(board);
    let places = match a == b {
        true => vec![(s.socket_u[0] + s.socket_u[1]) / 2.0],
        false => s.socket_u.to_vec(),
    };
    for (i, u) in places.iter().enumerate() {
        let (x, y) = s.at(board, *u, s.socket_v);
        let socket = tex(&mut r, socket_face([a, b][i]));
        let (w, h) = (s.socket_size.0 * zoom, s.socket_size.1 * zoom);
        list.push(at(Placed { x, y, w, h }, socket));
    }
    let chip = tex(&mut r, chip_face(Some(a)));
    let du = s.chip_u[0] - s.socket_u[0];
    let (x, y) = s.at(board, places[0] + du, s.chip_v);
    let (w, h) = (s.chip_size.0 * zoom, s.chip_size.1 * zoom);
    list.push(at(Placed { x, y, w, h }, chip));
    list.push(at(lid, face));
    r.draw(&list);
    r.rgba8()
}

#[test]
fn the_cart_opening_frames_render() {
    for (p, name) in [
        (Platform::Gb, "gb"),
        (Platform::Nes, "nes"),
        (Platform::Snes, "snes"),
        (Platform::Md, "md"),
        (Platform::NeoGeo, "neogeo"),
        (Platform::Dc, "dc"),
    ] {
        for (step, t) in [("0-shut", 0.0), ("1-half", 0.5), ("2-open", 1.0)] {
            write_png(&opening(p, t), &format!("open-{name}-{step}"));
        }
    }
}
