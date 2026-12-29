//! PlayStation and Dreamcast games in their CD cases, as the whole app draws them: on the row, in
//! the grid, in the list, on their way into the slot and back. On its own: the style and the
//! language are the process's. `SCRATCH_PNG_DIR` keeps the pictures, and `DISC_PICTURES` is a
//! folder of real ones (`ps1.png`, `ps1-disc.png`...) to draw them with.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::{App, FaceWant};
use slot::shelf_header_faces::HeaderKey;
use slot::shelf_list_faces::ShelfListSync;
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, Recent, ShelfView, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{case_shadow, check_face, heart_face, CartFace, TexId, CASE_H, CASE_W};
use tempfile::TempDir;

const CDI: &[u8] = b"image\x06\x00\x00\x80\x05\x00\x00\x00";
const WITH: &str = "Meteor Garden (Europe)";
const WITHOUT: &str = "Night Harbour (Europe)";

struct Bench {
    d: TempDir,
    a: App,
    r: Raster,
    list: ShelfListSync,
    key: &'static str,
    w: u32,
    faces: Vec<(TexId, String)>,
    insides: Vec<TexId>,
}

fn tex(r: &mut Raster, f: CartFace) -> (TexId, u32, u32) {
    (r.tex(f.w, f.h, f.rgba), f.w, f.h)
}

fn put(d: &TempDir, path: &str, bytes: &[u8]) {
    let path = d.path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A picture the owner has, else one colour with a disc's round edge or none.
fn given(name: &str, colour: [u8; 3], round: bool) -> Vec<u8> {
    if let Some(dir) = std::env::var_os("DISC_PICTURES") {
        return std::fs::read(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
    let side = 300u32;
    let far = |i: u32| ((i % side) as f32 - 149.5).hypot((i / side) as f32 - 149.5) > 149.0;
    let rgba: Vec<u8> = (0..side * side)
        .flat_map(|i| [colour[0], colour[1], colour[2], if round && far(i) { 0 } else { 255 }])
        .collect();
    let mut png = Vec::new();
    let mut e = png::Encoder::new(&mut png, side, side);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&rgba).unwrap();
    png
}

fn bench(platform: Platform, w: u32, view: ShelfView) -> Bench {
    let d = tmp_root_with_carts(&["Zzz"]);
    let (sys, key, ext) = match platform {
        Platform::Ps1 => ("PS1", "ps1", "iso"),
        _ => ("DC", "dc", "cdi"),
    };
    for stem in ["Comet Alley (Europe)", WITH, WITHOUT, "Quiet Orbit (Europe)", "Sky Lantern (Europe)"] {
        put(&d, &format!("Games/{sys}/{stem}.{ext}"), if ext == "cdi" { CDI } else { &[0; 0x9000] });
        put(&d, &format!("Labels/{sys}/{stem}.png"), &given(&format!("{key}-disc"), [20, 40, 230], true));
        if stem != WITHOUT {
            put(&d, &format!("Boxes/{sys}/{stem}.front.png"), &given(key, [220, 30, 20], false));
        }
    }
    put(&d, "BIOS/dc/boot.bin", b"x");
    let marked = vec![Recent { platform, stem: WITH.into() }];
    let mut state = SlotState {
        clock_set: true,
        pixel_ui: true,
        language: Language::French,
        language_picked: true,
        favorites: marked.clone(),
        finished: marked,
        ..SlotState::default()
    };
    state.shelf_views.set(key, view);
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((w, 480));
    set_pixel(true);
    set_lang(Lang::Fr);
    let mut r = Raster::new();
    dress(&mut a, &mut r, (w, 480), true);
    let (shadow, ..) = tex(&mut r, case_shadow());
    a.set_case_shadow(shadow);
    let (heart, hw, hh) = tex(&mut r, heart_face(slot_ui::HEART_SCALE, slot_ui::HEART_INK));
    a.set_heart_face(heart, hw, hh);
    let (check, cw, ch) = tex(&mut r, check_face(slot_ui::CHECK_SCALE));
    a.set_check_face(check, cw, ch);
    for _ in 0..12 {
        if a.shelf_key() != key {
            through(&mut a, Btn::R1);
        }
    }
    assert_eq!(a.shelf_key(), key);
    let mut b = Bench { d, a, r, list: ShelfListSync::default(), key, w, faces: Vec::new(), insides: Vec::new() };
    b.pick(WITH);
    b
}

impl Bench {
    fn pick(&mut self, stem: &str) {
        for _ in 0..12 {
            if self.a.selected_stem() != Some(stem) {
                let btn = if self.a.shelf_view() == ShelfView::List { Btn::Down } else { Btn::Right };
                through(&mut self.a, btn);
            }
        }
        assert_eq!(self.a.selected_stem(), Some(stem));
        self.settle(1.0);
    }

    /// The frames of so many seconds, each game wanted handed its picture as the workers do.
    fn settle(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.a.update(1.0 / 60.0);
        }
        self.list.sync(&mut self.a, &mut self.r);
        self.a.shed_faces();
        // Its picture first, then what its case holds.
        let mut wants = self.a.face_wants();
        while !wants.is_empty() {
            wants.into_iter().for_each(|want| self.hand(want));
            wants = self.a.face_wants();
        }
    }

    fn hand(&mut self, want: FaceWant) {
        let cart = self.a.face_cart(want.shelf, want.index).unwrap().clone();
        let (face, inside) = slot::cart_build::build(self.d.path(), &cart, want.opens);
        assert!((face.w, face.h) == (CASE_W, CASE_H) || !slot_ui::disc_case(cart.platform));
        let (tex, ..) = self::tex(&mut self.r, face);
        self.faces.push((tex, cart.stem));
        self.a.set_cart_face(want.shelf, want.index, tex);
        if let Some(inside) = inside {
            let (tex, ..) = self::tex(&mut self.r, inside);
            self.insides.push(tex);
            self.a.set_cart_interior(want.shelf, want.index, tex);
        }
    }

    fn frame(&mut self, name: &str) -> Vec<Draw> {
        self.list.sync(&mut self.a, &mut self.r);
        let header = HeaderKey::of(&self.a)
            .map(|key| up(&mut self.r, slot_ui::shelf_header_face(&key.name, key.canvas_w as f32)));
        self.a.set_shelf_header_face(header);
        if let Some(title) = self.a.title_text() {
            let (tex, w, h) = up(&mut self.r, slot_ui::title_line_face(&title));
            self.a.set_shelf_title_face(tex, w, h);
        }
        let mut out = Vec::new();
        self.a.draw(&mut out);
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let px = shoot(&mut self.r, &out, (self.w, 480));
            save_png(&px, (self.w, 480), &format!("{}-{name}-{}", self.key, self.w));
        }
        out
    }

    fn shows(&self, out: &[Draw], stem: &str) -> bool {
        out.iter().any(|d| match d {
            Draw::Tex { tex, .. } | Draw::Part { tex, .. } => self.faces.iter().any(|(t, s)| t == tex && s == stem),
            _ => false,
        })
    }

    /// What of the case's inside is on screen: how many parts of it.
    fn open_parts(&self, out: &[Draw]) -> usize {
        let of = |t: &TexId| self.insides.contains(t);
        out.iter().filter(|d| matches!(d, Draw::Part { tex, .. } | Draw::Quad { tex, .. } if of(tex))).count()
    }
}

