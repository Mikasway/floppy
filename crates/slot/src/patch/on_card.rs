//! The patched games too heavy for the memory of the console: a Nintendo DS or a Neo Geo
//! cartridge goes up to hundreds of megabytes. The original is read a piece at a time and the
//! game is written the same way to `Cache/patched`, on the card. It stays there for the next
//! start, alone: another one takes its place.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::UNIX_EPOCH;

use slot_store::{Cart, Platform};

use super::bps::{
    self,
    Refusal::{self, CardFull, CardLocked, Damaged, OtherVersion, Stopped, TooBig, Unreadable},
};
use super::ips::{self, Fill};
use super::stream::{copy_up_to, Made, Original};
use super::{header, ups};
use crate::server::space::{space, RESERVE};

const DIR: &str = "Cache/patched";
/// Written last, once the game is whole: what it was made of.
const STAMP: &str = "made.txt";
/// The heaviest DS cartridge there is.
const MOST: usize = 512 * 1024 * 1024;
/// Read or written at once.
const CHUNK: usize = 256 * 1024;
/// Read at once for a few bytes.
const SMALL: usize = 4 * 1024;
/// What the card is given before it is waited for: a game given up is not held by all of it.
const BATCH: usize = 8 * 1024 * 1024;
/// Pieces of the original looked at to tell it from another of the same size and date.
const LOOKS: usize = 16;
/// The game while it is made.
const PART: &str = "game.part";
/// As much of a game as its header takes.
const HEADER: usize = 512;

/// The consoles whose patched games are made on the card.
pub fn takes(platform: Platform) -> bool {
    match platform {
        Platform::NeoGeo => true,
        #[cfg(feature = "nds")]
        Platform::Nds => true,
        _ => false,
    }
}

/// A file read by pieces, through a window kept from one to the next.
struct Window<'a> {
    file: File,
    size: usize,
    held: Vec<u8>,
    start: usize,
    stop: &'a AtomicBool,
}

impl<'a> Window<'a> {
    fn open(path: &Path, stop: &'a AtomicBool) -> io::Result<Window<'a>> {
        let file = File::open(path)?;
        let size = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
        Ok(Window {
            file,
            size,
            held: Vec::new(),
            start: 0,
            stop,
        })
    }

    /// The place in the window of what is at `at`, read first if it is not there.
    fn hold(&mut self, at: usize, most: usize) -> Result<usize, Refusal> {
        if at >= self.start && at - self.start < self.held.len() {
            return Ok(at - self.start);
        }
        if self.stop.load(Relaxed) {
            return Err(Stopped);
        }
        self.held.clear();
        self.start = at;
        let len = most.clamp(SMALL, CHUNK).min(self.size.saturating_sub(at));
        let read = self.file.seek(SeekFrom::Start(at as u64)).and_then(|_| {
            let mut some = (&mut self.file).take(len as u64);
            some.read_to_end(&mut self.held)
        });
        match read {
            Ok(n) if n > 0 => Ok(0),
            Ok(_) => Err(Unreadable),
            Err(e) => {
                eprintln!("slot: patch: reading stopped at {at}: {e}");
                self.held.clear();
                Err(Unreadable)
            }
        }
    }
}

impl Original for Window<'_> {
    fn size(&self) -> usize {
        self.size
    }

    fn sum(&mut self) -> Result<u32, Refusal> {
        let mut sum = crc32fast::Hasher::new();
        let mut at = 0;
        while at < self.size {
            let piece = self.piece(at, CHUNK)?;
            sum.update(piece);
            at += piece.len();
        }
        Ok(sum.finalize())
    }

    fn piece(&mut self, at: usize, most: usize) -> Result<&[u8], Refusal> {
        let from = self.hold(at, most)?;
        let held = &self.held[from..];
        Ok(&held[..held.len().min(most)])
    }
}

fn unwritten(e: io::Error) -> Refusal {
    eprintln!("slot: patch: the card did not take the game: {e}");
    match e.kind() {
        io::ErrorKind::StorageFull => CardFull,
        _ => CardLocked,
    }
}

/// Writes to `file`, which holds `owed` bytes the card may not have yet.
fn put(file: &mut File, owed: &mut usize, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    *owed += bytes.len();
    if *owed >= BATCH {
        file.sync_data()?;
        *owed = 0;
    }
    Ok(())
}

/// The game as it is written. Its end stays in memory, where most of what repeats is.
struct Game<'a> {
    file: File,
    owed: usize,
    /// What is on the card already, read back.
    back: Window<'a>,
    tail: Vec<u8>,
    sum: crc32fast::Hasher,
    dir: &'a Path,
}

