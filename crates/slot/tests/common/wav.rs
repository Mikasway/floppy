//! `.wav` files made for the tests of the player. Taken in by its path.

/// A file of `frames` frames, every sample at half its height.
pub fn wav(kind: u16, bits: u16, channels: u16, rate: u32, frames: usize) -> Vec<u8> {
    let one: Vec<u8> = match (kind, bits) {
        (3, _) => 0.5f32.to_le_bytes().to_vec(),
        (_, 8) => vec![192],
        (_, bits) => (1i32 << (bits - 2)).to_le_bytes()[..usize::from(bits / 8)].to_vec(),
    };
    let block = channels * bits / 8;
    let sound = one.repeat(frames * usize::from(channels));
    let mut f = b"RIFF".to_vec();
    f.extend((36 + sound.len() as u32).to_le_bytes());
    f.extend(b"WAVEfmt \x10\0\0\0");
    f.extend(kind.to_le_bytes());
    f.extend(channels.to_le_bytes());
    f.extend(rate.to_le_bytes());
    f.extend((rate * u32::from(block)).to_le_bytes());
    f.extend(block.to_le_bytes());
    f.extend(bits.to_le_bytes());
    f.extend(b"data");
    f.extend((sound.len() as u32).to_le_bytes());
    f.extend(sound);
    f
}

/// Where the size of the sound is written, and where the sound starts.
#[allow(dead_code)]
pub const DATA_SIZE: usize = 40;
#[allow(dead_code)]
pub const DATA: usize = 44;
