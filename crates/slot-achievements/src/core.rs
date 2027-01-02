//! A core wrapped for RetroAchievements: after each frame its RAM is copied into a bounded,
//! nonblocking queue for the evaluator, or read where it is ([`crate::direct`]).
//! Nothing here waits on the evaluator or the network.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use slot_retro::{AvInfo, ButtonMask, CoreError, Link, RetroCore, Rumble};

use crate::direct::{reads_in_place, Live};
use crate::{
    network, wake_evaluator, Control, Frame, Service, COVERAGE_SIZE, QUEUE_SIZE, RAM_SIZE,
};

static NEXT_GAME: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Tracked {
    core: Box<dyn RetroCore>,
    controls: mpsc::Sender<Control>,
    frames: mpsc::SyncSender<Frame>,
    wake: mpsc::SyncSender<()>,
    recycled: mpsc::Receiver<Vec<u8>>,
    recycle: mpsc::SyncSender<Vec<u8>>,
    enabled: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    /// The ROM as it is on the card (a .zip's own path), identified instead of the unpacked copy
    /// the core opens, so its hash comes from the library's index.
    card_rom: Option<PathBuf>,
    /// The game was made away from the card, and `card_rom` is only what it is known by: it is
    /// identified by the file the core opens.
    made: bool,
    generation: u64,
    sequence: u64,
    console: u32,
    timeline: u64,
    allocated: usize,
    /// The game's achievements, for a console evaluated here.
    live: Option<Live>,
}

impl Tracked {
    pub fn new(
        core: Box<dyn RetroCore>,
        service: &Service,
        console: u32,
        card_rom: Option<PathBuf>,
        made: bool,
    ) -> Self {
        let (recycle, recycled) = mpsc::sync_channel(QUEUE_SIZE + 1);
        Self {
            core,
            controls: service.controls.clone(),
            frames: service.frames.clone(),
            wake: service.wake.clone(),
            recycled,
            recycle,
            enabled: service.enabled.clone(),
            current: service.current.clone(),
            card_rom,
            made,
            generation: 0,
            sequence: 0,
            console,
            timeline: 0,
            allocated: 0,
            live: None,
        }
    }

    fn snapshot(&mut self) {
        self.sequence += 1;
        if !self.enabled.load(Ordering::Acquire) {
            return;
        }
        if reads_in_place(self.console) {
            if let Some(live) = &mut self.live {
                let regions = self.core.achievement_regions(self.console);
                if live.frame(&regions, self.timeline, &self.controls) {
                    wake_evaluator(&self.wake);
                }
            }
            return;
        }
        let mut ram = match self.recycled.try_recv() {
            Ok(ram) => ram,
            Err(_) if self.allocated < QUEUE_SIZE + 1 => {
                self.allocated += 1;
                vec![0; RAM_SIZE + COVERAGE_SIZE]
            }
            Err(_) => return,
        };
        let (snapshot, coverage) = ram.split_at_mut(RAM_SIZE);
        let valid = self
            .core
            .achievement_memory_for_console(snapshot, coverage, self.console);
        let frame = Frame {
            generation: self.generation,
            sequence: self.sequence,
            timeline: self.timeline,
            earned_at: network::now(),
            ram,
            valid,
            console: self.console,
            recycle: self.recycle.clone(),
        };
        // Never send(): evaluation, fsync or HTTPS must not hold up a frame. A frame the queue
        // cannot take leaves a sequence gap, which resets the evaluator's hit counts.
        match self.frames.try_send(frame) {
            Ok(()) => wake_evaluator(&self.wake),
            Err(error) => {
                let (mpsc::TrySendError::Full(frame) | mpsc::TrySendError::Disconnected(frame)) =
                    error;
                let _ = self.recycle.try_send(frame.ram);
            }
        }
    }
}

