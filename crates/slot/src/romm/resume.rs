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
    /// The `ETag` and the date the server gave with it. One of them at least names this very
    /// content, see [`Kept::validator`].
    tag: Option<String>,
    date: Option<String>,
}

impl Kept {
    /// What to remember of a whole answer, when the server can be asked for the rest of it.
    pub fn of(path: &str, total: Option<u64>, headers: &HeaderMap) -> Option<Kept> {
        let said = |name| text(headers, name).map(str::to_string);
        let kept = Kept {
            path: path.to_string(),
            total: total?,
            tag: said("etag"),
            date: said("last-modified"),
        };
        kept.validator().is_some().then_some(kept)
    }

    /// What was kept for `part`, and the byte to go on from.
    pub fn read(part: &Path, path: &str) -> Option<(Kept, u64)> {
        let text = fs::read_to_string(note(part)).ok()?;
        let mut lines = text.lines();
        let total = lines.next()?.parse().ok()?;
        let mut said = || Some(Some(lines.next()?.to_string()).filter(|line| !line.is_empty()));
        let kept = Kept {
            total,
            tag: said()?,
            date: said()?,
            path: said()??,
        };
        let len = fs::metadata(part).ok()?.len();
        // With nothing left to ask for, its last byte is: a server refuses an empty range.
        let from = len.min(kept.total.checked_sub(1)?);
        (kept.path == path && len <= kept.total && from > 0).then_some((kept, from))
    }

    pub fn write(&self, part: &Path) -> io::Result<()> {
        let or_empty = |said: &Option<String>| said.clone().unwrap_or_default();
        let (tag, date) = (or_empty(&self.tag), or_empty(&self.date));
        let text = format!("{}\n{tag}\n{date}\n{}\n", self.total, self.path);
        fs::write(note(part), text)
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    /// What to ask for the rest with: an `ETag` that stands for the exact bytes, else the date.
    pub fn validator(&self) -> Option<&str> {
        let strong = self.tag.as_deref().filter(|tag| tag.starts_with('"'));
        strong.or(self.date.as_deref())
    }

    /// Whether a partial answer is the rest of this content, from `from` to its end.
    pub fn goes_on(&self, from: u64, headers: &HeaderMap) -> bool {
        let Kept { total, .. } = self;
        let range = format!("bytes {from}-{}/{total}", total - 1);
        text(headers, "content-range") == Some(&range)
            && length(headers).is_none_or(|len| len == total - from)
            && self.is_named_by(headers)
    }

    /// The tag must be said again, and be the same. The date may be left out, as the standard
    /// allows, but not differ. Bytes are compared: a value that is no text is still another one.
    fn is_named_by(&self, headers: &HeaderMap) -> bool {
        let said = |name| headers.get(name).map(|value| value.as_bytes());
        let same_date = match (said("last-modified"), &self.date) {
            (Some(now), Some(then)) => now == then.as_bytes(),
            _ => true,
        };
        said("etag") == self.tag.as_deref().map(str::as_bytes) && same_date
    }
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
