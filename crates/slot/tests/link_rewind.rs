//! The rewind tape never reaches across a link: what was traded there is saved on the other
//! console too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::emu::{CoreState, EmuHandle, Speed};
use slot_retro::{AvInfo, ButtonMask, CoreError, LoopbackLink, MockCore, RetroCore};

const NOISE: usize = 256 * 1024;

/// A core whose state is big and never twice the same, so a few snapshots show on the gauge.
struct Noisy(MockCore, u32);

impl RetroCore for Noisy {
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
        self.0.take_audio()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        let mut state = self.0.serialize()?;
        state.extend((0..NOISE).map(|_| {
            self.1 = self.1.wrapping_mul(1664525).wrapping_add(1013904223);
            (self.1 >> 24) as u8
        }));
        Ok(state)
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.0.unserialize(&data[..data.len().min(8)])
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

fn playing_alone() -> EmuHandle {
    let emu = EmuHandle::spawn(
        Box::new(Noisy(MockCore::new(), 1)),
        PathBuf::from("mock"),
        Arc::new(Ring::new(4096)),
        None,
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while emu.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
    emu.set_speed(Speed::Normal);
    fills(&emu, "playing alone");
    emu
}

fn fills(emu: &EmuHandle, when: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while emu.rewind_fill() == 0 {
        assert!(Instant::now() < deadline, "{when}, the tape stayed empty");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn plays(emu: &EmuHandle, frames: u64) {
    let until = emu.published_count() + frames;
    let deadline = Instant::now() + Duration::from_secs(10);
    while emu.published_count() < until {
        assert!(Instant::now() < deadline, "the game stopped running");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_link_empties_the_tape_and_nothing_is_taped_while_it_lasts() {
    let emu = playing_alone();
    emu.begin_link(0, Box::new(LoopbackLink::default()));
    plays(&emu, 10);
    assert_eq!(
        emu.rewind_fill(),
        0,
        "what was played before the link can still be rewound to"
    );
    plays(&emu, 60);
    assert_eq!(emu.rewind_fill(), 0, "the link itself went on the tape");
}

#[test]
fn the_tape_starts_again_from_nothing_once_the_link_is_over() {
    let emu = playing_alone();
    emu.begin_link(0, Box::new(LoopbackLink::default()));
    plays(&emu, 30);
    emu.end_link();
    assert_eq!(
        emu.rewind_fill(),
        0,
        "the link just ended can be rewound into"
    );
    fills(&emu, "after the link");
}
