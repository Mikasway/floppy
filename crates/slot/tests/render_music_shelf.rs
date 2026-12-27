//! The player's screens as they are drawn, in both styles, both languages and at each width. On
//! its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/wav.rs"]
mod made;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::music::deck::Heard;
use slot::music::faces;
use slot::music::stream::End;
use slot::screen::Screen;
use slot_input::Btn;
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::music::{Notice, Page, Reels, Scene};
use slot_ui::text::set_pixel;

const LONG: &str = "03 The Very Long Title of a Song That Never Quite Fits on One Line (Live in Kyoto, 1997).wav";

fn put(root: &Path, file: &str, seconds: usize) {
    let path = root.join("Music").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sound = match file.ends_with(".wav") {
        // An 8-bit one at the lowest rate: long, and light on the disk.
        true => made::wav(1, 8, 1, 4_000, 4_000 * seconds),
        false => b"ID3".to_vec(),
    };
    std::fs::write(path, sound).unwrap();
}

struct Bench {
    a: App,
    r: Raster,
    size: (u32, u32),
    what: String,
    faces: Vec<Vec<u8>>,
}

impl Bench {
    fn turn(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.a.update(1.0 / 60.0));
    }

    fn press(&mut self, btn: Btn) {
        common::through(&mut self.a, btn);
        self.turn(60);
    }

    /// The folder read, and the lengths of the opened tape when `lengths`.
    fn read(&mut self, lengths: bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.a.update(0.0);
            let done = match faces::of(&self.a).expect("the music's screen").page {
                Page::Notice(Notice::Reading { .. }) => false,
                Page::List(list) => !lengths || list.lines.len() == 2,
                _ => true,
            };
            if done {
                return;
            }
            assert!(Instant::now() < end, "{}: never read", self.what);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn shot(&mut self, name: &str) {
        let scene = faces::of(&self.a).expect("the music's screen");
        self.shot_of(name, &scene);
    }

    fn shot_of(&mut self, name: &str, scene: &Scene) {
        let face = scene.picture();
        assert_eq!((face.w * 2, face.h * 2), self.size, "half the canvas");
        assert!(!self.faces.contains(&face.rgba), "{name} {}: like one before", self.what);
        self.faces.push(face.rgba.clone());
        // The whole frame takes a second and more: without a folder for them, one is enough to see
        // that the app puts the picture up.
        if self.faces.len() > 1 && std::env::var_os("SCRATCH_PNG_DIR").is_none() {
            return;
        }
        let corner = face.rgba[face.rgba.len() - 4..].to_vec();
        let (tex, ..) = up(&mut self.r, face);
        self.a.set_music_face(Some(tex));
        // With two panels the shelf is on the bottom one.
        let mut put_up = false;
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            self.a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(&mut self.r, &out, self.size);
            save_png(&px, self.size, &format!("{name}{tag}-{}", self.what));
            put_up |= px.ends_with(&corner);
        }
        assert!(put_up, "{name} {}: not put up", self.what);
    }
}

/// The left half of the games' shelf comes back, as drawn by the same app: it follows the style,
/// the player doesn't. The clock is on the right.
fn check(lang: Lang, pixel: bool, panel: (u32, u32)) -> Vec<u8> {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    std::fs::create_dir_all(d.path().join("Music")).unwrap();
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let mut b = Bench { a, r, size, what, faces: Vec::new() };
    assert_ne!(b.a.shelf_key(), "music", "slot never opens on it");
    let mut out = Vec::new();
    b.a.draw_screen(if panel.0 == 1024 { Screen::Bottom } else { Screen::Top }, &mut out);
    let games = shoot(&mut b.r, &out, b.size);
    save_png(&games, b.size, &format!("0-jeux-{}", b.what));
    for _ in 0..10 {
        if b.a.shelf_key() == "music" {
            break;
        }
        common::through(&mut b.a, Btn::R1);
    }
    b.read(false);
    b.shot("4-vide");
    let mut reading = faces::of(&b.a).unwrap();
    let folder = "Studio Ensemble/Night Drive".to_string();
    reading.page = Page::Notice(Notice::Reading { folder, found: 128, reels: Reels::default() });
    (reading.ok, reading.back) = (None, false);
    b.shot_of("5-recherche", &reading);

    let root = d.path();
    for i in 1..=9 {
        let name = ["Opening", "Neon Avenue", "", "Rainy Window", "Été à Reykjavík", "Ночной поезд", "Slow Lane", "Harbor Lights", "Last Exit"][i - 1];
        let file = if i == 3 { LONG.to_string() } else { format!("{i:02} {name}.wav") };
        put(root, &format!("Studio Ensemble/Night Drive/{file}"), 40 + 23 * i);
    }
    put(root, "Broken Tapes/01 Tape Hiss from the Attic, Side A (Unmastered).mp3", 0);
    put(root, "The Extremely Long Name of a Compilation Album Nobody Could Ever Remember/01 One.wav", 5);
    put(root, "Zephyr/01 Breeze.wav", 5);
    put(root, "loose.wav", 5);
    b.press(Btn::A);
    b.read(false);
    let at = b.a.music().albums().iter().position(|x| x.name == "Night Drive").expect("the album");
    (0..at).for_each(|_| b.press(Btn::Right));
    b.shot("1-etagere");
    b.press(Btn::A);
    b.read(true);
    b.press(Btn::A);
    let turn = b.a.music_order().expect("it plays").turn;
    b.a.music_heard(Heard { turn, ms: 31_000, end: None });
    b.shot("2-liste");
    b.press(Btn::Down);
    b.press(Btn::Down);
    b.shot("6-titre-long");
    b.turn(150);
    b.shot("6-titre-long-defile");
    b.press(Btn::B);
    b.shot("1-etagere-lecture");
    // On its way from one tape to the next.
    common::through(&mut b.a, Btn::Right);
    b.turn(3);
    b.shot("1-etagere-glisse");
    b.turn(60);
    b.shot("1-etagere-nom-long");
    let bad = b.a.music().albums().iter().position(|x| x.name == "Broken Tapes").expect("the album");
    (0..9).for_each(|_| b.press(Btn::Left));
    (0..bad).for_each(|_| b.press(Btn::Right));
    b.press(Btn::A);
    b.press(Btn::A);
    let turn = b.a.music_order().expect("it tries").turn;
    b.a.music_heard(Heard { turn, ms: 0, end: Some(End::Bad) });
    b.shot("3-illisible");
    let row = size.0 as usize * 4;
    games.chunks(row).flat_map(|line| &line[..row / 2]).copied().collect()
}

#[test]
fn the_players_screens_are_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            let [normal, pixel] = [false, true].map(|pixel| check(lang, pixel, panel));
            assert!(normal != pixel, "{panel:?}: the style is not on");
        }
    }
}
