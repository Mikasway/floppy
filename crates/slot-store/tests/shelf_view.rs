//! How each shelf is shown, as `slot.state` keeps it: whatever its lines hold, it reads.

mod common;

use common::tmp_root;
use slot_store::{read_slot_state, write_slot_state, ShelfView, ShelfViews, SlotState};
use tempfile::TempDir;

fn card() -> TempDir {
    let d = tmp_root();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    d
}

fn text(d: &TempDir) -> String {
    std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap()
}

/// What a card reads whose settings end with `lines`.
fn read(lines: &str) -> ShelfViews {
    let d = card();
    write_slot_state(d.path(), &SlotState { volume: 7, ..SlotState::default() }).unwrap();
    let whole = text(&d) + lines;
    std::fs::write(d.path().join("Config/slot.state"), whole).unwrap();
    let state = read_slot_state(d.path());
    assert_eq!(state.volume, 7, "the other settings are lost to {lines:?}");
    state.shelf_views
}

fn lists(shelves: &[&str]) -> ShelfViews {
    let mut views = ShelfViews::default();
    shelves.iter().for_each(|s| views.set(s, ShelfView::List));
    views
}

#[test]
fn the_views_survive_a_restart_and_cartridges_are_not_written() {
    let d = card();
    let mut views = lists(&["gba", "collection/Jeux de l'\u{e9}t\u{e9} = 2 bis"]);
    let mut state = SlotState { shelf_views: views.clone(), ..SlotState::default() };
    write_slot_state(d.path(), &state).unwrap();
    assert_eq!(read_slot_state(d.path()).shelf_views, views);
    assert_eq!(text(&d).matches("shelf_view=").count(), 2);
    views.set("gba", ShelfView::Carts);
    state.shelf_views = views.clone();
    write_slot_state(d.path(), &state).unwrap();
    assert_eq!(read_slot_state(d.path()).shelf_views, views);
    assert_eq!(text(&d).matches("shelf_view=").count(), 1);
    assert!(!SlotState::default().shelf_views.lines().contains("shelf_view"));
}

#[test]
fn the_key_is_all_the_rest_of_the_line() {
    let views = read("shelf_view=list collection/To play  soon \n");
    assert_eq!(views, lists(&["collection/To play  soon "]));
    assert_eq!(views.get("collection/To"), ShelfView::Carts);
}

#[test]
fn a_damaged_line_leaves_the_cartridges() {
    for line in ["shelf_view=\n", "shelf_view\n", "shelf_view=list\n", "shelf_view=listgba\n", "shelf_view= gba\n", "shelf_view==\u{0} \n"] {
        assert_eq!(read(line), ShelfViews::default(), "{line:?}");
    }
    assert_eq!(read("shelf_view=li\nshelf_view=list gb"), lists(&["gb"]), "the next line is lost");
}

#[test]
fn an_unknown_view_leaves_the_cartridges() {
    assert_eq!(read("shelf_view=mosaic gba\nshelf_view=LIST gb\n"), ShelfViews::default());
}

#[test]
fn an_empty_key_is_no_shelf() {
    assert_eq!(read("shelf_view=list \n"), ShelfViews::default());
}

#[test]
fn of_a_key_there_twice_the_last_line_that_reads_counts() {
    assert_eq!(read("shelf_view=list gba\nshelf_view=mosaic gba\n"), lists(&["gba"]));
    assert_eq!(read("shelf_view=list gba\nshelf_view=carts gba\n"), ShelfViews::default());
    assert_eq!(read("shelf_view=carts gba\nshelf_view=list gba\n"), lists(&["gba"]));
}

#[test]
fn the_shelves_that_are_gone_are_forgotten() {
    let mut views = lists(&["gba", "gb", "series/Zelda"]);
    views.keep(|key| key != "series/Zelda");
    assert_eq!(views, lists(&["gb", "gba"]));
}

#[test]
fn a_key_that_is_not_one_line_is_not_kept() {
    assert_eq!(lists(&["", "a\nvolume=0", "b\r"]), ShelfViews::default());
}

#[test]
fn left_and_right_go_round() {
    for (at, view) in ShelfView::ALL.into_iter().enumerate() {
        let next = ShelfView::ALL[(at + 1) % ShelfView::ALL.len()];
        assert_eq!((view.step(true), next.step(false)), (next, view));
        assert_eq!(ShelfView::parse(view.key()), Some(view));
    }
}