impl RetroCore for Tracked {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.core.load(rom)?;
        self.generation = NEXT_GAME.fetch_add(1, Ordering::Relaxed);
        self.current.store(self.generation, Ordering::Release);
        let path = self.card_rom.clone().unwrap_or_else(|| rom.to_path_buf());
        let (orders, live) = reads_in_place(self.console)
            .then(|| Live::new(self.generation))
            .unzip();
        self.live = live;
        let load = network::Load {
            generation: self.generation,
            path,
            made: self.made.then(|| rom.to_path_buf()),
            hash: None,
            console: self.console,
        };
        if self.controls.send(Control::Load(load, orders)).is_ok() {
            wake_evaluator(&self.wake);
        }
        Ok(())
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.core.run_frame(input);
        self.snapshot();
    }
    fn reset(&mut self) {
        self.core.reset();
        self.timeline += 1;
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        // Linked play is not tracked: two players' frames are not one player's achievements.
        self.core.run_frame_linked(p1, p2);
        self.timeline += 1;
    }
    fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
        // Both players on this console: still its player's own game, and tracked.
        self.core.set_second_pad(pad);
    }
    fn set_option(&mut self, key: &str, value: &str) {
        self.core.set_option(key, value);
    }
    fn set_frame_skip(&mut self, skip: bool) {
        self.core.set_frame_skip(skip);
    }
    fn video_size(&self) -> (u32, u32) {
        self.core.video_size()
    }
    fn set_touch(&mut self, at: Option<(u8, u8)>) {
        self.core.set_touch(at);
    }
    fn set_lid(&mut self, shut: bool) {
        self.core.set_lid(shut);
    }
    fn set_sticks(&mut self, sticks: [i16; 4]) {
        self.core.set_sticks(sticks);
    }
    fn stick_code(&self) -> u8 {
        self.core.stick_code()
    }
    fn set_stick_code(&mut self, on: bool) {
        self.core.set_stick_code(on);
    }
    fn drawing_code(&self) -> bool {
        self.core.drawing_code()
    }
    fn set_drawing_code(&mut self, on: bool) {
        self.core.set_drawing_code(on);
    }
    fn closed_itself(&self) -> bool {
        self.core.closed_itself()
    }
    fn discs(&self) -> Option<(u32, u32)> {
        self.core.discs()
    }
    fn set_disc(&mut self, at: u32) -> bool {
        self.core.set_disc(at)
    }
    fn set_cheats(&mut self, codes: &[String]) {
        self.core.set_cheats(codes);
    }
    fn option_cheats(&self) -> Vec<(String, String, Vec<String>)> {
        self.core.option_cheats()
    }
    fn takes_xy(&self) -> bool {
        self.core.takes_xy()
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.core.video_xrgb8888()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.core.take_audio()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        self.core.serialize()
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.unserialize(data)?;
        self.timeline += 1;
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.core.save_ram()
    }
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.load_save_ram(data)
    }
    fn av_info(&self) -> AvInfo {
        self.core.av_info()
    }
    fn rumble(&self) -> Rumble {
        self.core.rumble()
    }
    fn net(&self) -> Link {
        self.core.net()
    }
    fn start_link(&mut self, client_id: u16) {
        self.timeline += 1;
        self.core.start_link(client_id);
    }
    fn pump_link(&mut self) {
        self.core.pump_link();
    }
    fn stop_link(&mut self) {
        self.core.stop_link();
        self.timeline += 1;
    }
    fn work_ram(&self) -> Option<&[u8]> {
        self.core.work_ram()
    }
    fn achievement_regions(&self, console: u32) -> [(u32, &[u8]); 2] {
        self.core.achievement_regions(console)
    }
    fn achievement_memory(&self, ram: &mut [u8]) -> [usize; 3] {
        self.core.achievement_memory(ram)
    }
    fn achievement_memory_for_console(
        &self,
        ram: &mut [u8],
        cover: &mut [u8],
        console: u32,
    ) -> [usize; 3] {
        self.core
            .achievement_memory_for_console(ram, cover, console)
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if self.controls.send(Control::Unload(self.generation)).is_ok() {
            wake_evaluator(&self.wake);
        }
        let _ =
            self.current
                .compare_exchange(self.generation, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}
