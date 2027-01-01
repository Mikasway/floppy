//! A small PlayStation disc made here: no game's data. The .chd files of `fixtures/` are this
//! same image, packed by the `chd` crate's own writer with the CD codecs of chdman: LZMA, Deflate
//! and FLAC in `made.chd`, Deflate alone in `zlib.chd`, Zstandard alone in `zstd.chd`.

/// Its hash, as rcheevos 12.5.0 itself gives it for the .cue.
pub const HASH: &str = "266a1229f24623fa2687d66327311ec2";
pub const SECTORS: usize = 40;
const EXE_AT: usize = 24;
const EXE_SIZE: usize = 7 * 2048;

fn both(value: u32) -> Vec<u8> {
    [value.to_le_bytes(), value.to_be_bytes()].concat()
}

pub(super) fn record(name: &[u8], sector: u32, size: u32) -> Vec<u8> {
    let mut at = vec![0u8; 33];
    at[2..10].copy_from_slice(&both(sector));
    at[10..18].copy_from_slice(&both(size));
    at[32] = name.len() as u8;
    at.extend(name);
    at.resize(at.len().next_multiple_of(2), 0);
    at[0] = at.len() as u8;
    at
}

/// What the sectors hold, 2048 bytes each.
pub fn cooked() -> Vec<u8> {
    let mut disc = vec![0u8; SECTORS * 2048];
    let mut put = |sector: usize, at: usize, bytes: &[u8]| {
        disc[sector * 2048 + at..][..bytes.len()].copy_from_slice(bytes);
    };
    put(16, 0, b"\x01CD001\x01");
    put(16, 128, &2048u16.to_le_bytes());
    put(16, 156, &record(b"\0", 18, 2 * 2048));
    // The root directory's second sector has the executable.
    let first = [
        record(b"\0", 18, 4096),
        record(b"\x01", 18, 4096),
        record(b"SYSTEM.CNF;1", 22, 64),
    ];
    put(18, 0, &first.concat());
    put(
        19,
        0,
        &record(b"SLUS_000.01;1", EXE_AT as u32, EXE_SIZE as u32),
    );
    put(
        22,
        0,
        b"TCB = 4\r\nBOOT = cdrom:\\slus_000.01;1\r\nSTACK = 801fff00\r\n",
    );
    let mut exe: Vec<u8> = (0..EXE_SIZE).map(|i| (i / 7 % 251) as u8).collect();
    exe[..2048].fill(0);
    exe[..8].copy_from_slice(b"PS-X EXE");
    // Less than the directory says, and not whole sectors: the header is what counts.
    exe[28..32].copy_from_slice(&(EXE_SIZE as u32 - 2048 - 100).to_le_bytes());
    put(EXE_AT, 0, &exe);
    disc
}

/// The same in the raw sectors of a CD (mode 2, 2352 bytes).
pub fn raw() -> Vec<u8> {
    let bcd = |n: usize| (n / 10 * 16 + n % 10) as u8;
    let mut disc = Vec::new();
    for (i, data) in cooked().chunks(2048).enumerate() {
        let at = i + 150;
        disc.push(0);
        disc.extend([255; 10]);
        disc.push(0);
        disc.extend([bcd(at / 4500), bcd(at / 75 % 60), bcd(at % 75), 2]);
        disc.extend([0, 0, 8, 0, 0, 0, 8, 0]);
        disc.extend(data);
        disc.extend([0; 280]);
    }
    disc
}
