#![cfg(feature = "nds")]
//! The guide and the pictures beside it, on the second screen of a console that has two, while the
//! game plays. Read with the finger: the game keeps its buttons.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{app_playing_in, tmp_root_with_carts};
use raster::Raster;
use slot::app::{App, BottomSource, Phase};
use slot::booklet::BookletSync;
use slot::guide_pad_faces::PadSync;
use slot::screen::Screen;
use slot::search_faces::Pictures;
use slot_gfx::Draw;
use slot_input::{Action, Btn, Context};
use slot_store::{read_booklet_spot, read_guide_spot};
use slot_ui::{GuideGlyphs, PadKey, PadState, QuickRow, Toast, PAD_WORDS};

const PANEL: (u32, u32) = (640, 480);

/// The screens as the frontend keeps them: what the app asks for is drawn, then shown.
struct Rig {
    a: App,
    r: Raster,
    pad: PadSync,
    pages: BookletSync,
    glyphs: GuideGlyphs,
}

impl Rig {
    fn new(root: &Path) -> Rig {
        let mut a = app_playing_in(root, "Emerald");
        a.set_two_panels(true);
        a.set_panel(PANEL);
        let mut rig = Rig {
            a,
            r: Raster::new(),
            pad: PadSync::default(),
            pages: BookletSync::default(),
            glyphs: GuideGlyphs::default(),
        };
        rig.frame();
        rig
    }

    fn frame(&mut self) {
        self.a.update(1.0 / 60.0);
        self.pages.sync(&mut self.a, &mut self.r);
        let canvas = self.a.canvas();
        if let Some(guide) = self.a.guide().filter(|g| !g.page_drawn(canvas)) {
            let (face, view) = (guide.render(canvas, &mut self.glyphs), guide.view(canvas));
            let tex = self.r.put(None, &face);
            self.a.set_guide_page_face(tex, view);
        }
        self.pad.sync(&mut self.a, &mut self.r);
    }

    /// Until what was asked for is on the screen.
    fn settle(&mut self) {
        let late = Instant::now() + Duration::from_secs(20);
        loop {
            self.frame();
            let waits = self.a.booklet().is_some_and(|(b, _)| b.face() == slot_ui::PageFace::Coming);
            if !self.a.below_coming() && !waits {
                return;
            }
            assert!(Instant::now() < late, "it never came");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn open(&mut self, row: QuickRow) {
        self.a.apply(Action::QuickMenu);
        common::reach(&mut self.a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut self.a, Btn::A);
        common::reach(&mut self.a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut self.a, Btn::A);
        self.settle();
        self.touch(None);
    }

    fn state(&self) -> PadState {
        PadState {
            pictures: self.a.booklet().is_some(),
            both: true,
            chapters: self.a.guide().is_some_and(|g| g.has_chapters()),
            marked: self.a.guide().is_some_and(|g| g.has_mark()),
        }
    }

    /// The middle of a key, as the touch screen says it.
    fn at(&self, key: PadKey) -> (u8, u8) {
        let faces = PAD_WORDS.map(|word| {
            let face = slot_ui::pad_face(word);
            (slot_ui::TexId::from_raw(1), face.w, face.h)
        });
        let keys = slot_ui::pad_keys(self.a.canvas(), self.state(), &faces);
        let (_, [x, y, w, h]) = keys.into_iter().find(|(k, _)| *k == key).expect("no such key");
        let on = |v: f32, len: u32, of: f32| (v * of / len as f32) as u8;
        (on(x + w / 2.0, PANEL.0, 256.0), on(y + h / 2.0, PANEL.1, 192.0))
    }

    fn touch(&mut self, at: Option<(u8, u8)>) {
        self.a.touch_below(at);
        self.frame();
    }

    fn tap(&mut self, key: PadKey) {
        let at = self.at(key);
        self.touch(Some(at));
        self.touch(None);
        self.settle();
    }

    fn line(&self) -> u32 {
        self.a.guide().expect("no guide").spot().line
    }

    fn drawn(&self, screen: Screen) -> Vec<Draw> {
        let mut out = Vec::new();
        self.a.draw_screen(screen, &mut out);
        out
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&vec![200; (w * h * 3) as usize]).unwrap();
    out
}

/// Five chapters of a hundred lines, and three pictures.
fn card() -> tempfile::TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let dir = d.path().join("Guides/GBA");
    std::fs::create_dir_all(dir.join("Emerald")).unwrap();
    let chapter = |n: usize| {
        let text: String = (0..97).map(|i| format!("line {i} of chapter {n}\n")).collect();
        format!("\nPLACE {n}\n-------\n{text}")
    };
    std::fs::write(dir.join("Emerald.txt"), (0..5).map(chapter).collect::<String>()).unwrap();
    for n in 1..4 {
        std::fs::write(dir.join(format!("Emerald/{n}.png")), png(1200, 900)).unwrap();
    }
    d
}

fn spot(root: &Path) -> slot_store::GuideSpot {
    read_guide_spot(root, &root.join("Guides/GBA/Emerald.txt")).expect("no place kept")
}

#[test]
fn the_guide_opens_on_the_second_screen_and_the_game_goes_on() {
    let d = card();
    let mut rig = Rig::new(d.path());
    let top = rig.drawn(Screen::Top);
    assert_eq!(rig.a.bottom_source(), BottomSource::Black);
    assert_eq!(rig.a.below_stamp(), None);
    rig.open(QuickRow::Guide);
    assert!(matches!(rig.a.phase(), Phase::Playing { .. }));
    assert_eq!((rig.a.in_game_menu(), rig.a.input_context()), (None, Context::Game));
    assert_eq!(rig.a.bottom_source(), BottomSource::Compositor);
    assert!(rig.a.guide().is_some() && !rig.drawn(Screen::Bottom).is_empty());
    assert_eq!(rig.drawn(Screen::Top), top, "the game's own screen changed");
}

#[test]
fn no_button_of_the_game_moves_it() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    rig.tap(PadKey::PageOn);
    let (at, stamp) = (rig.a.guide().unwrap().spot(), rig.a.below_stamp());
    for btn in [
        Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::A, Btn::B, Btn::X, Btn::Y, Btn::L1, Btn::R1,
        Btn::L2, Btn::R2, Btn::Start, Btn::Select,
    ] {
        press(&mut rig.a, btn);
        rig.frame();
        assert_eq!(rig.a.guide().map(|g| g.spot()), Some(at), "{btn:?}");
    }
    assert_eq!(rig.a.below_stamp(), stamp);
}

