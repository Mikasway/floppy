//! A state brings the game's save back with it. When that takes the place of a later one, the
//! later one is kept before it goes from the card.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{app_playing_with, tmp_root_with_carts};
use slot::app::App;
use slot::audio::{AudioSink, StubSink};
use slot::emu::{CoreState, EmuHandle};
use slot::persist;
use slot_retro::{AvInfo, ButtonMask, CoreError, MockCore, RetroCore};
use slot_store::{Core, Platform, StateRing};

const GBA: Platform = Platform::Gba;
const LEN: usize = 8 * 1024;

/// Its states hold the save, as those of the real cores do.
struct Saving(MockCore);

impl RetroCore for Saving {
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
        state.extend(self.0.save_ram().unwrap_or_default());
        Ok(state)
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.0.unserialize(&data[..8])?;
        self.0.load_save_ram(&data[8..])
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

fn state(sav: u8) -> Vec<u8> {
    [vec![0; 8], vec![sav; LEN]].concat()
}

/// The game started from `sav`, on the card too, and from `resume`.
fn play(root: &Path, sav: u8, resume: Option<u8>) -> (App, EmuHandle) {
    std::fs::create_dir_all(root.join("Saves/GBA")).unwrap();
    std::fs::write(root.join("Saves/GBA/Emerald.sav"), vec![sav; LEN]).unwrap();
    let mut sink = StubSink::new();
    sink.open(32_768).unwrap();
    let core = Box::new(Saving(MockCore::new()));
    let rom = PathBuf::from("mock");
    let resume = resume.map(state);
    let emu = EmuHandle::spawn(core, rom, sink.ring(), Some(vec![sav; LEN]), resume);
    let end = Instant::now() + Duration::from_secs(20);
    while emu.state() != CoreState::Ready {
        assert!(Instant::now() < end, "the core never loaded");
        std::thread::sleep(Duration::from_millis(5));
    }
    let app = app_playing_with(root, "Emerald", Box::new(emu.snapshot()));
    (app, emu)
}

fn sav(root: &Path) -> Vec<u8> {
    persist::read_sav(root, GBA, "Emerald").unwrap().unwrap()
}

fn kept(root: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    for day in std::fs::read_dir(root.join("Backups/before-load"))
        .into_iter()
        .flatten()
    {
        let dir = day.unwrap().path().join("Saves/GBA");
        for copy in std::fs::read_dir(dir).unwrap() {
            let bytes = std::fs::read(copy.unwrap().path()).unwrap();
            assert_eq!(bytes.len(), LEN);
            out.push(bytes[0]);
        }
    }
    out.sort();
    out
}

fn push(root: &Path, sav: u8, stamp: &str) {
    let ring = StateRing::new(root, GBA, Core::Mgba, "Emerald");
    ring.push(&state(sav), b"png", stamp).unwrap();
}

/// A save sent by the page, or copied from a computer: the resume state is from before it.
#[test]
fn a_resume_state_from_before_the_save_does_not_cost_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _emu) = play(d.path(), 9, Some(4));
    a.flush_resume();
    assert_eq!(sav(d.path()), vec![4; LEN]);
    assert_eq!(kept(d.path()), [9]);
}

/// `before-load` only holds the last moment: a second load later on takes its place.
#[test]
fn two_old_states_loaded_do_not_cost_the_save() {
    let d = tmp_root_with_carts(&["Emerald"]);
    push(d.path(), 1, "2026-01-01_00-00-01");
    let (mut a, _emu) = play(d.path(), 9, None);
    a.apply_at(slot_input::Action::LoadState, 1_000);
    a.flush_resume();
    a.apply_at(slot_input::Action::LoadState, 200_000);
    a.flush_resume();
    assert_eq!(sav(d.path()), vec![1; LEN]);
    assert_eq!(kept(d.path()), [9]);
}

#[test]
fn a_state_with_the_same_save_makes_no_copy() {
    let d = tmp_root_with_carts(&["Emerald"]);
    push(d.path(), 9, "2026-01-01_00-00-01");
    let (mut a, _emu) = play(d.path(), 9, Some(9));
    a.apply_at(slot_input::Action::LoadState, 1_000);
    a.flush_resume();
    assert!(!d.path().join("Backups").exists());
}

/// No copy, no write: the save stays on the card, and the old one waits.
#[test]
fn without_the_copy_the_save_is_not_written_over() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _emu) = play(d.path(), 9, Some(4));
    let backups = d.path().join("Backups");
    std::fs::write(&backups, b"").unwrap();
    a.flush_resume();
    assert_eq!(sav(d.path()), vec![9; LEN]);
    assert!(
        !a.held_saves().is_empty(),
        "nothing says it was not written"
    );
    std::fs::remove_file(&backups).unwrap();
    a.settle_saves();
    assert_eq!(sav(d.path()), vec![4; LEN]);
    assert_eq!(kept(d.path()), [9]);
}
