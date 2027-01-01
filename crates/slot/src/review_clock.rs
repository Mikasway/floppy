use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use slot_store::{review_year, AnnualReview, AnnualTime, Platform};

pub(crate) struct ReviewClock {
    enabled: bool,
    owed: HashMap<(i64, Platform), Duration>,
}

impl Default for ReviewClock {
    fn default() -> Self {
        Self {
            enabled: true,
            owed: HashMap::new(),
        }
    }
}

impl ReviewClock {
    pub(crate) fn read(&mut self, root: &Path) {
        self.enabled = AnnualReview::read(root).is_ok_and(|review| review.enabled);
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn change(&mut self, root: &Path) -> std::io::Result<()> {
        AnnualReview::set_enabled(root, !self.enabled)?;
        self.enabled = !self.enabled;
        if !self.enabled {
            self.owed.clear();
        }
        Ok(())
    }

    pub(crate) fn record(&mut self, platform: Platform, utc: i64, elapsed: Duration) {
        if self.enabled && !elapsed.is_zero() {
            if let Some(year) = review_year(utc) {
                *self.owed.entry((year, platform)).or_default() += elapsed;
            }
        }
    }

    pub(crate) fn owed(&self) -> Vec<AnnualTime> {
        self.owed
            .iter()
            .filter_map(|(&(year, platform), time)| {
                let secs = time.as_secs();
                (secs != 0).then_some(AnnualTime {
                    year,
                    platform,
                    secs,
                })
            })
            .collect()
    }

    pub(crate) fn paid(&mut self, times: &[AnnualTime]) {
        for entry in times {
            if let Some(owed) = self.owed.get_mut(&(entry.year, entry.platform)) {
                *owed = owed.saturating_sub(Duration::from_secs(entry.secs));
            }
        }
        self.owed.retain(|_, remaining| !remaining.is_zero());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dated_play_is_counted_and_retries_only_the_unpaid_seconds() {
        let mut clock = ReviewClock::default();
        for (utc, secs) in [(0, 20), (1_735_689_599, 2), (1_735_689_600, 5)] {
            clock.record(Platform::Gba, utc, Duration::from_secs(secs));
        }
        let pending = clock.owed();
        assert_eq!(pending.len(), 2);
        assert!(pending.contains(&AnnualTime {
            year: 2024,
            platform: Platform::Gba,
            secs: 2
        }));
        assert!(pending.contains(&AnnualTime {
            year: 2025,
            platform: Platform::Gba,
            secs: 5
        }));
        clock.record(Platform::Gba, 1_735_689_601, Duration::from_secs(3));
        clock.paid(&pending);
        assert_eq!(
            clock.owed(),
            vec![AnnualTime {
                year: 2025,
                platform: Platform::Gba,
                secs: 3
            }]
        );
    }
}
