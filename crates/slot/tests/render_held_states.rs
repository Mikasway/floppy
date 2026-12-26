//! What is said of a quick state the card refuses, over the game: that it waits, that the oldest
//! went, that a load kept no way back, and the alarm that names it. Both styles, both languages,
//! each width; on two panels, over a DS game and over another.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, StubSnapshot, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::alarm_face::AlarmFace;
use slot::app::App;
use slot::save_shelter::Place;
use slot::screen::Screen;
use slot_input::Action;
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, toast_face, TexId, Toast};

const SAID: [Toast; 3] =
    [Toast::StateWaits, Toast::OldestStateLost, Toast::StateLoadedNoWayBack];

fn has_a_card(root: &Path) -> bool {
    root.join("a-card").exists()
}

fn pass(a: &mut App, ms: u64) {
    for _ in 0..ms / 100 {
        let now = a.now();
        a.tick_ms(now + 100);
        a.finish_writes();
    }
}

struct Seen {
    _d: tempfile::TempDir,
    _own: tempfile::TempDir,
    a: App,
    r: Raster,
    size: (u32, u32),
    toasts: Vec<TexId>,
    alarm: AlarmFace,
    what: String,
}

impl Seen {
    fn new(lang: Lang, pixel: bool, panel: (u32, u32), ds: bool) -> Self {
        let fr = lang == Lang::Fr;
        let style = if pixel { "pixel" } else { "normal" };
        let two = panel.0 == 1024;
        let game = if two && !ds { "-gba" } else { "" };
        let what = format!("{style}-{}-{}{game}", if fr { "fr" } else { "en" }, panel.0);
        let carts: &[&str] = if ds { &[] } else { &["Emerald"] };
        let (d, own) = (tmp_root_with_carts(carts), tempfile::tempdir().unwrap());
        if ds {
            std::fs::create_dir_all(d.path().join("Games/NDS")).unwrap();
            std::fs::write(d.path().join("Games/NDS/Emerald.nds"), [0; 0x200]).unwrap();
        }
        std::fs::write(d.path().join("a-card"), b"").unwrap();
        let state = SlotState {
            clock_set: true,
            cart: Some("Emerald".into()),
            pixel_ui: pixel,
            language: if fr { Language::French } else { Language::English },
            language_picked: true,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.open_shelter(&Place {
            mounted: has_a_card,
            ..Place::sound(own.path().join("slot-saves"))
        });
        a.set_two_panels(two);
        a.set_panel(panel);
        #[cfg(feature = "nds")]
        if ds {
            a.set_platform(slot_store::Platform::Nds);
        }
        set_pixel(pixel);
        set_lang(lang);
        let size = (a.canvas().w as u32, a.canvas().h as u32);
        let mut r = Raster::new();
        dress(&mut a, &mut r, size, pixel);
        let carts = slot_store::scan(d.path()).unwrap();
        let carts = carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
        a.set_faces(carts);
        let toasts: Vec<TexId> = Toast::all()
            .into_iter()
            .map(|t| match t.alarm() || SAID.contains(&t) {
                true => Some(toast_face(t)),
                false => None,
            })
            .map(|f| f.map_or(TexId::from_raw(1), |f| r.tex(f.w, f.h, f.rgba)))
            .collect();
        a.set_toast_faces(toasts.clone());
        a.set_snapshot(StubSnapshot::boxed());
        a.on_core_ready();
        if two && !ds {
            a.set_game_ready(true);
        }
        for _ in 0..120 {
            a.update(1.0 / 60.0);
        }
        // Refused from here on: a file is where the folder of its console should be.
        let states = d.path().join(if ds { "States/NDS" } else { "States/GBA" });
        let _ = std::fs::remove_dir_all(&states);
        std::fs::create_dir_all(d.path().join("States")).unwrap();
        std::fs::write(&states, b"").unwrap();
        Seen { _d: d, _own: own, a, r, size, toasts, alarm: AlarmFace::default(), what }
    }

    /// The panel the words are on.
    fn shot(&mut self, name: &str) -> Vec<u8> {
        if let Some((_, face)) = self.alarm.due(&self.a) {
            let toast = self.a.alarm_toast().unwrap();
            self.toasts[toast.index()] = self.r.tex(face.w, face.h, face.rgba);
            self.a.set_toast_faces(self.toasts.clone());
        }
        assert!(self.alarm.due(&self.a).is_none(), "drawn again for nothing");
        let mut top = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            self.a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(&mut self.r, &out, self.size);
            save_png(&px, self.size, &format!("{name}{tag}-{}", self.what));
            top.extend(px);
        }
        top
    }
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32), ds: bool) {
    let mut s = Seen::new(lang, pixel, panel, ds);
    let mut all = Vec::new();
    let steps = [
        ("1-state-waits", Action::SaveState, Toast::StateWaits, 1),
        ("2-oldest-lost", Action::SaveState, Toast::OldestStateLost, 3),
        ("3-no-way-back", Action::LoadState, Toast::StateLoadedNoWayBack, 1),
    ];
    for (name, action, said, times) in steps {
        for _ in 0..times {
            pass(&mut s.a, 3_000);
            s.a.apply(action);
        }
        assert_eq!(s.a.toast(), Some(said), "{}", s.what);
        pass(&mut s.a, 300);
        assert_eq!(s.a.failing_save(), Some(("Emerald.state".into(), "don't turn off")));
        all.push(s.shot(name));
    }
    pass(&mut s.a, 3_000);
    assert_eq!(s.a.toast(), None);
    all.push(s.shot("4-alarm"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{}: screen {i} looks like one before", s.what);
    }
}

#[test]
fn a_state_that_waits_the_oldest_lost_and_no_way_back_are_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[((u32, u32), bool)] = match cfg!(feature = "nds") {
        true => &[((1024, 768), true), ((1024, 768), false)],
        false => &[((640, 480), false), ((720, 480), false)],
    };
    for &(panel, ds) in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel, ds);
            }
        }
    }
    set_pixel(false);
}
