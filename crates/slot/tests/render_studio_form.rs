//! The Shape row of the studio, as the whole app draws it: on each console that had two regional
//! cartridges, in both languages and both widths. On its own: the language is the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures, and `FORM_LABELS` is a folder of real labels
//! (`NES.png`, `SNES.png`...) to draw them with.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;
#[path = "common/studio_bench.rs"]
mod studio_bench;

use slot::studio::{Legend, Row};
use slot_input::{Action, Btn};
use slot_store::{form_of, CartForm, Platform, CART_FORM_FILE};
use studio_bench::{bench, picture, press, LONG};

type Console = (Platform, &'static str, &'static str, (u32, u32));

const CONSOLES: [Console; 4] = [
    (Platform::Nes, "NES", "nes", (365, 600)),
    (Platform::Snes, "SNES", "sfc", (600, 257)),
    (Platform::Md, "MD", "md", (600, 500)),
    (Platform::Sms, "SMS", "sms", (600, 90)),
];

fn the_row_of((platform, sys, ext, shape): Console, fr: bool, w: u32) {
    let stem = if platform == Platform::Snes { LONG } else { "Game (Europe)" };
    let files = [
        (format!("Games/{sys}/{stem}.{ext}"), vec![0; 0x8000]),
        (format!("Labels/{sys}/{stem}.png"), picture("FORM_LABELS", sys, shape, [200, 60, 40])),
    ];
    let mut b = bench(&sys.to_lowercase(), &files, fr, w);
    b.a.apply(Action::SelectTap);
    let lang = if fr { "fr" } else { "en" };
    assert_eq!(b.a.studio().unwrap().rows(), [Row::Label, Row::Shape]);
    press(&mut b.a, Btn::Down);
    assert_eq!(b.value().as_deref(), Some("Automatic"));
    b.shot(&format!("forme-{sys}-auto-{lang}-{w}"));
    let mut said = Vec::from_iter(b.value());
    for form in CartForm::of(platform) {
        press(&mut b.a, Btn::Right);
        let studio = b.a.studio().unwrap();
        assert_eq!(form_of(studio.shell), Some(*form));
        assert!(studio.legends().contains(&Legend::Reset));
        said.extend(b.value());
        b.shot(&format!("forme-{sys}-{}-{lang}-{w}", form.name()));
    }
    said.dedup();
    assert_eq!(said.len(), 3, "{said:?}");
    // Automatic again past the last one, and back the other way.
    press(&mut b.a, Btn::Right);
    assert!(b.a.studio().unwrap().shell.is_none());
    press(&mut b.a, Btn::Left);
    assert_eq!(form_of(b.a.studio().unwrap().shell), CartForm::of(platform).last().copied());
    // Kept on closing, for this game alone, and the shelf has it at once.
    b.a.close_studio();
    let kept = std::fs::read_to_string(b.d.path().join(CART_FORM_FILE)).unwrap();
    let last = CartForm::of(platform).last().unwrap();
    assert_eq!(kept, format!("{sys}/{stem} = {}\n", last.name()));
    // On every shelf it stands on.
    let on_shelves = b.a.cart_shells(platform, stem);
    assert!(!on_shelves.is_empty() && on_shelves.iter().all(|s| form_of(*s) == Some(*last)));
    b.a.apply(Action::SelectTap);
    press(&mut b.a, Btn::Down);
    press(&mut b.a, Btn::X);
    let studio = b.a.studio().unwrap();
    assert!(studio.shell.is_none() && !studio.legends().contains(&Legend::Reset));
    b.a.close_studio();
    assert!(b.a.cart_shells(platform, stem).iter().all(Option::is_none));
    assert!(slot_store::scan(b.d.path()).unwrap().iter().all(|c| c.shell.is_none()));
}

#[test]
fn the_shape_row_shows_on_the_four_consoles_and_changes_the_cartridge() {
    std::env::remove_var("SLOT_LANG");
    for fr in [false, true] {
        std::thread::scope(|s| {
            for (console, w) in CONSOLES.into_iter().flat_map(|c| [(c, 640), (c, 720)]) {
                s.spawn(move || the_row_of(console, fr, w));
            }
        });
    }
}
