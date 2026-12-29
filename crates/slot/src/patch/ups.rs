//! Reading a UPS patch, as [`super::bps`] reads a BPS one: a pure function, nothing believed
//! before it is checked. The patch says where the two games differ, byte by byte, with the sums
//! of both.

use super::bps::{
    summed, Reader,
    Refusal::{self, Damaged, OtherVersion, TooBig},
};
use super::stream::{copy_up_to, Made, Original};

const MAGIC: &[u8] = b"UPS1";

/// Whether `patch` is whole and changes something, whatever game it is for.
pub fn changes(patch: &[u8]) -> bool {
    let blocks = || {
        let (all, own_sum) = summed(patch)?;
        if crc32fast::hash(all) != own_sum {
            return Err(Damaged);
        }
        let (body, _) = summed(summed(all)?.0)?;
        let mut patch = Reader(body.strip_prefix(MAGIC).ok_or(Damaged)?);
        patch.number()?;
        patch.number()?;
        Ok(!patch.0.is_empty())
    };
    blocks().unwrap_or(false)
}

/// Whether `patch` is all there, even one that changes nothing.
pub fn is_whole(patch: &[u8]) -> bool {
    patch.starts_with(MAGIC)
        && summed(patch).is_ok_and(|(body, own_sum)| crc32fast::hash(body) == own_sum)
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
    // The shorter game is read as ending in zeros: changes may be told up to the end of the
    // longer one, and are for nothing past the end of the game made.
    let end = rom.size().max(target);
    let mut at = 0usize;
    // Every turn reads a byte of the patch at least: the loops end.
    while !patch.0.is_empty() {
        at = at.checked_add(patch.length()?).ok_or(Damaged)?;
        loop {
            let change = patch.take(1)?[0];
            // The zero that closes the changes may stand just past the end.
            if at > end || at == end && change != 0 {
                return Err(Damaged);
            }
            if change != 0 && at < target {
                copy_up_to(rom, at, out)?;
                let was = match at < rom.size() {
                    true => rom.piece(at, 1)?[0],
                    false => 0,
                };
                out.push(&[was ^ change])?;
            }
            at += 1;
            if change == 0 {
                break;
            }
        }
    }
    copy_up_to(rom, target, out)?;
    match out.sum() == target_sum {
        true => Ok(()),
        false => Err(Damaged),
    }
}

#[cfg(test)]
mod tests {
    use super::super::bps::MAX_GAME;
    use super::*;

    fn number(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while value > 0x7f {
            out.push((value & 0x7f) as u8);
            value = (value >> 7) - 1;
        }
        out.push(value as u8 | 0x80);
        out
    }

    /// A patch whose own sum is right, whatever else it says.
    fn sealed(source: u64, target: u64, blocks: &[u8], sums: [u32; 2]) -> Vec<u8> {
        let mut out = [MAGIC, &number(source), &number(target), blocks].concat();
        for sum in sums {
            out.extend(sum.to_le_bytes());
        }
        let own = crc32fast::hash(&out);
        out.extend(own.to_le_bytes());
        out
    }

    /// The patch the format's own tools write: the shorter file is read as ending in zeros.
    fn patch(rom: &[u8], game: &[u8]) -> Vec<u8> {
        let end = rom.len().max(game.len());
        let byte = |of: &[u8], at: usize| of.get(at).copied().unwrap_or(0);
        let change = |at: usize| byte(rom, at) ^ byte(game, at);
        let (mut blocks, mut at, mut last) = (Vec::new(), 0, 0);
        while at < end {
            if change(at) == 0 {
                at += 1;
                continue;
            }
            blocks.extend(number((at - last) as u64));
            while at < end && change(at) != 0 {
                blocks.push(change(at));
                at += 1;
            }
            blocks.push(0);
            at += 1;
            last = at;
        }
        let sums = [crc32fast::hash(rom), crc32fast::hash(game)];
        sealed(rom.len() as u64, game.len() as u64, &blocks, sums)
    }

    const ROM: &[u8] = b"ABCDEFGH";
    const GAME: &[u8] = b"AxyDEFGz and more";

    #[test]
    fn a_game_comes_out_longer_shorter_or_the_same_size() {
        for game in [GAME, b"ABxDEFGH", b"AxC", b"ABCDEFGH\0\0\0", b"zBCDEFGz"] {
            assert_eq!(apply(ROM, &patch(ROM, game)), Ok(game.to_vec()), "{game:?}");
        }
    }

    #[test]
    fn another_version_of_the_game_is_told_from_a_damaged_patch() {
        let patch = patch(ROM, GAME);
        for rom in [&b"ABCDEFGh"[..], b"ABCDEFG", b"", GAME] {
            assert_eq!(apply(rom, &patch), Err(OtherVersion), "{rom:?}");
        }
    }

    #[test]
    fn a_patch_cut_or_changed_anywhere_is_damaged() {
        let patch = patch(ROM, GAME);
        for end in 0..patch.len() {
            assert_eq!(apply(ROM, &patch[..end]), Err(Damaged), "cut at {end}");
        }
        assert_eq!(apply(ROM, &[&patch[..], b"\0"].concat()), Err(Damaged));
        for at in 0..patch.len() {
            for flip in [0x01, 0x80, 0xff] {
                let mut bad = patch.clone();
                bad[at] ^= flip;
                assert_eq!(apply(ROM, &bad), Err(Damaged), "byte {at} ^ {flip:#x}");
            }
        }
    }

    /// The same changes with the patch's own sum made right again.
    #[test]
    fn a_wrong_patch_that_sums_right_never_makes_another_game() {
        let patch = patch(ROM, GAME);
        let body = patch.len() - 4;
        for at in 0..body {
            for byte in 0..=255 {
                let mut bad = patch[..body].to_vec();
                bad[at] = byte;
                let own = crc32fast::hash(&bad);
                bad.extend(own.to_le_bytes());
                if let Ok(made) = apply(ROM, &bad) {
                    assert_eq!(made, GAME, "byte {at} = {byte:#x}");
                }
            }
        }
    }

    #[test]
    fn blocks_out_of_bounds_are_damaged() {
        let sums = [crc32fast::hash(ROM), crc32fast::hash(ROM)];
        let refused = |blocks: Vec<u8>| {
            assert_eq!(apply(ROM, &sealed(8, 8, &blocks, sums)), Err(Damaged), "{blocks:?}");
        };
        refused([number(8), vec![1, 0]].concat());
        refused([number(7), vec![1, 1, 0]].concat());
        refused([number(9), vec![0]].concat());
        refused([number(u64::MAX), vec![1, 0]].concat());
        refused([number(1), vec![0], number(u64::MAX - 1), vec![1, 0]].concat());
        // A block that never ends, and a number that never does.
        refused([number(0), vec![1]].concat());
        refused(vec![0x00; 40]);
    }

    #[test]
    fn a_size_past_the_bound_is_too_big_and_an_empty_game_damaged() {
        let sums = [crc32fast::hash(ROM), 0];
        for target in [MAX_GAME as u64 + 1, u64::MAX >> 1] {
            assert_eq!(apply(ROM, &sealed(8, target, &[], sums)), Err(TooBig), "{target}");
        }
        assert_eq!(apply(ROM, &patch(ROM, b"")), Err(Damaged));
        assert_eq!(apply(ROM, b""), Err(Damaged));
    }
}
