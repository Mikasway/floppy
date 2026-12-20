use slot_store::{Cart, Core, Platform};
use slot_ui::{
    board_at, board_face, board_in, chip_face, chip_shadow_face, console_rom, console_seats,
    lid_at, lift_of, on_board, padded, rom_marking, rom_marking_face, shelf_cart, slide_of,
    socket_face, Canvas, CartFace, Placed, BOARD_H, BOARD_W, CART_H, CART_W, CHIP_H, CHIP_W,
    LID_TURN, ROM_H, ROM_W, ROM_X, ROM_Y, SHADOW_H, SHADOW_W, SLIDE_SHARE, SLIDE_UP, SOCKET_H,
    SOCKET_W, TURN_PAD,
};

/// `n` bitmap pixels on a core socket's or chip's face, drawn 1.5 times its bitmap's size.
fn big(n: u32) -> u32 {
    (n as f32 * 1.5).round() as u32
}

fn cart(stem: &str, code: &str) -> Cart {
    Cart {
        platform: Platform::Gba,
        stem: stem.into(),
        rom: format!("Games/GBA/{stem}.gba").into(),
        label: None,
        code: code.into(),
        shell: None,
        title: stem.to_uppercase(),
        tags: Vec::new(),
    }
}

fn rgb(face: &CartFace, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * face.w + x) * 4) as usize;
    [face.rgba[i], face.rgba[i + 1], face.rgba[i + 2]]
}

const EMERALD: &str = "Pokemon - Emerald Version (USA, Europe)";

#[test]
fn the_marking_is_the_title_stacked() {
    assert_eq!(rom_marking(EMERALD), ["POKEMON", "EMERALD", "VERSION"]);
}

#[test]
fn a_long_title_folds_its_tail_into_the_third_line() {
    assert_eq!(
        rom_marking("Advance Wars 2 - Black Hole Rising"),
        ["ADVANCE", "WARS 2", "BLACK HOLE RISING"]
    );
}

#[test]
fn bracketed_tags_never_reach_the_chip() {
    assert_eq!(
        rom_marking("Pokemon - LeafGreen Version (USA, Europe) (Rev 1)"),
        ["POKEMON", "LEAFGREEN", "VERSION"]
    );
    assert_eq!(rom_marking("Metroid Fusion"), ["METROID", "FUSION"]);
}

#[test]
fn the_marking_is_drawn_and_stays_on_the_chip() {
    for stem in [
        EMERALD,
        "Metroid Fusion",
        "Advance Wars 2 - Black Hole Rising",
        "Pokemon - LeafGreen Version (USA, Europe) (Rev 1)",
    ] {
        let face = rom_marking_face(stem);
        assert_eq!((face.w, face.h), (ROM_W, ROM_H));
        let alpha = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize];
        assert!(
            (0..face.h).any(|y| (0..face.w).any(|x| alpha(x, y) > 128)),
            "{stem} left no marking"
        );
        for y in 0..face.h {
            assert_eq!(alpha(0, y), 0, "{stem} ran off the left of the chip");
            assert_eq!(
                alpha(face.w - 1, y),
                0,
                "{stem} ran off the right of the chip"
            );
        }
    }
}

#[test]
fn the_board_bitmap_is_shared_outside_the_rom_window() {
    let emerald = board_face(&cart(EMERALD, "BPEE"));
    let other = board_face(&cart("Homebrew", ""));
    for y in 0..emerald.h {
        for x in 0..emerald.w {
            let in_window =
                (ROM_X..ROM_X + ROM_W).contains(&x) && (ROM_Y..ROM_Y + ROM_H).contains(&y);
            if in_window {
                continue;
            }
            assert_eq!(
                rgb(&emerald, x, y),
                rgb(&other, x, y),
                "the shell bitmap changed at {x},{y}"
            );
        }
    }
    assert_ne!(emerald.rgba, other.rgba, "the rom title was not printed");
}

