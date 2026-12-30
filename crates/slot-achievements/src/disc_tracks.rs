//! GD-ROM track windows. A window bounds reads to data in one track, excluding audio and padding.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::disc::{beside, regular, sheet};

const MAX_TRACKS: usize = 99;
const MAX_METADATA: usize = 256;
const GD_START: u32 = 45_000;

pub(crate) struct DataTrack {
    pub path: PathBuf,
    pub number: u32,
    pub first: u32,
    pub offset: u64,
    pub frames: u64,
    pub stride: u64,
    pub header: u64,
}

pub(crate) fn gdi(path: &Path) -> Result<Vec<DataTrack>, String> {
    let source = sheet(path)?;
    let mut lines = source.lines().filter(|l| !l.trim().is_empty());
    let count: usize = lines
        .next()
        .and_then(|l| l.trim().parse().ok())
        .filter(|n| (1..=MAX_TRACKS).contains(n))
        .ok_or("Invalid .gdi track count")?;
    let mut tracks = Vec::new();
    for number in 1..=count as u32 {
        let line = lines.next().ok_or("Missing .gdi track")?.trim();
        let (found, rest) = word(line);
        let (first, rest) = word(rest);
        let (kind, rest) = word(rest);
        let (stride, rest) = word(rest);
        if found.parse() != Ok(number) {
            return Err("Invalid .gdi track number".into());
        }
        let (name, offset) = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split_once('"').ok_or("Invalid .gdi filename")?
        } else {
            word(rest)
        };
        let file = beside(path, name)?;
        let first = first.parse().map_err(|_| "Invalid .gdi track address")?;
        let stride: u64 = stride.parse().map_err(|_| "Invalid .gdi sector size")?;
        let offset: u64 = offset
            .trim()
            .parse()
            .map_err(|_| "Invalid .gdi file offset")?;
        let header = match (kind, stride) {
            ("0", 2352) => continue,
            ("4", 2048) => 0,
            ("4", 2352) => 16,
            _ => return Err("Unsupported .gdi track type".into()),
        };
        let size = regular(&file)?;
        let count = size.checked_sub(offset).ok_or("Truncated .gdi track")? / stride;
        tracks.push(DataTrack {
            path: file,
            number,
            first,
            offset,
            frames: count,
            stride,
            header,
        });
    }
    // A shared track file may have another track after this one.
    bound_tracks(&mut tracks)?;
    Ok(tracks)
}

fn word(line: &str) -> (&str, &str) {
    let at = line.find(char::is_whitespace).unwrap_or(line.len());
    (&line[..at], line[at..].trim_start())
}

fn bound_tracks(tracks: &mut [DataTrack]) -> Result<(), String> {
    for index in 0..tracks.len().saturating_sub(1) {
        let end = tracks[index + 1].first;
        let here = &mut tracks[index];
        let count = end
            .checked_sub(here.first)
            .filter(|n| *n > 0)
            .ok_or("Unordered disc tracks")?;
        here.frames = here.frames.min(u64::from(count));
    }
    Ok(())
}

pub(crate) fn chd(path: &Path) -> Result<Vec<DataTrack>, String> {
    let length = regular(path)?;
    let mut file = File::open(path).map_err(|_| "Cannot open .chd")?;
    let mut head = [0; 124];
    file.read_exact(&mut head).map_err(|_| "Truncated .chd")?;
    let be32 = |at| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
    let be64 = |at| u64::from_be_bytes(head[at..at + 8].try_into().unwrap());
    if &head[..8] != b"MComprHD" || be32(8) != 124 || be32(12) != 5 || be32(60) != 2448 {
        return Err("Unsupported CD .chd".into());
    }
    let stride = u64::from(be32(60));
    let mut metadata = be64(48);
    let mut packed = 0u64;
    let mut logical = 0u32;
    let mut expected = 1u32;
    let mut tracks = Vec::new();
    for _ in 0..MAX_METADATA {
        if metadata == 0 {
            return Ok(tracks);
        }
        if metadata < head.len() as u64 || metadata > length.saturating_sub(16) {
            return Err("Invalid .chd metadata offset".into());
        }
        file.seek(SeekFrom::Start(metadata))
            .map_err(|_| "Cannot read .chd metadata")?;
        let mut entry = [0; 16];
        file.read_exact(&mut entry)
            .map_err(|_| "Truncated .chd metadata")?;
        metadata = u64::from_be_bytes(entry[8..].try_into().unwrap());
        let gd = matches!(&entry[..4], b"CHGD" | b"CHGT");
        if !gd && !matches!(&entry[..4], b"CHTR" | b"CHT2") {
            continue;
        }
        let size = (u32::from_be_bytes(entry[4..8].try_into().unwrap()) & 0x00ff_ffff) as usize;
        let mut text = [0; 256];
        let buf = text
            .get_mut(..size)
            .ok_or("Oversized .chd track metadata")?;
        file.read_exact(buf)
            .map_err(|_| "Truncated .chd track metadata")?;
        let text = std::str::from_utf8(buf)
            .map_err(|_| "Invalid .chd track metadata")?
            .trim_end_matches('\0');
        let field = |key| text.split_whitespace().find_map(|s| s.strip_prefix(key));
        let number = || field("TRACK:")?.parse::<u32>().ok();
        let frames: u32 = field("FRAMES:")
            .and_then(|n| n.parse().ok())
            .filter(|n| *n > 0)
            .ok_or("Invalid .chd track size")?;
        if number() != Some(expected) || expected > MAX_TRACKS as u32 {
            return Err("Unordered .chd tracks".into());
        }
        let pregap = field("PREGAP:")
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0);
        let stored = field("PGTYPE:").is_some_and(|kind| kind.starts_with('V'));
        let in_file = if stored { pregap } else { 0 };
        let data = frames.checked_sub(in_file).ok_or("Invalid .chd pregap")?;
        let first = if gd && expected == 3 {
            GD_START
        } else {
            logical
                .checked_add(pregap)
                .ok_or("Invalid .chd track address")?
        };
        let header = match field("TYPE:") {
            Some("MODE1" | "MODE2_FORM1") => Some(0),
            Some("MODE1_RAW") => Some(16),
            Some("MODE2" | "MODE2_FORM_MIX") => Some(8),
            Some("MODE2_RAW") => Some(24),
            Some("AUDIO") => None,
            _ => return Err("Unsupported .chd track type".into()),
        };
        if let Some(header) = header {
            tracks.push(DataTrack {
                path: path.to_path_buf(),
                number: expected,
                first,
                offset: (packed + u64::from(in_file)) * stride,
                frames: u64::from(data),
                stride,
                header,
            });
        }
        let postgap = field("POSTGAP:")
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0);
        logical = first
            .checked_add(data)
            .and_then(|n| n.checked_add(postgap))
            .ok_or("Invalid .chd track address")?;
        packed += u64::from(frames).next_multiple_of(4);
        expected += 1;
    }
    Err("Too many .chd metadata entries".into())
}
