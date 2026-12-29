//! A game that no longer keeps up loses slot's helpers for the time it is played, never the
//! player's settings.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::emu::{CoreState, EmuHandle, Speed};
use slot::keeping_up::REWIND;
use slot_input::Action;
use slot_retro::{AvInfo, ButtonMask, CoreError, MockCore, RetroCore};
use slot_store::read_slot_state;
use slot_ui::Toast;

/// A core whose state alone takes longer than a frame.
struct HeavyState(MockCore, Arc<AtomicUsize>);

impl RetroCore for HeavyState {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.0.load(rom)
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.0.run_frame(input)
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.0.video_xrgb8888()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.0.take_audio();
        Vec::new()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(18));
        self.0.serialize()
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.0.unserialize(data)
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.0.save_ram()
    }
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.0.load_save_ram(data)
    }
    fn av_info(&self) -> AvInfo {
        self.0.av_info()
    }
}

fn heavy(speed: Speed) -> EmuHandle {
    counted(speed).0
}

/// And how many states the core was asked for.
fn counted(speed: Speed) -> (EmuHandle, Arc<AtomicUsize>) {
    let states = Arc::new(AtomicUsize::new(0));
    let ring = Arc::new(Ring::new(4096));
    let emu = EmuHandle::spawn(
        Box::new(HeavyState(MockCore::new(), states.clone())),
        PathBuf::from("mock"),
        ring,
        None,
        None,
    );
    let end = Instant::now() + Duration::from_secs(5);
    while emu.state() != CoreState::Ready {
        assert!(Instant::now() < end, "the core never finished loading");
        std::thread::sleep(Duration::from_millis(2));
    }
    emu.set_speed(speed);
    (emu, states)
}

fn eased_within(emu: &EmuHandle, secs: u64) -> u8 {
    let end = Instant::now() + Duration::from_secs(secs);
    while emu.eased() == 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    emu.eased()
}

#[test]
fn a_state_too_heavy_to_keep_every_frame_lowers_preemptive_frames() {
    let emu = heavy(Speed::Normal);
    emu.set_rewind_recording(false);
    emu.set_preemptive(1);
    assert_eq!(eased_within(&emu, 60), 2, "from one frame to none");
}

#[test]
fn a_rewind_too_heavy_to_record_stops_and_forgets_its_tape() {
    let emu = heavy(Speed::Normal);
    emu.set_rewind_recording(true);
    assert_eq!(eased_within(&emu, 60), REWIND);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(emu.rewind_fill(), 0, "it is still recording");
}

#[test]
fn a_game_loaded_again_for_a_link_keeps_what_was_given_up() {
    let (emu, states) = counted(Speed::Paused);
    emu.set_eased(2 | REWIND);
    emu.set_preemptive(2);
    emu.set_speed(Speed::Normal);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(states.load(Ordering::Relaxed), 0, "a state was taken again");
    assert_eq!(emu.eased(), 2 | REWIND);
}

#[test]
fn neither_a_pause_nor_fast_forward_nor_helpers_turned_off_cut_anything() {
    let paused = heavy(Speed::Paused);
    let fast = heavy(Speed::Fast);
    for emu in [&paused, &fast] {
        emu.set_preemptive(2);
    }
    // As in hardcore: neither helper runs.
    let off = heavy(Speed::Normal);
    off.set_rewind_recording(false);
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!([paused.eased(), fast.eased(), off.eased()], [0; 3]);
}

#[test]
fn the_player_is_told_once_and_the_settings_stay() {
    let dir = common::tmp_root_with_carts(&["Sample"]);
    let mut app = common::app_playing_in(dir.path(), "Sample");
    let settings = read_slot_state(dir.path());
    let later = |app: &mut slot::app::App| {
        let now = app.now();
        app.tick_ms(now + 10_000);
    };
    assert!(app.may_rewind());

    app.set_eased(1);
    assert_eq!(app.toast(), Some(Toast::ReactiveEased));
    later(&mut app);
    app.set_eased(1);
    assert_eq!(app.toast(), None, "said again");
    assert!(app.may_rewind());

    app.set_eased(2 | REWIND);
    assert_eq!(app.toast(), Some(Toast::RewindStopped));
    assert!(!app.may_rewind(), "nothing is recorded, and Rewind is still offered");
    later(&mut app);
    app.set_eased(2 | REWIND);
    app.apply(Action::RewindStart);
    assert_eq!(app.toast(), None, "said again");
    assert_eq!(app.preemptive_frames(), settings.preemptive_frames);
    let kept = read_slot_state(dir.path());
    assert_eq!((kept.preemptive_frames, kept.rewind), (settings.preemptive_frames, true));

    // Another game starts with everything back.
    app.set_eased(0);
    assert!(app.may_rewind());
}
