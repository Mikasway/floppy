//! Reading an IPS patch: a pure function from the original's bytes and the patch's to the game
//! they make. The format carries no sum: nothing tells the version it was made for, nor a byte
//! changed on the way. What can be seen is refused; the rest is for [`super::header`].

use super::bps::{
    Reader,
    Refusal::{self, Damaged, OtherVersion, TooBig},
    MAX_GAME,
};

const MAGIC: &[u8] = b"PATCH";
const END: &[u8] = b"EOF";
/// The most a patch may write in all: eight of its bytes can write 65,535, at one place.
const MOST_WRITTEN: usize = 4 * MAX_GAME;

pub(super) enum Fill<'a> {
    Bytes(&'a [u8]),
    Run(usize, u8),
}

impl Fill<'_> {
    pub(super) fn len(&self) -> usize {
        match self {
            Fill::Bytes(bytes) => bytes.len(),
            Fill::Run(len, _) => *len,
        }
    }
}

/// A number of a few bytes, the first the highest.
fn number(bytes: &[u8]) -> usize {
    bytes.iter().fold(0, |n, byte| n << 8 | usize::from(*byte))
}

/// The records of `patch` in order, each with its place, and the size it cuts the game to.
pub(super) fn read<'a>(
    patch: &'a [u8],
    mut each: impl FnMut(usize, Fill<'a>) -> Result<(), Refusal>,
) -> Result<Option<usize>, Refusal> {
    let mut patch = Reader(patch.strip_prefix(MAGIC).ok_or(Damaged)?);
    loop {
        let place = patch.take(3)?;
        if place == END {
            return match patch.0.len() {
                0 => Ok(None),
                3 => Ok(Some(number(patch.0))),
                _ => Err(Damaged),
            };
        }
        let fill = match number(patch.take(2)?) {
            0 => Fill::Run(number(patch.take(2)?), patch.take(1)?[0]),
            len => Fill::Bytes(patch.take(len)?),
        };
        if fill.len() == 0 {
            return Err(Damaged);
        }
        each(number(place), fill)?;
    }
}

/// The size `patch`, read whole, makes a game of `size`, before the cut it then says, if any.
/// A place and a length are 5 bytes: the game can not pass 17 MB, or its original.
pub(super) fn measured(size: usize, patch: &[u8]) -> Result<(usize, Option<usize>), Refusal> {
    let (mut size, mut written) = (size, 0usize);
    let cut = read(patch, |at, fill| {
        size = size.max(at + fill.len());
        written += fill.len();
        match written > MOST_WRITTEN {
            true => Err(TooBig),
            false => Ok(()),
        }
    })?;
    Ok((size, cut))
}

