//! The alarm as it is drawn while the names of the refused saves take turns, for a card that is
//! out, and Sync Now that waits for the card: both styles, both languages, each width.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::alarm_face::AlarmFace;
use slot::app::App;
use slot::held_saves::{Job, Resume};
use slot::save_shelter::Place;
use slot::screen::Screen;
use slot::server::Space;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Language, Platform, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{cart_face, toast_face, QuickRow, TexId, Toast};

const LONG: &str = "Pokemon Mystery Dungeon Red Rescue Team";

fn space(own: &Path) -> Space {
    let full = own.ancestors().any(|dir| dir.join("no-room").exists());
    Space { total: 64 << 20, free: if full { 0 } else { 32 << 20 }, largest: None }
}

fn has_a_card(root: &Path) -> bool {
    root.join("a-card").exists()
}

/// Refused: a file is where the folder of its console should be.
fn refuse(a: &App, root: &Path, platform: Platform, stem: &str, resume: Resume) {
    for dir in ["Saves", "States"] {
        let dir = root.join(dir).join(platform.dir_name());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::write(&dir, b"").unwrap();
    }
    let job = Job {
        root: root.to_owned(),
        platform,
        core: Core::Mgba,
        stem: stem.into(),
        sav: Some(vec![7; 32]),
        resume,
        verb: "test",
    };
    assert!(!a.held_saves().write(job, a.card_writes()).ok, "setup: {stem} landed");
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn pass(a: &mut App, ms: u64) {
    for _ in 0..ms / 100 {
        let now = a.now();
        a.tick_ms(now + 100);
        a.finish_writes();
    }
}

struct Seen {
    d: tempfile::TempDir,
    own: tempfile::TempDir,
    a: App,
    r: Raster,
    size: (u32, u32),
    toasts: Vec<TexId>,
    alarm: AlarmFace,
    what: String,
}

impl Seen {
    fn new(lang: Lang, pixel: bool, panel: (u32, u32)) -> Self {
        let fr = lang == Lang::Fr;
        let style = if pixel { "pixel" } else { "normal" };
        let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
        let (d, own) = (tmp_root_with_carts(&["Emerald"]), tempfile::tempdir().unwrap());
        std::fs::write(d.path().join("a-card"), b"").unwrap();
        let state = SlotState {
            clock_set: true,
            pixel_ui: pixel,
            language: if fr { Language::French } else { Language::English },
            language_picked: true,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
        let mut conf = slot::sync::conf::SyncConf::load(d.path());
        conf.group = Some([7; 32]);
        conf.meet("feed0001", "Salon");
        conf.save(d.path()).unwrap();
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.open_shelter(&Place {
            mounted: has_a_card,
            space,
            ..Place::sound(own.path().join("slot-saves"))
        });
        a.set_two_panels(panel.0 == 1024);
        a.set_panel(panel);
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
            .map(|t| match t.alarm() || t == Toast::SyncWaits {
                true => Some(toast_face(t)),
                false => None,
            })
            .map(|f| f.map_or(TexId::from_raw(1), |f| r.tex(f.w, f.h, f.rgba)))
            .collect();
        a.set_toast_faces(toasts.clone());
        Seen { d, own, a, r, size, toasts, alarm: AlarmFace::default(), what }
    }

    fn refuse(&self, platform: Platform, stem: &str, resume: Resume) {
        refuse(&self.a, self.d.path(), platform, stem, resume);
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

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let mut s = Seen::new(lang, pixel, panel);
    s.refuse(Platform::Gba, "Emerald", Resume::Write(vec![3; 64]));
    s.refuse(Platform::Gbc, LONG, Resume::Keep);
    s.refuse(Platform::Gb, "Zelda", Resume::Keep);
    let mut all = Vec::new();
    let names = ["Zelda.sav", LONG, "Emerald.sav", "Emerald.state"];
    for (i, name) in names.iter().enumerate() {
        // The first turn begins with the first frame.
        pass(&mut s.a, if i == 0 { 1_000 } else { 4_000 });
        let said = s.a.failing_save().unwrap().0;
        assert!(said.starts_with(name), "{}: {said}, not {name}", s.what);
        all.push(s.shot(&format!("{}-name", i + 1)));
    }
    std::fs::write(s.own.path().join("no-room"), b"").unwrap();
    s.refuse(Platform::Nes, "Fusion", Resume::Keep);
    pass(&mut s.a, 100);
    assert_eq!(s.a.failing_save(), Some(("Fusion.sav".into(), "don't turn off")));
    all.push(s.shot("5-dont-turn-off"));

    let mut s = Seen::new(lang, pixel, panel);
    std::fs::remove_file(s.d.path().join("a-card")).unwrap();
    pass(&mut s.a, 2_000);
    assert!(s.a.card_alarm(), "{}: nothing is said", s.what);
    all.push(s.shot("6-card-out"));

    let mut s = Seen::new(lang, pixel, panel);
    common::connect(&mut s.a);
    // Refused, and no alarm over the words: the card's own is seen above.
    let writes = slot::card_log::CardWrites::default();
    let dir = s.d.path().join("Saves/GBA");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, b"").unwrap();
    let job = Job {
        root: s.d.path().to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: "Emerald".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    s.a.held_saves().write(job, &writes);
    s.a.apply(Action::QuickMenu);
    let path = [QuickRow::Network, QuickRow::Sync, QuickRow::SyncNow];
    for (i, row) in path.into_iter().enumerate() {
        common::reach(&mut s.a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if i + 1 < path.len() {
            press(&mut s.a, Btn::A);
        }
    }
    for _ in 0..30 {
        s.a.update(1.0 / 60.0);
    }
    all.push(s.shot("7-sync-before"));
    press(&mut s.a, Btn::A);
    assert_eq!(s.a.toast(), Some(Toast::SyncWaits));
    let now = s.a.now();
    s.a.tick_ms(now + 300);
    all.push(s.shot("8-sync-waits"));

    // Two files of one game: the alarm says its name for both.
    assert!(all.remove(3) == all[2], "{}: the state of a game is named apart from its save", s.what);
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{}: screen {i} looks like one before", s.what);
    }
}

#[test]
fn each_name_the_card_out_and_the_sync_that_waits_are_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
    set_pixel(false);
}
