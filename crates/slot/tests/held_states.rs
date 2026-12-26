//! A quick state the card refuses stays in memory, is tried again until the card takes it, and is
//! there to load, undo or delete meanwhile. The small settings the card refused follow it.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_booting_at, tmp_root_with_carts, Clock, CLOCK_IS_SET};
use slot::app::{App, Phase, UNDO_GRACE_MS};
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::held_states::{HeldStates, Kept, QuickState};
use slot::persist::Snapshot;
use slot::save_shelter::Place;
use slot_input::{Action, Btn, RawEvent};
use slot_store::{
    format_stamp, read_controls, read_slot_state, write_slot_state, Binding, Core, Device,
    GameButton, Moment, Platform, SlotState, StateRing, RING_MAX,
};
use slot_ui::QuickRow;

const ID: &str = "Config/card-id.txt";
const WAITS: &str = "State not saved yet";
const LOST: &str = "Oldest state lost";
const NO_WAY_BACK: &str = "Loaded but no way back kept";
const NAMED: (&str, &str) = ("Emerald.state", "don't turn off");

#[derive(Default)]
struct Bytes {
    gives: Vec<u8>,
    given: Option<Vec<u8>>,
}

/// The core: the state it gives, and the last one it was given.
#[derive(Clone, Default)]
struct Game(Arc<Mutex<Bytes>>);

impl Game {
    fn at(&self, state: Vec<u8>) {
        self.0.lock().unwrap().gives = state;
    }

    fn loaded(&self) -> Option<Vec<u8>> {
        self.0.lock().unwrap().given.clone()
    }
}

impl Snapshot for Game {
    fn state(&self) -> Option<Vec<u8>> {
        Some(self.0.lock().unwrap().gives.clone())
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }

    fn thumb(&self) -> Option<Vec<u8>> {
        Some(photo())
    }

    fn load(&self, state: Vec<u8>) {
        self.0.lock().unwrap().given = Some(state);
    }
}

fn photo() -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 3, 2);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[200, 20, 20].repeat(6)).unwrap();
    writer.finish().unwrap();
    png
}

fn has_a_card(root: &Path) -> bool {
    root.join("a-card").exists()
}

/// Another thread may be reading a file in it: Windows does not move the folder until it is done.
fn moved(from: &Path, to: &Path) {
    let end = Instant::now() + Duration::from_secs(20);
    while let Err(e) = std::fs::rename(from, to) {
        assert!(Instant::now() < end, "{}: {e}", from.display());
        std::thread::yield_now();
    }
}

struct Table {
    d: tempfile::TempDir,
    _own: tempfile::TempDir,
    a: App,
    game: Game,
    clock: Clock,
}