impl<'a> Game<'a> {
    fn create(path: &Path, dir: &'a Path, stop: &'a AtomicBool) -> io::Result<Game<'a>> {
        Ok(Game {
            file: File::create(path)?,
            owed: 0,
            back: Window::open(path, stop)?,
            tail: Vec::new(),
            sum: crc32fast::Hasher::new(),
            dir,
        })
    }

    /// Writes all but the last `keep` bytes.
    fn flush(&mut self, keep: usize) -> Result<(), Refusal> {
        if self.back.stop.load(Relaxed) {
            return Err(Stopped);
        }
        let gone = self.tail.len().saturating_sub(keep);
        put(&mut self.file, &mut self.owed, &self.tail[..gone]).map_err(unwritten)?;
        self.tail.drain(..gone);
        self.back.size += gone;
        Ok(())
    }
}

impl Made for Game<'_> {
    const MOST: usize = MOST;

    fn reserve(&mut self, size: usize) -> Result<(), Refusal> {
        match space(self.dir).without(RESERVE) {
            Some(room) if room < size as u64 => Err(CardFull),
            _ => Ok(()),
        }
    }

    fn size(&self) -> usize {
        self.back.size + self.tail.len()
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        for some in bytes.chunks(CHUNK) {
            self.sum.update(some);
            self.tail.extend_from_slice(some);
            if self.tail.len() >= 2 * CHUNK {
                self.flush(CHUNK)?;
            }
        }
        Ok(())
    }

    fn repeat(&mut self, from: usize, len: usize) -> Result<(), Refusal> {
        // What is written repeats every `period` bytes, from `from` on.
        let period = self.size() - from;
        let (mut at, mut left) = (from, len);
        let mut some = Vec::new();
        while left > 0 {
            some.clear();
            let written = self.back.size;
            if at < written {
                let most = left.min(written - at);
                some.extend_from_slice(self.back.piece(at, most)?);
            } else {
                // The same bytes, as far back as the memory goes: a short period is not copied
                // one at a time.
                let back = (at - from.max(written)) / period * period;
                let held = &self.tail[at - back - written..];
                some.extend_from_slice(&held[..held.len().min(left).min(CHUNK)]);
            }
            self.push(&some)?;
            at += some.len();
            left -= some.len();
        }
        Ok(())
    }

    fn sum(&mut self) -> u32 {
        self.sum.clone().finalize()
    }
}

/// The first bytes of a game, to look at its header.
fn head(rom: &mut Window) -> Result<Vec<u8>, Refusal> {
    let mut out = Vec::new();
    while out.len() < HEADER.min(rom.size) {
        let piece = rom.piece(out.len(), HEADER - out.len())?;
        out.extend_from_slice(piece);
    }
    Ok(out)
}

fn same(rom: &mut Window, game: &mut Window) -> Result<bool, Refusal> {
    if rom.size != game.size {
        return Ok(false);
    }
    let mut at = 0;
    while at < rom.size {
        let a = rom.piece(at, CHUNK)?;
        let b = game.piece(at, a.len())?;
        if a[..b.len()] != *b {
            return Ok(false);
        }
        at += b.len();
    }
    Ok(true)
}

/// [`ips::apply`] on the card: its records go anywhere, over a copy of the original.
fn make_ips(
    platform: Platform,
    rom: &mut Window,
    patch: &[u8],
    path: &Path,
    mut out: Game,
) -> Result<(), Refusal> {
    if rom.size > MOST {
        return Err(TooBig);
    }
    let (size, cut) = ips::measured(rom.size, patch)?;
    out.reserve(size)?;
    copy_up_to(rom, size, &mut out)?;
    out.flush(0)?;
    let Game { mut file, mut owed, .. } = out;
    ips::read(patch, |at, fill| {
        if rom.stop.load(Relaxed) {
            return Err(Stopped);
        }
        let run;
        let bytes = match fill {
            Fill::Bytes(bytes) => bytes,
            Fill::Run(len, byte) => {
                run = vec![byte; len];
                &run
            }
        };
        let there = file.seek(SeekFrom::Start(at as u64));
        there.and_then(|_| put(&mut file, &mut owed, bytes)).map_err(unwritten)
    })?;
    match cut {
        Some(0) => return Err(Damaged),
        Some(cut) if cut < size => file.set_len(cut as u64).map_err(unwritten)?,
        _ => {}
    }
    drop(file);
    let mut game = Window::open(path, rom.stop).map_err(unwritten)?;
    // Made already, or not for this game.
    if same(rom, &mut game)? || !header::kept(platform, &head(rom)?, &head(&mut game)?) {
        return Err(OtherVersion);
    }
    Ok(())
}

