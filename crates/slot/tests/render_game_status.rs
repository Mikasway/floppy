//! The list of statuses as it is drawn over the shelf and over a game, and Game Status in the
//! menu, the Shelf menu, and the empty shelf of a child whose shelf is gone, in both styles, both languages and at each width. On its own: the style and the
//! language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, tmp_root_with_carts};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, GameStatus, GameStatuses, KidMode, Language, Platform, Recent, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, check_box_face, check_face, clock_legend_faces, footer_ink, QuickRow};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let ready = |mut a: App, r: &mut Raster| {
        a.set_two_panels(panel.0 == 1024);
        a.set_panel(panel);
        set_pixel(pixel);
        set_lang(lang);
        let size = (a.canvas().w as u32, a.canvas().h as u32);
        dress(&mut a, r, size, pixel);
        let carts = slot_store::scan(d.path()).unwrap();
        a.set_faces(carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect());
        a.set_tick_boxes([false, true].map(|on| [false, true].map(|lit| up(r, check_box_face(on, lit)))));
        a.set_clock_legend_faces([false, true].map(|light| {
            clock_legend_faces(footer_ink(light)).map(|f| {
                let (tex, w, _) = up(r, f);
                (tex, w)
            })
        }));
        a
    };
    let mut r = Raster::new();
    let shot = |a: &mut App, r: &mut Raster, name: &str| {
        for _ in 0..60 {
            a.update(1.0 / 60.0);
        }
        let size = (a.canvas().w as u32, a.canvas().h as u32);
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(r, &out, size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    let mut a = ready(App::boot(d.path()), &mut r);
    a.apply(Action::ForgetRecentHold);
    let mut all = vec![shot(&mut a, &mut r, "1-shelf-no-status")];
    drop(a);
    GameStatuses::give(d.path(), Platform::Gba, "Emerald", Some(GameStatus::Playing)).unwrap();
    let mut a = ready(App::boot(d.path()), &mut r);
    a.apply(Action::ForgetRecentHold);
    all.push(shot(&mut a, &mut r, "2-shelf-playing"));
    press(&mut a, Btn::Up);
    all.push(shot(&mut a, &mut r, "3-shelf-another-row"));
    press(&mut a, Btn::B);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::General.position(&a.hidden_rows()) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    all.push(shot(&mut a, &mut r, "6-shelf-menu"));
    drop(a);

    // Finished, the one status with a mark on the cart.
    let done = SlotState { finished: vec![Recent { platform: Platform::Gba, stem: "Emerald".into() }], ..state.clone() };
    write_slot_state(d.path(), &done).unwrap();
    let mut a = ready(App::boot(d.path()), &mut r);
    let check = check_face(slot_ui::CHECK_SCALE);
    let tex = r.tex(check.w, check.h, check.rgba);
    a.set_check_face(tex, check.w, check.h);
    all.push(shot(&mut a, &mut r, "8-shelf-finished"));
    drop(a);

    let kid = SlotState { kid_mode: KidMode::OneShelf, kid_shelf: "series/Mario".into(), ..state.clone() };
    write_slot_state(d.path(), &kid).unwrap();
    let mut a = ready(App::boot(d.path()), &mut r);
    let words = a.empty_shelf_words().expect("the shelf is gone");
    let face = up(&mut r, slot_ui::empty_shelf_face(words));
    a.set_empty_shelf_face(Some(face));
    all.push(shot(&mut a, &mut r, "7-kid-shelf-gone"));
    drop(a);
    write_slot_state(d.path(), &state).unwrap();

    let mut a = ready(app_playing_in(d.path(), "Emerald"), &mut r);
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::More {
            press(&mut a, Btn::A);
        }
    }
    all.push(shot(&mut a, &mut r, "4-game-menu"));
    press(&mut a, Btn::A);
    all.push(shot(&mut a, &mut r, "5-game-list"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

#[test]
fn the_list_is_drawn_over_the_shelf_and_over_a_game() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
}
