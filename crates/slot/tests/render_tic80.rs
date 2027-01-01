//! TIC-80's shelf and its in-game menu as the whole app draws them, in both languages and at both
//! widths. On its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the
//! pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, app_playing_in, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{quick_hollow_face, QuickRow};

fn drawn(a: &mut App, r: &mut Raster, size: (u32, u32), name: &str) -> Vec<Draw> {
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    let mut out = Vec::new();
    a.draw(&mut out);
    if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
        save_png(&shoot(r, &out, size), size, name);
    }
    out
}

#[test]
fn tic80_has_its_shelf_of_cases_and_the_same_menu() {
    for (lang, language) in [(Lang::Fr, Language::French), (Lang::En, Language::English)] {
        for size in [(640, 480), (720, 480)] {
            let d = tmp_root_with_carts(&["Zzz"]);
            let games = d.path().join("Games/TIC80");
            assert!(!slot_store::scan(d.path()).unwrap().iter().any(|c| c.platform == Platform::Tic80));
            std::fs::create_dir_all(&games).unwrap();
            for name in ["Meteor Garden.tic", "Night Harbour.tic"] {
                std::fs::write(games.join(name), b"x").unwrap();
            }
            let state = SlotState { clock_set: true, language, language_picked: true, ..SlotState::default() };
            write_slot_state(d.path(), &state).unwrap();
            let tag = format!("{}-{lang:?}", size.0).to_lowercase();

            let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
            a.set_panel(size);
            set_lang(lang);
            let mut r = Raster::new();
            dress(&mut a, &mut r, size, true);
            for _ in 0..12 {
                if a.shelf_key() != "tic80" {
                    through(&mut a, Btn::R1);
                }
            }
            assert_eq!(a.shelf_key(), "tic80");
            let mut cases = Vec::new();
            for want in a.face_wants() {
                let cart = a.face_cart(want.shelf, want.index).unwrap();
                if cart.platform == Platform::Tic80 {
                    let (face, _) = slot::cart_build::build(d.path(), cart, false);
                    assert_eq!((face.w, face.h), (slot_ui::CASE_W, slot_ui::CASE_H));
                    let tex = r.tex(face.w, face.h, face.rgba);
                    cases.push(tex);
                    a.set_cart_face(want.shelf, want.index, tex);
                }
            }
            assert_eq!(cases.len(), 2);
            let out = drawn(&mut a, &mut r, size, &format!("etagere-{tag}"));
            assert!(out.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if cases.contains(tex))), "no case");

            let mut a = app_playing_in(d.path(), "Meteor Garden");
            a.set_core(slot_store::Core::Tic80);
            a.set_panel(size);
            set_lang(lang);
            let mut r = Raster::new();
            dress(&mut a, &mut r, size, true);
            let off = QuickRow::CAN_BE_OFF.map(|row| (row, up(&mut r, quick_hollow_face(row))));
            a.set_hollow_faces(off.to_vec());
            a.apply(Action::QuickMenu);
            drawn(&mut a, &mut r, size, &format!("menu-{tag}"));
            assert!(a.in_game_menu().is_some());
        }
    }
}
