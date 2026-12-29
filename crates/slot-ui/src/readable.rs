//! What the Accessibility page asks of every screen: larger words, opaque grounds, no movement.
//! All off until the app says otherwise, and nothing is then drawn differently.

use std::cell::Cell;

use crate::quick_menu::{QUICK_PITCH, TYPE_DROP};
use crate::text;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Readable {
    pub large: bool,
    pub opaque: bool,
    pub still: bool,
}

/// A list's row with larger words.
pub(crate) const LARGE_PITCH: f32 = 64.0;

thread_local! {
    // The screen is drawn by one thread. A test has its own, and its own settings.
    static ASKED: Cell<Readable> =
        const { Cell::new(Readable { large: false, opaque: false, still: false }) };
}

pub fn set(asked: Readable) {
    ASKED.set(asked);
}

pub fn large() -> bool {
    ASKED.get().large
}

pub fn opaque() -> bool {
    ASKED.get().opaque
}

pub fn still() -> bool {
    ASKED.get().still
}

/// How much larger the larger words are. In pixel mode a font pixel of two dots takes three.
pub(crate) fn zoom() -> f32 {
    if text::pixel() { 1.5 } else { 1.25 }
}

/// The scale of a face of `w` by `h` with `room_w` by `room_h` to grow in, never under 1. The
/// pixel letters have no size in between: all of it, or none.
pub(crate) fn grown(w: f32, h: f32, room_w: f32, room_h: f32) -> f32 {
    // A hair under what fits, for the rounding never to say it does not.
    let fits = (room_w * 0.999 / w.max(1.0)).min(room_h / h.max(1.0));
    match (fits >= zoom(), text::pixel()) {
        (true, _) => zoom(),
        (false, true) => 1.0,
        (false, false) => fits.max(1.0),
    }
}

/// [`grown`] when larger words are asked for, 1 otherwise.
pub fn scale(w: f32, h: f32, room_w: f32, room_h: f32) -> f32 {
    if large() { grown(w, h, room_w, room_h) } else { 1.0 }
}

/// From a list's row to the next.
pub(crate) fn pitch() -> f32 {
    if large() { LARGE_PITCH } else { QUICK_PITCH }
}

/// What a row of `pitch` leaves over a face at its own size, to stay in its middle.
pub(crate) fn lead(pitch: f32) -> f32 {
    (pitch - QUICK_PITCH) / 2.0
}

/// The tallest a row's words get.
pub(crate) fn row_room(pitch: f32) -> f32 {
    pitch - TYPE_DROP
}

/// How dark a veil under words is, `alpha` unless it has to hide all that is behind.
pub fn veil(alpha: f32) -> f32 {
    if opaque() { 1.0 } else { alpha }
}

/// How far a movement is: already there without movement.
pub fn progress(t: f32) -> f32 {
    if still() { 1.0 } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_nothing_changes() {
        assert_eq!(scale(10.0, 10.0, 500.0, 500.0), 1.0);
        assert_eq!((pitch(), lead(pitch())), (QUICK_PITCH, 0.0));
        assert_eq!((veil(0.65), progress(0.3)), (0.65, 0.3));
    }

    #[test]
    fn words_grow_as_far_as_their_room_and_never_shrink() {
        set(Readable { large: true, ..Readable::default() });
        assert_eq!(scale(100.0, 40.0, 500.0, 60.0), 1.25);
        let between = scale(100.0, 40.0, 110.0, 60.0);
        assert!(between > 1.09 && 100.0 * between <= 110.0);
        assert_eq!(scale(100.0, 40.0, 80.0, 60.0), 1.0);
    }
}
