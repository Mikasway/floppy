//! The tape on its way into the boombox and out of it: three pictures each, for the eye alone. The
//! sound does not wait for them, and no key does.

use slot_input::Millis;
use slot_ui::music::WAY_IN;

const STEP_MS: Millis = 200;
pub(super) const WAY_MS: Millis = STEP_MS * WAY_IN.len() as Millis;

/// How far over its place the tape is, `ms` after it was put in. `None` once the door is shut.
pub(super) fn coming_in(ms: Millis) -> Option<i32> {
    WAY_IN.get((ms / STEP_MS) as usize).copied()
}

/// The same after eject. `None` once it is out.
pub(super) fn going_out(ms: Millis) -> Option<i32> {
    WAY_IN.iter().rev().nth((ms / STEP_MS) as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_out_the_way_it_came_in() {
        let at = |way: fn(Millis) -> Option<i32>| [0, STEP_MS, 2 * STEP_MS, WAY_MS].map(way);
        assert_eq!(at(coming_in), [Some(62), Some(28), Some(0), None]);
        assert_eq!(at(going_out), [Some(0), Some(28), Some(62), None]);
    }
}