#[test]
fn one_screen_and_a_ds_game_keep_the_guide_over_the_game() {
    let d = card();
    let mut one = app_playing_in(d.path(), "Emerald");
    one.apply(Action::Guide);
    common::guide_comes(&mut one);
    assert!(matches!(one.phase(), Phase::Polaroids { .. }) && one.guide().is_some());

    let d = tmp_root_with_carts(&[]);
    for (dir, file, bytes) in [("Games", "Emerald.nds", &[0; 0x200][..]), ("Guides", "Emerald.txt", b"text")] {
        let dir = d.path().join(dir).join("NDS");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), bytes).unwrap();
    }
    let mut ds = app_playing_in(d.path(), "Emerald");
    ds.set_two_panels(true);
    ds.apply(Action::Guide);
    common::guide_comes(&mut ds);
    assert!(matches!(ds.phase(), Phase::Polaroids { .. }) && ds.guide().is_some());
}

#[test]
fn the_keys_turn_pages_jump_chapters_and_go_back_to_the_mark() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    assert_eq!(rig.line(), 0);
    rig.tap(PadKey::ChapterOn);
    assert_eq!(rig.line(), 1);
    rig.tap(PadKey::ChapterOn);
    assert_eq!(rig.line(), 101);
    rig.tap(PadKey::PageOn);
    let marked = rig.line();
    assert!(marked > 101 && marked < 201);
    rig.tap(PadKey::Marked);
    assert_eq!(rig.line(), marked, "no mark yet, and it moved");
    rig.tap(PadKey::Mark);
    rig.tap(PadKey::ChapterBack);
    assert_eq!(rig.line(), 101, "first the start of the chapter it is in");
    rig.tap(PadKey::ChapterBack);
    assert_eq!(rig.line(), 1);
    rig.tap(PadKey::Marked);
    assert_eq!(rig.line(), marked);
    rig.tap(PadKey::Close);
    assert!(rig.a.guide().is_none());
    assert_eq!(rig.a.bottom_source(), BottomSource::Black);

    rig.open(QuickRow::Guide);
    assert_eq!(rig.line(), marked, "not where it was left");
    assert!(rig.a.guide().unwrap().has_mark());
    rig.tap(PadKey::Mark);
    assert!(!rig.a.guide().unwrap().has_mark(), "a second press takes the mark away");
}

#[test]
fn a_finger_already_down_presses_nothing_and_one_press_counts_once() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    rig.tap(PadKey::Close);
    let on = rig.at(PadKey::PageOn);
    rig.a.touch_below(Some(on));
    rig.a.apply(Action::Guide);
    rig.settle();
    for _ in 0..5 {
        rig.touch(Some(on));
    }
    assert_eq!(rig.line(), 0);
    rig.touch(None);
    for _ in 0..30 {
        rig.touch(Some(on));
    }
    let once = rig.line();
    assert!(once > 0);
    rig.touch(None);
    rig.tap(PadKey::PageBack);
    assert_eq!(rig.line(), 0);
}

