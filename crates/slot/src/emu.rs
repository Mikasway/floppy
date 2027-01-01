use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::cable::{self, Cable};
use crate::same_machine::{self, SameMachine, Verdict};
use slot_retro::{mask_for, ButtonMask, Link, LinkChannel, RetroCore, Rumble, NETPACKET_RELIABLE};

use crate::audio::Ring;
use crate::drc::{drc_ratio, drc_target};
use crate::frames::{FrameRef, Frames};
use crate::link_state;
use crate::persist::Snapshot;
use crate::resample::Resampler;
use crate::save_backup;
use crate::second_pad::Pads;
use crate::keeping_up::{self, Cut, KeepingUp, Work};
use crate::rewind::{RewindThread, REWIND_BYTES};

const PRESENT: Duration = Duration::from_nanos(16_666_667);

const NO_PAD: u32 = u32::MAX;

pub const FAST_STEPS: u32 = 6;

pub const FAST_STEPS_MAX: u32 = 6;

const FAST_TARGET: Duration = Duration::from_micros(14_000);

const COST_BLEND: u32 = 4;

const SNAPSHOT_EVERY: u32 = 2;

/// How many frames apart the rewind strip takes a state. A handheld's state is a few hundred
/// kilobytes and is taken every other frame; a bigger one (a Super Nintendo's is ~800 KB) is
/// taken less often, so serialising and compressing it does not slow the game.
pub fn snapshot_every(state_len: usize) -> u32 {
    const SMALL: usize = 512 * 1024;
    match state_len {
        n if n <= SMALL => SNAPSHOT_EVERY,
        n => ((n / (128 * 1024)) as u32).clamp(SNAPSHOT_EVERY, 16),
    }
}

const STALL: Duration = Duration::from_millis(25);

const RATE_WINDOW: u32 = 300;

const MAX_CATCH_UP: u64 = 3;

const TRACE_EVERY: u64 = 300;

const MAX_LINK_PACKETS_PER_PRESENT: u32 = 256;

pub(crate) const ANSWER_WAIT: Duration = Duration::from_secs(2);

const STOP_WAIT: Duration = Duration::from_secs(10);

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Speed {
    Paused,
    Normal,
    Fast,
}

impl Speed {
    fn from_u8(v: u8) -> Speed {
        match v {
            0 => Speed::Paused,
            1 => Speed::Normal,
            _ => Speed::Fast,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CoreState {
    Loading,
    Ready,
    Failed,
}

pub struct EmuHandle {
    frames: Arc<Frames>,
    shared: Arc<Shared>,
    cmds: Sender<Cmd>,
    join: Option<JoinHandle<()>>,
    rumble: Rumble,
    link: Link,
}

enum Cmd {
    Load(Vec<u8>),
    Save(Sender<Vec<u8>>),
    Sav(Sender<Option<Vec<u8>>>),
    Both(Sender<(Vec<u8>, Option<Vec<u8>>)>),
    Thumb(Sender<Option<Vec<u8>>>),
    BeginLink(u16, Box<dyn LinkChannel>),
    EndLink,
    BeginCable(Cable, Box<dyn LinkChannel>),
    SetOption(String, String),
    SetDisc(u32),
    SetCheats(Vec<String>),
    Refresh,
    Reset,
}

struct Shared {
    input: AtomicU16,
    /// Player 2's buttons on this console, `NO_PAD` with no second pad.
    second: AtomicU32,
    touch: AtomicU32,
    lid: AtomicBool,
    sticks: AtomicU64,
    /// What the core's code for the sticks does (`RetroCore::stick_code`), and whether it is on.
    stick_code: AtomicU8,
    stick_code_on: AtomicBool,
    drawing_code: AtomicBool,
    drawing_code_on: AtomicBool,
    /// The disc in the drive (low half) and how many there are (high half); 0 for one disc.
    discs: AtomicU64,
    closed_itself: AtomicBool,
    speed: AtomicU8,
    observed: AtomicU8,
    state: AtomicU8,
    rewind: AtomicBool,
    rewind_fill: AtomicU8,
    recording: AtomicBool,
    stop: AtomicBool,
    volume: AtomicU8,
    fast_quarters: AtomicU32,
    ff_sound: AtomicBool,
    published: AtomicU64,
    cuts: AtomicU64,
    resume_refused: AtomicBool,
    sav_refused: AtomicBool,
    /// Saves a loaded state took the place of, until the save thread has copied them.
    displaced: Mutex<Vec<Vec<u8>>>,
    link_lost: AtomicBool,
    linked: AtomicU64,
    peer_ended: AtomicBool,
    gave_up: AtomicBool,
    bios_mismatch: AtomicBool,
    split: AtomicBool,
    driven: AtomicBool,
    fixed_present: AtomicBool,
    locked: AtomicBool,
    present_ns: AtomicU64,
    requested: AtomicBool,
    /// The cheats the core offers as its own options, once it has loaded the game.
    option_cheats: Mutex<Option<OptionCheats>>,
    /// Preemptive Frames asked for this game: 0 off, 1 or 2.
    preempt: AtomicU8,
    /// What was cut for the game to keep up (`EmuHandle::eased`).
    eased: AtomicU8,
    clock: Mutex<Clock>,
    clocked: Condvar,
}

/// A core's option cheats: key, name, values (the first off).
pub type OptionCheats = Vec<(String, String, Vec<String>)>;

#[derive(Default)]
struct Clock {
    tick: u64,
    done: u64,
    sent: Option<Instant>,
}

impl Shared {
    fn next_tick(&self, served: u64, until: Instant) -> Wait {
        let mut clock = self.clock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if clock.tick > served {
                return Wait::Tick(clock.tick, clock.sent.unwrap_or_else(Instant::now));
            }
            if self.requested.swap(false, Ordering::AcqRel) {
                return Wait::Request;
            }
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return Wait::Late;
            };
            if self.stop.load(Ordering::Relaxed) || !self.driven.load(Ordering::Relaxed) {
                return Wait::Late;
            }
            clock = match self.clocked.wait_timeout(clock, left) {
                Ok((c, _)) => c,
                Err(e) => e.into_inner().0,
            };
        }
    }
}

impl EmuHandle {
    pub fn spawn(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
    ) -> Self {
        Self::spawn_as(core, rom, ring, sav, resume, None)
    }

    pub fn spawn_linked(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        player: u8,
    ) -> Self {
        Self::spawn_as(core, rom, ring, sav, resume, Some(player))
    }

    pub fn refuse_save_ram(&self) {
        self.shared.sav_refused.store(true, Ordering::Release);
    }

    pub fn refuse_resume(&self) {
        self.shared.resume_refused.store(true, Ordering::Release);
    }

