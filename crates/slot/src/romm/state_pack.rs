//! A resume state as it is kept on the server: a line that says what it goes with, then the state,
//! packed. The server tells neither the build of the core nor the print of what it holds, so the
//! line does. Nothing is read or written here.

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use slot_store::{Core, Platform};

use crate::save_shelter::{print, Print};
use crate::sync::files::MAX_FILE;
use crate::sync::proto::{hex, unhex};

const FORMAT: &str = "FLOPPY-STATE 1";
/// The longest the line may be.
const MAX_HEAD: usize = 512;

/// What a state goes with. Anything else, and it is of no use here or would put a save back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Of {
    pub platform: Platform,
    pub core: Core,
    pub core_print: Print,
    /// Of the game's file.
    pub rom_size: u64,
    /// The save it was made with, `None` for a game that has none.
    pub save: Option<Print>,
}

impl Of {
    /// The `emulator` of its states on the server: those of another build are told by it alone.
    pub fn label(&self) -> String {
        format!(
            "floppy-{}-{}",
            self.core.as_str(),
            hex(&self.core_print[..6])
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub of: Of,
    /// When it was made, in unix seconds.
    pub at: u64,
    len: u64,
    print: Print,
}

pub fn pack(of: &Of, at: u64, state: &[u8]) -> std::io::Result<Vec<u8>> {
    let head = format!(
        "{FORMAT}\t{}\t{}\t{}\t{}\t{}\t{at}\t{}\t{}\n",
        of.platform.dir_name(),
        of.core.as_str(),
        hex(&of.core_print),
        of.rom_size,
        of.save.map_or("-".to_string(), |save| hex(&save)),
        state.len(),
        hex(&print(state)),
    );
    let mut packer = ZlibEncoder::new(head.into_bytes(), Compression::fast());
    packer.write_all(state)?;
    packer.finish()
}

/// The line, and the packed state after it. `None` for what is not one, or says it is too big.
pub fn head(packed: &[u8]) -> Option<(Head, &[u8])> {
    let end = packed.iter().take(MAX_HEAD).position(|b| *b == b'\n')?;
    let line = std::str::from_utf8(&packed[..end]).ok()?;
    let [FORMAT, platform, core, core_print, rom_size, save, at, len, state] =
        line.split('\t').collect::<Vec<_>>()[..]
    else {
        return None;
    };
    let sum = |text: &str| -> Option<Print> { unhex(text)?.try_into().ok() };
    let of = Of {
        platform: Platform::ALL
            .into_iter()
            .find(|p| p.dir_name() == platform)?,
        core: Core::ALL.into_iter().find(|c| c.as_str() == core)?,
        core_print: sum(core_print)?,
        rom_size: rom_size.parse().ok()?,
        save: match save {
            "-" => None,
            save => Some(sum(save)?),
        },
    };
    let head = Head {
        of,
        at: at.parse().ok()?,
        len: len.parse().ok()?,
        print: sum(state)?,
    };
    (head.len <= MAX_FILE).then_some((head, &packed[end + 1..]))
}

/// The state itself, if it is the one `head` tells. No more of it is unpacked than `head` says.
pub fn unpack(head: &Head, body: impl Read) -> Option<Vec<u8>> {
    let mut state = Vec::new();
    // One byte more tells a longer one.
    let packed = ZlibDecoder::new(body);
    packed.take(head.len + 1).read_to_end(&mut state).ok()?;
    (state.len() as u64 == head.len && print(&state) == head.print).then_some(state)
}
