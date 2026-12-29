//! An `.mp3`, `.flac`, `.ogg` or `.m4a` read a piece at a time, as 16-bit stereo. The decoders are
//! symphonia's, and the file is not trusted: [`super::bounded`] holds what symphonia may read, slot
//! reads the tags itself, and the Vorbis tables are weighed first.
//! symphonia can still panic: whoever calls this does so under `catch_unwind`.

use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as Fault;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::packet::Packet;
use symphonia::core::units::{Time, TimeBase};
use symphonia::default::formats::{FlacReader, IsoMp4Reader, MpaReader, OggReader};

use super::bounded::{Allowed, Bounded};
use super::tags::{about, About};
use super::{flac_head, id3, mp4_moov, ogg_head};

/// Pieces of the file in a row that hold no sound.
const SILENT_PACKETS_MAX: usize = 4096;
/// The Vorbis tables: what they weigh in the file, and in memory once unfolded, at the worst.
const TABLES_BYTES_MAX: usize = 1 << 20;
const TABLES_COST_MAX: u64 = 128 << 20;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Mp3,
    Flac,
    Ogg,
    Mp4,
}

impl Kind {
    /// From the first bytes after the tags.
    fn of(first: &[u8; 8]) -> Kind {
        match (&first[..4], &first[4..]) {
            (b"fLaC", _) => Kind::Flac,
            (b"OggS", _) => Kind::Ogg,
            (_, b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide") => Kind::Mp4,
            _ => Kind::Mp3,
        }
    }

    /// Read from the file since the last sound. What the tables of the last two hold can take ten
    /// times and more in memory.
    fn silent_bytes(self) -> u64 {
        match self {
            Kind::Mp3 | Kind::Flac => 32 << 20,
            Kind::Ogg => 4 << 20,
            Kind::Mp4 => 16 << 20,
        }
    }
}

pub struct Coded {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    kind: Kind,
    track: u32,
    base: Option<TimeBase>,
    /// That of the sound itself: an `.m4a` can say another.
    rate: u32,
    about: About,
    allowed: Arc<Allowed>,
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
    /// Ready to give what follows `from_ms`, nothing when that is past the end. Once `stop` is set
    /// it reads no more of the file.
    pub fn open(
        mut from: impl Read + Seek + Send + Sync + 'static,
        from_ms: u64,
        stop: Arc<AtomicBool>,
    ) -> Result<Coded> {
        let len = from.seek(SeekFrom::End(0))?;
        let (mut start, mut said) = id3::read_head(&mut from)?;
        from.seek(SeekFrom::Start(start))?;
        let mut first = [0; 8];
        from.read_exact(&mut first)?;
        let kind = Kind::of(&first);
        let (mut head, mut tail) = (Vec::new(), Vec::new());
        match kind {
            Kind::Mp3 => said.fill(id3::read_tail(&mut from, len)?),
            Kind::Flac => {
                let flac = flac_head::read(&mut from, start)?;
                said.fill(flac.about);
                (head, start) = (flac.head, flac.sound);
            }
            Kind::Mp4 => {
                let mp4 = mp4_moov::read(&mut from, start, len)?;
                said.fill(mp4.about);
                (head, tail) = (mp4.head, mp4.tail);
                start += mp4_moov::HEAD;
            }
            Kind::Ogg => {
                let ogg = ogg_head::read(&mut from, start)?;
                said.fill(ogg.about);
                (head, start) = (ogg.head, ogg.sound);
            }
        }
        let allowed = Allowed::new(kind.silent_bytes(), stop);
        let source = Bounded::new(from, len, head, start, tail, allowed.clone())?;
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let options = Default::default();
        let mut format: Box<dyn FormatReader> = match kind {
            Kind::Mp3 => Box::new(MpaReader::try_new(stream, options).map_err(fault)?),
            Kind::Flac => Box::new(FlacReader::try_new(stream, options).map_err(fault)?),
            Kind::Ogg => Box::new(OggReader::try_new(stream, options).map_err(fault)?),
            Kind::Mp4 => Box::new(IsoMp4Reader::try_new(stream, options).map_err(fault)?),
        };
        let track = format.default_track(TrackType::Audio).ok_or_else(|| bad("no sound"))?.clone();
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| bad("no sound"))?;
        if !tables_fit(params.extra_data.as_deref().unwrap_or_default()) {
            return Err(bad("tables out of all measure"));
        }
        // The length an `.mp3` says, or that is guessed for it, can be short: it would be cut there.
        let options = AudioDecoderOptions::default().gapless(kind != Kind::Mp3);
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options).map_err(fault)?;
        said.fill(about(format.as_mut(), &track));
        let mut coded = Coded {
            format,
            decoder,
            kind,
            track: track.id,
            base: track.time_base,
            rate: 0,
            about: said,
            allowed,
            ready: Vec::new(),
            given: 0,
            ended: false,
        };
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