#[test]
fn the_board_is_the_size_it_is_shown_at() {
    let face = board_face(&cart(EMERALD, "BPEE"));
    assert_eq!((face.w, face.h), (BOARD_W, BOARD_H));
    assert_eq!((BOARD_W, BOARD_H), (CART_W, CART_H));
}

#[test]
fn the_board_itself_is_drawn() {
    let face = board_face(&cart(EMERALD, "BPEE"));
    assert!(
        alpha(&face, BOARD_W / 2, BOARD_H / 2) > 200,
        "the circuit-board bitmap is empty"
    );
}

fn alpha(face: &CartFace, x: u32, y: u32) -> u8 {
    face.rgba[((y * face.w + x) * 4 + 3) as usize]
}

#[test]
fn the_open_cart_starts_as_the_shelf_cart_and_lands_where_the_mockup_has_it() {
    assert_eq!(
        shelf_cart(Canvas::FRAMED),
        Placed {
            x: 180.0,
            y: 134.0,
            w: 360.0,
            h: 212.0
        }
    );
    assert_eq!(
        board_at(Canvas::FRAMED, 0.0),
        board_in(shelf_cart(Canvas::FRAMED))
    );
    assert_eq!(
        board_at(Canvas::FRAMED, 0.0).x,
        board_at(Canvas::FRAMED, 1.0).x,
        "the board slid sideways while it opened"
    );
    assert_eq!(
        board_at(Canvas::FRAMED, 1.0),
        Placed {
            x: 180.0,
            y: 150.0,
            w: CART_W as f32,
            h: CART_H as f32,
        }
    );
    assert_eq!(
        board_at(Canvas::FRAMED, 1.7),
        board_at(Canvas::FRAMED, 1.0),
        "an overshoot kept growing"
    );
}

#[test]
fn the_lid_leaves_level_and_rests_turned() {
    assert_eq!(
        lid_at(Canvas::FRAMED, 0.0),
        (shelf_cart(Canvas::FRAMED), 0.0)
    );
    let (rest, turn) = lid_at(Canvas::FRAMED, 1.0);
    assert_eq!((rest.x, rest.w), (288.0, 144.0));
    assert!(
        (rest.h - 144.0 * CART_H as f32 / CART_W as f32).abs() < 1e-3,
        "the lid is squashed on landing: {rest:?}"
    );
    assert!(
        (rest.y + rest.h / 2.0 - 70.5).abs() < 1e-3,
        "the lid moved: {rest:?}"
    );
    assert_eq!(turn, LID_TURN);
    assert!(
        (LID_TURN.to_degrees() + 5.0).abs() < 1e-4,
        "{}",
        LID_TURN.to_degrees()
    );
}

#[test]
fn the_beats_split_one_progress() {
    assert_eq!((slide_of(0.0), lift_of(0.0)), (0.0, 0.0));
    assert_eq!((slide_of(SLIDE_SHARE), lift_of(SLIDE_SHARE)), (1.0, 0.0));
    assert_eq!((slide_of(1.0), lift_of(1.0)), (1.0, 1.0));
    assert!((slide_of(SLIDE_SHARE / 2.0) - 0.5).abs() < 1e-5);
}

#[test]
fn the_back_half_stays_on_the_shelf_while_the_front_slides() {
    for p in [0.0, 0.1, 0.25, SLIDE_SHARE] {
        assert_eq!(
            board_at(Canvas::FRAMED, p),
            board_in(shelf_cart(Canvas::FRAMED)),
            "the back moved at progress {p}"
        );
    }
}

#[test]
fn the_lid_keeps_its_proportions_all_the_way_open() {
    let lid_ratio = CART_W as f32 / CART_H as f32;
    for i in 0..=20 {
        let p = i as f32 / 20.0;
        let (l, _) = lid_at(Canvas::FRAMED, p);
        assert!(
            (l.w / l.h - lid_ratio).abs() < 0.01,
            "the lid is stretched at progress {p}: {l:?}"
        );
    }
}

