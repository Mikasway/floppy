//! The cartridge form chosen for a game: kept apart from the shells, and lost by nobody.

use slot_store::cart_form::{write, Forms};
use slot_store::{form_of, scan, with_form, CartForm, Outline, Platform, ShellChoice, CART_FORM_FILE};
use std::path::Path;

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn forms(root: &Path) -> Vec<(Platform, Option<CartForm>)> {
    scan(root).unwrap().iter().map(|c| (c.platform, form_of(c.shell))).collect()
}

#[test]
fn a_form_is_for_one_game_of_one_console_and_touches_no_shell() {
    let d = tempfile::tempdir().unwrap();
    for rom in ["Games/NES/Tetris.nes", "Games/SNES/Tetris.sfc", "Games/GBA/Tetris.gba"] {
        put(d.path(), rom, "rom");
    }
    let shells = "Tetris = auto 112233 solid\nOther = a word of tomorrow\n";
    put(d.path(), "Labels/cart_shell.txt", shells);
    write(d.path(), Platform::Nes, "Tetris", Some(CartForm::Famicom)).unwrap();
    assert_eq!(std::fs::read_to_string(d.path().join("Labels/cart_shell.txt")).unwrap(), shells);
    let carts = scan(d.path()).unwrap();
    for cart in &carts {
        let want = (cart.platform == Platform::Nes).then_some(CartForm::Famicom);
        assert_eq!(form_of(cart.shell), want, "{:?}", cart.platform);
        assert_eq!(cart.shell.unwrap().colour, [0x11, 0x22, 0x33], "its colour stays");
    }
    write(d.path(), Platform::Nes, "Tetris", None).unwrap();
    let carts = scan(d.path()).unwrap();
    assert!(carts.iter().all(|c| c.shell == ShellChoice::parse("auto 112233 solid")));
}

#[test]
fn a_word_that_is_none_of_the_consoles_is_automatic_and_stays_in_the_file() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Games/NES/A.nes", "rom");
    put(d.path(), "Games/NES/B.nes", "rom");
    put(d.path(), CART_FORM_FILE, "NES/A = snes-us\nNES/B = of-tomorrow\nDC/C = round\nnonsense\n");
    assert_eq!(forms(d.path()), [(Platform::Nes, None), (Platform::Nes, None)]);
    write(d.path(), Platform::Nes, "A", Some(CartForm::Nes)).unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join(CART_FORM_FILE)).unwrap(),
        "NES/A = nes\nNES/B = of-tomorrow\nDC/C = round\nnonsense\n"
    );
}

#[test]
fn every_form_is_read_back() {
    let d = tempfile::tempdir().unwrap();
    let mut seen = 0;
    for platform in Platform::ALL {
        for form in CartForm::of(platform) {
            write(d.path(), platform, "Caf\u{e9}", Some(*form)).unwrap();
            // As a Mac writes the same name.
            assert_eq!(Forms::load(d.path()).get(platform, "Cafe\u{301}"), Some(Some(*form)));
            seen += 1;
        }
    }
    assert_eq!(seen, 8);
}

#[test]
fn a_form_put_on_and_taken_off_leaves_the_shell_as_it_was() {
    for shell in [None, ShellChoice::parse("auto 112233 clear"), ShellChoice::parse("rounded 112233 solid")] {
        assert_eq!(with_form(shell, None), shell);
        let on = with_form(shell, Some(CartForm::Snes));
        assert_eq!(form_of(on), Some(CartForm::Snes));
        let other = with_form(on, Some(CartForm::SnesUs));
        assert_eq!(form_of(other), Some(CartForm::SnesUs));
        let off = with_form(other, None);
        assert_eq!(off.map(|s| (s.colour, s.finish)), shell.map(|s| (s.colour, s.finish)));
        assert!(off.is_none_or(|s| s.outline == Outline::Auto));
    }
}