impl Table {
    fn new() -> Self {
        let (d, own) = (tmp_root_with_carts(&["Emerald", "Ruby"]), tempfile::tempdir().unwrap());
        std::fs::write(d.path().join("a-card"), b"").unwrap();
        let seated = SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            ..Default::default()
        };
        write_slot_state(d.path(), &seated).unwrap();
        let (a, clock) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.open_shelter(&Place {
            mounted: has_a_card,
            ..Place::sound(own.path().join("slot-saves"))
        });
        let game = Game::default();
        game.at(vec![1; 64]);
        let mut t = Table { d, _own: own, a, game, clock };
        t.a.set_snapshot(Box::new(t.game.clone()));
        t.a.on_core_ready();
        t.settle(|a| matches!(a.phase(), Phase::Playing { .. }));
        assert!(!t.a.card_alarm(), "setup");
        t
    }

    fn settle(&mut self, done: impl Fn(&App) -> bool) {
        for _ in 0..600 {
            if done(&self.a) {
                return;
            }
            self.a.update(1.0 / 60.0);
        }
        panic!("setup: {:?}", self.a.phase());
    }

    fn root(&self) -> &Path {
        self.d.path()
    }

    fn ring(&self) -> StateRing {
        StateRing::new(self.root(), Platform::Gba, Core::Mgba, "Emerald")
    }

    fn stamps(&self) -> Vec<String> {
        self.ring().list().unwrap().into_iter().map(|e| e.stamp).collect()
    }

    fn states(&self) -> PathBuf {
        self.root().join("States").join("GBA")
    }

    /// Its folder becomes a file: nothing is written in it, nor read.
    fn refuse(&mut self) {
        self.a.finish_writes();
        std::fs::create_dir_all(self.states()).unwrap();
        moved(&self.states(), &self.root().join("States/aside"));
        std::fs::write(self.states(), b"").unwrap();
    }

    fn take(&mut self) {
        self.a.finish_writes();
        std::fs::remove_file(self.states()).unwrap();
        moved(&self.root().join("States/aside"), &self.states());
    }

    fn refuse_settings(&mut self) {
        self.a.finish_writes();
        moved(&self.root().join("Config"), &self.root().join("Config-aside"));
        std::fs::write(self.root().join("Config"), b"").unwrap();
    }

    fn take_settings(&mut self) {
        self.a.finish_writes();
        std::fs::remove_file(self.root().join("Config")).unwrap();
        moved(&self.root().join("Config-aside"), &self.root().join("Config"));
    }

    /// The menu, down to the line of the game's A, waiting for its button.
    fn ask_for_a(&mut self) {
        self.a.apply(Action::QuickMenu);
        let mut path = vec![QuickRow::GameA];
        while let Some(parent) = path.last().and_then(|r| r.parent_in_game()) {
            path.push(parent);
        }
        for step in path.into_iter().rev() {
            common::reach(self, step, |t| t.a.in_game_menu(), |t| t.press(Btn::Down));
            self.press(Btn::A);
        }
    }

    fn choose_pixel(&mut self) {
        self.a.apply(Action::QuickMenu);
        for row in [QuickRow::General, QuickRow::PixelMode] {
            common::reach(self, row, |t| t.a.quick_menu(), |t| t.press(Btn::Down));
            self.press(if row == QuickRow::PixelMode { Btn::Right } else { Btn::A });
        }
    }

    fn pass(&mut self, secs: u64) {
        for _ in 0..secs {
            self.clock.advance(1);
            let now = self.a.now();
            self.a.tick_ms(now + 1_000);
            self.a.finish_writes();
        }
    }

    fn save(&mut self, state: Vec<u8>) {
        self.game.at(state);
        self.a.apply(Action::SaveState);
    }

    fn said(&self) -> Option<String> {
        self.a.toast().map(|t| t.text().to_string())
    }

    fn press(&mut self, btn: Btn) {
        self.a.apply(Action::GbaDown(btn));
        self.a.apply(Action::GbaUp(btn));
    }

    fn named(&self) -> Option<(String, &'static str)> {
        self.a.failing_save()
    }
}

#[test]
fn a_refused_quick_state_lands_once_the_card_is_back() {
    let mut t = Table::new();
    t.refuse();
    let at = format_stamp(t.a.wall_secs());
    t.save(vec![5; 64]);
    assert_eq!(t.said().as_deref(), Some(WAITS));
    assert!(!t.a.refusal_active(t.a.now()), "it shook as if nothing was kept");
    t.pass(25);
    assert_ne!(t.said().as_deref(), Some("State Saved"));
    t.take();
    t.pass(11);
    assert_eq!(t.stamps(), [at.as_str()], "not at the date it was made");
    let (state, thumb) = t.ring().read(&at).unwrap();
    assert_eq!((state, thumb), (vec![5; 64], photo()));
}

#[test]
fn it_is_said_when_it_lands_and_only_then() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(15);
    assert_eq!(t.said(), None);
    t.take();
    let mut said = Vec::new();
    for _ in 0..40 {
        t.pass(1);
        said.extend(t.said());
    }
    said.dedup();
    assert_eq!(said, ["State Saved"]);
}

#[test]
fn the_alarm_names_a_refused_quick_state() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    assert_eq!(t.named(), Some((NAMED.0.into(), NAMED.1)), "before the next frame");
    t.pass(30);
    assert!(t.a.card_alarm());
    assert_eq!(t.named(), Some((NAMED.0.into(), NAMED.1)));
}

#[test]
fn the_alarm_of_a_quick_state_goes_once_the_card_writes_again() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(1);
    assert!(t.a.card_alarm());
    t.take();
    t.pass(11);
    assert!(!t.a.card_alarm(), "it stayed");
    assert_eq!(t.named(), None);
}

