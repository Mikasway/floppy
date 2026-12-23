//! Vol+ and Vol- while a PC game (a port) has the screen and slot itself is stopped. `port.sh`
//! runs this as `slot --port-volume` for as long as the game, and stops it with a TERM before it
//! puts the mixer back.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use slot_input::{Action, Btn, Gestures, Millis, RawEvent, MUTE_CHORD_MS};
use slot_power::{has_bit, DevicePlatform, Platform};
use slot_store::{read_slot_state, write_slot_state, SlotState, VOLUME_MAX};

use crate::app::VOLUME_STEP;
use crate::input::evdev::{decode, Keymap, EVENT_BYTES};
use crate::port_handoff::mixer_step;

/// A held key repeats, and is looked at this often. No key held, nothing wakes the process.
const HELD_MS: Millis = 20;
/// The level goes to the card after this pause: the lid and a held power button turn the console
/// off without a word, and a press must not cost a write.
const SAVE_AFTER_MS: Millis = 2_000;

const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;

/// A level and whether it is muted.
type Level = (u8, bool);

/// The volume keys as slot answers them, on the levels slot left: the speaker's, the headphones'.
pub struct Keys {
    gestures: Gestures,
    held: Vec<Btn>,
    levels: [Level; 2],
    /// The settings as the card has them.
    saved: SlotState,
    before: Vec<(Millis, Level)>,
    save_at: Option<Millis>,
}

fn levels(s: &SlotState) -> [Level; 2] {
    [(s.volume, s.muted), (s.volume_hp, s.muted_hp)]
}

impl Keys {
    pub fn new(state: &SlotState) -> Keys {
        Keys {
            gestures: Gestures::new(),
            held: Vec::new(),
            levels: levels(state),
            saved: state.clone(),
            before: Vec::new(),
            save_at: None,
        }
    }

    /// What is heard, as `App::output_volume` says it.
    pub fn output(&self, headphones: bool) -> u8 {
        match self.levels[usize::from(headphones)] {
            (_, true) => 0,
            (level, false) => level,
        }
    }

    /// Whether the event did something to the volume. Every button but the two is the game's.
    pub fn feed(&mut self, ev: RawEvent, now: Millis, headphones: bool) -> bool {
        let (RawEvent::Down(b) | RawEvent::Up(b)) = ev;
        if !matches!(b, Btn::VolUp | Btn::VolDown) {
            return false;
        }
        self.held.retain(|h| *h != b);
        if ev == RawEvent::Down(b) {
            self.held.push(b);
        }
        let actions = self.gestures.feed(ev, now);
        self.apply(&actions, now, headphones)
    }

    pub fn tick(&mut self, now: Millis, headphones: bool) -> bool {
        let actions = self.gestures.tick(now);
        self.apply(&actions, now, headphones)
    }

    /// As `App::adjust` and `App::mute_toggle`; tests/port_volume.rs holds the two together.
    fn apply(&mut self, actions: &[Action], now: Millis, headphones: bool) -> bool {
        let out = &mut self.levels[usize::from(headphones)];
        for action in actions {
            if *action == Action::MuteToggle {
                // The presses that made the pair moved the level: it goes back.
                let recent = |(at, _): &&(Millis, Level)| now.saturating_sub(*at) <= MUTE_CHORD_MS;
                if let Some((_, was)) = self.before.iter().find(recent) {
                    *out = *was;
                }
                self.before.clear();
                out.1 = !out.1;
                continue;
            }
            if self.before.len() == 2 {
                self.before.remove(0);
            }
            self.before.push((now, *out));
            *out = match action {
                Action::VolumeUp => (out.0.saturating_add(VOLUME_STEP).min(VOLUME_MAX), false),
                _ => (out.0.saturating_sub(VOLUME_STEP), false),
            };
        }
        if !actions.is_empty() {
            self.save_at = Some(now + SAVE_AFTER_MS);
        }
        !actions.is_empty()
    }

    /// How long to sleep when no key comes; none, until one does.
    pub fn wakes_in(&self, now: Millis) -> Option<Millis> {
        let held = (!self.held.is_empty()).then_some(HELD_MS);
        let save = self.save_at.map(|at| at.saturating_sub(now));
        held.into_iter().chain(save).min()
    }

    pub fn save_due(&self, now: Millis) -> bool {
        self.save_at.is_some_and(|at| now >= at)
    }

    /// The levels, in the settings slot left on the card.
    pub fn save(&mut self, root: &Path) {
        self.save_at = None;
        if self.levels == levels(&self.saved) {
            return;
        }
        let mut state = read_slot_state(root);
        // A file that cannot be read gives default settings or an empty list: they must not
        // replace it.
        if state != self.saved {
            eprintln!("slot: port volume: slot.state is not the one it was, left alone");
            return;
        }
        [(state.volume, state.muted), (state.volume_hp, state.muted_hp)] = self.levels;
        match write_slot_state(root, &state) {
            Ok(()) => self.saved = state,
            Err(e) => eprintln!("slot: port volume: slot.state: {e}"),
        }
    }
}

enum Msg {
    Key(RawEvent),
    #[cfg(target_os = "linux")]
    Stop,
}

