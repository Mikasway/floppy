//! The notes of the game in front as they are drawn from the shelf: their row, their list, the
//! keyboard and its refusal, in both styles, both languages and at each width. On its own: the
//! style and the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::notes_faces::NotesSync;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, clock_legend_faces, footer_ink, keyboard_faces, QuickRow};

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
    let mut a = App::boot(d.path());
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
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
            let px = shoot(&mut r, &out, size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::GameNotes] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::System {
            press(&mut a, Btn::A);
        }
    }
    let menu = shot(&mut a, "1-menu", 0);
    press(&mut a, Btn::A);
    let bare = shot(&mut a, "2-no-note", 0);
    press(&mut a, Btn::B);
    let back = shot(&mut a, "1-menu", 0);
    assert!(menu == back, "{what}: B does not give the menu back as it was");

    let notes = match fr {
        true => "Code du coffre : 4512\nMot de passe : gT7m Qx2a\nRevenir au phare avec la lampe et parler au gardien avant la nuit\n",
        false => "Chest code: 4512\nPassword: gT7m Qx2a\nGo back to the lighthouse with the lamp and talk to the keeper at night\n",
    };
    let file = d.path().join("Notes/GBA/Emerald.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("{notes}{}\n5\n6\n7\n8\n", "w".repeat(81))).unwrap();
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    let list = shot(&mut a, "3-list", 0);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    let start = shot(&mut a, "4-long", 0);
    let end = shot(&mut a, "4-long-scrolled", 1_000);
    press(&mut a, Btn::Down);
    let read_only = shot(&mut a, "5-from-a-computer", 0);
    for _ in 0..3 {
        press(&mut a, Btn::Up);
    }
    press(&mut a, Btn::A);
    let keys = shot(&mut a, "6-keyboard", 0);
    std::fs::rename(d.path().join("Notes"), d.path().join("Aside")).unwrap();
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::X);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_some_and(|kb| kb.alert()), "{what}: the refusal is not told");
    let refused = shot(&mut a, "7-not-saved", 0);

    let all = [menu, bare, list, start, end, read_only, keys, refused];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

#[test]
fn each_page_of_the_notes_is_drawn_from_the_shelf() {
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