/// The game `patch` makes of `rom`, whole at `path` once this is `Ok`.
fn make(
    platform: Platform,
    rom: &mut Window,
    patch: &[u8],
    path: &Path,
    dir: &Path,
) -> Result<(), Refusal> {
    let mut out = Game::create(path, dir, rom.stop).map_err(unwritten)?;
    if patch.starts_with(b"PATCH") {
        return make_ips(platform, rom, patch, path, out);
    }
    match patch.starts_with(b"UPS1") {
        true => ups::make(rom, patch, &mut out)?,
        false => bps::make(rom, patch, &mut out)?,
    }
    out.flush(0)
}

/// Whether `patch` is one, and all there: seen before the game of the last time is given up.
fn whole(rom: &Window, patch: &[u8]) -> Result<(), Refusal> {
    if patch.starts_with(b"PATCH") {
        return ips::measured(rom.size, patch).map(|_| ());
    }
    let (body, sum) = bps::summed(patch)?;
    match crc32fast::hash(body) == sum {
        true => Ok(()),
        false => Err(Damaged),
    }
}

/// The sum of pieces of the original, from its start to its end.
fn looked_at(rom: &mut Window) -> Result<u32, Refusal> {
    let mut sum = crc32fast::Hasher::new();
    let last = rom.size.saturating_sub(SMALL);
    for i in 0..LOOKS {
        let at = last / (LOOKS - 1) * i;
        if at < rom.size {
            sum.update(rom.piece(at, SMALL)?);
        }
    }
    Ok(sum.finalize())
}

/// What a game is made of: the original as the card dates it and by some of it, and the patch by its sum. Its
/// last bytes are told apart: they are the sum of the rest in most formats, and the sum of a
/// file that ends with its own is always the same.
fn stamp(cart: &Cart, looks: u32, patch: &[u8]) -> io::Result<String> {
    let meta = cart.rom.metadata()?;
    let date = meta.modified()?.duration_since(UNIX_EPOCH);
    let (body, end) = patch.split_at(patch.len().saturating_sub(4));
    Ok(format!(
        "{}\n{}\n{} {} {looks:08x} {} {:08x} {end:02x?}\n",
        cart.rom.file_name().unwrap_or_default().to_string_lossy(),
        cart.stem,
        meta.len(),
        date.map_or(0, |d| d.as_nanos()),
        patch.len(),
        crc32fast::hash(body),
    ))
}

/// The size of the game is added to what it is made of: one cut short is made again.
fn stamped(stamp: &str, game: &Path) -> Option<String> {
    let meta = game.metadata().ok().filter(|m| m.is_file())?;
    Some(format!("{stamp}{}\n", meta.len()))
}

fn keep(part: &Path, game: &Path, stamp: &str, dir: &Path) -> io::Result<()> {
    // On the card before it is said to be whole: a console turned off must not leave half.
    File::options().write(true).open(part)?.sync_all()?;
    std::fs::rename(part, game)?;
    let said = stamped(stamp, game).ok_or(io::ErrorKind::NotFound)?;
    let mut file = File::create(dir.join(STAMP))?;
    file.write_all(said.as_bytes())?;
    file.sync_all()
}

/// Clears what a console turned off while it made a game left of it.
pub fn sweep(root: &Path) {
    let _ = std::fs::remove_file(root.join(DIR).join(PART));
}

/// The file to hand the core for `cart`: the one of the last time, or made now.
pub fn playable(
    root: &Path,
    cart: &Cart,
    patch: &[u8],
    stop: &AtomicBool,
) -> Result<PathBuf, Refusal> {
    let dir = root.join(DIR);
    let ext = cart.rom.extension().and_then(|e| e.to_str()).unwrap_or("rom");
    let game = dir.join(format!("{}.{ext}", cart.stem));
    let unread = |e: io::Error| {
        eprintln!("slot: patch: {}: {e}", cart.rom.display());
        Unreadable
    };
    let mut rom = Window::open(&cart.rom, stop).map_err(unread)?;
    let looks = looked_at(&mut rom)?;
    let stamp = stamp(cart, looks, patch).map_err(unread)?;
    let kept = std::fs::read_to_string(dir.join(STAMP)).ok();
    if kept.is_some() && kept == stamped(&stamp, &game) {
        return Ok(game);
    }
    whole(&rom, patch)?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(unwritten)?;
    let part = dir.join(PART);
    let made = make(cart.platform, &mut rom, patch, &part, &dir)
        .and_then(|()| keep(&part, &game, &stamp, &dir).map_err(unwritten));
    if let Err(why) = made {
        // What was written of it would hold the card's room for nothing.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(why);
    }
    Ok(game)
}
