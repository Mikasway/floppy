//! FinalBurn Neo keeps a romset's save in a file of its own, `fbneo/<set>.fs`, that it writes as
//! the game is reset and as it closes, and only then. The file is in the console's memory, never
//! on the card: slot puts the card's there before the core has the game, and writes on the card
//! what the core made of it, as it does any other save.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use slot_retro::{AvInfo, ButtonMask, CoreError, Link, RetroCore, Rumble};

/// The folder of saves the core is opened with.
pub fn dir() -> PathBuf {
    let run = crate::app::run_dir();
    let memory = if run.is_dir() { run } else { std::env::temp_dir() };
    memory.join("slot-saves")
}

/// What the core wrote, for the thread that has no core.
#[derive(Default)]
pub struct Saved {
    fresh: AtomicBool,
    left: Mutex<Option<Vec<u8>>>,
}

impl Saved {
    /// The core wrote a save while the game runs: its `save_ram` has it.
    pub fn is_fresh(&self) -> bool {
        self.fresh.load(Ordering::Acquire)
    }

    pub fn seen(&self) {
        self.fresh.store(false, Ordering::Release);
    }

    /// The save the core wrote as it closed, if it is another one. Once the core is dropped.
    pub fn left(&self) -> Option<Vec<u8>> {
        self.left.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

pub struct RomsetSave {
    // Dropped in this order: the core writes as it closes, then its file is read.
    core: Box<dyn RetroCore>,
    file: SaveFile,
}

struct SaveFile {
    dir: PathBuf,
    path: PathBuf,
    /// What the file held when it was last looked at.
    known: Vec<u8>,
    /// What the core wrote since the game started.
    live: Option<Vec<u8>>,
    saved: Arc<Saved>,
}

impl RomsetSave {
    /// `core` was opened with `dir` as the folder of its saves. `given` is the save to start from.
    pub fn new(core: Box<dyn RetroCore>, dir: PathBuf, given: Option<Vec<u8>>, saved: Arc<Saved>) -> Self {
        let known = given.unwrap_or_default();
        let file = SaveFile { dir, path: PathBuf::new(), known, live: None, saved };
        RomsetSave { core, file }
    }
}

impl SaveFile {
    fn put(&mut self, rom: &Path) -> std::io::Result<()> {
        self.clear()?;
        let dir = self.dir.join("fbneo");
        std::fs::create_dir_all(&dir)?;
        let stem = rom.file_stem().unwrap_or_default().to_string_lossy();
        self.path = dir.join(format!("{stem}.fs"));
        match self.known.is_empty() {
            true => Ok(()),
            // Half of it left there would pass for one the core wrote.
            false => std::fs::write(&self.path, &self.known).inspect_err(|_| {
                let _ = self.clear();
            }),
        }
    }

    fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// What the core wrote since the last look, when it is whole. Only between two calls to the
    /// core: it writes within one.
    fn look(&mut self) -> Option<Vec<u8>> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Err(e) => {
                eprintln!("slot: the romset's save does not read: {e}");
                return None;
            }
        };
        if bytes == self.known {
            return None;
        }
        if bytes.is_empty() || !is_whole(&bytes) || !self.has_room() {
            eprintln!("slot: the romset's save is cut at {} bytes, not taken", bytes.len());
            return None;
        }
        self.known = bytes.clone();
        Some(bytes)
    }

    /// The core's newer format says nothing of its length. A write cut for want of room has taken
    /// all there was.
    fn has_room(&self) -> bool {
        let room = self.dir.join("room");
        let written = std::fs::write(&room, [0]);
        let _ = std::fs::remove_file(&room);
        written.is_ok()
    }
}

impl Drop for SaveFile {
    fn drop(&mut self) {
        if let Some(sav) = self.look() {
            *self.saved.left.lock().unwrap_or_else(|e| e.into_inner()) = Some(sav);
        }
        if let Err(e) = self.clear() {
            eprintln!("slot: {}: {e}", self.dir.display());
        }
    }
}

/// The core's older format: `FB1 `, `FS1 `, how much follows, then that much. The length is
/// written last: a write that stopped leaves it at zero. The newer one has no such words.
fn is_whole(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8)];
    if !b"FB1 FS1 ".starts_with(head) {
        return true;
    }
    let size = bytes.get(8..12).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]));
    size.is_some_and(|size| size > 0 && (bytes.len() - 12) as u64 >= u64::from(size))
}

impl RetroCore for RomsetSave {
    /// Fails without its save in place: the game would start a new one over it.
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.file.put(rom)?;
        self.core.load(rom)
    }

    fn reset(&mut self) {
        self.core.reset();
        if let Some(sav) = self.file.look() {
            self.file.live = Some(sav);
            self.file.saved.fresh.store(true, Ordering::Release);
        }
    }

    /// `None` until the core writes one: the card's stays as it is.
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.file.live.clone()
    }

    /// The core reads it from its file, there since [`Self::load`].
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }

    fn run_frame(&mut self, input: ButtonMask) {
        self.core.run_frame(input);
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.core.run_frame_linked(p1, p2);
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
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.unserialize(data)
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
