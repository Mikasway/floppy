//! A note's row: the note as it was typed, never in capitals nor translated.

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{note_face, quick_value_face, UndoFace, MENU_PAD, NOTE_WIDEST};

fn turn() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The columns a face draws in: the first and the one past the last.
fn ink(f: &UndoFace) -> (u32, u32) {
    let lit = |x: &u32| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0);
    (
        (0..f.w).find(lit).unwrap(),
        (0..f.w).rev().find(lit).unwrap() + 1,
    )
}

fn in_both(check: impl Fn(bool)) {
    let _turn = turn();
    for pixel in [false, true] {
        set_pixel(pixel);
        check(pixel);
    }
    set_pixel(false);
}

#[test]
fn a_note_keeps_its_letters() {
    in_both(|pixel| {
        let small = note_face("gt7m", false, 500.0);
        assert!(
            small.rgba != note_face("GT7M", false, 500.0).rgba,
            "in capitals, pixel {pixel}"
        );
    });
}

#[test]
fn a_note_is_never_translated() {
    std::env::remove_var("SLOT_LANG");
    in_both(|pixel| {
        set_lang(Lang::En);
        let (note, word) = (
            note_face("Save", true, 500.0),
            quick_value_face("Save", true),
        );
        set_lang(Lang::Fr);
        let same = note_face("Save", true, 500.0).rgba == note.rgba;
        let told = quick_value_face("Save", true).rgba == word.rgba;
        set_lang(Lang::En);
        assert!(same, "translated, pixel {pixel}");
        assert!(!told, "the test is blind: the menu's word did not change");
    });
}

#[test]
fn a_long_note_ends_on_three_dots_inside_its_room() {
    in_both(|pixel| {
        for note in ["W".repeat(80), "i".repeat(200), "a b ".repeat(16_000)] {
            for room in [300.0, 555.0, 635.0] {
                let f = note_face(&note, false, room);
                assert!(
                    f.w <= room as u32 + 2 * MENU_PAD,
                    "{} px in {room}, pixel {pixel}",
                    f.w
                );
                let (left, right) = ink(&f);
                assert!(
                    right - left > room as u32 - 60,
                    "cut too short, pixel {pixel}"
                );
            }
        }
        let f = note_face(&"W".repeat(60_000), true, NOTE_WIDEST);
        assert!(f.w <= NOTE_WIDEST as u32 + 2 * MENU_PAD, "{} px", f.w);
        // The cut is told: not the plain start of the note.
        let (cut, start) = (
            note_face(&"W".repeat(80), false, 300.0),
            note_face("WWW", false, 300.0),
        );
        assert!(cut.w > start.w);
    });
}

#[test]
fn a_note_that_fits_is_whole_and_its_ink_tells_if_it_is_picked() {
    in_both(|pixel| {
        let whole = note_face("Coffre : 4512", false, 555.0);
        assert!(
            whole.rgba == note_face("Coffre : 4512", false, 2_000.0).rgba,
            "pixel {pixel}"
        );
        assert!(
            whole.rgba != note_face("Coffre : 4512", true, 555.0).rgba,
            "pixel {pixel}"
        );
    });
}
