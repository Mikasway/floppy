//! What is known of a download cut short, kept beside it in `Cache/romm` so that the next try
//! asks only for the rest.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ureq::http::HeaderMap;

#[derive(Debug, PartialEq)]
pub(super) struct Kept {
    /// Where on the server the game came from.
    path: String,
    total: u64,
    /// What the server names this very content by.
    validator: String,
}

impl Kept {
    /// What to remember of a whole answer, when the server can be asked for the rest of it.
    pub fn of(path: &str, total: Option<u64>, headers: &HeaderMap) -> Option<Kept> {
        Some(Kept {
            path: path.to_string(),
            total: total?,
            validator: validator(headers)?,
        })
    }

    /// What was kept for `part`, and the byte to go on from.
    pub fn read(part: &Path, path: &str) -> Option<(Kept, u64)> {
        let text = fs::read_to_string(note(part)).ok()?;
        let mut lines = text.lines();
        let kept = Kept {
            total: lines.next()?.parse().ok()?,
            validator: lines.next()?.to_string(),
            path: lines.next()?.to_string(),
        };
        let len = fs::metadata(part).ok()?.len();
        // With nothing left to ask for, its last byte is: a server refuses an empty range.
        let from = len.min(kept.total.checked_sub(1)?);
        (kept.path == path && len <= kept.total && from > 0).then_some((kept, from))
    }

    pub fn write(&self, part: &Path) -> io::Result<()> {
        let text = format!("{}\n{}\n{}\n", self.total, self.validator, self.path);
        fs::write(note(part), text)
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn validator(&self) -> &str {
        &self.validator
    }

    /// Whether a partial answer is the rest of this content, from `from` to its end.
    pub fn goes_on(&self, from: u64, headers: &HeaderMap) -> bool {
        let Kept { total, .. } = self;
        let range = format!("bytes {from}-{}/{total}", total - 1);
        text(headers, "content-range") == Some(&range)
            && length(headers).is_none_or(|len| len == total - from)
            && validator(headers).map_or(!self.validator.starts_with('"'), |v| v == self.validator)
    }
}

/// An `ETag` that stands for the exact bytes, else the date.
fn validator(headers: &HeaderMap) -> Option<String> {
    text(headers, "etag")
        .filter(|tag| tag.starts_with('"'))
        .or_else(|| text(headers, "last-modified"))
        .map(str::to_string)
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

pub(super) fn length(headers: &HeaderMap) -> Option<u64> {
    text(headers, "content-length")?.parse().ok()
}

fn note(part: &Path) -> PathBuf {
    part.with_extension("resume")
}

pub(super) fn forget(part: &Path) {
    let _ = fs::remove_file(part);
    let _ = fs::remove_file(note(part));
}

/// Leaves `part` only when the next try can go on from it.
pub(super) fn forget_if_useless(part: &Path) {
    if !note(part).exists() {
        forget(part);
    }
}
