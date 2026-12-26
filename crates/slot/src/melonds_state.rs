//! The game's save as melonDS has it in its state. The core gives its save in no other way than a
//! file it writes some seconds after the game did, and not at all if it is closed meanwhile.

/// The only format read: the core's since September 2021.
const MAJOR: u16 = 9;
const HEAD: usize = 16;
/// Of the cartridge's section, before the length of its save.
const CART: usize = HEAD + 12;

/// Every length melonDS gives a save.
pub fn is_sav_len(n: u64) -> bool {
    const KIB: u64 = 1024;
    let kib = [8, 64, 128, 256, 512, KIB, 8 * KIB, 16 * KIB, 64 * KIB];
    n == 512 || kib.iter().any(|k| n == k * KIB)
}

/// `None` for another format, and for a cartridge that saves nothing.
pub fn sav(state: &[u8]) -> Option<&[u8]> {
    let word = |at: usize| Some(u32::from_le_bytes(state.get(at..at + 4)?.try_into().ok()?));
    let major = u16::from_le_bytes(state.get(4..6)?.try_into().ok()?);
    if !state.starts_with(b"MELN") || major != MAJOR {
        return None;
    }
    let mut at = HEAD;
    loop {
        let len = word(at + 4)? as usize;
        let section = state.get(at..at.checked_add(len)?)?;
        if section.starts_with(b"NDCS") {
            let n = u32::from_le_bytes(section.get(CART..CART + 4)?.try_into().ok()?);
            let sav = section.get(CART + 4..)?.get(..n as usize)?;
            return is_sav_len(n.into()).then_some(sav);
        }
        // Shorter than its own head: this is no section, and would never end.
        if len < HEAD {
            return None;
        }
        at += len;
    }
}
