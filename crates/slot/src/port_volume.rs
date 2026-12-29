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
use slot_store::{known_slot_state, write_slot_state, SlotState, VOLUME_MAX};

use crate::app::VOLUME_STEP;
use crate::input::evdev::{decode, Keymap, EVENT_BYTES};
use crate::port_handoff::mixer_step;

/// A held key repeats, and is looked at this often. No key held, nothing wakes the process.
const HELD_MS: Millis = 20;
/// The level goes to the card after this pause: the lid and a held power button turn the console
/// off without a word, and a press must not cost a write.
const SAVE_AFTER_MS: Millis = 2_000;

/// KEY_CNT: how many key codes the kernel has.
const KEY_CODES: u16 = 0x300;

/// The volume keys, and the two buttons that change what they do.
pub fn key_codes(keymap: Keymap) -> impl Iterator<Item = u16> {
    (0..KEY_CODES).filter(move |code| keymap.btn(*code).is_some_and(listened))
}

fn listened(b: Btn) -> bool {
    matches!(b, Btn::VolUp | Btn::VolDown | Btn::Select | Btn::Menu)
}

/// A level and whether it is muted.
type Level = (u8, bool);

/// The volume keys as slot answers them, on the levels slot left: the speaker's, the headphones'.
pub struct Keys {
    gestures: Gestures,
    held: Vec<Btn>,
    levels: [Level; 2],
    /// The settings as the card has them; none when they could not be read, and then never written.
    saved: Option<SlotState>,
    before: Vec<(Millis, Level)>,
    save_at: Option<Millis>,
    /// As `App::muted`: a start still silent, until a volume key.
    quiet: bool,
}

fn levels(s: &SlotState) -> [Level; 2] {
    [(s.volume, s.muted), (s.volume_hp, s.muted_hp)]
}

impl Keys {
    pub fn new(saved: Option<SlotState>) -> Keys {
        Keys {
            gestures: Gestures::new(),
            held: Vec::new(),
            levels: levels(saved.as_ref().unwrap_or(&SlotState::default())),
            saved,
            before: Vec::new(),
            save_at: None,
            quiet: false,
        }
    }

