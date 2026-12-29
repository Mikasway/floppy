//! A wall with no game on it says why, and what to do about it.

mod common;

use std::path::Path;

use common::{hold, through, tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot::empty_shelf::EmptyShelf;
use slot_input::Btn;
use slot_store::{write_slot_state, KidMode, Platform, Recent, ShelfMode, SlotState, Visibility};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{Draw, TexId, Toast};

fn boot(root: &Path, kid_mode: KidMode) -> App {
    write_slot_state(root, &SlotState { clock_set: true, kid_mode, ..SlotState::default() }).unwrap();
    App::boot(root)
}

/// Every game of the card hidden by hand, or every shelf: older versions let both happen.
fn hide_all(root: &Path, shelves: bool) {
    let mut hidden = Visibility::default();
    for cart in slot_store::scan(root).unwrap() {
        match shelves {
            true => hidden.set_shelf(if cart.platform == Platform::Gb { "gb" } else { "gba" }, true),
            false => hidden.set_game(&Recent { platform: cart.platform, stem: cart.stem.clone() }, true),
        }
    }
    hidden.save(root).unwrap();
}

/// Where the message is drawn, if it is.
fn drawn(a: &App) -> Option<[f32; 4]> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter().find_map(|d| match *d {
        Draw::Tex { x, y, w, h, tex, .. } if tex == TexId::from_raw(9500) => Some([x, y, w, h]),
        _ => None,
    })
}

#[test]
fn a_card_with_no_game_says_how_to_add_some() {
    let d = tmp_root_with_carts(&[]);
    let mut a = boot(d.path(), KidMode::Off);
    assert_eq!(a.empty_shelf(), Some(EmptyShelf::NoGames));
    a.set_empty_shelf_face(Some((TexId::from_raw(9500), 401, 121)));
    for panel in [(640, 480), (720, 480), (1024, 768)] {
        a.set_panel(panel);
        let [x, y, w, h] = drawn(&a).expect("the message is on the wall");
        let canvas = a.canvas();
        assert_eq!((w, h), (401.0, 121.0), "at its own size");
        assert!((x + w / 2.0 - canvas.w / 2.0).abs() <= 1.0, "{panel:?}: centred");
        assert!(y >= 0.0 && y + h <= canvas.h - slot_ui::MOUTH_H, "{panel:?}: above the bar");
        assert_eq!((x.fract(), y.fract()), (0.0, 0.0), "on whole pixels");
    }
    // The selection and Visibility leave it there: it is still true.
    hold(&mut a, Btn::Select, 800);
    assert!(drawn(&a).is_some());
    through(&mut a, Btn::Select);
    assert!(drawn(&a).is_some());
}

#[test]
fn a_shelf_with_games_says_nothing() {
    let d = tmp_root_with_carts(&["Apotris"]);
    let mut a = boot(d.path(), KidMode::Off);
    a.set_empty_shelf_face(Some((TexId::from_raw(9500), 401, 121)));
    assert_eq!(a.empty_shelf(), None);
    assert_eq!(drawn(&a), None, "a face left from an empty wall is not drawn");
}

/// The keys the message names lead back to the games, from either way of hiding them all.
#[test]
fn a_wall_all_hidden_says_how_to_get_back_and_it_works() {
    for shelves in [false, true] {
        let d = tmp_root_with_carts(&["Apotris"]);
        write_gb_cart(&d, "Catrap", "CATRAP");
        hide_all(d.path(), shelves);
        let mut a = boot(d.path(), KidMode::Off);
        assert_eq!(a.empty_shelf(), Some(EmptyShelf::AllHidden), "shelves={shelves}");
        hold(&mut a, Btn::Select, 800);
        assert_eq!(a.empty_shelf(), Some(EmptyShelf::AllHidden), "shelves={shelves}");
        through(&mut a, Btn::Select);
        assert_eq!(a.empty_shelf(), None, "shelves={shelves}");
        assert!(!a.shelf_stems().is_empty(), "shelves={shelves}: Visibility opens on a shelf");
        if shelves {
            through(&mut a, Btn::Start);
        } else {
            through(&mut a, Btn::A);
            through(&mut a, Btn::Y);
        }
        through(&mut a, Btn::B);
        assert!(!a.shelf_stems().is_empty(), "shelves={shelves}: back on the wall");
    }
}

