//! The music player's screens as they are drawn: an app of its own, in one style, one language and
//! at one size. Taken in by its path, after `common`, `made`, `picture` and `raster`.

use std::path::Path;
use std::time::{Duration, Instant};

use slot::app::App;
use slot::music::faces;
use slot::screen::Screen;
use slot_input::Btn;
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::music::{Notice, Page, Scene};
use slot_ui::text::set_pixel;
use tempfile::TempDir;

use crate::common::{self, tmp_root_with_carts};
use crate::made;
use crate::picture::{dress, save_png, shoot, up};
use crate::raster::Raster;

pub fn put(root: &Path, file: &str, seconds: usize) {
    let path = root.join("Music").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sound = match file.ends_with(".wav") {
        // An 8-bit one at the lowest rate: long, and light on the disk.
        true => made::wav(1, 8, 1, 4_000, 4_000 * seconds),
        false => b"ID3".to_vec(),
    };
    std::fs::write(path, sound).unwrap();
}

pub struct Bench {
    pub a: App,
    pub r: Raster,
    pub size: (u32, u32),
    pub what: String,
    pub faces: Vec<Vec<u8>>,
}

impl Bench {
    pub fn turn(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.a.update(1.0 / 60.0));
    }

    pub fn press(&mut self, btn: Btn) {
        common::through(&mut self.a, btn);
        self.turn(60);
    }

    /// The folder read, and the lengths of the opened tape when `lengths`.
    pub fn read(&mut self, lengths: bool) {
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

    pub fn shot(&mut self, name: &str) {
        let scene = faces::of(&self.a).expect("the music's screen");
        self.shot_of(name, &scene);
    }

    pub fn shot_of(&mut self, name: &str, scene: &Scene) {
        let face = scene.picture();
        assert_eq!((face.w * 2, face.h * 2), self.size, "half the canvas");
        assert!(!self.faces.contains(&face.rgba), "{name} {}: like one before", self.what);
        self.faces.push(face.rgba.clone());
        // The whole frame takes a second and more: without a folder for them, one is enough to see
        // that the app puts the picture up.
        if self.faces.len() > 1 && std::env::var_os("SCRATCH_PNG_DIR").is_none() {
            return;
        }
        // The last square of the picture nothing is seen through.
        let last = face.rgba.chunks_exact(4).rposition(|p| p[3] == 255).expect("a picture");
        let square = face.rgba[last * 4..][..4].to_vec();
        let (x, y) = (last as u32 % face.w * 2, last as u32 / face.w * 2);
        let at = ((y * self.size.0 + x) * 4) as usize;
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
            put_up |= px[at..at + 4] == square;
        }
        assert!(put_up, "{name} {}: not put up", self.what);
    }
}

impl Bench {
    /// On the games' shelf of a card whose `Music` folder is empty.
    pub fn open(lang: Lang, pixel: bool, panel: (u32, u32)) -> (TempDir, Bench) {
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
        let b = Bench { a, r, size, what, faces: Vec::new() };
        (d, b)
    }

    /// To the music, its folder read.
    pub fn open_music(&mut self) {
        for _ in 0..10 {
            if self.a.shelf_key() == "music" {
                break;
            }
            common::through(&mut self.a, Btn::R1);
        }
        self.read(false);
    }
}