    /// Goes on with a start that Silent Start keeps quiet, the card's levels left as they are.
    pub fn quiet(self, quiet: bool) -> Keys {
        Keys { quiet, ..self }
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    /// What is heard, as `App::output_volume` says it.
    pub fn output(&self, headphones: bool) -> u8 {
        match self.levels[usize::from(headphones)] {
            _ if self.quiet => 0,
            (_, true) => 0,
            (level, false) => level,
        }
    }

    /// Whether the event did something to the volume. SELECT and MENU only change what a volume key
    /// does.
    pub fn feed(&mut self, ev: RawEvent, now: Millis, headphones: bool) -> bool {
        let (RawEvent::Down(b) | RawEvent::Up(b)) = ev;
        if !listened(b) {
            return false;
        }
        self.held.retain(|h| *h != b);
        if ev == RawEvent::Down(b) && !matches!(b, Btn::Select | Btn::Menu) {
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
        let mut moved = false;
        for action in actions {
            if matches!(action, Action::VolumeUp | Action::VolumeDown | Action::MuteToggle)
                && std::mem::take(&mut self.quiet)
            {
                out.1 = true;
            }
            let level = match action {
                Action::VolumeUp => out.0.saturating_add(VOLUME_STEP).min(VOLUME_MAX),
                Action::VolumeDown => out.0.saturating_sub(VOLUME_STEP),
                Action::MuteToggle => {
                    // The presses that made the pair moved the level: it goes back.
                    let recent =
                        |(at, _): &&(Millis, Level)| now.saturating_sub(*at) <= MUTE_CHORD_MS;
                    if let Some((_, was)) = self.before.iter().find(recent) {
                        *out = *was;
                    }
                    self.before.clear();
                    out.1 = !out.1;
                    moved = true;
                    continue;
                }
                _ => continue,
            };
            if self.before.len() == 2 {
                self.before.remove(0);
            }
            self.before.push((now, *out));
            *out = (level, false);
            moved = true;
        }
        if moved {
            self.save_at = Some(now + SAVE_AFTER_MS);
        }
        moved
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
        if self.saved.as_ref().is_some_and(|saved| self.levels == levels(saved)) {
            return;
        }
        // Settings that cannot be read, now or when this began, would be replaced by the default
        // ones. A list that cannot be read passes here: `write_slot_state` keeps the card's.
        let Some(mut state) = known_slot_state(root).filter(|s| Some(s) == self.saved.as_ref())
        else {
            eprintln!("slot: port volume: slot.state is not the one it was, left alone");
            return;
        };
        [(state.volume, state.muted), (state.volume_hp, state.muted_hp)] = self.levels;
        match write_slot_state(root, &state) {
            Ok(()) => self.saved = Some(state),
            Err(e) => eprintln!("slot: port volume: slot.state: {e}"),
        }
    }
}

enum Msg {
    /// And when it came: amixer may hold the loop longer than two presses are apart.
    Key(RawEvent, Millis),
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
    let began = Instant::now();
    for node in nodes {
        let tx = tx.clone();
        std::thread::spawn(move || read_node(keymap, &node, began, &tx));
    }
    drop(tx);

    let power = DevicePlatform::new(root.to_path_buf());
    let saved = known_slot_state(root);
    let run = crate::app::run_dir();
    let quiet = crate::silent_start::begins_quiet(&run, saved.as_ref().is_some_and(|s| s.silent_start));
    let mut keys = Keys::new(saved).quiet(quiet);
    let now = || began.elapsed().as_millis() as Millis;
    let mut headphones = false;
    let mut set = None;
    loop {
        let got = match keys.wakes_in(now()) {
            Some(ms) => rx.recv_timeout(Duration::from_millis(ms)),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let moved = match got {
            Ok(Msg::Key(ev, at)) => {
                headphones = power.headphones();
                keys.feed(ev, at, headphones)
            }
            Err(RecvTimeoutError::Timeout) => keys.tick(now(), headphones),
            #[cfg(target_os = "linux")]
            Ok(Msg::Stop) => break,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if quiet && moved && !keys.is_quiet() {
            crate::silent_start::heard(&run);
        }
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

/// Waited for, and killed with this process: once it has ended, nothing of it moves the mixer.
fn set_mixer(step: u8) {
    let amixer = std::env::var_os("AGS_AMIXER").unwrap_or_else(|| "amixer".into());
    let mut amixer = Command::new(amixer);
    amixer
        .args(["-q", "sset", "digital volume", &step.to_string()])
        .stdin(Stdio::null());
    #[cfg(target_os = "linux")]
    unsafe {
        use std::os::unix::process::CommandExt;
        amixer.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let done = amixer.status();
    if !done.as_ref().is_ok_and(|s| s.success()) {
        eprintln!("slot: port volume: amixer: {done:?}");
    }
}

/// The nodes `key_codes` can come from. The sticks alone would wake the process all along.
pub fn volume_nodes(keymap: Keymap, dev: &Path, sys: &Path) -> Vec<PathBuf> {
    let mut nodes = keymap.pick_devices(dev, sys);
    nodes.retain(|node| {
        let caps = node
            .file_name()
            .map(|name| sys.join(name).join("device/capabilities/key"))
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        key_codes(keymap).any(|code| has_bit(&caps, code))
    });
    nodes
}

/// Opened beside the game and gptokeyb, never grabbed: they get every event too.
fn read_node(keymap: Keymap, node: &Path, began: Instant, tx: &Sender<Msg>) {
    let mut file = match std::fs::File::open(node) {
        Ok(f) => f,
        Err(e) => return eprintln!("slot: port volume: {}: {e}", node.display()),
    };
    #[cfg(target_os = "linux")]
    only_key_codes(keymap, &file);
    let mut buf = [0u8; EVENT_BYTES * 16];
    loop {
        let read = match file.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return eprintln!("slot: port volume: {}: {e}", node.display()),
        };
        let at = began.elapsed().as_millis() as Millis;
        let events = buf[..read].chunks_exact(EVENT_BYTES).filter_map(decode);
        for ev in events.filter_map(|ev| keymap.to_raw(ev)) {
            if tx.send(Msg::Key(ev, at)).is_err() {
                return;
            }
        }
    }
}

/// Where these keys share a node with the sticks and the game's buttons, the kernel keeps the rest
/// from this reader alone. A kernel that cannot sends everything, and `Keys` passes over it.
#[cfg(target_os = "linux")]
fn only_key_codes(keymap: Keymap, file: &std::fs::File) {
    use std::os::fd::AsRawFd;
    // struct input_mask, for EVIOCSMASK: _IOW('E', 0x93, struct input_mask).
    #[repr(C)]
    struct InputMask {
        kind: u32,
        bytes: u32,
        codes: u64,
    }
    const EVIOCSMASK: u32 = 0x4010_4593;
    let none = [0u64; KEY_CODES as usize / 64];
    let mut keys = none;
    for code in key_codes(keymap) {
        keys[usize::from(code / 64)] |= 1 << (code % 64);
    }
    for (kind, codes) in [
        (crate::input::evdev::EV_KEY, &keys),
        (crate::input::evdev::EV_ABS, &none),
    ] {
        let mask = InputMask {
            kind: kind.into(),
            bytes: std::mem::size_of_val(codes) as u32,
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
        // It died before that line: no signal will come.
        if libc::getppid() == 1 {
            let _ = tx.send(Msg::Stop);
        }
        std::thread::spawn(move || {
            let mut got = 0;
            libc::sigwait(&term, &mut got);
            let _ = tx.send(Msg::Stop);
        });
    }
}
