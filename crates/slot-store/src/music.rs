//! The music on the card: a tape for each folder of `Music/` that holds tracks, `Album/` or
//! `Artist/Album/`, then one for the tracks left loose in `Music/` itself. The player makes the
//! folder, slot never does. Names only: no file is opened here.

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

pub const MUSIC_DIR: &str = "Music";

const EXTENSIONS: [&str; 5] = ["wav", "mp3", "flac", "ogg", "m4a"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub path: PathBuf,
    /// The file's name, as it is said when the file can't be read.
    pub file: String,
    /// The same without its number and its extension.
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    pub dir: PathBuf,
    /// Empty for the loose tracks.
    pub name: String,
    /// The folder over the album's, empty without one.
    pub artist: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Music {
    pub albums: Vec<Album>,
    /// There is more on the card than [`Limits`] lets in.
    pub cut: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub albums: usize,
    pub tracks: usize,
    pub total: usize,
    /// Files and folders of any kind looked at.
    pub entries: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { albums: 500, tracks: 500, total: 5000, entries: 50_000 }
    }
}

pub fn has_music(root: &Path) -> bool {
    root.join(MUSIC_DIR).is_dir()
}

/// Reads the folder. `on` hears the folder being read and the tracks found so far; it answers
/// `false` to stop, which is an error.
pub fn scan_music(
    root: &Path,
    limits: Limits,
    on: &mut dyn FnMut(&str, usize) -> bool,
) -> io::Result<Music> {
    let top = root.join(MUSIC_DIR);
    let mut scan = Scan { limits, on, found: 0, looked: 0, music: Music::default() };
    let (loose, folders) = scan.list(&top)?;
    for (name, dir) in folders {
        // A folder that can't be read is passed over: the others still play.
        let Ok((tracks, inside)) = scan.list(&dir) else {
            continue;
        };
        for (album, dir) in inside {
            if let Ok((tracks, _)) = scan.list(&dir) {
                scan.keep(dir, album, name.clone(), tracks)?;
            }
        }
        scan.keep(dir, name, String::new(), tracks)?;
    }
    scan.keep(top, String::new(), String::new(), loose)?;
    Ok(scan.music)
}

struct Scan<'a> {
    limits: Limits,
    on: &'a mut dyn FnMut(&str, usize) -> bool,
    found: usize,
    looked: usize,
    music: Music,
}

type Named = Vec<(String, PathBuf)>;

impl Scan<'_> {
    /// The tracks of `dir` and the folders in it, each in order.
    fn list(&mut self, dir: &Path) -> io::Result<(Named, Named)> {
        let (mut tracks, mut folders) = (Named::new(), Named::new());
        for entry in std::fs::read_dir(dir)? {
            if self.looked >= self.limits.entries {
                self.music.cut = true;
                break;
            }
            self.looked += 1;
            // The kind of a link is asked of the link: it is neither a file nor a folder.
            let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|k| (e, k))) else {
                continue;
            };
            let name = composed(&entry.file_name().to_string_lossy());
            if name.starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                folders.push((name, entry.path()));
            } else if kind.is_file() && is_track(&name) {
                tracks.push((name, entry.path()));
            }
        }
        for list in [&mut tracks, &mut folders] {
            list.sort_by(|a, b| in_order(&a.0, &b.0));
        }
        Ok((tracks, folders))
    }

    fn keep(&mut self, dir: PathBuf, name: String, artist: String, mut tracks: Named) -> io::Result<()> {
        if !(self.on)(&name, self.found) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if tracks.is_empty() {
            return Ok(());
        }
        let room = self.limits.tracks.min(self.limits.total - self.found);
        self.music.cut |= tracks.len() > room || self.music.albums.len() >= self.limits.albums;
        tracks.truncate(room);
        if tracks.is_empty() || self.music.albums.len() >= self.limits.albums {
            return Ok(());
        }
        self.found += tracks.len();
        let numbered = tracks.len() > 1
            && tracks.iter().all(|(name, _)| name.starts_with(|c: char| c.is_ascii_digit()));
        let tracks = tracks
            .into_iter()
            .map(|(file, path)| Track { title: title_of(&file, numbered), file, path })
            .collect();
        self.music.albums.push(Album { dir, name, artist, tracks });
        match (self.on)("", self.found) {
            true => Ok(()),
            false => Err(io::ErrorKind::Interrupted.into()),
        }
    }
}

/// A letter and its accent in one: a Mac writes them apart, and they would be drawn apart.
pub fn composed(text: &str) -> String {
    text.nfc().collect()
}

fn is_track(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("");
    EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(ext))
}

/// The name without its extension nor its number: `03 - `, `3. `, `1-03 - `. A number with only
/// a space after it may be part of the title: it goes when every track of the tape is `numbered`.
fn title_of(file: &str, numbered: bool) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem).trim();
    let after = |s: &str| -> Option<usize> {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        (1..=3).contains(&digits).then_some(digits)
    };
    let Some(mut at) = after(stem) else {
        return stem.to_string();
    };
    // The disc, then the track.
    if let Some(track) = stem[at..].strip_prefix('-').and_then(after) {
        at += 1 + track;
    }
    let rest = &stem[at..];
    let title = rest.trim_start_matches([' ', '-', '.', '_']);
    let parted = rest[..rest.len() - title.len()].contains(['-', '.', '_']);
    match !title.is_empty() && title.len() < rest.len() && (parted || numbered) {
        true => title.to_string(),
        false => stem.to_string(),
    }
}

/// Letters whatever their case, and each run of digits as the number it is.
fn in_order(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let (Some(&p), Some(&q)) = (x.peek(), y.peek()) else {
            return x.peek().is_some().cmp(&y.peek().is_some()).then_with(|| a.cmp(b));
        };
        let step = if p.is_ascii_digit() && q.is_ascii_digit() {
            let (m, n) = (number(&mut x), number(&mut y));
            m.len().cmp(&n.len()).then(m.cmp(&n))
        } else {
            x.next();
            y.next();
            p.to_lowercase().cmp(q.to_lowercase())
        };
        if step != Ordering::Equal {
            return step;
        }
    }
}

/// The digits at the front without their leading zeros: of two, the longer is the greater.
fn number(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut out = String::new();
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        if c != '0' || !out.is_empty() {
            out.push(c);
        }
    }
    out
}