const BOTH: [Platform; 2] = [Platform::Ps1, Platform::Dc];

#[test]
fn a_disc_game_is_in_its_case_wherever_it_shows_and_goes_through_the_slot_out_of_it() {
    for (platform, w) in BOTH.into_iter().flat_map(|p| [(p, 640), (p, 720)]) {
        for (view, name) in [(ShelfView::Grid, "grille"), (ShelfView::List, "liste")] {
            let mut b = bench(platform, w, view);
            let out = b.frame(name);
            assert!(b.shows(&out, WITH), "{platform:?} {name}");
        }
        let mut b = bench(platform, w, ShelfView::default());
        let out = b.frame("etagere");
        assert!(b.shows(&out, WITH) && b.open_parts(&out) == 0, "a shut case");
        assert_eq!(b.insides.len(), 1, "only the game in front has what its case holds");
        b.pick(WITHOUT);
        let out = b.frame("sans-jaquette");
        assert!(b.shows(&out, WITHOUT));
        b.pick(WITH);
        let label = b.a.selected_cart().unwrap().label.clone().unwrap();
        let disc = std::fs::read(&label).unwrap();

        b.a.apply(Action::Insert);
        assert!(b.a.launch_notice().is_none());
        let mut opened = Vec::new();
        for step in 0..200 {
            if step % 12 == 0 && b.a.seat() < 1.0 {
                let out = b.frame(&format!("lancement-{:02}", step / 12));
                opened.push(b.open_parts(&out));
            }
            b.a.update(1.0 / 60.0);
        }
        assert_eq!(opened[0], 0, "it starts shut");
        assert!(opened.iter().any(|n| *n >= 3), "its tray, its lid and its disc: {opened:?}");
        assert_eq!(b.a.seat(), 1.0);

        b.a.on_core_ready();
        b.settle(1.0);
        b.a.apply(Action::Eject);
        let mut opened = Vec::new();
        for step in 0..200 {
            if step % 12 == 0 && b.a.seat() > 0.0 {
                let out = b.frame(&format!("ejection-{:02}", step / 12));
                opened.push(b.open_parts(&out));
            }
            b.a.update(1.0 / 60.0);
        }
        assert!(opened.iter().any(|n| *n >= 3), "it opens for its disc: {opened:?}");
        let out = b.frame("retour");
        assert_eq!(b.open_parts(&out), 0, "it shuts again");
        assert_eq!(std::fs::read(&label).unwrap(), disc, "the player's disc is as it was");
    }
}
