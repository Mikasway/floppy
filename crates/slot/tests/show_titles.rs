mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::{App, Phase};
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Platform, Recent, SlotState};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const TITLE: usize = 900;
const RACK: usize = 901;

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Emerald (USA, Europe)", "Fusion"]);
    write_gb_cart(&d, "Tetris", "TETRIS");
    d
}

fn boot(root: &Path, show_titles: bool) -> App {
    boot_with(
        root,
        SlotState {
            clock_set: true,
            show_titles,
            ..SlotState::default()
        },
    )
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &state).expect("write slot.state");
    let mut a = App::boot(root);
    a.set_shelf_title_face(TexId::from_raw(TITLE), 120, slot_ui::TITLE_LINE_H);
    a.set_shelf_platform_face(TexId::from_raw(RACK), 80, slot_ui::TITLE_LINE_H);
    a
}

fn tick(a: &mut App, secs: f32) {
    let steps = (secs * 60.0).round() as usize;
    for _ in 0..steps {
        a.update(1.0 / 60.0);
    }
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn title_alpha(a: &App) -> Option<f32> {
    alpha_of(a, TITLE)
}

fn alpha_of(a: &App, face: usize) -> Option<f32> {
    let mut out = Vec::new();
    a.draw(&mut out);
    alpha_in(&out, face)
}

fn alpha_in(out: &[Draw], face: usize) -> Option<f32> {
    out.iter().find_map(|d| match *d {
        Draw::Tex { tex, alpha, .. } if tex == TexId::from_raw(face) => Some(alpha),
        _ => None,
    })
}

/// How long the slot's word and then the title take, from the frame the word is ready.
const CHANGE_MS: usize = 2200;
/// Three looks to a frame of the console.
const STEP_MS: usize = 5;

/// The opacity of the slot's word and of the title all through the change, every `STEP_MS`.
fn change(a: &mut App) -> Vec<(f32, f32)> {
    a.set_shelf_platform_face(TexId::from_raw(RACK), 80, slot_ui::TITLE_LINE_H);
    a.update(0.001);
    (0..=CHANGE_MS / STEP_MS + 10)
        .map(|_| {
            let mut out = Vec::new();
            a.draw(&mut out);
            a.update(STEP_MS as f32 / 1000.0);
            (
                alpha_in(&out, RACK).unwrap_or(0.0),
                alpha_in(&out, TITLE).unwrap_or(0.0),
            )
        })
        .collect()
}

fn assert_one_after_the_other(what: &str, seen: &[(f32, f32)]) {
    assert!(
        seen.iter().any(|(word, _)| *word == 1.0),
        "{what}: no word in the slot"
    );
    assert_eq!(
        seen.last(),
        Some(&(0.0, 1.0)),
        "{what}: the title did not settle"
    );
    let both: Vec<usize> = (0..seen.len())
        .filter(|at| seen[*at].0 > 0.0 && seen[*at].1 > 0.0)
        .map(|at| at * STEP_MS)
        .collect();
    assert!(
        both.is_empty(),
        "{what}: the word and the title are both up, from {:?} to {:?} ms",
        both.first(),
        both.last()
    );
}

#[test]
fn the_title_is_the_selected_carts_cleaned_file_name() {
    let d = card();
    let mut a = boot(d.path(), true);
    tick(&mut a, 3.0);
    assert_eq!(a.title_text().as_deref(), Some("Emerald"));
    press(&mut a, Btn::Right);
    assert_eq!(a.title_text().as_deref(), Some("Fusion"));
}

#[test]
fn with_titles_off_there_is_no_title() {
    let d = card();
    let mut a = boot(d.path(), false);
    tick(&mut a, 3.0);
    assert_eq!(a.title_text(), None);
    assert_eq!(title_alpha(&a), None, "a title was drawn with titles off");
}

#[test]
fn show_titles_is_flipped_from_the_shelf_page_and_saved() {
    let d = card();
    let mut a = boot(d.path(), false);
    tick(&mut a, 3.0);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::General.position(&[]) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ShowTitles.position(&a.hidden_rows()) {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::ShowTitles));
    assert_eq!(a.quick_value(QuickRow::ShowTitles), Some(QuickValue::Hide));
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::ShowTitles), Some(QuickValue::Show));
    assert!(
        read_slot_state(d.path()).show_titles,
        "the choice was not saved"
    );
}