pub fn run(root: &Path) {
    let (tx, rx) = channel();
    // First: the threads started below leave the signal to the one that waits for it.
    #[cfg(target_os = "linux")]
    stop_on_term(tx.clone());
    let keymap = Keymap::of_system();
    let nodes = volume_nodes(keymap, Path::new("/dev/input"), Path::new("/sys/class/input"));
    // port.sh looks for the start of this line in the binary before it runs it: a slot from
    // before this option would take it for a normal start.
    eprintln!("slot: port volume keys: {nodes:?}");
    for node in nodes {
        let tx = tx.clone();
        std::thread::spawn(move || read_node(keymap, &node, &tx));
    }
    drop(tx);

    let power = DevicePlatform::new(root.to_path_buf());
    let mut keys = Keys::new(&read_slot_state(root));
    let began = Instant::now();
    let now = || began.elapsed().as_millis() as Millis;
    let mut headphones = false;
    let mut set = None;
    loop {
        let got = match keys.wakes_in(now()) {
            Some(ms) => rx.recv_timeout(Duration::from_millis(ms)),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let moved = match got {
            Ok(Msg::Key(ev)) => {
                headphones = power.headphones();
                keys.feed(ev, now(), headphones)
            }
            Err(RecvTimeoutError::Timeout) => keys.tick(now(), headphones),
            #[cfg(target_os = "linux")]
            Ok(Msg::Stop) => break,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let step = mixer_step(keys.output(headphones));
        if moved && set != Some(step) {
            set_mixer(step);
            set = Some(step);
        }
        if keys.save_due(now()) {
            keys.save(root);
        }
    }
    keys.save(root);
}

/// Waited for: once this process has ended, nothing of it moves the mixer.
fn set_mixer(step: u8) {
    let amixer = std::env::var_os("AGS_AMIXER").unwrap_or_else(|| "amixer".into());
    let done = Command::new(amixer)
        .args(["-q", "sset", "digital volume", &step.to_string()])
        .stdin(Stdio::null())
        .status();
    if !done.as_ref().is_ok_and(|s| s.success()) {
        eprintln!("slot: port volume: amixer: {done:?}");
    }
}

/// The nodes a volume key can come from. The sticks alone would wake the process all along.
pub fn volume_nodes(keymap: Keymap, dev: &Path, sys: &Path) -> Vec<PathBuf> {
    let mut nodes = keymap.pick_devices(dev, sys);
    nodes.retain(|node| {
        let caps = node
            .file_name()
            .map(|name| sys.join(name).join("device/capabilities/key"))
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        [KEY_VOLUMEDOWN, KEY_VOLUMEUP].iter().any(|key| has_bit(&caps, *key))
    });
    nodes
}

/// Opened beside the game and gptokeyb, never grabbed: they get every event too.
fn read_node(keymap: Keymap, node: &Path, tx: &Sender<Msg>) {
    let mut file = match std::fs::File::open(node) {
        Ok(f) => f,
        Err(e) => return eprintln!("slot: port volume: {}: {e}", node.display()),
    };
    #[cfg(target_os = "linux")]
    only_volume_keys(&file);
    let mut buf = [0u8; EVENT_BYTES * 16];
    loop {
        let read = match file.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return eprintln!("slot: port volume: {}: {e}", node.display()),
        };
        let events = buf[..read].chunks_exact(EVENT_BYTES).filter_map(decode);
        for ev in events.filter_map(|ev| keymap.to_raw(ev)) {
            if tx.send(Msg::Key(ev)).is_err() {
                return;
            }
        }
    }
}

/// Where the volume keys share a node with the sticks, the kernel keeps the rest from this reader
/// alone. A kernel that cannot sends everything, and `Keys` passes over it.
#[cfg(target_os = "linux")]
fn only_volume_keys(file: &std::fs::File) {
    use std::os::fd::AsRawFd;
    // struct input_mask, for EVIOCSMASK: _IOW('E', 0x93, struct input_mask).
    #[repr(C)]
    struct InputMask {
        kind: u32,
        bytes: u32,
        codes: u64,
    }
    const EVIOCSMASK: u32 = 0x4010_4593;
    let volume = [0u64, 1 << (KEY_VOLUMEDOWN - 64) | 1 << (KEY_VOLUMEUP - 64)];
    let none = [0u64; 2];
    for (kind, codes) in [
        (crate::input::evdev::EV_KEY, &volume),
        (crate::input::evdev::EV_ABS, &none),
    ] {
        let mask = InputMask {
            kind: kind.into(),
            bytes: 16,
            codes: codes.as_ptr() as u64,
        };
        unsafe { libc::ioctl(file.as_raw_fd(), EVIOCSMASK as _, &mask) };
    }
}

/// TERM as a message, so it wakes the loop and waits for a write under way. The same comes when
/// port.sh dies without a word: nobody would be left to stop this process.
#[cfg(target_os = "linux")]
fn stop_on_term(tx: Sender<Msg>) {
    unsafe {
        let mut term: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut term);
        libc::sigaddset(&mut term, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &term, std::ptr::null_mut());
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
        std::thread::spawn(move || {
            let mut got = 0;
            libc::sigwait(&term, &mut got);
            let _ = tx.send(Msg::Stop);
        });
    }
}
