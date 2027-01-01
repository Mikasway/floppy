//! The check of the games as it is drawn: its row, its bar, its words, its list and its detail,
//! in both themes, both languages and at each width. On its own: the style and the language are
//! the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::sync::atomic::Ordering;

use common::{app_booting_at, tmp_root_with_carts, wait_for_check, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::check_games_faces::CheckSync;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, CardCheck, CardReport, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};

use slot_ui::QuickRow;
use tempfile::TempDir;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// The card of the mock-up: a BIOS forty games lack, discs in pieces, an empty file.
fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Fusion"]);
    let put = |rel: &str, bytes: &[u8]| {
        let path = d.path().join("Games").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    for n in 0..40 {
        put(&format!("NEOGEO/Metal Slug {n}.neo"), b"neo");
    }
    let sheet = |first: &str, second: &str| {
        format!("FILE \"{first}\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"{second}\" BINARY\n  TRACK 02 AUDIO\n")
    };
    let ff = "Final Fantasy VII (France)";
    put(
        &format!("PS1/{ff}.m3u"),
        format!("{ff} (Disc 1).chd\n{ff} (Disc 2).chd\n").as_bytes(),
    );
    put("PS1/Crash Bandicoot (Europe).chd", b"not a disc");
    put("GBA/Pokemon Emerald (France).gba", b"");
    let rayman = [
        "Rayman (Europe) (Track 01).bin",
        "Rayman (Europe) (Track 02).bin",
    ];
    put(
        "PS1/Rayman (Europe).cue",
        sheet(rayman[0], rayman[1]).as_bytes(),
    );
    put(&format!("PS1/{}", rayman[0]), b"data");
    d
}

fn check(lang: Lang, light: bool, panel: (u32, u32)) {
    let pixel = true;
    let what = format!(
        "{}-{}-{}",
        if light { "light" } else { "dark" },
        if lang == Lang::Fr { "fr" } else { "en" },
        panel.0
    );
    let d = card();
    let state = SlotState {
        clock_set: true,
        language: match lang {
            Lang::Fr => Language::French,
            Lang::En => Language::English,
        },
        language_picked: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);

    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    if light {
        let [back, front] = [slot_ui::slot_back_light(), slot_ui::slot_front_light()]
            .map(|p| r.tex(slot_ui::OUT_W, p.len() as u32 / 4 / slot_ui::OUT_W, p.to_vec()));
        a.set_slot_faces(back, front);
    }
    let mut faces = CheckSync::default();
    let mut shot = |a: &mut App, r: &mut Raster, name: &str| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
        faces.sync(a, r);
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

    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::System) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    while a.quick_menu() != Some(QuickRow::CheckGames) {
        press(&mut a, Btn::Down);
    }
    let menu = shot(&mut a, &mut r, "1-menu");
    press(&mut a, Btn::A);
    a.check_games_mut().start(|stop, progress| {
        progress(120, 340);
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        CardCheck::Stopped
    });
    while a.check_games().words().len() < 2 {
        a.update(0.025);
    }
    let running = shot(&mut a, &mut r, "2-running");
    press(&mut a, Btn::B);
    let stopped = shot(&mut a, &mut r, "7-stopped");
    assert!(
        menu == stopped,
        "{what}: B does not give the menu back as it was"
    );
    press(&mut a, Btn::A);
    wait_for_check(&mut a);
    let list = shot(&mut a, &mut r, "4-list");
    press(&mut a, Btn::A);
    let detail = shot(&mut a, &mut r, "5-detail");
    press(&mut a, Btn::B);
    assert!(
        list == shot(&mut a, &mut r, "4-list"),
        "{what}: the list came back changed"
    );
    let mut said = |a: &mut App, r: &mut Raster, name: &str, end: CardCheck| {
        a.check_games_mut().start(|_, _| end);
        wait_for_check(a);
        shot(a, r, name)
    };
    let done = |games| {
        CardCheck::Done(CardReport {
            games,
            ..CardReport::default()
        })
    };
    let well = said(&mut a, &mut r, "3-well", done(340));
    let lost = said(&mut a, &mut r, "6-lost", CardCheck::Unreadable);
    let none = said(&mut a, &mut r, "8-none", done(0));
    std::fs::remove_dir_all(d.path().join("Games/NEOGEO")).unwrap();
    let game = |mark: &str| format!("Pok{mark}mon Collection (France) (Track 01).bin");
    let sheet = format!("FILE \"{}\" BINARY\n  TRACK 01 MODE2/2352\n", game("e\u{301}"));
    let folder = d.path().join("Games/PS1");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Pokemon Collection (France).cue"), sheet).unwrap();
    std::fs::write(folder.join(game("\u{e9}")), b"data").unwrap();
    std::fs::remove_file(d.path().join("Games/GBA/Pokemon Emerald (France).gba")).unwrap();
    press(&mut a, Btn::B);
    press(&mut a, Btn::A);
    wait_for_check(&mut a);
    press(&mut a, Btn::A);
    let told = shot(&mut a, &mut r, "9-repair-told");
    press(&mut a, Btn::A);
    let preview = shot(&mut a, &mut r, "10-repair-preview");
    press(&mut a, Btn::A);
    let asked = shot(&mut a, &mut r, "11-repair-asked");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    let repaired = shot(&mut a, &mut r, "12-repaired");
    let all = [menu, running, list, detail, well, lost, none, told, preview, asked, repaired];
    for pair in all.windows(2) {
        assert!(pair[0] != pair[1], "{what}: two screens look the same");
    }
}

#[test]
fn each_page_of_the_check_is_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for light in [false, true] {
                check(lang, light, panel);
            }
        }
    }
}
