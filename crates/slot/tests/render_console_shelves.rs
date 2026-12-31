//! The consoles' shelves as they are drawn: how high the game in front stands, the shelf's name at
//! the top, and the bar of the shelf that has no slot. On its own: the language is the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::collections::HashMap;

use common::{app_booting_at, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::achievements::Plate;
use slot::app::App;
use slot::collection_wall_faces::WallSync;
use slot::music::faces;
use slot::shelf_header_faces::HeaderKey;
use slot_gfx::{Draw, TexId, OUT_W};
use slot_input::Btn;
use slot_store::{write_slot_state, Appearance, Language, Platform, Recent, ShelfView, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::music::Page;
use slot_ui::{hud_word, title_line_face, ConsoleSlot, SLOT_H};
use tempfile::TempDir;

/// Each console's shelf, folder and extension.
const GAMES: [(&str, &str, &str); 9] = [
    ("nes", "NES", "nes"),
    ("snes", "SNES", "sfc"),
    ("md", "MD", "md"),
    ("gb", "GB", "gb"),
    ("gbc", "GBC", "gbc"),
    ("gba", "GBA", "gba"),
    ("ps1", "PS1", "iso"),
    ("dc", "DC", "cdi"),
    ("ports", "PORTS", "port"),
];

const CDI: &[u8] = b"image\x06\x00\x00\x80\x05\x00\x00\x00";
const PORT_FILES: [&str; 7] = [
    "System/external/port.sh",
    "System/PPSSPP/lib/libSDL2-2.0.so.0",
    "Games/PORTS/blobbyvolley2/blobby.aarch64",
    "Games/PORTS/blobbyvolley2/gptokeyb",
    "Games/PORTS/blobbyvolley2/blobby.gptk",
    "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
    "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
];

struct Bench {
    d: TempDir,
    a: App,
    r: Raster,
    wall: WallSync,
    slots: HashMap<ConsoleSlot, [TexId; 2]>,
    carts: Vec<TexId>,
    header: TexId,
    /// The trophy counter to show.
    plate: Option<(TexId, u32, u32)>,
    tag: String,
    size: (u32, u32),
    light: bool,
}

fn bench(lang: Lang, (w, h): (u32, u32), light: bool, view: ShelfView) -> Bench {
    std::env::remove_var("SLOT_LANG");
    let d = tmp_root_with_carts(&["Emerald"]);
    let put = |path: String, bytes: &[u8]| {
        let path = d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let mut finished = Vec::new();
    for (_, dir, ext) in GAMES {
        let bytes: &[u8] = match ext {
            "cdi" => CDI,
            "port" => b"blobbyvolley2\n",
            _ => &[0; 0x9000],
        };
        for stem in ["Comet Alley (USA)", "Meteor Garden (USA)", "Night Harbour (USA)"] {
            put(format!("Games/{dir}/{stem}.{ext}"), bytes);
        }
        let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == dir).unwrap();
        finished.push(Recent { platform, stem: "Meteor Garden (USA)".into() });
    }
    put("Games/MD/Virtua Racing (USA).md".into(), &[0; 0x9000]);
    PORT_FILES.iter().for_each(|file| put(file.to_string(), b"x"));
    put("BIOS/dc/boot.bin".into(), b"x");
    put("Music/Night Drive/01 Opening.mp3".into(), b"ID3");
    let mut state = SlotState {
        clock_set: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        show_titles: true,
        language: if lang == Lang::Fr { Language::French } else { Language::English },
        language_picked: true,
        show_recents: true,
        recents: vec![finished[0].clone()],
        favorites: vec![finished[1].clone()],
        finished,
        ..SlotState::default()
    };
    GAMES.iter().for_each(|(key, ..)| state.shelf_views.set(key, view));
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((w, h));
    set_lang(lang);
    let mut r = Raster::new();
    dress(&mut a, &mut r, (w, h), true);
    if light {
        for (word, clock) in [("21:48", true), ("76%", false)] {
            let (tex, w, _) = up(&mut r, hud_word(word, slot_ui::footer_ink(true)));
            if clock { a.set_shelf_clock_face(tex, w) } else { a.set_battery_percent_face(tex, w) }
        }
    }
    if let Some(wall) = std::env::var_os("SCRATCH_WALLPAPER") {
        let wall = slot_ui::wallpaper_face(std::path::Path::new(&wall), w, h).unwrap();
        let wall = r.tex(w, h, wall);
        a.set_ground(wall);
        a.set_wallpaper(wall);
    }
    let shadow = slot_ui::case_shadow();
    a.set_case_shadow(r.tex(shadow.w, shadow.h, shadow.rgba));
    let check = slot_ui::check_face(slot_ui::CHECK_SCALE);
    let (cw, ch) = (check.w, check.h);
    a.set_check_face(r.tex(cw, ch, check.rgba), cw, ch);
    let tag = format!("{}-{w}x{h}-{}", if lang == Lang::Fr { "fr" } else { "en" }, if light { "clair" } else { "sombre" });
    Bench { d, a, r, wall: WallSync::default(), slots: HashMap::new(), carts: Vec::new(), header: TexId::from_raw(0), plate: None, tag, size: (w, h), light }
}

impl Bench {
    /// One frame, all that is wanted handed over first, as the frontend does.
    fn frame(&mut self) -> Vec<Draw> {
        self.a.update(1.0 / 60.0);
        if let Some(face) = self.plate {
            self.a.achievements_mut().pose_plate(Plate { unlocked: 112, total: 112, sparkle: None }, face);
        }
        for want in self.a.face_wants() {
            let cart = self.a.face_cart(want.shelf, want.index).unwrap().clone();
            let (face, inside) = slot::cart_build::build(self.d.path(), &cart, want.opens);
            let tex = self.r.tex(face.w, face.h, face.rgba);
            self.carts.push(tex);
            self.a.set_cart_face(want.shelf, want.index, tex);
            if let Some(inside) = inside {
                let tex = self.r.tex(inside.w, inside.h, inside.rgba);
                self.a.set_cart_interior(want.shelf, want.index, tex);
            }
        }
        let (want, r, light) = (self.a.wanted_slot(), &mut self.r, self.light);
        let faces = *self.slots.entry(want).or_insert_with(|| want.faces(light).map(|f| r.tex(OUT_W, SLOT_H, f)));
        self.a.set_console_slot(want, faces);
        if let Some(header) = HeaderKey::of(&self.a).map(|key| up(r, key.face())) {
            self.header = header.0;
            self.a.set_shelf_header_face(Some(header));
        }
        if let Some((tex, w, h)) = self.a.slot_text().map(|text| up(r, title_line_face(&text))) {
            self.a.set_shelf_platform_face(tex, w, h);
        }
        if let Some((tex, w, h)) = self.a.title_text().map(|text| up(r, title_line_face(&text))) {
            self.a.set_shelf_title_face(tex, w, h);
        }
        self.wall.sync(&mut self.a, &mut self.r);
        let music = faces::of(&self.a).map(|scene| up(&mut self.r, scene.picture()).0);
        self.a.set_music_face(music);
        let mut out = Vec::new();
        self.a.draw(&mut out);
        out
    }

    fn save(&mut self, out: &[Draw], name: &str) {
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let px = shoot(&mut self.r, out, self.size);
            save_png(&px, self.size, &format!("{name}-{}", self.tag));
        }
    }

    /// The tapes and the crates come from threads.
    fn settle(&mut self, key: &str) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while key == "music" && !matches!(faces::of(&self.a).expect("the tapes").page, Page::Shelf(_)) {
            assert!(std::time::Instant::now() < until, "the folder is never read");
            self.a.update(1.0 / 60.0);
        }
        self.frame();
        while !self.wall.all_in() {
            assert!(std::time::Instant::now() < until, "the crates are never drawn");
            self.frame();
        }
    }

    fn go_to(&mut self, key: &str) {
        for _ in 0..16 {
            if self.a.shelf_key() == key {
                break;
            }
            through(&mut self.a, Btn::R1);
        }
        assert_eq!(self.a.shelf_key(), key);
    }

    /// The bottom of the game in front, and of the one after it.
    fn feet(&self, out: &[Draw]) -> [f32; 2] {
        let mid = self.size.0 as f32 / 2.0;
        let carts = out.iter().filter_map(|d| match *d {
            Draw::Tex { tex, x, y, w, h, .. } if self.carts.contains(&tex) => Some((x + w / 2.0, y + h)),
            _ => None,
        });
        let carts: Vec<_> = carts.collect();
        let front = carts.iter().find(|(x, _)| (x - mid).abs() < 2.0).expect("the game in front").1;
        let beside = carts.iter().find(|(x, _)| *x > mid + 50.0).expect("the next one").1;
        [front, beside]
    }

    fn rect(&self, out: &[Draw], want: TexId) -> Option<[f32; 4]> {
        out.iter().find_map(|d| match *d {
            Draw::Tex { tex, x, y, w, h, .. } if tex == want => Some([x, y, w, h]),
            _ => None,
        })
    }
}