    fn spawn_as(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        player: Option<u8>,
    ) -> Self {
        let rumble = core.rumble();
        let link = core.net();
        let (w, h) = core.video_size();
        let frames = Frames::new((w * h * 4) as usize);
        let shared = Arc::new(Shared {
            input: AtomicU16::new(0),
            second: AtomicU32::new(NO_PAD),
            touch: AtomicU32::new(NO_TOUCH),
            lid: AtomicBool::new(false),
            sticks: AtomicU64::new(0),
            stick_code: AtomicU8::new(0),
            stick_code_on: AtomicBool::new(false),
            drawing_code: AtomicBool::new(false),
            drawing_code_on: AtomicBool::new(false),
            discs: AtomicU64::new(0),
            closed_itself: AtomicBool::new(false),
            speed: AtomicU8::new(Speed::Paused as u8),
            observed: AtomicU8::new(Speed::Paused as u8),
            state: AtomicU8::new(CoreState::Loading as u8),
            rewind: AtomicBool::new(false),
            rewind_fill: AtomicU8::new(0),
            recording: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            volume: AtomicU8::new(100),
            fast_quarters: AtomicU32::new(FAST_STEPS * 4),
            ff_sound: AtomicBool::new(false),
            published: AtomicU64::new(0),
            cuts: AtomicU64::new(0),
            resume_refused: AtomicBool::new(false),
            sav_refused: AtomicBool::new(false),
            displaced: Mutex::default(),
            link_lost: AtomicBool::new(false),
            linked: AtomicU64::new(0),
            peer_ended: AtomicBool::new(false),
            gave_up: AtomicBool::new(false),
            bios_mismatch: AtomicBool::new(false),
            split: AtomicBool::new(false),
            driven: AtomicBool::new(false),
            fixed_present: AtomicBool::new(false),
            locked: AtomicBool::new(false),
            present_ns: AtomicU64::new(PRESENT.as_nanos() as u64),
            requested: AtomicBool::new(false),
            option_cheats: Mutex::new(None),
            preempt: AtomicU8::new(0),
            eased: AtomicU8::new(0),
            clock: Mutex::new(Clock::default()),
            clocked: Condvar::new(),
        });
        let (tx, rx) = channel();
        let worker = Worker {
            frames: frames.clone(),
            shared: shared.clone(),
            cmds: rx,
            player,
        };
        let worker_link = link.clone();
        let join = std::thread::Builder::new()
            .name("slot-emu".into())
            .spawn(move || worker.run(core, rom, ring, sav, resume, worker_link))
            .ok();
        if join.is_none() {
            shared
                .state
                .store(CoreState::Failed as u8, Ordering::Release);
        }
        EmuHandle {
            frames,
            shared,
            cmds: tx,
            join,
            rumble,
            link,
        }
    }

    pub fn rumble(&self) -> &Rumble {
        &self.rumble
    }

    pub fn net(&self) -> &Link {
        &self.link
    }

    pub fn linked_frames(&self) -> u64 {
        self.shared.linked.load(Ordering::Relaxed)
    }

    pub fn link_lost(&self) -> bool {
        self.shared.link_lost.load(Ordering::Relaxed)
    }

    pub fn peer_ended(&self) -> bool {
        self.shared.peer_ended.load(Ordering::Relaxed)
    }

    /// The link is still up, but what comes in could not be used.
    pub fn link_gave_up(&self) -> bool {
        self.shared.gave_up.load(Ordering::Relaxed)
    }

    /// Preemptive Frames for this game: 0 off, 1 or 2 frames. Only played at normal speed,
    /// alone (never over a link), and dropped for good if the core refuses a state.
    pub fn set_preemptive(&self, frames: u8) {
        self.shared.preempt.store(frames, Ordering::Relaxed);
    }

    /// What slot gave up for this game to keep up, until it ends: `keeping_up::REACTIVE` and
    /// `keeping_up::REWIND`. The player's settings are left as they are.
    pub fn eased(&self) -> u8 {
        self.shared.eased.load(Ordering::Relaxed)
    }

    /// The same game loaded again, for a link: what was given up stays so.
    pub fn set_eased(&self, eased: u8) {
        self.shared.eased.store(eased, Ordering::Relaxed);
    }

    /// The cheats the core offers as its own options (FinalBurn Neo), once, after it loaded.
    pub fn take_option_cheats(&self) -> Option<OptionCheats> {
        self.shared
            .option_cheats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn bios_mismatch(&self) -> bool {
        self.shared.bios_mismatch.load(Ordering::Relaxed)
    }

    pub fn begin_link(&self, client_id: u16, transport: Box<dyn LinkChannel>) {
        request(
            &self.cmds,
            &self.shared,
            Cmd::BeginLink(client_id, transport),
        );
    }

    pub fn begin_cable(&self, player: u8, transport: Box<dyn LinkChannel>) {
        request(&self.cmds, &self.shared, Cmd::BeginCable(Cable::new(player), transport));
    }

    /// Two players on one machine: the host's, which both sides run from its state on.
    pub fn begin_shared(&self, player: u8, transport: Box<dyn LinkChannel>) {
        request(&self.cmds, &self.shared, Cmd::BeginCable(Cable::shared(player), transport));
    }

    /// The two sides no longer run the same machine, and a restart did not mend it.
    pub fn split(&self) -> bool {
        self.shared.split.load(Ordering::Relaxed)
    }

    pub fn end_link(&self) {
        request(&self.cmds, &self.shared, Cmd::EndLink);
    }

    pub fn set_option(&self, key: &str, value: &str) {
        request(
            &self.cmds,
            &self.shared,
            Cmd::SetOption(key.to_owned(), value.to_owned()),
        );
    }

    pub fn set_fixed_present(&self, fixed: bool) {
        self.shared.fixed_present.store(fixed, Ordering::Relaxed);
    }

    pub fn set_driven(&self, driven: bool) {
        self.shared.driven.store(driven, Ordering::Relaxed);
        self.shared.clocked.notify_all();
    }

    pub fn locked(&self) -> bool {
        self.shared.locked.load(Ordering::Acquire)
    }

    pub fn tick(&self, present: Duration) {
        self.shared
            .present_ns
            .store(present.as_nanos() as u64, Ordering::Relaxed);
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        clock.tick += 1;
        clock.sent = Some(Instant::now());
        self.shared.clocked.notify_all();
    }

    pub fn step_ahead(&self, present: Duration, timeout: Duration) -> bool {
        let ready = self.wait_frame(timeout);
        self.tick(present);
        !ready && self.locked()
    }

    pub fn wait_frame(&self, timeout: Duration) -> bool {
        let until = Instant::now() + timeout;
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if !self.locked() {
                return false;
            }
            if clock.done >= clock.tick {
                return true;
            }
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return false;
            };
            clock = match self.shared.clocked.wait_timeout(clock, left) {
                Ok((c, _)) => c,
                Err(e) => e.into_inner().0,
            };
        }
    }

    pub fn set_input(&self, mask: ButtonMask) {
        let before = self.shared.input.swap(mask.0, Ordering::Relaxed);
        crate::latency::applied(before, mask.0);
    }

    /// Player 2's buttons from a pad on this console, `None` with no pad. Left out of a link.
    pub fn set_second_pad(&self, pad: Option<ButtonMask>) {
        self.shared.second.store(pad.map_or(NO_PAD, |mask| u32::from(mask.0)), Ordering::Relaxed);
    }

    pub fn set_touch(&self, at: Option<(u8, u8)>) {
        self.shared.touch.store(pack_touch(at), Ordering::Relaxed);
    }

    pub fn set_lid(&self, shut: bool) {
        self.shared.lid.store(shut, Ordering::Relaxed);
    }

    pub fn set_sticks(&self, sticks: [i16; 4]) {
        let packed = sticks
            .iter()
            .enumerate()
            .fold(0u64, |p, (i, v)| p | (u64::from(*v as u16) << (16 * i)));
        self.shared.sticks.store(packed, Ordering::Relaxed);
    }

    pub fn drawing_code(&self) -> bool {
        self.shared.drawing_code.load(Ordering::Relaxed)
    }

    pub fn set_drawing_code(&self, on: bool) {
        self.shared.drawing_code_on.store(on, Ordering::Relaxed);
    }

    pub fn stick_code(&self) -> u8 {
        self.shared.stick_code.load(Ordering::Relaxed)
    }

    pub fn set_stick_code(&self, on: bool) {
        self.shared.stick_code_on.store(on, Ordering::Relaxed);
    }

    /// The game closed by itself (`RetroCore::closed_itself`).
    pub fn closed_itself(&self) -> bool {
        self.shared.closed_itself.load(Ordering::Relaxed)
    }

