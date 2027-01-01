//! A disc image read sector by sector, never whole: from a .chd, a .cso, a .cue and its
//! .bin, a bare image, or the first disc of an .m3u. The rules are those of rcheevos 12.5.0
//! (`src/rhash/cdreader.c`), so a hash made from it is the one RetroAchievements knows.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use crate::disc_chd::ChdImage;
use crate::disc_cso::CsoImage;

/// What one sector holds once its headers are left out.
pub(crate) const SECTOR: usize = 2048;
/// A .cue or an .m3u is a few lines: anything past this is not read.
const MAX_SHEET: u64 = 64 * 1024;
const SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];

enum Image {
    File(File),
    Chd(Box<ChdImage>),
    Cso(CsoImage),
}

impl Image {
    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String> {
        let file = match self {
            Image::Chd(chd) => return chd.read_at(at, out),
            Image::Cso(cso) => return cso.read_at(at, out),
            Image::File(file) => file,
        };
        file.seek(SeekFrom::Start(at))
            .map_err(|_| "Cannot read disc")?;
        let mut done = 0;
        while done < out.len() {
            match file
                .read(&mut out[done..])
                .map_err(|_| "Cannot read disc")?
            {
                0 => break,
                n => done += n,
            }
        }
        Ok(done)
    }
}

/// How sectors lie in an image, and the number of its first one.
#[derive(Clone, Copy)]
struct Layout {
    stride: u64,
    header: u64,
    first: i64,
}

pub(crate) struct Disc {
    image: Image,
    layout: Layout,
    pregap: i64,
    offset: u64,
    frames: u64,
}

/// The first track of a .cue.
struct Track {
    file: PathBuf,
    mode: String,
    first: i64,
    pregap: i64,
}

impl Disc {
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = match has_ext(path, "m3u") {
            true => first_disc(path)?,
            false => path.to_path_buf(),
        };
        if has_ext(&path, "chd") || has_ext(&path, "cso") {
            regular(&path)?;
            let (mut image, stride) = if has_ext(&path, "cso") {
                (Image::Cso(CsoImage::open(&path)?), SECTOR as u64)
            } else {
                let chd = ChdImage::open(&path)?;
                let unit = u64::from(chd.unit());
                (Image::Chd(Box::new(chd)), unit)
            };
            let layout = detect(&mut image, &[stride], 0, 0)?.ok_or("Not a data disc")?;
            return Ok(Self {
                image,
                layout,
                pregap: 0,
                offset: 0,
                frames: u64::MAX,
            });
        }
        if has_ext(&path, "m3u") || has_ext(&path, "pbp") {
            return Err("Unsupported disc format".into());
        }
        let track = match has_ext(&path, "cue") {
            true => first_track(&path)?,
            false => Track {
                file: path,
                mode: String::new(),
                first: 0,
                pregap: 0,
            },
        };
        let size = regular(&track.file)?;
        let mut image = Image::File(File::open(&track.file).map_err(|_| "Cannot open disc")?);
        let layout = match detect(&mut image, &[2352, 2336, 2048], track.first, track.pregap)? {
            Some(layout) => layout,
            None => guess(&track, size).ok_or("Not a data disc")?,
        };
        Ok(Self {
            image,
            layout,
            pregap: track.pregap,
            offset: 0,
            frames: u64::MAX,
        })
    }

    /// A data track whose logical start and position in the image are known.
    pub(crate) fn window(path: &Path, track: &crate::disc_tracks::DataTrack) -> Result<Self, String> {
        regular(path)?;
        let image = if has_ext(path, "chd") {
            Image::Chd(Box::new(ChdImage::open(path)?))
        } else {
            Image::File(File::open(path).map_err(|_| "Cannot open disc track")?)
        };
        Ok(Self {
            image,
            layout: Layout { stride: track.stride, header: track.header, first: i64::from(track.first) },
            pregap: 0,
            offset: track.offset,
            frames: track.frames,
        })
    }

    /// The number of the first sector of the track's data.
    pub fn first_sector(&self) -> u32 {
        u32::try_from(self.layout.first + self.pregap).unwrap_or(0)
    }

    /// Fills `out`, at most [`SECTOR`] bytes, from the start of a sector. How many bytes there
    /// were: none out of the track.
    pub fn read(&mut self, sector: u32, out: &mut [u8]) -> Result<usize, String> {
        let Ok(index) = u64::try_from(i64::from(sector) - self.layout.first) else {
            return Ok(0);
        };
        if index >= self.frames {
            return Ok(0);
        }
        let len = out.len().min(SECTOR);
        let at = self.offset.checked_add(index * self.layout.stride + self.layout.header)
            .ok_or("Damaged disc")?;
        self.image.read_at(at, &mut out[..len])
    }
}

/// The files the disc at `path` is read from, past `path` itself: they can change without it.
pub(crate) fn behind(path: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if has_ext(path, "m3u") {
        files.extend(first_disc(path).ok());
    }
    let sheet = files.last().map_or(path, PathBuf::as_path);
    if has_ext(sheet, "gdi") {
        files.extend(crate::disc_tracks::gdi(sheet).unwrap_or_default().into_iter().map(|t| t.path));
    } else if has_ext(sheet, "cue") {
        files.extend(first_track(sheet).ok().map(|track| track.file));
    }
    files
}

