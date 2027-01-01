#![cfg(feature = "nds")]
//! What the second screen shows while a guide is read on it, and the help of the guide on one
//! screen, in both languages and at both widths. `SCRATCH_PNG_DIR` keeps the pictures. With
//! `GUIDE_COST` it says what each gesture costs on this computer.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use picture::{save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::booklet::BookletSync;
use slot::guide_pad_faces::PadSync;
use slot::screen::Screen;
use slot::search_faces::Pictures;
use slot_input::Action;
use slot_store::{Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{Guide, GuideGlyphs, PageFace};

const TEXT: &str = "\
==============================================================================
 EMERALD WALKTHROUGH                                          Version 1.02
==============================================================================

+-----------+--------------------------------+-------------------------------+
| Button    | Field                          | Battle                        |
+-----------+--------------------------------+-------------------------------+
| A         | Talk, check, confirm           | Choose a move                 |
+-----------+--------------------------------+-------------------------------+

 1. Walkthrough                                                        [WALK]
 ----------------------------------------------------------------------------
 Leave the house and head north. The path splits at the old sign; take the
 left fork and keep to the tall grass edge until the bridge comes into view.
";

fn map() -> Vec<u8> {
    let (w, h) = (1200u32, 900u32);
    let rgb: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let road = (y / 12 + x / 40) % 9 == 0 || (x / 12) % 14 == 0;
            if road { [230, 210, 150] } else { [70, 150 - (y / 12) as u8, 80] }
        })
        .collect();
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
    out
}

struct Show {
    a: App,
    r: Raster,
    pad: PadSync,
    pages: BookletSync,
    glyphs: GuideGlyphs,
    panel: (u32, u32),
}

