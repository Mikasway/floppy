//! A `.wav` read a piece at a time, as 16-bit stereo. The file is not trusted: what it says of
//! its sizes is held to what it really holds, and a cut one plays as far as it goes.

use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xfffe;
/// Chunks looked at before the sound: more is no music file.
const CHUNKS_MAX: usize = 64;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sample {
    U8,
    I16,
    I24,
    I32,
    F32,
}

impl Sample {
    fn bytes(self) -> usize {
        match self {
            Sample::U8 => 1,
            Sample::I16 => 2,
            Sample::I24 => 3,
            Sample::I32 | Sample::F32 => 4,
        }
    }

    fn read(self, b: &[u8]) -> i16 {
        match self {
            Sample::U8 => (i16::from(b[0]) - 128) << 8,
            Sample::I16 => i16::from_le_bytes([b[0], b[1]]),
            Sample::I24 => i16::from_le_bytes([b[1], b[2]]),
            Sample::I32 => i16::from_le_bytes([b[2], b[3]]),
            // A cast from a float stops at the ends, and takes what is no number for silence.
            Sample::F32 => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * 32767.0) as i16,
        }
    }
}

#[derive(Debug)]
pub struct Wav<R> {
    from: R,
    sample: Sample,
    channels: usize,
    rate: u32,
    /// Where the sound starts, and how many frames of it the file really holds.
    start: u64,
    frames: u64,
    at: u64,
    raw: Vec<u8>,
}

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("wav: {what}"))
}

impl<R: Read + Seek> Wav<R> {
    pub fn open(mut from: R) -> Result<Wav<R>> {
        let len = from.seek(SeekFrom::End(0))?;
        from.seek(SeekFrom::Start(0))?;
        let mut head = [0; 12];
        from.read_exact(&mut head)?;
        if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return Err(bad("not one"));
        }
        let mut at = 12;
        let mut format = None;
        for _ in 0..CHUNKS_MAX {
            let mut head = [0; 8];
            from.seek(SeekFrom::Start(at))?;
            from.read_exact(&mut head)?;
            let size = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
            at += 8;
            match &head[..4] {
                b"fmt " => format = Some(read_format(&mut from, size)?),
                b"data" => {
                    let (sample, channels, rate) = format.ok_or_else(|| bad("no format"))?;
                    let held = len.saturating_sub(at);
                    // A recorder cut short leaves no size, or the largest.
                    let size = if size == 0 { held } else { size.min(held) };
                    let frames = size / (sample.bytes() * channels) as u64;
                    if frames == 0 {
                        return Err(bad("no sound"));
                    }
                    from.seek(SeekFrom::Start(at))?;
                    return Ok(Wav { from, sample, channels, rate, start: at, frames, at: 0, raw: Vec::new() });
                }
                _ => {}
            }
            at += size + size % 2;
        }
        Err(bad("no sound"))
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn ms(&self) -> u64 {
        self.frames * 1000 / u64::from(self.rate)
    }

    /// Goes to `ms`, or to the end.
    pub fn seek(&mut self, ms: u64) -> Result<()> {
        self.at = (ms.saturating_mul(u64::from(self.rate)) / 1000).min(self.frames);
        let step = (self.sample.bytes() * self.channels) as u64;
        self.from.seek(SeekFrom::Start(self.start + self.at * step)).map(|_| ())
    }

    /// Up to `frames` more, left and right one after the other. Nothing at the end.
    pub fn read(&mut self, frames: usize, out: &mut Vec<i16>) -> Result<()> {
        out.clear();
        let step = self.sample.bytes() * self.channels;
        let frames = (frames as u64).min(self.frames - self.at) as usize;
        self.raw.resize(frames * step, 0);
        let mut got = 0;
        while got < self.raw.len() {
            match self.from.read(&mut self.raw[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        // Shorter than it was when it was opened: this is its end.
        if got < self.raw.len() {
            self.frames = self.at + (got / step) as u64;
        }
        let right = self.sample.bytes() * (self.channels > 1) as usize;
        for frame in self.raw[..got].chunks_exact(step) {
            out.push(self.sample.read(frame));
            out.push(self.sample.read(&frame[right..]));
        }
        self.at += (out.len() / 2) as u64;
        Ok(())
    }
}

fn read_format(from: &mut impl Read, size: u64) -> Result<(Sample, usize, u32)> {
    let mut b = [0; 40];
    let held = size.min(40) as usize;
    if held < 16 {
        return Err(bad("short format"));
    }
    from.read_exact(&mut b[..held])?;
    let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let kind = match word(0) {
        // The real one is at the front of its long name.
        EXTENSIBLE if held >= 26 => word(24),
        kind => kind,
    };
    let sample = match (kind, word(14)) {
        (PCM, 8) => Sample::U8,
        (PCM, 16) => Sample::I16,
        (PCM, 24) => Sample::I24,
        (PCM, 32) => Sample::I32,
        (FLOAT, 32) => Sample::F32,
        _ => return Err(bad("unknown format")),
    };
    let channels = usize::from(word(2));
    let rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    if !(1..=8).contains(&channels) || !RATES.contains(&rate) {
        return Err(bad("unknown format"));
    }
    if usize::from(word(12)) != channels * sample.bytes() {
        return Err(bad("frames of another size"));
    }
    Ok((sample, channels, rate))
}
