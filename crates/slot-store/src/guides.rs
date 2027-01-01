use std::path::{Path, PathBuf};

use crate::config::CONFIG_DIR;
use crate::platform::Platform;
use crate::scan::listing;

pub const GUIDES_DIR: &str = "Guides";
pub const GUIDE_SPOTS_FILE: &str = "guides.txt";

/// The most a guide weighs, in bytes: the longest ones known are under 2 MB.
pub const GUIDE_MAX: u64 = 4 * 1024 * 1024;

const TAB: usize = 8;

/// 0x80 to 0x9F, the only bytes Windows-1252 and Latin-1 read differently.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9f => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => byte as char,
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct GuideSpot {
    pub line: u32,
    pub col: u32,
    pub zoom: u8,
    pub wrap: bool,
    /// The line of the page the player marked.
    pub mark: Option<u32>,
}

pub fn find_guide(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(GUIDES_DIR).join(platform.dir_name());
    listing(&dir)
        .get(&format!("{stem}.txt").to_lowercase())
        .map(|name| dir.join(name))
}

/// The guide's lines. An error when it is a link, no plain file, too big, empty or not text.
pub fn read_guide(path: &Path) -> std::io::Result<Vec<String>> {
    let refused = |why| Err(std::io::Error::new(std::io::ErrorKind::InvalidData, why));
    if std::fs::symlink_metadata(path)?.is_symlink() {
        return refused("a link");
    }
    let bytes = crate::plain_file::read(path, GUIDE_MAX)?;
    if bytes.contains(&0) {
        return refused("not text");
    }
    let lines = decode_guide(&bytes);
    match lines.iter().all(String::is_empty) {
        true => refused("empty"),
        false => Ok(lines),
    }
}

pub fn decode_guide(bytes: &[u8]) -> Vec<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    };
    text.lines().map(expand).collect()
}

fn expand(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut col = 0;
    for ch in line.chars() {
        match ch {
            '\t' => {
                let to = (col / TAB + 1) * TAB;
                out.extend(std::iter::repeat_n(' ', to - col));
                col = to;
            }
            c if c.is_control() => {}
            c => {
                out.push(c);
                col += 1;
            }
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn spot_key(guide: &Path) -> Option<String> {
    let name = guide.file_name()?.to_str()?;
    let dir = guide.parent()?.file_name()?.to_str()?;
    Some(format!("{dir}/{name}"))
}

fn spots_file() -> String {
    format!("{CONFIG_DIR}/{GUIDE_SPOTS_FILE}")
}

pub fn read_guide_spot(root: &Path, guide: &Path) -> Option<GuideSpot> {
    let value = crate::ini::value(root, &spots_file(), &spot_key(guide)?)?;
    let mut parts = value.split_whitespace().map(str::parse::<u32>);
    let (Some(Ok(line)), Some(Ok(col)), Some(Ok(zoom))) =
        (parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    Some(GuideSpot {
        line,
        col,
        zoom: u8::try_from(zoom).ok()?,
        wrap: matches!(parts.next(), Some(Ok(1))),
        mark: parts.next().and_then(Result::ok),
    })
}

pub fn write_guide_spot(root: &Path, guide: &Path, spot: GuideSpot) -> std::io::Result<()> {
    let Some(key) = spot_key(guide) else {
        return Ok(());
    };
    let mark = spot.mark.map(|line| format!(" {line}")).unwrap_or_default();
    let value = format!(
        "{} {} {} {}{mark}",
        spot.line,
        spot.col,
        spot.zoom,
        u32::from(spot.wrap)
    );
    crate::ini::write(root, &spots_file(), &key, &value)
}