#[test]
fn the_rack_name_gives_way_to_the_title_on_a_rack_change() {
    let d = card();
    let mut a = boot(d.path(), true);
    tick(&mut a, 4.0);
    assert_eq!(
        title_alpha(&a),
        Some(1.0),
        "the title is not up on a settled shelf"
    );

    press(&mut a, Btn::R1);
    assert!(
        title_alpha(&a).unwrap_or(0.0) == 0.0,
        "the title stayed up while the rack name was on its way"
    );
    a.set_shelf_platform_face(TexId::from_raw(RACK), 80, slot_ui::TITLE_LINE_H);
    tick(&mut a, 0.1);
    assert_eq!(
        title_alpha(&a).unwrap_or(0.0),
        0.0,
        "the title showed under the rack name"
    );
    tick(&mut a, 1.2);
    assert_eq!(
        title_alpha(&a).unwrap_or(0.0),
        0.0,
        "the title showed while the rack name held"
    );
    tick(&mut a, 0.8);
    let mid = title_alpha(&a).unwrap_or(0.0);
    assert!(
        mid > 0.0 && mid < 1.0,
        "the title did not fade in once the name was gone: {mid}"
    );
    tick(&mut a, 1.0);
    assert_eq!(
        title_alpha(&a),
        Some(1.0),
        "the title did not settle after the rack name"
    );
}

#[test]
fn the_slots_word_and_the_title_are_never_up_together() {
    for panel in [(640, 480), (720, 480)] {
        let d = card();
        let fusion = Recent {
            platform: Platform::Gba,
            stem: "Fusion".into(),
        };
        let mut a = boot_with(
            d.path(),
            SlotState {
                clock_set: true,
                show_titles: true,
                favorites: vec![fusion.clone()],
                recents: vec![fusion],
                show_recents: true,
                ..SlotState::default()
            },
        );
        a.set_panel(panel);
        assert_one_after_the_other("starting up", &change(&mut a));

        // Every shelf with a game on it, and round to the first again.
        let first = a.shelf_platform_name().map(str::to_string);
        let mut named = Vec::new();
        for _ in 0..16 {
            press(&mut a, Btn::R1);
            let shelf = a.shelf_platform_name().unwrap_or_default().to_string();
            if a.title_text().is_some() {
                assert_one_after_the_other(&format!("{shelf} at {panel:?}"), &change(&mut a));
                named.push(shelf);
            }
            if a.shelf_platform_name().map(str::to_string) == first {
                break;
            }
        }
        for shelf in ["Recents", "Favorites", "Game Boy Advance", "Game Boy"] {
            assert!(
                named.iter().any(|n| n == shelf),
                "{shelf} is not among {named:?}"
            );
        }

        for _ in 0..16 {
            if a.title_text().as_deref() == Some("Emerald") {
                break;
            }
            press(&mut a, Btn::R1);
        }
        press(&mut a, Btn::Down);
        assert_eq!(a.slot_text().as_deref(), Some("F"), "no letter to jump to");
        assert_one_after_the_other("a jump to a letter", &change(&mut a));
    }
}

#[test]
fn the_change_is_no_longer_and_the_name_reads_as_long() {
    let d = card();
    let mut a = boot(d.path(), true);
    tick(&mut a, 4.0);
    press(&mut a, Btn::R1);
    let seen = change(&mut a);
    let settled = seen
        .iter()
        .position(|(_, title)| *title == 1.0)
        .map(|at| at * STEP_MS);
    assert!(
        settled.is_some_and(|ms| ms <= CHANGE_MS),
        "the title settled at {settled:?}"
    );
    let read = seen.iter().filter(|(word, _)| *word >= 0.5).count() * STEP_MS;
    assert!(
        read >= 1_700,
        "the name is only half up or more for {read} ms"
    );
}

#[test]
fn the_title_hides_while_a_cart_goes_in() {
    let d = card();
    let mut a = boot(d.path(), true);
    tick(&mut a, 4.0);
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
    assert_eq!(
        title_alpha(&a),
        None,
        "the title showed over a cart going in"
    );
}
