use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, edge, foot_y, housing, icon_box, opening, recess, seated_box, Canvas, Draw, Shelf,
    SlotChrome, TexId, ALERT_PX, CART_H, CART_W, GB_LABEL_H, GB_LABEL_Y, LABEL_H, LABEL_Y, MOUTH_H,
    OUT_H, OUT_W,
};

const CENTRED: f32 = (OUT_W - CART_W) as f32 / 2.0;

fn centred(c: &Cart) -> f32 {
    (OUT_W - cart_box(c.platform).0) as f32 / 2.0
}

fn cart() -> Cart {
    Cart {
        platform: Platform::Gba,
        stem: "Emerald".into(),
        rom: "Games/GBA/Emerald.gba".into(),
        label: None,
        code: String::new(),
        shell: None,
        title: "POKEMON EMER".into(),
        tags: Vec::new(),
    }
}

fn pak() -> Cart {
    Cart {
        platform: Platform::Gb,
        stem: "Tetris".into(),
        rom: "Games/GB/Tetris.gb".into(),
        label: None,
        code: String::new(),
        shell: None,
        title: "TETRIS".into(),
        tags: Vec::new(),
    }
}

fn both() -> [(&'static str, Cart); 2] {
    [("the GBA cart", cart()), ("the Game Boy pak", pak())]
}

fn label_band(c: &Cart) -> (f32, f32) {
    let (y, h) = match c.platform {
        Platform::Gba | Platform::Gbav => (LABEL_Y as f32, LABEL_H as f32),
        #[cfg(feature = "nds")]
        Platform::Nds => (slot_ui::DS_LABEL_Y as f32, slot_ui::DS_LABEL_H as f32),
        Platform::Gb | Platform::Gbc => (GB_LABEL_Y as f32, GB_LABEL_H as f32),
        Platform::Ps1 | Platform::Dc => (0.0, slot_ui::DISC_H as f32),
        Platform::Nes | Platform::Snes | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port => {
            let (_, (_, y, _, h)) = slot_ui::label_geometry(c);
            (y as f32, h as f32)
        }
        Platform::Psp => (slot_ui::UMD_LABEL_Y as f32, slot_ui::UMD_LABEL_H as f32),
    };
    let k = seated_box(c.platform).1 as f32 / cart_box(c.platform).1 as f32;
    (y * k, h * k)
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct Quad {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn quad(d: &Draw) -> Quad {
    match *d {
        Draw::Rect { x, y, w, h, .. }
        | Draw::Tex { x, y, w, h, .. }
        | Draw::Part { x, y, w, h, .. }
        | Draw::Turned { x, y, w, h, .. } => Quad { x, y, w, h },
        Draw::Game | Draw::Shot { .. } | Draw::Capture | Draw::Quad { .. } | Draw::Paper { .. } => {
            Quad {
                x: 0.0,
                y: 0.0,
                w: OUT_W as f32,
                h: OUT_H as f32,
            }
        }
    }
}

fn is_cart(d: &Draw) -> bool {
    let cover = matches!(*d, Draw::Rect { colour, .. } if colour == [0.0, 0.0, 0.0, 1.0]);
    !(is_mouth(d) || is_lip(d) || is_housing(d) || tinted(d, recess()) || cover)
        && quad(d).w < OUT_W as f32
}

fn is_game_layer(d: &Draw) -> bool {
    matches!(d, Draw::Game)
}

fn is_lip(d: &Draw) -> bool {
    tinted(d, edge())
}

fn tinted(d: &Draw, c: [f32; 4]) -> bool {
    match *d {
        Draw::Rect { colour, .. } => (0..3).all(|i| (colour[i] - c[i]).abs() < 0.001),
        _ => false,
    }
}

fn is_mouth(d: &Draw) -> bool {
    tinted(d, opening())
}

fn is_housing(d: &Draw) -> bool {
    tinted(d, housing())
}

fn as_lip(d: &Draw) -> Option<Quad> {
    is_lip(d).then(|| quad(d))
}

fn alpha(d: &Draw) -> f32 {
    match *d {
        Draw::Rect { colour, .. } => colour[3],
        Draw::Tex { alpha, .. }
        | Draw::Part { alpha, .. }
        | Draw::Turned { alpha, .. }
        | Draw::Quad { alpha, .. } => alpha,
        Draw::Game | Draw::Shot { .. } | Draw::Capture | Draw::Paper { .. } => 1.0,
    }
}

fn opaque(d: &Draw) -> bool {
    alpha(d) >= 1.0
}

fn cart_at(out: &[Draw]) -> usize {
    out.iter()
        .position(is_cart)
        .expect("no cart sized quad in the list")
}

fn cart_visible_height(out: &[Draw]) -> f32 {
    let i = cart_at(out);
    let cart = quad(&out[i]);
    let lid = out[i + 1..]
        .iter()
        .filter(|d| opaque(d))
        .map(|d| quad(d).y)
        .fold(f32::INFINITY, f32::min);
    (cart.y + cart.h).min(lid).max(cart.y) - cart.y
}

fn chrome_into(c: &Cart, seat: f32, out: &mut Vec<Draw>) {
    SlotChrome {
        cart: c,
        face: None,
        rest: centred(c),
        scale: 1.0,
        seat,
        alert: None,
        dim: 0.5,
        screen: 0.0,
        game: true,
        over: true,
        behind: [None, None],
        slot: None,
        canvas: Canvas::FRAMED,
    }
    .draw(out);
}

#[test]
fn a_cart_the_row_had_not_finished_moving_slides_across_as_it_goes_in() {
    let c = cart();
    let mut shelf = Shelf::new(vec![cart(), pak(), cart()]);
    shelf.right();
    shelf.update(1.0 / 60.0);
    shelf.update(1.0 / 60.0);
    let (rest, scale) = shelf.selected_at(Canvas::FRAMED);
    assert!(
        (rest - CENTRED).abs() > 100.0 && scale < 0.95,
        "the row settled before the press: this proves nothing at {rest} and {scale}"
    );
    let face = TexId::from_raw(3);
    let at = |seat: f32| {
        let mut out = Vec::new();
        SlotChrome {
            cart: &c,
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
            canvas: Canvas::FRAMED,
        }
        .draw(&mut out);
        out.iter()
            .find(|d| matches!(d, Draw::Tex { .. }))
            .map(quad)
            .expect("no cartridge in the list")
    };
    let start = at(0.0);
    assert!(
        (start.x - rest).abs() < 0.01 && (start.w - CART_W as f32 * scale).abs() < 0.01,
        "the cart starts at {start:?} rather than in the quad the row had it in"
    );
    assert!(
        (start.y + start.h - foot_y(slot_ui::Canvas::FRAMED, CART_H as f32)).abs() < 0.01,
        "the cart starts with its foot at {} rather than on the row's floor",
        start.y + start.h
    );
    let seated = at(1.0);
    let sw = seated_box(c.platform).0 as f32;
    let mid = OUT_W as f32 / 2.0;
    assert!(
        (seated.x + seated.w / 2.0 - mid).abs() < 0.01 && (seated.w - sw).abs() < 0.01,
        "the cart seats at {seated:?} rather than the slot's size in the mouth"
    );
    let off = |q: Quad| (q.x + q.w / 2.0 - mid).abs();
    let mut last = start;
    for step in 1..=20 {
        let q = at(step as f32 / 20.0);
        assert!(
            off(q) <= off(last) + 0.01,
            "the cart went back to {} from {}",
            q.x,
            last.x
        );
        assert!(
            (q.w - sw).abs() <= (last.w - sw).abs() + 0.01,
            "the cart moved away from the slot's size, to {} from {}",
            q.w,
            last.w
        );
        last = q;
    }
}

#[test]
fn optical_media_slide_through_the_slot_at_native_size() {
    let case = [
        (
            Platform::Ps1,
            212.0,
            [134.0, 175.0, 216.0, 225.0, 329.5, 434.0],
        ),
        (
            Platform::Psp,
            224.0,
            [102.0, 153.0, 204.0, 213.96, 323.98, 434.0],
        ),
    ];
    for (platform, size, tops) in case {
        let disc = Cart { platform, ..cart() };
        for width in [640, 720] {
            let canvas = Canvas::of((width, 480));
            let face = TexId::from_raw(3);
            let back = TexId::from_raw(4);
            let front = TexId::from_raw(5);
            let mut chrome = SlotChrome {
                cart: &disc,
                face: Some(face),
                rest: canvas.centred(size),
                scale: 1.0,
                seat: 0.0,
                alert: None,
                dim: 0.0,
                screen: 0.0,
                game: false,
                over: true,
                behind: [None, None],
                slot: Some((back, front)),
                canvas,
            };
            let sample = |chrome: &SlotChrome<'_>| {
                let mut out = Vec::new();
                chrome.draw(&mut out);
                let [back_layer, disc_layer, front_layer] = out.as_slice() else {
                    panic!("expected a disc between two slot layers: {out:?}");
                };
                assert!(
                    matches!(back_layer, Draw::Tex { tex, .. } | Draw::Part { tex, .. } if *tex == back)
                );
                assert!(
                    matches!(front_layer, Draw::Tex { tex, .. } | Draw::Part { tex, .. } if *tex == front)
                );
                assert!(matches!(disc_layer, Draw::Tex { tex, .. } if *tex == face));
                quad(disc_layer)
            };
            let frames = [0.0, 0.21, 0.42, 0.62, 0.81, 1.0];
            let inserted = frames.map(|seat| {
                chrome.seat = seat;
                sample(&chrome)
            });
            for (q, y) in inserted.into_iter().zip(tops) {
                assert_eq!((q.x, q.w, q.h), (canvas.centred(size), size, size));
                assert!(
                    (q.y - y).abs() < 0.01,
                    "{platform:?}, {width}: {q:?} at y={y}"
                );
            }
            chrome.over = false;
            for (seat, q) in frames.into_iter().zip(inserted).rev() {
                chrome.seat = seat;
                assert_eq!(sample(&chrome), q);
            }
        }
    }
}

#[test]
fn optical_media_grow_from_the_moving_shelf_to_native_size_at_the_lip() {
    for (platform, size) in [(Platform::Ps1, 212.0), (Platform::Psp, 224.0)] {
        let disc = Cart { platform, ..pak() };
        let face = TexId::from_raw(3);
        let mut shelf = Shelf::new(vec![cart(), disc.clone()]);
        shelf.set_face(1, face);
        shelf.right();
        shelf.update(1.0 / 30.0);
        for width in [640, 720] {
            let canvas = Canvas::of((width, 480));
            let (rest, scale) = shelf.selected_at(canvas);
            assert!(scale < 0.95);
            let face_quad = |out: &[Draw]| {
                out.iter()
                    .filter(|draw| matches!(draw, Draw::Tex { tex, .. } if *tex == face))
                    .map(quad)
                    .min_by(|a, b| (a.x - rest).abs().total_cmp(&(b.x - rest).abs()))
                    .expect("the selected disc should be visible")
            };
            let mut shelf_draws = Vec::new();
            shelf.draw_row(canvas, None, 0.0, 0.0, 1.0, &mut shelf_draws);
            let mut prev = face_quad(&shelf_draws);
            let offset = |q: Quad| (q.x + q.w / 2.0 - canvas.w / 2.0).abs();
            let mut chrome = SlotChrome {
                cart: &disc,
                face: Some(face),
                rest,
                scale,
                seat: 0.0,
                alert: None,
                dim: 0.0,
                screen: 0.0,
                game: false,
                over: true,
                behind: [None, None],
                slot: None,
                canvas,
            };
            assert!(offset(prev) > 10.0);
            for seat in [0.0, 0.105, 0.21, 0.315, 0.42, 0.62, 0.81, 1.0] {
                chrome.seat = seat;
                let mut out = Vec::new();
                chrome.draw(&mut out);
                let q = face_quad(&out);
                if seat == 0.0 {
                    assert_eq!(q, prev);
                }
                assert!(q.w >= prev.w && q.h == q.w && offset(q) <= offset(prev) + 0.01);
                if seat >= 0.42 {
                    assert_eq!((q.x, q.w, q.h), (canvas.centred(size), size, size));
                }
                if seat == 0.42 {
                    assert_eq!(q.y + q.h, 428.0);
                }
                prev = q;
            }
        }
    }
}

#[test]
fn only_optical_media_change_their_seated_size() {
    for platform in Platform::ALL {
        let expected = match platform {
            Platform::Ps1 | Platform::Dc => (212, 212),
            Platform::Psp => (224, 224),
            Platform::Gba | Platform::Gbav => (240, 141),
            // The CD, out of its case.
            Platform::Port => (180, 180),
            Platform::Gb | Platform::Gbc => (240, 259),
            #[cfg(feature = "nds")]
            Platform::Nds => (133, 141),
            Platform::Gg => (240, 282),
            Platform::Nes => (240, 271),
            Platform::Sms => (240, 277),
            Platform::Snes => (240, 165),
            Platform::Md => (240, 235),
            Platform::NeoGeo => (240, 174),
        };
        assert_eq!(seated_box(platform), expected, "{platform:?}");
    }
}

fn draw_powering_on(t: f32, out: &mut Vec<Draw>) {
    let c = cart();
    SlotChrome {
        cart: &c,
        face: None,
        rest: CENTRED,
        scale: 1.0,
        seat: 1.0,
        alert: None,
        dim: 0.0,
        screen: t,
        game: true,
        over: true,
        behind: [None, None],
        slot: None,
        canvas: Canvas::FRAMED,
    }
    .draw(out);
}

fn bands(t: f32) -> Vec<Draw> {
    let mut out = Vec::new();
    draw_powering_on(t, &mut out);
    out.into_iter()
        .filter(|d| is_lip(d) || is_mouth(d) || is_housing(d))
        .collect()
}

fn chrome(c: &Cart, seat: f32) -> Vec<Draw> {
    let mut out = Vec::new();
    chrome_into(c, seat, &mut out);
    out
}

fn draw_inserting(c: &Cart, t: f32, out: &mut Vec<Draw>) {
    chrome_into(c, t, out);
}

fn cart_quad(c: &Cart, t: f32) -> Quad {
    let out = chrome(c, t.min(0.999));
    quad(&out[cart_at(&out)])
}

fn cart_y(c: &Cart, t: f32) -> f32 {
    cart_quad(c, t).y
}

fn visible_cart_height(c: &Cart, t: f32) -> f32 {
    let mut out = Vec::new();
    draw_inserting(c, t, &mut out);
    cart_visible_height(&out)
}

#[test]
fn the_cart_travels_downward() {
    for (name, c) in both() {
        let early = cart_y(&c, 0.1);
        let late = cart_y(&c, 0.9);
        assert!(late > early, "{name} is going up, not down into the slot");
    }
}

#[test]
fn the_cart_is_progressively_occluded_by_the_lip() {
    for (name, c) in both() {
        let h = |t: f32| visible_cart_height(&c, t);
        assert!(h(0.5) < h(0.1), "{name} is not sinking behind the lip");
        assert!(h(0.95) < h(0.5) * 0.5, "{name} is barely in by the end");
    }
}

#[test]
fn the_lip_is_the_frontmost_band() {
    let mut out = Vec::new();
    draw_inserting(&cart(), 0.5, &mut out);
    let lip = out.iter().rposition(is_lip).unwrap();
    let cart = out.iter().rposition(is_cart).unwrap();
    let housing = out.iter().rposition(is_housing).unwrap();
    assert!(lip > cart && lip > housing, "the lip is not in front");
}

#[test]
fn the_cart_catches_on_the_lip_before_going_in() {
    for (name, c) in both() {
        let step = |a: f32, b: f32| cart_y(&c, b) - cart_y(&c, a);
        let approach = step(0.15, 0.30);
        let catching = step(0.45, 0.60);
        let through = step(0.70, 0.85);
        assert!(
            catching < approach * 0.5,
            "{name}: no hesitation at the lip"
        );
        assert!(through > catching * 1.5, "{name}: it never pushes through");
    }
}

#[test]
fn an_unseated_cart_stands_where_the_shelf_left_it() {
    for (name, c) in both() {
        let mut shelf = Vec::new();
        Shelf::new(vec![c.clone()]).draw_row(Canvas::FRAMED, None, 0.0, 0.0, 1.0, &mut shelf);
        let on_shelf = quad(&shelf[cart_at(&shelf)]);

        let out = chrome(&c, 0.0);
        let in_slot = quad(&out[cart_at(&out)]);
        assert_eq!(
            on_shelf, in_slot,
            "{name} jumps from {on_shelf:?} to {in_slot:?} on insert"
        );
    }
}

#[test]
fn a_cart_shrinks_to_the_slot_by_the_lip() {
    let lip = OUT_H as f32 - MOUTH_H;
    for (name, c) in both() {
        let (w, h) = cart_box(c.platform);
        let (sw, sh) = seated_box(c.platform);
        let start = cart_quad(&c, 0.0);
        assert!(
            (start.w - w as f32).abs() < 0.01 && (start.h - h as f32).abs() < 0.01,
            "{name} leaves the shelf at {}x{} rather than its own {w}x{h}",
            start.w,
            start.h
        );
        let mut last = start;
        for step in 1..=400 {
            let t = step as f32 / 400.0;
            let q = cart_quad(&c, t);
            assert!(q.w <= last.w + 0.01, "{name} grew to {} at seat {t}", q.w);
            if q.y + q.h >= lip {
                assert!(
                    (q.w - sw as f32).abs() < 0.01 && (q.h - sh as f32).abs() < 0.01,
                    "{name} is {}x{} at the lip, not the slot's {sw}x{sh}",
                    q.w,
                    q.h
                );
            }
            last = q;
        }
    }
}

#[test]
fn every_cartridge_lands_its_foot_on_the_lip_at_the_same_moment() {
    let lip = OUT_H as f32 - MOUTH_H;
    let landings: Vec<(&str, f32, f32)> = both()
        .iter()
        .map(|(name, c)| {
            let foot = |t: f32| {
                let q = cart_quad(c, t);
                q.y + q.h
            };
            let at = (0..=400)
                .map(|s| s as f32 / 400.0)
                .find(|t| foot(*t) >= lip)
                .unwrap_or_else(|| panic!("{name} never reaches the lip at all"));
            (*name, at, foot(at))
        })
        .collect();
    for (name, at, landed) in &landings {
        assert!(
            (landed - lip).abs() < 1.0,
            "{name} is at {landed} on the frame it passes a lip at {lip}: it went through it \
             rather than onto it"
        );
        assert!(
            *at > 0.0,
            "{name} is already on the lip before the travel starts"
        );
    }
    let (first, rest) = landings.split_first().expect("two cartridges");
    for (name, at, _) in rest {
        assert!(
            (at - first.1).abs() < 0.01,
            "{name} lands on the lip at seat {at} and {} at {}: the catch is not the same \
             moment for both",
            first.0,
            first.1
        );
    }
}

#[test]
fn a_seated_cart_stops_in_the_opening_and_covers_its_base() {
    for (name, c) in both() {
        let out = chrome(&c, 1.0);
        let cart = quad(&out[cart_at(&out)]);
        let recess = out
            .iter()
            .find_map(|d| tinted(d, recess()).then(|| quad(d)))
            .expect("no recess drawn");
        assert!(
            cart.y > recess.y && cart.y < recess.y + recess.h,
            "{name} stops at {} against a recess at {}..{}: it is not in the slot",
            cart.y,
            recess.y,
            recess.y + recess.h
        );
        assert!(
            cart.y + cart.h > recess.y + recess.h,
            "{name} does not reach the bottom of the recess"
        );
        assert!(
            cart.y >= OUT_H as f32 - MOUTH_H,
            "{name} is left standing above the case"
        );
    }
}

#[test]
fn a_seated_cart_shows_at_most_a_sliver_of_label_and_a_pak_shows_none() {
    for (name, c, shows_paper) in [
        ("the GBA cart", cart(), true),
        ("the Game Boy pak", pak(), false),
    ] {
        let out = chrome(&c, 1.0);
        let cart = quad(&out[cart_at(&out)]);
        let deepest = out
            .iter()
            .filter(|d| is_mouth(d) || tinted(d, recess()))
            .map(|d| {
                let q = quad(d);
                q.y + q.h
            })
            .fold(0.0, f32::max);
        let (label_y, label_h) = label_band(&c);
        let peek = deepest - (cart.y + label_y);
        assert!(
            peek < label_h / 4.0,
            "{peek}px of {name}'s {label_h}px label is out of the machine"
        );
        assert_eq!(
            peek > 0.0,
            shows_paper,
            "{name} shows {peek}px of label, which is not what this cartridge is supposed to \
             leave showing"
        );
    }
}

#[test]
fn the_cart_is_never_the_frontmost_thing() {
    let out = chrome(&cart(), 0.6);
    let cart = cart_at(&out);
    assert!(
        cart + 1 < out.len(),
        "the cart is the last thing drawn and would sit on top of the case"
    );
}

#[test]
fn the_seated_cart_leaves_with_the_case_not_through_it() {
    for t in [0.2, 0.4, 0.6, 0.8] {
        let mut out = Vec::new();
        draw_powering_on(t, &mut out);
        let cart = alpha(&out[cart_at(&out)]);
        let case = out
            .iter()
            .find_map(|d| is_housing(d).then(|| alpha(d)))
            .expect("no case drawn");
        assert!(
            (cart - case).abs() < 0.001,
            "at {t} the cart is at {cart} and the case at {case}: it is not leaving with it"
        );
        assert!(out.iter().any(is_game_layer), "no picture at {t}");
    }
}

#[test]
fn a_dark_screen_lists_no_game_layer() {
    let mut out = Vec::new();
    draw_inserting(&cart(), 0.5, &mut out);
    assert!(
        !out.iter().any(is_game_layer),
        "the picture is drawn with the screen off"
    );
}

#[test]
fn the_chrome_does_not_scale_with_the_screen() {
    let mut out = Vec::new();
    draw_powering_on(0.3, &mut out);
    let lip = out.iter().find_map(as_lip).expect("no lip");
    let mut settled = Vec::new();
    draw_powering_on(1.0, &mut settled);
    let lip2 = settled.iter().find_map(as_lip).unwrap();
    assert_eq!(
        (lip.y, lip.h),
        (lip2.y, lip2.h),
        "the lip moved with the picture"
    );
}

#[test]
fn the_slot_is_solid_until_the_picture_is_behind_it() {
    let dark = bands(0.0);
    assert!(dark.len() >= 3, "the slot lost its bands");
    assert!(
        dark.iter().all(opaque),
        "the backdrop shows through the slot"
    );
    assert!(
        bands(1.0).iter().all(|d| alpha(d) == 0.0),
        "the slot is still painted over the picture"
    );
}

#[test]
fn the_seated_cart_never_shows_through_the_fading_housing() {
    for t in [0.25, 0.5, 0.75] {
        let mut out = Vec::new();
        draw_powering_on(t, &mut out);
        let at = cart_at(&out);
        let cart = quad(&out[at]);
        let overlaps = |q: Quad| {
            q.x < cart.x + cart.w
                && cart.x < q.x + q.w
                && q.y < cart.y + cart.h
                && cart.y < q.y + q.h
        };
        let black =
            |d: &Draw| matches!(*d, Draw::Rect { colour, .. } if colour == [0.0, 0.0, 0.0, 1.0]);
        for (i, d) in out.iter().enumerate().skip(at + 1) {
            if !(is_housing(d) || is_lip(d)) || alpha(d) >= 1.0 || !overlaps(quad(d)) {
                continue;
            }
            assert!(
                out[at + 1..i]
                    .iter()
                    .any(|b| black(b) && quad(b) == quad(d)),
                "at {t} the cart shows through {:?}",
                quad(d)
            );
        }
    }
}

#[test]
fn the_alert_fits_on_the_cart_face() {
    let (w, h) = icon_box(ALERT_PX);
    let (cw, ch) = seated_box(Platform::Gba);
    assert!(w < cw && h < ch, "a {w}x{h} alert on a {cw}x{ch} cart");
    assert!(h * 4 > ch, "a {h} px alert on a {ch} px cart is a speck");
}

#[test]
fn the_travel_eases_out_into_the_seat() {
    for (name, c) in both() {
        let last = (cart_y(&c, 1.0) - cart_y(&c, 0.9)).abs();
        let through = (cart_y(&c, 0.85) - cart_y(&c, 0.70)).abs() / 1.5;
        assert!(
            last < through * 0.5,
            "{name} covers {last} px in the last tenth against {through} while dropping \
             through: it arrives at speed and stops dead"
        );
    }
}

#[test]
fn nothing_is_ever_ruled_across_the_cart() {
    for (_, c) in both() {
        for step in 0..=20 {
            let seat = step as f32 / 20.0;
            let out = chrome(&c, seat);
            let cart = out.iter().position(is_cart).expect("no cart drawn");
            for (i, d) in out.iter().enumerate() {
                if is_mouth(d) || tinted(d, recess()) {
                    assert!(
                        i < cart,
                        "at {seat} a hole at {i} is over the cart at {cart}"
                    );
                }
            }
            assert!(
                out[..cart].iter().filter(|d| is_mouth(d)).count() > 4,
                "the scoop is not part of the hole"
            );

            let c = quad(&out[cart]);
            let mut x = c.x + 1.0;
            while x < c.x + c.w {
                let mut cover: Vec<(f32, f32)> = out[cart + 1..]
                    .iter()
                    .filter(|d| opaque(d))
                    .map(quad)
                    .filter(|q| q.x <= x && q.x + q.w > x)
                    .map(|q| (q.y, q.y + q.h))
                    .collect();
                cover.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                let mut run: Option<(f32, f32)> = None;
                for (top, bottom) in cover {
                    run = Some(match run {
                        None => (top, bottom),
                        Some((t, b)) => {
                            assert!(
                                top <= b + 0.01,
                                "at {seat}, x {x}: cover breaks at {b} and resumes at {top}, so \
                             something is ruled across the cart"
                            );
                            (t, b.max(bottom))
                        }
                    });
                }
                if let Some((_, bottom)) = run {
                    assert!(
                        bottom >= OUT_H as f32 - 0.01,
                        "at {seat}, x {x}: cover stops at {bottom}, short of the bottom"
                    );
                }
                x += 4.0;
            }

            let recess = out[..cart]
                .iter()
                .find_map(|d| tinted(d, recess()).then(|| quad(d)))
                .expect("no recess drawn");
            for d in &out[cart + 1..] {
                let q = quad(d);
                let inside = q.y > recess.y + 0.01 && q.y + q.h < recess.y + recess.h - 0.01;
                let over_cart = q.x < c.x + c.w && q.x + q.w > c.x;
                let band = q.w > c.w / 2.0;
                assert!(
                    !(opaque(d) && inside && over_cart && band),
                    "at {seat}, {q:?} cuts a band out of the cart inside the recess"
                );
            }
        }
    }
}

#[test]
fn the_cart_catches_on_the_top_edge_of_the_slot() {
    let lip = OUT_H as f32 - MOUTH_H;
    for (name, c) in both() {
        let bottom_at = |t: f32| {
            let out = chrome(&c, t);
            match out[cart_at(&out)] {
                Draw::Rect { y, h, .. } | Draw::Tex { y, h, .. } => y + h,
                ref other => panic!("the cart is not a quad: {other:?}"),
            }
        };
        let mut slowest = (f32::MAX, 0.0f32);
        let mut t = 0.05;
        while t < 0.95 {
            let d = bottom_at(t + 0.05) - bottom_at(t);
            if d < slowest.0 {
                slowest = (d, t);
            }
            t += 0.05;
        }
        let at = bottom_at(slowest.1);
        assert!(
            (at - lip).abs() < 16.0,
            "{name} hesitates at {at} but the slot's top edge is {lip}"
        );
    }
}

#[test]
fn a_clear_carts_board_goes_into_the_slot_and_comes_out_with_it() {
    let (interior, board, face) = (
        TexId::from_raw(81),
        TexId::from_raw(80),
        TexId::from_raw(20),
    );
    for (name, c) in both() {
        for step in 0..=10 {
            let seat = step as f32 / 10.0;
            let mut out = Vec::new();
            SlotChrome {
                cart: &c,
                face: Some(face),
                rest: centred(&c),
                scale: 1.0,
                seat,
                alert: None,
                dim: 0.0,
                screen: 0.0,
                game: false,
                over: false,
                behind: [Some(interior), Some(board)],
                slot: None,
                canvas: Canvas::FRAMED,
            }
            .draw(&mut out);
            let at = |t: TexId| {
                out.iter()
                    .position(|d| matches!(*d, Draw::Tex { tex, .. } if tex == t))
                    .unwrap_or_else(|| panic!("{name} at {seat}: a layer was not drawn"))
            };
            assert!(
                at(interior) < at(board) && at(board) < at(face),
                "{name} at {seat}: the layers are out of order"
            );
            assert_eq!(
                quad(&out[at(interior)]),
                quad(&out[at(face)]),
                "{name} at {seat}"
            );
            assert_eq!(
                quad(&out[at(board)]),
                quad(&out[at(face)]),
                "{name} at {seat}"
            );
            let slot_front = out.len();
            assert!(
                at(face) < slot_front - 1,
                "{name} at {seat}: the face is not under the slot front"
            );
        }
    }
}

/// A cart goes in between the back and the front: what the front holds over the mouth stays on it.
#[test]
fn nothing_of_the_slot_front_crosses_a_cart_going_in() {
    let w = slot_ui::SLOT_W as usize;
    for (name, back, front) in [
        ("normal dark", slot_ui::slot_back(), slot_ui::slot_front()),
        ("normal light", slot_ui::slot_back_light(), slot_ui::slot_front_light()),
        ("pixel dark", slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel()),
        ("pixel light", slot_ui::slot_back_light_pixel(), slot_ui::slot_front_light_pixel()),
    ] {
        for y in 0..20 {
            for x in 240..480 {
                let i = (y * w + x) * 4 + 3;
                assert_eq!((back[i], front[i]), (255, 0), "{name}: {x},{y}");
            }
        }
    }
}

#[test]
fn pixel_slot_has_32_centered_contacts_in_both_themes() {
    for (back, front, plugged) in [
        (slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel(), slot_ui::slot_plugged_pixel()),
        (
            slot_ui::slot_back_light_pixel(),
            slot_ui::slot_front_light_pixel(),
            slot_ui::slot_plugged_light_pixel(),
        ),
    ] {
        let w = slot_ui::SLOT_W as usize;
        let y = 14;
        let contacts: Vec<_> = (0..w)
            .filter(|&x| {
                let i = (y * w + x) * 4;
                back[i..i + 3] == slot_ui::CHECK_INK && back[i + 3] == 255 && front[i + 3] == 0
            })
            .collect();
        let expected: Vec<_> = (0..32).flat_map(|i| [266 + i * 6, 267 + i * 6]).collect();
        assert_eq!(contacts, expected);
        let shade = |x: usize| {
            let i = (18 * w + x) * 4;
            back[i..i + 3] == slot_ui::CHECK_SHADE
        };
        assert!(expected.iter().all(|&x| shade(x)), "the pins keep the check's darker gold");
        assert!(plugged.chunks_exact(4).all(|p| p[3] == 255));
    }
}

/// The normal slot is the pixel one with smooth edges: same pins, same bar, a mouth as wide.
#[test]
fn the_normal_slot_is_the_pixel_slot_smoothed() {
    let w = slot_ui::SLOT_W as usize;
    let gold = |px: &[u8], y: usize| -> Vec<usize> {
        (0..w)
            .filter(|&x| [slot_ui::CHECK_INK, slot_ui::CHECK_SHADE].iter().any(|c| px[(y * w + x) * 4..][..3] == *c))
            .collect()
    };
    for (back, front, pixel_back, pixel_front) in [
        (slot_ui::slot_back(), slot_ui::slot_front(), slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel()),
        (
            slot_ui::slot_back_light(),
            slot_ui::slot_front_light(),
            slot_ui::slot_back_light_pixel(),
            slot_ui::slot_front_light_pixel(),
        ),
    ] {
        for y in 0..slot_ui::SLOT_H as usize {
            assert_eq!(gold(back, y), gold(pixel_back, y), "pins differ on row {y}");
        }
        let open = |px: &[u8]| -> Vec<usize> { (0..w).filter(|&x| px[(10 * w + x) * 4 + 3] == 0).collect() };
        assert_eq!(open(front), open(pixel_front), "the mouths differ");
        let at = |px: &[u8], x: usize, y: usize| -> [u8; 3] { px[(y * w + x) * 4..][..3].try_into().unwrap() };
        assert_eq!(at(back, 360, 32), at(pixel_back, 360, 32), "the scoops differ");
        // Under a seated cart, which hides the back, a dark line still parts it from the lit lip.
        for x in [300, 360, 420] {
            let y = (30..48).find(|&y| front[(y * w + x) * 4 + 3] == 255).unwrap();
            let sum = |y| at(front, x, y).iter().map(|&c| c as u32).sum::<u32>();
            assert!(sum(y) < 75, "no dark line under the mouth at {x},{y}: {:?}", at(front, x, y));
            assert!((y..y + 4).any(|y| sum(y) > 200), "no lit lip under the mouth at {x}");
        }
        // The grain stays a grain: the bar keeps the pixel bar's colour.
        for c in 0..3 {
            let mean = (0..200).map(|x| front[(40 * w + x) * 4 + c] as f32).sum::<f32>() / 200.0;
            let flat = pixel_front[(40 * w + 100) * 4 + c] as f32;
            assert!((mean - flat).abs() < 4.0, "bar {mean}, pixel bar {flat}");
        }
        assert!(
            (0..w * slot_ui::SLOT_H as usize).all(|i| back[i * 4 + 3] == 255 || front[i * 4 + 3] == 255),
            "a hole through the bar"
        );
    }
}

/// Every pin of the slot, in either style and theme, RG DS+ included, is the gold of the
/// Finished check: its ink, or its shade underneath. Nothing warm in the bar is any other colour.
#[test]
fn every_slot_pin_is_the_finished_check_gold() {
    let gold = [slot_ui::CHECK_INK, slot_ui::CHECK_SHADE];
    #[allow(unused_mut)]
    let mut faces: Vec<(&str, &[u8])> = vec![
        ("normal dark", slot_ui::slot_back()),
        ("normal light", slot_ui::slot_back_light()),
        ("pixel dark", slot_ui::slot_back_pixel()),
        ("pixel light", slot_ui::slot_back_light_pixel()),
    ];
    #[cfg(feature = "nds")]
    faces.extend([
        ("ds normal dark", slot_ui::ds_slot_back()),
        ("ds normal light", slot_ui::ds_slot_back_light()),
        ("ds pixel dark", slot_ui::ds_slot_back_pixel()),
        ("ds pixel light", slot_ui::ds_slot_back_light_pixel()),
    ]);
    for (name, face) in faces {
        let mut pins = 0;
        for p in face.chunks_exact(4).filter(|p| p[3] > 0) {
            let warm = p[0] as i32 - p[2] as i32 > 60 && p[0] >= p[1];
            if warm {
                assert!(gold.contains(&[p[0], p[1], p[2]]), "{name}: a pin pixel {p:?}");
                pins += 1;
            }
        }
        assert!(pins > 0, "{name} has no pins");
    }
}