/// A card emptied of its games keeps the file that hid them: it is not "all hidden".
#[test]
fn games_hidden_then_gone_are_no_games() {
    let d = tmp_root_with_carts(&[]);
    let mut hidden = Visibility::default();
    hidden.set_game(&Recent { platform: Platform::Gba, stem: "Apotris".into() }, true);
    hidden.set_shelf("gba", true);
    hidden.save(d.path()).unwrap();
    assert_eq!(boot(d.path(), KidMode::Off).empty_shelf(), Some(EmptyShelf::NoGames));
}

/// Kid Mode keeps Settings and Visibility shut: the message does not send there.
#[test]
fn kid_mode_is_not_sent_where_it_cannot_go() {
    let d = tmp_root_with_carts(&["Apotris"]);
    hide_all(d.path(), false);
    let a = boot(d.path(), KidMode::Shelves);
    assert_eq!(a.empty_shelf_words(), Some(&["All games are hidden"][..]));
    let d = tmp_root_with_carts(&[]);
    let said = boot(d.path(), KidMode::Shelves).empty_shelf_words().unwrap();
    assert!(said.iter().all(|line| !line.contains("Gamebit")), "{said:?}");
    let said = boot(d.path(), KidMode::Off).empty_shelf_words().unwrap();
    assert!(said.iter().any(|line| line.contains("Gamebit")), "{said:?}");
}

/// A collection with the one game.
fn collection_of_one(root: &std::path::Path) {
    std::fs::create_dir_all(root.join("Collections")).unwrap();
    std::fs::write(root.join("Collections/Solo.txt"), "gba/Golden Sun (France)\n").unwrap();
}

/// Collections alone on the wall, and none with a game: from the start, or once its last game
/// is hidden. Hiding is not refused there, the consoles' shelves still have games.
#[test]
fn collections_mode_with_no_collection_says_so() {
    let d = tmp_root_with_carts(&["Golden Sun (France)", "Golden Sun - L'Age Perdu (France)"]);
    collection_of_one(d.path());
    let state = SlotState { clock_set: true, shelf_mode: ShelfMode::Collections, ..SlotState::default() };
    let favorites = vec![Recent { platform: Platform::Gba, stem: "Golden Sun (France)".into() }];
    write_slot_state(d.path(), &SlotState { favorites, ..state.clone() }).unwrap();
    let mut a = App::boot(d.path());
    common::to_shelf(&mut a, "favorites");
    assert_eq!(a.shelf_stems(), ["Golden Sun (France)"], "on Favorites, beside the collection");
    hold(&mut a, Btn::Select, 800);
    through(&mut a, Btn::Select);
    through(&mut a, Btn::X);
    assert_eq!(a.collection_said().map(|(_, said)| said), Some("Games hidden"));
    through(&mut a, Btn::B);
    assert!(a.shelf_stems().is_empty(), "still there: {:?}", a.shelf_stems());
    assert!(a.empty_shelf().is_none() && a.wall_view().is_some(), "the emptied collection is still on the wall");

    let d = tmp_root_with_carts(&["Apotris"]);
    write_slot_state(d.path(), &state).unwrap();
    assert_eq!(App::boot(d.path()).empty_shelf(), Some(EmptyShelf::NoCollections));
}

/// The consoles hidden, a collection alone keeps the wall: hiding its game would take it away with
/// the last shelf, and is refused.
#[test]
fn a_collection_keeps_its_game_when_it_is_the_last_shelf() {
    let d = tmp_root_with_carts(&["Golden Sun (France)", "Golden Sun - L'Age Perdu (France)"]);
    let mut hidden = Visibility::default();
    hidden.set_shelf("gba", true);
    hidden.save(d.path()).unwrap();
    collection_of_one(d.path());
    let favorites = vec![Recent { platform: Platform::Gba, stem: "Golden Sun (France)".into() }];
    write_slot_state(d.path(), &SlotState { clock_set: true, favorites, ..SlotState::default() }).unwrap();
    let mut a = App::boot(d.path());
    common::to_shelf(&mut a, "favorites");
    assert_eq!(a.shelf_stems(), ["Golden Sun (France)"], "on Favorites");
    hold(&mut a, Btn::Select, 800);
    through(&mut a, Btn::Select);
    through(&mut a, Btn::X);
    assert_eq!(a.collection_said().map(|(_, said)| said), Some("Keep one shelf visible"));
    assert!(!Visibility::load(d.path()).has_hidden_games());
}