    /// The disc in the drive and how many the game has, for a game on more than one.
    pub fn discs(&self) -> Option<(u32, u32)> {
        let d = self.shared.discs.load(Ordering::Relaxed);
        let (at, of) = (d as u32, (d >> 32) as u32);
        (of > 1).then_some((at, of))
    }

    pub fn set_disc(&self, at: u32) {
        request(&self.cmds, &self.shared, Cmd::SetDisc(at));
    }

    /// Runs these cheat codes, and no others.
    pub fn set_cheats(&self, codes: Vec<String>) {
        request(&self.cmds, &self.shared, Cmd::SetCheats(codes));
    }

    pub fn input(&self) -> ButtonMask {
        ButtonMask(self.shared.input.load(Ordering::Relaxed))
    }

    pub fn latest_frame(&self) -> Option<FrameRef> {
        self.frames.latest()
    }

    pub fn set_speed(&self, speed: Speed) {
        self.shared.speed.store(speed as u8, Ordering::Relaxed);
    }

    pub fn has_published(&self) -> bool {
        self.shared.published.load(Ordering::Relaxed) > 0
    }

    pub fn frame_ready(&self) -> bool {
        self.frames.is_ready()
    }

    pub fn frames_taken(&self) -> u64 {
        self.frames.taken()
    }

    pub fn cuts(&self) -> u64 {
        self.shared.cuts.load(Ordering::Relaxed)
    }

    pub fn published_count(&self) -> u64 {
        self.shared.published.load(Ordering::Relaxed)
    }

    pub fn observed_speed(&self) -> Speed {
        Speed::from_u8(self.shared.observed.load(Ordering::Acquire))
    }

    pub fn set_volume(&self, level: u8) {
        self.shared.volume.store(level.min(100), Ordering::Relaxed);
    }

    pub fn set_fast_quarters(&self, quarters: u32) {
        self.shared
            .fast_quarters
            .store(quarters.clamp(4, FAST_STEPS_MAX * 4), Ordering::Relaxed);
    }

    pub fn fast_quarters(&self) -> u32 {
        self.shared.fast_quarters.load(Ordering::Relaxed)
    }

    pub fn set_ff_sound(&self, on: bool) {
        self.shared.ff_sound.store(on, Ordering::Relaxed);
    }

    pub fn ff_sound(&self) -> bool {
        self.shared.ff_sound.load(Ordering::Relaxed)
    }

    pub fn set_rewinding(&self, on: bool) {
        self.shared.rewind.store(on, Ordering::Relaxed);
    }

    pub fn set_rewind_recording(&self, on: bool) {
        self.shared.recording.store(on, Ordering::Relaxed);
    }

    pub fn rewind_fill(&self) -> u8 {
        self.shared.rewind_fill.load(Ordering::Relaxed)
    }

    pub fn state(&self) -> CoreState {
        match self.shared.state.load(Ordering::Acquire) {
            0 => CoreState::Loading,
            1 => CoreState::Ready,
            _ => CoreState::Failed,
        }
    }

    pub fn request_state(&self) -> Receiver<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Save(tx));
        rx
    }

    pub fn refresh(&self) {
        request(&self.cmds, &self.shared, Cmd::Refresh);
    }

    pub fn request_load(&self, state: Vec<u8>) {
        request(&self.cmds, &self.shared, Cmd::Load(state));
    }

    pub fn snapshot(&self) -> EmuSnapshot {
        EmuSnapshot {
            cmds: self.cmds.clone(),
            shared: self.shared.clone(),
        }
    }
}

#[derive(Clone)]
pub struct EmuSnapshot {
    cmds: Sender<Cmd>,
    shared: Arc<Shared>,
}

impl Snapshot for EmuSnapshot {
    fn state(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Save(tx)).then_some(())?;
        answer(rx, "state")
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Sav(tx)).then_some(())?;
        answer(rx, "save ram").flatten()
    }

    fn state_and_save(&self) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Both(tx)).then_some(())?;
        answer(rx, "state")
    }

    fn thumb(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Thumb(tx)).then_some(())?;
        answer(rx, "thumbnail").flatten()
    }

    fn load(&self, state: Vec<u8>) {
        request(&self.cmds, &self.shared, Cmd::Load(state));
    }

    fn reset(&self) {
        request(&self.cmds, &self.shared, Cmd::Reset);
    }

    fn displaced(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut *self.shared.displaced.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn resume_trusted(&self) -> bool {
        !self.shared.resume_refused.load(Ordering::Acquire)
    }

    fn save_ram_trusted(&self) -> bool {
        !self.shared.sav_refused.load(Ordering::Acquire)
    }
}

fn answer<T>(rx: Receiver<T>, what: &str) -> Option<T> {
    match rx.recv_timeout(ANSWER_WAIT) {
        Ok(v) => Some(v),
        Err(RecvTimeoutError::Timeout) => {
            eprintln!(
                "slot: emu: no {what} after {} s, the core is not answering",
                ANSWER_WAIT.as_secs()
            );
            None
        }
        Err(RecvTimeoutError::Disconnected) => None,
    }
}

fn request(cmds: &Sender<Cmd>, shared: &Shared, cmd: Cmd) -> bool {
    if cmds.send(cmd).is_err() {
        return false;
    }
    shared.requested.store(true, Ordering::Release);
    let _clock = shared.clock.lock().unwrap_or_else(|e| e.into_inner());
    shared.clocked.notify_all();
    true
}

enum Wait {
    Tick(u64, Instant),
    Request,
    Late,
}

impl EmuHandle {
    /// Has the core close, what it saves then included. False when it has not in good time: the
    /// handle is only to be dropped after this, whatever the answer.
    pub fn close(&mut self) -> bool {
        self.shared.stop.store(true, Ordering::Relaxed);
        let Some(join) = &self.join else {
            return true;
        };
        let deadline = Instant::now() + STOP_WAIT;
        while !join.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        join.is_finished()
    }
}

impl Drop for EmuHandle {
    fn drop(&mut self) {
        eprintln!("slot: emu: stopping at {:.1} ms", crate::boot_time::ms());
        let closed = self.close();
        if let Some(join) = self.join.take() {
            if !closed {
                eprintln!(
                    "slot: emu: the core has not stopped after {} s",
                    STOP_WAIT.as_secs()
                );
                #[cfg(feature = "device")]
                unsafe {
                    libc::_exit(75)
                };
            }
            let _ = join.join();
        }
        eprintln!("slot: emu: stopped at {:.1} ms", crate::boot_time::ms());
    }
}

struct Worker {
    frames: Arc<Frames>,
    shared: Arc<Shared>,
    cmds: Receiver<Cmd>,
    player: Option<u8>,
}

/// The most saves kept for the save thread, which asks every minute.
const DISPLACED_MAX: usize = 8;

impl Worker {
    /// Notes `before`, the game's save, when the state just loaded brought another one. Whether
    /// it did.
    fn displaced(&self, before: &Option<Vec<u8>>, core: &dyn RetroCore) -> bool {
        let (Some(before), Some(now)) = (before, core.save_ram()) else {
            return false;
        };
        if save_backup::blank(before) || save_backup::same_save(before, &now) {
            return false;
        }
        let mut all = self.shared.displaced.lock().unwrap_or_else(|e| e.into_inner());
        if all.contains(before) {
            return true;
        }
        if all.len() == DISPLACED_MAX {
            // The first is what was played; the later ones came from states still on the card.
            eprintln!("slot: emu: too many states loaded in a row, a save between two not kept");
            return true;
        }
        all.push(before.clone());
        true
    }

    fn for_core(&self, state: Vec<u8>) -> Vec<u8> {
        match self.player {
            Some(_) if !link_state::is_pair(&state) => link_state::pair(&state),
            _ => state,
        }
    }

    fn for_card(&self, state: Vec<u8>) -> Vec<u8> {
        self.player
            .and_then(|p| link_state::local(&state, p))
            .unwrap_or(state)
    }

