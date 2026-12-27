mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::App;
use slot_input::Btn;
use slot_store::{write_slot_state, Platform, Recent, SlotState};
use slot_ui::{Draw, Emblem, TexId};
use tempfile::TempDir;

const AOS: &str = "Castlevania - Aria of Sorrow (Europe) (En,Fr,De)";
const HOD: &str = "Castlevania - Harmony of Dissonance (Europe)";
const GS: &str = "Golden Sun (France)";
const GS2: &str = "Golden Sun - L'Age Perdu (France)";

const HEADER: TexId = TexId::from_raw(91);
const TITLE: TexId = TexId::from_raw(92);
const NAME: TexId = TexId::from_raw(93);

fn game(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

/// Show All: Recents, Favorites, Completed, Castlevania, Golden Sun, then the console.
fn wall() -> (TempDir, App) {
    let d = tmp_root_with_carts(&[AOS, HOD, GS, GS2, "Apotris"]);
    let config = d.path().join("Config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("series.txt"), "Finished Games\nCastlevania\nGolden Sun\n").unwrap();
    let a = boot(
        d.path(),
        SlotState {
            clock_set: true,
            show_titles: true,
            finished: vec![game(GS)],
            favorites: vec![game("Apotris")],
            recents: vec![game(HOD)],
            show_recents: true,
            ..SlotState::default()
        },
    );
    (d, a)
}

fn boot(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &state).unwrap();
    App::boot(root)
}

/// R1 goes along the row, R2 down a stack (Favorites and the auto shelves share one).
fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..8 {
        for _ in 0..8 {
            if a.shelf_platform_name() == Some(shelf) {
                return;
            }
            common::through(a, Btn::R2);
        }
        common::through(a, Btn::R1);
    }
    panic!("never reached the {shelf} shelf");
}

fn drawn(a: &App, tex: TexId) -> Option<(f32, f32)> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter().find_map(|d| match *d {
        Draw::Tex { tex: t, y, alpha, .. } if t == tex => Some((y, alpha)),
        _ => None,
    })
}

#[test]
fn a_series_and_completed_have_a_header_the_other_shelves_none() {
    let (_d, mut a) = wall();
    for (shelf, want) in [
        ("Castlevania", Some(("Castlevania", Some(Emblem::Castlevania)))),
        ("Completed", Some(("Completed", Some(Emblem::Finished)))),
        ("Golden Sun", Some(("Golden Sun", None))),
        ("Favorites", None),
        ("Recents", None),
        ("Game Boy Advance", None),
    ] {
        go_to(&mut a, shelf);
        let header = a.series_header_view();
        let actual = header.as_ref().map(|(name, emblem)| (name.as_str(), *emblem));
        assert_eq!(actual, want, "on {shelf}");
    }
}

#[test]
fn the_header_is_drawn_at_the_top_of_an_auto_shelf_only() {
    let (_d, mut a) = wall();
    a.set_series_header_face(Some((HEADER, 300, slot_ui::HEADER_H)));
    go_to(&mut a, "Castlevania");
    assert_eq!(drawn(&a, HEADER), Some((0.0, 1.0)), "no header on a series");
    for shelf in ["Favorites", "Recents", "Game Boy Advance"] {
        go_to(&mut a, shelf);
        assert_eq!(drawn(&a, HEADER), None, "a header on {shelf}");
    }
}

#[test]
fn on_an_auto_shelf_the_game_s_title_shows_at_once_and_no_shelf_name() {
    let (_d, mut a) = wall();
    go_to(&mut a, "Castlevania");
    assert_eq!(a.slot_text(), None, "the shelf's name is in the header now");
    assert!(a.title_text().is_some());
    a.set_shelf_title_face(TITLE, 200, slot_ui::TITLE_LINE_H);
    a.update(1.0 / 60.0);
    assert_eq!(drawn(&a, TITLE).map(|(_, alpha)| alpha), Some(1.0), "the title waited");
}

