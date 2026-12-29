//! Where the label of a game comes from. Each picture Floppy makes, or is sent by the page, is
//! noted by its content in `Config/label_sources.txt`: a game renamed keeps its picture's origin,
//! and a file changed by hand has none. What is not noted is unknown, never guessed.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use slot_ui::house_label::{label_tag, LabelTag};

pub const NOTES: &str = "Config/label_sources.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Sent by the player from the page.
    Player,
    /// The title written on the console.
    Title,
    /// Floppy's own set: ScreenScraper's scans.
    Floppy,
    /// The Slot art set.
    Slot,
    LaunchBox,
    Libretro,
}

const NAMES: [(Source, &str); 6] = [
    (Source::Player, "player"),
    (Source::Title, "title"),
    (Source::Floppy, "floppy-art"),
    (Source::Slot, "slot"),
    (Source::LaunchBox, "launchbox"),
    (Source::Libretro, "libretro"),
];

impl Source {
    pub fn name(self) -> &'static str {
        NAMES.iter().find(|(s, _)| *s == self).expect("all are named").1
    }

    pub fn parse(name: &str) -> Option<Source> {
        NAMES.iter().find(|(_, n)| *n == name).map(|(s, _)| *s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    pub source: Source,
    /// Codes of [`REGIONS`], `us,eu` for two.
    pub region: Option<String>,
}

/// The regions the sources name: the set by a code, the others by a word after the title.
#[rustfmt::skip]
const REGIONS: [(&str, &str); 17] = [
    ("jp", "Japan"), ("us", "USA"), ("eu", "Europe"), ("wor", "World"), ("fr", "France"),
    ("de", "Germany"), ("sp", "Spain"), ("uk", "UK"), ("br", "Brazil"), ("asi", "Asia"),
    ("it", "Italy"), ("kr", "Korea"), ("au", "Australia"), ("ca", "Canada"), ("se", "Sweden"),
    ("cn", "China"), ("nl", "Netherlands"),
];

/// A region's code, when it is one the page can name.
pub fn region_code(code: &str) -> Option<String> {
    REGIONS.iter().find(|(c, _)| *c == code).map(|(c, _)| c.to_string())
}

/// The region in a picture's name, `Title (USA, Europe) (Rev 1)`.
pub fn region_named(name: &str) -> Option<String> {
    name.split('(').skip(1).find_map(|rest| {
        let codes: Option<Vec<&str>> = rest
            .split(')')
            .next()?
            .split(',')
            .map(|word| REGIONS.iter().find(|(_, n)| *n == word.trim()).map(|(c, _)| *c))
            .collect();
        codes.map(|c| c.join(","))
    })
}

/// A picture's name: what it holds, whatever its file is called.
pub fn id(picture: &[u8]) -> String {
    format!("{:08x}-{:x}", crc32fast::hash(picture), picture.len())
}

static ONE: Mutex<()> = Mutex::new(());

fn line_of<'a>(notes: &'a str, id: &str) -> Option<(&'a str, &'a str)> {
    notes.lines().rev().find_map(|line| {
        let mut parts = line.split('\t');
        (parts.next() == Some(id)).then_some(())?;
        Some((parts.next()?, parts.next()?))
    })
}

/// A byte spoilt by a power loss costs its own line, not the others.
fn read(root: &Path) -> String {
    let bytes = std::fs::read(root.join(NOTES)).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Notes where `picture` was taken. One that cannot be noted is only unknown later.
pub fn note(root: &Path, picture: &[u8], source: Source, region: Option<&str>) {
    let (id, region) = (id(picture), region.unwrap_or_default());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let path = root.join(NOTES);
    let notes = read(root);
    if line_of(&notes, &id) == Some((source.name(), region)) || !root.is_dir() {
        return;
    }
    // A line cut by a power loss must not swallow the next.
    let cut = if notes.is_empty() || notes.ends_with('\n') { "" } else { "\n" };
    let line = format!("{cut}{id}\t{}\t{region}\n", source.name());
    let done = std::fs::create_dir_all(root.join("Config"))
        .and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(&path))
        .and_then(|mut file| file.write_all(line.as_bytes()));
    if let Err(e) = done {
        eprintln!("slot: {NOTES}: {e}");
    }
}

/// Where `picture` comes from, None when nothing says it.
pub fn of(root: &Path, picture: &[u8]) -> Option<Origin> {
    let notes = read(root);
    if let Some((source, region)) = line_of(&notes, &id(picture)) {
        return Some(Origin {
            source: Source::parse(source)?,
            region: (!region.is_empty()).then(|| region.to_string()),
        });
    }
    // The console signs the titles it writes.
    matches!(label_tag(picture), Some(LabelTag::Text(_))).then_some(Origin {
        source: Source::Title,
        region: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_known_by_what_it_holds_and_any_other_is_unknown() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(of(d.path(), b"a"), None);
        note(d.path(), b"a", Source::Floppy, Some("us"));
        note(d.path(), b"b", Source::Slot, None);
        let origin = |source, region: Option<&str>| {
            Some(Origin { source, region: region.map(String::from) })
        };
        assert_eq!(of(d.path(), b"a"), origin(Source::Floppy, Some("us")));
        assert_eq!(of(d.path(), b"b"), origin(Source::Slot, None));
        assert_eq!(of(d.path(), b"changed by hand"), None);
        note(d.path(), b"a", Source::Player, None);
        assert_eq!(of(d.path(), b"a"), origin(Source::Player, None));
    }

    #[test]
    fn a_picture_noted_again_adds_no_line_and_a_cut_line_loses_only_itself() {
        let d = tempfile::tempdir().unwrap();
        note(d.path(), b"a", Source::Slot, None);
        note(d.path(), b"a", Source::Slot, None);
        let file = d.path().join(NOTES);
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 1);
        std::fs::write(&file, [text.as_bytes(), b"0123\tflop\xff"].concat()).unwrap();
        note(d.path(), b"b", Source::LaunchBox, Some("jp"));
        assert_eq!(of(d.path(), b"b").unwrap().source, Source::LaunchBox);
        assert_eq!(of(d.path(), b"a").unwrap().source, Source::Slot);
    }

    #[test]
    fn a_region_is_read_only_where_one_is_named() {
        let named = |name| region_named(name);
        assert_eq!(named("Zelda (France)").as_deref(), Some("fr"));
        assert_eq!(named("Zelda (USA, Europe) (Rev 1)").as_deref(), Some("us,eu"));
        assert_eq!(named("Zelda (Super Game) (Japan)").as_deref(), Some("jp"));
        assert_eq!(named("Zelda (Rev 1)"), None);
        assert_eq!(named("Zelda"), None);
        assert_eq!(region_code("wor").as_deref(), Some("wor"));
        assert_eq!(region_code("<b>"), None);
    }
}