/// One that lands says nothing of the others.
#[test]
fn the_alarm_stays_while_another_state_waits() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(1);
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    t.take();
    // Another game's folder this time.
    let ruby = t.states().join("mgba/Ruby");
    std::fs::create_dir_all(ruby.parent().unwrap()).unwrap();
    std::fs::write(&ruby, b"").unwrap();
    for _ in 0..4 {
        if t.a.selected_cart().is_some_and(|c| c.stem == "Ruby") {
            break;
        }
        t.a.apply(Action::ShelfRight);
    }
    assert_eq!(t.a.selected_cart().unwrap().stem, "Ruby", "setup");
    t.a.apply(Action::Insert);
    t.a.set_snapshot(Box::new(t.game.clone()));
    t.a.on_core_ready();
    t.settle(|a| matches!(a.phase(), Phase::Playing { .. }));
    t.save(vec![6; 64]);
    t.pass(25);
    assert_eq!(t.stamps().len(), 1, "Emerald's landed");
    assert!(t.a.card_alarm(), "Emerald's landing hid Ruby's");
    assert_eq!(t.named().unwrap().0, "Ruby.state");
    std::fs::remove_file(&ruby).unwrap();
    t.pass(11);
    assert!(!t.a.card_alarm());
}

/// A state in the console's memory alone goes before a save the console keeps for the card.
#[test]
fn a_state_only_in_memory_goes_before_a_save_that_is_safe() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    std::fs::remove_dir_all(t.root().join("Saves")).unwrap();
    std::fs::write(t.root().join("Saves"), b"").unwrap();
    let job = Job {
        root: t.root().to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: "Ruby".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    assert!(!t.a.held_saves().write(job, t.a.card_writes()).ok, "setup");
    assert!(!t.a.held_saves().exposed(), "setup");
    for _ in 0..12 {
        t.pass(1);
        assert_eq!(t.named(), Some((NAMED.0.into(), NAMED.1)));
    }
    t.take();
    t.pass(11);
    assert_eq!(t.named().unwrap().0, "Ruby.sav", "the save is named in its turn");
}

#[test]
fn three_wait_at_most_and_the_oldest_goes_out_loud() {
    let mut t = Table::new();
    t.refuse();
    for n in 1..=4 {
        t.save(vec![n; 64]);
        let want = if n == 4 { LOST } else { WAITS };
        assert_eq!(t.said().as_deref(), Some(want), "state {n}");
        t.pass(2);
    }
    t.take();
    t.pass(11);
    let kept: Vec<u8> = t.stamps().iter().map(|s| t.ring().read(s).unwrap().0[0]).collect();
    assert_eq!(kept, [4, 3, 2]);
}

#[test]
fn big_states_go_past_the_room_there_is_for_them() {
    let mut t = Table::new();
    t.refuse();
    for n in 1..=3u8 {
        t.save(vec![n; 12 << 20]);
        t.pass(2);
    }
    t.take();
    t.pass(11);
    let kept: Vec<u8> = t.stamps().iter().map(|s| t.ring().read(s).unwrap().0[0]).collect();
    assert_eq!(kept, [3, 2], "36 MiB were kept");
}

/// Not kept, it is refused as it was, and the ones that wait stay.
#[test]
fn a_state_too_big_to_keep_is_refused_and_costs_the_others_nothing() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![1; 64]);
    t.pass(2);
    t.save(vec![2; 33 << 20]);
    assert!(t.a.refusal_active(t.a.now()), "nothing was said");
    assert_ne!(t.said().as_deref(), Some(WAITS));
    t.take();
    t.pass(11);
    let kept: Vec<u8> = t.stamps().iter().map(|s| t.ring().read(s).unwrap().0[0]).collect();
    assert_eq!(kept, [1]);
    assert!(!t.a.card_alarm(), "nothing waits any more");
}

#[test]
fn a_state_still_in_memory_is_undone() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(3);
    t.a.undo(t.a.now());
    assert_eq!(t.said().as_deref(), Some("Save Undone"));
    t.pass(1);
    assert!(!t.a.card_alarm(), "the alarm is about a state nobody wants");
    t.take();
    t.pass(21);
    assert_eq!(t.stamps(), Vec::<String>::new(), "it came back");
}

/// It landed on a full ring in between: the undo gives back the one it pushed out.
#[test]
fn a_state_that_landed_since_is_undone_with_the_one_it_pushed_out() {
    let mut t = Table::new();
    for n in 0..RING_MAX as u8 {
        t.ring().push(&[n; 64], b"old", &format!("2020-01-01_00-00-{n:02}")).unwrap();
    }
    let before = t.stamps();
    t.refuse();
    t.save(vec![99; 64]);
    t.take();
    t.pass(11);
    assert_eq!(t.stamps().len(), RING_MAX);
    assert_ne!(t.stamps(), before, "setup: it did not land");
    assert!(t.a.undo_available(t.a.now()));
    t.a.undo(t.a.now());
    assert_eq!(t.stamps(), before);
    assert_eq!(t.ring().read("2020-01-01_00-00-00").unwrap(), (vec![0; 64], b"old".to_vec()));
}

