//! The Box Art and Disc rows of the studio, on PlayStation and Dreamcast games, as the whole app
//! draws them. On its own: the language is the process's. `SCRATCH_PNG_DIR` keeps the pictures, and
//! `BOX_PICTURES` is a folder of real ones (`ps1.png`, `ps1-other.png`, `ps1-disc.png`, `dc.png`...).

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;
#[path = "common/studio_bench.rs"]
mod studio_bench;

use slot::art::front_choices::{on_card, Front};
use slot::art::jobs::{ArtEvent, ArtJob, ArtJobs, StudioArt};
use slot::studio::{Legend, Row};
use slot_input::{Action, Btn};
use slot_store::{box_front, Platform};
use studio_bench::{bench, picture, press, put, LONG};

/// The servers' answer, given at once.
struct Answer(Option<StudioArt>);

impl ArtJobs for Answer {
    fn ask(&mut self, _: ArtJob) {}

    fn take(&mut self) -> Option<ArtEvent> {
        self.0.take().map(ArtEvent::StudioArt)
    }
}

type Console = (Platform, &'static str, &'static str, &'static [u8]);

const CONSOLES: [Console; 2] =
    [(Platform::Ps1, "PS1", "iso", b"disc"), (Platform::Dc, "DC", "cdi", b"image\x06\x00\x00\x80\x05\x00\x00\x00")];

fn the_rows_of((platform, sys, ext, disc): Console, fr: bool, w: u32) {
    let key = sys.to_lowercase();
    let lang = if fr { "fr" } else { "en" };
    let of = |name: &str, rgb| picture("BOX_PICTURES", &format!("{key}{name}"), (300, 300), rgb);
    let (front, other, print) = (of("", [30, 60, 160]), of("-other", [160, 60, 30]), of("-disc", [90, 90, 90]));
    let game = |stem: &str| (format!("Games/{sys}/{stem}.{ext}"), disc.to_vec());

    // No front, no label and no Wi-Fi: the title on the case, and nothing to step to.
    let mut b = bench(&key, &[game(LONG)], fr, w);
    b.a.apply(Action::SelectTap);
    let studio = b.a.studio().expect("the studio opened");
    assert_eq!(studio.rows(), [Row::Cover, Row::Label]);
    assert_eq!(studio.legends(), [Legend::Leave]);
    press(&mut b.a, Btn::Right);
    assert_eq!(b.value().as_deref(), Some("No Box Art"));
    b.shot(&format!("jaquette-{sys}-sans-{lang}-{w}"));
    press(&mut b.a, Btn::Down);
    b.shot(&format!("jaquette-{sys}-sans-disque-{lang}-{w}"));
    b.a.close_studio();
    assert!(!b.d.path().join("Boxes").exists(), "nothing was chosen");

    // The player's own front, then what the servers have.
    let stem = "Alundra (France)";
    let files = [
        game(stem),
        (format!("Labels/{sys}/{stem}.png"), print),
        (format!("Boxes/{sys}/{stem}.front.png"), front.clone()),
    ];
    let mut b = bench(&key, &files, fr, w);
    let root = b.d.path().to_path_buf();
    b.a.apply(Action::SelectTap);
    assert_eq!(b.value().as_deref(), Some("Current One"));
    assert_eq!(b.a.studio().unwrap().legends(), [Legend::Leave]);
    b.shot(&format!("jaquette-{sys}-boite-{lang}-{w}"));
    press(&mut b.a, Btn::Down);
    b.shot(&format!("jaquette-{sys}-disque-{lang}-{w}"));
    b.a.close_studio();

    put(&root, "Cache/other.png", &other);
    let worn = box_front(&root, platform, stem).unwrap();
    let fronts = vec![
        Front { file: worn.clone(), name: "French" },
        Front { file: root.join("Cache/other.png"), name: "European" },
    ];
    b.a.set_art_jobs(Box::new(Answer(Some(StudioArt { stem: stem.into(), fronts, ..StudioArt::default() }))));
    b.a.apply(Action::SelectTap);
    b.a.tick_ms(b.a.now() + 50);
    b.a.update(1.0 / 60.0);
    assert_eq!(b.value().as_deref(), Some("French"));
    press(&mut b.a, Btn::Right);
    assert_eq!(b.value().as_deref(), Some("European"));
    assert_eq!(b.a.studio().unwrap().legends(), [Legend::Leave, Legend::Reset, Legend::Change]);
    b.shot(&format!("jaquette-{sys}-autre-{lang}-{w}"));
    press(&mut b.a, Btn::X);
    assert_eq!(b.value().as_deref(), Some("French"));
    press(&mut b.a, Btn::Left);
    assert_eq!(std::fs::read(&worn).unwrap(), front, "only written on closing");
    b.a.close_studio();
    let now = box_front(&root, platform, stem).unwrap();
    assert_eq!(std::fs::read(now).unwrap(), other);

    // The one that left is offered again, from the card alone.
    let cart = slot_store::scan_platform(&root, platform).unwrap().remove(0);
    let offered: Vec<Vec<u8>> = on_card(&root, &cart).iter().map(|f| std::fs::read(&f.file).unwrap()).collect();
    assert_eq!(offered, [other, front]);
}

#[test]
fn a_disc_console_has_its_box_and_its_disc() {
    std::env::remove_var("SLOT_LANG");
    for fr in [false, true] {
        std::thread::scope(|s| {
            for (console, w) in CONSOLES.into_iter().flat_map(|c| [(c, 640), (c, 720)]) {
                s.spawn(move || the_rows_of(console, fr, w));
            }
        });
    }
}
