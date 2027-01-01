// Pixel mode is one switch for the whole process, so its tests live alone in this binary.
mod table {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/i18n_fr.rs"));
}

use slot_ui::text::{glyph, label_font, PIXEL_EM};

#[test]
fn pixel_mode_draws_hard_square_letters_in_every_word_slot_says() {

    let font = label_font().unwrap();

    // Every letter of every string, as the labels print it (upper case), has a glyph.
    let mut missing: Vec<char> = table::EXACT
        .iter()
        .chain(table::TEMPLATES)
        .flat_map(|(en, fr)| [en.to_uppercase(), fr.to_uppercase()])
        .flat_map(|s| s.chars().collect::<Vec<_>>())
        .filter(|c| !c.is_whitespace() && font.lookup_glyph_index(*c) == 0)
        .collect();
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "the pixel font lacks {missing:?}");

    for px in [11.0, 15.0, 20.0, 26.0, 33.0] {
        for ch in "ÉCRAN ŒUF 87% −".chars().filter(|c| *c != ' ') {
            let (m, cov) = glyph(font, ch, px);
            assert_eq!(cov.len(), m.width * m.height);
            assert!(cov.contains(&255), "{ch} at {px} is empty");
            assert!(
                cov.iter().all(|a| *a == 0 || *a == 255),
                "{ch} at {px} has soft edges"
            );
        }
    }

    // At a whole multiple of the font's pixel, a stroke is that many screen pixels: the C
    // stays open, as wide as its native gap times the scale.
    let (nm, native) = glyph_native(font, 'C');
    let (m, cov) = glyph(font, 'C', PIXEL_EM * 2.0);
    assert_eq!((m.width, m.height), (nm.width * 2, nm.height * 2));
    for y in 0..m.height {
        for x in 0..m.width {
            assert_eq!(
                cov[y * m.width + x] == 255,
                native[(y / 2) * nm.width + x / 2] >= 128,
                "({x}, {y})"
            );
        }
    }

}

fn glyph_native(font: &fontdue::Font, ch: char) -> (fontdue::Metrics, Vec<u8>) {
    font.rasterize(ch, PIXEL_EM)
}
