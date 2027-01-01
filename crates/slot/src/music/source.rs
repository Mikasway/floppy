//! The file of a track, whatever its format: `.wav` is slot's own, symphonia reads the others.

use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::decode::Coded;
use super::tags::About;
use super::wav::Wav;

pub enum Source {
    Wav(Wav<BufReader<File>>),
    Coded(Box<Coded>),
}

impl Source {
    /// Ready to give what follows `from_ms`. Once `stop` is set, a long look for it ends.
    pub fn open(path: &Path, from_ms: u64, stop: Arc<AtomicBool>) -> io::Result<Source> {
        let file = slot_store::plain_file::open(path)?;
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
            let mut wav = Wav::open(BufReader::new(file))?;
            wav.seek(from_ms)?;
            return Ok(Source::Wav(wav));
        }
        Ok(Source::Coded(Box::new(Coded::open(file, from_ms, stop)?)))
    }

    pub fn rate(&self) -> u32 {
        match self {
            Source::Wav(wav) => wav.rate(),
            Source::Coded(coded) => coded.rate(),
        }
    }

    /// Up to `frames` more, left and right one after the other. Nothing at the end.
    pub fn read(&mut self, frames: usize, out: &mut Vec<i16>) -> io::Result<()> {
        match self {
            Source::Wav(wav) => wav.read(frames, out),
            Source::Coded(coded) => coded.read(frames, out),
        }
    }
}

/// What the track says of itself, nothing when it can't be read.
pub fn about(path: &Path) -> About {
    let read = || match Source::open(path, 0, Arc::default()) {
        Ok(Source::Wav(wav)) => About { ms: Some(wav.ms()), ..About::default() },
        Ok(Source::Coded(coded)) => coded.about().clone(),
        Err(_) => About::default(),
    };
    std::panic::catch_unwind(read).unwrap_or_default()
}