#[test]
fn the_board_fills_the_cart_so_opening_does_not_squash_it() {
    let cart = shelf_cart(Canvas::FRAMED);
    let board = board_in(cart);
    assert_eq!(
        board, cart,
        "the back half is shorter than the lid: {board:?}"
    );
    assert_eq!(board_at(Canvas::FRAMED, 0.0), cart);
    assert!(
        board_at(Canvas::FRAMED, 1.0).h <= cart.h,
        "the resting board grew taller than the cart"
    );
}

#[test]
fn the_front_slides_up_a_third_before_it_lifts() {
    assert_eq!(SLIDE_UP, CART_H as f32 / 3.0);
    let shelf = shelf_cart(Canvas::FRAMED);
    let (slid, turn) = lid_at(Canvas::FRAMED, SLIDE_SHARE);
    assert_eq!(
        slid,
        Placed {
            y: shelf.y - SLIDE_UP,
            ..shelf
        }
    );
    assert_eq!(turn, 0.0);
    let (half, turn) = lid_at(Canvas::FRAMED, SLIDE_SHARE / 2.0);
    assert!(half.y < shelf.y && half.y > slid.y && turn == 0.0 && half.w == shelf.w);
}

#[test]
fn the_lift_starts_where_the_slide_ends() {
    let (slid, _) = lid_at(Canvas::FRAMED, SLIDE_SHARE);
    let (next, _) = lid_at(Canvas::FRAMED, SLIDE_SHARE + 0.001);
    assert!((next.y - slid.y).abs() < 0.5 && (next.w - slid.w).abs() < 0.5);
}

#[test]
fn board_units_land_on_the_panel_at_one_and_a_half_times() {
    let board = board_at(Canvas::FRAMED, 1.0);
    assert_eq!(on_board(board, 0.0, 0.0), (180.0, 150.0));
    assert_eq!(on_board(board, 240.0, 135.0), (540.0, 362.0));
}

#[test]
fn a_socket_names_its_core_and_stays_open_in_the_middle() {
    for core in Core::ALL {
        let face = socket_face(core);
        assert_eq!((face.w, face.h), (big(SOCKET_W), big(SOCKET_H)));
    }
    assert_ne!(
        socket_face(Core::Mgba).rgba,
        socket_face(Core::Gpsp).rgba,
        "both sockets wear the same name"
    );
    let open = socket_face(Core::Mgba)
        .rgba
        .chunks_exact(4)
        .any(|p| p[3] == 0);
    assert!(open, "the socket bitmap has no opening");
}

#[test]
fn the_chip_is_padded_clear_on_every_side() {
    for core in [None, Some(Core::Mgba), Some(Core::Gpsp)] {
        let face = chip_face(core);
        assert_eq!(
            (face.w, face.h),
            (
                big(CHIP_W) + 2 * big(TURN_PAD),
                big(CHIP_H) + 2 * big(TURN_PAD)
            )
        );
        for y in 0..face.h {
            for x in 0..face.w {
                let pad = big(TURN_PAD);
                let ring = x < pad || y < pad || x >= face.w - pad || y >= face.h - pad;
                if ring {
                    assert_eq!(alpha(&face, x, y), 0, "{core:?} is not clear at {x},{y}");
                }
            }
        }
    }
}

#[test]
fn a_seated_chip_wears_its_name_and_a_flying_one_is_blank() {
    let differs = |a: &CartFace, b: &CartFace| {
        a.rgba
            .chunks_exact(4)
            .zip(b.rgba.chunks_exact(4))
            .filter(|(p, q)| p[..3] != q[..3])
            .count()
    };
    let blank = chip_face(None);
    assert!(
        differs(&chip_face(Some(Core::Mgba)), &blank) > 20,
        "mGBA left no name"
    );
    assert_ne!(
        chip_face(Some(Core::Mgba)).rgba,
        chip_face(Some(Core::Gpsp)).rgba,
        "both cores wear the same mark"
    );
}

