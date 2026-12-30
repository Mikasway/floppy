//! What a core's link packet must be before the core is given it, whichever link it came over.

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Whether `packet` holds what it says it holds, for gpSP's wireless adapter. Any other passes.
pub fn sound(packet: &[u8]) -> bool {
    if packet.len() < 12 || !packet.starts_with(b"RFU1") {
        return true;
    }
    let (kind, about) = (word(packet, 4), word(packet, 8));
    match kind {
        // A host's announcement: six words after its head.
        0 => packet.len() >= 36,
        // A seat, one of four.
        2 => about >> 16 < 4,
        // A client's data, 16 bytes at most.
        6 => (about >> 24) as usize <= 16.min(packet.len() - 12),
        _ => true,
    }
}
