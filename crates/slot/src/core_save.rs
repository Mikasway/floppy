//! Two cores keep a game's save in files of their own ([`CoreFile`]) and write them by themselves:
//! FinalBurn Neo as the game is reset and as it closes, Geolith as it closes, and only then. The
//! files are in the console's memory, never on the card: slot puts the card's there before the
//! core has the game, and writes on the card what the core made of them, as it does any other
//! save.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use slot_retro::{AvInfo, ButtonMask, CoreError, Link, RetroCore, Rumble};
use slot_store::Core;

use crate::core_file::CoreFile;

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
    left: Mutex<Vec<(CoreFile, Vec<u8>)>>,
}

impl Saved {
    /// The core wrote a save while the game runs: its `save_ram` has it.
    pub fn is_fresh(&self) -> bool {
        self.fresh.load(Ordering::Acquire)
    }

    pub fn seen(&self) {
        self.fresh.store(false, Ordering::Release);
    }

    /// The saves the core wrote as it closed, those that are others. Once the core is dropped.
    pub fn left(&self) -> Vec<(CoreFile, Vec<u8>)> {
        std::mem::take(&mut *self.left.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

pub struct CoreSave {
    // Dropped in this order: the core writes as it closes, then its files are read.
    core: Box<dyn RetroCore>,
    files: SaveFiles,
    /// Its save is nowhere but in its file, that it writes while the game runs too.
    romset: bool,
}

struct SaveFiles {
    dir: PathBuf,
    all: Vec<SaveFile>,
    /// The romset's that the core wrote since the game started.
    live: Option<Vec<u8>>,
    saved: Arc<Saved>,
}

struct SaveFile {
    file: CoreFile,
    path: PathBuf,
    /// What the file held when it was last looked at.
    known: Vec<u8>,
}

impl CoreSave {
    /// `core`, that is `which`, was opened with `dir` as the folder of its saves. `given` has the
    /// files to look at, each with the save to start from.
    pub fn new(
        core: Box<dyn RetroCore>,
        which: Core,
        dir: PathBuf,
        given: Vec<(CoreFile, Option<Vec<u8>>)>,
        saved: Arc<Saved>,
    ) -> Self {
        let one = |(file, sav): (CoreFile, Option<Vec<u8>>)| SaveFile {
            file,
            path: PathBuf::new(),
            known: sav.unwrap_or_default(),
        };
        let all = given.into_iter().map(one).collect();
        let files = SaveFiles { dir, all, live: None, saved };
        CoreSave { core, files, romset: which == Core::Fbneo }
    }
}

impl SaveFiles {
    fn put(&mut self, rom: &Path) -> std::io::Result<()> {
        self.clear()?;
        std::fs::create_dir_all(&self.dir)?;
        let stem = rom.file_stem().unwrap_or_default().to_string_lossy();
        for one in &mut self.all {
            one.path = self.dir.join(one.file.in_memory(&stem));
            std::fs::create_dir_all(one.path.parent().unwrap_or(&self.dir))?;
        }
        let mut given = self.all.iter().filter(|one| !one.known.is_empty());
        let put = given.try_for_each(|one| std::fs::write(&one.path, &one.known));
        // Half of one left there would pass for one the core wrote.
        put.inspect_err(|_| {
            let _ = self.clear();
        })
    }

    fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// What the core wrote since the last look, where it is whole. Only between two calls to the
    /// core: it writes within one.
    fn look(&mut self) -> Vec<(CoreFile, Vec<u8>)> {
        let dir = &self.dir;
        self.all.iter_mut().filter_map(|one| Some((one.file, one.look(dir)?))).collect()
    }
}

impl SaveFile {
    fn look(&mut self, dir: &Path) -> Option<Vec<u8>> {
        let end = self.file.end();
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Err(e) => {
                eprintln!("slot: the core's .{end} does not read: {e}");
                return None;
            }
        };
        if bytes == self.known {
            return None;
        }
        if bytes.is_empty() || !self.file.is_whole(&bytes) || !has_room(dir) {
            eprintln!("slot: the core's .{end} is cut at {} bytes, not taken", bytes.len());
            return None;
        }
        self.known = bytes.clone();
        Some(bytes)
    }
}

/// FinalBurn Neo's newer format says nothing of its length. A write cut for want of room has
/// taken all there was.
fn has_room(dir: &Path) -> bool {
    let room = dir.join("room");
    let written = std::fs::write(&room, [0]);
    let _ = std::fs::remove_file(&room);
    written.is_ok()
}

impl Drop for SaveFiles {
    fn drop(&mut self) {
        let left = self.look();
        *self.saved.left.lock().unwrap_or_else(|e| e.into_inner()) = left;
        if let Err(e) = self.clear() {
            eprintln!("slot: {}: {e}", self.dir.display());
        }
    }
}

impl RetroCore for CoreSave {
    /// Fails without its saves in place: the game would start new ones over them.
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.files.put(rom)?;
        self.core.load(rom)
    }

    fn reset(&mut self) {
        self.core.reset();
        // Geolith writes nothing then: its files are all read once it is closed.
        if self.romset {
            if let Some((_, sav)) = self.files.look().pop() {
                self.files.live = Some(sav);
                self.files.saved.fresh.store(true, Ordering::Release);
            }
        }
    }

    /// For a romset, `None` until the core writes one: the card's stays as it is.
    fn save_ram(&self) -> Option<Vec<u8>> {
        match self.romset {
            true => self.files.live.clone(),
            false => self.core.save_ram(),
        }
    }

    /// Not the files: the core reads those by itself, there since [`Self::load`].
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        match self.romset {
            true => Ok(()),
            false => self.core.load_save_ram(data),
        }
    }

