use std::io::ErrorKind;
use std::path::Path;

use crate::{archive, plain_file, Cart, Platform};

const SRAM: usize = 0x8000;
const RTC_TRAILER: usize = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Layout {
    RedBlueYellow,
    GoldSilver,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartyMember {
    pub name: Option<String>,
    pub level: Option<u8>,
    pub species: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoxSave {
    pub members: Vec<PartyMember>,
    pub badges: u32,
    pub badges_total: u32,
    pub played_seconds: u32,
}

impl BoxSave {
    pub fn read(root: &Path, cart: &Cart) -> Option<Self> {
        if !matches!(cart.platform, Platform::Gb | Platform::Gbc) {
            return None;
        }
        let mut header = [0; crate::gb::HEADER_LEN];
        archive::read_rom_at(&cart.rom, 0, &mut header).ok()?;
        let layout = layout(&header)?;
        let base = root.join("Saves").join(cart.platform.dir_name());
        let save = base.join(format!("{}.sav", cart.stem));
        let path = match std::fs::symlink_metadata(&save) {
            Ok(_) => save,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                base.join(format!("{}.srm", cart.stem))
            }
            Err(_) => return None,
        };
        if !std::fs::symlink_metadata(&path).ok()?.is_file()
            || !path
                .canonicalize()
                .ok()?
                .starts_with(root.canonicalize().ok()?)
        {
            return None;
        }
        let bytes = plain_file::read(&path, (SRAM + RTC_TRAILER) as u64).ok()?;
        parse(layout, &bytes)
    }

    pub fn from_bytes(header: &[u8], save: &[u8]) -> Option<Self> {
        parse(layout(header)?, save)
    }
}

fn layout(header: &[u8]) -> Option<Layout> {
    let title = header.get(0x134..0x143)?;
    let checksum = header
        .get(0x134..0x14d)?
        .iter()
        .fold(0u8, |sum, &byte| sum.wrapping_sub(byte).wrapping_sub(1));
    if header.get(0x14a) != Some(&1) || header.get(0x14d) != Some(&checksum) {
        return None;
    }
    let end = title.iter().position(|&b| b == 0).unwrap_or(title.len());
    match &title[..end] {
        b"POKEMON RED" | b"POKEMON BLUE" | b"POKEMON YELLOW" => Some(Layout::RedBlueYellow),
        b"POKEMON_GLDAAUE" | b"POKEMON_SLVAAXE" => Some(Layout::GoldSilver),
        _ => None,
    }
}

fn parse(layout: Layout, bytes: &[u8]) -> Option<BoxSave> {
    let save = match (layout, bytes.len()) {
        (_, SRAM) => bytes,
        (Layout::GoldSilver, n) if n == SRAM + RTC_TRAILER => &bytes[..SRAM],
        _ => return None,
    };
    let (party, record_len, level_at, num_badges, badges_total, hours, minutes, seconds, box_at) =
        match layout {
            Layout::RedBlueYellow => {
                let sum = save[0x2598..0x3523]
                    .iter()
                    .copied()
                    .fold(0u8, u8::wrapping_add);
                if !sum != save[0x3523] {
                    return None;
                }
                (
                    0x2f2c,
                    44,
                    33,
                    save[0x2602].count_ones(),
                    8,
                    u16::from(save[0x2ced]),
                    save[0x2cef],
                    save[0x2cf0],
                    0x30c0,
                )
            }
            Layout::GoldSilver => {
                let sum = save[0x2009..0x2d69]
                    .iter()
                    .map(|&b| u16::from(b))
                    .fold(0u16, u16::wrapping_add);
                if sum != u16::from_le_bytes([save[0x2d69], save[0x2d6a]]) {
                    return None;
                }
                let badges = (save[0x23e4] as u16 | ((save[0x23e5] as u16) << 8)).count_ones();
                let hours = u16::from_be_bytes([save[0x2053], save[0x2054]]);
                (
                    0x288a,
                    48,
                    31,
                    badges,
                    16,
                    hours,
                    save[0x2055],
                    save[0x2056],
                    0x2d6c,
                )
            }
        };
    if minutes >= 60 || seconds >= 60 || list_size(save, box_at, 20).is_none() {
        return None;
    }
    let count = list_size(save, party, 6)?;
    let nicknames = party + 8 + 6 * (record_len + 11);
    let mut members = Vec::with_capacity(count);
    for index in 0..count {
        let species = save[party + 1 + index];
        let record = party + 8 + index * record_len;
        let egg = layout == Layout::GoldSilver && species == 0xfd;
        let level = save[record + level_at];
        let known_species = match layout {
            Layout::RedBlueYellow => (1..=190).contains(&species),
            Layout::GoldSilver => (1..=251).contains(&species),
        };
        if !egg && (!known_species || species != save[record] || !(1..=100).contains(&level)) {
            return None;
        }
        let name_at = nicknames + index * 11;
        members.push(PartyMember {
            name: nickname(&save[name_at..name_at + 11]),
            level: (!egg).then_some(level),
            species,
        });
    }
    Some(BoxSave {
        members,
        badges: num_badges,
        badges_total,
        played_seconds: u32::from(hours) * 3600 + u32::from(minutes) * 60 + u32::from(seconds),
    })
}

fn list_size(save: &[u8], at: usize, cap: usize) -> Option<usize> {
    let count = usize::from(save[at]);
    (count <= cap && save[at + count + 1] == 0xff).then_some(count)
}

fn nickname(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0x50)?;
    let name: Option<String> = bytes[..end]
        .iter()
        .map(|&b| match b {
            0x7f => Some(' '),
            0x80..=0x99 => Some(char::from(b'A' + b - 0x80)),
            0xa0..=0xb9 => Some(char::from(b'a' + (b - 0xa0))),
            0xf6..=0xff => Some(char::from(b'0' + (b - 0xf6))),
            _ => None,
        })
        .collect();
    name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}
