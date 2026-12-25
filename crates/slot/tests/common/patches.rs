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