/// GBA and GBA Video share a seat on the wall: hiding one, its shelf or its games, lands on the
/// other, never on an empty wall.
#[test]
fn hiding_gba_or_its_video_lands_on_the_other() {
    for (key, other) in [(Btn::Start, "Shrek"), (Btn::X, "Shrek"), (Btn::Start, "Apotris"), (Btn::X, "Apotris")] {
        let d = tmp_root_with_carts(&["Apotris"]);
        let gbav = d.path().join("Games").join(Platform::Gbav.dir_name());
        std::fs::create_dir_all(&gbav).unwrap();
        std::fs::write(gbav.join("Shrek.gba"), vec![0u8; 0x100]).unwrap();
        let state = SlotState { clock_set: true, gba_video: other == "Apotris", ..SlotState::default() };
        write_slot_state(d.path(), &state).unwrap();
        let mut a = App::boot(d.path());
        for _ in 0..3 {
            if a.shelf_stems() != [other] {
                break;
            }
            through(&mut a, Btn::R1);
            a.apply(slot_input::Action::NextCollection);
        }
        assert_ne!(a.shelf_stems(), [other], "{key:?} {other}");
        hold(&mut a, Btn::Select, 800);
        through(&mut a, Btn::Select);
        through(&mut a, key);
        through(&mut a, Btn::B);
        assert_eq!(a.shelf_stems(), [other], "{key:?}: the wall is left empty");
    }
}

/// Every line whole, at its full size, inside the margins of the narrowest screen, in both styles
/// and languages. Pixel mode and the language are global: this runs again in a process of its own.
#[test]
fn every_line_fits_at_its_own_size() {
    const ALONE: &str = "SLOT_EMPTY_SHELF_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["every_line_fits_at_its_own_size", "--exact", "--nocapture"])
            .env(ALONE, "1")
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        let told = String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success() && said.contains("1 passed"), "{said}{told}");
        println!("{said}");
        return;
    }
    const ROOM: u32 = 640 - 2 * 32;
    let whys = [EmptyShelf::NoGames, EmptyShelf::AllHidden, EmptyShelf::NoCollections, EmptyShelf::NoKidGames];
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            slot_ui::text::set_pixel(pixel);
            let font = slot_ui::text::label_font().unwrap();
            for why in whys {
                for (i, line) in why.words(false).iter().enumerate() {
                    let shown = tr(line);
                    assert!(lang == Lang::En || shown != *line, "{line:?} has no French");
                    let px = if i == 0 { 30.0 } else { 24.0 };
                    let full = slot_ui::lettering::fit(font, &shown, 4096.0, 1, px, px);
                    let want = slot_ui::lettering::width(font, &full, &full.lines[0]).ceil() as u32;
                    // The menus' face has a pad on each side.
                    let pad = if i == 0 { 2 * slot_ui::MENU_PAD } else { 0 };
                    let got = slot_ui::empty_shelf_line(i, line).w - pad;
                    println!("{lang:?} pixel={pixel} {shown}: {got} px of {ROOM}, {want} at {px}");
                    if got.abs_diff(want) > 2 || got > ROOM {
                        wrong.push(format!("{lang:?} pixel={pixel} {shown}: {got} px, {want} at {px}"));
                    }
                }
                let face = slot_ui::empty_shelf_face(why.words(false));
                assert!(face.w <= ROOM + 4 * slot_ui::MENU_PAD, "{why:?}: {} px", face.w);
            }
            let toast = slot_ui::toast_face_text(Toast::Collection, &tr("Keep one shelf visible"));
            println!("{lang:?} pixel={pixel} toast: {} px", toast.w);
            assert!(toast.w <= ROOM, "{} px of toast", toast.w);
        }
    }
    slot_ui::text::set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
