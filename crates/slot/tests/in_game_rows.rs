//! The in-game menu's first page is the same five rows for every game. A row that cannot be used
//! stays in its place, switched off, and the cursor steps over it.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use common::{app_playing_in, app_playing_with, tmp_root_with_carts, tmp_root_with_gb_carts};
use slot::app::{App, Phase};
use slot::persist::Snapshot;
use slot_input::{Action, Btn};
use slot_store::{Platform, StateRing};
use slot_ui::{quick_scroll, Canvas, Draw, QuickRow, TexId, Toast};
use tempfile::TempDir;

fn playing() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = app_playing_in(d.path(), "Emerald");
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn go_to(a: &mut App, row: QuickRow) {
    common::reach(a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
}

fn open_more(a: &mut App) {
    a.apply(Action::QuickMenu);
    go_to(a, QuickRow::More);
    press(a, Btn::A);
}

/// Every row the cursor stops on, from where it is, once round the page.
fn walk(a: &mut App, btn: Btn) -> Vec<QuickRow> {
    let first = a.in_game_menu().expect("the menu is open");
    let mut seen = vec![first];
    loop {
        press(a, btn);
        let row = a.in_game_menu().expect("the menu closed");
        if row == first {
            return seen;
        }
        assert!(seen.len() < 20, "never came back round: {seen:?}");
        seen.push(row);
    }
}

/// A game whose core may have refused the state it was resumed from.
struct Game(Arc<AtomicBool>);

impl Snapshot for Game {
    fn state(&self) -> Option<Vec<u8>> {
        Some(vec![3; 64])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
    fn resume_trusted(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[test]
fn the_first_page_is_the_same_five_rows_and_never_scrolls() {
    let gba = playing();
    let d = tmp_root_with_gb_carts(&["Tetris"]);
    let gb = app_playing_in(d.path(), "Tetris");
    for a in [&gba.1, &gb] {
        assert_eq!(QuickRow::Resume.shown(&a.in_game_hidden()), QuickRow::PLAY);
    }
    let hidden = gba.1.in_game_hidden();
    for canvas in [Canvas::FRAMED, Canvas::of((640, 480))] {
        for row in QuickRow::PLAY {
            assert!(quick_scroll(canvas, row, &hidden).is_none(), "{row:?} scrolls on {canvas:?}");
        }
    }
}

#[test]
fn with_no_state_load_is_off_and_the_cursor_steps_over_it_both_ways() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    assert!(a.in_game_off().contains(&QuickRow::Load));
    let down = [QuickRow::Resume, QuickRow::Save, QuickRow::More, QuickRow::ExitGame];
    assert_eq!(walk(&mut a, Btn::Down), down);
    let up = [QuickRow::Resume, QuickRow::ExitGame, QuickRow::More, QuickRow::Save];
    assert_eq!(walk(&mut a, Btn::Up), up);
}

#[test]
fn save_from_the_menu_keeps_a_state_says_so_and_goes_back_to_the_game() {
    let (d, mut a) = playing();
    a.apply(Action::QuickMenu);
    go_to(&mut a, QuickRow::Save);
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.toast(), Some(Toast::StateSaved));
    let ring = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald");
    assert_eq!(ring.list().unwrap().len(), 1);
    a.apply(Action::QuickMenu);
    assert!(!a.in_game_off().contains(&QuickRow::Load), "a state is there to load");
}

#[test]
fn load_from_the_menu_loads_the_last_state_and_can_be_undone_for_thirty_seconds() {
    let (_d, mut a) = playing();
    a.apply_at(Action::SaveState, 1_000);
    a.apply_at(Action::QuickMenu, 60_000);
    go_to(&mut a, QuickRow::Load);
    press(&mut a, Btn::A);
    let loaded = a.now();
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.toast(), Some(Toast::StateLoaded));

    // More opens on the way back, and still offers it on the last millisecond.
    a.tick_ms(loaded + slot::app::UNDO_GRACE_MS);
    open_more(&mut a);
    assert_eq!(a.in_game_menu(), Some(QuickRow::UndoLoad));
    a.tick_ms(loaded + slot::app::UNDO_GRACE_MS + 1);
    assert!(a.in_game_hidden().contains(&QuickRow::UndoLoad));
    assert_eq!(a.in_game_menu(), Some(QuickRow::States), "the cursor stayed on a row that left");
}

#[test]
fn undoing_a_load_made_from_the_menu_goes_back_to_the_game() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    a.apply(Action::QuickMenu);
    go_to(&mut a, QuickRow::Load);
    press(&mut a, Btn::A);
    open_more(&mut a);
    assert_eq!(a.in_game_menu(), Some(QuickRow::UndoLoad));
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), None);
    assert_eq!(a.toast(), Some(Toast::LoadUndone));
}