#[test]
fn the_last_state_loads_from_memory() {
    let mut t = Table::new();
    t.save(vec![1; 64]);
    t.pass(2);
    t.refuse();
    t.save(vec![5; 64]);
    t.game.at(vec![6; 64]);
    t.pass(1);
    t.a.apply(Action::LoadState);
    assert_eq!(t.game.loaded(), Some(vec![5; 64]));
}

#[test]
fn the_album_shows_it_loads_it_and_deletes_it() {
    let mut t = Table::new();
    t.save(vec![1; 64]);
    t.pass(2);
    // The rest of the album is there to read: only this state was refused.
    t.refuse();
    t.save(vec![5; 64]);
    t.take();
    t.a.apply(Action::Polaroids);
    assert_eq!(t.a.polaroid_entries().len(), 2, "{:?}", t.a.phase());
    assert!(t.a.polaroid_entries()[0].stamp > t.a.polaroid_entries()[1].stamp);
    assert_eq!(t.a.polaroid_photos()[0].rgba[..4], [200, 20, 20, 255], "its photo is blank");
    t.press(Btn::A);
    assert_eq!(t.game.loaded(), Some(vec![5; 64]));

    t.a.apply(Action::Polaroids);
    let at = t.a.polaroid_entries().iter().position(|e| !e.is_before_load()).unwrap();
    for _ in 0..at {
        t.press(Btn::Right);
    }
    t.press(Btn::Y);
    t.press(Btn::X);
    t.pass(21);
    assert_eq!(t.stamps().len(), 1, "the deleted state came back");
    assert_eq!(t.ring().read(&t.stamps()[0]).unwrap().0, vec![1; 64]);
    assert!(!t.a.card_alarm());
}

/// A full ring and one that waits are still ten: the plate has room for no more dots.
#[test]
fn the_album_never_shows_more_than_a_full_ring() {
    let mut t = Table::new();
    for n in 0..RING_MAX as u8 {
        t.ring().push(&[n; 64], b"old", &format!("2020-01-01_00-00-{n:02}")).unwrap();
    }
    t.refuse();
    t.save(vec![5; 64]);
    t.take();
    t.a.apply(Action::Polaroids);
    let shown: Vec<_> = t.a.polaroid_entries().iter().map(|e| e.stamp.clone()).collect();
    assert_eq!(shown.len(), RING_MAX);
    assert_eq!(shown.last().unwrap(), "2020-01-01_00-00-01", "the one it will push out");
}

#[test]
fn it_waits_through_an_eject_and_is_there_when_the_game_comes_back() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    t.pass(15);
    assert!(t.a.card_alarm());
    t.a.apply(Action::Insert);
    t.a.set_snapshot(Box::new(t.game.clone()));
    t.a.on_core_ready();
    t.settle(|a| matches!(a.phase(), Phase::Playing { .. }));
    t.game.at(vec![6; 64]);
    t.a.apply(Action::LoadState);
    assert_eq!(t.game.loaded(), Some(vec![5; 64]));
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    t.take();
    t.pass(11);
    assert_eq!(t.stamps().len(), 1, "it did not land from the shelf");
}

/// Two in the same second, and one more once the card is back: a date each.
#[test]
fn no_two_states_share_a_date() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![1; 64]);
    t.save(vec![2; 64]);
    t.take();
    t.save(vec![3; 64]);
    t.pass(11);
    let kept: Vec<u8> = t.stamps().iter().map(|s| t.ring().read(s).unwrap().0[0]).collect();
    assert_eq!(kept, [3, 2, 1]);
}

#[test]
fn what_is_held_gets_a_last_try_before_slot_stops() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(1);
    t.take();
    t.a.settle_saves();
    assert_eq!(t.stamps().len(), 1);
}

