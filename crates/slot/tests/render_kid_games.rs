//! Kid Games in Settings, the list to tick its games and the child's empty shelf as they are
//! drawn, in both styles, both languages and at each width. On its own: the style and the language
//! are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{tmp_root_with_carts, write_gb_cart};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::collection_shelves::TickListFaces;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, Language, SlotState, KID_SHELF_PICKED};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, check_box_face, footer_ink, prompt_legends, quick_name_cuts, quick_name_face, quick_value_face, CheckLine,
    QuickRow,
};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// What the frontend makes for the menu's value and the list.
fn faces(a: &mut App, r: &mut Raster) {
    let [dim, lit] = [false, true].map(|lit| up(r, quick_value_face(&a.kid_shelf_text(), lit)));
    a.set_quick_kid_shelf_faces(dim, lit);
    let face = a.empty_shelf_words().map(|words| up(r, slot_ui::empty_shelf_face(words)));
    a.set_empty_shelf_face(face);
    let Some((rows, _)) = a.tick_list_view() else {
        return;
    };
    let lines = rows
        .iter()
        .map(|row| CheckLine {
            label: [false, true].map(|lit| up(r, quick_name_face(&row.label, lit))),
            cuts: quick_name_cuts(&row.label),
            count: None,
            on: row.on,
        })
        .collect();
    let boxes = [false, true].map(|on| [false, true].map(|lit| up(r, check_box_face(on, lit))));
    let legends = [false, true].map(|light| {
        prompt_legends(footer_ink(light), "Back", "Tick").map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    });
    a.set_tick_list_faces(TickListFaces { lines, boxes: Some(boxes), legends: Some(legends), create: None });
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&[
        "Advance Wars",
        "Golden Sun",
        "Metroid Fusion",
        "Pokemon Emerald",
        "The Legend of Zelda - A Link to the Past & Four Swords (Europe)",
        "Wario Land 4",
    ]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        kid_mode: KidMode::OneShelf,
        kid_shelf: KID_SHELF_PICKED.into(),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut r = Raster::new();
    let mut a = App::boot(d.path());
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    dress(&mut a, &mut r, size, pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    a.set_faces(carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect());
    let shot = |a: &mut App, r: &mut Raster, name: &str| {
        for _ in 0..2 {
            faces(a, r);
            (0..60).for_each(|_| a.update(1.0 / 60.0));
        }
        let mut out = Vec::new();
        a.draw(&mut out);
        let px = shoot(r, &out, size);
        save_png(&px, size, &format!("{name}-{what}"));
        px
    };

    let mut all = vec![shot(&mut a, &mut r, "1-nothing-picked")];
    a.unlock_kid_mode();
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::KidShelf, QuickRow::KidGames] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        match row {
            QuickRow::General => press(&mut a, Btn::A),
            QuickRow::KidShelf => all.push(shot(&mut a, &mut r, "2-kid-shelf")),
            _ => all.push(shot(&mut a, &mut r, "3-choose-games")),
        }
    }
    press(&mut a, Btn::A);
    all.push(shot(&mut a, &mut r, "4-list"));
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    all.push(shot(&mut a, &mut r, "5-two-picked"));
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    all.push(shot(&mut a, &mut r, "6-long-name"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

#[test]
fn the_list_of_the_childs_games_is_drawn() {
    std::env::remove_var("SLOT_LANG");
    if cfg!(feature = "nds") {
        return;
    }
    for panel in [(640, 480), (720, 480)] {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
}
