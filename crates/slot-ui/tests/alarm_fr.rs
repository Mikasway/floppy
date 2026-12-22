//! The card alarm in French, alone in its binary: the language is the process's.

use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{lettering, text, Toast};

/// The band is 560 wide and its title is set in 32.
#[test]
fn the_french_alarm_keeps_every_word_of_its_title() {
    if std::env::var("SLOT_LANG").is_ok() {
        return;
    }
    set_lang(Lang::Fr);
    let font = text::label_font().unwrap();
    let title = Toast::CardUnwritable.text();
    let fitted = lettering::fit(font, &title, 560.0, 1, 32.0, 32.0);
    let words = |s: &str| s.split_whitespace().count();
    assert_eq!(words(&fitted.lines.join(" ")), words(&tr(&title)));
}
