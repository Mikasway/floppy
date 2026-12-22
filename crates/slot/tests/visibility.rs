//! Visibility (Select held, then Select): hide and show games, hide and show shelves. These
//! pin how it behaves, whatever else the shelf editing does.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, Recent, SlotState, Visibility};
use slot_ui::{Draw, TexId};
use tempfile::TempDir;

fn game(platform: Platform, stem: &str) -> Recent {
    Recent {
        platform,
        stem: stem.into(),
    }
}

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Apotris", "Drill Dozer"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .expect("write slot.state");
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..12 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("never reached the {shelf} shelf");
}

fn open_visibility(a: &mut App) {
    common::hold(a, Btn::Select, 800);
    press(a, Btn::Select);
}

fn said(a: &App) -> Option<String> {
    a.collection_said().map(|(_, text)| text.to_string())
}

fn favorites(list: &[(Platform, &str)]) -> SlotState {
    SlotState {
        favorites: list.iter().map(|(p, s)| game(*p, s)).collect(),
        ..SlotState::default()
    }
}

#[test]
fn select_held_then_select_opens_visibility_and_says_so() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    assert!(a.edit().is_some());
    assert_eq!(a.picked_count(), Some(1), "the cart in front starts checked");
    press(&mut a, Btn::Select);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    assert!(a.edit().is_some());
}

#[test]
fn x_hides_the_checked_games_everywhere_and_writes_the_file() {
    let d = card();
    let mut a = boot_with(
        d.path(),
        favorites(&[(Platform::Gba, "Apotris"), (Platform::Gb, "Catrap")]),
    );
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.selected_stem(), Some("Apotris"));
    open_visibility(&mut a);
    press(&mut a, Btn::X);
    assert_eq!(said(&a).as_deref(), Some("Games hidden"));
    assert_eq!(a.picked_count(), Some(0), "the checks are cleared once hidden");
    assert!(Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
    // Still on the shelf while Visibility is open.
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    go_to(&mut a, "Favorites");
    assert_eq!(a.shelf_stems(), ["Catrap"]);
    assert_eq!(slot_store::scan(d.path()).unwrap().len(), 3, "no ROM removed");
}

#[test]
fn a_hidden_game_comes_back_in_visibility_and_y_shows_it_after_a_reboot() {
    let d = card();
    let mut hidden = Visibility::default();
    hidden.set_game(&game(Platform::Gba, "Apotris"), true);
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    open_visibility(&mut a);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::A); // Unchecks Drill Dozer.
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    assert_eq!(said(&a).as_deref(), Some("Games shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    assert!(!Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
}

#[test]
fn start_hides_a_system_shelf_and_start_again_shows_it() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf hidden"));
    assert!(Visibility::load(d.path()).shelf_hidden("gba"));
    press(&mut a, Btn::B);
    assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    for _ in 0..12 {
        press(&mut a, Btn::R1);
        assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    }

    open_visibility(&mut a);
    go_to(&mut a, "Game Boy Advance");
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
    assert!(!Visibility::load(d.path()).shelf_hidden("gba"));
}

#[test]
fn start_on_favorites_hides_nothing() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Favorites");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    assert!(!Visibility::load(d.path()).has_hidden_shelves());
}

#[test]
fn select_ends_visibility_like_b() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
}

#[test]
fn ending_on_a_shelf_just_hidden_lands_elsewhere() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_ne!(a.shelf_platform_name(), Some("Game Boy"));
    assert_ne!(a.shelf_key(), "gb");
}

#[test]
fn an_entirely_hidden_library_can_be_recovered() {
    let d = card();
    let mut hidden = Visibility::default();
    for cart in slot_store::scan(d.path()).unwrap() {
        hidden.set_game(&game(cart.platform, &cart.stem), true);
    }
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    assert_eq!(a.carts().count(), 0);
    open_visibility(&mut a);
    assert_eq!(a.carts().count(), 3);
    assert!(a.selected_stem().is_some());
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::B);
    assert_eq!(a.carts().count(), 1);
}

#[test]
fn x_and_y_without_visibility_write_no_visibility() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    a.apply(Action::ForgetRecent);
    a.apply(Action::Favorite);
    press(&mut a, Btn::B);
    assert!(!d.path().join("Config/visibility.txt").exists());
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
}

/// The footer legends Visibility draws, left to right on each row: where, and how large.
fn drawn_legends(a: &App) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if (LEGENDS..LEGENDS + 8).any(|i| tex == TexId::from_raw(i)) => {
                Some((x, y, w, h))
            }
            _ => None,
        })
        .collect()
}

const LEGENDS: usize = 9000;

/// The Visibility legends keep the size of every other footer row, on both screens, styles and
/// languages. They were squeezed together, down to 56 %, when their words were too long.
/// Pixel mode and the language are global: this test runs again in a process of its own.
#[test]
fn the_visibility_legends_are_never_squeezed() {
    const ALONE: &str = "SLOT_VISIBILITY_LEGENDS_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["the_visibility_legends_are_never_squeezed", "--exact", "--nocapture"])
            .env(ALONE, "1")
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    for language in [Language::French, Language::English] {
        for pixel_ui in [false, true] {
            for panel in [(640, 480), (720, 480)] {
                let d = card();
                let state = SlotState { language, language_picked: true, pixel_ui, ..SlotState::default() };
                let mut a = boot_with(d.path(), state);
                a.set_panel(panel);
                let faces = slot_ui::picking_legend_faces([255; 3]);
                let set = std::array::from_fn(|i| (TexId::from_raw(LEGENDS + i), faces[i].w));
                a.set_picking_faces([set; 2]);
                a.note_legend_inks((0..8).map(|i| (set[i].0, slot_ui::legend_ink(&faces[i]).unwrap())));
                go_to(&mut a, "Game Boy Advance");
                open_visibility(&mut a);
                let at = format!("{language:?} pixel={pixel_ui} {panel:?}");
                let mut seen = Vec::new();
                // The game in front checked, then not; the shelf shown, then hidden.
                for btn in [Btn::A, Btn::Start, Btn::A] {
                    let drawn = drawn_legends(&a);
                    assert_eq!(drawn.len(), 5, "{at}: a legend is missing");
                    for &(x, y, w, h) in &drawn {
                        assert_eq!(h, slot_ui::MOUTH_H, "{at}: a legend is squeezed");
                        assert!(x >= 0.0 && x + w - slot_ui::HINT_EDGE as f32 <= panel.0 as f32, "{at}: {x} + {w}");
                        assert!(y >= 352.0, "{at}: a legend is over the cart");
                    }
                    for p in drawn.windows(2).filter(|p| p[0].1 == p[1].1) {
                        let gap = p[1].0 - (p[0].0 + p[0].2 - slot_ui::HINT_EDGE as f32);
                        assert!(gap >= slot_ui::MIN_LEGEND_GAP as f32, "{at}: {gap} px apart");
                    }
                    seen.push(drawn.iter().map(|l| l.1).collect::<Vec<_>>());
                    press(&mut a, btn);
                }
                println!("{at}: {:?}", seen[0]);
                assert!(seen.windows(2).all(|s| s[0] == s[1]), "{at}: the rows move: {seen:?}");
            }
        }
    }
    slot_ui::text::set_pixel(false);
}
