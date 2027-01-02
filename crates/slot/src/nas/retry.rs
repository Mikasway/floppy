//! When an automatic copy that failed is tried again: later each time, never at once.

const FIRST: u64 = 15 * 60;
const LONGEST: u64 = 4 * 3600;

/// The time of the next try, in seconds since 1970, after this many failures in a row.
pub fn at(now: u64, failures: u32) -> u64 {
    now + (FIRST << failures.saturating_sub(1).min(4)).min(LONGEST)
}

/// Whether that time is still to come. Further off than any wait, the clock went back.
pub fn waiting(at: u64, now: u64) -> bool {
    at > now && at - now <= LONGEST
}

/// When the shelf asks again, from what the book says. Never sooner than the first wait for a
/// book that could not be written, or the shelf would try on every frame.
pub fn wake(at: u64, now: u64) -> Option<u64> {
    (at != 0).then(|| if waiting(at, now) { at } else { now + FIRST })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_wait_is_longer_up_to_four_hours() {
        let waits: Vec<_> = (1..8).map(|n| at(1000, n) - 1000).collect();
        assert_eq!(waits, [900, 1800, 3600, 7200, 14400, 14400, 14400]);
        assert!(waiting(at(1000, u32::MAX), 1000));
    }

    #[test]
    fn a_clock_set_back_does_not_hold_the_copy() {
        assert!(waiting(2000, 1999));
        assert!(!waiting(2000, 2000));
        assert!(!waiting(1_800_000_000, 1000));
    }

    #[test]
    fn a_time_already_past_is_not_asked_for_on_every_frame() {
        assert_eq!(wake(0, 5000), None);
        assert_eq!(wake(5600, 5000), Some(5600));
        assert_eq!(wake(4000, 5000), Some(5900));
    }
}