    fn run(
        self,
        mut core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        link: Link,
    ) {
        eprintln!(
            "slot: emu: loading {} at {:.1} ms",
            rom.display(),
            crate::boot_time::ms()
        );
        if let Err(e) = core.load(&rom) {
            eprintln!("slot: {e}");
            self.shared
                .state
                .store(CoreState::Failed as u8, Ordering::Release);
            return;
        }
        let mut started_from = None;
        if let Some(sav) = sav {
            eprintln!(
                "slot: emu: save ram, {} bytes, at {:.1} ms",
                sav.len(),
                crate::boot_time::ms()
            );
            match core.load_save_ram(&sav) {
                Ok(()) => started_from = Some(sav),
                Err(e) => {
                    eprintln!("slot: save ram: {e}");
                    self.shared.sav_refused.store(true, Ordering::Release);
                }
            }
        }
        if let Some(resume) = resume {
            eprintln!(
                "slot: emu: resume state, {} bytes, at {:.1} ms",
                resume.len(),
                crate::boot_time::ms()
            );
            if let Err(e) = core.unserialize(&self.for_core(resume)) {
                eprintln!("slot: resume: {e}");
                self.shared.resume_refused.store(true, Ordering::Release);
            }
            self.displaced(&started_from, &*core);
        }
        self.publish_discs(&*core);
        self.shared.drawing_code.store(core.drawing_code(), Ordering::Relaxed);
        self.shared.stick_code.store(core.stick_code(), Ordering::Relaxed);
        let offered = core.option_cheats();
        if !offered.is_empty() {
            *self.shared.option_cheats.lock().unwrap_or_else(|e| e.into_inner()) = Some(offered);
        }
        let av = core.av_info();
        let device_hz = match ring.sample_rate() {
            0 => av.sample_rate,
            hz => hz as f64,
        };
        let core_hz = match av.fps {
            fps if fps > 0.0 => av.sample_rate / (fps * PRESENT.as_secs_f64()),
            _ => av.sample_rate,
        };
        let mut resampler = Resampler::new(core_hz, device_hz);
        ring.clear_faults();
        self.shared
            .state
            .store(CoreState::Ready as u8, Ordering::Release);
        eprintln!("slot: emu: ready at {:.1} ms", crate::boot_time::ms());

        let mut out = Vec::new();
        let mut gated = (false, false);
        let rewind = RewindThread::spawn(REWIND_BYTES);
        // The save as a rewind began, until going back changed it.
        let mut rewound_from: Option<Vec<u8>> = None;
        let mut was_rewinding = false;
        let mut since_snapshot = 0;
        let mut every = SNAPSHOT_EVERY;
        let mut cost = FrameCost::seed();
        let mut post_cost = PRESENT - FAST_TARGET;
        let mut fast_span: Option<(Instant, Duration)> = None;
        let mut deadline = Instant::now();
        let mut served = 0u64;
        let mut due = 0u32;
        let mut paced = 0u64;
        let mut scale = 0.0f64;
        let mut rate = TickRate::new(Instant::now(), 0);
        let mut stalled = false;
        let mut turbo_frame = 0u32;
        let mut transport: Option<Box<dyn LinkChannel>> = None;
        let mut cable: Option<Cable> = None;
        let mut cable_presents = 0u32;
        let mut cable_stalls = 0u32;
        let mut cable_said = Instant::now();
        let mut cable_core = Duration::ZERO;
        let mut cable_wait = Duration::ZERO;
        let mut ff = (0u32, 0u32, Duration::ZERO, Instant::now());
        let mut owed = 0u32;
        let mut preempt = crate::preempt::Preempt::default();
        let mut two_pads = false;
        let mut keeping = KeepingUp::default();
        while !self.shared.stop.load(Ordering::Relaxed) {
            for cmd in self.cmds.try_iter() {
                // A state loaded, a reset or new cheats: the game's timeline jumps, and a
                // rollback must never cross back over it.
                let jumps = matches!(cmd, Cmd::Load(_) | Cmd::Reset | Cmd::SetCheats(_));
                self.apply(cmd, core.as_mut(), &mut transport, &mut cable, &link, &rewind);
                if jumps {
                    preempt.clear();
                }
            }

            if let Some(t) = transport.as_mut() {
                // Asked before the rest is read: what was said just before the end counts.
                let ended = t.peer_ended();
                match cable.as_mut() {
                    Some(c) => {
                        while let Some(buf) = t.try_recv() {
                            c.accept(&buf);
                        }
                        self.judge(c, core.as_mut(), t.as_mut());
                        if let Some(state) = c.take_state() {
                            let own = core.serialize().unwrap_or_default();
                            // Only a GBA's state says its BIOS.
                            if c.same().is_none() && !link_state::same_bios(&state, &own) {
                                eprintln!("slot: cable: the host runs another GBA BIOS");
                                self.shared.bios_mismatch.store(true, Ordering::Relaxed);
                            } else {
                                // Refused first: a state the core takes in part is not this
                                // console's game either.
                                self.shared.sav_refused.store(true, Ordering::Release);
                                self.shared.resume_refused.store(true, Ordering::Release);
                                match core.unserialize(&state) {
                                    Ok(()) => {
                                        self.shared.cuts.fetch_add(1, Ordering::Relaxed);
                                        eprintln!(
                                        "slot: cable: restored {} bytes, running the host's game",
                                        state.len()
                                    );
                                        c.prime();
                                        t.send(NETPACKET_RELIABLE, &cable::ready_packet());
                                    }
                                    Err(e) => eprintln!("slot: cable: the state was refused: {e}"),
                                }
                            }
                        }
                    }
                    None => drain_transport(t.as_mut(), &link, MAX_LINK_PACKETS_PER_PRESENT),
                }
                if t.gave_up() {
                    self.shared.gave_up.store(true, Ordering::Relaxed);
                }
                if ended {
                    self.shared.peer_ended.store(true, Ordering::Relaxed);
                }
                if t.is_closed() {
                    self.shared.link_lost.store(true, Ordering::Relaxed);
                }
            }
            core.pump_link();
            flush_outbound(&mut transport, &link);

            let speed = self.speed();
            self.shared.observed.store(speed as u8, Ordering::Release);
            let ff_sound = self.shared.ff_sound.load(Ordering::Relaxed);
            let rewinding = speed != Speed::Paused && self.shared.rewind.load(Ordering::Relaxed);
            let gate = (
                speed == Speed::Fast && !ff_sound,
                speed == Speed::Paused || rewinding,
            );
            if gate != gated {
                ring.set_muted(gate.0);
                ring.set_idle(gate.1);
                gated = gate;
            }
            let lock = self.shared.driven.load(Ordering::Relaxed)
                && speed == Speed::Normal
                && !rewinding
                && transport.is_none();
            if lock != self.shared.locked.load(Ordering::Relaxed) {
                self.shared.locked.store(lock, Ordering::Release);
                deadline = Instant::now();
                rate.restart(deadline, self.current_tick());
                self.shared.clocked.notify_all();
            }
            let input = ButtonMask(self.shared.input.load(Ordering::Relaxed));
            let alone = cable.is_none() && transport.is_none() && self.player.is_none();
            let second = u16::try_from(self.shared.second.load(Ordering::Relaxed))
                .ok()
                .map(ButtonMask)
                .filter(|_| alone);
            // A pad plugged in or out: a rollback must not cross it either.
            if std::mem::replace(&mut two_pads, second.is_some()) != second.is_some() {
                preempt.clear();
            }
            let judged = speed == Speed::Normal && !rewinding && alone;
            let eased = self.shared.eased.load(Ordering::Relaxed);
            preempt.set_frames(match judged {
                true => usize::from(self.shared.preempt.load(Ordering::Relaxed)).min(keeping_up::most_frames(eased)),
                false => 0,
            });
            if !judged {
                keeping.forget();
            }
            core.set_touch(unpack_touch(self.shared.touch.load(Ordering::Relaxed)));
            core.set_lid(self.shared.lid.load(Ordering::Relaxed));
            core.set_drawing_code(self.shared.drawing_code_on.load(Ordering::Relaxed));
            core.set_stick_code(self.shared.stick_code_on.load(Ordering::Relaxed));
            let sticks = self.shared.sticks.load(Ordering::Relaxed);
            core.set_sticks(std::array::from_fn(|i| (sticks >> (16 * i)) as u16 as i16));
            crate::latency::emu_frame(input.0);
            let mut span = 1u32;
            let ceiling = match speed {
                Speed::Paused => 0,
                Speed::Normal if lock => due,
                Speed::Normal => 1,
                Speed::Fast => {
                    owed += self.shared.fast_quarters.load(Ordering::Relaxed);
                    let whole = owed / 4;
                    owed %= 4;
                    whole
                }
            };
            if speed != Speed::Fast {
                owed = 0;
            }
            if rewinding && !was_rewinding {
                rewound_from = core.save_ram();
            }
            was_rewinding = rewinding;
            if rewinding {
                if let Some(state) = rewind.pop() {
                    if let Err(e) = core.unserialize(&state) {
                        eprintln!("slot: rewind: {e}");
                    }
                    if rewound_from.is_some() && self.displaced(&rewound_from, &*core) {
                        rewound_from = None;
                    }
                    core.set_frame_skip(false);
                    core.run_frame(ButtonMask(0));
                    self.publish(core.video_xrgb8888());
                }
                self.shared
                    .rewind_fill
                    .store(rewind.fill(), Ordering::Relaxed);
                let _ = core.take_audio();
            } else if ceiling > 0 {
                let one = FAST_TARGET.saturating_sub(post_cost);
                if speed == Speed::Fast {
                    span = cost.span(one, ceiling);
                }
                if lock && speed == Speed::Normal {
                    span = ceiling;
                }
                let ceiling = match lock && speed == Speed::Normal {
                    true => ceiling,
                    false => ceiling * span,
                };
                let budget = one + PRESENT * (span - 1);
                let began = Instant::now();
                let mut ran = 0u32;
                let mut work = Work::default();
                let (mut skipped, mut drawn) = (None::<Duration>, Duration::ZERO);
                let pads = Pads { first: input, second };
                loop {
                    ran += 1;
                    let last = ran >= ceiling
                        || (speed == Speed::Fast && cost.last(began.elapsed(), budget));
                    let phase = turbo_frame;
                    let input = mask_for(core.takes_xy(), input, turbo_frame);
                    turbo_frame = turbo_frame.wrapping_add(1);
                    core.set_frame_skip(!last);
                    let frame_began = Instant::now();
                    match cable.as_mut() {
                        Some(c) => {
                            if let Some(t) = transport.as_deref_mut() {
                                t.send(NETPACKET_RELIABLE, &c.sample(input));
                            }
                            let waited = Instant::now();
                            let ready = loop {
                                if let Some(pair) = c.ready() {
                                    break Some(pair);
                                }
                                if began.elapsed() + cost.draw > budget {
                                    break None;
                                }
                                if let Some(t) = transport.as_deref_mut() {
                                    while let Some(buf) = t.try_recv() {
                                        c.accept(&buf);
                                    }
                                }
                                std::thread::sleep(Duration::from_micros(250));
                            };
                            cable_wait += waited.elapsed();
                            match ready {
                                Some((p0, p1)) => {
                                    core.run_frame_linked(p0, p1);
                                    c.advance();
                                    let (frame, player) = (c.frame(), c.player());
                                    if let Some(same) = c.same().filter(|_| SameMachine::due(frame)) {
                                        let print = print_of(core.as_mut());
                                        same.mine(frame, print);
                                        if let Some(t) = transport.as_deref_mut().filter(|_| player != 0) {
                                            t.send(NETPACKET_RELIABLE, &same_machine::print_packet(frame, print));
                                        }
                                    }
                                    self.shared.linked.fetch_add(1, Ordering::Relaxed);
                                }
                                None => {
                                    cable_stalls += 1;
                                    c.stall();
                                    self.shared.link_lost.store(
                                        c.stalled() >= cable::QUIET_FRAMES,
                                        Ordering::Relaxed,
                                    );
                                    break;
                                }
                            }
                        }
                        None => {
                            if preempt.frames() > 0 {
                                let helped = Instant::now();
                                preempt.before_frame(core.as_mut(), pads, phase);
                                work.reactive += helped.elapsed();
                                core.set_frame_skip(!last);
                            }
                            pads.run(core.as_mut(), phase)
                        }
                    }
                    let took = frame_began.elapsed();
                    if last {
                        drawn = took;
                    } else {
                        skipped = Some(skipped.map_or(took, |w| w.max(took)));
                    }
                    if last {
                        break;
                    }
                }
                let core_time = began.elapsed();
                cost.measured(skipped, drawn);
                if cable.is_some() {
                    cable_presents += 1;
                    cable_core += core_time;
                    if cable_said.elapsed() >= Duration::from_secs(5) {
                        let secs = cable_said.elapsed().as_secs_f32();
                        eprintln!(
                            "slot: cable: {} presents, {} stalled, {:.1} fps, {:.1} ms core ({:.1} ms waiting) of {:.1} ms present",
                            cable_presents,
                            cable_stalls,
                            (cable_presents - cable_stalls) as f32 / secs,
                            cable_core.as_secs_f32() * 1000.0 / cable_presents as f32,
                            cable_wait.as_secs_f32() * 1000.0 / cable_presents as f32,
                            secs * 1000.0 / cable_presents as f32,
                        );
                        cable_presents = 0;
                        cable_stalls = 0;
                        cable_core = Duration::ZERO;
                        cable_wait = Duration::ZERO;
                        cable_said = Instant::now();
                    }
                }
                fast_span = Some((began, core_time));
                if speed != Speed::Fast {
                    ff = (0, 0, Duration::ZERO, Instant::now());
                } else if crate::session::trace() {
                    ff = (ff.0 + 1, ff.1 + ran, ff.2 + core_time, ff.3);
                    if ff.0 == 300 {
                        let secs = ff.3.elapsed().as_secs_f32();
                        eprintln!(
                            "slot: ff: {:.1} frames a present, {:.0} fps, {:.1} ms core of {:.1} ms present, {:.1} ms after",
                            ff.1 as f32 / 300.0,
                            ff.1 as f32 / secs,
                            ff.2.as_secs_f32() * 1000.0 / 300.0,
                            secs * 1000.0 / 300.0,
                            post_cost.as_secs_f32() * 1000.0,
                        );
                        ff = (0, 0, Duration::ZERO, Instant::now());
                    }
                }
                flush_outbound(&mut transport, &link);
                self.publish(core.video_xrgb8888());
                self.shared.closed_itself.store(core.closed_itself(), Ordering::Relaxed);
                self.frame_done(served);

                since_snapshot += 1;
                if transport.is_some()
                    || speed == Speed::Fast
                    || !self.shared.recording.load(Ordering::Relaxed)
                    || eased & keeping_up::REWIND != 0
                {
                    since_snapshot = 0;
                }
                if since_snapshot >= every {
                    since_snapshot = 0;
                    let helped = Instant::now();
                    if let Ok(state) = core.serialize() {
                        every = snapshot_every(state.len());
                        rewind.offer(state);
                        self.shared
                            .rewind_fill
                            .store(rewind.fill(), Ordering::Relaxed);
                    }
                    work.rewind = helped.elapsed();
                }
                if judged {
                    work.all = began.elapsed();
                    let budget = Duration::from_nanos(self.shared.present_ns.load(Ordering::Relaxed));
                    // Several frames in one go are the screen being caught up: each has its share.
                    let each = Work {
                        all: work.all / ran,
                        reactive: work.reactive / ran,
                        rewind: work.rewind / ran,
                    };
                    match keeping.frame(budget, each) {
                        Some(Cut::Reactive) => {
                            let most = preempt.frames().saturating_sub(1);
                            self.shared.eased.store(keeping_up::with_most_frames(eased, most), Ordering::Relaxed);
                            eprintln!("slot: emu: too slow, {most} preemptive frames at most for this game: {each:?}");
                        }
                        Some(Cut::Rewind) => {
                            rewind.clear();
                            self.shared.rewind_fill.store(0, Ordering::Relaxed);
                            self.shared.eased.store(eased | keeping_up::REWIND, Ordering::Relaxed);
                            eprintln!("slot: emu: too slow, no rewind for this game: {each:?}");
                        }
                        None => {}
                    }
                }

                let audio = core.take_audio();
                if speed == Speed::Normal || ff_sound {
                    let target = drc_target(ring.capacity_frames());
                    let queued = ring.queued_frames();
                    if lock && scale == 0.0 {
                        scale = self.shared.present_ns.load(Ordering::Relaxed) as f64
                            / PRESENT.as_nanos() as f64;
                    }
                    let base = if lock { scale } else { 1.0 };
                    resampler.set_ratio(
                        drc_ratio(queued, target) * base * f64::from(span) / f64::from(ran),
                    );
                    resampler.process(&audio, &mut out);
                    crate::audio::volume::apply(
                        &mut out,
                        self.shared.volume.load(Ordering::Relaxed),
                    );
                    ring.push_blocking(&out);
                    paced += 1;
                    if crate::session::trace() && paced.is_multiple_of(TRACE_EVERY) {
                        let (dropped, starved) = (ring.overruns(), ring.underruns());
                        eprintln!(
                            "slot: audio: {queued}/{target} queued, {dropped} dropped, {starved} starved, {} xruns, locked {lock} at {scale:.5}",
                            ring.xruns()
                        );
                    }
                }
            }

            if let Some((began, core_time)) = fast_span.take() {
                post_cost = blend(post_cost, began.elapsed().saturating_sub(core_time));
            }
            self.frame_done(served);
            if lock {
                let patience = if stalled { PRESENT } else { STALL };
                let until = Instant::now() + patience;
                loop {
                    match self.shared.next_tick(served, until) {
                        Wait::Tick(tick, sent) => {
                            due = match tick - served {
                                n if n <= MAX_CATCH_UP => n as u32,
                                _ => 1,
                            };
                            served = tick;
                            stalled = false;
                            let fixed = self.shared.fixed_present.load(Ordering::Relaxed);
                            if fixed {
                                scale = self.shared.present_ns.load(Ordering::Relaxed) as f64
                                    / PRESENT.as_nanos() as f64;
                            }
                            if let Some(measured) = lock_scale(fixed, &mut rate, sent, tick) {
                                scale = measured;
                            }
                        }
                        Wait::Request => {
                            for cmd in self.cmds.try_iter() {
                                self.apply(cmd, core.as_mut(), &mut transport, &mut cable, &link, &rewind);
                            }
                            continue;
                        }
                        Wait::Late => {
                            rate.stalled();
                            stalled = true;
                            due = 1;
                        }
                    }
                    break;
                }
                continue;
            }
            due = 0;
            deadline += PRESENT * span;
            let now = Instant::now();
            match deadline.checked_duration_since(now) {
                Some(wait) => std::thread::sleep(wait),
                None => deadline = now,
            }
        }
        for cmd in self.cmds.try_iter() {
            self.apply(cmd, core.as_mut(), &mut transport, &mut cable, &link, &rewind);
        }
        ring.set_muted(false);
        ring.set_idle(false);
        let (dropped, starved, xruns) = (ring.overruns(), ring.underruns(), ring.xruns());
        if dropped > 0 || starved > 0 || xruns > 0 || crate::session::trace() {
            eprintln!("slot: audio: {dropped} samples dropped, {starved} starved, {xruns} xruns");
        }
    }