#[test]
fn padding_moves_nothing() {
    let face = chip_face(Some(Core::Gpsp));
    let more = padded(&face, 3);
    assert_eq!((more.w, more.h), (face.w + 6, face.h + 6));
    for (x, y) in [(0, 0), (10, 7), (face.w - 1, face.h - 1)] {
        let a = ((y * face.w + x) * 4) as usize;
        let b = (((y + 3) * more.w + x + 3) * 4) as usize;
        assert_eq!(face.rgba[a..a + 4], more.rgba[b..b + 4]);
    }
}

#[test]
fn the_shadow_is_darkest_in_the_middle_and_gone_at_the_corners() {
    let s = chip_shadow_face();
    assert_eq!((s.w, s.h), (SHADOW_W, SHADOW_H));
    assert!(alpha(&s, SHADOW_W / 2, SHADOW_H / 2) > alpha(&s, SHADOW_W / 8, SHADOW_H / 2));
    assert_eq!(alpha(&s, 0, 0), 0);
}

#[test]
fn the_seated_chips_name_is_antialiased_against_the_body() {
    let red = |face: &CartFace, x: u32, y: u32| face.rgba[((y * face.w + x) * 4) as usize];
    for core in [Core::Mgba, Core::Gpsp] {
        let named = chip_face(Some(core));
        let blank = chip_face(None);
        let soft = (0..named.h)
            .flat_map(|y| (0..named.w).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                alpha(&named, x, y) == 255
                    && red(&named, x, y) != red(&blank, x, y)
                    && (0x40..0xc0).contains(&red(&named, x, y))
            })
            .count();
        assert!(
            soft > 5,
            "{core:?}'s name has only {soft} antialiased pixels"
        );
    }
}

#[test]
fn a_versioned_chip_and_socket_keep_their_lowercase_v() {
    let chip = slot_ui::chip_face_text("v1.12.0");
    assert_eq!(
        (chip.w, chip.h),
        (
            big(CHIP_W) + 2 * big(TURN_PAD),
            big(CHIP_H) + 2 * big(TURN_PAD)
        )
    );
    assert_ne!(
        chip.rgba,
        slot_ui::chip_face_text("V1.12.0").rgba,
        "the chip's v was capitalised"
    );
    assert_ne!(
        chip.rgba,
        chip_face(None).rgba,
        "the chip carries no version"
    );
    let socket = slot_ui::socket_face_text("v1.10.0");
    assert_eq!((socket.w, socket.h), (big(SOCKET_W), big(SOCKET_H)));
    assert_ne!(
        socket.rgba,
        slot_ui::socket_face_text("V1.10.0").rgba,
        "the socket's v was capitalised"
    );
}

#[test]
fn the_bare_board_is_the_board_art_unmarked() {
    let bare = slot_ui::bare_board_face();
    assert_eq!((bare.w, bare.h), (BOARD_W, BOARD_H));
    let i = (((ROM_Y + ROM_H / 2) * BOARD_W + ROM_X + ROM_W / 2) * 4) as usize;
    assert!(bare.rgba[i] < 60, "the ROM chip is not its own dark art");
}

#[test]
fn the_floppy_update_mark_has_a_transparent_background_and_horizontal_layout() {
    let cart = slot_ui::update_cart_face();
    assert_eq!((cart.w, cart.h), (360, 212));
    let alpha = |x, y| cart.rgba[((y * cart.w + x) * 4 + 3) as usize];
    for (x, y) in [(0, 0), (20, 100), (359, 211), (149, 106)] {
        assert_eq!(alpha(x, y), 0);
    }
    let opaque = |x0, x1| {
        (x0..x1).flat_map(|x| (74..138).map(move |y| (x, y)))
            .filter(|&(x, y)| alpha(x, y) == 255).count()
    };
    assert!(opaque(77, 142) > 2500, "missing disquette on the left");
    assert!(opaque(157, 282) > 500, "missing wordmark on the right");
}

