//! Reading a BPS patch: a pure function from the original's bytes and the patch's to the game
//! they make. The patch comes from anywhere: nothing it says is believed before it is checked,
//! and nothing is allocated past [`MAX_GAME`].

use super::stream::{copy, Made, Original};

/// The most an original or the game made of it may weigh in memory: twice the biggest GBA cartridge.
pub const MAX_GAME: usize = 64 * 1024 * 1024;

const MAGIC: &[u8] = b"BPS1";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Not a patch, or not the one its author made.
    Damaged,
    /// Sound, but made for other bytes than this original's.
    OtherVersion,
    /// The original or the game made is past the bound, or the memory is not there.
    TooBig,
    /// The original stopped being read half way.
    Unreadable,
    /// The card has no room for the game made.
    CardFull,
    /// The card does not take the game made.
    CardLocked,
    /// The player took the cartridge out before the game was made.
    Stopped,
}

use Refusal::{Damaged, OtherVersion, TooBig};

/// The commands of a patch, read in order and never past their end.
pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn take(&mut self, len: usize) -> Result<&'a [u8], Refusal> {
        let (taken, rest) = self.0.split_at_checked(len).ok_or(Damaged)?;
        self.0 = rest;
        Ok(taken)
    }

    /// A number of any length, seven bits a byte, the last one marked.
    pub(super) fn number(&mut self) -> Result<u64, Refusal> {
        let (mut value, mut unit) = (0u64, 1u64);
        loop {
            let byte = self.take(1)?[0];
            let part = u64::from(byte & 0x7f).checked_mul(unit).ok_or(Damaged)?;
            value = value.checked_add(part).ok_or(Damaged)?;
            if byte & 0x80 != 0 {
                return Ok(value);
            }
            unit = unit.checked_mul(0x80).ok_or(Damaged)?;
            value = value.checked_add(unit).ok_or(Damaged)?;
        }
    }

    pub(super) fn length(&mut self) -> Result<usize, Refusal> {
        usize::try_from(self.number()?).map_err(|_| Damaged)
    }

    /// `at` moved by the signed distance that comes next.
    fn moved(&mut self, at: usize) -> Result<usize, Refusal> {
        let number = self.number()?;
        let by = usize::try_from(number >> 1).map_err(|_| Damaged)?;
        match number & 1 {
            0 => at.checked_add(by),
            _ => at.checked_sub(by),
        }
        .ok_or(Damaged)
    }
}

/// `bytes` before a CRC-32 kept at their end, and that sum.
pub(super) fn summed(bytes: &[u8]) -> Result<(&[u8], u32), Refusal> {
    let (before, sum) = bytes.split_last_chunk().ok_or(Damaged)?;
    Ok((before, u32::from_le_bytes(*sum)))
}

/// The game `patch` makes of `rom`, checked against the sums the patch carries.
pub fn apply(mut rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut out = Vec::new();
    make(&mut rom, patch, &mut out)?;
    Ok(out)
}