/// Another card: its states stay as they are, the full ring with them, and so do its settings.
#[test]
fn another_card_is_given_nothing_and_loses_nothing() {
    let mut t = Table::new();
    let id = std::fs::read(t.root().join(ID)).unwrap();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(1);
    t.take();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    for n in 0..RING_MAX as u8 {
        t.ring().push(&[n; 64], b"old", &format!("2020-01-01_00-00-{n:02}")).unwrap();
    }
    let (theirs, settings) = (t.stamps(), read_slot_state(t.root()));
    t.pass(25);
    t.save(vec![6; 64]);
    assert_eq!(t.said().as_deref(), Some(WAITS));
    t.a.apply(Action::VolumeUp);
    t.pass(25);
    t.a.undo(t.a.now());
    t.save(vec![7; 64]);
    t.pass(1);
    assert_eq!(t.stamps(), theirs);
    assert_eq!(read_slot_state(t.root()).volume, settings.volume, "its settings changed");
    // The first one again, with room.
    std::fs::write(t.root().join(ID), id).unwrap();
    std::fs::remove_dir_all(t.states()).unwrap();
    t.pass(21);
    let kept: Vec<u8> = t.stamps().iter().map(|s| t.ring().read(s).unwrap().0[0]).collect();
    assert_eq!(kept, [7, 5]);
    assert_ne!(read_slot_state(t.root()).volume, settings.volume);
    assert!(!t.a.card_alarm());
}

#[test]
fn a_load_on_another_card_keeps_nothing_there() {
    let mut t = Table::new();
    t.save(vec![1; 64]);
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::LoadState);
    assert_eq!(t.said().as_deref(), Some(NO_WAY_BACK));
    assert!(t.ring().before_load().is_none());
}

#[test]
fn a_load_whose_moment_before_was_not_kept_says_so() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.game.at(vec![6; 64]);
    t.pass(5);
    t.a.apply(Action::LoadState);
    assert_eq!(t.game.loaded(), Some(vec![5; 64]), "the load is what was asked for");
    assert_eq!(t.said().as_deref(), Some(NO_WAY_BACK));
    // It can still be undone for a while.
    assert!(t.a.undo_available(t.a.now()));
    t.take();
    t.pass(21);
    assert!(!t.a.card_alarm(), "that moment is gone: the card is fine");
    t.pass(UNDO_GRACE_MS / 1_000);
    t.a.apply(Action::LoadState);
    assert_eq!(t.said().as_deref(), Some("State Loaded"));
}

#[test]
fn a_setting_the_card_refused_is_written_once_it_can_be() {
    let mut t = Table::new();
    let volume = read_slot_state(t.root()).volume;
    t.refuse_settings();
    t.a.apply(Action::VolumeUp);
    t.pass(2);
    assert!(t.a.card_alarm(), "setup");
    t.take_settings();
    t.pass(21);
    assert!(!t.a.card_alarm(), "the alarm stays for a setting");
    assert_eq!(read_slot_state(t.root()).volume, volume + 5);
}

#[test]
fn buttons_the_card_refused_are_written_once_they_can_be() {
    let mut t = Table::new();
    t.ask_for_a();
    t.refuse_settings();
    t.a.capture_input(RawEvent::Down(Btn::X));
    t.pass(2);
    assert!(t.a.card_alarm(), "setup");
    t.take_settings();
    t.pass(21);
    assert!(!t.a.card_alarm(), "the alarm stays for the buttons");
    assert_eq!(read_controls(t.root()).game(GameButton::A), Binding::plain(Device::X));
}

/// Slot starts again for the other style's faces: not with a state only in memory.
#[test]
fn a_new_style_waits_for_the_state_to_land() {
    for waits in [true, false] {
        let mut t = Table::new();
        t.refuse();
        t.save(vec![5; 64]);
        t.a.apply(Action::Eject);
        t.settle(|a| matches!(a.phase(), Phase::Shelf));
        if !waits {
            t.take();
        }
        t.choose_pixel();
        assert_eq!(t.a.relaunching(), !waits);
        slot_ui::text::set_pixel(false);
    }
}

/// The state alone waits, the game's own files are on the card.
#[test]
fn a_new_style_waits_for_a_state_when_nothing_else_does() {
    let mut t = Table::new();
    for n in 1..RING_MAX {
        t.ring().push(&[1], b"old", &format!("2020-01-01_00-00-{n:02}")).unwrap();
    }
    // A folder: no file to remove to make room.
    std::fs::create_dir(t.ring().entry("2020-01-01_00-00-00").state).unwrap();
    t.save(vec![5; 64]);
    assert_eq!(t.said().as_deref(), Some(WAITS), "setup");
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    t.a.finish_writes();
    assert!(t.a.held_saves().is_empty(), "setup");
    t.choose_pixel();
    let relaunching = t.a.relaunching();
    slot_ui::text::set_pixel(false);
    assert!(!relaunching);
}