impl Show {
    fn open(root: &Path, lang: Lang, panel: (u32, u32)) -> Show {
        let state = SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            language_picked: true,
            language: if lang == Lang::Fr { Language::French } else { Language::English },
            ..SlotState::default()
        };
        slot_store::write_slot_state(root, &state).unwrap();
        let mut a = App::boot(root);
        set_lang(lang);
        a.set_snapshot(common::StubSnapshot::boxed());
        a.on_core_ready();
        for _ in 0..200 {
            a.update(1.0 / 60.0);
        }
        a.set_two_panels(true);
        a.set_panel(panel);
        a.apply(Action::Guide);
        let r = Raster::new();
        let (pad, pages) = (PadSync::default(), BookletSync::default());
        let mut show = Show { a, r, pad, pages, glyphs: GuideGlyphs::default(), panel };
        show.settle();
        show
    }

    fn settle(&mut self) {
        let late = Instant::now() + Duration::from_secs(20);
        loop {
            self.a.update(1.0 / 60.0);
            self.pages.sync(&mut self.a, &mut self.r);
            let canvas = self.a.canvas();
            if let Some(g) = self.a.guide().filter(|g| !g.page_drawn(canvas)) {
                let (face, view) = (g.render(canvas, &mut self.glyphs), g.view(canvas));
                let tex = self.r.put(None, &face);
                self.a.set_guide_page_face(tex, view);
            }
            self.pad.sync(&mut self.a, &mut self.r);
            let waits = self.a.booklet().is_some_and(|(b, _)| b.face() == PageFace::Coming);
            if !self.a.below_coming() && !waits {
                return;
            }
            assert!(Instant::now() < late, "it never came");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A finger on the screen of 640 or 720 by 480, left there.
    fn hold(&mut self, x: u32, y: u32) {
        self.a.touch_below(None);
        self.a.touch_below(Some(((x * 256 / self.panel.0) as u8, (y * 192 / self.panel.1) as u8)));
        self.settle();
    }

    fn shoot(&mut self, name: &str) -> Vec<u8> {
        let mut out = Vec::new();
        self.a.draw_screen(Screen::Bottom, &mut out);
        let px = shoot(&mut self.r, &out, self.panel);
        save_png(&px, self.panel, name);
        px
    }
}

#[test]
fn the_second_screen_in_both_languages() {
    std::env::remove_var("SLOT_LANG");
    for (lang, tag) in [(Lang::Fr, "fr"), (Lang::En, "en")] {
        for panel in [(640, 480), (720, 480)] {
            let d = tmp_root_with_carts(&["Emerald"]);
            let dir = d.path().join("Guides/GBA/Emerald");
            std::fs::create_dir_all(&dir).unwrap();
            let filler: String = (0..400).map(|i| format!(" filler line {i}\n")).collect();
            std::fs::write(dir.with_extension("txt"), format!("{TEXT}{filler}")).unwrap();
            std::fs::write(dir.join("1.png"), map()).unwrap();
            std::fs::write(dir.join("2.png"), map()).unwrap();
            let name = |what: &str| format!("bas-{what}-{tag}-{}", panel.0);
            let mut show = Show::open(d.path(), lang, panel);
            let plain = show.shoot(&name("guide"));
            // "Mark Page" is the one before the last of the band over the page.
            show.hold(panel.0 * 62 / 100, 20);
            assert!(show.a.guide().unwrap().has_mark(), "{tag} {panel:?}");
            show.a.touch_below(None);
            show.settle();
            assert_ne!(show.shoot(&name("marque")), plain);
            show.hold(panel.0 - 30, panel.1 - 20);
            show.shoot(&name("chapitre"));
            show.hold(panel.0 * 27 / 100, 20);
            assert!(show.a.booklet().is_some(), "{tag} {panel:?}");
            show.shoot(&name("images"));

            let mut r = Raster::new();
            let help = slot_ui::guide_help_face();
            let help = (r.put(None, &help), help.w, help.h);
            let title = r.put(None, &slot_ui::title_face(slot_ui::GUIDE_HELP_TITLE));
            let mut one = Guide::new(vec!["text".into()], None, show.a.canvas());
            one.set_help_face(help, title);
            one.toggle_help();
            let mut out = Vec::new();
            let gauge = slot_ui::Gauge::default();
            one.draw(show.a.canvas(), gauge, None, Default::default(), &mut out);
            save_png(&shoot(&mut r, &out, panel), panel, &name("aide"));
            assert!((help.1 as f32) < show.a.canvas().w, "the help is wider than the screen");
        }
    }
    set_lang(Lang::En);
}

/// What the screen's own thread does for each gesture, with the largest guides there are.
#[test]
fn what_a_gesture_costs() {
    if std::env::var_os("GUIDE_COST").is_none() {
        return;
    }
    let canvas = slot_ui::Canvas::of((640, 480));
    let text: Vec<String> = TEXT.lines().map(str::to_owned).collect();
    let lines: Vec<String> = text.iter().cycle().take(40_000).cloned().collect();
    let bytes: usize = lines.iter().map(|l| l.len() + 1).sum();
    let began = Instant::now();
    let mut guide = Guide::new(lines, None, canvas);
    guide.toggle_wrap(canvas);
    println!("{} KB read, on its own thread: {:?}", bytes / 1024, began.elapsed());
    let mut glyphs = GuideGlyphs::default();
    let mut times: Vec<Duration> = Vec::new();
    for _ in 0..200 {
        let began = Instant::now();
        guide.page(1, canvas);
        std::hint::black_box(guide.render(canvas, &mut glyphs));
        times.push(began.elapsed());
    }
    println!("first page {:?}", times[0]);
    times.sort();
    println!("a page turned: median {:?}, worst {:?}", times[100], times[199]);
    for (what, by) in [("larger", 1), ("smaller", -1)] {
        let began = Instant::now();
        let lay = guide.resized(by, canvas).expect("another size");
        let asked = began.elapsed();
        guide = lay();
        let laid = began.elapsed() - asked;
        let began = Instant::now();
        std::hint::black_box(guide.render(canvas, &mut glyphs));
        println!("{what}: asked {asked:?}, laid out on its own thread {laid:?}, its page {:?}", began.elapsed());
    }
    let began = Instant::now();
    for _ in 0..100 {
        guide.chapter(1, canvas);
    }
    println!("a chapter: {:?}", began.elapsed() / 100);

    // A frame of the game, the app's own part of it, without the guide then with it.
    let d = tmp_root_with_carts(&["Emerald"]);
    let dir = d.path().join("Guides/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Emerald.txt"), TEXT.repeat(1000)).unwrap();
    let mut show = Show::open(d.path(), Lang::En, (640, 480));
    let mut frames = |what: &str| {
        let stamp = show.a.below_stamp();
        let began = Instant::now();
        for _ in 0..20_000 {
            show.a.touch_below(None);
            show.a.update(0.0);
            let mut out = Vec::new();
            show.a.draw_screen(Screen::Top, &mut out);
            std::hint::black_box((show.a.bottom_source(), out));
        }
        println!("a frame {what}: {:?}", began.elapsed() / 20_000);
        assert_eq!(show.a.below_stamp(), stamp, "the second screen was to be drawn again");
        show.a.apply(Action::Guide);
    };
    frames("with the guide open");
    frames("without it");
}