/// One test for all: the language is the process's.
#[test]
fn the_shelves_are_drawn() {
    the_games_stand_as_high_and_every_shelf_has_its_name_at_the_top();
    the_bar_of_the_music_and_of_the_collections_is_bare();
    the_shelves_on_every_screen_under_both_bars();
}

fn the_games_stand_as_high_and_every_shelf_has_its_name_at_the_top() {
    for (lang, w) in [(Lang::En, 640), (Lang::En, 720), (Lang::Fr, 640), (Lang::Fr, 720)] {
        let mut b = bench(lang, (w, 480), false, ShelfView::default());
        b.go_to("snes");
        (0..60).for_each(|_| drop(b.frame()));
        let out = b.frame();
        let snes = b.feet(&out);
        for (key, ..) in GAMES {
            b.go_to(key);
            b.frame();
            let count = if b.a.finished_on_shelf().is_some_and(|(_, all)| all == 3) { "1/3" } else { "1/4" };
            assert!(b.a.slot_text().is_some_and(|text| text.starts_with(count)), "{key}: {:?}", b.a.slot_text());
            let out = b.frame();
            b.save(&out, &format!("{key}-arrivee"));
            (0..120).for_each(|_| drop(b.frame()));
            let out = b.frame();
            b.save(&out, key);
            if ["md", "ps1", "dc", "ports"].contains(&key) {
                assert_eq!(b.feet(&out), snes, "{key} at {w}");
            }
            let under = |d: &Draw| matches!(d, Draw::Tex { tex, .. } if *tex == b.header);
            let game = |d: &Draw| matches!(d, Draw::Tex { tex, .. } if b.carts.contains(tex));
            let at = out.iter().position(under).unwrap_or_else(|| panic!("no name on {key}"));
            assert!(out.iter().position(game).unwrap() > at, "the name is over the games of {key}");

            // Beside the widest counter there is.
            let face = slot_ui::trophy_plate_face(112, 112, None, false);
            let plate = up(&mut b.r, face);
            b.plate = Some(plate);
            let out = b.frame();
            b.plate = None;
            b.save(&out, &format!("{key}-trophees"));
            let (header, plate) = (b.rect(&out, b.header).unwrap(), b.rect(&out, plate.0).expect("the counter"));
            assert!(header[0] + header[2] < plate[0], "{key} at {w}: {header:?} meets {plate:?}");
        }
        b.go_to("recents");
        (0..60).for_each(|_| drop(b.frame()));
        let out = b.frame();
        b.save(&out, "recents");
        assert!(b.rect(&out, b.header).is_some(), "no name on Recents");
    }
    for (view, name) in [(ShelfView::Grid, "grille"), (ShelfView::List, "liste")] {
        let mut b = bench(Lang::Fr, (720, 480), false, view);
        b.go_to("snes");
        (0..60).for_each(|_| drop(b.frame()));
        let out = b.frame();
        b.save(&out, &format!("snes-{name}"));
        assert_eq!(out.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == b.header)).count(), 1);
    }
}