#[test]
fn the_second_screen_is_drawn_again_only_when_it_changes() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    let still = |rig: &mut Rig| {
        let (stamp, drawn) = (rig.a.below_stamp(), rig.drawn(Screen::Bottom));
        assert!(stamp.is_some());
        for _ in 0..120 {
            rig.touch(None);
            assert_eq!(rig.a.below_stamp(), stamp, "drawn again for nothing");
            assert_eq!(rig.drawn(Screen::Bottom), drawn, "changed, and nothing says so");
        }
        stamp
    };
    let mut last = still(&mut rig);
    use PadKey::*;
    for key in [PageOn, Mark, ChapterOn, Marked, Larger, Smaller, Other, PageOn, Larger, Other] {
        rig.tap(key);
        let now = still(&mut rig);
        assert_ne!(now, last, "{key:?} is not drawn");
        last = now;
    }
}

#[test]
fn the_pictures_turn_follow_the_finger_and_keep_their_page() {
    let d = card();
    let dir = d.path().join("Guides/GBA/Emerald");
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Booklet);
    assert!(rig.a.guide().is_none());
    assert!(matches!(rig.a.phase(), Phase::Playing { .. }) && rig.a.in_game_menu().is_none());
    rig.tap(PadKey::PageOn);
    rig.tap(PadKey::Larger);
    let shown = |rig: &Rig| {
        let (b, _) = rig.a.booklet().expect("no pictures");
        (b.page(), b.zoom(), b.shown(rig.a.canvas()).unwrap().1)
    };
    let (page, zoom, from) = shown(&rig);
    assert_eq!((page, zoom), (1, 2));
    rig.touch(Some((128, 96)));
    rig.touch(Some((100, 80)));
    rig.touch(None);
    let to = shown(&rig).2;
    assert!(to[0] > from[0] && to[1] > from[1], "{from:?} then {to:?}");
    rig.tap(PadKey::Other);
    assert!(rig.a.guide().is_some() && rig.a.booklet().is_none());
    assert_eq!(read_booklet_spot(d.path(), &dir), 1);
    rig.tap(PadKey::Other);
    assert_eq!(shown(&rig).0, 1);
}

#[test]
fn a_menu_takes_its_place_and_gives_it_back() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    rig.tap(PadKey::ChapterOn);
    let on = rig.at(PadKey::PageOn);
    rig.a.apply(Action::QuickMenu);
    for _ in 0..30 {
        rig.frame();
    }
    for _ in 0..30 {
        rig.touch(Some(on));
    }
    assert_eq!(rig.a.below_stamp(), None);
    rig.a.apply(Action::QuickMenu);
    rig.frame();
    assert!(rig.a.in_game_menu().is_none());
    rig.touch(Some(on));
    assert_eq!(rig.line(), 1, "touched through the menu");
    rig.touch(None);
    assert!(rig.a.below_stamp().is_some());
    // Chosen again, it goes away.
    rig.open(QuickRow::Guide);
    assert!(rig.a.guide().is_none());
}

#[test]
fn the_lid_and_the_end_of_the_game_keep_the_place() {
    let d = card();
    let mut rig = Rig::new(d.path());
    rig.open(QuickRow::Guide);
    rig.tap(PadKey::ChapterOn);
    rig.tap(PadKey::ChapterOn);
    rig.a.apply(Action::LidClose);
    assert_eq!(spot(d.path()).line, 101);
    rig.a.apply(Action::LidOpen);
    rig.frame();
    assert!(matches!(rig.a.phase(), Phase::Playing { .. }), "{:?}", rig.a.phase());
    assert_eq!(rig.line(), 101);
    rig.tap(PadKey::ChapterOn);
    rig.a.apply(Action::Eject);
    for _ in 0..10 {
        rig.frame();
    }
    assert!(rig.a.guide().is_none());
    rig.a.rest_below();
    assert_eq!(spot(d.path()).line, 201);
}

#[test]
fn a_guide_that_cannot_be_read_says_so_and_leaves_the_game_alone() {
    let d = card();
    let mut rig = Rig::new(d.path());
    std::fs::write(d.path().join("Guides/GBA/Emerald.txt"), [0u8; 64]).unwrap();
    rig.a.apply(Action::Guide);
    rig.settle();
    assert_eq!(rig.a.toast(), Some(Toast::GuideClosed));
    assert!(rig.a.guide().is_none() && matches!(rig.a.phase(), Phase::Playing { .. }));
    assert_eq!(rig.a.bottom_source(), BottomSource::Black);
    std::fs::remove_file(d.path().join("Guides/GBA/Emerald.txt")).unwrap();
    rig.a.apply(Action::Guide);
    rig.settle();
    assert!(rig.a.refusal_active(rig.a.now()), "a game without a guide refuses");
}
