//! The date to set reads in the order its language says it, and the caret walks it left to
//! right. The language is the process's, so this has a file of its own.

use slot_store::Zone;
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{ClockPicker, ClockRow, Part};

const NOON_12_AUGUST_2026: i64 = 1_786_536_000;

#[test]
fn the_date_reads_day_first_in_french_and_month_first_in_english() {
    std::env::remove_var("SLOT_LANG");
    for (lang, want, parts) in [
        (
            Lang::Fr,
            "12 AOÛT 2026",
            [Part::Day, Part::Month, Part::Year],
        ),
        (
            Lang::En,
            "AUG 12 2026",
            [Part::Month, Part::Day, Part::Year],
        ),
    ] {
        set_lang(lang);
        for pixel in [false, true] {
            slot_ui::text::set_pixel(pixel);
            let mut c = ClockPicker::new(NOON_12_AUGUST_2026, Zone::ALL[0], true);
            while c.row() != ClockRow::Date {
                c.down();
            }
            assert_eq!(c.value_text(ClockRow::Date), want, "{lang:?}");
            c.a();
            let mut carets = Vec::new();
            for part in parts {
                assert_eq!(c.part(), Some(part), "{lang:?}");
                carets.push(c.faces().caret.expect("a caret").0);
                c.right();
            }
            assert!(
                carets.windows(2).all(|p| p[0] < p[1]),
                "{lang:?}, pixel {pixel}: the caret jumps about: {carets:?}"
            );
        }
    }
    slot_ui::text::set_pixel(false);
}
