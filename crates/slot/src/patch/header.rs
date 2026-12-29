//! What a ROM says of itself: the one thing an IPS patch, which carries no sum, can be checked
//! against. A patch made for another version writes where it should not, often there.

use slot_store::Platform;

/// The bytes a copier wrote before a Super Nintendo ROM.
const COPIER: usize = 512;

fn copier(platform: Platform, rom: &[u8]) -> usize {
    match platform == Platform::Snes && rom.len() > COPIER && rom.len() % 0x2000 == COPIER {
        true => COPIER,
        false => 0,
    }
}

/// `rom` without the header a copier wrote before it, if it has one.
pub fn without_copier(platform: Platform, rom: &[u8]) -> Option<&[u8]> {
    match copier(platform, rom) {
        0 => None,
        skip => rom.get(skip..),
    }
}

/// Whether the header of `rom`, read `skip` bytes in, is a good one. `None` for a console that
/// has none, or none that can be checked.
fn good(platform: Platform, rom: &[u8], skip: usize) -> Option<bool> {
    let holds = |at: usize, bytes: &[u8]| rom.get(at..at + bytes.len()) == Some(bytes);
    let sums = |from: usize, sum_at: usize, start: u8, each: u8| {
        let sum = rom.get(from..sum_at).map(|bytes| {
            let less = |sum: u8, byte: &u8| sum.wrapping_sub(*byte).wrapping_sub(each);
            bytes.iter().fold(start, less)
        });
        sum.is_some() && sum == rom.get(sum_at).copied()
    };
    Some(match platform.hardware() {
        Platform::Gba => sums(0xa0, 0xbd, 0u8.wrapping_sub(0x19), 0),
        Platform::Gb | Platform::Gbc => sums(0x134, 0x14d, 0, 1),
        Platform::Nes => holds(0, b"NES\x1a"),
        Platform::Md => holds(0x100, b"SEGA") || holds(0x101, b"SEGA"),
        // A sum and its complement, where the three kinds of cartridge have them.
        Platform::Snes => [0x7fdc, 0xffdc, 0x40_ffdc].iter().any(|at| {
            let pair = rom.get(skip + at..skip + at + 4);
            pair.is_some_and(|p| p[0] ^ p[2] == 0xff && p[1] ^ p[3] == 0xff)
        }),
        Platform::NeoGeo => holds(0, b"NEO\x01"),
        // The sum of the logo every cartridge carries.
        #[cfg(feature = "nds")]
        Platform::Nds => holds(0x15c, &[0x56, 0xcf]),
        _ => return None,
    })
}

/// Whether `game`, made of `rom`, still has the good header `rom` had, if it had one.
pub fn kept(platform: Platform, rom: &[u8], game: &[u8]) -> bool {
    let skip = copier(platform, rom);
    good(platform, rom, skip) != Some(true) || good(platform, game, skip) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gba() -> Vec<u8> {
        let mut rom = vec![0; 0x200];
        rom[0xa0..0xac].copy_from_slice(b"POKEMON EMER");
        rom[0xb2] = 0x96;
        let sum = rom[0xa0..0xbd].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        rom[0xbd] = 0u8.wrapping_sub(sum).wrapping_sub(0x19);
        rom
    }

    fn gb() -> Vec<u8> {
        let mut rom = vec![0; 0x200];
        rom[0x134..0x13a].copy_from_slice(b"TETRIS");
        rom[0x14d] = rom[0x134..0x14d].iter().fold(0u8, |s, b| s.wrapping_sub(*b).wrapping_sub(1));
        rom
    }

    fn snes(size: usize, at: usize) -> Vec<u8> {
        let mut rom = vec![0; size];
        rom[at..at + 4].copy_from_slice(&[0xcb, 0xed, 0x34, 0x12]);
        rom
    }

    fn with(at: usize, bytes: &[u8]) -> Vec<u8> {
        let mut rom = vec![0; 0x200];
        rom[at..at + bytes.len()].copy_from_slice(bytes);
        rom
    }

    #[test]
    fn a_header_that_was_good_must_still_be() {
        for (platform, rom, at) in [
            (Platform::Gba, gba(), 0xa1),
            (Platform::Gbav, gba(), 0xbd),
            (Platform::Gb, gb(), 0x135),
            (Platform::Gbc, gb(), 0x14d),
            (Platform::Nes, with(0, b"NES\x1a"), 3),
            (Platform::Md, with(0x100, b"SEGA"), 0x100),
            (Platform::Md, with(0x101, b"SEGA"), 0x104),
            (Platform::NeoGeo, with(0, b"NEO\x01"), 3),
            #[cfg(feature = "nds")]
            (Platform::Nds, with(0x15c, &[0x56, 0xcf]), 0x15d),
            (Platform::Snes, snes(0x8000, 0x7fdc), 0x7fdd),
            (Platform::Snes, snes(0x10000, 0xffdc), 0xffde),
            (Platform::Snes, snes(0x8200, 0x81dc), 0x81dc),
            (Platform::Snes, snes(0x410000, 0x40ffdc), 0x40ffdf),
        ] {
            let mut game = rom.clone();
            game[0x20] ^= 0xff;
            assert!(kept(platform, &rom, &game), "{platform:?} {at:#x}: another byte");
            game.extend([1, 2, 3]);
            assert!(kept(platform, &rom, &game), "{platform:?} {at:#x}: a longer game");
            game[at] ^= 0x11;
            assert!(!kept(platform, &rom, &game), "{platform:?} {at:#x}: lost");
            assert!(!kept(platform, &rom, &rom[..2]), "{platform:?} {at:#x}: cut");
            // Not good to begin with: nothing to lose.
            assert!(kept(platform, &game, &rom[..2]), "{platform:?} {at:#x}: never had one");
        }
    }

    #[test]
    fn a_console_whose_header_is_not_looked_at_takes_any_game() {
        for platform in [Platform::Sms, Platform::Gg] {
            assert!(kept(platform, &with(0, b"NES\x1a"), &[0]), "{platform:?}");
        }
    }

    #[test]
    fn only_a_copiers_header_is_taken_off() {
        let rom = [vec![9; 512], vec![1; 0x8000]].concat();
        assert_eq!(without_copier(Platform::Snes, &rom), Some(&rom[512..]));
        assert_eq!(without_copier(Platform::Snes, &rom[512..]), None);
        assert_eq!(without_copier(Platform::Snes, &rom[..512]), None);
        assert_eq!(without_copier(Platform::Snes, &[]), None);
        assert_eq!(without_copier(Platform::Md, &rom), None);
    }
}