    fn publish_discs(&self, core: &dyn RetroCore) {
        let packed = core
            .discs()
            .map_or(0, |(at, of)| u64::from(at) | (u64::from(of) << 32));
        self.shared.discs.store(packed, Ordering::Relaxed);
    }

    fn apply(
        &self,
        cmd: Cmd,
        core: &mut dyn RetroCore,
        transport: &mut Option<Box<dyn LinkChannel>>,
        cable: &mut Option<Cable>,
        link: &Link,
        rewind: &RewindThread,
    ) {
        // What a link trades is saved on the other console too: no rewinding across one.
        // Nothing is taped while it lasts, so the tape is still empty when it ends.
        if matches!(cmd, Cmd::BeginLink(..) | Cmd::BeginCable(..)) {
            rewind.clear();
            self.shared.rewind_fill.store(0, Ordering::Relaxed);
        }
        match cmd {
            Cmd::Save(reply) => match core.serialize() {
                Ok(state) => {
                    let _ = reply.send(self.for_card(state));
                }
                Err(e) => eprintln!("slot: {e}"),
            },
            Cmd::Load(state) => {
                let before = core.save_ram();
                if let Err(e) = core.unserialize(&self.for_core(state)) {
                    eprintln!("slot: {e}");
                }
                self.displaced(&before, core);
                self.shared.cuts.fetch_add(1, Ordering::Relaxed);
            }
            Cmd::Refresh => match core.serialize() {
                Ok(state) => {
                    self.shared.cuts.fetch_add(1, Ordering::Relaxed);
                    core.set_frame_skip(true);
                    core.run_frame(ButtonMask(0));
                    core.set_frame_skip(false);
                    core.run_frame(ButtonMask(0));
                    self.publish(core.video_xrgb8888());
                    let _ = core.take_audio();
                    if let Err(e) = core.unserialize(&state) {
                        eprintln!("slot: refresh: {e}");
                    }
                }
                Err(e) => eprintln!("slot: refresh: {e}"),
            },
            // No frame between the two, and the state first: it is what stops a core that runs
            // ahead on a thread of its own.
            Cmd::Both(reply) => match core.serialize() {
                Ok(state) => {
                    let sav = core.save_ram();
                    let _ = reply.send((self.for_card(state), sav));
                }
                Err(e) => eprintln!("slot: {e}"),
            },
            Cmd::Sav(reply) => {
                let _ = reply.send(core.save_ram());
            }
            Cmd::Thumb(reply) => {
                let _ = reply.send(crate::thumb::of(core.video_xrgb8888(), core.video_size()));
            }
            Cmd::BeginLink(client_id, t) => {
                self.shared.link_lost.store(false, Ordering::Relaxed);
                self.shared.peer_ended.store(false, Ordering::Relaxed);
                self.shared.gave_up.store(false, Ordering::Relaxed);
                self.shared.bios_mismatch.store(false, Ordering::Relaxed);
                self.shared.split.store(false, Ordering::Relaxed);
                link.clear();
                core.start_link(client_id);
                link.set_active(true);
                *transport = Some(t);
            }
            Cmd::BeginCable(mut c, t) => {
                self.shared.link_lost.store(false, Ordering::Relaxed);
                self.shared.peer_ended.store(false, Ordering::Relaxed);
                self.shared.gave_up.store(false, Ordering::Relaxed);
                self.shared.bios_mismatch.store(false, Ordering::Relaxed);
                self.shared.split.store(false, Ordering::Relaxed);
                let mut wire = t;
                if c.same().is_some() {
                    // Each side has its own: with them on, two machines.
                    core.set_cheats(&[]);
                }
                if c.player() == 0 {
                    send_state(&mut c, core, wire.as_mut());
                    c.prime();
                }
                *cable = Some(c);
                *transport = Some(wire);
            }
            Cmd::SetOption(key, value) => {
                core.set_option(&key, &value);
            }
            Cmd::SetDisc(at) => {
                if !core.set_disc(at) {
                    eprintln!("slot: the core would not take disc {}", at + 1);
                }
                self.publish_discs(&*core);
            }
            Cmd::SetCheats(codes) => core.set_cheats(&codes),
            Cmd::Reset => {
                core.reset();
                self.shared.cuts.fetch_add(1, Ordering::Relaxed);
            }
            Cmd::EndLink => {
                self.shared.link_lost.store(false, Ordering::Relaxed);
                self.shared.peer_ended.store(false, Ordering::Relaxed);
                self.shared.gave_up.store(false, Ordering::Relaxed);
                self.shared.bios_mismatch.store(false, Ordering::Relaxed);
                self.shared.split.store(false, Ordering::Relaxed);
                *cable = None;
                core.stop_link();
                if let Some(t) = transport.as_mut() {
                    t.send_end();
                }
                *transport = None;
                link.clear();
                link.set_active(false);
            }
        }
    }

