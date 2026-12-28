//! An `.mp3`, `.flac`, `.ogg` or `.m4a` read a piece at a time, as 16-bit stereo. The decoders are
//! symphonia's, and the file is not trusted. symphonia 0.6.1 offers bounds on tags and pictures but
//! holds to none: what a file can make it keep is bounded here, by what it may read without a sound.
//! It can still panic: whoever calls this does so under `catch_unwind`.

use std::io::{Error, ErrorKind, IoSliceMut, Read, Result, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::{Error as Fault, SeekErrorKind};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::units::Time;

use super::tags::{about, About};

/// Read from the file since the last sound: the tags, a large cover, the tables of a long `.m4a`.
const SILENT_BYTES_MAX: u64 = 32 << 20;
/// Pieces of the file in a row that hold no sound.
const SILENT_PACKETS_MAX: usize = 4096;
/// The Vorbis tables: what they weigh in the file, and in memory once unfolded.
const TABLES_BYTES_MAX: usize = 1 << 20;
const TABLES_COST_MAX: u64 = 64 << 20;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

/// The file, that stops answering when too much of it was read with no sound to show for it.
struct Bounded<R> {
    from: R,
    len: u64,
    left: Arc<AtomicU64>,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let got = self.from.read(buf)?;
        self.spend(got)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        let got = self.from.read_vectored(bufs)?;
        self.spend(got)
    }
}

impl<R> Bounded<R> {
    fn spend(&self, got: usize) -> Result<usize> {
        let left = self.left.load(Ordering::Relaxed);
        let left = left.checked_sub(got as u64).ok_or_else(|| bad("too much in it before a sound"))?;
        self.left.store(left, Ordering::Relaxed);
        Ok(got)
    }
}

impl<R: Seek> Seek for Bounded<R> {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        self.from.seek(to)
    }
}

impl<R: Read + Seek + Send + Sync> MediaSource for Bounded<R> {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

pub struct Coded {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    /// That of the sound itself: an `.m4a` can say another.
    rate: u32,
    about: About,
    left: Arc<AtomicU64>,
    /// Decoded, left and right, and how much of it was given.
    ready: Vec<i16>,
    given: usize,
    ended: bool,
}

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("coded: {what}"))
}

fn fault(e: Fault) -> Error {
    match e {
        Fault::IoError(e) => e,
        e => bad(&e.to_string()),
    }
}

