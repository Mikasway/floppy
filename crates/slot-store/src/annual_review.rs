use std::io;
use std::path::Path;
use std::sync::Mutex;

use crate::slot_state::{platform_key, recent_value};
use crate::{
    atomic_write, civil_from_days, list_bytes, play_date, Platform, Recent, CONFIG_DIR, LIST_MAX,
};

const FILE: &str = "year-review.txt";
const SECONDS_PER_DAY: i64 = 86_400;
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnnualTime {
    pub year: i64,
    pub platform: Platform,
    pub secs: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnnualFinish {
    pub year: i64,
    pub game: Recent,
}

#[derive(Debug, Eq, PartialEq)]
pub struct AnnualReview {
    pub enabled: bool,
    pub times: Vec<AnnualTime>,
    pub finished: Vec<AnnualFinish>,
}

impl Default for AnnualReview {
    fn default() -> Self {
        Self {
            enabled: true,
            times: Vec::new(),
            finished: Vec::new(),
        }
    }
}

pub fn review_year(utc: i64) -> Option<i64> {
    (play_date(utc) != 0).then(|| civil_from_days(utc.div_euclid(SECONDS_PER_DAY)).0)
}

fn valid_year(text: &str) -> Option<i64> {
    let year = text.parse().ok()?;
    (2024..2100).contains(&year).then_some(year)
}

fn decode(text: &str) -> Option<AnnualReview> {
    let mut lines = text.lines();
    let enabled = match lines.next()? {
        "1 on" => true,
        "1 off" => false,
        _ => return None,
    };
    let mut review = AnnualReview {
        enabled,
        ..AnnualReview::default()
    };
    for line in lines {
        let (kind, fields) = line.split_once(' ')?;
        let (year, rest) = fields.split_once(' ')?;
        let year = valid_year(year)?;
        match kind {
            "time" => {
                let (tag, secs) = rest.split_once(' ')?;
                let platform = Platform::ALL
                    .into_iter()
                    .find(|p| platform_key(*p) == tag)?;
                review.add_time(AnnualTime {
                    year,
                    platform,
                    secs: secs.parse().ok()?,
                });
            }
            "done" => {
                let game = recent_value(rest)?;
                review.mark(game, Some(year));
            }
            _ => return None,
        }
    }
    Some(review)
}

impl AnnualReview {
    pub fn read(root: &Path) -> io::Result<Self> {
        let Some(bytes) = list_bytes(&root.join(CONFIG_DIR).join(FILE))? else {
            return Ok(Self::default());
        };
        std::str::from_utf8(&bytes)
            .ok()
            .and_then(decode)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid year review"))
    }

    pub fn set_enabled(root: &Path, enabled: bool) -> io::Result<()> {
        Self::update(root, |review| review.enabled = enabled)
    }

    pub fn write_time(root: &Path, times: &[AnnualTime]) -> io::Result<()> {
        Self::update(root, |review| {
            if review.enabled {
                times.iter().copied().for_each(|time| review.add_time(time));
            }
        })
    }

    pub fn write_finish(root: &Path, game: Recent, year: Option<i64>) -> io::Result<()> {
        Self::update(root, |review| {
            if review.enabled {
                review.mark(game, year);
            }
        })
    }

    fn mark(&mut self, game: Recent, year: Option<i64>) {
        self.finished.retain(|entry| entry.game != game);
        if let Some(year) = year {
            self.finished.push(AnnualFinish { year, game });
        }
    }

    fn add_time(&mut self, time: AnnualTime) {
        let matches =
            |old: &&mut AnnualTime| old.platform == time.platform && old.year == time.year;
        if let Some(old) = self.times.iter_mut().find(matches) {
            old.secs = old.secs.saturating_add(time.secs);
        } else {
            self.times.push(time);
        }
    }

    fn update(root: &Path, apply: impl FnOnce(&mut Self)) -> io::Result<()> {
        let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let before = Self::read(root)?;
        let mut next = Self {
            enabled: before.enabled,
            times: before.times.clone(),
            finished: before.finished.clone(),
        };
        apply(&mut next);
        if before == next {
            return Ok(());
        }
        let mut text = if next.enabled { "1 on\n" } else { "1 off\n" }.to_owned();
        for entry in next.times {
            text.push_str(&format!(
                "time {} {} {}\n",
                entry.year,
                platform_key(entry.platform),
                entry.secs
            ));
        }
        for entry in next.finished {
            text.push_str(&format!(
                "done {} {}/{}\n",
                entry.year,
                platform_key(entry.game.platform),
                entry.game.stem
            ));
        }
        if text.len() as u64 > LIST_MAX || decode(&text).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid year review",
            ));
        }
        atomic_write(&root.join(CONFIG_DIR).join(FILE), text.as_bytes())
    }
}