    /// Acts on what the two sides' prints say. The joiner only ever hears that it is over.
    fn judge(&self, c: &mut Cable, core: &mut dyn RetroCore, wire: &mut dyn LinkChannel) {
        let (now, host) = (c.frame(), c.player() == 0);
        match c.same().map_or(Verdict::Same, |same| same.verdict(now)) {
            Verdict::Same => {}
            Verdict::Restart(from) => {
                eprintln!("slot: cable: the two machines differ, sending the host's again");
                wire.send(NETPACKET_RELIABLE, &same_machine::restart_packet(from));
                c.restart(from);
                send_state(c, core, wire);
            }
            Verdict::Split => {
                if !self.shared.split.swap(true, Ordering::Relaxed) && host {
                    eprintln!("slot: cable: the two machines differ again, giving up");
                    wire.send(NETPACKET_RELIABLE, &same_machine::split_packet());
                }
            }
        }
    }

    fn frame_done(&self, served: u64) {
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        if clock.done < served {
            clock.done = served;
            self.shared.clocked.notify_all();
        }
    }

    fn current_tick(&self) -> u64 {
        self.shared
            .clock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tick
    }

    fn publish(&self, video: &[u8]) {
        let mut buf = self.frames.take_write();
        buf.clear();
        buf.extend_from_slice(video);
        self.frames
            .publish(buf, self.shared.cuts.load(Ordering::Relaxed));
        self.shared.published.fetch_add(1, Ordering::Relaxed);
        crate::latency::published();
    }

