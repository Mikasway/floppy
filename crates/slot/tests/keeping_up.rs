//! A game that no longer keeps up loses slot's helpers for the time it is played, never the
//! player's settings.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::emu::{CoreState, EmuHandle, Speed};
use slot::keeping_up::{REACTIVE, REWIND};
use slot_input::Action;
use slot_retro::{AvInfo, ButtonMask, CoreError, MockCore, RetroCore};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use slot_ui::Toast;

/// A core whose state alone takes longer than a frame.
struct HeavyState(MockCore);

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
    let ring = Arc::new(Ring::new(4096));
    let emu = EmuHandle::spawn(Box::new(HeavyState(MockCore::new())), PathBuf::from("mock"), ring, None, None);
    let end = Instant::now() + Duration::from_secs(5);
    while emu.state() != CoreState::Ready {
        assert!(Instant::now() < end, "the core never finished loading");
        std::thread::sleep(Duration::from_millis(2));
    }
    emu.set_speed(speed);
    emu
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
    assert_eq!(eased_within(&emu, 60), REACTIVE);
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
    let state = SlotState { preemptive_frames: 2, clock_set: true, ..SlotState::default() };
    write_slot_state(dir.path(), &state).unwrap();
    let mut app = common::app_playing_in(dir.path(), "Sample");
    let later = |app: &mut slot::app::App| {
        let now = app.now();
        app.tick_ms(now + 10_000);
    };
    assert!(app.may_rewind());

    app.set_eased(REACTIVE);
    assert_eq!(app.toast(), Some(Toast::ReactiveEased));
    later(&mut app);
    app.set_eased(REACTIVE);
    assert_eq!(app.toast(), None, "said again");
    assert!(app.may_rewind());

    app.set_eased(REACTIVE | REWIND);
    assert_eq!(app.toast(), Some(Toast::RewindStopped));
    assert!(!app.may_rewind(), "nothing is recorded, and Rewind is still offered");
    later(&mut app);
    app.set_eased(REACTIVE | REWIND);
    app.apply(Action::RewindStart);
    assert_eq!(app.toast(), None, "said again");
    assert_eq!(app.preemptive_frames(), 2);
    let kept = read_slot_state(dir.path());
    assert_eq!((kept.preemptive_frames, kept.rewind), (2, state.rewind));

    // Another game starts with everything back.
    app.set_eased(0);
    assert!(app.may_rewind());
}