impl Coded {
    /// Ready to give what follows `from_ms`, nothing when that is past the end.
    pub fn open(mut from: impl Read + Seek + Send + Sync + 'static, from_ms: u64) -> Result<Coded> {
        let len = from.seek(SeekFrom::End(0))?;
        from.seek(SeekFrom::Start(0))?;
        let left = Arc::new(AtomicU64::new(SILENT_BYTES_MAX));
        let source = Bounded { from, len, left: left.clone() };
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let mut format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, Default::default(), Default::default())
            .map_err(fault)?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| bad("no sound"))?.clone();
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| bad("no sound"))?;
        if !tables_fit(params.extra_data.as_deref().unwrap_or_default()) {
            return Err(bad("tables out of all measure"));
        }
        // An `.mp3` that does not say its length has it guessed, and would be cut there.
        let whole = format.format_info().short_name == "mp3" && track.delay.is_none();
        let options = AudioDecoderOptions::default().gapless(!whole);
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options).map_err(fault)?;
        let about = about(format.as_mut(), &track);
        let (track, ready) = (track.id, Vec::new());
        let mut coded = Coded { format, decoder, track, rate: 0, about, left, ready, given: 0, ended: false };
        if !coded.more()? {
            return Err(bad("no sound"));
        }
        if from_ms > 0 {
            coded.go_to(from_ms)?;
        }
        Ok(coded)
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    fn go_to(&mut self, ms: u64) -> Result<()> {
        let time = Time::try_from_nanos_u128(u128::from(ms) * 1_000_000).ok_or_else(|| bad("no such time"))?;
        let mut seek = |mode| self.format.seek(mode, SeekTo::Time { time, track_id: Some(self.track) });
        let past = |e: &Fault| matches!(e, Fault::SeekError(SeekErrorKind::OutOfRange));
        // By its length when it is known, or else from its start.
        let went = match seek(SeekMode::Coarse) {
            Err(e) if !past(&e) => seek(SeekMode::Accurate),
            went => went,
        };
        self.ready.clear();
        self.given = 0;
        self.decoder.reset();
        match went {
            Ok(_) => Ok(()),
            Err(e) if past(&e) => {
                self.ended = true;
                Ok(())
            }
            Err(e) => Err(fault(e)),
        }
    }

    /// Up to `frames` more, left and right one after the other. Nothing at the end.
    pub fn read(&mut self, frames: usize, out: &mut Vec<i16>) -> Result<()> {
        out.clear();
        while out.len() < frames * 2 && !self.ended {
            if self.given == self.ready.len() && !self.more()? {
                self.ended = true;
                break;
            }
            let ready = &self.ready[self.given..];
            let take = ready.len().min(frames * 2 - out.len());
            out.extend(&ready[..take]);
            self.given += take;
        }
        Ok(())
    }

    /// Decodes the next piece that holds a sound. `false` at the end; a cut file ends where it is cut.
    fn more(&mut self) -> Result<bool> {
        self.ready.clear();
        self.given = 0;
        for _ in 0..SILENT_PACKETS_MAX {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(Fault::ResetRequired) => return Ok(false),
                Err(Fault::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(fault(e)),
            };
            if packet.track_id != self.track {
                continue;
            }
            let sound = match self.decoder.decode(&packet) {
                Ok(sound) => sound,
                // Damaged: what follows can be good.
                Err(Fault::DecodeError(_) | Fault::IoError(_)) => continue,
                Err(e) => return Err(fault(e)),
            };
            let (rate, channels) = (sound.spec().rate(), sound.num_planes());
            if sound.frames() == 0 || channels == 0 || !RATES.contains(&rate) {
                continue;
            }
            if self.rate == 0 {
                self.rate = rate;
            }
            // A damaged piece of an `.mp3` can pass for one of another rate.
            if rate != self.rate {
                continue;
            }
            sound.copy_to_vec_interleaved(&mut self.ready);
            if channels != 2 {
                let right = usize::from(channels > 1);
                self.ready = self.ready.chunks_exact(channels).flat_map(|f| [f[0], f[right]]).collect();
            }
            self.left.store(SILENT_BYTES_MAX, Ordering::Relaxed);
            return Ok(true);
        }
        Err(bad("no sound in it"))
    }
}

/// Whether the tables of a Vorbis file unfold in a reasonable room. A few bytes can ask for 16 MB,
/// 256 times over. Each table starts with the same 24 bits, wherever they fall, then says its size.
fn tables_fit(head: &[u8]) -> bool {
    if head.len() > TABLES_BYTES_MAX {
        return false;
    }
    let (mut window, mut cost) = (0u64, 0u64);
    for bit in head.iter().flat_map(|byte| (0..8).map(move |i| u64::from(byte >> i & 1))) {
        window = window >> 1 | bit << 63;
        if window & 0xff_ffff == 0x56_4342 {
            let (wide, entries) = (window >> 24 & 0xffff, window >> 40);
            cost += entries * (wide * 4 + 64);
        }
    }
    cost <= TABLES_COST_MAX
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tables of `entries` by `wide`, `shift` bits further than a whole byte.
    fn tables(times: usize, wide: u128, entries: u128, shift: u32) -> Vec<u8> {
        let one = (0x56_4342 | wide << 24 | entries << 40) << shift;
        one.to_le_bytes()[..9].repeat(times)
    }

    #[test]
    fn tables_that_unfold_out_of_all_measure_are_refused() {
        for shift in 0..8 {
            assert!(tables_fit(&tables(30, 8, 6_561, shift)), "{shift}: those of a real file");
            assert!(tables_fit(&tables(1, 32, 128 * 1024, shift)), "{shift}: one of the largest");
            assert!(!tables_fit(&tables(256, 32, 128 * 1024, shift)), "{shift}: 4 GB of them");
        }
        assert!(!tables_fit(&vec![0; TABLES_BYTES_MAX + 1]));
    }

    #[test]
    fn a_file_with_no_sound_is_left_before_its_end() {
        let left = Arc::new(AtomicU64::new(100));
        let mut file = Bounded { from: std::io::Cursor::new(vec![0; 300]), len: 300, left: left.clone() };
        let mut piece = [0; 60];
        assert_eq!(file.read(&mut piece).unwrap(), 60);
        assert!(file.read(&mut piece).is_err());
        left.store(100, Ordering::Relaxed);
        assert_eq!(file.read(&mut piece).unwrap(), 60, "a sound gives it as much again");
    }
}