#[test]
fn the_baseos_cart_is_black_with_a_white_wordmark() {
    let cart = slot_ui::baseos_cart_face();
    assert_eq!((cart.w, cart.h), (360, 212));
    let [r, g, b] = rgb(&cart, 20, 100);
    assert!(
        r < 60 && g < 60 && b < 60,
        "the shell is not black: {r},{g},{b}"
    );
    let white = (60..300)
        .flat_map(|x| (60..190).map(move |y| (x, y)))
        .filter(|&(x, y)| rgb(&cart, x, y).iter().all(|&c| c > 220))
        .count();
    assert!(white > 100, "no white wordmark: {white}");
}

#[test]
fn a_game_boy_cart_shows_its_own_board() {
    let gb = Cart {
        platform: Platform::Gb,
        rom: "Games/GB/Tetris.gb".into(),
        ..cart("Tetris", "")
    };
    let face = board_face(&gb);
    let backing = slot_ui::cart_backing(slot_ui::gb_shell_of(&gb));
    assert_eq!((face.w, face.h), (slot_ui::GB_CART_W, slot_ui::GB_CART_H));
    let at = |f: &slot_ui::CartFace, x: u32, y: u32| {
        let i = ((y * f.w + x) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    };
    let navy = |p: [u8; 3]| p[2] > p[1] && p[0] < 45;
    for (x, y) in [(100, 215), (218, 210)] {
        assert!(
            navy(at(&backing, x, y)),
            "the pak board lost its chip at {x},{y}"
        );
        assert!(
            !navy(at(&face, x, y)),
            "a printed chip still fills the socket at {x},{y}"
        );
    }
    assert_eq!(
        at(&face, 140, 60),
        at(&backing, 140, 60),
        "the pak opened on another board"
    );
}

#[test]
fn a_gba_cart_keeps_the_gba_picker_geometry() {
    let canvas = Canvas { w: 720.0, h: 480.0 };
    let shelf = shelf_cart(canvas);
    for p in [0.0, 0.3, 0.7, 1.0] {
        assert_eq!(
            slot_ui::board_from_shaped(canvas, None, shelf, p),
            slot_ui::board_from(canvas, shelf, p)
        );
        assert_eq!(
            slot_ui::lid_from_shaped(canvas, None, shelf, p),
            slot_ui::lid_from(canvas, shelf, p)
        );
    }
    // Its two sockets 1.13 times the GBA board's, side by side on the board, clear of each other.
    let s = slot_ui::seats(None);
    let g = slot_ui::GBA_SEATS;
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(near(s.scale, 1.13));
    assert!(
        near(s.socket_size.0, g.socket_size.0 * 1.13)
            && near(s.socket_size.1, g.socket_size.1 * 1.13)
    );
    assert!(near(s.chip_size.0, g.chip_size.0 * 1.13) && near(s.chip_size.1, g.chip_size.1 * 1.13));
    let board = Placed {
        x: 0.0,
        y: 0.0,
        w: BOARD_W as f32,
        h: BOARD_H as f32,
    };
    let (x0, y) = s.at(board, s.socket_u[0], s.socket_v);
    let (x1, _) = s.at(board, s.socket_u[1], s.socket_v);
    let (w, h) = s.socket_size;
    assert!(x0 >= 0.0 && x0 + w <= x1, "the sockets overlap");
    assert!(
        x1 + w <= board.w && y >= 0.0 && y + h <= board.h,
        "a socket leaves the board"
    );
}

/// The GBA board's sockets leave its PCB's parts in sight: R5 (its label and its pads) whole, and
/// the QFP right of it (its pin row whole, its body all but its foot), as `assets/board.png` draws
/// them: R5 over x 189..203, y 68..90, the QFP's outline over x 265..322, y 55..97.
#[test]
fn the_gba_sockets_leave_r5_and_the_qfp_in_sight() {
    let s = slot_ui::seats(None);
    let board = Placed {
        x: 0.0,
        y: 0.0,
        w: BOARD_W as f32,
        h: BOARD_H as f32,
    };
    let overlap = |a: [f32; 4], b: [f32; 4]| {
        let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
        let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
        w * h
    };
    // R5 with the one pixel of board to leave clear under it.
    let r5 = [189.0, 68.0, 203.0, 91.0];
    let qfp = [265.0, 55.0, 322.0, 97.0];
    let pins = [265.0, 55.0, 322.0, 64.0];
    let qfp_area = (qfp[2] - qfp[0]) * (qfp[3] - qfp[1]);
    for place in 0..2 {
        let (x, y) = s.at(board, s.socket_u[place], s.socket_v);
        let (w, h) = s.socket_size;
        let socket = [x, y, x + w, y + h];
        assert!(
            socket[0] >= 0.0
                && socket[1] >= 0.0
                && socket[2] <= BOARD_W as f32
                && socket[3] <= BOARD_H as f32,
            "socket {place} leaves the board: {socket:?}"
        );
        assert_eq!(
            overlap(socket, r5),
            0.0,
            "socket {place} is not a pixel clear of R5: {socket:?}"
        );
        assert_eq!(
            overlap(socket, pins),
            0.0,
            "socket {place} covers the QFP's pins: {socket:?}"
        );
        assert!(
            overlap(socket, qfp) <= qfp_area * 0.1,
            "socket {place} hides the QFP: {socket:?}"
        );
    }
}

#[test]
fn every_console_opens_on_its_own_board_with_the_title_chip_and_sockets_on_it() {
    let gba = board_face(&cart(EMERALD, "BPEE"));
    let on = |platform| {
        board_face(&Cart {
            platform,
            ..cart(EMERALD, "")
        })
    };
    let own = [
        Platform::Ps1,
        Platform::Psp,
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
        Platform::NeoGeo,
    ];
    let faces: Vec<CartFace> = own.iter().map(|p| on(*p)).collect();
    for (p, face) in own.iter().zip(&faces) {
        assert_ne!(face.rgba, gba.rgba, "{p:?} opened on the GBA's board");
        assert_eq!((face.w, face.h), slot_ui::board_size(*p));
        let canvas = Placed {
            x: 0.0,
            y: 0.0,
            w: face.w as f32,
            h: face.h as f32,
        };
        // The title chip is dark for the light marking, the sockets' spots are the board.
        let (x, y, w, h) = console_rom(*p).unwrap_or((ROM_X, ROM_Y, ROM_W, ROM_H));
        for (cx, cy) in [(x + 4, y + h - 4), (x + w - 4, y + 4)] {
            let [r, g, b] = rgb(face, cx, cy);
            assert!(
                r < 60 && g < 60 && b < 60,
                "{p:?}: the title chip is not dark"
            );
        }
        // One emulator sits between the two sockets' places.
        let seats = console_seats(*p).unwrap_or(slot_ui::seats(None));
        let [a, b] = Core::pair(*p);
        let places = match a == b {
            true => vec![(seats.socket_u[0] + seats.socket_u[1]) / 2.0],
            false => seats.socket_u.to_vec(),
        };
        for u in places {
            let (sx, sy) = seats.at(canvas, u, seats.socket_v);
            let (sw, sh) = seats.socket_size;
            for (dx, dy) in [
                (2.0, 2.0),
                (sw - 2.0, 2.0),
                (2.0, sh - 2.0),
                (sw - 2.0, sh - 2.0),
            ] {
                let (cx, cy) = ((sx + dx) as u32, (sy + dy) as u32);
                assert!(
                    alpha(face, cx, cy) > 200,
                    "{p:?}: no board under a core socket at {cx},{cy}"
                );
            }
        }
    }
    for (i, a) in faces.iter().enumerate() {
        for b in &faces[i + 1..] {
            assert_ne!(a.rgba, b.rgba, "two consoles share a board");
        }
    }
    assert_eq!(
        on(Platform::Gbav).rgba,
        gba.rgba,
        "a GBA cart left the GBA's board"
    );
}

/// A home cart's board is small in its shell, as a real one is: the Mega Drive's about four
/// fifths of the shell wide and three fifths high, the Super Nintendo's under three quarters wide
/// and about half high, the NES's nearly the shell's width and two fifths of its height, all low
/// in it, the shell showing above them. The NES's is drawn upright, at its cart's shape. The Neo Geo's
/// one big board fills its shell, as the GBA's does.
#[test]
fn a_home_cart_board_lies_low_in_a_shell_far_bigger_than_it() {
    let on = |platform| Cart {
        platform,
        ..cart(EMERALD, "")
    };
    let drawn = |f: &CartFace| {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..f.h {
            for x in 0..f.w {
                if alpha(f, x, y) > 32 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        (x0, y0, x1, y1)
    };
    // Platform, board width and height over the shell's, in per cent: (min, max) each.
    for (p, wide, high) in [
        (Platform::Md, (75, 85), (55, 65)),
        (Platform::Snes, (65, 77), (45, 55)),
        (Platform::Nes, (78, 92), (36, 46)),
        (Platform::NeoGeo, (88, 100), (85, 100)),
    ] {
        let c = on(p);
        let (sx0, sy0, sx1, sy1) = drawn(&slot_ui::board_interior(&c));
        let (bx0, by0, bx1, by1) = drawn(&board_face(&c));
        let w = 100 * (bx1 - bx0) / (sx1 - sx0);
        let h = 100 * (by1 - by0) / (sy1 - sy0);
        assert!(
            (wide.0..=wide.1).contains(&w),
            "{p:?}: the board is {w}% of the shell wide"
        );
        assert!(
            (high.0..=high.1).contains(&h),
            "{p:?}: the board is {h}% of the shell high"
        );
        assert!(
            by1 >= sy1 - sy1 / 12,
            "{p:?}: the board does not lie at the shell's foot"
        );
        let cx = (bx0 + bx1) / 2;
        assert!(
            cx.abs_diff((sx0 + sx1) / 2) < 8,
            "{p:?}: the board is not centred"
        );
    }
    assert_eq!(
        slot_ui::board_size(Platform::Nes),
        slot_ui::cart_box(Platform::Nes),
        "the NES board is not drawn at its cart's upright shape"
    );
}

#[test]
fn every_console_board_lies_in_its_shell_or_its_housing_shown_round_it() {
    let on = |platform| Cart {
        platform,
        ..cart(EMERALD, "")
    };
    for p in [
        Platform::Ps1,
        Platform::Psp,
        Platform::Nes,
        Platform::Snes,
        Platform::Md,
        Platform::Sms,
        Platform::Gg,
    ] {
        let under = slot_ui::board_interior(&on(p));
        let board = board_face(&on(p));
        assert_eq!((under.w, under.h), slot_ui::board_size(p));
        // Left of the board, halfway down: solid plastic with no board over it.
        let shown =
            (0..30).filter(|x| alpha(&under, *x, 106) == 255 && alpha(&board, *x, 106) == 0);
        assert!(shown.count() >= 4, "{p:?}: nothing shows round the board");
    }
    // A cart's shell takes the cart's colour: the NES's grey, the Mega Drive's black.
    let lum = |f: &CartFace| rgb(f, 16, 106).iter().map(|c| u32::from(*c)).sum::<u32>();
    let (nes, md) = (
        slot_ui::board_interior(&on(Platform::Nes)),
        slot_ui::board_interior(&on(Platform::Md)),
    );
    assert!(
        lum(&nes) > lum(&md) + 150,
        "the NES and Mega Drive shells look alike"
    );
    let gba = cart(EMERALD, "BPEE");
    assert_eq!(
        slot_ui::board_interior(&gba).rgba,
        slot_ui::cart_interior(&gba).rgba,
        "a GBA cart left its own back shell"
    );
}
