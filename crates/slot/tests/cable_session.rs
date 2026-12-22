mod common;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::emu::{CoreState, EmuHandle, Speed};
use slot::persist::Snapshot;
use slot_retro::{AvInfo, ButtonMask, CoreError, LinkChannel, MockCore, RetroCore};

#[derive(Default)]
struct Wire {
    a: VecDeque<Vec<u8>>,
    b: VecDeque<Vec<u8>>,
}

struct End {
    wire: Arc<Mutex<Wire>>,
    first: bool,
}

impl LinkChannel for End {
    fn send(&mut self, _flags: i32, buf: &[u8]) {
        let mut w = self.wire.lock().unwrap();
        match self.first {
            true => w.a.push_back(buf.to_vec()),
            false => w.b.push_back(buf.to_vec()),
        }
    }
    fn try_recv(&mut self) -> Option<Vec<u8>> {
        let mut w = self.wire.lock().unwrap();
        match self.first {
            true => w.b.pop_front(),
            false => w.a.pop_front(),
        }
    }
}

fn spawn(ring: Arc<Ring>) -> EmuHandle {
    let emu = EmuHandle::spawn(
        Box::new(MockCore::new()),
        PathBuf::from("mock"),
        ring,
        None,
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while emu.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
    emu
}

#[test]
fn a_cable_session_steps_both_consoles() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let host = spawn(Arc::new(Ring::new(4096)));
    let join = spawn(Arc::new(Ring::new(4096)));

    host.begin_cable(
        0,
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        1,
        Box::new(End {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(5);
    while host.linked_frames() < 30 || join.linked_frames() < 30 {
        assert!(
            Instant::now() < deadline,
            "the pair stalled at host {} / joiner {} linked frames",
            host.linked_frames(),
            join.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_joiner_runs_the_hosts_machine_and_not_its_own() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let host = spawn(Arc::new(Ring::new(4096)));
    let join = spawn(Arc::new(Ring::new(4096)));

    join.set_speed(Speed::Normal);
    let deadline = Instant::now() + Duration::from_secs(5);
    while join.published_count() < 20 {
        assert!(Instant::now() < deadline, "the joiner never ran alone");
        std::thread::sleep(Duration::from_millis(10));
    }
    join.set_speed(Speed::Paused);

    host.begin_cable(
        0,
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        1,
        Box::new(End {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(10);
    while join.linked_frames() < 20 {
        assert!(
            Instant::now() < deadline,
            "the joiner never started: {} linked frames",
            join.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let (joined, hosted) = (join.snapshot(), host.snapshot());
    assert!(
        !joined.save_ram_trusted() && !joined.resume_trusted(),
        "the joiner would save the host's game over its own"
    );
    assert!(
        hosted.save_ram_trusted() && hosted.resume_trusted(),
        "the host stopped saving its own game"
    );
}

#[test]
fn a_peer_that_never_speaks_stalls_rather_than_guessing() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let lonely = spawn(Arc::new(Ring::new(4096)));
    lonely.begin_cable(
        0,
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    lonely.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(5);
    while !lonely.link_lost() {
        assert!(
            Instant::now() < deadline,
            "a silent peer was never reported lost; linked frames {}",
            lonely.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        lonely.linked_frames() <= slot::cable::DELAY,
        "it ran {} frames with nobody on the other end",
        lonely.linked_frames()
    );
}

/// A core that will not take a state, and says when it was asked to.
struct Picky(MockCore, Arc<AtomicBool>);

impl RetroCore for Picky {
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
        self.0.serialize()
    }
    fn unserialize(&mut self, _data: &[u8]) -> Result<(), CoreError> {
        self.1.store(true, Ordering::Release);
        Err(CoreError::State("half of it went in".into()))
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

#[test]
fn a_joiner_whose_core_chokes_on_the_hosts_state_is_no_longer_trusted() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let host = spawn(Arc::new(Ring::new(4096)));
    let asked = Arc::new(AtomicBool::new(false));
    let join = EmuHandle::spawn(
        Box::new(Picky(MockCore::new(), asked.clone())),
        PathBuf::from("mock"),
        Arc::new(Ring::new(4096)),
        None,
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while join.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }

    host.begin_cable(
        0,
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        1,
        Box::new(End {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(10);
    while !asked.load(Ordering::Acquire) {
        assert!(Instant::now() < deadline, "the host's state never came");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    let joined = join.snapshot();
    assert!(
        !joined.save_ram_trusted() && !joined.resume_trusted(),
        "a game the host's state went into in part would be saved over the joiner's own"
    );
}

#[test]
fn a_host_sent_a_state_by_its_joiner_keeps_its_own_game_and_its_saves() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let asked = Arc::new(AtomicBool::new(false));
    let host = EmuHandle::spawn(
        Box::new(Picky(MockCore::new(), asked.clone())),
        PathBuf::from("mock"),
        Arc::new(Ring::new(4096)),
        None,
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
    host.begin_cable(
        0,
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    host.set_speed(Speed::Normal);
    {
        // What a joiner has no business sending: an empty state, then a whole one.
        let mut w = wire.lock().unwrap();
        w.b.extend(slot::cable::state_packets(&[]));
        w.b.extend(slot::cable::state_packets(&7u64.to_le_bytes()));
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while !wire.lock().unwrap().b.is_empty() {
        assert!(Instant::now() < deadline, "the host never read the wire");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !asked.load(Ordering::Acquire),
        "the host tried to load what its joiner sent"
    );
    let hosted = host.snapshot();
    assert!(
        hosted.save_ram_trusted() && hosted.resume_trusted(),
        "a joiner turned the host's saves off"
    );
}
