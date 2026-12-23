//! Pixel style, on its own: the style is one switch for the whole process. No question, no
//! message over the whole screen and no help is on a bare black screen: the menus' ground is
//! behind it, and the messages' frame around its words.

mod common;

use common::{app_in_switcher, tmp_root_with_carts};
use slot::app::App;
use slot::invite_card::{card_face, draw_invite_card, legend_faces, line_one_face, line_two_face, InviteFaces};
use slot::kid_prompt::kid_prompt_faces;
use slot::link_screen::Sprite;
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Platform, SlotState, StateRing};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{QuickRow, UndoFace};

const GROUND: TexId = TexId::from_raw(4000);
const PANELS: [(u32, u32); 2] = [(640, 480), (720, 480)];

type Box4 = [f32; 4];

fn upload(faces: &[UndoFace]) -> Vec<(TexId, u32, u32)> {
    faces.iter().enumerate().map(|(i, f)| (TexId::from_raw(5000 + i), f.w, f.h)).collect()
}

fn is(c: [f32; 4], want: [u8; 3]) -> bool {
    (0..3).all(|i| (c[i] * 255.0).round() as u8 == want[i])
}

/// The frames: a black ring of 2 px, a grey one inside it, then the plate.
fn frames(out: &[Draw]) -> Vec<Box4> {
    let rects: Vec<(Box4, [f32; 4])> = out
        .iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, y, w, h, colour } => Some(([x, y, w, h], colour)),
            _ => None,
        })
        .collect();
    let ring = |[x, y, w, h]: Box4, ink: [u8; 3]| {
        [[x, y, w, 2.0], [x, y + h - 2.0, w, 2.0], [x, y + 2.0, 2.0, h - 4.0], [x + w - 2.0, y + 2.0, 2.0, h - 4.0]]
            .iter()
            .all(|side| rects.iter().any(|(r, c)| r == side && is(*c, ink)))
    };
    rects
        .iter()
        .map(|([x, y, w, h], _)| [x - 4.0, y - 4.0, w + 8.0, h + 8.0])
        .filter(|[x, y, w, h]| {
            ring([*x, *y, *w, *h], [0, 0, 0])
                && ring([x + 2.0, y + 2.0, w - 4.0, h - 4.0], [0x4d, 0x4d, 0x57])
        })
        .collect()
}

fn screen(a: &App, what: &str) -> (Vec<Draw>, f32) {
    let mut out = Vec::new();
    a.draw(&mut out);
    let w = a.canvas().w;
    let black = out.iter().any(|d| matches!(*d, Draw::Rect { w: rw, h, colour, .. }
        if rw == w && h == a.canvas().h && is(colour, [0; 3]) && colour[3] == 1.0));
    assert!(!black, "{what} {w}: a bare black screen");
    let ground = out.iter().any(|d| matches!(*d, Draw::Part { tex, w: gw, .. } if tex == GROUND && gw == w));
    assert!(ground, "{what} {w}: no ground behind it");
    (out, w)
}

/// The frame of a question whose lines are `lines` of the faces uploaded.
fn asked(a: &App, what: &str, faces: &[UndoFace], lines: usize) {
    let (out, w) = screen(a, what);
    let found = frames(&out);
    assert_eq!(found.len(), 1, "{what} {w}: {} frames", found.len());
    let [x, y, fw, fh] = found[0];
    assert!(x >= 8.0 && x + fw <= w - 8.0, "{what}: {x} to {} of {w}", x + fw);
    assert!(y > 0.0 && y + fh < 428.0, "{what} {w}: over the slot bar");
    for (i, f) in faces.iter().take(lines).enumerate() {
        let at = out.iter().find_map(|d| match *d {
            Draw::Tex { x, y, tex, .. } if tex == TexId::from_raw(5000 + i) => Some((x, y)),
            _ => None,
        });
        let (tx, ty) = at.unwrap_or_else(|| panic!("{what} {w}: line {i} is missing"));
        let ink: Vec<u32> = (0..f.w)
            .filter(|x| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x80))
            .collect();
        let (left, right) = (tx + ink[0] as f32, tx + ink[ink.len() - 1] as f32 + 1.0);
        assert!(left >= x + 12.0 && right <= x + fw - 12.0, "{what} {w}: line {i} leaves the frame");
        assert!(ty >= y + 8.0 && ty + f.h as f32 <= y + fh - 8.0, "{what} {w}: line {i} is off it");
    }
}

fn pixel_state(root: &std::path::Path) {
    let state = SlotState { clock_set: true, pixel_ui: true, ..SlotState::default() };
    write_slot_state(root, &state).expect("write slot.state");
}

fn dress(a: &mut App, panel: (u32, u32)) {
    a.set_panel(panel);
    a.set_ground(GROUND);
    a.set_blur(GROUND);
    a.set_wallpaper(GROUND);
    a.set_ground_width(panel.0);
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "never reached {row:?}");
}

/// One test: the style and the language are the process's.
#[test]
fn every_question_is_in_the_frame_and_none_on_black() {
    for lang in [Lang::Fr, Lang::En] {
        for panel in PANELS {
            let d = tmp_root_with_carts(&["Emerald"]);
            pixel_state(d.path());
            let mut a = App::boot(d.path());
            set_pixel(true);
            std::env::remove_var("SLOT_LANG");
            set_lang(lang);
            dress(&mut a, panel);
            let faces = kid_prompt_faces();
            a.set_kid_faces(upload(&faces));
            open_at(&mut a, QuickRow::KidMode);
            press(&mut a, Btn::Right);
            assert!(a.kid_prompt().is_some());
            asked(&a, "kid mode", &faces, faces.len() - 4);
            press(&mut a, Btn::B);
            for _ in 0..4 {
                press(&mut a, Btn::B);
            }

            open_at(&mut a, QuickRow::Nickname);
            press(&mut a, Btn::A);
            a.apply(Action::QuickMenu);
            assert!(a.keyboard().is_some_and(|k| k.help()), "no help");
            let kb = a.keyboard().unwrap();
            let faces = slot_ui::keyboard_faces(kb, a.canvas(), false);
            let mut next = 6000;
            let tex = faces.upload(|_| {
                next += 1;
                TexId::from_raw(next)
            });
            a.set_keyboard_tex(Some(tex));
            screen(&a, "the keyboard's help");

            let d = tmp_root_with_carts(&["Emerald"]);
            let r = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
            r.push(&[0u8; 64], b"png", "2026-08-09_00-00-00").unwrap();
            let mut a = app_in_switcher(d.path(), "Emerald");
            set_pixel(true);
            dress(&mut a, panel);
            let faces = kid_prompt_faces();
            a.set_delete_faces(upload(&faces));
            a.apply(Action::GbaDown(Btn::Y));
            assert!(a.delete_prompt());
            asked(&a, "delete", &faces, faces.len() - 4);

            let sprite = |i: usize, f: UndoFace| Sprite { tex: TexId::from_raw(7000 + i), w: f.w, h: f.h };
            let [no, yes] = legend_faces();
            let faces = InviteFaces {
                card: sprite(0, card_face()),
                line_one: sprite(1, line_one_face("Dad")),
                line_two: sprite(2, line_two_face("Mario Kart")),
                not_now: sprite(3, no),
                join: sprite(4, yes),
                art: None,
            };
            let mut out = Vec::new();
            draw_invite_card(&mut out, &faces, panel);
            assert_eq!(frames(&out).len(), 1, "the invitation has a frame of its own");
            set_pixel(false);
        }
    }
}
