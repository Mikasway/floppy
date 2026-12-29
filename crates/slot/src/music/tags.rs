//! What a music file says of itself: its title, who plays it and how long it is. The file is not
//! trusted: a text is cut and cleaned, a length out of all measure is no length.

use symphonia::core::formats::{FormatReader, Track};
use symphonia::core::meta::StandardTag;

use slot_store::music::composed;

/// Letters kept of a title or of a name: about what a file's own name can hold.
const LETTERS_MAX: usize = 200;
const LENGTH_MAX_MS: u64 = 100 * 3600 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub ms: Option<u64>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

impl About {
    /// What was not said yet.
    pub fn fill(&mut self, other: About) {
        self.ms = self.ms.or(other.ms);
        self.title = self.title.take().or(other.title);
        self.artist = self.artist.take().or(other.artist);
    }
}

/// What symphonia knows of the track.
pub fn about(format: &mut dyn FormatReader, track: &Track) -> About {
    let told = track.time_base.zip(track.duration).or_else(|| {
        let whole = format.media_info();
        whole.time_base.zip(whole.duration)
    });
    let ms = told.and_then(|(base, length)| base.calc_duration(length)).map(|time| time.as_millis());
    let ms = ms.and_then(|ms| u64::try_from(ms).ok()).filter(|ms| (1..=LENGTH_MAX_MS).contains(ms));
    let mut about = About { ms, ..About::default() };
    let mut log = format.metadata();
    while let Some(tags) = log.current() {
        for tag in &tags.media.tags {
            let (into, text) = match &tag.std {
                Some(StandardTag::TrackTitle(text)) => (&mut about.title, text),
                Some(StandardTag::Artist(text)) => (&mut about.artist, text),
                _ => continue,
            };
            if into.is_none() {
                *into = clean(text);
            }
        }
        if log.pop().is_none() {
            break;
        }
    }
    about
}

/// One line that can be drawn, `None` when nothing is left of it.
pub fn clean(text: &str) -> Option<String> {
    let seen = |c: &char| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let line = text.chars().take(4 * LETTERS_MAX).map(|c| if c.is_control() { ' ' } else { c });
    let line: String = composed(&line.filter(seen).collect::<String>()).chars().take(LETTERS_MAX).collect();
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_string())
}
