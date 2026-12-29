//! What a patch is applied to, and what it makes: in memory for a cartridge, on the card for a
//! game too heavy for it ([`super::on_card`]). The formats are read once, for both.

use super::bps::{Refusal, MAX_GAME};
use Refusal::{Damaged, TooBig};

/// The original, read a piece at a time.
pub trait Original {
    fn size(&self) -> usize;
    /// Its CRC-32.
    fn sum(&mut self) -> Result<u32, Refusal>;
    /// Some of what is at `at`, before the end: `most` bytes at most, one at least.
    fn piece(&mut self, at: usize, most: usize) -> Result<&[u8], Refusal>;
}

/// The game being made, written from its start to its end.
pub trait Made {
    /// The most an original or a game may weigh there.
    const MOST: usize;
    /// Called once, before anything is written, with a size within [`Self::MOST`].
    fn reserve(&mut self, size: usize) -> Result<(), Refusal>;
    fn size(&self) -> usize;
    fn push(&mut self, bytes: &[u8]) -> Result<(), Refusal>;
    /// Writes again `len` bytes of itself, from `from`, which is written. They may run into
    /// what this writes: whatever is there repeats.
    fn repeat(&mut self, from: usize, len: usize) -> Result<(), Refusal>;
    /// The CRC-32 of what is written.
    fn sum(&mut self) -> u32;
}

impl Original for &[u8] {
    fn size(&self) -> usize {
        self.len()
    }

    fn sum(&mut self) -> Result<u32, Refusal> {
        Ok(crc32fast::hash(self))
    }

    fn piece(&mut self, at: usize, most: usize) -> Result<&[u8], Refusal> {
        let left = self.get(at..).ok_or(Damaged)?;
        Ok(&left[..left.len().min(most)])
    }
}

impl Made for Vec<u8> {
    const MOST: usize = MAX_GAME;

    fn reserve(&mut self, size: usize) -> Result<(), Refusal> {
        self.try_reserve_exact(size).map_err(|_| TooBig)
    }

    fn size(&self) -> usize {
        self.len()
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.extend_from_slice(bytes);
        Ok(())
    }

    fn repeat(&mut self, from: usize, len: usize) -> Result<(), Refusal> {
        let mut left = len;
        while left > 0 {
            let step = left.min(self.len() - from);
            self.extend_from_within(from..from + step);
            left -= step;
        }
        Ok(())
    }

    fn sum(&mut self) -> u32 {
        crc32fast::hash(self)
    }
}

/// Writes the `len` bytes `rom` has at `at`.
pub fn copy(
    rom: &mut impl Original,
    at: usize,
    len: usize,
    out: &mut impl Made,
) -> Result<(), Refusal> {
    let end = at.checked_add(len).filter(|end| *end <= rom.size());
    let (mut at, end) = (at, end.ok_or(Damaged)?);
    while at < end {
        let piece = rom.piece(at, end - at)?;
        out.push(piece)?;
        at += piece.len();
    }
    Ok(())
}

/// Writes the original from where the game stands up to `end`, and zeros past the original.
pub fn copy_up_to(
    rom: &mut impl Original,
    end: usize,
    out: &mut impl Made,
) -> Result<(), Refusal> {
    let at = out.size();
    let kept = end.min(rom.size());
    if at < kept {
        copy(rom, at, kept - at, out)?;
    }
    while out.size() < end {
        let zeros = [0; 4096];
        out.push(&zeros[..zeros.len().min(end - out.size())])?;
    }
    Ok(())
}
