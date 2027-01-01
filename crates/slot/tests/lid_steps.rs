//! Sleep that catches up: what had no effect is asked for again, and told in `Logs/slot-sleep.log`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_playing_in, boot, clocked, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::audio::{AudioError, AudioSink, Ring, StubSink};
use slot::session::Session;
use slot::wifi::{Fake, Wifi};
use slot_input::Action;
use slot_power::{Battery, Charge, LedState, Platform, Power};

/// A panel that misses the next `deaf` orders it is given.
#[derive(Clone, Default)]
struct Panel {
    shows: Arc<AtomicU8>,
    orders: Arc<AtomicUsize>,
    deaf: Arc<AtomicUsize>,
    root: PathBuf,
}

impl Platform for Panel {
    fn set_backlight(&mut self, step: u8) {
        self.orders.fetch_add(1, Ordering::Relaxed);
        let deaf = self.deaf.load(Ordering::Relaxed);
        match deaf {
            0 => self.shows.store(step, Ordering::Relaxed),
            _ => self.deaf.store(deaf - 1, Ordering::Relaxed),
        }
    }
    fn backlight_is(&self, step: u8) -> Option<bool> {
        Some(self.shows.load(Ordering::Relaxed) == step)
    }
    fn battery(&self) -> Option<Battery> {
        None
    }
    fn charge(&self) -> Charge {
        Charge::Unknown
    }
    fn set_led(&mut self, _state: LedState) {}
    fn poweroff(&mut self) -> ! {
        panic!("never asked to here")
    }
    fn restart(&mut self) -> ! {
        panic!("never asked to here")
    }
    fn root(&self) -> &Path {
        &self.root
    }
    fn now(&self) -> i64 {
        CLOCK_IS_SET
    }
    fn set_clock(&mut self, _secs: i64) {}
    fn set_rumble(&mut self, _strength: u16) {}
}

fn on(a: &mut App, root: &Path) -> Panel {
    let panel = Panel {
        root: root.to_path_buf(),
        ..Panel::default()
    };
    a.set_power(Power::new(Box::new(panel.clone()), Duration::from_secs(60)));
    panel
}

fn run(a: &mut App, ms: u64) {
    for _ in 0..ms / 16 {
        a.tick_ms(a.now() + 16);
        a.lid_sound(true, Some(true));
    }
}

/// The log once it says `word`: it is written by a thread of its own.
fn log(root: &Path, word: &str) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let text = std::fs::read_to_string(root.join("Logs/slot-sleep.log")).unwrap_or_default();
        if text.contains(word) {
            return text;
        }
        assert!(Instant::now() < until, "{word:?} never came:\n{text}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_panel_that_stays_dark_is_lit_again_and_told() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let panel = on(&mut a, d.path());
    let lit = panel.shows.load(Ordering::Relaxed);
    a.apply(Action::LidClose);
    run(&mut a, 100);
    assert_eq!(panel.shows.load(Ordering::Relaxed), 0);

    panel.deaf.store(2, Ordering::Relaxed);
    a.apply(Action::LidOpen);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "the game waits for the panel");
    run(&mut a, 1_000);
    assert_eq!(panel.shows.load(Ordering::Relaxed), lit);

    let text = log(d.path(), "réveil");
    assert!(text.contains("capot fermé : sauvegarde rangée en"), "{text}");
    assert!(text.contains("à l'essai 3"), "{text}");
    assert!(!text.contains("Emerald"), "{text}");
}

#[test]
fn the_log_is_on_the_time_of_the_city() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut state = slot_store::read_slot_state(d.path());
    state.zone = slot_store::Zone::parse("Europe/Paris").unwrap();
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let mut a = boot(d.path());
    on(&mut a, d.path());
    a.apply(Action::LidClose);
    run(&mut a, 100);
    let text = log(d.path(), "capot fermé");
    let summer = slot_store::format_stamp(CLOCK_IS_SET + 2 * 3_600);
    assert!(text.starts_with(&summer), "{summer}: {text}");
}

