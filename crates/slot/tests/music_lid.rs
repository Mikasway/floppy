//! The music under a closed lid: it alone keeps the console on, and only while it is heard.

mod common;
#[path = "common/wav.rs"]
mod made;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{through, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::music::deck::Heard;
use slot::music::stream::End;
use slot::music::under_lid::UnderLid;
use slot_input::{Action, Btn};
use slot_power::{Battery, Charge, LedState, Platform, Power};
use slot_store::{write_slot_state, SlotState};
use tempfile::TempDir;

const WAIT_S: u64 = 180;

#[derive(Clone, Default)]
struct Panel {
    light: Arc<AtomicU8>,
    sleeps: Arc<AtomicU8>,
    used: Arc<AtomicU8>,
}

impl Platform for Panel {
    fn set_backlight(&mut self, step: u8) {
        self.light.store(step, Ordering::Relaxed);
    }
    fn battery(&self) -> Option<Battery> {
        Some(Battery { percent: 100 - self.used.load(Ordering::Relaxed), charge: self.charge() })
    }
    fn charge(&self) -> Charge {
        Charge::Discharging
    }
    fn set_led(&mut self, _: LedState) {}
    fn poweroff(&mut self) -> ! {
        panic!("never here")
    }
    fn restart(&mut self) -> ! {
        panic!("never here")
    }
    fn root(&self) -> &Path {
        Path::new("sdcard")
    }
    fn now(&self) -> i64 {
        1_800_000_000
    }
    fn set_clock(&mut self, _: i64) {}
    fn set_rumble(&mut self, _: u16) {}
    fn sleep(&mut self) {
        self.sleeps.fetch_add(1, Ordering::Relaxed);
    }
}

struct Console {
    a: App,
    panel: Panel,
    dir: TempDir,
    ms: u64,
}

impl Console {
    /// One track plays.
    fn playing() -> Console {
        Console::with(&["01 One.wav"])
    }

    fn with(tracks: &[&str]) -> Console {
        let mut console = Console::on_shelf(tracks, 0);
        let (end, a) = (Instant::now() + Duration::from_secs(20), &mut console.a);
        while a.shelf_key() != "music" {
            assert!(Instant::now() < end, "no music shelf");
            through(a, Btn::R1);
        }
        while a.music().albums().is_empty() {
            assert!(Instant::now() < end, "no albums");
            a.update(0.0);
        }
        through(a, Btn::A);
        through(a, Btn::A);
        assert!(console.plays(), "setup");
        console.hears(1);
        console
    }

    fn on_shelf(tracks: &[&str], shelf_music: u8) -> Console {
        let dir = tmp_root_with_carts(&["Emerald"]);
        let album = dir.path().join("Music/Album");
        std::fs::create_dir_all(&album).unwrap();
        for track in tracks {
            std::fs::write(album.join(track), made::wav(1, 16, 1, 8_000, 8_000)).unwrap();
        }
        write_slot_state(dir.path(), &SlotState { clock_set: true, shelf_music, ..SlotState::default() }).unwrap();
        let (mut a, panel) = (App::boot(dir.path()), Panel::default());
        a.set_power(Power::new(Box::new(panel.clone()), Duration::from_secs(WAIT_S)));
        std::fs::write(dir.path().join("uptime"), "4321.98 1.00\n").unwrap();
        a.set_under_lid(UnderLid::new(dir.path(), dir.path().join("uptime")));
        Console { a, panel, dir, ms: 0 }
    }

    fn plays(&self) -> bool {
        self.a.music_order().is_some_and(|order| !order.paused)
    }

    fn says(&mut self, end: Option<End>) {
        if let Some(order) = self.a.music_order() {
            self.a.music_heard(Heard { turn: order.turn, ms: self.ms, end, ..Heard::default() });
        }
    }

    fn hears(&mut self, seconds: u64) {
        for _ in 0..seconds * 2 {
            self.ms += 500;
            self.says(None);
            self.a.update(0.5);
        }
    }

    fn waits(&mut self, seconds: u64) {
        (0..seconds * 2).for_each(|_| self.a.update(0.5));
    }

    fn note(&self) -> PathBuf {
        self.dir.path().join("slot-music")
    }

    fn sleeps(&self) -> u8 {
        self.panel.sleeps.load(Ordering::Relaxed)
    }

    /// As with no music at all: no note, the sleep of the console, and off once the wait is over.
    fn goes_as_ever(&mut self) {
        self.a.update(0.0);
        assert!(!self.note().exists(), "the note is gone");
        assert!(!self.plays());
        assert_eq!(self.sleeps(), 1);
        self.waits(WAIT_S - 2);
        assert!(!self.a.powering_off(), "the whole wait");
        self.waits(3);
        assert!(self.a.powering_off());
    }
}

#[test]
fn it_goes_on_under_the_lid_and_the_console_goes_off_after_it() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    assert!(matches!(c.a.phase(), Phase::Doze { .. }));
    assert_eq!(c.panel.light.load(Ordering::Relaxed), 0, "the screen is off");
    c.hears(600);
    assert!(c.plays() && !c.a.powering_off());
    assert_eq!((c.sleeps(), std::fs::read_to_string(c.note()).unwrap().as_str()), (0, "4321\n"));
    c.says(Some(End::Done));
    c.goes_as_ever();
}

