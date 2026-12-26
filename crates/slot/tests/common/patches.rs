//! Patches made by the tests: none is anyone's work.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

fn number(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while value > 0x7f {
        out.push((value & 0x7f) as u8);
        value = (value >> 7) - 1;
    }
    out.push(value as u8 | 0x80);
    out
}

fn sealed(rom: &[u8], size: usize, commands: &[u8], game_sum: u32) -> Vec<u8> {
    let head = [&b"BPS1"[..], &number(rom.len()), &number(size), &number(0)].concat();
    let mut out = [&head[..], commands].concat();
    out.extend(crc32fast::hash(rom).to_le_bytes());
    out.extend(game_sum.to_le_bytes());
    let own = crc32fast::hash(&out);
    out.extend(own.to_le_bytes());
    out
}

/// A BPS patch that makes `game` of `rom`: `written` bytes of its own, the rest the original's.
pub fn bps_keeping(rom: &[u8], game: &[u8], written: usize) -> Vec<u8> {
    let mut commands = [&number(((written - 1) << 2) | 1)[..], &game[..written]].concat();
    if game.len() > written {
        commands.extend(number((game.len() - written - 1) << 2));
    }
    sealed(rom, game.len(), &commands, crc32fast::hash(game))
}

/// A BPS patch that makes `game` of `rom`, whatever they are.
pub fn bps(rom: &[u8], game: &[u8]) -> Vec<u8> {
    bps_keeping(rom, game, game.len())
}

/// A patch for `rom` that says its game weighs `size`, and holds nothing.
pub fn saying(rom: &[u8], size: usize) -> Vec<u8> {
    sealed(rom, size, &[], 0)
}

pub fn put(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

/// The GBA game `stem` patched by "FR v1": the name of its cartridge.
pub fn patch_gba(root: &Path, stem: &str) -> String {
    let rom = std::fs::read(root.join(format!("Games/GBA/{stem}.gba"))).unwrap();
    let game = [&rom[..], b"traduit"].concat();
    put(root, &format!("Patches/GBA/{stem}/FR v1.bps"), &bps(&rom, &game));
    format!("{stem} [FR v1]")
}

/// A UPS patch that makes `game` of `rom`: the shorter one is read as ending in zeros.
pub fn ups(rom: &[u8], game: &[u8]) -> Vec<u8> {
    let end = rom.len().max(game.len());
    let byte = |of: &[u8], at: usize| of.get(at).copied().unwrap_or(0);
    let mut out = [&b"UPS1"[..], &number(rom.len()), &number(game.len())].concat();
    let (mut at, mut last) = (0, 0);
    while at < end {
        if byte(rom, at) == byte(game, at) {
            at += 1;
            continue;
        }
        out.extend(number(at - last));
        while at < end && byte(rom, at) != byte(game, at) {
            out.push(byte(rom, at) ^ byte(game, at));
            at += 1;
        }
        out.push(0);
        at += 1;
        last = at;
    }
    for sum in [crc32fast::hash(rom), crc32fast::hash(game)] {
        out.extend(sum.to_le_bytes());
    }
    let own = crc32fast::hash(&out);
    out.extend(own.to_le_bytes());
    out
}

/// An IPS patch that writes `bytes` at `offset`, and leaves a game of `size`, if it says one.
pub fn ips(offset: u32, bytes: &[u8], size: Option<u32>) -> Vec<u8> {
    let short = |n: u32| n.to_be_bytes()[1..].to_vec();
    let mut out = b"PATCH".to_vec();
    for (i, part) in bytes.chunks(0x8000).enumerate() {
        out.extend(short(offset + 0x8000 * i as u32));
        out.extend((part.len() as u16).to_be_bytes());
        out.extend(part);
    }
    out.extend(b"EOF");
    out.extend(size.map(short).unwrap_or_default());
    out
}

/// A Super Nintendo ROM whose header sums right.
pub fn snes_rom() -> Vec<u8> {
    let mut rom: Vec<u8> = (0..0x8000u32).map(|i| (i * 7) as u8).collect();
    rom[0x7fdc..0x7fe0].copy_from_slice(&[0xcb, 0xed, 0x34, 0x12]);
    rom
}
