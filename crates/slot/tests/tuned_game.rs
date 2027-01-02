//! "Tuned for this game", as the player meets it: on the page of the game's screen, and in the
//! settings PPSSPP starts with.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{reach, tmp_root_with_carts};
use picture::{dress_with_pages, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::tuned::Tuned;
use slot_input::{Action, Btn};
use slot_store::{Platform, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

/// A made-up game: no real one has this number.
static MADE: [Tuned; 1] =
    [Tuned { id: "TEST00001", why: "a test", set: &[("Graphics", "FrameSkip", "2")] }];
const INI: &str = "[Graphics]\nFrameSkip = 1\n";
const PLAYERS: &str = "Saves/PSP/SYSTEM/ppsspp.ini";

/// `SLOT_RUN` belongs to the whole process: one test at a time.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn press(app: &mut App, btn: Btn) {
    app.apply(Action::GbaDown(btn));
    app.apply(Action::GbaUp(btn));
}

/// The smallest disc that says its number: its folders and its PARAM.SFO, a sector each.
fn iso(id: &str) -> Vec<u8> {
    let record = |name: &[u8], sector: u32, len: u32| {
        let mut out = vec![0; 33 + name.len() + (name.len() + 1) % 2];
        out[0] = out.len() as u8;
        out[2..6].copy_from_slice(&sector.to_le_bytes());
        out[10..14].copy_from_slice(&len.to_le_bytes());
        out[32] = name.len() as u8;
        out[33..33 + name.len()].copy_from_slice(name);
        out
    };
    let mut sfo = b"\0PSF\x01\x01\0\0".to_vec();
    for word in [36u32, 44, 1, 0, 10, 10, 0] {
        sfo.extend(word.to_le_bytes());
    }
    sfo.extend(format!("DISC_ID\0{id}\0").bytes());
    let mut disc = vec![0; 20 * 2048];
    let mut put = |at: usize, bytes: &[u8]| disc[at..at + bytes.len()].copy_from_slice(bytes);
    put(16 * 2048 + 1, b"CD001");
    put(16 * 2048 + 156, &record(b"\0", 17, 2048));
    put(17 * 2048, &record(b"PSP_GAME", 18, 2048));
    put(18 * 2048, &record(b"PARAM.SFO", 19, sfo.len() as u32));
    put(19 * 2048, &sfo);
    disc
}

fn card() -> TempDir {
    let card = tmp_root_with_carts(&[]);
    for (file, body) in [
        ("Games/PSP/Gamma.iso", iso("TEST00001")),
        ("System/PPSSPP/PPSSPPSDL", b"x".to_vec()),
        ("System/external/psp.sh", b"x".to_vec()),
        ("System/PPSSPP/PSP/SYSTEM/ppsspp.ini", INI.into()),
        (PLAYERS, INI.into()),
    ] {
        let file = card.path().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, body).unwrap();
    }
    let state = SlotState { clock_set: true, ..SlotState::default() };
    slot_store::write_slot_state(card.path(), &state).unwrap();
    card
}

fn on_the_game(card: &TempDir) -> App {
    let mut app = App::boot(card.path());
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    for _ in 0..20 {
        if app.selected_cart().is_some_and(|cart| cart.platform == Platform::Psp) {
            return app;
        }
        app.apply(Action::NextShelf);
    }
    panic!("no PSP shelf");
}

fn open(app: &mut App) {
    app.apply(Action::QuickMenu);
    for row in [QuickRow::Screen, QuickRow::ScreenThisGame, QuickRow::GameTuned] {
        reach(app, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row != QuickRow::GameTuned {
            press(app, Btn::A);
        }
    }
}

fn ini(card: &TempDir) -> String {
    std::fs::read_to_string(card.path().join(PLAYERS)).unwrap()
}

#[test]
fn the_row_is_there_for_a_tuned_game_alone_and_off_stays_off() {
    let _alone = alone();
    let card = card();
    let mut app = on_the_game(&card);
    assert!(app.hidden_rows().contains(&QuickRow::GameTuned), "the shipped table has no such game");
    app.set_tuned_table(&MADE);
    open(&mut app);
    assert_eq!(app.quick_value(QuickRow::GameTuned), Some(QuickValue::On));
    press(&mut app, Btn::Right);
    assert_eq!(app.quick_value(QuickRow::GameTuned), Some(QuickValue::Off));
    drop(app);
    let mut app = on_the_game(&card);
    app.set_tuned_table(&MADE);
    open(&mut app);
    assert_eq!(app.quick_value(QuickRow::GameTuned), Some(QuickValue::Off));
    press(&mut app, Btn::Left);
    assert_eq!(app.quick_value(QuickRow::GameTuned), Some(QuickValue::On));
    drop(app);
    std::fs::write(card.path().join(PLAYERS), INI.replace('1', "0")).unwrap();
    let mut app = on_the_game(&card);
    app.set_tuned_table(&MADE);
    assert!(app.hidden_rows().contains(&QuickRow::GameTuned), "said tuned over the player's own setting");
}

#[test]
fn ppsspp_starts_tuned_and_the_other_games_find_the_settings_as_they_were() {
    let _alone = alone();
    let run = tempfile::tempdir().unwrap();
    std::env::set_var("SLOT_RUN", run.path());
    let card = card();
    let mut app = on_the_game(&card);
    app.set_tuned_table(&MADE);
    press(&mut app, Btn::A);
    for _ in 0..600 {
        app.update(1.0 / 60.0);
        if app.relaunching() {
            break;
        }
    }
    assert!(app.relaunching(), "{:?}", app.phase());
    assert_eq!(ini(&card), INI.replace('1', "2"));
    drop(app);
    let _app = App::boot(card.path());
    assert_eq!(ini(&card), INI);
    std::env::remove_var("SLOT_RUN");
}

#[test]
fn the_page_draws_the_row() {
    let _alone = alone();
    std::env::remove_var("SLOT_LANG");
    let card = card();
    for width in [640, 720] {
        for (lang, name) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
            let mut app = on_the_game(&card);
            app.set_tuned_table(&MADE);
            app.set_panel((width, 480));
            set_lang(lang);
            let mut raster = Raster::new();
            let size = (app.canvas().w as u32, app.canvas().h as u32);
            dress_with_pages(&mut app, &mut raster, size, true, &[&QuickRow::THIS_GAME_SCREEN]);
            let carts = slot_store::scan(card.path()).unwrap().into_iter().map(|cart| {
                let face = slot_ui::cart_face(&cart);
                raster.tex(face.w, face.h, face.rgba)
            });
            app.set_faces(carts.collect());
            open(&mut app);
            let mut images = Vec::new();
            for value in ["on", "off"] {
                for _ in 0..25 {
                    app.update(1.0 / 60.0);
                }
                let mut draw = Vec::new();
                app.draw(&mut draw);
                let image = shoot(&mut raster, &draw, size);
                save_png(&image, size, &format!("tuned-{value}-{name}-{width}"));
                images.push(image);
                press(&mut app, Btn::Right);
            }
            assert_ne!(images[0], images[1], "{name} {width}");
        }
    }
}
