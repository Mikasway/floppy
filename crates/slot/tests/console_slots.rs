//! The bar's slot is the one of the console of the game in front: on the shelf, on its way in,
//! seated, and on its way out. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::collections::HashMap;
use std::sync::LazyLock;

use common::{app_booting_at, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot_gfx::{Draw, TexId, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Language, Platform, Recent, SlotState};
use slot_ui::{case_shadow, footer_ink, hud_word, ConsoleSlot, SLOT_H};
use tempfile::TempDir;

const GAMES: [(Platform, &str, ConsoleSlot); 14] = [
    (Platform::Gba, "GBA/Alpha.gba", ConsoleSlot::Gba),
    (Platform::Gb, "GB/Alpha.gb", ConsoleSlot::Gb),
    (Platform::Gbc, "GBC/Alpha.gbc", ConsoleSlot::Gbc),
    (Platform::Nes, "NES/Alpha (USA).nes", ConsoleSlot::Nes),
    (Platform::Nes, "NES/Beta (Japan).nes", ConsoleSlot::Famicom),
    (Platform::Snes, "SNES/Alpha (Europe).sfc", ConsoleSlot::Snes),
    (Platform::Md, "MD/Alpha (Europe).md", ConsoleSlot::MegaDrive),
    (Platform::Sms, "SMS/Alpha (Europe).sms", ConsoleSlot::MasterSystem),
    (Platform::Gg, "GG/Alpha (Europe).gg", ConsoleSlot::GameGear),
    (Platform::NeoGeo, "NEOGEO/Alpha.neo", ConsoleSlot::NeoGeo),
    (Platform::Ps1, "PS1/Alpha (Europe).iso", ConsoleSlot::Ps1),
    (Platform::Dc, "DC/Alpha (Europe).cdi", ConsoleSlot::Dreamcast),
    (Platform::Psp, "PSP/Alpha (Europe).iso", ConsoleSlot::Psp),
    (Platform::Port, "PORTS/Blobby Volley 2.port", ConsoleSlot::Pc),
];

const PORT_FILES: [&str; 7] = [
    "System/external/port.sh",
    "System/PPSSPP/lib/libSDL2-2.0.so.0",
    "Games/PORTS/blobbyvolley2/blobby.aarch64",
    "Games/PORTS/blobbyvolley2/gptokeyb",
    "Games/PORTS/blobbyvolley2/blobby.gptk",
    "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
    "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
];

fn games() -> Vec<(Platform, &'static str, ConsoleSlot)> {
    #[allow(unused_mut)]
    let mut games = GAMES.to_vec();
    #[cfg(feature = "nds")]
    games.push((Platform::Nds, "NDS/Alpha.nds", ConsoleSlot::Nds));
    games
}

fn stem(path: &str) -> &str {
    path.split_once('/').unwrap().1.rsplit_once('.').unwrap().0
}

struct Bench {
    _d: TempDir,
    a: App,
    r: Raster,
    w: u32,
    slots: HashMap<ConsoleSlot, [TexId; 2]>,
}

fn bench(w: u32, light: bool) -> Bench {
    // Where a PSP game or a port is handed over to its launcher, on a BaseOS that has its udevd.
    static RUN: LazyLock<TempDir> = LazyLock::new(|| {
        let run = tempfile::tempdir().unwrap();
        std::fs::create_dir(run.path().join("udev")).unwrap();
        std::fs::write(run.path().join("udev/baseos-udevd.lock"), b"").unwrap();
        run
    });
    std::env::set_var("SLOT_RUN", RUN.path());
    let d = tmp_root_with_carts(&[]);
    let put = |path: &str, bytes: &[u8]| {
        let path = d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    for (platform, path, _) in games() {
        let bytes: &[u8] = match platform {
            Platform::Dc => b"image\x06\x00\x00\x80\x05\x00\x00\x00",
            Platform::Port => b"blobbyvolley2\n",
            _ => &[0; 0x9000],
        };
        put(&format!("Games/{path}"), bytes);
    }
    for file in PORT_FILES {
        put(file, b"x");
    }
    put("BIOS/dc/boot.bin", b"x");
    put("BIOS/neogeo.zip", b"x");
    let state = SlotState {
        clock_set: true,
        language: Language::English,
        language_picked: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        favorites: vec![Recent { platform: Platform::Snes, stem: "Alpha (Europe)".into() }],
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((w, 480));
    let mut r = Raster::new();
    dress(&mut a, &mut r, (w, 480), true);
    let shadow = case_shadow();
    a.set_case_shadow(r.tex(shadow.w, shadow.h, shadow.rgba));
    let (clock, cw, _) = up(&mut r, hud_word("21:48", footer_ink(light)));
    a.set_shelf_clock_face(clock, cw);
    let (percent, pw, _) = up(&mut r, hud_word("76%", footer_ink(light)));
    a.set_battery_percent_face(percent, pw);
    Bench { _d: d, a, r, w, slots: HashMap::new() }
}

impl Bench {
    /// One frame: what is wanted handed over as the frontend does, then what is drawn.
    fn frame(&mut self) -> Vec<Draw> {
        self.a.update(1.0 / 60.0);
        for want in self.a.face_wants() {
            let cart = self.a.face_cart(want.shelf, want.index).unwrap().clone();
            let (face, inside) = slot::cart_build::build(self._d.path(), &cart, want.opens);
            let tex = self.r.tex(face.w, face.h, face.rgba);
            self.a.set_cart_face(want.shelf, want.index, tex);
            if let Some(inside) = inside {
                let tex = self.r.tex(inside.w, inside.h, inside.rgba);
                self.a.set_cart_interior(want.shelf, want.index, tex);
            }
        }
        let (want, light) = (self.a.wanted_slot(), self.a.light());
        let r = &mut self.r;
        let faces = *self.slots.entry(want).or_insert_with(|| want.faces(light).map(|f| r.tex(OUT_W, SLOT_H, f)));
        self.a.set_console_slot(want, faces);
        let mut out = Vec::new();
        self.a.draw(&mut out);
        out
    }

    fn settle(&mut self) {
        (0..30).for_each(|_| drop(self.frame()));
    }

    /// The slots drawn in this frame, by their backs.
    fn drawn(&self, out: &[Draw]) -> Vec<ConsoleSlot> {
        let of = |tex: TexId| self.slots.iter().find(|(_, faces)| faces[0] == tex).map(|(slot, _)| *slot);
        out.iter()
            .filter_map(|d| match d {
                Draw::Tex { tex, .. } | Draw::Part { tex, .. } => of(*tex),
                _ => None,
            })
            .collect()
    }

    fn pick(&mut self, platform: Platform, stem: &str) {
        let there = |a: &App| {
            !a.shelf_key().starts_with("favorites")
                && a.wall_view().is_none()
                && a.selected_cart().is_some_and(|c| c.platform == platform && c.stem == stem)
        };
        for _ in 0..80 {
            if there(&self.a) {
                return self.settle();
            }
            let here = self.a.wall_view().is_none()
                && self.a.selected_cart().is_some_and(|c| c.platform == platform);
            through(&mut self.a, if here { Btn::Right } else { Btn::R1 });
        }
        panic!("never reached {platform:?} {stem}, but {}", self.a.shelf_key());
    }

    fn keep(&mut self, out: &[Draw], name: &str) {
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let size = (self.w, 480);
            let px = shoot(&mut self.r, out, size);
            let theme = if self.a.light() { "clair" } else { "sombre" };
            save_png(&px, size, &format!("{name}-{theme}-{}", self.w));
        }
    }
}

/// Empty on the shelf, halfway, in, then out again: never another console's slot, not one frame.
fn goes_in_and_out(w: u32, light: bool) {
    let mut b = bench(w, light);
    for (platform, path, slot) in games() {
        b.pick(platform, stem(path));
        let name = format!("{slot:?}").to_lowercase();
        let out = b.frame();
        assert_eq!(b.drawn(&out), [slot], "{path} on the shelf");
        b.keep(&out, &format!("{name}-1-vide"));
        b.a.apply(Action::Insert);
        if b.a.launch_notice().is_some() {
            // The game goes in all the same: these are not real ones.
            b.a.apply(Action::Insert);
            b.a.apply(Action::Insert);
        }
        let mut half = false;
        for _ in 0..400 {
            let out = b.frame();
            assert!(b.drawn(&out).iter().all(|s| *s == slot), "{path} going in: {:?}", b.drawn(&out));
            if !half && b.a.seat() >= 0.75 {
                half = true;
                b.keep(&out, &format!("{name}-2-moitie"));
            }
            if b.a.seat() >= 1.0 {
                assert_eq!(b.drawn(&out)[0], slot);
                b.keep(&out, &format!("{name}-3-entre"));
                break;
            }
        }
        assert!(half && b.a.seat() >= 1.0, "{path} never went in");
        b.a.on_core_ready();
        b.settle();
        b.a.apply(Action::Eject);
        let mut seen = 0;
        for _ in 0..400 {
            let out = b.frame();
            let drawn = b.drawn(&out);
            assert!(drawn.iter().all(|s| *s == slot), "{path} coming out: {drawn:?}");
            seen += drawn.len();
            if b.a.seat() <= 0.0 {
                break;
            }
        }
        assert!(seen > 0 && b.a.seat() <= 0.0, "{path} never came out");
        b.settle();
    }
}

#[test]
fn each_game_goes_in_its_consoles_slot_dark_720() {
    goes_in_and_out(720, false);
}

#[test]
fn each_game_goes_in_its_consoles_slot_light_720() {
    goes_in_and_out(720, true);
}

#[test]
fn each_game_goes_in_its_consoles_slot_dark_640() {
    goes_in_and_out(640, false);
}

#[test]
fn each_game_goes_in_its_consoles_slot_light_640() {
    goes_in_and_out(640, true);
}

/// The collection wall has no game in front: the slot of the last one stays under it.
#[test]
fn the_wall_keeps_the_last_games_slot() {
    let mut b = bench(720, false);
    for (platform, path, slot) in [GAMES[9], GAMES[3]] {
        b.pick(platform, stem(path));
        for _ in 0..40 {
            if b.a.wall_view().is_some() {
                break;
            }
            // Only the consoles on the way change it.
            through(&mut b.a, Btn::R1);
            let last = b.a.selected_cart().map(|c| c.platform);
            let kept = b.a.wanted_slot();
            b.frame();
            if b.a.wall_view().is_some() {
                let out = b.frame();
                assert_eq!(b.drawn(&out), [kept], "after {slot:?}, {last:?}");
                b.keep(&out, "mur");
            }
        }
        assert!(b.a.wall_view().is_some(), "no wall");
    }
}