#[test]
fn a_new_style_is_not_written_to_another_card() {
    let mut t = Table::new();
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    t.a.finish_writes();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    let theirs = std::fs::read(t.root().join("Config/slot.state")).unwrap();
    t.choose_pixel();
    slot_ui::text::set_pixel(false);
    t.a.finish_writes();
    assert_eq!(std::fs::read(t.root().join("Config/slot.state")).unwrap(), theirs);
}

/// The change was not made, or its moment has gone: there is nothing to write again.
#[test]
fn what_is_not_tried_again_leaves_the_alarm_with_the_next_write() {
    let mut t = Table::new();
    let once = [
        "visibility",
        "game screen",
        "series",
        "session start",
        "screenshot",
        "delete screenshot",
        "status.txt",
        "protect state",
    ];
    for what in once {
        t.a.card_writes().failed(what, &std::io::Error::other("no"));
        t.pass(21);
        assert!(!t.a.card_alarm(), "{what}");
    }
}

#[test]
fn a_status_is_not_written_to_another_card() {
    let mut t = Table::new();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut t, row, |t| t.a.in_game_menu(), |t| t.press(Btn::Down));
        t.press(Btn::A);
    }
    assert!(t.a.status_view().is_some(), "setup: the list is not open");
    t.press(Btn::Up);
    t.press(Btn::A);
    assert_eq!(t.a.toast(), Some(slot_ui::Toast::CardUnwritable));
    assert!(!t.root().join("Config/status.txt").exists());
}

#[test]
fn a_finished_game_ticks_no_box_on_another_card() {
    let mut t = Table::new();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Finished] {
        common::reach(&mut t, row, |t| t.a.in_game_menu(), |t| t.press(Btn::Down));
        t.press(Btn::A);
    }
    let finished = slot::status_list::Mark::Finished;
    while t.a.status_view().expect("setup: the list is not open").1 != finished {
        t.press(Btn::Down);
    }
    t.press(Btn::A);
    assert!(!t.root().join("Config/series.txt").exists());
}

#[test]
fn a_box_is_not_ticked_on_another_card() {
    let mut t = Table::new();
    t.a.apply(Action::Eject);
    t.settle(|a| matches!(a.phase(), Phase::Shelf));
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::AutoCollections] {
        common::reach(&mut t, row, |t| t.a.quick_menu(), |t| t.press(Btn::Down));
        t.press(Btn::A);
    }
    t.press(Btn::A);
    assert!(!t.root().join("Config/series.txt").exists());
    assert!(t.a.card_writes().refused("series"), "setup: nothing was ticked");
}

/// `n` states on the card from the oldest, those of `kept` protected, then one it refuses.
fn full_and_one_that_waits(n: usize, kept: std::ops::Range<usize>) -> Table {
    let mut t = Table::new();
    for i in 0..n {
        let stamp = format!("2020-01-01_00-00-{i:02}");
        t.ring().put_back(&[i as u8; 64], b"old", &stamp).unwrap();
        if kept.contains(&i) {
            assert!(t.ring().protect(&stamp).unwrap());
        }
    }
    t.refuse();
    t.save(vec![99; 64]);
    t.take();
    t.a.apply(Action::Polaroids);
    t
}

fn shown(t: &Table) -> Vec<String> {
    t.a.polaroid_entries().iter().map(|e| e.stamp.clone()).collect()
}

#[test]
fn the_album_shows_what_will_be_left_when_some_are_protected() {
    let all = RING_MAX + 2;
    for (n, kept) in [(all, 0..2), (all, RING_MAX..all), (all, 0..0), (RING_MAX, 0..2)] {
        let mut t = full_and_one_that_waits(n, kept.clone());
        let before = shown(&t);
        t.a.apply(Action::Polaroids);
        t.pass(11);
        assert_eq!(before, t.stamps(), "{n} on the card, {kept:?} protected");
    }
}