#[test]
fn on_an_auto_shelf_with_titles_off_nothing_shows_below() {
    let d = tmp_root_with_carts(&[AOS, HOD, "Apotris"]);
    let config = d.path().join("Config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("series.txt"), "Castlevania\n").unwrap();
    let mut a = boot(
        d.path(),
        SlotState {
            clock_set: true,
            show_titles: false,
            ..SlotState::default()
        },
    );
    go_to(&mut a, "Castlevania");
    assert_eq!(a.slot_text(), None);
    assert_eq!(a.title_text(), None);
}

#[test]
fn elsewhere_the_shelf_name_shows_first_and_the_title_waits() {
    let (_d, mut a) = wall();
    go_to(&mut a, "Game Boy Advance");
    let name = a.slot_text().unwrap_or_default();
    assert!(name.starts_with("Game Boy Advance"), "{name}");
    a.set_shelf_platform_face(NAME, 120, slot_ui::TITLE_LINE_H);
    a.set_shelf_title_face(TITLE, 200, slot_ui::TITLE_LINE_H);
    a.update(1.0 / 60.0);
    a.update(0.5);
    assert!(drawn(&a, NAME).is_some_and(|(_, alpha)| alpha > 0.0), "no shelf name");
    assert_eq!(drawn(&a, TITLE).map_or(0.0, |(_, alpha)| alpha), 0.0, "the title did not wait");
}

#[test]
fn a_jump_to_a_letter_on_an_auto_shelf_shows_the_title_at_once_as_a_step_does() {
    let d = tmp_root_with_carts(&[
        "Legend of Zelda, The - The Minish Cap (Europe)",
        "Zelda - Classic NES Series (Europe)",
        "Apotris",
    ]);
    let config = d.path().join("Config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("series.txt"), "The Legend of Zelda\n").unwrap();
    let mut a = boot(
        d.path(),
        SlotState {
            clock_set: true,
            show_titles: true,
            ..SlotState::default()
        },
    );
    go_to(&mut a, "The Legend of Zelda");
    let before = a.selected_stem().map(str::to_string);
    a.apply(slot_input::Action::GbaDown(Btn::Down));
    a.apply(slot_input::Action::GbaUp(Btn::Down));
    assert_ne!(a.selected_stem().map(str::to_string), before, "the jump went nowhere");
    assert_eq!(a.slot_text(), None, "a letter in the slot on an auto shelf");
    a.set_shelf_title_face(TITLE, 200, slot_ui::TITLE_LINE_H);
    a.update(1.0 / 60.0);
    assert_eq!(drawn(&a, TITLE).map(|(_, alpha)| alpha), Some(1.0), "the title waited");
}

const PLATE: TexId = TexId::from_raw(94);
const LONG: &str = "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";

fn rect(a: &App, tex: TexId) -> Option<[f32; 4]> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter().find_map(|d| match *d {
        Draw::Tex { tex: t, x, y, w, h, .. } if t == tex => Some([x, y, w, h]),
        _ => None,
    })
}

/// One frame of the frontend's syncs, in its order: the counter's face for `count`, then the
/// header (a long name) set for the room its key gives.
fn sync_frame(a: &mut App, (unlocked, total): (u32, u32)) {
    let face = slot_ui::trophy_plate_face(unlocked, total, None);
    let plate = slot::achievements::Plate {
        unlocked,
        total,
        sparkle: None,
    };
    a.achievements_mut().pose_plate(plate, (PLATE, face.w, face.h));
    sync_header(a);
}

fn sync_header(a: &mut App) {
    let key = slot::series_header_faces::HeaderKey::of(a).expect("an auto shelf");
    let face = slot_ui::series_header_face(LONG, key.emblem, key.canvas_w as f32);
    a.set_series_header_face(Some((HEADER, face.w, face.h)));
}

#[test]
fn after_one_sync_the_counter_shows_beside_a_long_header_never_over_it() {
    let (_d, mut a) = wall();
    go_to(&mut a, "Castlevania");
    // "7 / 12" then the wider "12 / 112": each frame, both drawn, apart.
    for count in [(7, 12), (12, 112), (7, 12)] {
        sync_frame(&mut a, count);
        let header = rect(&a, HEADER).expect("the header");
        let plate = rect(&a, PLATE).unwrap_or_else(|| panic!("no counter for {count:?}"));
        assert_eq!((plate[1], header[1]), (0.0, 0.0));
        assert!(header[0] + header[2] < plate[0], "{count:?}: {header:?} meets {plate:?}");
    }
    // The header still set for the narrower counter (the syncs the other way round): the
    // counter is hidden that frame rather than drawn over it.
    sync_frame(&mut a, (7, 12));
    let face = slot_ui::trophy_plate_face(12, 112, None);
    let plate = slot::achievements::Plate {
        unlocked: 12,
        total: 112,
        sparkle: None,
    };
    a.achievements_mut().pose_plate(plate, (PLATE, face.w, face.h));
    assert!(rect(&a, HEADER).is_some());
    assert_eq!(rect(&a, PLATE), None, "drawn over a header set for a narrower counter");
}

#[test]
fn while_selecting_on_an_auto_shelf_the_header_keeps_no_room_for_the_hidden_counter() {
    let (_d, mut a) = wall();
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, slot_input::SELECT_HOLD_MS + 200);
    assert!(a.edit().is_some(), "no selection on the console's shelf");
    // A selection goes on along the row, onto the auto shelves.
    let mut steps = 0;
    while a.series_header_view().is_none() {
        common::through(&mut a, if steps % 8 == 7 { Btn::R1 } else { Btn::R2 });
        steps += 1;
        assert!(steps < 64, "never reached an auto shelf while selecting");
    }
    assert!(a.edit().is_some());
    sync_frame(&mut a, (12, 38));
    assert_eq!(rect(&a, PLATE), None, "the counter shows while selecting");
    assert_eq!(a.shown_trophy_plate(), None);
    let key = slot::series_header_faces::HeaderKey::of(&a).unwrap();
    assert_eq!(key.canvas_w, a.canvas().w as u32, "room kept for a counter not shown");
}

