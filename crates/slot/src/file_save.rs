//! A core that keeps its save in a file of its own (melonDS), made like the others: the file is in
//! the console's memory, never on the card, and slot writes the save as it does any other. A card
//! that refuses or that is another one then costs nothing.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use slot_retro::{AvInfo, ButtonMask, CoreError, Link, RetroCore, Rumble};

use crate::melonds_state::{is_sav_len, sav};

/// The file is looked at that often: half a second, two at a quarter of the speed.
const EVERY: u32 = 30;

/// Where the core has its file while the game is in.
pub fn dir() -> PathBuf {
    let run = crate::app::run_dir();
    let memory = if run.is_dir() { run } else { std::env::temp_dir() };
    memory.join("slot-saves")
}

type Mark = (u64, SystemTime);

pub struct FileSave {
    core: Box<dyn RetroCore>,
    dir: PathBuf,
    file: PathBuf,
    /// The save the game starts from, as it was on the card. Empty when there is none.
    given: Vec<u8>,
    /// What the core has now, as far as is known.
    live: Option<Vec<u8>>,
    /// How long the core's own is.
    len: Option<u64>,
    /// The file at the last look, and the last one taken.
    seen: Option<Mark>,
    taken: Option<Mark>,
    frames: u32,
    /// Raised when the game saved.
    saved: Arc<AtomicBool>,
}

impl FileSave {
    /// `core` was opened with `dir` as the folder of its saves.
    pub fn new(
        core: Box<dyn RetroCore>,
        dir: PathBuf,
        given: Option<Vec<u8>>,
        saved: Arc<AtomicBool>,
    ) -> Self {
        FileSave {
            core,
            dir,
            file: PathBuf::new(),
            given: given.unwrap_or_default(),
            live: None,
            len: None,
            seen: None,
            taken: None,
            frames: 0,
            saved,
        }
    }

    fn mark(&self) -> Option<Mark> {
        let meta = std::fs::metadata(&self.file).ok()?;
        Some((meta.len(), meta.modified().ok()?))
    }

    fn learn(&mut self, state: &[u8]) -> bool {
        let Some(sav) = sav(state) else {
            return false;
        };
        self.len = Some(sav.len() as u64);
        self.live = Some(sav.to_vec());
        true
    }

    /// Takes the file when it changed, is whole, and did not move since the last look.
    fn look(&mut self) {
        let now = self.mark();
        if now != self.seen {
            self.seen = now;
            return;
        }
        let Some((len, _)) = now.filter(|_| now != self.taken) else {
            return;
        };
        self.taken = now;
        let whole = self.len.map_or(is_sav_len(len), |own| own == len);
        match std::fs::read(&self.file) {
            Ok(bytes) if whole && bytes.len() as u64 == len => {
                self.live = Some(bytes);
                self.saved.store(true, Ordering::Release);
            }
            Ok(_) => eprintln!("slot: the core's save is cut at {len} bytes, not taken"),
            Err(e) => eprintln!("slot: the core's save does not read: {e}"),
        }
    }

    fn frame_done(&mut self) {
        self.frames += 1;
        if self.frames >= EVERY {
            self.frames = 0;
            self.look();
        }
    }
}

/// The game saved nothing since `given`: the core only cut it to its own length, or filled it.
fn unchanged(given: &[u8], live: &[u8]) -> bool {
    let same = given.len().min(live.len());
    given[..same] == live[..same] && live[same..].iter().all(|b| *b == 0xff)
}

impl RetroCore for FileSave {
    /// Fails without its save in place: the game would start a new one over it.
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        std::fs::create_dir_all(&self.dir)?;
        let stem = rom.file_stem().unwrap_or_default().to_string_lossy();
        self.file = self.dir.join(format!("{stem}.sav"));
        if !self.given.is_empty() {
            std::fs::write(&self.file, &self.given)?;
        }
        self.seen = self.mark();
        self.taken = self.seen;
        self.core.load(rom)?;
        self.refresh_save();
        if self.len.is_none() {
            eprintln!("slot: no save in the core's state: only its file tells");
        }
        Ok(())
    }

    fn run_frame(&mut self, input: ButtonMask) {
        self.core.run_frame(input);
        self.frame_done();
    }

    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.core.run_frame_linked(p1, p2);
        self.frame_done();
    }

    /// The core reads its file again: what it has yet to write there goes first.
    fn reset(&mut self) {
        self.refresh_save();
        if let Some(live) = &self.live {
            if let Err(e) = std::fs::write(&self.file, live) {
                eprintln!("slot: the save could not be given back to the core: {e}");
            }
        }
        self.core.reset();
    }

    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.unserialize(data)?;
        self.learn(data);
        Ok(())
    }

    fn refresh_save(&mut self) {
        if let Ok(state) = self.core.serialize() {
            self.learn(&state);
        }
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        let live = self.live.as_ref().filter(|live| !unchanged(&self.given, live));
        Some(live.unwrap_or(&self.given).clone()).filter(|sav| !sav.is_empty())
    }

    /// It has it since [`Self::load`].
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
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
        self.core.start_link(client_id);
    }
    fn pump_link(&mut self) {
        self.core.pump_link();
    }
    fn stop_link(&mut self) {
        self.core.stop_link();
    }
    fn achievement_memory(&self, ram: &mut [u8]) -> [usize; 3] {
        self.core.achievement_memory(ram)
    }
    fn achievement_memory_for_console(
        &self,
        ram: &mut [u8],
        coverage: &mut [u8],
        console: u32,
    ) -> [usize; 3] {
        self.core.achievement_memory_for_console(ram, coverage, console)
    }
}

impl Drop for FileSave {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