#[test]
fn a_state_that_lands_pushes_out_none_that_is_protected_and_its_undo_brings_the_other_back() {
    let mut t = full_and_one_that_waits(RING_MAX + 1, 0..1);
    t.a.apply(Action::Polaroids);
    t.pass(11);
    assert_eq!(t.stamps().len(), RING_MAX + 1);
    assert!(t.stamps().contains(&"2020-01-01_00-00-00".into()), "the protected one went");
    assert!(!t.stamps().contains(&"2020-01-01_00-00-01".into()), "setup: none was pushed out");
    t.a.apply(Action::Polaroids);
    t.press(Btn::X);
    let all: Vec<_> = (0..=RING_MAX).rev().map(|i| format!("2020-01-01_00-00-{i:02}")).collect();
    assert_eq!(t.stamps(), all);
}

#[test]
fn a_state_that_waits_is_not_protected_and_leaves_no_mark() {
    let mut t = full_and_one_that_waits(0, 0..0);
    t.press(Btn::Start);
    assert_eq!(t.said().as_deref(), Some(WAITS));
    assert!(!t.a.polaroid_entries()[0].protected);
    assert!(!t.a.card_writes().refused("protect state"), "the alarm has one more");
    t.pass(11);
    let landed = t.ring().list().unwrap();
    assert!(landed.len() == 1 && !landed[0].protected, "{landed:?}");
    t.press(Btn::Start);
    assert!(t.ring().list().unwrap()[0].protected, "it can be once it is on the card");
}

#[test]
fn a_state_is_not_protected_on_another_card() {
    let mut t = Table::new();
    t.save(vec![5; 64]);
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::Polaroids);
    t.press(Btn::Start);
    assert!(!t.ring().list().unwrap()[0].protected);
}

fn session_begins(t: &mut Table) {
    t.a.begin_session(Some(vec![9; 64]));
    t.a.set_game_ready(true);
    t.a.finish_writes();
}

#[test]
fn the_start_of_a_session_never_has_the_date_of_a_state_that_waits() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.take();
    session_begins(&mut t);
    let start = t.ring().moment(Moment::SessionStart).expect("setup: not kept").stamp;
    t.a.apply(Action::Polaroids);
    let dates: Vec<_> = t.a.polaroid_entries().iter().map(|e| e.stamp.clone()).collect();
    assert_eq!(dates.len(), 2);
    assert!(dates[0] == start && dates[0] > dates[1], "{dates:?}");
}

#[test]
fn the_start_of_a_session_is_not_written_to_another_card() {
    let mut t = Table::new();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    session_begins(&mut t);
    assert!(t.ring().moment(Moment::SessionStart).is_none());
}

#[test]
fn a_moment_is_not_deleted_from_another_card() {
    let mut t = Table::new();
    session_begins(&mut t);
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.apply(Action::Polaroids);
    assert_eq!(t.a.polaroid_entries().len(), 1, "setup");
    t.press(Btn::Y);
    t.press(Btn::X);
    assert!(t.ring().moment(Moment::SessionStart).is_some());
}

/// A folder of states that takes nothing: a file is in its place.
fn closed_ring(root: &Path, stem: &str) -> StateRing {
    let dir = root.join("States/GBA/mgba").join(stem);
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(dir, b"").unwrap();
    StateRing::new(root, Platform::Gba, Core::Mgba, stem)
}

fn state_of(ring: StateRing, stem: &str, secs: i64) -> QuickState {
    QuickState::new(ring, stem, vec![1; 8], photo(), &format_stamp(CLOCK_IS_SET + secs))
}