/// The game `patch` makes of `rom`.
pub fn apply(rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, Refusal> {
    if rom.len() > MAX_GAME {
        return Err(TooBig);
    }
    // Read whole before anything is written.
    let (size, cut) = measured(rom.len(), patch)?;
    let mut out = Vec::new();
    out.try_reserve_exact(size).map_err(|_| TooBig)?;
    out.extend_from_slice(rom);
    out.resize(size, 0);
    read(patch, |at, fill| {
        let place = out.get_mut(at..at + fill.len()).ok_or(Damaged)?;
        match fill {
            Fill::Bytes(bytes) => place.copy_from_slice(bytes),
            Fill::Run(_, byte) => place.fill(byte),
        }
        Ok(())
    })?;
    out.truncate(cut.unwrap_or(size));
    match out.is_empty() {
        true => Err(Damaged),
        // Made already, or not for this game.
        false if out == rom => Err(OtherVersion),
        false => Ok(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: u32) -> [u8; 3] {
        let [_, a, b, c] = offset.to_be_bytes();
        [a, b, c]
    }

    fn bytes(offset: u32, data: &[u8]) -> Vec<u8> {
        [&at(offset)[..], &(data.len() as u16).to_be_bytes(), data].concat()
    }

    fn run(offset: u32, len: u16, byte: u8) -> Vec<u8> {
        [&at(offset)[..], &[0, 0], &len.to_be_bytes(), &[byte]].concat()
    }

    fn patch(records: &[Vec<u8>], after: &[u8]) -> Vec<u8> {
        [b"PATCH", &records.concat()[..], b"EOF", after].concat()
    }

    const ROM: &[u8] = b"ABCDEFGH";

    #[test]
    fn records_and_runs_are_written_in_their_order() {
        let made = patch(&[bytes(1, b"xy"), run(4, 3, b'z'), bytes(5, b"!")], b"");
        assert_eq!(apply(ROM, &made), Ok(b"AxyDz!zH".to_vec()));
    }

    #[test]
    fn a_game_can_grow_and_the_gap_is_zeros() {
        let made = patch(&[bytes(10, b"end")], b"");
        assert_eq!(apply(ROM, &made), Ok(b"ABCDEFGH\0\0end".to_vec()));
        let made = patch(&[run(7, 4, b'z')], b"");
        assert_eq!(apply(ROM, &made), Ok(b"ABCDEFGzzzz".to_vec()));
    }

    #[test]
    fn three_bytes_after_the_end_cut_the_game() {
        let made = patch(&[bytes(0, b"x")], &at(3));
        assert_eq!(apply(ROM, &made), Ok(b"xBC".to_vec()));
        // Past the end of the game, there is nothing to cut.
        let made = patch(&[bytes(0, b"x")], &at(300));
        assert_eq!(apply(ROM, &made), Ok(b"xBCDEFGH".to_vec()));
        assert_eq!(apply(ROM, &patch(&[bytes(0, b"x")], &at(0))), Err(Damaged));
    }

    #[test]
    fn a_patch_cut_anywhere_or_with_a_rest_is_damaged() {
        let made = patch(&[bytes(1, b"xy"), run(4, 3, b'z')], b"");
        for end in 0..made.len() {
            assert_eq!(apply(ROM, &made[..end]), Err(Damaged), "cut at {end}");
        }
        for rest in [1, 2, 4, 20] {
            let long = [&made[..], &vec![1; rest]].concat();
            assert_eq!(apply(ROM, &long), Err(Damaged), "{rest} more");
        }
        let mut other = made.clone();
        other[0] = b'p';
        assert_eq!(apply(ROM, &other), Err(Damaged));
        assert_eq!(apply(ROM, &patch(&[run(0, 0, 1)], b"")), Err(Damaged));
    }

    /// Nothing in the format tells a changed byte: it must still stay within bounds.
    #[test]
    fn a_patch_with_any_byte_changed_stays_in_bounds() {
        let made = patch(&[bytes(1, b"xy"), run(4, 3, b'z')], &at(7));
        for at in 0..made.len() {
            for byte in 0..=255 {
                let mut bad = made.clone();
                bad[at] = byte;
                if let Ok(game) = apply(ROM, &bad) {
                    assert!(game.len() <= 0xff_ffff + 0xffff, "byte {at} = {byte:#x}");
                }
            }
        }
    }

    #[test]
    fn the_furthest_record_is_written() {
        let made = patch(&[run(0xff_ffff, 0xffff, 7)], b"");
        let game = apply(ROM, &made).unwrap();
        assert_eq!(game.len(), 0xff_ffff + 0xffff);
        assert_eq!((game[8], game[0xff_fffe], game[0xff_ffff], game.last()), (0, 0, 7, Some(&7)));
    }

    /// A game the patch leaves as it was is not the one it was made for.
    #[test]
    fn a_patch_that_changes_nothing_is_for_another_version() {
        for records in [vec![], vec![bytes(0, b"AB")]] {
            assert_eq!(apply(ROM, &patch(&records, b"")), Err(OtherVersion));
        }
    }

    /// Eight bytes write 65,535 at one place: a small patch could keep the console busy for hours.
    #[test]
    fn a_patch_that_writes_without_end_is_too_big_before_it_starts() {
        let records = vec![run(0, 0xffff, 1); MOST_WRITTEN / 0xffff + 1];
        let began = std::time::Instant::now();
        assert_eq!(apply(ROM, &patch(&records, b"")), Err(TooBig));
        assert!(began.elapsed().as_millis() < 500, "{:?}", began.elapsed());
    }
}