pub(crate) fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// The size of a plain file: opening a pipe or a device named by a sheet could wait forever.
pub(crate) fn regular(path: &Path) -> Result<u64, String> {
    let meta = path.metadata().map_err(|_| "Cannot open disc")?;
    meta.is_file()
        .then_some(meta.len())
        .ok_or_else(|| "Cannot open disc".into())
}

/// `cdreader_determine_sector_size`: the sync pattern, then "CD001", which sector 16 always has.
fn detect(
    image: &mut Image,
    strides: &[u64],
    first: i64,
    pregap: i64,
) -> Result<Option<Layout>, String> {
    let toc = 16 + pregap;
    let mut head = [0u8; 32];
    for &stride in strides {
        head.fill(0);
        image.read_at(toc as u64 * stride, &mut head)?;
        if head[..12] == SYNC {
            let header = if &head[25..30] == b"CD001" { 24 } else { 16 };
            return Ok(Some(Layout {
                stride,
                header,
                first: sector_of(&head) - toc,
            }));
        }
    }
    let stride = strides[strides.len() - 1];
    Ok((&head[1..6] == b"CD001").then_some(Layout {
        stride,
        header: 0,
        first,
    }))
}

/// The sector number a raw sector's header gives itself (minutes, seconds, frames).
fn sector_of(head: &[u8; 32]) -> i64 {
    let bcd = |b: u8| i64::from(b >> 4) * 10 + i64::from(b & 15);
    (bcd(head[12]) * 60 + bcd(head[13])) * 75 + bcd(head[14]) - 150
}

/// Without either mark: what the .cue says, or what the size of a bare image allows.
fn guess(track: &Track, size: u64) -> Option<Layout> {
    let (stride, header) = match track.mode.as_str() {
        "MODE2/2352" => (2352, 24),
        "MODE1/2352" => (2352, 16),
        "MODE1/2048" => (2048, 0),
        "MODE2/2336" => (2336, 8),
        "" if size.is_multiple_of(2352) => (2352, 24),
        "" if size.is_multiple_of(2048) => (2048, 0),
        "" if size.is_multiple_of(2336) => (2336, 8),
        _ => return None,
    };
    Some(Layout {
        stride,
        header,
        first: track.first,
    })
}

pub(crate) fn sheet(path: &Path) -> Result<String, String> {
    regular(path)?;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_SHEET).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read disc sheet")?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .to_owned())
}

/// The file a sheet names, beside it or in a folder under it: never elsewhere on the card.
pub(crate) fn beside(sheet: &Path, name: &str) -> Result<PathBuf, String> {
    let name = Path::new(name);
    let inside = |c: Component| matches!(c, Component::Normal(_) | Component::CurDir);
    if name.as_os_str().is_empty() || !name.components().all(inside) {
        return Err("Disc sheet names no file beside it".into());
    }
    Ok(sheet.with_file_name(name))
}

/// The first disc an .m3u lists (`rc_hash_get_first_item_from_playlist`), RetroArch's label
/// after a bar left out.
pub(crate) fn first_disc(path: &Path) -> Result<PathBuf, String> {
    let text = sheet(path)?;
    let name = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .ok_or("Empty disc list")?;
    beside(path, name.split('|').next().unwrap_or(name).trim())
}

/// Track 1 of a .cue (`cdreader_open_cue_track`): its file, mode, first index and pregap.
fn first_track(path: &Path) -> Result<Track, String> {
    let text = sheet(path)?;
    let mut file = "";
    let mut mode = None;
    let mut first = None;
    for line in text.lines().map(str::trim) {
        let word = line.split_whitespace().next().unwrap_or("");
        let rest = line[word.len()..].trim_start();
        let mut words = rest.split_whitespace();
        if word.eq_ignore_ascii_case("FILE") && mode.is_none() {
            file = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next().unwrap_or(""),
                None => words.next().unwrap_or(""),
            };
        } else if word.eq_ignore_ascii_case("TRACK") {
            // This reader is for single-track images. Dreamcast GD-ROMs have a separate TOC.
            if mode.is_some() || words.next().and_then(|n| n.parse().ok()) != Some(1u32) {
                break;
            }
            mode = Some(words.next().unwrap_or("").to_ascii_uppercase());
        } else if word.eq_ignore_ascii_case("INDEX") && mode.is_some() {
            let index = words.next().and_then(|n| n.parse::<u32>().ok());
            let at = words.next().and_then(frames).ok_or("Damaged .cue")?;
            let start = *first.get_or_insert(at);
            if index == Some(1) {
                return Ok(Track {
                    file: beside(path, file)?,
                    mode: mode.unwrap_or_default(),
                    first: start,
                    pregap: (at - start).max(0),
                });
            }
        }
    }
    Err("No first track in .cue".into())
}

/// `mm:ss:ff` in sectors.
fn frames(text: &str) -> Option<i64> {
    let mut parts = text
        .split(':')
        .map(|p| p.parse::<u16>().ok().map(i64::from));
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    Some((m * 60 + s) * 75 + f)
}