    fn speed(&self) -> Speed {
        Speed::from_u8(self.shared.speed.load(Ordering::Relaxed))
    }
}

const NO_TOUCH: u32 = u32::MAX;

fn pack_touch(at: Option<(u8, u8)>) -> u32 {
    at.map_or(NO_TOUCH, |(x, y)| (x as u32) << 8 | y as u32)
}

fn unpack_touch(packed: u32) -> Option<(u8, u8)> {
    (packed != NO_TOUCH).then_some(((packed >> 8) as u8, packed as u8))
}

/// The host's machine, for the joiner to run.
fn send_state(c: &mut Cable, core: &mut dyn RetroCore, wire: &mut dyn LinkChannel) {
    match core.serialize() {
        Ok(state) => {
            eprintln!("slot: cable: sending {} bytes of state", state.len());
            for p in cable::state_packets(&state) {
                wire.send(NETPACKET_RELIABLE, &p);
            }
            // What a core rebuilds as it loads a state is then rebuilt on both sides.
            if c.same().is_some() {
                if let Err(e) = core.unserialize(&state) {
                    eprintln!("slot: cable: the host's own state was refused: {e}");
                }
            }
        }
        Err(e) => eprintln!("slot: cable: the core would not serialize: {e}"),
    }
}

/// What two machines are compared by: their work RAM, a state holding addresses that are never
/// the same on two consoles. A core that does not show it is compared by its state.
fn print_of(core: &mut dyn RetroCore) -> u32 {
    if let Some(ram) = core.work_ram() {
        return crc32fast::hash(ram);
    }
    core.serialize().map_or(0, |state| crc32fast::hash(&state))
}

fn flush_outbound(transport: &mut Option<Box<dyn LinkChannel>>, link: &Link) {
    let Some(t) = transport.as_deref_mut() else {
        return;
    };
    while let Some(packet) = link.take_outbound() {
        t.send(NETPACKET_RELIABLE, &packet);
    }
}

fn blend(estimate: Duration, measured: Duration) -> Duration {
    (estimate * (COST_BLEND - 1) + measured) / COST_BLEND
}

struct FrameCost {
    skip: Duration,
    draw: Duration,
    seeded: bool,
}

impl FrameCost {
    fn seed() -> Self {
        FrameCost {
            skip: PRESENT,
            draw: PRESENT,
            seeded: true,
        }
    }

    fn last(&self, elapsed: Duration, budget: Duration) -> bool {
        elapsed + self.skip + self.draw > budget
    }

    fn frames(&self, budget: Duration, ceiling: u32) -> u32 {
        let mut elapsed = Duration::ZERO;
        let mut ran = 0;
        loop {
            ran += 1;
            let last = ran >= ceiling || self.last(elapsed, budget);
            elapsed += if last { self.draw } else { self.skip };
            if last {
                return ran;
            }
        }
    }

    fn span(&self, budget: Duration, ceiling: u32) -> u32 {
        if self.seeded {
            return 1;
        }
        if self.frames(budget, ceiling) < ceiling {
            2
        } else {
            1
        }
    }

    fn measured(&mut self, skip: Option<Duration>, draw: Duration) {
        if self.seeded {
            self.seeded = false;
            self.draw = draw;
            self.skip = skip.unwrap_or(draw).min(draw);
            return;
        }
        let follow = |estimate: Duration, seen: Duration| {
            if seen > estimate {
                seen
            } else {
                blend(estimate, seen)
            }
        };
        self.draw = follow(self.draw, draw);
        self.skip = match skip {
            Some(skip) => follow(self.skip, skip),
            None => self.skip.min(self.draw),
        };
    }
}

struct TickRate {
    began: Instant,
    start_tick: u64,
    clean: bool,
}

impl TickRate {
    fn new(now: Instant, tick: u64) -> Self {
        TickRate {
            began: now,
            start_tick: tick,
            clean: true,
        }
    }

    fn restart(&mut self, now: Instant, tick: u64) {
        *self = TickRate::new(now, tick);
    }

    fn stalled(&mut self) {
        self.clean = false;
    }

    fn served(&mut self, now: Instant, tick: u64) -> Option<f64> {
        let ticks = tick.saturating_sub(self.start_tick);
        if ticks < u64::from(RATE_WINDOW) {
            return None;
        }
        let present = (now - self.began).as_secs_f64() / ticks as f64;
        let clean = self.clean;
        self.restart(now, tick);
        clean.then(|| present / PRESENT.as_secs_f64())
    }
}

fn lock_scale(fixed: bool, rate: &mut TickRate, sent: Instant, tick: u64) -> Option<f64> {
    let measured = rate.served(sent, tick);
    (!fixed).then_some(measured).flatten()
}

