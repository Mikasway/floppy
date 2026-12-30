//! Nintendo DS cartridge identification used by rcheevos 12.5.0 (hash_rom.c).
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::md5;

const HEADER: usize = 512;
const BANNER: usize = 0xa00;
const MAX_CODE: u64 = 16 * 1024 * 1024;
const MAX_CART: u64 = 512 * 1024 * 1024 + HEADER as u64;

pub(crate) fn hash(path: &Path) -> Result<String, String> {
    crate::disc::regular(path)?;
    if slot_store::archive::is_zip(path) {
        identify(|off, bytes| {
            slot_store::archive::with_rom(path, |rom, len, _| {
                if len > MAX_CART {
                    return Err(io::Error::other("Unsupported DS cartridge size"));
                }
                if off >= len {
                    return Ok(0);
                }
                if io::copy(&mut rom.take(off), &mut io::sink())? != off {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                fill(rom, bytes)
            })
        })
    } else {
        let mut file = File::open(path).map_err(|_| "Cannot open DS cartridge")?;
        identify(|off, bytes| {
            file.seek(SeekFrom::Start(off))?;
            fill(&mut file, bytes)
        })
    }
}

fn fill(reader: &mut dyn Read, bytes: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < bytes.len() {
        let count = reader.read(&mut bytes[filled..])?;
        if count == 0 {
            break;
        }
        filled += count;
    }
    Ok(filled)
}

fn identify(mut at: impl FnMut(u64, &mut [u8]) -> io::Result<usize>) -> Result<String, String> {
    let mut read = |off, bytes: &mut [u8]| at(off, bytes).map_err(|_| "Cannot read DS cartridge");
    let mut header = [0; HEADER];
    if read(0, &mut header)? != HEADER {
        return Err("Truncated DS header".into());
    }
    let base = if header[..4] == [0x2e, 0, 0, 0xea] && header[0xb0..0xb4] == [0x44, 0x46, 0x96, 0] {
        if read(HEADER as u64, &mut header)? != HEADER {
            return Err("Truncated DS header".into());
        }
        HEADER as u64
    } else {
        0
    };
    let get = |a| u64::from(u32::from_le_bytes(header[a..a + 4].try_into().unwrap()));
    let code = [(get(0x20), get(0x2c)), (get(0x30), get(0x3c))];
    if code[0].1 + code[1].1 > MAX_CODE {
        return Err("Invalid DS code size".into());
    }

    let mut digest = md5::Context::new();
    digest.consume(&header[..0x160]);
    let mut buffer = vec![0; code[0].1.max(code[1].1) as usize];
    for (offset, size) in code {
        let bytes = &mut buffer[..size as usize];
        if read(base + offset, bytes)? != bytes.len() {
            return Err("Truncated DS code".into());
        }
        digest.consume(bytes);
    }
    // A homebrew cartridge may end partway through its banner. rcheevos pads it with zeros.
    let mut banner = [0; BANNER];
    read(base + get(0x68), &mut banner)?;
    digest.consume(&banner);
    Ok(format!("{:x}", digest.compute()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_the_selected_blocks_with_a_zero_padded_banner() {
        let mut rom = vec![0; 0x600];
        for (field, value) in [
            (0x20, 0x200u32),
            (0x2c, 3),
            (0x30, 0x400),
            (0x3c, 2),
            (0x68, 0x5ff),
        ] {
            rom[field..field + 4].copy_from_slice(&value.to_le_bytes());
        }
        rom[0x200..0x203].copy_from_slice(b"ARM");
        rom[0x400..0x402].copy_from_slice(b"7!");
        rom[0x5ff] = 9;
        let mut expected = rom[..0x160].to_vec();
        expected.extend(b"ARM7!\x09");
        expected.resize(0x160 + 5 + BANNER, 0);
        let expected = crate::md5_hex(&expected);
        let tmp = tempfile::tempdir().unwrap();
        let cart = tmp.path().join("game.nds");
        std::fs::write(&cart, &rom).unwrap();
        assert_eq!(hash(&cart).unwrap(), expected);

        let mut wrapped = vec![0; HEADER];
        wrapped[..4].copy_from_slice(&[0x2e, 0, 0, 0xea]);
        wrapped[0xb0..0xb4].copy_from_slice(&[0x44, 0x46, 0x96, 0]);
        wrapped.extend(&rom);
        std::fs::write(&cart, &wrapped).unwrap();
        assert_eq!(hash(&cart).unwrap(), expected);

        std::fs::write(&cart, &rom[..0x401]).unwrap();
        assert!(hash(&cart).is_err());
    }
}
