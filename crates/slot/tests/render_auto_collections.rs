#![cfg(target_os = "macos")]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_ui::QuickRow;

const AOS: &str = "Castlevania - Aria of Sorrow (Europe) (En,Fr,De)";
const HOD: &str = "Castlevania - Harmony of Dissonance (Europe)";
const GS: &str = "Golden Sun (France)";
const GS2: &str = "Golden Sun - L'Age Perdu (France)";

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

struct Rig {
    f: Frontend,
    c: Compositor,
    input: Script,
    now: Millis,
    _d: tempfile::TempDir,
    _surface: HeadlessSurface,
}

impl Rig {
    fn new(ticked: &str) -> Option<Rig> {
        let surface = HeadlessSurface::new().ok()?;
        let mut c = Compositor::new(&surface).ok()?;
        let d = tmp_root_with_carts(&[AOS, HOD, GS, GS2, "Apotris"]);
        clocked(d.path());
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join("Config").join("series.txt"), ticked).unwrap();
        let mut s = slot_store::read_slot_state(d.path());
        s.shelf_mode = slot_store::ShelfMode::Collections;
        s.favorites = vec![slot_store::Recent {
            platform: slot_store::Platform::Gba,
            stem: "Apotris".into(),
        }];
        slot_store::write_slot_state(d.path(), &s).unwrap();
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        f.upload_faces(&mut c);
        let now = f.app().now();
        let mut rig = Rig {
            f,
            c,
            input: Script(VecDeque::new()),
            now,
            _d: d,
            _surface: surface,
        };
        rig.settle(90);
        Some(rig)
    }

    fn step(&mut self, events: Vec<RawEvent>, ms: Millis) {
        self.input.0.push_back(events);
        self.now += ms;
        self.f
            .advance_at(&mut self.input, self.now, ms as f32 / 1000.0);
    }

    fn settle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.step(vec![], 16);
        }
    }

    fn tap(&mut self, btn: Btn) {
        self.step(vec![RawEvent::Down(btn)], 16);
        self.step(vec![RawEvent::Up(btn)], 16);
        self.settle(40);
    }

    fn frame(&mut self, name: &str) -> Vec<u8> {
        self.f.compose(&mut self.c);
        let px = self.c.read_frame();
        if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
            let file = std::fs::File::create(format!("{dir}/auto-collections-{name}.png")).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&px).unwrap();
        }
        px
    }

    fn open_screen(&mut self) {
        self.tap(Btn::Menu);
        for _ in 0..QuickRow::General.position(&[]) {
            self.tap(Btn::Down);
        }
        self.tap(Btn::A);
        for _ in 0..QuickRow::AutoCollections.position(&self.f.app().hidden_rows()) {
            self.tap(Btn::Down);
        }
        self.tap(Btn::A);
    }
}

fn lit_in(px: &[u8], xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> usize {
    ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let o = (y * OUT_W as usize + x) * 4;
            px[o..o + 3].iter().all(|&c| c > 0xb0)
        })
        .count()
}

#[test]
fn the_check_list_draws_its_rows_boxes_and_counts() {
    let Some(mut r) = Rig::new("Castlevania\n") else {
        return;
    };
    r.open_screen();
    assert!(r.f.app().auto_list_view().is_some());
    let px = r.frame("list");
    let top = 58;
    assert!(lit_in(&px, 124..146, top..top + 52) > 20, "no check box on the first row");
    assert!(lit_in(&px, 164..400, top..top + 52) > 40, "no name on the first row");
    assert!(lit_in(&px, 560..640, top..top + 52) > 10, "no count on the first row");
}

#[test]
fn a_ticked_series_shows_on_the_wall() {
    let Some(mut r) = Rig::new("Castlevania\nGolden Sun\n") else {
        return;
    };
    for _ in 0..6 {
        if r.f.app().shelf_platform_name() == Some("Castlevania") {
            break;
        }
        r.tap(Btn::R1);
    }
    assert_eq!(r.f.app().shelf_key(), "series/Castlevania");
    let _ = r.frame("wall-castlevania");
    r.tap(Btn::R1);
    assert_eq!(r.f.app().shelf_key(), "series/Golden Sun");
    let _ = r.frame("wall-golden-sun");
}
