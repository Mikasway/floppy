//! The in-game menu's first page is the same five rows for every game. A row that cannot be used
//! stays in its place, switched off, and the cursor steps over it.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use common::{app_playing_in, app_playing_with, tmp_root_with_carts};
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

/// A core that gives up no state.
struct Mute;

impl Snapshot for Mute {
    fn state(&self) -> Option<Vec<u8>> {
        None
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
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
fn the_first_page_is_the_same_five_rows_on_every_console_and_never_scrolls() {
    let files = [QuickRow::Guide, QuickRow::Cheats];
    let empty = [&[QuickRow::Load, QuickRow::States][..], &files].concat();
    let stopping = [QuickRow::Load, QuickRow::States, QuickRow::Guide, QuickRow::Notes, QuickRow::Cheats];
    // A port runs in slot's place: it has no menu of slot's. TIC-80 has no states (tic80.rs).
    for platform in Platform::ALL.into_iter().filter(|p| !matches!(p, Platform::Port | Platform::Tic80)) {
        let d = tmp_root_with_carts(&[]);
        // A sheet with nothing in it does not start.
        let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
        let game = d.path().join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, vec![0u8; 0x200]).unwrap();
        common::ready_dreamcast(d.path(), &game);
        std::fs::create_dir_all(d.path().join("BIOS")).unwrap();
        std::fs::write(d.path().join("BIOS/neogeo.zip"), b"zip").unwrap();
        let mut a = app_playing_in(d.path(), "Jeu");
        a.set_platform(platform);
        assert!(matches!(a.phase(), Phase::Playing { .. }), "{platform:?} does not play");
        let rows = |a: &App| QuickRow::Resume.shown(&a.in_game_hidden());
        a.apply(Action::QuickMenu);
        assert_eq!((rows(&a), a.in_game_off()), (QuickRow::PLAY.into(), empty.clone()), "{platform:?}");
        go_to(&mut a, QuickRow::Save);
        press(&mut a, Btn::A);
        assert_eq!(a.toast(), Some(Toast::StateSaved), "{platform:?}");
        a.apply(Action::QuickMenu);
        assert_eq!((rows(&a), a.in_game_off()), (QuickRow::PLAY.into(), files.into()), "{platform:?}, a state");
        a.begin_link(0);
        assert_eq!((rows(&a), a.in_game_off()), (QuickRow::PLAY.into(), stopping.into()), "{platform:?}, linked");
    }
    let hidden = playing().1.in_game_hidden();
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
    let off = [QuickRow::Load, QuickRow::States, QuickRow::Guide, QuickRow::Notes, QuickRow::Cheats];
    assert_eq!(a.in_game_off(), off);
    assert_eq!(QuickRow::Resume.shown(&a.in_game_hidden()), QuickRow::PLAY);
}

#[test]
fn more_opens_on_its_first_lit_row_and_b_comes_back_to_it() {
    let (_d, mut a) = playing();
    open_more(&mut a);
    assert_eq!(
        walk(&mut a, Btn::Down),
        [QuickRow::Finished, QuickRow::Settings, QuickRow::Notes, QuickRow::GameHardcore, QuickRow::GameControls],
    );
    let shown = [
        QuickRow::States,
        QuickRow::Finished,
        QuickRow::Settings,
        QuickRow::Guide,
        QuickRow::Notes,
        QuickRow::Cheats,
        QuickRow::GameHardcore,
        QuickRow::GameControls,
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

fn save_from_the_menu(a: &mut App) {
    a.apply(Action::QuickMenu);
    go_to(a, QuickRow::Save);
    press(a, Btn::A);
}

/// Closed, back in the game, refused with the shake, and nothing said done.
fn assert_refused(a: &App) {
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert!(a.refusal_active(a.now()), "it failed without a sign");
    assert_eq!(a.toast(), None);
}

#[test]
fn a_save_from_the_menu_that_keeps_nothing_is_refused() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with(d.path(), "Emerald", Box::new(Mute));
    save_from_the_menu(&mut a);
    assert_refused(&a);
    assert!(a.in_game_off().contains(&QuickRow::Load), "no state was made");
}

/// The state is there to be loaded: it is said to wait, and the save is not refused.
#[test]
fn a_save_from_the_menu_the_card_refuses_waits_and_can_be_loaded() {
    let (d, mut a) = playing();
    std::fs::remove_dir_all(d.path().join("States")).unwrap();
    std::fs::write(d.path().join("States"), b"").unwrap();
    save_from_the_menu(&mut a);
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert!(!a.refusal_active(a.now()), "it is kept and looks refused");
    assert_eq!(a.toast(), Some(Toast::StateWaits));
    assert!(!a.in_game_off().contains(&QuickRow::Load), "the state cannot be loaded");
}

#[test]
fn a_load_from_the_menu_that_cannot_read_the_state_is_refused() {
    let (d, mut a) = playing();
    a.apply_at(Action::SaveState, 1_000);
    let ring = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald");
    let state = ring.list().unwrap()[0].state.clone();
    std::fs::remove_file(&state).unwrap();
    std::fs::create_dir(&state).unwrap();
    a.tick_ms(60_000);
    a.apply(Action::QuickMenu);
    go_to(&mut a, QuickRow::Load);
    press(&mut a, Btn::A);
    assert_refused(&a);
    assert!(a.in_game_hidden().contains(&QuickRow::UndoLoad), "nothing was loaded to undo");
    assert_eq!(ring.list().unwrap().len(), 1, "the album changed");
}

/// Undoing a save deletes the state, for good: two presses in a row must not do it.
#[test]
fn more_never_opens_on_undo_save() {
    let (d, mut a) = playing();
    save_from_the_menu(&mut a);
    open_more(&mut a);
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
    press(&mut a, Btn::A);
    let ring = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald");
    assert_eq!(ring.list().unwrap().len(), 1, "two presses deleted the state just made");

    let (_d, mut a) = playing();
    save_from_the_menu(&mut a);
    open_more(&mut a);
    press(&mut a, Btn::Up);
    assert_eq!(a.in_game_menu(), Some(QuickRow::UndoSave), "it is no longer right above");
}

/// Every label 100 px wide, the undo of a save 260, each legend its own picture.
fn dress(a: &mut App) {
    let id = TexId::from_raw;
    let wide = |i| if i == QuickRow::UndoSave.index() { 260 } else { 100 };
    let legend = std::array::from_fn(|i| (id(700 + i), 70));
    a.set_quick_menu_faces(slot_ui::QuickMenuFaces {
        labels: (0..QuickRow::ALL.len())
            .map(|i| [(id(100 + i), wide(i), 40), (id(400 + i), wide(i), 40)])
            .collect(),
        label_cuts: Vec::new(),
        pointer: (id(750), 16, 40),
        values: Vec::new(),
        legend,
        legend_light: legend,
        descriptions: [(id(751), 300, 44); 2],
        language_heading: (id(752), 200, 40),
        name_pointer: (id(753), 32, 48),
    });
    a.set_clock_legend_faces([std::array::from_fn(|i| (id(760 + i), 70)); 2]);
}

fn x_of(a: &mut App, ids: [usize; 2]) -> Option<f32> {
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter().find_map(|d| match *d {
        Draw::Tex { x, tex, .. } if ids.map(TexId::from_raw).contains(&tex) => Some(x),
        _ => None,
    })
}

#[test]
fn the_a_button_says_open_only_on_a_row_that_opens() {
    const OPEN: usize = 702;
    const OK: usize = 760;
    let (_d, mut a) = playing();
    dress(&mut a);
    a.apply(Action::SaveState);
    let said = |a: &mut App, row: QuickRow| {
        go_to(a, row);
        let [open, ok] = [OPEN, OK].map(|id| x_of(a, [id, id]).is_some());
        assert_ne!(open, ok, "{row:?}");
        open
    };
    a.apply(Action::QuickMenu);
    for row in QuickRow::PLAY {
        assert_eq!(said(&mut a, row), row == QuickRow::More, "{row:?}");
    }
    go_to(&mut a, QuickRow::More);
    press(&mut a, Btn::A);
    assert!(!said(&mut a, QuickRow::UndoSave));
    assert!(said(&mut a, QuickRow::States));
}

#[test]
fn more_is_centred_on_the_rows_it_shows() {
    for w in [640, 720] {
        let (_d, mut a) = playing();
        a.set_panel((w, 480));
        dress(&mut a);
        let centred = |width: f32| (w as f32 - width) / 2.0;
        let row = |r: QuickRow| [100 + r.index(), 400 + r.index()];
        a.apply(Action::QuickMenu);
        assert_eq!(x_of(&mut a, row(QuickRow::Resume)), Some(centred(100.0)), "{w}");
        go_to(&mut a, QuickRow::More);
        press(&mut a, Btn::A);
        assert_eq!(x_of(&mut a, row(QuickRow::Settings)), Some(centred(100.0)), "{w}: it jumped");
        a.apply(Action::QuickMenu);
        a.apply(Action::SaveState);
        open_more(&mut a);
        assert_eq!(x_of(&mut a, row(QuickRow::Settings)), Some(centred(260.0)), "{w}, an undo");
    }
}