/// In Visibility, a series keeps the top of the screen for its name: with a hidden game and a
/// shown one both checked, Favorites says Show up there, a series does not.
#[test]
fn visibility_leaves_the_name_of_a_series_alone() {
    let (_d, mut a) = wall();
    let show = TexId::from_raw(95);
    let mut legends = [(TexId::from_raw(94), 80); 7];
    legends[5] = (show, 80);
    a.set_picking_faces([legends; 2]);
    go_to(&mut a, "Favorites");
    common::hold(&mut a, Btn::Select, 800);
    common::through(&mut a, Btn::Select);
    let quiet = |a: &mut App| {
        let now = a.now();
        a.tick_ms(now + 2_000);
    };
    go_to(&mut a, "Golden Sun");
    for btn in [Btn::A, Btn::X, Btn::A, Btn::Right, Btn::A] {
        common::through(&mut a, btn);
        quiet(&mut a);
    }
    assert_eq!(a.picked_count(), Some(2), "one hidden, one shown");
    assert_eq!(drawn(&a, show), None, "Show stands on the name of the series");
    go_to(&mut a, "Favorites");
    quiet(&mut a);
    assert!(drawn(&a, show).is_some(), "Favorites has room for Show");
}

/// The opacity of each band laid over the top of the screen.
fn top_bands(a: &App) -> Vec<f32> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, y, w, h, colour } => {
                let band = (x, y, w) == (0.0, 0.0, a.canvas().w) && (slot_ui::PLATE_H..200.0).contains(&h);
                band.then_some(colour[3])
            }
            _ => None,
        })
        .collect()
}

/// The top of a console's shelf in Visibility is a plate, and a message or the volume shows on a
/// plate of its own: together they stay as dark as one, while the words are there, while they
/// fade and once they are gone.
#[test]
fn the_plate_of_visibility_is_as_dark_whatever_is_said_on_it() {
    let (_d, mut a) = wall();
    a.set_picking_faces([[(TexId::from_raw(94), 80); 7]; 2]);
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    let mut wrong = Vec::new();
    for (what, action) in [
        ("Visibility opens", Some(Btn::Select)),
        ("the shelf is hidden", Some(Btn::Start)),
        ("the volume", None),
    ] {
        let from = a.now();
        match action {
            Some(btn) => common::through(&mut a, btn),
            None => a.apply(slot_input::Action::VolumeUp),
        }
        let mut faded = 0;
        while a.now() < from + 2_500 {
            let bands = top_bands(&a);
            let dark = 1.0 - bands.iter().map(|b| 1.0 - b).product::<f32>();
            if (dark - slot_ui::PLATE[3]).abs() > 0.002 {
                wrong.push(format!("{what}, {} ms: {dark}", a.now() - from));
            }
            faded += usize::from(bands.iter().any(|b| (0.01..0.71).contains(b)));
            let now = a.now();
            a.tick_ms(now + 16);
        }
        assert!(faded > 0, "{what}: no fade was seen");
    }
    assert!(wrong.is_empty(), "{} times, first {:?}", wrong.len(), &wrong[..wrong.len().min(3)]);
}
