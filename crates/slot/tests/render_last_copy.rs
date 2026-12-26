//! What is said when slot does not stop on the only copy of a save, as it is drawn: over the
//! shelf, and on a screen that says nothing else. Both styles, both languages, each width.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::alarm_face::AlarmFace;
use slot::held_saves::{Job, Resume};
use slot::save_shelter::Place;
use slot::server::Space;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Language, Platform, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, toast_face, QuickRow, TexId, Toast};

fn full(_: &Path) -> Space {
    Space { total: 64 << 20, free: 0, largest: None }
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let (d, own) = (tmp_root_with_carts(&["Emerald"]), tempfile::tempdir().unwrap());
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.open_shelter(&Place { space: full, ..Place::sound(own.path().join("slot-saves")) });
    a.set_two_panels(false);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
    a.set_faces(carts);
    let mut toasts = vec![TexId::from_raw(1); Toast::all().len()];
    let said = toast_face(Toast::OnlyCopy);
    toasts[Toast::OnlyCopy.index()] = r.tex(said.w, said.h, said.rgba);
    a.set_toast_faces(toasts.clone());
    let _ = std::fs::remove_dir_all(d.path().join("Saves"));
    std::fs::write(d.path().join("Saves"), b"").unwrap();
    let job = Job {
        root: d.path().to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: "Emerald".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    a.held_saves().write(job, a.card_writes());
    for about in [false, true] {
        if about {
            a.apply(Action::QuickMenu);
            for row in [QuickRow::System, QuickRow::About] {
                let down = |a: &mut slot::app::App| a.apply(Action::GbaDown(Btn::Down));
                common::reach(&mut a, row, |a| a.quick_menu(), down);
                a.apply(Action::GbaDown(Btn::A));
            }
        }
        // The message of before is gone.
        let now = a.now();
        a.tick_ms(now + 11_000);
        assert_eq!(a.toast(), None, "setup");
        let mut alarm = AlarmFace::default();
        if let Some((_, face)) = alarm.due(&a) {
            toasts[a.alarm_toast().unwrap().index()] = r.tex(face.w, face.h, face.rgba);
            a.set_toast_faces(toasts.clone());
        }
        let mut shot = |a: &slot::app::App, name: &str| {
            let mut out = Vec::new();
            a.draw(&mut out);
            let px = shoot(&mut r, &out, size);
            save_png(&px, size, &format!("{name}-{what}"));
            px
        };
        let before = shot(&a, if about { "3-about" } else { "1-shelf" });
        a.apply(Action::PowerHold);
        assert_eq!(a.toast(), Some(Toast::OnlyCopy), "{what}");
        let now = a.now();
        a.tick_ms(now + 300);
        let after = shot(&a, if about { "4-about-said" } else { "2-shelf-said" });
        // The alarm in the middle beats: only the top says it.
        let top = (size.0 * 40 * 4) as usize;
        assert_ne!(before[..top], after[..top], "{what}: nothing is said, about {about}");
    }
}

#[test]
fn why_slot_does_not_stop_is_drawn_over_every_screen() {
    std::env::remove_var("SLOT_LANG");
    for panel in [(640, 480), (720, 480)] {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
    set_pixel(false);
}
