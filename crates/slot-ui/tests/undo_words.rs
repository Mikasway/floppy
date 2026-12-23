//! Undoing is said with one word, on X in the saved states as in the in-game menu, and a message
//! says what was undone.

use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{album_legend_face, undo_legend_face, QuickRow, Toast};

/// One test: the language is the process'.
#[test]
fn undoing_has_one_word_and_a_message() {
    // .cargo/config.toml pins SLOT_LANG=en for the host tests; this one reads both.
    std::env::remove_var("SLOT_LANG");
    let undos = [
        ("undo save", QuickRow::UndoSave, Toast::SaveUndone, "Sauvegarde défaite"),
        ("undo load", QuickRow::UndoLoad, Toast::LoadUndone, "Chargement défait"),
        ("undo reset", QuickRow::UndoReset, Toast::ResetUndone, "Redémarrage défait"),
    ];
    for (label, row, toast, done) in undos {
        set_lang(Lang::En);
        let same = |word: &str| undo_legend_face(label).rgba == album_legend_face("X", word, true).rgba;
        assert!(row.label().starts_with("Undo "), "{}", row.label());
        assert!(same(row.label()), "X does not say {}", row.label());
        assert!(toast.text().ends_with(" Undone"), "{}", toast.text());

        // French has room for the verb alone on X, and the menu's row starts with it.
        set_lang(Lang::Fr);
        assert_eq!(tr("Undo"), "Défaire");
        assert!(same("Undo"), "X does not say Défaire for {label}");
        assert!(tr(row.label()).starts_with("Défaire "), "{}", tr(row.label()));
        assert_eq!(tr(&toast.text()), done);
    }
    // The reset is a restart in French, from the message it leaves to its undo.
    assert_eq!(tr(&Toast::GameReset.text()), "Jeu redémarré");
}
