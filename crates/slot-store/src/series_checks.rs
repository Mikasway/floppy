//! The automatic collections the player ticked (`Config/series.txt`): one name a line, a
//! series as `data/series.txt` names it, Finished as the reserved line `Finished Games`.
//! A line slot does not know is kept as it is, so a series a later table drops comes back
//! ticked when it returns; no file means nothing ticked.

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
    /// The file was there but could not be read: it is never written over.
    unread: bool,
}

fn checks_path(root: &Path) -> PathBuf {
    root.join("Config").join(SERIES_CHECKS_FILE)
}

impl SeriesChecks {
    /// A byte that is not UTF-8 costs its line, never the others.
    pub fn read(root: &Path) -> SeriesChecks {
        let mut bytes = Vec::new();
        let read = std::fs::File::open(checks_path(root))
            .and_then(|f| f.take(SERIES_CHECKS_BYTES).read_to_end(&mut bytes));
        match read {
            Ok(_) => SeriesChecks::parse(&String::from_utf8_lossy(&bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SeriesChecks::default(),
            Err(_) => SeriesChecks {
                unread: true,
                ..SeriesChecks::default()
            },
        }
    }

    pub fn parse(text: &str) -> SeriesChecks {
        let mut lines: Vec<String> = Vec::new();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && l.len() <= SERIES_LINE_MAX)
        {
            if lines.len() >= SERIES_CHECKS_MAX {
                break;
            }
            if !lines.iter().any(|l| l == line) {
                lines.push(line.to_string());
            }
        }
        SeriesChecks {
            lines,
            unread: false,
        }
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// Written whole through a temporary file; left alone when nothing changed.
    pub fn write(&self, root: &Path) -> std::io::Result<()> {
        if self.unread {
            return Err(std::io::Error::other(
                "Config/series.txt could not be read: left as it is",
            ));
        }
        let path = checks_path(root);
        let text = self.text();
        if std::fs::read(&path).map_or(text.is_empty(), |old| old == text.as_bytes()) {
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