#[test]
fn the_moment_before_a_load_is_not_a_state_to_load() {
    let (d, mut a) = playing();
    a.apply(Action::SaveState);
    a.apply(Action::LoadState);
    let ring = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald");
    for e in ring.list().unwrap() {
        std::fs::remove_file(e.state).unwrap();
    }
    assert!(ring.before_load().is_some());
    a.apply(Action::QuickMenu);
    assert!(a.in_game_off().contains(&QuickRow::Load), "nothing Load could load");
    assert!(!a.in_game_off().contains(&QuickRow::States), "the album still shows that moment");
}

#[test]
fn save_goes_off_while_the_core_refuses_the_state_it_was_given() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let own = Arc::new(AtomicBool::new(true));
    let mut a = app_playing_with(d.path(), "Emerald", Box::new(Game(own.clone())));
    a.apply(Action::QuickMenu);
    go_to(&mut a, QuickRow::Save);
    own.store(false, Ordering::Release);
    assert!(a.in_game_off().contains(&QuickRow::Save));
    a.tick_ms(a.now() + 1);
    assert_eq!(a.in_game_menu(), Some(QuickRow::Resume), "the cursor stayed on a row that is off");
}

#[test]
fn a_linked_game_cannot_load_nor_open_what_stops_it() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    a.begin_link(0);
    a.apply(Action::QuickMenu);
    let off = [QuickRow::Load, QuickRow::States, QuickRow::Guide, QuickRow::Cheats];
    assert_eq!(a.in_game_off(), off);
    assert_eq!(QuickRow::Resume.shown(&a.in_game_hidden()), QuickRow::PLAY);
}

#[test]
fn more_opens_on_its_first_lit_row_and_b_comes_back_to_it() {
    let (_d, mut a) = playing();
    open_more(&mut a);
    assert_eq!(walk(&mut a, Btn::Down), [QuickRow::Finished, QuickRow::Settings]);
    let shown = [
        QuickRow::States,
        QuickRow::Finished,
        QuickRow::Settings,
        QuickRow::Guide,
        QuickRow::Cheats,
    ];
    assert_eq!(QuickRow::States.shown(&a.in_game_hidden()), shown, "the rows that are off left");
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), Some(QuickRow::More));
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn a_row_that_is_off_is_drawn_hollow() {
    let (_d, mut a) = playing();
    let (hollow, id) = (TexId::from_raw(900), TexId::from_raw);
    a.set_quick_menu_faces(slot_ui::QuickMenuFaces {
        labels: (0..QuickRow::ALL.len())
            .map(|i| [(id(100 + i), 80, 40), (id(400 + i), 80, 40)])
            .collect(),
        label_cuts: Vec::new(),
        pointer: (id(700), 16, 40),
        values: Vec::new(),
        legend: [(id(701), 70); 8],
        legend_light: [(id(701), 70); 8],
        descriptions: [(id(702), 300, 44); 2],
        language_heading: (id(703), 200, 40),
        name_pointer: (id(704), 32, 48),
    });
    a.set_hollow_faces(vec![(QuickRow::Load, (hollow, 80, 40))]);
    let drawn = |a: &App, tex: TexId| {
        let mut out = Vec::new();
        a.draw(&mut out);
        out.iter().any(|d| matches!(*d, Draw::Tex { tex: t, .. } if t == tex))
    };
    let full = TexId::from_raw(100 + QuickRow::Load.index());
    a.apply(Action::QuickMenu);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert!(drawn(&a, hollow) && !drawn(&a, full), "Load is off and does not look it");
    a.apply(Action::QuickMenu);
    a.apply(Action::SaveState);
    a.apply(Action::QuickMenu);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert!(!drawn(&a, hollow) && drawn(&a, full), "Load is lit and looks off");
}