/// No game goes in from there: the bar has no slot, and the time once.
fn the_bar_of_the_music_and_of_the_collections_is_bare() {
    for (lang, w) in [(Lang::En, 640), (Lang::En, 720), (Lang::Fr, 640), (Lang::Fr, 720)] {
        let mut b = bench(lang, (w, 480), false, ShelfView::default());
        let (clock, cw, _) = up(&mut b.r, hud_word("21:48", slot_ui::footer_ink(false)));
        b.a.set_shelf_clock_face(clock, cw);
        for key in ["music", "collections"] {
            b.go_to(key);
            b.settle(key);
            let out = b.frame();
            b.save(&out, key);
            let slots: Vec<TexId> = b.slots.values().flatten().copied().collect();
            let bar = out.iter().filter_map(|d| match *d {
                Draw::Part { w, tex, uv, .. } if slots.contains(&tex) => Some((w, uv[0] + uv[2])),
                _ => None,
            });
            let bar: Vec<_> = bar.collect();
            let plain = 200.0 / OUT_W as f32 + 1e-4;
            assert!(bar.iter().all(|(_, to)| *to <= plain), "a slot on {key}: {bar:?}");
            assert_eq!(bar.iter().map(|(w, _)| w).sum::<f32>(), w as f32, "{key}");
            let times = out.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == clock));
            assert_eq!(times.count(), 1, "the time on {key}");
        }
    }
}

