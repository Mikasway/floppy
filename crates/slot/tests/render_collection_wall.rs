//! The wall of collections as it is drawn, in pixels, in both languages, both themes and at each
//! width. On its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the
//! pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::collections::HashMap;
use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::collection_wall_faces::WallSync;
use slot::shelf_header_faces::HeaderKey;
use slot_input::Btn;
use slot_store::{write_slot_state, Appearance, Language, Platform, Recent, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, shelf_header_face, title_line_face, TexId};

const LONG: &str = "Les plus grandes aventures de mon été 26";

fn put(root: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(root.join("Collections")).unwrap();
    std::fs::write(root.join(format!("Collections/{name}.txt")), body).unwrap();
}

/// A dusk of two hills.
fn picture(path: &Path) {
    let (w, h) = (240i32, 160i32);
    let mut art = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let hill = 100 + (x - 70).abs() / 3;
            let near = 130 - (x - 170).abs() / 5;
            let c = if y > near.max(110) { [18, 40, 60] } else if y > hill { [40, 62, 100] } else { [70 + y as u8 / 2, 90, 150] };
            art.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&art).unwrap();
}

struct Scene {
    a: App,
    r: Raster,
    wall: WallSync,
    carts: HashMap<String, TexId>,
    tag: String,
}

impl Scene {
    fn faces(&mut self) {
        let (a, r) = (&mut self.a, &mut self.r);
        for want in a.face_wants() {
            let cart = a.face_cart(want.shelf, want.index).expect("a cart");
            let tex = *self.carts.entry(cart.stem.clone()).or_insert_with(|| {
                let face = cart_face(cart);
                r.tex(face.w, face.h, face.rgba)
            });
            a.set_cart_face(want.shelf, want.index, tex);
        }
        self.wall.sync(a, r);
        let header = HeaderKey::of(a).map(|k| up(r, shelf_header_face(&k.name, k.canvas_w as f32)));
        a.set_shelf_header_face(header);
        let text = a.title_text().or_else(|| a.slot_text());
        if let Some(text) = text {
            let (tex, w, h) = up(r, title_line_face(&text));
            a.set_shelf_title_face(tex, w, h);
        }
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.faces();
            (0..60).for_each(|_| self.a.update(1.0 / 60.0));
        }
        self.faces();
    }

    fn shot(&mut self, name: &str) -> Vec<u8> {
        self.settle();
        // The covers are read by a thread.
        for _ in 0..200 {
            if !self.a.wall_view().is_some_and(|w| w.tiles.iter().any(|t| t.cover.is_some())) || self.wall.covers_in() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.faces();
        }
        let size = (self.a.canvas().w as u32, self.a.canvas().h as u32);
        let mut out = Vec::new();
        self.a.draw(&mut out);
        let px = shoot(&mut self.r, &out, size);
        save_png(&px, size, &format!("{name}-{}", self.tag));
        px
    }

    fn press(&mut self, btn: Btn) {
        common::through(&mut self.a, btn);
        self.settle();
    }

    fn pick(&mut self, name: &str) {
        for _ in 0..20 {
            if self.a.wall_view().unwrap().tiles.iter().any(|t| t.picked && t.name == name) {
                return;
            }
            self.press(Btn::Right);
        }
        panic!("no {name}");
    }
}

fn check(lang: Lang, light: bool, width: u32) {
    let fr = lang == Lang::Fr;
    let tag = format!("{}-{width}-{}", if fr { "fr" } else { "en" }, if light { "clair" } else { "sombre" });
    let gba = ["Advance Wars", "Golden Sun", "Metroid Fusion", "Pokemon Emerald", "Wario Land 4", "Zelda"];
    let d = tmp_root_with_carts(&gba);
    write_gb_cart(&d, "Catrap", "CATRAP");
    write_gb_cart(&d, "Tetris", "TETRIS");
    let root = d.path();
    let empty = if fr { "À finir cet été" } else { "Finish this summer" };
    put(root, "Courses entre amis", "gba/Advance Wars\ngb/Tetris\ngba/Golden Sun\ngba/Zelda\n");
    put(root, "Pokémon", "gba/Pokemon Emerald\n");
    put(root, "Voyages", "gba/Metroid Fusion\ngb/Catrap\ncover=Lac.png\n");
    put(root, empty, "");
    put(root, LONG, "gba/Zelda\ngb/Catrap\n");
    picture(&root.join("Wallpapers/Lac.png"));
    let fav = |platform, stem: &str| Recent { platform, stem: stem.into() };
    let mut favorites: Vec<Recent> = gba.iter().map(|s| fav(Platform::Gba, s)).collect();
    favorites.push(fav(Platform::Gb, "Catrap"));
    let state = SlotState {
        clock_set: true,
        pixel_ui: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        shelf: Some("collections".into()),
        favorites,
        ..SlotState::default()
    };
    write_slot_state(root, &state).unwrap();
    let mut a = App::boot(root);
    a.set_panel((width, 480));
    set_pixel(true);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    if light {
        let faces = [slot_ui::slot_back_light_pixel(), slot_ui::slot_front_light_pixel()];
        let [back, front] = faces.map(|p| r.tex(slot_ui::SLOT_W, slot_ui::SLOT_H, p.to_vec()));
        a.set_slot_faces(back, front);
    }
    let mut s =
        Scene { a, r, wall: Default::default(), carts: HashMap::new(), tag };
    assert_eq!(s.a.shelf_key(), "collections");
    let words: Vec<String> = s.a.wall_view().unwrap().tiles.iter().map(|t| t.front().games).collect();
    assert_eq!(words[0], if fr { "7 jeux" } else { "7 games" });
    let mut all = vec![s.shot("1-mur")];
    s.pick("Pokémon");
    all.push(s.shot("2-encart-choisi"));
    s.pick("Favorites");
    s.press(Btn::A);
    assert_eq!(s.a.shelf_key(), "favorites");
    all.push(s.shot("3-interieur-favoris"));
    s.a.apply(slot_input::Action::GbaDown(Btn::B));
    s.a.apply(slot_input::Action::GbaUp(Btn::B));
    assert_eq!(s.a.shelf_key(), "collections", "B is back on the wall");
    s.pick(empty);
    all.push(s.shot("4-collection-vide"));
    s.pick(LONG);
    all.push(s.shot("5-nom-long"));
    s.pick("New Collection");
    all.push(s.shot("6-nouvelle"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "screen {i} looks like one before");
    }
}

#[test]
fn the_wall_in_both_languages_themes_and_widths() {
    std::env::remove_var("SLOT_LANG");
    for lang in [Lang::Fr, Lang::En] {
        for light in [false, true] {
            for width in [640, 720] {
                check(lang, light, width);
            }
        }
    }
}
