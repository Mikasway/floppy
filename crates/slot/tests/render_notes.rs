//! The notes as they are drawn over a game: their row, their list, the keyboard and its refusal,
//! in both styles, both languages and at each width. On its own: the style and the language are
//! the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{tmp_root_with_carts, StubSnapshot};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::{App, Phase};
use slot::notes_faces::NotesSync;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, clock_legend_faces, footer_ink, keyboard_faces, Draw, QuickRow};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// A bright game, the hard case for the words over it, in the place of the core's picture.
fn over_a_game(out: Vec<Draw>, (w, h): (u32, u32)) -> Vec<Draw> {
    let (tw, th) = (w as f32 / 8.0, h as f32 / 6.0);
    let tiles = (0..48).map(|i| {
        let (x, y) = (i % 8, i / 8);
        let colour = match (y, (x + y) % 2) {
            (0..=3, 0) => [0.55, 0.85, 1.0, 1.0],
            (0..=3, _) => [1.0, 1.0, 1.0, 1.0],
            (_, 0) => [0.45, 0.9, 0.35, 1.0],
            _ => [1.0, 0.9, 0.6, 1.0],
        };
        Draw::Rect {
            x: x as f32 * tw,
            y: y as f32 * th,
            w: tw,
            h: th,
            colour,
        }
    });
    let tiles: Vec<Draw> = tiles.collect();
    out.into_iter()
        .flat_map(|d| {
            if matches!(d, Draw::Game) {
                tiles.clone()
            } else {
                vec![d]
            }
        })
        .collect()
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    let state = SlotState {
        cart: Some("Emerald".into()),
        clock_set: true,
        pixel_ui: pixel,
        language: if fr {
            Language::French
        } else {
            Language::English
        },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    a.set_game_ready(true);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts
        .iter()
        .map(cart_face)
        .map(|f| r.tex(f.w, f.h, f.rgba))
        .collect();
    a.set_faces(carts);
    let clock = [false, true].map(|light| {
        clock_legend_faces(footer_ink(light)).map(|f| {
            let (tex, w, _) = up(&mut r, f);
            (tex, w)
        })
    });
    a.set_clock_legend_faces(clock);
    let mut faces = NotesSync::default();
    let mut shot = |a: &mut App, name: &str, wait: u64| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
        a.tick_ms(a.now() + wait);
        faces.sync(a, &mut r);
        let keys = a.keyboard().map(|kb| {
            keyboard_faces(kb, a.canvas(), a.light()).upload(|f| r.tex(f.w, f.h, f.rgba.clone()))
        });
        a.set_keyboard_tex(keys);
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(&mut r, &over_a_game(out, size), size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Notes] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::More {
            press(&mut a, Btn::A);
        }
    }
    let menu = shot(&mut a, "1-menu", 0);
    press(&mut a, Btn::A);
    let bare = shot(&mut a, "2-no-note", 0);
    press(&mut a, Btn::B);
    let back = shot(&mut a, "1-menu", 0);
    assert!(
        menu == back,
        "{what}: B does not give the menu back as it was"
    );

    let long = "w".repeat(81);
    let notes = match fr {
        true => [
            "Code du coffre : 4512",
            "Mot de passe : gT7m Qx2a",
            "Revenir au phare avec la lampe et parler au gardien avant la nuit",
            "Donjon 3 : clé sous le pont",
        ],
        false => [
            "Chest code: 4512",
            "Password: gT7m Qx2a",
            "Go back to the lighthouse with the lamp and talk to the keeper at night",
            "Dungeon 3: key under the bridge",
        ],
    };
    let file = d.path().join("Notes/GBA/Emerald.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("{}\n{long}\n5\n6\n", notes.join("\n"))).unwrap();
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    let list = shot(&mut a, "4-list", 0);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    let start = shot(&mut a, "5-long", 0);
    // On its way: the name goes to its end and back, a longer wait can land on the start again.
    let end = shot(&mut a, "5-long-scrolled", 1_000);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    let read_only = shot(&mut a, "7-from-a-computer", 0);
    for _ in 0..4 {
        press(&mut a, Btn::Up);
    }
    press(&mut a, Btn::A);
    let keys = shot(&mut a, "3-keyboard", 0);
    a.apply(Action::QuickMenu);
    let help = shot(&mut a, "3-keyboard-help", 0);
    press(&mut a, Btn::B);
    std::fs::rename(d.path().join("Notes"), d.path().join("Aside")).unwrap();
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::X);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert!(
        a.keyboard().is_some_and(|kb| kb.alert()),
        "{what}: the refusal is not told"
    );
    let refused = shot(&mut a, "6-not-saved", 0);

    let all = [menu, bare, list, start, end, read_only, keys, help, refused];
    for (i, one) in all.iter().enumerate() {
        assert!(
            !all[..i].contains(one),
            "{what}: screen {i} looks like one before"
        );
    }
}

#[test]
fn each_page_of_the_notes_is_drawn() {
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
