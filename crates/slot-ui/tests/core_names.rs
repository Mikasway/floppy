//! The pixel style's core names: whole, hard-edged and inside the part they are printed on, on
//! every board that has sockets.

use slot_store::{Core, Platform};
use slot_ui::{console_seats, core_name_face, seats, CorePart, GbShell, CARD_SEATS};

#[test]
fn every_core_is_named_inside_its_part_in_hard_squares() {
    let consoles = [
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::NeoGeo,
        Platform::Ps1,
        Platform::Psp,
    ];
    let mut boards = vec![(seats(None), false), (CARD_SEATS, false)];
    boards.push((seats(Some(GbShell::Notched)), true));
    boards.extend(consoles.into_iter().filter_map(console_seats).map(|s| (s, false)));
    for (at, (board, turned)) in boards.iter().enumerate() {
        for core in Core::ALL {
            for part in [CorePart::Socket, CorePart::Chip] {
                for zoom in [0.84, 1.0] {
                    let f = core_name_face(core.text(), board, zoom, part, *turned);
                    let what = format!("board {at}, {}, {part:?} at {zoom}", core.text());
                    let inked = |x: u32, y: u32| f.rgba[((y * f.w + x) * 4 + 3) as usize];
                    let mut ink = Vec::new();
                    for (x, y) in (0..f.h).flat_map(|y| (0..f.w).map(move |x| (x, y))) {
                        match inked(x, y) {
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
}

/// A name cut short would no longer say which core it is.
#[test]
fn no_core_name_is_cut_on_the_smallest_socket() {
    let mut drawn = std::collections::HashSet::new();
    let mut named = std::collections::HashSet::new();
    let board = seats(None);
    for core in Core::ALL {
        let f = core_name_face(core.text(), &board, 1.0, CorePart::Socket, false);
        drawn.insert(f.rgba.clone());
        named.insert(core.text());
        let dots = core_name_face(&format!("{}\u{2026}", core.text()), &board, 1.0, CorePart::Socket, false);
        assert!(f.rgba != dots.rgba, "{} is cut", core.text());
    }
    assert_eq!(drawn.len(), named.len());
}
