//! A link never costs a save: a copy is kept as it begins, the save reaches the card within
//! seconds while it lasts and at once when it ends, and the joiner of a cable link, playing
//! the host's game, writes nothing of it.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_playing_in, app_playing_with, tmp_root_with_carts};
use slot::app::{App, LINK_LOST_MS};
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::link_save::{self, LINK_AUTOSAVE_MS};
use slot::persist::{self, Snapshot};
use slot_input::{Action, Btn};
use slot_store::{Core, Platform, StateRing};
use slot_ui::Toast;

const GBA: Platform = Platform::Gba;

#[derive(Clone)]
struct Game {
    sav: Arc<Mutex<Vec<u8>>>,
    state: Arc<Mutex<Vec<u8>>>,
    /// Cleared once the core runs the host's game.
    own: Arc<AtomicBool>,
    /// How many times the core was asked for its save.
    asked: Arc<AtomicUsize>,
}

impl Snapshot for Game {
    fn state(&self) -> Option<Vec<u8>> {
        Some(self.state.lock().unwrap().clone())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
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
        state: Arc::new(Mutex::new(vec![3; 64])),
        own: Arc::new(AtomicBool::new(true)),
        asked: Arc::new(AtomicUsize::new(0)),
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

/// The bounds every other copy has: the ten newest and the first of the day.
#[test]
fn the_copies_of_many_links_stay_within_the_bounds() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let begin = |sav: u8| {
        let job = Job {
            root: d.path().to_owned(),
            platform: GBA,
            core: Core::Mgba,
            stem: "Emerald".into(),
            sav: Some(vec![sav; 32]),
            resume: Resume::Keep,
            verb: "link",
        };
        link_save::begin(job, &held, &card);
    };
    (1..=20).for_each(begin);
    // The same save twice is one copy, and pushes no other out.
    (0..12).for_each(|_| begin(20));
    let all = copies(d.path());
    let mut held: Vec<u8> = all.iter().map(|p| std::fs::read(p).unwrap()[0]).collect();
    held.sort();
    assert_eq!(held, [1, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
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
    let endings: [Ending; 5] = [
        ("the link went quiet", drops),
        ("the friend unplugged", |a| a.peer_ended()),
        ("the BIOS did not match", |a| a.bios_mismatch()),
        ("the packets could not be used", |a| a.link_garbled()),
        ("Unlink", |a| {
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
    a.set_link_player(Some(1));
    a.begin_link(1);
    let file = d.path().join(persist::sav_name(GBA, "Emerald"));
    let before = std::fs::read(&file).unwrap();
    assert_eq!(before, vec![7; 32]);

    game.own.store(false, Ordering::Release);
    saves(&game, 9);
    *game.state.lock().unwrap() = vec![4; 64];
    game.asked.store(0, Ordering::Relaxed);
    a.tick_ms(a.now() + LINK_AUTOSAVE_MS);
    std::thread::sleep(Duration::from_millis(200));
    a.tick_ms(a.now() + LINK_AUTOSAVE_MS);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        game.asked.load(Ordering::Relaxed),
        0,
        "the core was asked for a save nobody would write"
    );
    drops(&mut a);
    a.settle_saves();

    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "the host's game was saved"
    );
    assert_eq!(
        resume(d.path()),
        Some(vec![3; 64]),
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
fn a_link_given_up_on_leaves_the_save_as_it_was() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7);
    a.begin_link(0);
    let before = copies(d.path());
    a.link_garbled();
    assert!(!a.link_active());
    assert_eq!(on_card(d.path()), Some(vec![7; 32]));
    assert_eq!(copies(d.path()), before);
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
    a.set_link_player(Some(1));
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

#[test]
fn a_link_begins_with_the_resume_state_of_that_moment_on_the_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    saves(&game, 8);
    *game.state.lock().unwrap() = vec![5; 64];
    a.begin_link(0);
    assert_eq!(on_card(d.path()), Some(vec![8; 32]));
    assert_eq!(
        resume(d.path()),
        Some(vec![5; 64]),
        "the resume state on the card is older than the save"
    );
}

#[test]
fn a_host_whose_core_is_no_longer_trusted_is_never_told_its_save_is_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    a.begin_link(0);
    game.own.store(false, Ordering::Release);
    drops(&mut a);
    assert_eq!(a.toast(), Some(Toast::CableLoose));
}

/// The folder of the saves takes no write and still reads, until this is dropped.
struct NoWrites {
    #[cfg(windows)]
    _held: std::fs::File,
    #[cfg(unix)]
    dir: PathBuf,
}

impl NoWrites {
    /// `None` when the folder still takes a write: root is refused nothing.
    fn on(root: &Path) -> Option<NoWrites> {
        let dir = root.join("Saves/GBA");
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Shared for reading only: nothing can be renamed over it.
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(dir.join("Emerald.sav"))
                .unwrap();
            Some(NoWrites { _held: held })
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
            let held = NoWrites { dir };
            let probe = held.dir.join(".probe");
            if std::fs::write(&probe, b"").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return None;
            }
            Some(held)
        }
    }
}

#[cfg(unix)]
impl Drop for NoWrites {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn a_joiner_whose_own_save_never_reached_the_card_is_not_told_it_is_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    let file = d.path().join(persist::sav_name(GBA, "Emerald"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, [5; 32]).unwrap();
    let Some(card) = NoWrites::on(d.path()) else {
        eprintln!("skipped: this user writes where it may not, nothing refuses the save");
        return;
    };

    a.set_link_player(Some(1));
    a.begin_link(1);
    assert_eq!(on_card(d.path()), Some(vec![5; 32]), "the card took it");
    game.own.store(false, Ordering::Release);
    a.peer_ended();
    assert_eq!(
        a.toast(),
        Some(Toast::PeerEnded),
        "the save from before the link is not on the card"
    );
    drop(card);
}

/// A core the host's game goes into while it is asked for its state.
struct Swapped {
    armed: Arc<AtomicBool>,
    own: AtomicBool,
}

impl Snapshot for Swapped {
    fn state(&self) -> Option<Vec<u8>> {
        if self.armed.load(Ordering::Acquire) {
            self.own.store(false, Ordering::Release);
        }
        Some(vec![9; 64])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
    fn save_ram_trusted(&self) -> bool {
        self.own.load(Ordering::Acquire)
    }
    fn resume_trusted(&self) -> bool {
        self.own.load(Ordering::Acquire)
    }
}

fn swapped(root: &Path) -> (App, Arc<AtomicBool>) {
    let armed = Arc::new(AtomicBool::new(false));
    let core = Swapped {
        armed: armed.clone(),
        own: AtomicBool::new(true),
    };
    (app_playing_with(root, "Emerald", Box::new(core)), armed)
}

#[test]
fn a_state_taken_as_the_hosts_game_came_in_is_not_written_as_the_resume() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, armed) = swapped(d.path());
    armed.store(true, Ordering::Release);
    a.flush_resume();
    assert_eq!(resume(d.path()), None, "the host's game is the resume state");
}

#[test]
fn a_state_taken_as_the_hosts_game_came_in_is_not_pushed_as_a_save_state() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, armed) = swapped(d.path());
    armed.store(true, Ordering::Release);
    a.apply(Action::SaveState);
    let ring = StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    assert!(
        ring.list().unwrap().is_empty(),
        "the host's game was pushed as a state of this one"
    );
}

#[test]
fn a_joiner_that_keeps_its_own_game_and_is_not_trusted_is_never_told_it_is_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, game) = playing(d.path(), 7);
    // A packet link: no cable player, each console runs its own game.
    assert_eq!(a.link_player(), None);
    a.begin_link(1);
    game.own.store(false, Ordering::Release);
    drops(&mut a);
    assert_eq!(on_card(d.path()), Some(vec![7; 32]), "the card changed");
    assert_eq!(a.toast(), Some(Toast::CableLoose));
}

#[test]
fn a_joiner_whose_core_gave_no_save_as_the_link_began_is_not_told_it_is_safe() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let file = d.path().join(persist::sav_name(GBA, "Emerald"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, [5; 32]).unwrap();
    let (mut a, armed) = swapped(d.path());
    armed.store(true, Ordering::Release);

    a.set_link_player(Some(1));
    a.begin_link(1);
    a.peer_ended();
    assert_eq!(on_card(d.path()), Some(vec![5; 32]));
    assert_eq!(
        a.toast(),
        Some(Toast::PeerEnded),
        "nobody knows whether the card has the last save"
    );
}
