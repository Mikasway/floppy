//! The pixel style's core names: whole, hard-edged and inside the part they are printed on, on
//! every board that has sockets.

use std::collections::HashSet;

use slot_store::{Core, Platform};
use slot_ui::{
    board_at, board_from_shaped, board_opening, console_seats, core_name_face, seats, shelf_cart, Canvas, CorePart,
    GbShell, Seats, CARD_SEATS,
};

const CONSOLES: [Platform; 10] = [
    Platform::Nes,
    Platform::Snes,
    Platform::Md,
    Platform::Sms,
    Platform::Gg,
    Platform::NeoGeo,
    Platform::Ps1,
    Platform::Dc,
    Platform::Psp,
    Platform::Gba,
];

/// Every board with its sockets, how big it is shown on each screen, and whether it is turned.
fn boards() -> Vec<(String, Seats, f32, bool)> {
    let mut out = Vec::new();
    for w in [640.0, 720.0] {
        let canvas = Canvas { w, h: 480.0 };
        for platform in CONSOLES {
            let shelf = shelf_cart(canvas);
            let (s, at) = match console_seats(platform) {
                Some(s) => (s, board_opening(canvas, platform, shelf, 1.0)),
                None => (seats(None), board_at(canvas, 1.0)),
            };
            out.push((format!("{platform:?} at {w}"), s, s.zoom(at), false));
        }
        for shell in [GbShell::Notched, GbShell::Rounded] {
            let s = seats(Some(shell));
            let at = board_from_shaped(canvas, Some(shell), shelf_cart(canvas), 1.0);
            out.push((format!("{shell:?} at {w}"), s, s.zoom(at), true));
        }
        out.push((format!("card at {w}"), CARD_SEATS, CARD_SEATS.zoom(board_at(canvas, 1.0)), false));
    }
    out
}

#[test]
fn every_core_is_named_inside_its_part_in_hard_squares() {
    for (board, seats, zoom, turned) in boards() {
        for core in Core::ALL {
            for part in [CorePart::Socket, CorePart::Chip] {
                let f = core_name_face(core.text(), &seats, zoom, part, turned);
                let what = format!("{board}, {}, {part:?} at {zoom}", core.text());
                let mut ink = Vec::new();
                for (x, y) in (0..f.h).flat_map(|y| (0..f.w).map(move |x| (x, y))) {
                    match f.rgba[((y * f.w + x) * 4 + 3) as usize] {
                        0 => {}
                        255 => ink.push((x, y)),
                        a => panic!("{what}: a pixel at {a}"),
                    }
                }
                assert!(!ink.is_empty(), "{what}: no name");
                for (x, y) in ink {
                    let inside = x > 0 && y > 0 && x + 1 < f.w && y + 1 < f.h;
                    assert!(inside, "{what}: runs off the part at {x},{y}");
                }
            }
        }
    }
}

/// A name cut short would no longer say which core it is.
#[test]
fn no_core_name_is_cut_on_any_board() {
    for (board, seats, zoom, turned) in boards() {
        for part in [CorePart::Socket, CorePart::Chip] {
            let face = |name: &str| core_name_face(name, &seats, zoom, part, turned).rgba;
            let named: HashSet<_> = Core::ALL.into_iter().map(|c| c.text()).collect();
            let drawn: HashSet<_> = named.iter().map(|n| face(n)).collect();
            assert_eq!(drawn.len(), named.len(), "{board}, {part:?}: two cores read the same");
            for name in named {
                let dots = face(&format!("{name}\u{2026}"));
                assert!(face(name) != dots, "{board}, {part:?}: {name} is cut");
            }
        }
    }
}