    fn run_frame(&mut self, input: ButtonMask) {
        self.core.run_frame(input);
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.core.run_frame_linked(p1, p2);
    }
    fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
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
        coverage: &mut [u8],
        console: u32,
    ) -> [usize; 3] {
        self.core.achievement_memory_for_console(ram, coverage, console)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A core that only says what reached it.
    #[derive(Default)]
    struct Shown {
        ram: Vec<u8>,
    }

    impl RetroCore for Shown {
        fn load(&mut self, _: &Path) -> Result<(), CoreError> {
            Ok(())
        }
        fn run_frame(&mut self, _: ButtonMask) {}
        fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
            self.ram = vec![pad.map_or(0, |pad| pad.0 as u8)];
        }
        fn video_xrgb8888(&self) -> &[u8] {
            &[]
        }
        fn take_audio(&mut self) -> Vec<i16> {
            Vec::new()
        }
        fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
            Ok(Vec::new())
        }
        fn unserialize(&mut self, _: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> {
            Some(vec![1])
        }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn av_info(&self) -> AvInfo {
            unreachable!()
        }
        fn work_ram(&self) -> Option<&[u8]> {
            Some(&self.ram)
        }
        fn achievement_regions(&self, console: u32) -> [(u32, &[u8]); 2] {
            [(console, &self.ram), (0, &[])]
        }
    }

    /// A game for two on one console, or over a link, goes by these.
    #[test]
    fn the_second_pad_and_the_memory_of_the_machine_go_through() {
        for which in [Core::Fbneo, Core::Geolith] {
            let dir = tempfile::tempdir().unwrap().path().join("saves");
            let core = Box::new(Shown::default());
            let mut core = CoreSave::new(core, which, dir, Vec::new(), Arc::default());
            core.set_second_pad(Some(ButtonMask(ButtonMask::START)));
            let held = [ButtonMask::START as u8];
            assert_eq!(core.work_ram(), Some(&held[..]), "{which:?}");
            assert_eq!(core.achievement_regions(56)[0], (56, &held[..]), "{which:?}");
            // What FinalBurn Neo shows is not its save, that only its file has.
            assert_eq!(core.save_ram().is_some(), which == Core::Geolith);
        }
    }
}