#[test]
fn the_album_leaves_out_the_states_of_another_game() {
    let d = tempfile::tempdir().unwrap();
    let (states, saves, card) = (HeldStates::default(), HeldSaves::default(), CardWrites::default());
    for (n, stem) in ["Emerald", "Ruby"].into_iter().enumerate() {
        let state = state_of(closed_ring(d.path(), stem), stem, n as i64);
        assert_eq!(states.write(state, &saves, &card).err(), Some(Kept::Yes), "setup");
    }
    let shown = states.with(&StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald"));
    let shown: Vec<_> = shown.into_iter().map(|e| e.stamp).collect();
    assert_eq!(shown, [format_stamp(CLOCK_IS_SET)]);
}

/// On the card, but the one it pushes out would not go: it is tried again, and shown once.
#[test]
fn a_state_the_card_has_all_the_same_is_shown_once() {
    let d = tempfile::tempdir().unwrap();
    let ring = || StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    for n in 1..RING_MAX {
        ring().push(&[1], b"old", &format!("2020-01-01_00-00-{n:02}")).unwrap();
    }
    // A folder: it is listed, and no file to remove.
    std::fs::create_dir(ring().entry("2020-01-01_00-00-00").state).unwrap();
    let (states, saves, card) = (HeldStates::default(), HeldSaves::default(), CardWrites::default());
    let written = states.write(state_of(ring(), "Emerald", 0), &saves, &card);
    assert_eq!(written.err(), Some(Kept::Yes), "setup");
    assert_eq!(ring().list().unwrap().len(), RING_MAX + 1, "setup: the card does not have it");
    let shown: Vec<_> = states.with(&ring()).into_iter().map(|e| e.stamp).collect();
    let mut once = shown.clone();
    once.dedup();
    assert_eq!(shown, once);
}

#[test]
fn the_alarm_names_a_game_once_and_every_save_that_can_be_lost() {
    let d = tempfile::tempdir().unwrap();
    let (states, saves, card) = (HeldStates::default(), HeldSaves::default(), CardWrites::default());
    closed_ring(d.path(), "Emerald");
    for n in 0..2 {
        let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
        assert!(states.write(state_of(ring, "Emerald", n), &saves, &card).is_err(), "setup");
    }
    assert_eq!(states.all_failing(&saves), [(NAMED.0.to_string(), NAMED.1)]);
    // What the console keeps goes with the power: this save is only in memory too.
    let own = tempfile::tempdir().unwrap();
    let place = Place { lasting: false, ..Place::sound(own.path().join("slot-saves")) };
    saves.open_shelter(&place, d.path(), &card);
    std::fs::write(d.path().join("Saves"), b"").unwrap();
    let job = Job {
        root: d.path().to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: "Ruby".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    assert!(!saves.write(job, &card).ok, "setup");
    assert!(saves.exposed(), "setup");
    let named = states.all_failing(&saves);
    assert_eq!(named, [("Ruby.sav".to_string(), NAMED.1), (NAMED.0.to_string(), NAMED.1)]);
}

/// A bad card takes seconds over each try: ten seconds apart, not every frame.
#[test]
fn the_card_is_left_alone_between_two_tries() {
    let mut t = Table::new();
    t.refuse();
    t.save(vec![5; 64]);
    t.pass(1);
    t.take();
    t.pass(6);
    assert_eq!(t.stamps(), Vec::<String>::new(), "tried again at once");
    t.pass(5);
    assert_eq!(t.stamps().len(), 1);
}

#[test]
fn an_undo_takes_nothing_off_another_card() {
    let mut t = Table::new();
    t.save(vec![5; 64]);
    t.pass(1);
    let before = t.stamps();
    assert_eq!(before.len(), 1, "setup");
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.undo(t.a.now());
    assert_eq!(t.stamps(), before);
}

#[test]
fn buttons_are_not_written_to_another_card() {
    let mut t = Table::new();
    let id = std::fs::read(t.root().join(ID)).unwrap();
    let theirs = read_controls(t.root()).game(GameButton::A);
    t.ask_for_a();
    t.a.finish_writes();
    std::fs::write(t.root().join(ID), [b'b'; 32]).unwrap();
    t.a.capture_input(RawEvent::Down(Btn::X));
    assert_eq!(read_controls(t.root()).game(GameButton::A), theirs);
    assert!(t.a.card_writes().refused("controls"));
    std::fs::write(t.root().join(ID), id).unwrap();
    t.pass(21);
    assert_eq!(read_controls(t.root()).game(GameButton::A), Binding::plain(Device::X));
}

/// They are written on the frame's own thread: not to a card that just refused the settings.
#[test]
fn buttons_wait_for_the_settings_to_pass() {
    let mut t = Table::new();
    let state = t.root().join("Config/slot.state");
    let controls = t.root().join("Config/controls.txt");
    t.a.finish_writes();
    let _ = std::fs::remove_file(&controls);
    std::fs::remove_file(&state).unwrap();
    std::fs::create_dir_all(state.join("in-the-way")).unwrap();
    t.a.apply(Action::VolumeUp);
    t.pass(2);
    assert!(t.a.card_writes().refused("slot.state"), "setup");
    t.a.card_writes().failed("controls", &std::io::Error::other("no"));
    t.pass(25);
    assert!(!controls.exists(), "written while the settings were refused");
    std::fs::remove_dir_all(&state).unwrap();
    t.pass(21);
    assert!(controls.exists());
    assert!(!t.a.card_alarm());
}
