//! The automatic collections the player ticked (`Config/series.txt`): one name a line, a
//! series as `data/series.txt` names it, Finished as the reserved line `Finished Games` (and the
//! statuses as `To Try Games`, `Playing Games` and `On Hold Games`).
//! A line slot does not know is kept as it is, so a series a later table drops comes back
//! ticked when it returns; no file means nothing ticked, unless `migrate` ticks Finished for a
//! card that already has Finished marks (the hand-made Finished collection it replaces).

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::atomic::atomic_write;

/// The line that ticks the Finished shelf.
pub const FINISHED_CHECK: &str = "Finished Games";

const SERIES_CHECKS_FILE: &str = "series.txt";
/// Past this many lines the rest of the file is ignored (a series table has a few hundred).
const SERIES_CHECKS_MAX: usize = 4096;
/// Past this many bytes the rest of the file is not read.
const SERIES_CHECKS_BYTES: u64 = 256 * 1024;
/// A longer line is no series name: dropped.
const SERIES_LINE_MAX: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesChecks {
    lines: Vec<String>,
    /// The file was not read exactly as it is (unreadable, past the size cap, not UTF-8, a
    /// line too long or too many lines): it is never written over.
    unread: bool,
    /// There was no file to read.
    absent: bool,
    /// The player ticked or unticked a line: the file is written, even empty.
    touched: bool,
}

fn checks_path(root: &Path) -> PathBuf {
    root.join("Config").join(SERIES_CHECKS_FILE)
}

impl SeriesChecks {
    /// The ticks as the file has them. A file that cannot be taken exactly as it is (bytes
    /// that are not UTF-8, longer than the cap, a line too long, too many lines) still gives
    /// the ticks it can, but is never written over: the player's file is never altered.
    pub fn read(root: &Path) -> SeriesChecks {
        let mut bytes = Vec::new();
        let read = std::fs::File::open(checks_path(root))
            .and_then(|f| f.take(SERIES_CHECKS_BYTES + 1).read_to_end(&mut bytes));
        match read {
            Ok(_) => {
                let cut = bytes.len() as u64 > SERIES_CHECKS_BYTES;
                if cut {
                    // The last line read is only part of one.
                    let end = bytes[..SERIES_CHECKS_BYTES as usize]
                        .iter()
                        .rposition(|b| *b == b'\n')
                        .map_or(0, |at| at + 1);
                    bytes.truncate(end);
                }
                let text = String::from_utf8_lossy(&bytes);
                let altered = matches!(text, std::borrow::Cow::Owned(_));
                let mut checks = SeriesChecks::parse(&text);
                checks.unread |= cut || altered;
                checks
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SeriesChecks {
                absent: true,
                ..SeriesChecks::default()
            },
            Err(_) => SeriesChecks {
                unread: true,
                ..SeriesChecks::default()
            },
        }
    }

    pub fn parse(text: &str) -> SeriesChecks {
        let mut lines: Vec<String> = Vec::new();
        let mut unread = false;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if line.len() > SERIES_LINE_MAX {
                unread = true;
                continue;
            }
            if lines.len() >= SERIES_CHECKS_MAX {
                unread = true;
                break;
            }
            if !lines.iter().any(|l| l == line) {
                lines.push(line.to_string());
            }
        }
        SeriesChecks {
            lines,
            unread,
            ..SeriesChecks::default()
        }
    }

    /// A card with no `Config/series.txt` and Finished marks keeps its Finished shelf: Finished
    /// is ticked, in memory only; nothing is written until the player ticks or unticks a line.
    pub fn migrate(&mut self, has_finished: bool) {
        if self.absent && has_finished && !self.touched && self.lines.is_empty() {
            self.lines.push(FINISHED_CHECK.to_string());
        }
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// Written whole through a temporary file; left alone when nothing changed. Once the player
    /// ticked or unticked a line, a missing file is written even empty: an untick then holds.
    pub fn write(&self, root: &Path) -> std::io::Result<()> {
        if self.unread {
            return Err(std::io::Error::other(
                "Config/series.txt could not be read: left as it is",
            ));
        }
        let path = checks_path(root);
        let text = self.text();
        let same = match std::fs::read(&path) {
            Ok(old) => old == text.as_bytes(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => text.is_empty() && !self.touched,
            // Present but unreadable now: never written over.
            Err(e) => return Err(e),
        };
        if same {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        atomic_write(&path, text.as_bytes())
    }

    pub fn is_checked(&self, name: &str) -> bool {
        self.lines.iter().any(|l| l == name)
    }

    /// Ticks `name`, or takes the tick off; true when it is now ticked.
    pub fn toggle(&mut self, name: &str) -> bool {
        self.touched = true;
        match self.lines.iter().position(|l| l == name) {
            Some(at) => {
                self.lines.remove(at);
                false
            }
            None => {
                self.lines.push(name.to_string());
                true
            }
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}
