//! Every message on two lines keeps clear rows between them, accents and cedillas included, in
//! both languages and styles. The language and the style are the process's, so this has a file
//! of its own.

use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{toast_face_text, CartFace, Toast};

/// Rows a two-line message must leave blank between the accents of the second line and the first.
const CLEAR: u32 = 3;

/// The tallest run of blank rows inside the words. The alert beside them has no blue.
fn clear_rows(f: &CartFace) -> u32 {
    let inked: Vec<u32> = (0..f.h)
        .filter(|y| (0..f.w).any(|x| f.rgba[((y * f.w + x) * 4 + 2) as usize] > 0x80))
        .collect();
    inked.windows(2).map(|p| p[1] - p[0] - 1).max().unwrap_or(0)
}

#[test]
fn two_lines_never_touch() {
    std::env::remove_var("SLOT_LANG");
    let mut wrong = Vec::new();
    let mut seen = 0;
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [true, false] {
            set_pixel(pixel);
            let one_line = toast_face_text(Toast::Collection, "OK").h;
            assert_eq!(toast_face_text(Toast::Collection, " ").h, one_line);
            let long = ["Échec de la mise à jour demandée à l'écran d'été"];
            let own = Toast::all().into_iter().map(|t| (t, None));
            let set = long.into_iter().map(|s| (Toast::Collection, Some(s)));
            let alert = long.into_iter().map(|s| (Toast::SyncFailed, Some(s)));
            for (toast, said) in own.chain(set).chain(alert) {
                let text = said.map_or(toast.text(), str::to_string);
                let face = toast_face_text(toast, &text);
                if toast.alarm() || face.h <= one_line {
                    continue;
                }
                seen += 1;
                let clear = clear_rows(&face);
                if clear < CLEAR {
                    wrong.push(format!("{lang:?}, pixel {pixel}: {text:?}: {clear} rows"));
                }
            }
        }
    }
    set_pixel(false);
    assert!(seen > 8, "only {seen} messages took two lines");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