#[test]
fn the_note_is_renewed_only_while_it_is_heard() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    c.hears(10);
    std::fs::remove_file(c.note()).unwrap();
    c.hears(6);
    assert!(c.note().exists());
    c.waits(1);
    std::fs::remove_file(c.note()).unwrap();
    // It should play, but nothing comes of it.
    c.waits(8);
    assert!(!c.note().exists() && c.plays());
    c.waits(1);
    c.goes_as_ever();
}

#[test]
fn a_pause_and_a_tap_of_power_sleep_as_ever() {
    let mut c = Console::playing();
    through(&mut c.a, Btn::A);
    assert!(!c.plays(), "setup: paused");
    c.a.apply(Action::LidClose);
    c.goes_as_ever();

    let mut c = Console::playing();
    c.a.apply(Action::PowerTap);
    c.goes_as_ever();
}

#[test]
fn a_file_that_can_not_be_read_ends_it() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    c.hears(5);
    c.says(Some(End::Bad));
    c.goes_as_ever();
}

#[test]
fn it_goes_past_a_file_that_can_not_be_read() {
    let mut c = Console::with(&["01 One.wav", "02 Two.wav", "03 Three.wav"]);
    c.a.apply(Action::LidClose);
    c.says(Some(End::Bad));
    c.hears(5);
    assert!(c.plays() && c.note().exists());
    c.says(Some(End::Done));
    c.hears(300);
    assert!(c.plays() && !c.a.powering_off());

    // The lid closes on the message.
    let mut c = Console::with(&["01 One.wav", "02 Two.wav"]);
    c.says(Some(End::Bad));
    assert!(!c.plays() && c.a.music().bad().is_some(), "setup");
    c.a.apply(Action::LidClose);
    c.hears(300);
    assert!(c.plays() && c.note().exists());
}

#[test]
fn a_console_on_mute_sleeps_as_ever() {
    let mut c = Console::playing();
    for _ in 0..40 {
        c.a.apply(Action::VolumeDown);
    }
    assert!(c.plays() && c.a.output_volume() == 0, "setup");
    c.a.apply(Action::LidClose);
    c.goes_as_ever();
}

#[test]
fn the_music_of_the_shelf_never_keeps_the_console_on() {
    let mut c = Console::on_shelf(&["01 One.wav"], 5);
    let end = Instant::now() + Duration::from_secs(20);
    while !c.plays() {
        assert!(Instant::now() < end, "setup: the shelf's music plays");
        c.a.update(0.1);
    }
    c.a.apply(Action::LidClose);
    c.goes_as_ever();
}

#[test]
fn it_does_not_play_for_ever() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    for _ in 0..12 * 720 {
        assert!(c.plays());
        c.ms += 5_000;
        c.says(None);
        c.a.update(5.0);
    }
    c.goes_as_ever();
}

#[test]
fn a_low_battery_puts_the_console_off() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    c.hears(60);
    c.panel.used.store(98, Ordering::Relaxed);
    for _ in 0..120 {
        if c.a.powering_off() {
            break;
        }
        c.hears(1);
    }
    assert!(c.a.powering_off());
    c.a.update(0.0);
    assert!(!c.note().exists());
    assert_eq!(c.sleeps(), 0, "nothing holds back the power off");
}

#[test]
fn it_plays_on_once_the_lid_opens() {
    let mut c = Console::playing();
    c.a.apply(Action::LidClose);
    c.hears(300);
    c.a.apply(Action::LidOpen);
    c.a.update(0.0);
    assert!(c.plays() && !c.note().exists());
    assert!(matches!(c.a.phase(), Phase::Shelf));
    assert!(c.panel.light.load(Ordering::Relaxed) > 0);
    through(&mut c.a, Btn::A);
    c.a.apply(Action::LidClose);
    c.goes_as_ever();
}

/// Turned off, it leaves nothing for a closed lid, and the shelf has its own music again.
#[test]
fn turned_off_it_leaves_nothing_under_the_lid() {
    for menu in [false, true] {
        let mut c = Console::playing();
        c.a.apply(Action::LidClose);
        c.hears(10);
        assert!(c.note().exists(), "setup: it plays under the lid");
        c.a.apply(Action::LidOpen);
        if menu {
            c.a.apply(Action::QuickMenu);
            [Btn::Up, Btn::A, Btn::B].into_iter().for_each(|b| through(&mut c.a, b));
        } else {
            through(&mut c.a, Btn::Start);
        }
        c.a.apply(Action::LidClose);
        c.goes_as_ever();
    }
}

#[test]
fn turned_off_it_gives_the_shelf_its_own_music_back() {
    let mut c = Console::on_shelf(&["01 One.wav"], 5);
    let end = Instant::now() + Duration::from_secs(20);
    while !c.plays() {
        assert!(Instant::now() < end, "setup: the shelf's music");
        c.a.update(0.01);
    }
    while c.a.shelf_key() != "music" {
        through(&mut c.a, Btn::R1);
    }
    [Btn::A, Btn::A, Btn::Start, Btn::B, Btn::L1].into_iter().for_each(|b| through(&mut c.a, b));
    c.a.update(0.01);
    assert_ne!(c.a.shelf_key(), "music");
    assert!(c.a.music().shelf_order().is_some() && c.plays());
}