/// The same from and to anywhere. What is in `out` is the game only once this is `Ok`.
pub fn make<M: Made>(
    rom: &mut impl Original,
    patch: &[u8],
    out: &mut M,
) -> Result<(), Refusal> {
    if rom.size() > M::MOST {
        return Err(TooBig);
    }
    let (body, own_sum) = summed(patch)?;
    if crc32fast::hash(body) != own_sum {
        return Err(Damaged);
    }
    let (body, target_sum) = summed(body)?;
    let (body, source_sum) = summed(body)?;
    let mut patch = Reader(body.strip_prefix(MAGIC).ok_or(Damaged)?);
    let source = patch.number()?;
    let target = patch.number()?;
    let metadata = patch.length()?;
    patch.take(metadata)?;
    if source != rom.size() as u64 || rom.sum()? != source_sum {
        return Err(OtherVersion);
    }
    if target > M::MOST as u64 {
        return Err(TooBig);
    }
    let target = target as usize;
    if target == 0 {
        return Err(Damaged);
    }
    out.reserve(target)?;
    // Where the last copy from the original, and from the game being made, stopped.
    let (mut in_rom, mut in_out) = (0usize, 0usize);
    // Every command writes a byte at least, and never past `target`: the loop ends.
    while !patch.0.is_empty() {
        let command = patch.number()?;
        let len = usize::try_from(command >> 2).map_err(|_| Damaged)?;
        let len = len.checked_add(1).ok_or(Damaged)?;
        if len > target - out.size() {
            return Err(Damaged);
        }
        match command & 3 {
            0 => copy(rom, out.size(), len, out)?,
            1 => out.push(patch.take(len)?)?,
            2 => {
                let from = patch.moved(in_rom)?;
                copy(rom, from, len, out)?;
                in_rom = from + len;
            }
            _ => {
                let from = patch.moved(in_out)?;
                if from >= out.size() {
                    return Err(Damaged);
                }
                out.repeat(from, len)?;
                in_out = from + len;
            }
        }
    }
    match out.size() == target && out.sum() == target_sum {
        true => Ok(()),
        false => Err(Damaged),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn number(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let low = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(low | 0x80);
                return out;
            }
            out.push(low);
            value -= 1;
        }
    }

    enum Do<'a> {
        SourceRead(u64),
        Write(&'a [u8]),
        SourceCopy(u64, i64),
        TargetCopy(u64, i64),
    }

    fn command(kind: u64, len: u64) -> Vec<u8> {
        number(((len - 1) << 2) | kind)
    }

    fn distance(by: i64) -> Vec<u8> {
        number((by.unsigned_abs() << 1) | u64::from(by < 0))
    }

    /// A patch whose own sum is right, whatever else it says.
    fn sealed(source: u64, target: u64, commands: &[u8], sums: [u32; 2]) -> Vec<u8> {
        let mut out = [MAGIC, &number(source), &number(target), &number(3), b"xml", commands].concat();
        for sum in sums {
            out.extend(sum.to_le_bytes());
        }
        let own = crc32fast::hash(&out);
        out.extend(own.to_le_bytes());
        out
    }

    fn written(script: &[Do]) -> Vec<u8> {
        script
            .iter()
            .flat_map(|step| match step {
                Do::SourceRead(len) => command(0, *len),
                Do::Write(bytes) => [command(1, bytes.len() as u64), bytes.to_vec()].concat(),
                Do::SourceCopy(len, by) => [command(2, *len), distance(*by)].concat(),
                Do::TargetCopy(len, by) => [command(3, *len), distance(*by)].concat(),
            })
            .collect()
    }

    fn patch(rom: &[u8], target: &[u8], script: &[Do]) -> Vec<u8> {
        let sums = [crc32fast::hash(rom), crc32fast::hash(target)];
        sealed(rom.len() as u64, target.len() as u64, &written(script), sums)
    }

    const ROM: &[u8] = b"ABCDEFGH";

    fn sound() -> (Vec<u8>, Vec<u8>) {
        let target = b"ABxyzGHCDxyxyxyxy".to_vec();
        let script = [
            Do::SourceRead(2),
            Do::Write(b"xyz"),
            Do::SourceCopy(2, 6),
            Do::SourceCopy(2, -6),
            Do::TargetCopy(2, 2),
            Do::TargetCopy(6, 5),
        ];
        (patch(ROM, &target, &script), target)
    }

    #[test]
    fn the_four_commands_make_the_game() {
        let (patch, target) = sound();
        assert_eq!(apply(ROM, &patch), Ok(target));
    }

    #[test]
    fn a_game_can_come_out_shorter() {
        let made = patch(ROM, b"CD", &[Do::SourceCopy(2, 2)]);
        assert_eq!(apply(ROM, &made), Ok(b"CD".to_vec()));
    }

    #[test]
    fn a_copy_overlapping_itself_repeats_whatever_its_period() {
        for period in 1..9usize {
            let seed = &b"12345678"[..period];
            let target: Vec<u8> = seed.iter().copied().cycle().take(1000).collect();
            let rest = (1000 - period) as u64;
            let made = patch(ROM, &target, &[Do::Write(seed), Do::TargetCopy(rest, 0)]);
            assert_eq!(apply(ROM, &made), Ok(target), "{period}");
        }
    }

    #[test]
    fn another_version_of_the_game_is_told_from_a_damaged_patch() {
        let (patch, _) = sound();
        assert_eq!(apply(b"ABCDEFGh", &patch), Err(OtherVersion));
        assert_eq!(apply(b"ABCDEFG", &patch), Err(OtherVersion));
        assert_eq!(apply(b"", &patch), Err(OtherVersion));
    }

    #[test]
    fn a_patch_cut_anywhere_is_damaged() {
        let (patch, _) = sound();
        for end in 0..patch.len() {
            assert_eq!(apply(ROM, &patch[..end]), Err(Damaged), "cut at {end}");
        }
        assert_eq!(apply(ROM, &[&patch[..], b"\0"].concat()), Err(Damaged));
    }

    #[test]
    fn a_patch_with_any_byte_changed_is_damaged() {
        let (patch, _) = sound();
        for at in 0..patch.len() {
            for flip in [0x01, 0x80, 0xff] {
                let mut bad = patch.clone();
                bad[at] ^= flip;
                assert_eq!(apply(ROM, &bad), Err(Damaged), "byte {at} ^ {flip:#x}");
            }
        }
    }

    /// The same changes with the patch's own sum made right again: the commands themselves are
    /// what is wrong. Only a change nothing depends on (the metadata) may still make the game.
    #[test]
    fn a_wrong_patch_that_sums_right_never_makes_another_game() {
        let (patch, target) = sound();
        let body = patch.len() - 4;
        for at in 0..body {
            for byte in 0..=255 {
                let mut bad = patch[..body].to_vec();
                bad[at] = byte;
                let own = crc32fast::hash(&bad);
                bad.extend(own.to_le_bytes());
                if let Ok(made) = apply(ROM, &bad) {
                    assert_eq!(made, target, "byte {at} = {byte:#x}");
                }
            }
        }
    }

    #[test]
    fn commands_out_of_bounds_are_damaged() {
        let sums = [crc32fast::hash(ROM), 0];
        let refused = |target: u64, commands: Vec<u8>| {
            assert_eq!(apply(ROM, &sealed(8, target, &commands, sums)), Err(Damaged));
        };
        refused(9, written(&[Do::SourceRead(9)]));
        refused(4, written(&[Do::SourceRead(5)]));
        refused(4, written(&[Do::SourceCopy(4, 5)]));
        refused(4, written(&[Do::SourceCopy(4, -1)]));
        refused(4, written(&[Do::TargetCopy(4, 0)]));
        refused(4, written(&[Do::Write(b"a"), Do::TargetCopy(3, 1)]));
        refused(4, written(&[Do::Write(b"ab")]));
        refused(4, command(1, 4));
        refused(4, command(2, u64::MAX >> 3));
        refused(4, [command(2, 4), number(u64::MAX)].concat());
        // Bytes left over once the game is whole.
        refused(4, written(&[Do::SourceRead(4), Do::SourceRead(4)]));
        // A number that never ends, or is past 64 bits.
        refused(4, vec![0x00; 40]);
        refused(4, [vec![0x7f; 9], vec![0xff]].concat());
        // A metadata length past the patch.
        let mut long = [MAGIC, &number(8), &number(4), &number(u64::MAX)[..], &[0; 8]].concat();
        let own = crc32fast::hash(&long);
        long.extend(own.to_le_bytes());
        assert_eq!(apply(ROM, &long), Err(Damaged));
    }

    #[test]
    fn a_size_past_the_bound_is_too_big() {
        let sums = [crc32fast::hash(ROM), 0];
        for target in [MAX_GAME as u64 + 1, u64::MAX >> 1] {
            let made = sealed(8, target, &written(&[Do::SourceRead(8)]), sums);
            assert_eq!(apply(ROM, &made), Err(TooBig), "{target}");
        }
    }

    #[test]
    fn an_empty_file_or_an_empty_game_is_damaged() {
        assert_eq!(apply(ROM, b""), Err(Damaged));
        assert_eq!(apply(ROM, &patch(ROM, b"", &[])), Err(Damaged));
    }
}