    /// symphonia guesses its way in an `.mp3`, wrong when its rate varies: it is gone through.
    fn go_to(&mut self, ms: u64) -> Result<()> {
        let time = Time::try_from_nanos_u128(u128::from(ms) * 1_000_000).ok_or_else(|| bad("no such time"))?;
        self.ready.clear();
        self.given = 0;
        self.allowed.renew();
        let to = SeekTo::Time { time, track_id: Some(self.track) };
        if self.kind == Kind::Mp3 || self.format.seek(SeekMode::Accurate, to).is_err() {
            let base = self.base.ok_or_else(|| bad("no time in it"))?;
            loop {
                self.allowed.renew();
                let Some(packet) = self.packet()? else {
                    self.ended = true;
                    break;
                };
                // Not `block_dur`, that grows past the length an `.mp3` says.
                let end = packet.pts.saturating_add(packet.dur);
                if packet.track_id == self.track && base.calc_time_saturating(end) >= time {
                    break;
                }
            }
        }
        self.decoder.reset();
        Ok(())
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

    /// The next piece of the file, `None` at its end: a cut file ends where it is cut.
    fn packet(&mut self) -> Result<Option<Packet>> {
        if self.allowed.stopped() {
            return Ok(None);
        }
        match self.format.next_packet() {
            Ok(packet) => Ok(packet),
            Err(Fault::ResetRequired) => Ok(None),
            Err(Fault::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(fault(e)),
        }
    }

    /// Decodes the next piece that holds a sound. `false` at the end.
    fn more(&mut self) -> Result<bool> {
        self.ready.clear();
        self.given = 0;
        for _ in 0..SILENT_PACKETS_MAX {
            let Some(packet) = self.packet()? else {
                return Ok(false);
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
                self.ready = self.ready.chunks_exact(channels).flat_map(stereo).collect();
            }
            self.allowed.renew();
            return Ok(true);
        }
        Err(bad("no sound in it"))
    }
}

/// The front left and right. The voice is often in the middle, the third of all but four channels.
fn stereo(frame: &[i16]) -> [i16; 2] {
    let side = |i: usize| i32::from(frame[i.min(frame.len() - 1)]);
    match frame.len() {
        1 | 2 | 4 => [side(0) as i16, side(1) as i16],
        _ => [0, 1].map(|i| ((side(i) * 10 + side(2) * 7) / 17) as i16),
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
            cost += entries * (wide * 4 + 2_048);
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
            assert!(tables_fit(&tables(40, 4, 1_000, shift)), "{shift}: those of a real file");
            assert!(tables_fit(&tables(50, 8, 500, shift)), "{shift}: many small ones");
            assert!(!tables_fit(&tables(256, 32, 128 * 1024, shift)), "{shift}: 4 GB of them");
        }
        assert!(!tables_fit(&vec![0; TABLES_BYTES_MAX + 1]));
    }

    #[test]
    fn the_middle_is_heard_on_both_sides() {
        assert_eq!(stereo(&[5]), [5, 5]);
        assert_eq!(stereo(&[1, 2, 3, 4]), [1, 2]);
        assert_eq!(stereo(&[0, 0, 17_000, 9, 9, 9]), [7_000, 7_000]);
        assert_eq!(stereo(&[i16::MIN; 8]), [i16::MIN; 2]);
    }
}
