//! The wall of collections as it is drawn, in pixels, in both languages, both themes and at each
//! width. On its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the
//! pictures; `SCRATCH_LABELS_DIR` gives real labels to the games, `<system>/<stem>.png`.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::collection_wall_faces::WallSync;
use slot::shelf_header_faces::HeaderKey;
use slot_input::Btn;
use slot_store::{write_slot_state, Appearance, Language, Platform, Recent, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{title_line_face, TexId, UndoFace};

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
                // Each is drawn once for all the walls.
                static DRAWN: Mutex<BTreeMap<String, UndoFace>> = Mutex::new(BTreeMap::new());
                let mut drawn = DRAWN.lock().unwrap();
                let face = drawn.entry(cart.stem.clone()).or_insert_with(|| {
                    let face = slot::cart_build::face(a.root().unwrap(), cart);
                    UndoFace { rgba: face.rgba, w: face.w, h: face.h }
                });
                r.tex(face.w, face.h, face.rgba.clone())
            });
            a.set_cart_face(want.shelf, want.index, tex);
        }
        self.wall.sync(a, r);
        let header = HeaderKey::of(a).map(|k| up(r, k.face()));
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
        self.now(name)
    }

    /// The frame as it is.
    fn now(&mut self, name: &str) -> Vec<u8> {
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

/// Games of several consoles, `<system> <number> (USA)`, with their label when there is a folder of them.
fn games(root: &Path) {
    let real = std::env::var("SCRATCH_LABELS_DIR").ok();
    for (sys, ext) in [("SNES", "sfc"), ("NES", "nes"), ("MD", "md"), ("GB", "gb"), ("GBA", "gba"), ("PS1", "iso")] {
        for n in 0..12 {
            let stem = format!("{sys} {n} (USA)");
            let put = |file: String, bytes: &[u8]| {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, bytes).unwrap();
            };
            put(format!("Games/{sys}/{stem}.{ext}"), &[0; 0x9000]);
            let (dir, end) = if sys == "PS1" { ("Boxes", "front.png") } else { ("Labels", "png") };
            let label = real.as_ref().and_then(|real| std::fs::read(format!("{real}/{sys}/{stem}.{end}")).ok());
            if let Some(label) = label {
                put(format!("{dir}/{sys}/{stem}.{end}"), &label);
            }
        }
    }
}

/// The lines of a collection, of games by their system and number.
fn list(games: &[(&str, u32)]) -> String {
    games.iter().map(|(sys, n)| format!("{}/{sys} {n} (USA)\n", sys.to_lowercase())).collect()
}

const ARCADE: [(&str, u32); 4] = [("MD", 11), ("SNES", 6), ("NES", 9), ("GB", 1)];
const TRIPS: [(&str, u32); 6] = [("PS1", 0), ("SNES", 3), ("GB", 5), ("MD", 2), ("NES", 1), ("GBA", 2)];
const RACES: [(&str, u32); 4] = [("MD", 9), ("GBA", 3), ("GB", 2), ("SNES", 1)];
const PUZZLE: [(&str, u32); 6] = [("GBA", 5), ("NES", 8), ("SNES", 8), ("GB", 3), ("MD", 4), ("GBA", 6)];
const JAPAN: [(&str, u32); 3] = [("SNES", 0), ("MD", 1), ("GB", 7)];

