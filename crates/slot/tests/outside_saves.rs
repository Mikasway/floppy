//! Games that save on the card by themselves, PSP games and PC games, and a card that refuses:
//! said once before the game, and again after it.
mod common;

use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

use common::{boot, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::held_saves::{Job, Resume};
use slot::held_states::QuickState;
use slot::own_saves::Writer;
use slot::save_shelter::Place;
use slot::server::Space;
use slot_input::{Action, Btn};
use slot_store::{Platform, StateRing};
use slot_ui::Toast;

const MIB: u64 = 1024 * 1024;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A card and the /run of the console it is in. `SLOT_RUN` is the process's: one at a time.
struct Card {
    root: tempfile::TempDir,
    run: tempfile::TempDir,
    _alone: MutexGuard<'static, ()>,
}

impl Card {
    /// With PPSSPP or without, what a PC game needs, and a game of each kind.
    fn new(ppsspp: bool) -> Card {
        let alone = common::core_lock();
        let run = tempfile::tempdir().unwrap();
        std::env::set_var("SLOT_RUN", run.path());
        put(run.path(), "udev/baseos-udevd.lock", b"");
        let root = tmp_root_with_carts(&["Emerald"]);
        put(root.path(), "Games/PSP/Lumines.iso", &[0; 0x200]);
        put(root.path(), "Games/PORTS/Blobby Volley 2.port", b"blobbyvolley2\n");
        for file in [
            "System/external/port.sh",
            "System/PPSSPP/lib/libSDL2-2.0.so.0",
            "Games/PORTS/blobbyvolley2/blobby.aarch64",
            "Games/PORTS/blobbyvolley2/gptokeyb",
            "Games/PORTS/blobbyvolley2/blobby.gptk",
            "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
            "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
        ] {
            put(root.path(), file, b"x");
        }
        if ppsspp {
            put(root.path(), "System/PPSSPP/PPSSPPSDL", b"elf");
            put(root.path(), "System/external/psp.sh", b"#");
        }
        Card { root, run, _alone: alone }
    }

    fn boot(&self, free: fn(&Path) -> Option<u64>) -> App {
        let mut a = boot(self.root.path());
        a.outside_saves_mut().set_free(free);
        a
    }

    fn save(&self, rel: &str) -> PathBuf {
        self.root.path().join("Saves/PSP/SAVEDATA").join(rel)
    }

    /// The game goes in and slot steps aside; `game` is what it does to the card, then slot starts.
    fn played_outside(&self, stem: &str, game: impl FnOnce(&Path, &Path)) -> App {
        let mut a = self.boot(roomy);
        at(&mut a, stem);
        a.apply(Action::Insert);
        run(&mut a, 200);
        assert!(a.relaunching(), "{stem} was not handed over: {:?}", a.phase());
        drop(a);
        std::fs::remove_file(self.run.path().join("slot-external")).unwrap();
        game(self.root.path(), self.run.path());
        let mut a = self.boot(roomy);
        a.update(1.0 / 60.0);
        a
    }

    /// The PSP game on slot's own core, from its start to the shelf.
    fn played_on_the_core(&self, game: impl FnOnce(&Path)) -> App {
        let mut a = self.boot(roomy);
        at(&mut a, "Lumines");
        a.apply(Action::Insert);
        run(&mut a, 200);
        assert!(!a.relaunching());
        a.on_core_ready();
        run(&mut a, 2);
        assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
        game(self.root.path());
        a.apply(Action::Eject);
        run(&mut a, 400);
        assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
        assert_eq!(a.failing_save(), None, "said before the core was closed");
        a.core_closed();
        run(&mut a, 2);
        a
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

fn roomy(_: &Path) -> Option<u64> {
    Some(MIB)
}

fn full(_: &Path) -> Option<u64> {
    Some(MIB - 1)
}

fn unknown(_: &Path) -> Option<u64> {
    None
}

fn run(a: &mut App, frames: u32) {
    for _ in 0..frames {
        a.update(1.0 / 60.0);
    }
}

fn at(a: &mut App, stem: &str) {
    for _ in 0..32 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        a.apply(Action::NextShelf);
        run(a, 90);
    }
    panic!("{stem} is on no shelf");
}

/// Whether the game goes in, and what is said when it does not.
fn asked(a: &mut App) -> Option<(String, String, String)> {
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    let said = a.launch_notice().map(|n| (n.title.clone(), n.named.clone(), n.advice.clone()));
    assert_eq!(said.is_some(), matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(said.is_some(), a.launch_notice_shown());
    said
}

fn alarm(a: &App) -> Option<(String, &'static str)> {
    let named = a.failing_save();
    assert_eq!(named.is_some(), a.alarm_toast() == Some(Toast::SaveMissing), "{named:?}");
    named
}

fn said(name: &str, cause: &'static str) -> Option<(String, &'static str)> {
    Some((name.to_owned(), cause))
}

const NO_ROOM: &str = "Free some space, or try again to play";

#[test]
fn a_full_card_keeps_a_game_that_saves_by_itself_out_once() {
    for ppsspp in [true, false] {
        for stem in ["Lumines", "Blobby Volley 2"] {
            let card = Card::new(ppsspp);
            let mut a = card.boot(full);
            at(&mut a, stem);
            let notice = ("This game can't be saved".into(), stem.into(), NO_ROOM.into());
            assert_eq!(asked(&mut a), Some(notice));
            assert!(!card.run.path().join("slot-external").exists());
            assert_eq!(asked(&mut a), None, "{stem}: the player asked again");
        }
    }
}

#[test]
fn the_warning_is_for_one_game_and_one_start() {
    let card = Card::new(true);
    let mut a = card.boot(full);
    at(&mut a, "Lumines");
    assert!(asked(&mut a).is_some());
    at(&mut a, "Blobby Volley 2");
    assert!(asked(&mut a).is_some(), "warned about another game");
    at(&mut a, "Lumines");
    assert!(asked(&mut a).is_some(), "the last warning was about another game");
    assert_eq!(asked(&mut a), None);
    a.apply(Action::Eject);
    run(&mut a, 400);
    assert!(asked(&mut a).is_some(), "the next start is not warned about");
    at(&mut a, "Emerald");
    assert_eq!(asked(&mut a), None);
    a.apply(Action::Eject);
    run(&mut a, 400);
    at(&mut a, "Lumines");
    assert!(asked(&mut a).is_some(), "another game was played since the warning");
}

#[test]
fn a_card_with_room_or_that_cannot_say_starts_every_game() {
    for free in [roomy as fn(&Path) -> Option<u64>, unknown] {
        for stem in ["Lumines", "Blobby Volley 2"] {
            let card = Card::new(true);
            let mut a = card.boot(free);
            at(&mut a, stem);
            assert_eq!(asked(&mut a), None);
        }
    }
}

#[test]
fn a_game_whose_save_slot_writes_goes_in_on_a_full_card() {
    let card = Card::new(true);
    let mut a = card.boot(full);
    at(&mut a, "Emerald");
    assert_eq!(asked(&mut a), None);
}

#[test]
fn a_read_only_card_is_said_as_such() {
    let _card = Card::new(true);
    let mut door = slot::outside_saves::OutsideSaves::default();
    door.set_free(full);
    let root = Path::new("nowhere");
    let mut ask = |read_only| door.against(root, Some(Writer::Psp), "Lumines", read_only).map(|n| n.advice);
    assert_eq!(ask(true).as_deref(), Some("The card is read only. Try again to play"));
    assert_eq!(ask(false).as_deref(), Some(NO_ROOM), "another reason is said too");
    assert_eq!(ask(false), None);
}

#[test]
fn a_psp_save_left_empty_is_said_at_the_return_whichever_program_played() {
    for ppsspp in [true, false] {
        let card = Card::new(ppsspp);
        put(card.root.path(), "Saves/PSP/SAVEDATA/OLD/EMPTY.BIN", b"");
        put(card.root.path(), "Saves/PSP/SAVEDATA/ULES1/DATA.BIN", b"whole");
        let empties = |root: &Path| put(root, "Saves/PSP/SAVEDATA/ULES1/DATA.BIN", b"");
        let a = match ppsspp {
            true => card.played_outside("Lumines", |root, _| empties(root)),
            false => card.played_on_the_core(empties),
        };
        assert_eq!(alarm(&a), said("Lumines", "empty save"), "ppsspp {ppsspp}");
        assert!(card.save("ULES1/DATA.BIN").exists(), "nothing of the player's is removed");
    }
}

#[test]
fn a_whole_save_and_one_empty_from_before_say_nothing() {
    for ppsspp in [true, false] {
        let card = Card::new(ppsspp);
        put(card.root.path(), "Saves/PSP/SAVEDATA/OLD/EMPTY.BIN", b"");
        let saves = |root: &Path| put(root, "Saves/PSP/SAVEDATA/ULES1/DATA.BIN", b"whole");
        let a = match ppsspp {
            true => card.played_outside("Lumines", |root, _| saves(root)),
            false => card.played_on_the_core(saves),
        };
        assert_eq!(alarm(&a), None, "ppsspp {ppsspp}");
        let left = std::fs::read_dir(card.root.path().join("Saves/PSP/SYSTEM")).unwrap().count();
        assert_eq!(left, 0, "what tried the card stays on it");
    }
}

/// The card takes nothing more where the PSP's saves go.
fn blocked(root: &Path) {
    let _ = std::fs::remove_dir_all(root.join("Saves/PSP/SYSTEM"));
    put(root, "Saves/PSP/SYSTEM", b"in the way");
}

#[test]
fn a_card_that_takes_nothing_after_a_psp_game_is_said() {
    for ppsspp in [true, false] {
        let card = Card::new(ppsspp);
        let a = match ppsspp {
            true => card.played_outside("Lumines", |root, _| blocked(root)),
            false => card.played_on_the_core(blocked),
        };
        assert_eq!(alarm(&a), said("Lumines", "card error"), "ppsspp {ppsspp}");
    }
}

/// A PPSSPP that never started played nothing, and slot's core takes over.
#[test]
fn a_ppsspp_that_could_not_start_lost_no_save() {
    let card = Card::new(true);
    let a = card.played_outside("Lumines", |root, _| {
        blocked(root);
        put(root, "System/PPSSPP/broken", b"exit 127");
    });
    assert_eq!(alarm(&a), None);
}

#[test]
fn a_game_that_came_back_out_before_it_was_played_lost_no_save() {
    let card = Card::new(false);
    let mut a = card.boot(roomy);
    at(&mut a, "Lumines");
    a.apply(Action::Insert);
    run(&mut a, 5);
    blocked(card.root.path());
    a.apply(Action::Eject);
    run(&mut a, 400);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(alarm(&a), None);
}

#[test]
fn the_word_of_a_pc_game_is_said_and_goes_by_itself() {
    let causes = [("full\n", "card full"), ("read-only\n", "read only"), ("error\n", "card error"), ("?", "card error")];
    for (word, cause) in causes {
        let card = Card::new(true);
        let mut a = card.played_outside("Blobby Volley 2", |_, run| put(run, "slot-unsaved", word.as_bytes()));
        assert_eq!(alarm(&a), said("Blobby Volley 2", cause));
        // Long enough to be read, then never again.
        run(&mut a, 60 * 14);
        assert!(alarm(&a).is_some(), "gone too soon");
        run(&mut a, 60 * 2);
        assert_eq!(alarm(&a), None, "it stays");
        assert_eq!(alarm(&card.boot(roomy)), None, "said twice");
    }
}

#[test]
fn a_pc_game_without_a_word_says_nothing_whatever_the_one_before_left() {
    let card = Card::new(true);
    put(card.run.path(), "slot-unsaved", b"full\n");
    let a = card.played_outside("Blobby Volley 2", |root, _| blocked(root));
    assert_eq!(alarm(&a), None);
}

/// A save that is nowhere but in memory is said before one that is lost already.
#[test]
fn what_can_still_be_lost_is_said_first() {
    let card = Card::new(true);
    let mut a = card.played_outside("Blobby Volley 2", |_, run| put(run, "slot-unsaved", b"full\n"));
    // The console has no room to keep it either.
    let no_room = |_: &Path| Space { total: 64 << 20, free: 0, largest: None };
    let own = card.run.path().join("slot-saves");
    a.open_shelter(&Place { space: no_room, ..Place::sound(own) });
    let saves = card.root.path().join("Saves/GBA");
    let _ = std::fs::remove_dir_all(&saves);
    std::fs::write(&saves, b"in the way").unwrap();
    let job = Job {
        root: card.root.path().to_owned(),
        platform: Platform::Gba,
        core: slot_store::Core::Mgba,
        stem: "Emerald".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    a.held_saves().write(job, a.card_writes());
    assert!(a.held_saves().exposed(), "setup");
    run(&mut a, 60 * 20);
    assert_eq!(a.failing_save(), said("Emerald.sav", "don't turn off"));
    std::fs::remove_file(&saves).unwrap();
    a.held_saves().retry(a.card_writes());
    assert!(!a.held_saves().exposed(), "setup");
    run(&mut a, 2);
    assert_eq!(alarm(&a), said("Blobby Volley 2", "card full"), "never said");
}

/// So is a quick state.
#[test]
fn a_state_that_can_still_be_lost_is_said_first() {
    let card = Card::new(true);
    let mut a = card.played_outside("Blobby Volley 2", |_, run| put(run, "slot-unsaved", b"full\n"));
    let states = card.root.path().join("States");
    let _ = std::fs::remove_dir_all(&states);
    std::fs::write(&states, b"in the way").unwrap();
    let ring = StateRing::new(card.root.path(), Platform::Gba, slot_store::Core::Mgba, "Emerald");
    let state = QuickState::new(ring, "Emerald", vec![7; 32], Vec::new(), "2026-01-01_00-00-00");
    assert!(a.held_states().write(state, a.held_saves(), a.card_writes()).is_err(), "setup");
    run(&mut a, 60 * 20);
    assert_eq!(a.failing_save(), said("Emerald.state", "don't turn off"));
    a.finish_writes();
    std::fs::remove_file(&states).unwrap();
    a.held_states().retry(a.held_saves(), a.card_writes());
    assert!(a.held_states().is_empty(), "setup");
    run(&mut a, 2);
    assert_eq!(alarm(&a), said("Blobby Volley 2", "card full"), "never said");
}

/// More empty saves than the note holds: none is taken for a new one, and the card is still tried.
#[test]
fn too_many_empty_saves_to_write_down_are_not_said_new() {
    let card = Card::new(true);
    for n in 0..400 {
        put(card.root.path(), &format!("Saves/PSP/SAVEDATA/{}{n}/EMPTY.BIN", "S".repeat(170)), b"");
    }
    let a = card.played_outside("Lumines", |_, _| {});
    assert_eq!(alarm(&a), None);
    let a = card.played_outside("Lumines", |root, _| blocked(root));
    assert_eq!(alarm(&a), said("Lumines", "card error"));
}

/// The card's own word, as the console reads it, reaches the launch.
#[test]
fn a_card_gone_read_only_keeps_a_psp_game_out_once() {
    let card = Card::new(false);
    let (mut a, read_only) = common::app_playing_with_card(card.root.path(), "Emerald");
    a.outside_saves_mut().set_free(roomy);
    a.apply(Action::Eject);
    run(&mut a, 400);
    at(&mut a, "Lumines");
    read_only.store(true, std::sync::atomic::Ordering::Relaxed);
    let advice = asked(&mut a).map(|(_, _, advice)| advice);
    assert_eq!(advice.as_deref(), Some("The card is read only. Try again to play"));
    assert_eq!(asked(&mut a), None);
}

/// Not the card the game was started from: its own is not there to be tried.
#[test]
fn another_card_at_the_end_of_a_game_is_not_written_on() {
    let card = Card::new(false);
    let root = card.root.path();
    let mut door = slot::outside_saves::OutsideSaves::default();
    door.begin(root, Some(Writer::Psp), "Lumines");
    door.ended(root, || Err(std::io::Error::other("another one")));
    assert_eq!(door.unsaved().map(|(_, cause)| *cause), Some("card error"));
    assert!(!root.join("Saves/PSP/SYSTEM").exists(), "it was tried");
}

/// On a file system of 1 MiB at most, a tmpfs for one, whose folder is in `SLOT_SMALL_CARD`.
#[test]
#[ignore = "takes a small file system, in SLOT_SMALL_CARD"]
fn a_card_really_full_is_said_full() {
    let small = PathBuf::from(std::env::var_os("SLOT_SMALL_CARD").expect("SLOT_SMALL_CARD"));
    let mut door = slot::outside_saves::OutsideSaves::default();
    assert!(door.against(&small, Some(Writer::Psp), "Lumines", false).is_some(), "it has over 1 MiB");
    door.begin(&small, Some(Writer::Psp), "Lumines");
    door.ended(&small, || Ok(()));
    assert_eq!(door.unsaved(), None, "the card still has room");
    door.begin(&small, Some(Writer::Psp), "Lumines");
    let filled = std::fs::write(small.join("filler"), vec![0; 4 * MIB as usize]);
    assert!(filled.is_err(), "not a small one");
    door.ended(&small, || Ok(()));
    assert_eq!(door.unsaved().map(|(_, cause)| *cause), Some("card full"));
}
