//! How a link ended and whether the save is safe, in French and English, in both styles: the
//! cause whole on the first line, the save on the second, neither shrunk. The language and
//! the style are the process's, so this has a file of its own.

use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{toast_face, toast_face_text, CartFace, Toast};

/// Each line of ink, an accent with the capital under it: its top, its height and its width.
fn ink_bands(f: &CartFace) -> Vec<(u32, u32, u32)> {
    let mut lines: Vec<(u32, u32, u32)> = Vec::new();
    for (top, h, w) in ink_runs(f) {
        match lines.last_mut() {
            Some(last) if top - (last.0 + last.1) <= 3 => {
                *last = (last.0, top + h - last.0, last.2.max(w));
            }
            _ => lines.push((top, h, w)),
        }
    }
    lines
}

fn ink_runs(f: &CartFace) -> Vec<(u32, u32, u32)> {
    let lit = |x: u32, y: u32| f.rgba[((y * f.w + x) * 4) as usize] > 0x80;
    let mut bands = Vec::new();
    let mut open: Option<u32> = None;
    for y in 0..=f.h {
        let inked = y < f.h && (0..f.w).any(|x| lit(x, y));
        match (inked, open) {
            (true, None) => open = Some(y),
            (false, Some(top)) => {
                let cols: Vec<u32> = (0..f.w)
                    .filter(|x| (top..y).any(|yy| lit(*x, yy)))
                    .collect();
                bands.push((
                    top,
                    y - top,
                    cols.last().unwrap() - cols.first().unwrap() + 1,
                ));
                open = None;
            }
            _ => {}
        }
    }
    bands
}

#[test]
fn the_save_line_sits_whole_under_the_cause_in_both_languages_and_styles() {
    std::env::remove_var("SLOT_LANG");
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            let at = format!("{lang:?}, pixel {pixel}");
            // Capitals with no accent, at the full size.
            let full = ink_bands(&toast_face_text(Toast::Collection, "OK"))[0].1;
            let safe = ink_bands(&toast_face_text(Toast::Collection, "Your save is safe"));
            assert_eq!(safe.len(), 1, "{at}: {safe:?}");
            for t in [Toast::CableLoose, Toast::ConnectionLost, Toast::PeerEnded] {
                let cause = ink_bands(&toast_face(t));
                assert_eq!(cause.len(), 1, "{at}: {t:?} alone took {cause:?}");
                let bands = ink_bands(&toast_face(t.with_save_safe()));
                assert_eq!(bands.len(), 2, "{at}: {t:?}: {bands:?}");
                assert_eq!(bands[0].2, cause[0].2, "{at}: {t:?}: the cause was cut");
                assert_eq!(bands[0].1, cause[0].1, "{at}: {t:?}: the cause was shrunk");
                assert_eq!(
                    (bands[1].1, bands[1].2),
                    (full, safe[0].2),
                    "{at}: {t:?}: the save line was cut or shrunk"
                );
                assert!(
                    bands.iter().all(|b| b.2 <= 400),
                    "{at}: {t:?} leaves its 400 px box: {bands:?}"
                );
            }
        }
    }
    set_pixel(false);
    set_lang(Lang::Fr);
    assert_eq!(tr("Your save is safe"), "Votre sauvegarde est intacte");
}