/// The wall of a card with these collections: Favorites on top unless `loved` is false.
fn scene(lang: Lang, light: bool, width: u32, loved: bool, collections: &[(&str, String)]) -> (tempfile::TempDir, Scene) {
    let fr = lang == Lang::Fr;
    let tag = format!("{}-{width}{}", if fr { "fr" } else { "en" }, if light { "-clair" } else { "" });
    let d = tmp_root_with_carts(&["Zelda"]);
    let root = d.path();
    games(root);
    for (name, body) in collections {
        put(root, name, body);
    }
    picture(&root.join("Wallpapers/Lac.png"));
    if !loved {
        std::fs::create_dir_all(root.join("Config")).unwrap();
        std::fs::write(root.join("Config/visibility.txt"), "shelf=favorites\n").unwrap();
    }
    let fav = |platform, sys: &str, n: u32| Recent { platform, stem: format!("{sys} {n} (USA)") };
    let state = SlotState {
        clock_set: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        shelf: Some("collections".into()),
        favorites: vec![
            fav(Platform::Snes, "SNES", 10),
            fav(Platform::Nes, "NES", 6),
            fav(Platform::Md, "MD", 7),
            fav(Platform::Gba, "GBA", 1),
            fav(Platform::Gb, "GB", 1),
            fav(Platform::Gba, "GBA", 4),
            fav(Platform::Gba, "GBA", 7),
        ],
        ..SlotState::default()
    };
    write_slot_state(root, &state).unwrap();
    let mut a = App::boot(root);
    a.set_panel((width, 480));
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    if let Some(night) = std::env::var_os("SCRATCH_WALLPAPER").and_then(|p| slot_ui::wallpaper_face(Path::new(&p), size.0, size.1)) {
        let night = r.tex(size.0, size.1, night);
        a.set_ground(night);
        a.set_wallpaper(night);
    }
    if light {
        let faces = [slot_ui::slot_back_light(), slot_ui::slot_front_light()];
        let [back, front] = faces.map(|p| r.tex(slot_ui::SLOT_W, slot_ui::SLOT_H, p.to_vec()));
        a.set_slot_faces(back, front);
    }
    let s = Scene { a, r, wall: Default::default(), carts: HashMap::new(), tag };
    assert_eq!(s.a.shelf_key(), "collections");
    (d, s)
}

fn check(lang: Lang, light: bool, width: u32) {
    let fr = lang == Lang::Fr;
    let empty = if fr { "À finir" } else { "To finish" };
    let (races, trips) = if fr { ("Courses", "Aventures") } else { ("Races", "Adventures") };
    let nine = [
        ("Arcade", list(&ARCADE)),
        (trips, list(&TRIPS)),
        (races, list(&RACES)),
        (LONG, list(&JAPAN)),
        ("Pokémon", list(&[("GBA", 8)])),
        ("Puzzle", list(&PUZZLE)),
        ("RPG", list(&[("SNES", 2), ("SNES", 4), ("SNES", 5)])),
        (empty, String::new()),
        ("Voyages", format!("{}cover=Lac.png\n", list(&TRIPS))),
    ];
    let mut all = Vec::new();
    let (_d, mut s) = scene(lang, light, width, true, &nine[..2]);
    let words: Vec<String> = s.a.wall_view().unwrap().tiles.iter().map(|t| t.front().games).collect();
    assert_eq!(words[0], if fr { "7 jeux" } else { "7 games" });
    all.push(s.shot("1-deux-collections"));
    s.pick("Arcade");
    all.push(s.shot("2-ouverture-1"));
    common::through(&mut s.a, Btn::A);
    for name in ["2-ouverture-2", "2-ouverture-3"] {
        s.faces();
        all.push(s.now(name));
        (0..6).for_each(|_| s.a.update(1.0 / 60.0));
    }
    assert_eq!(s.a.shelf_key(), "collection/Arcade");
    s.press(Btn::B);
    assert_eq!(s.a.shelf_key(), "collections", "B is back on the wall");
    s.pick("New Collection");
    all.push(s.shot("3-nouvelle"));
    s.pick("Favorites");
    s.press(Btn::A);
    assert_eq!(s.a.shelf_key(), "favorites");

    let (_d, mut s) = scene(lang, light, width, true, &nine);
    all.push(s.shot("4-neuf-collections"));
    s.pick(LONG);
    all.push(s.shot("5-nom-long"));
    s.pick("RPG");
    all.push(s.shot("6-neuf-plus-bas"));
    s.pick(empty);
    all.push(s.shot("7-collection-vide"));
    s.pick("Voyages");
    all.push(s.shot("8-couverture"));
    let (_d, mut s) = scene(lang, light, width, false, &nine);
    all.push(s.shot("9-sans-favoris"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "screen {i} looks like one before");
    }
}

#[test]
fn the_wall_in_both_languages_themes_and_widths() {
    std::env::remove_var("SLOT_LANG");
    for (lang, light, width) in [
        (Lang::Fr, false, 720),
        (Lang::Fr, false, 640),
        (Lang::En, false, 720),
        (Lang::En, false, 640),
        (Lang::Fr, true, 720),
    ] {
        check(lang, light, width);
    }
}