/// The screens of the consoles this runs on, the bar light and dark: for the eye.
fn the_shelves_on_every_screen_under_both_bars() {
    for (size, light) in [(720, 480), (640, 480), (720, 720)].into_iter().flat_map(|s| [(s, true), (s, false)]) {
        let mut b = bench(Lang::Fr, size, light, ShelfView::default());
        for (key, ..) in GAMES {
            b.go_to(key);
            b.plate = Some(up(&mut b.r, slot_ui::trophy_plate_face(23, 94, None, light)));
            (0..150).for_each(|_| drop(b.frame()));
            let out = b.frame();
            b.save(&out, &format!("ecran-{key}"));
            let name = b.rect(&out, b.header).expect("a name");
            let plate = b.rect(&out, b.plate.unwrap().0).unwrap_or_else(|| panic!("no counter on {key} at {size:?}"));
            assert!(name[0] + name[2] < plate[0], "{key} at {size:?}");
            if key == "md" {
                through(&mut b.a, Btn::Left);
                assert_eq!(b.a.selected_stem(), Some("Virtua Racing (USA)"));
                (0..150).for_each(|_| drop(b.frame()));
                let out = b.frame();
                b.save(&out, "ecran-md-virtua-racing");
            }
            if key == "gba" {
                for (own, name) in [(true, "badge"), (false, "coupe")] {
                    let badge = slot_ui::achievement_badge_face(&[0x30, 0x70, 0xd0, 0xff].repeat(64 * 64), 64, 64, false, slot_ui::POPUP_BADGE_PX);
                    let words = ["Succès !", "Premier château"];
                    let said = slot_ui::unlock_popup_face(own.then_some(&badge), words, Some("+10"), size.0 - 40, light);
                    let mut out = out.clone();
                    slot_ui::draw_unlock_popup(b.a.canvas(), Some(up(&mut b.r, said)), 1.0, &mut out);
                    b.save(&out, &format!("ecran-succes-{name}"));
                }
            }
        }
        let mut b = bench(Lang::Fr, size, light, ShelfView::default());
        for key in ["music", "collections"] {
            b.go_to(key);
            b.settle(key);
            let out = b.frame();
            b.save(&out, &format!("ecran-{key}"));
        }
    }
}
