//! A link never costs a save: a copy is kept as it begins, the save reaches the card within
//! seconds while it lasts and at once when it ends, and the joiner of a cable link, playing
//! the host's game, writes nothing of it.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_playing_in, app_playing_with, tmp_root_with_carts};
use slot::app::{App, LINK_LOST_MS};
use slot::link_save::LINK_AUTOSAVE_MS;
use slot::persist::{self, Snapshot};
use slot_input::{Action, Btn};
use slot_store::{Core, Platform};
use slot_ui::Toast;

const GBA: Platform = Platform::Gba;

#[derive(Clone)]
struct Game {
    sav: Arc<Mutex<Vec<u8>>>,
    /// Cleared once the core runs the host's game.
    own: Arc<AtomicBool>,
}

impl Snapshot for Game {
    fn state(&self) -> Option<Vec<u8>> {
        Some(vec![3; 64])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(self.sav.lock().unwrap().clone())
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
    fn resume_trusted(&self) -> bool {
        self.own.load(Ordering::Acquire)
    }
    fn save_ram_trusted(&self) -> bool {
        self.own.load(Ordering::Acquire)
    }
}

fn playing(root: &Path, sav: u8) -> (App, Game) {
    let game = Game {
        sav: Arc::new(Mutex::new(vec![sav; 32])),
        own: Arc::new(AtomicBool::new(true)),
    };
    (
        app_playing_with(root, "Emerald", Box::new(game.clone())),
        game,
    )
}

fn saves(game: &Game, sav: u8) {
    *game.sav.lock().unwrap() = vec![sav; 32];
}

fn on_card(root: &Path) -> Option<Vec<u8>> {
    persist::read_sav(root, GBA, "Emerald").unwrap()
}

fn resume(root: &Path) -> Option<Vec<u8>> {
    persist::read_resume(root, GBA, Core::Mgba, "Emerald").unwrap()
}

/// Every copy a link kept of this game's save.
fn copies(root: &Path) -> Vec<PathBuf> {
    let Ok(days) = std::fs::read_dir(root.join("Backups/link")) else {
        return Vec::new();
    };
    days.filter_map(|day| std::fs::read_dir(day.ok()?.path().join("Saves/GBA")).ok())
        .flat_map(|files| files.filter_map(|f| Some(f.ok()?.path())))
        .collect()
}

/// The other console goes quiet and the two seconds pass.
fn drops(a: &mut App) {
    a.peer_lost();
    a.tick_ms(a.now() + LINK_LOST_MS);
    assert!(!a.link_active(), "the quiet link never ended");
}

/// A file where the folder should be: every write under it fails.
fn block(root: &Path, dir: &str) {
    let dir = root.join(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, b"").unwrap();
}

#[test]
fn a_link_begins_with_the_save_on_the_card_and_a_copy_of_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    a.begin_link(0);
    assert_eq!(on_card(d.path()), Some(vec![7; 32]), "the save waited");
    let copies = copies(d.path());
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(copies[0].ends_with("Saves/GBA/Emerald.sav"), "{copies:?}");
    assert_eq!(std::fs::read(&copies[0]).unwrap(), vec![7; 32]);
}

#[test]
fn a_game_with_no_save_begins_a_link_with_no_copy_and_no_folder() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.begin_link(0);
    assert!(a.link_active());
    assert!(!d.path().join("Backups").exists(), "a folder for nothing");
}

#[test]
fn a_copy_the_card_refuses_never_stops_the_link() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    block(d.path(), "Backups");
    a.begin_link(0);
    assert!(a.link_active(), "a failed copy stopped the link");
    assert_eq!(on_card(d.path()), Some(vec![7; 32]), "nor the save");
}

#[test]
fn a_save_made_during_a_link_is_on_the_card_within_five_seconds() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(0);
    saves(&game, 8);
    a.tick_ms(a.now() + LINK_AUTOSAVE_MS);
    // The app's clock stays there: only the writer thread is waited for.
    let end = Instant::now() + Duration::from_secs(3);
    while on_card(d.path()) != Some(vec![8; 32]) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(on_card(d.path()), Some(vec![8; 32]));
}

#[test]
fn a_save_made_just_before_a_link_ends_is_on_the_card_as_it_ends() {
    type Ending = (&'static str, fn(&mut App));
    let endings: [Ending; 4] = [
        ("the link went quiet", drops),
        ("the friend unplugged", |a| a.peer_ended()),
        ("the BIOS did not match", |a| a.bios_mismatch()),
        ("End Link", |a| {
            a.apply(Action::GameMenu);
            a.apply(Action::GbaDown(Btn::A));
        }),
    ];
    for (how, ends) in endings {
        let d = tmp_root_with_carts(&["Emerald"]);
        let (mut a, game) = playing(d.path(), 7);
        a.begin_link(0);
        saves(&game, 9);
        ends(&mut a);
        assert!(!a.link_active(), "{how}: still linked");
        assert_eq!(on_card(d.path()), Some(vec![9; 32]), "{how}: the save");
        assert_eq!(
            resume(d.path()),
            Some(vec![3; 64]),
            "{how}: the resume state"
        );
    }
}

#[test]
fn the_joiner_of_a_cable_link_writes_nothing_of_the_hosts_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(1);
    let file = d.path().join(persist::sav_name(GBA, "Emerald"));
    let before = std::fs::read(&file).unwrap();
    assert_eq!(before, vec![7; 32]);

    game.own.store(false, Ordering::Release);
    saves(&game, 9);
    a.tick_ms(a.now() + LINK_AUTOSAVE_MS);
    std::thread::sleep(Duration::from_millis(200));
    a.tick_ms(a.now() + LINK_AUTOSAVE_MS);
    drops(&mut a);
    a.settle_saves();

    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "the host's game was saved"
    );
    assert_eq!(
        resume(d.path()),
        None,
        "the host's game became the resume state"
    );
    assert_eq!(a.toast(), Some(Toast::CableLooseSafe));
}

#[test]
fn a_dropped_link_says_the_save_is_safe_once_it_is_read_back_from_the_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(0);
    saves(&game, 9);
    drops(&mut a);
    assert_eq!(a.toast(), Some(Toast::CableLooseSafe));
}

#[test]
fn a_friend_who_unplugs_leaves_the_save_safe_and_says_so() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    a.begin_link(0);
    a.peer_ended();
    assert_eq!(a.toast(), Some(Toast::PeerEndedSafe));
}

#[test]
fn a_save_the_card_refused_is_never_called_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(0);
    saves(&game, 9);
    block(d.path(), "Saves");
    drops(&mut a);
    assert_eq!(a.toast(), Some(Toast::CableLoose));
}

#[test]
fn a_joiner_whose_save_changed_under_the_link_is_not_told_it_is_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(1);
    game.own.store(false, Ordering::Release);
    std::fs::write(d.path().join(persist::sav_name(GBA, "Emerald")), [1; 32]).unwrap();
    a.peer_ended();
    assert_eq!(a.toast(), Some(Toast::PeerEnded));
}

#[test]
fn a_game_with_no_save_only_says_what_dropped() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.begin_link(0);
    drops(&mut a);
    assert_eq!(a.toast(), Some(Toast::CableLoose));
}

#[test]
fn ending_the_link_oneself_or_on_a_bios_says_the_same_as_before() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    a.begin_link(0);
    a.bios_mismatch();
    assert_eq!(a.toast(), Some(Toast::BiosMismatch));

    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    a.begin_link(0);
    a.apply(Action::GameMenu);
    a.apply(Action::GbaDown(Btn::A));
    assert_eq!(a.toast(), Some(Toast::LinkEnded));
}