#[test]
fn a_panel_that_never_answers_is_left_alone_after_a_few_orders() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    let panel = on(&mut a, d.path());
    a.apply(Action::LidClose);
    run(&mut a, 100);
    let before = panel.orders.load(Ordering::Relaxed);
    panel.deaf.store(usize::MAX, Ordering::Relaxed);
    a.apply(Action::LidOpen);
    run(&mut a, 20_000);
    assert_eq!(panel.orders.load(Ordering::Relaxed) - before, 4);
    assert!(log(d.path(), "réveil").contains("écran rallumé : ÉCHEC, essais 4"));
}

#[test]
fn a_network_that_does_not_come_back_is_started_again_once() {
    let d = tmp_root_with_carts(&["Emerald"]);
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let mut a = boot(d.path());
    on(&mut a, d.path());
    let fake = Fake::joined();
    let (said, no_lease) = (fake.log.clone(), fake.no_lease.clone());
    let starts = || said.lock().unwrap().iter().filter(|l| *l == "start").count();
    a.set_wifi(Wifi::inline(Box::new(fake)));
    run(&mut a, 10_000);
    assert!(a.wifi_up(), "no network to lose");

    a.apply(Action::LidClose);
    run(&mut a, 1_000);
    no_lease.store(true, Ordering::SeqCst);
    let before = starts();
    a.apply(Action::LidOpen);
    run(&mut a, 260_000);
    assert_eq!(starts() - before, 2, "once to wake, once again");
    let text = log(d.path(), "Wi-Fi");
    assert!(text.contains("Wi-Fi revenu : ÉCHEC, essais 2"), "{text}");
    assert!(!text.contains("Home"), "{text}");
}

#[test]
fn a_power_off_in_its_sleep_is_told_and_comes_on_time() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let panel = on(&mut a, d.path());
    // Even a panel that will not go dark holds nothing back.
    panel.deaf.store(usize::MAX, Ordering::Relaxed);
    a.apply(Action::LidClose);
    run(&mut a, 59_000);
    assert!(!a.powering_off());
    run(&mut a, 1_100);
    assert!(a.powering_off());
    run(&mut a, 100);
    let text = log(d.path(), "extinction demandée");
    assert!(text.contains("écran éteint : ÉCHEC"), "{text}");
}

#[test]
fn a_card_without_its_folder_breaks_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    let panel = on(&mut a, d.path());
    let lit = panel.shows.load(Ordering::Relaxed);
    std::fs::remove_dir_all(d.path().join("Logs")).unwrap();
    for _ in 0..3 {
        a.apply(Action::LidClose);
        run(&mut a, 100);
        a.apply(Action::LidOpen);
        run(&mut a, 100);
    }
    assert_eq!(panel.shows.load(Ordering::Relaxed), lit);
    assert!(matches!(a.phase(), Phase::Shelf));
}

/// An output that stopped, and starts at the second time it is asked.
struct Stopped(StubSink, Arc<Mutex<usize>>);

impl AudioSink for Stopped {
    fn open(&mut self, rate: u32) -> Result<(), AudioError> {
        self.0.open(rate)
    }
    fn ring(&self) -> Arc<Ring> {
        self.0.ring()
    }
    fn alive(&self) -> Option<bool> {
        Some(*self.1.lock().unwrap() >= 2)
    }
    fn revive(&mut self) {
        *self.1.lock().unwrap() += 1;
    }
}

#[test]
fn a_sound_that_stopped_is_started_again_on_waking() {
    let d = tmp_root_with_carts(&["Emerald"]);
    clocked(d.path());
    let asked = Arc::new(Mutex::new(0));
    let sink = Stopped(StubSink::draining(), asked.clone());
    let mut s = Session::boot_with(d.path().to_path_buf(), Box::new(sink));
    on(s.app_mut(), d.path());
    let run = |s: &mut Session| (0..400).for_each(|_| s.update(0.016));
    s.app_mut().apply(Action::LidClose);
    run(&mut s);
    assert_eq!(*asked.lock().unwrap(), 0, "started again in its sleep");
    s.app_mut().apply(Action::LidOpen);
    run(&mut s);
    assert_eq!(*asked.lock().unwrap(), 2);
    assert!(log(d.path(), "son prêt").contains("à l'essai 3"));
}