fn drain_transport(transport: &mut dyn LinkChannel, link: &Link, cap: u32) {
    for _ in 0..cap {
        let Some(packet) = transport.try_recv() else {
            break;
        };
        link.push_inbound(packet);
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn a_handheld_state_is_taken_every_other_frame_and_a_big_one_less_often() {
        assert_eq!(snapshot_every(400 * 1024), 2);
        assert_eq!(snapshot_every(512 * 1024), 2);
        assert_eq!(snapshot_every(823_407), 6);
        assert_eq!(snapshot_every(64 * 1024 * 1024), 16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_retro::LoopbackLink;

    const PANEL: Duration = Duration::from_micros(16_760);

    fn frames_in(cost: &FrameCost, budget: Duration, ceiling: u32) -> u32 {
        cost.frames(budget, ceiling)
    }

    #[test]
    fn a_core_that_cannot_reach_its_ceiling_in_one_refresh_spans_two() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        assert_eq!(cost.span(ms(11.9), 6), 2);
        assert!(frames_in(&cost, ms(11.9) + PRESENT, 12) >= 5);
    }

    #[test]
    fn an_unmeasured_core_keeps_one_refresh() {
        let cost = FrameCost::seed();
        assert_eq!(cost.span(ms(11.9), 6), 1);
    }

    #[test]
    fn a_core_that_reaches_its_ceiling_keeps_one_refresh() {
        let cost = FrameCost {
            skip: ms(1.2),
            draw: ms(2.0),
            seeded: false,
        };
        assert_eq!(cost.span(ms(11.9), 6), 1);
    }

    fn ms(ms: f64) -> Duration {
        Duration::from_secs_f64(ms / 1000.0)
    }

    #[test]
    fn a_core_whose_skipped_frames_fit_runs_more_than_one_a_present() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        assert_eq!(frames_in(&cost, ms(11.9), 6), 2);
    }

    #[test]
    fn cheap_frames_run_up_to_the_ceiling() {
        let cost = FrameCost {
            skip: ms(1.2),
            draw: ms(2.0),
            seeded: false,
        };
        assert_eq!(frames_in(&cost, ms(11.9), 6), 6);
    }

    #[test]
    fn a_present_never_plans_past_its_budget() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        for budget in [5.0, 8.0, 11.9, 14.0, 20.0] {
            let n = frames_in(&cost, ms(budget), 6);
            let planned = cost.skip * (n - 1) + cost.draw;
            assert!(
                n == 1 || planned <= ms(budget),
                "{n} frames plan {planned:?} into {budget} ms"
            );
        }
    }

    #[test]
    fn with_no_skipped_frame_yet_the_skip_estimate_follows_the_drawn_one() {
        let mut cost = FrameCost::seed();
        for _ in 0..12 {
            cost.measured(None, ms(3.6));
        }
        assert_eq!(cost.skip, cost.draw);
        assert!(frames_in(&cost, ms(13.6), 6) > 1);
    }

    #[test]
    fn a_slow_frame_raises_its_estimate_at_once_and_a_fast_one_lowers_it_slowly() {
        let mut cost = FrameCost {
            skip: ms(4.0),
            draw: ms(5.0),
            seeded: false,
        };
        cost.measured(Some(ms(9.0)), ms(5.0));
        assert_eq!(cost.skip, ms(9.0));
        cost.measured(Some(ms(1.0)), ms(5.0));
        assert!(cost.skip > ms(6.0) && cost.skip < ms(9.0));
        cost.measured(None, ms(5.0));
        assert!(
            cost.skip <= cost.draw,
            "a skipped frame was costed above a drawn one"
        );
    }

    fn run_window(rate: &mut TickRate, start: Instant, ticks_per_frame: u64) -> Option<f64> {
        let mut scale = None;
        let mut tick = rate.start_tick;
        while scale.is_none() {
            tick += ticks_per_frame;
            scale = rate.served(start + PANEL * (tick - rate.start_tick) as u32, tick);
        }
        scale
    }

    fn near_panel(scale: Option<f64>) -> bool {
        scale.is_some_and(|s| (s - PANEL.as_secs_f64() / PRESENT.as_secs_f64()).abs() < 1e-3)
    }

    #[test]
    fn a_worker_serving_two_ticks_a_frame_still_measures_the_panel() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        let scale = run_window(&mut rate, start, 2);
        assert!(near_panel(scale), "measured {scale:?}");
    }

    #[test]
    fn a_pause_before_the_lock_returns_is_not_measured() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        rate.served(start + PANEL * 10, 10);
        let back = start + PANEL * 10 + Duration::from_secs(6);
        rate.restart(back, 370);
        let scale = run_window(&mut rate, back, 1);
        assert!(near_panel(scale), "measured {scale:?}");
    }

    #[test]
    fn a_tick_keeps_the_time_the_loop_sent_it() {
        let ring = Arc::new(crate::audio::Ring::new(4096));
        let handle = EmuHandle::spawn(
            Box::new(slot_retro::MockCore::new()),
            "mock".into(),
            ring,
            None,
            None,
        );
        let sent = Instant::now();
        handle.tick(PRESENT);
        std::thread::sleep(Duration::from_millis(40));
        match handle
            .shared
            .next_tick(0, Instant::now() + Duration::from_millis(1))
        {
            Wait::Tick(_, at) => assert!(
                at.duration_since(sent) < Duration::from_millis(10),
                "the tick was stamped when the worker read it, {:?} after it was sent",
                at.duration_since(sent)
            ),
            _ => panic!("no tick"),
        }
    }

    #[test]
    fn a_fixed_panel_period_is_never_remeasured_from_a_slow_loop() {
        let start = Instant::now();
        let slow = PANEL + Duration::from_millis(3);
        let mut fixed = TickRate::new(start, 0);
        let mut free = TickRate::new(start, 0);
        let (mut from_fixed, mut from_free) = (None, None);
        for t in 1..=u64::from(RATE_WINDOW) {
            let at = start + slow * t as u32;
            from_fixed = from_fixed.or(lock_scale(true, &mut fixed, at, t));
            from_free = from_free.or(lock_scale(false, &mut free, at, t));
        }
        assert_eq!(
            from_fixed, None,
            "a fixed panel period was re-measured from a late loop"
        );
        assert!(
            from_free.is_some_and(|s| s > 1.1),
            "a free period was not measured: {from_free:?}"
        );
    }

    #[test]
    fn a_window_with_a_stall_is_dropped() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        rate.stalled();
        let first: Vec<_> = (1..=u64::from(RATE_WINDOW))
            .filter_map(|t| rate.served(start + PANEL * t as u32, t))
            .collect();
        assert!(first.is_empty(), "a stalled window gave {first:?}");
        let next = start + PANEL * RATE_WINDOW;
        assert!(near_panel(run_window(&mut rate, next, 1)));
    }

    #[test]
    fn drain_transport_stops_at_the_cap_and_leaves_the_rest_queued() {
        let mut transport = LoopbackLink::default();
        for i in 0..10u8 {
            transport.send(0, &[i]);
        }
        let link = Link::default();

        drain_transport(&mut transport, &link, 4);

        let mut got = Vec::new();
        while let Some(p) = link.take_inbound() {
            got.push(p[0]);
        }
        assert_eq!(
            got,
            vec![0, 1, 2, 3],
            "the cap must stop the drain, not just slow it"
        );
        assert_eq!(
            transport.try_recv(),
            Some(vec![4]),
            "packets past the cap must stay queued in the transport, not be dropped"
        );
    }

    #[test]
    fn drain_transport_moves_everything_under_the_cap() {
        let mut transport = LoopbackLink::default();
        transport.send(0, b"one");
        transport.send(0, b"two");
        let link = Link::default();

        drain_transport(&mut transport, &link, MAX_LINK_PACKETS_PER_PRESENT);

        assert_eq!(link.take_inbound().as_deref(), Some(&b"one"[..]));
        assert_eq!(link.take_inbound().as_deref(), Some(&b"two"[..]));
        assert_eq!(link.take_inbound(), None);
    }
}
