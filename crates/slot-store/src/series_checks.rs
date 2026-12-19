//! The automatic collections the player ticked (`Config/series.txt`): one name a line, a
//! series as `data/series.txt` names it, Finished as the reserved line `Finished Games`.
//! A line slot does not know is kept as it is, so a series a later table drops comes back
//! ticked when it returns; no file means nothing ticked.

use std::path::{Path, PathBuf};

use crate::atomic::atomic_write;

/// The line that ticks the Finished shelf.
pub const FINISHED_CHECK: &str = "Finished Games";

const SERIES_CHECKS_FILE: &str = "series.txt";
/// Past this many lines the rest of the file is ignored (a series table has a few hundred).
const SERIES_CHECKS_MAX: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesChecks {
    lines: Vec<String>,
}

fn checks_path(root: &Path) -> PathBuf {
    root.join("Config").join(SERIES_CHECKS_FILE)
}

impl SeriesChecks {
    pub fn read(root: &Path) -> SeriesChecks {
        let text = std::fs::read_to_string(checks_path(root)).unwrap_or_default();
        SeriesChecks::parse(&text)
    }

    pub fn parse(text: &str) -> SeriesChecks {
        let mut lines: Vec<String> = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if lines.len() >= SERIES_CHECKS_MAX {
                break;
            }
            if !lines.iter().any(|l| l == line) {
                lines.push(line.to_string());
            }
        }
        SeriesChecks { lines }
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// Written whole through a temporary file; left alone when nothing changed.
    pub fn write(&self, root: &Path) -> std::io::Result<()> {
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
