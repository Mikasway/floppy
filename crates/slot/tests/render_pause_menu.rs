//! The in-game menu as the whole app draws it, its footer and messages included: both pages, the
//! cursor on every row, in both styles, both languages and both widths. On its own: the style and
//! the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{panel_with_battery, tmp_root_with_carts, StubSnapshot};
use raster::Raster;
use slot::app::{App, NetLegends, PairFaces};
use slot::persist::Snapshot;
use slot::phone_pad::PhonePad;
use slot::wifi::{Fake, Wifi};
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, ShotDir, SlotState};
use slot_ui::i18n::{set_lang, Lang};

use slot_ui::{
    cart_face, clock_legend_faces, footer_ink, hud_word, quick_hollow_face, quick_label_cuts,
    quick_label_face, quick_legend_faces, quick_name_pointer_face, quick_pointer_face,
    quick_value_face, toast_face, QuickMenuFaces, QuickRow, QuickValue, TexId, Toast, UndoFace,
    MOUTH_H,
};

fn up(r: &mut Raster, f: UndoFace) -> (TexId, u32, u32) {
    (r.tex(f.w, f.h, f.rgba), f.w, f.h)
}

/// The labels' pictures, to find them again in a frame.
type Labels = Vec<(TexId, u32)>;

/// The app's pictures, as the frontend hands them.
fn dress(a: &mut App, r: &mut Raster, root: &Path, pixel: bool) -> Labels {
    let (back, front) = match pixel {
        true => (slot_ui::slot_back(), slot_ui::slot_front()),
        false => (slot_ui::slot_back(), slot_ui::slot_front()),
    };
    let [back, front] = [back, front].map(|p| r.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
    a.set_slot_faces(back, front);
    let carts = slot_store::scan(root).unwrap().into_iter().map(|c| {
        let f = cart_face(&c);
        r.tex(f.w, f.h, f.rgba)
    });
    let carts = carts.collect();
    a.set_faces(carts);
    let none = (TexId::from_raw(1), 1, 1);
    let mut inked = Vec::new();
    let mut labels = vec![[none; 2]; QuickRow::ALL.len()];
    for row in QuickRow::PLAY.into_iter().chain(QuickRow::MORE) {
        labels[row.index()] = [false, true].map(|lit| up(r, quick_label_face(row, lit)));
    }
    inked.extend(labels.iter().flatten().filter(|f| **f != none).map(|&(tex, w, _)| (tex, w)));
    let hollow: Vec<_> =
        QuickRow::CAN_BE_OFF.into_iter().map(|row| (row, up(r, quick_hollow_face(row)))).collect();
    inked.extend(hollow.iter().map(|&(_, (tex, w, _))| (tex, w)));
    a.set_hollow_faces(hollow);
    let mut narrow = |f| {
        let (tex, w, _) = up(r, f);
        (tex, w)
    };
    let [legend, legend_light] =
        [false, true].map(|light| quick_legend_faces(footer_ink(light)).map(&mut narrow));
    let clock = [false, true].map(|light| clock_legend_faces(footer_ink(light)).map(&mut narrow));
    a.set_clock_legend_faces(clock);
    let ink = footer_ink(false);
    let (time, w) = narrow(hud_word("21:48", ink));
    a.set_shelf_clock_face(time, w);
    let (percent, w) = narrow(hud_word("76%", ink));
    a.set_battery_percent_face(percent, w);
    a.set_quick_menu_faces(QuickMenuFaces {
        labels,
        label_cuts: QuickRow::ALL.iter().map(|row| quick_label_cuts(*row)).collect(),
        pointer: up(r, quick_pointer_face()),
        values: QuickValue::ALL
            .iter()
            .map(|v| [false, true].map(|lit| up(r, quick_value_face(v.text(), lit))))
            .collect(),
        legend,
        legend_light,
        descriptions: [none; 2],
        language_heading: none,
        name_pointer: up(r, quick_name_pointer_face()),
    });
    let toasts = Toast::all().into_iter().map(|t| {
        let f = toast_face(t);
        r.tex(f.w, f.h, f.rgba)
    });
    a.set_toast_faces(toasts.collect());
    inked
}

/// A bright game: the hard case for the grey words over it.
fn game(u: f32, v: f32) -> [f32; 4] {
    let (x, y) = ((u * 20.0) as i32, (v * 14.0) as i32);
    match (y, (x + y) % 2 == 0) {
        (0..=8, _) if (x - 5).pow(2) + (y - 3).pow(2) * 3 < 9 => [1.0, 1.0, 1.0, 1.0],
        (0..=8, _) => [0.55, 0.85, 1.0, 1.0],
        (9, _) => [0.45, 0.9, 0.35, 1.0],
        (_, true) => [1.0, 0.9, 0.6, 1.0],
        (_, false) => [0.95, 0.75, 0.4, 1.0],
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App, frames: u32) {
    for _ in 0..frames {
        a.tick_ms(a.now() + 16);
        a.update(0.016);
    }
}

struct Set {
    what: String,
    width: u32,
    labels: Labels,
    raster: Raster,
    dir: Option<std::ffi::OsString>,
    n: u32,
}

impl Set {
    fn shoot(&mut self, a: &App, name: &str) {
        let mut out = Vec::new();
        a.draw(&mut out);
        for d in &out {
            let Draw::Tex { x, y, h, tex, .. } = *d else { continue };
            let Some(&(_, w)) = self.labels.iter().find(|l| l.0 == tex) else { continue };
            let what = format!("{} {name}", self.what);
            assert!(x >= 0.0 && x + w as f32 <= self.width as f32, "{what}: a row off the screen");
            assert!(y >= 0.0 && y + h <= OUT_H as f32 - MOUTH_H, "{what}: a row over the footer");
        }
        self.n += 1;
        // Slow, and nothing here reads the pixels.
        let Some(dir) = &self.dir else { return };
        let whole = [0.0, 0.0, self.width as f32, OUT_H as f32];
        self.raster.fill(whole, |_, _| [0.0, 0.0, 0.0, 1.0]);
        for d in &out {
            match d {
                Draw::Game => self.raster.fill(whole, game),
                d => self.raster.draw(std::slice::from_ref(d)),
            }
        }
        let px = self.raster.rgba8();
        let shake = a.screen_shake().round() as i32;
        let mut shown = Vec::with_capacity((self.width * OUT_H * 4) as usize);
        for y in 0..OUT_H as usize {
            for x in 0..self.width as i32 {
                let from = x - shake;
                match (0..self.width as i32).contains(&from) {
                    true => {
                        let i = (y * OUT_W as usize + from as usize) * 4;
                        shown.extend_from_slice(&px[i..i + 4]);
                    }
                    false => shown.extend([0, 0, 0, 255]),
                }
            }
        }
        let path = Path::new(dir).join(format!("{}-{:02}-{name}.png", self.what, self.n));
        let file = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), self.width, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&shown).unwrap();
    }

    /// The cursor on each row it stops on, once round the page.
    fn walk(&mut self, a: &mut App, page: &str) {
        let first = a.in_game_menu().expect("no menu");
        loop {
            settle(a, 2);
            let row = a.in_game_menu().expect("the menu closed");
            self.shoot(a, &format!("{page}-{row:?}").to_lowercase());
            press(a, Btn::Down);
            if a.in_game_menu() == Some(first) {
                return;
            }
        }
    }
}

fn open(a: &mut App) {
    a.apply(Action::QuickMenu);
    settle(a, 40);
}

fn choose(a: &mut App, row: QuickRow) {
    common::reach(a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
}

/// A core that gives up no state.
struct Mute;

impl Snapshot for Mute {
    fn state(&self) -> Option<Vec<u8>> {
        None
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
}

fn phone(a: &mut App, set: &mut Set, root: &Path) {
    std::fs::write(root.join("Config/wifi.conf"), b"network={}\n").unwrap();
    a.set_wifi(Wifi::inline(Box::new(Fake::joined())));
    a.set_phone_open(Arc::new(|_, platform| PhonePad::open(Ipv4Addr::LOCALHOST, &[0], platform)));
    let right = |r: &mut Raster, word| {
        [false, true].map(|light| {
            let [_, face] = slot_ui::prompt_legends(footer_ink(light), "Back", word);
            let (tex, w, _) = up(r, face);
            (tex, w)
        })
    };
    let [turn_off, retry] = ["Turn Off", "Retry"].map(|word| right(&mut set.raster, word));
    a.set_network_legends(NetLegends {
        join: retry,
        scan: retry,
        cancel: retry,
        connect: retry,
        retry,
        disconnect: retry,
        forget: retry,
        turn_off,
    });
    open(a);
    choose(a, QuickRow::More);
    common::reach(a, QuickRow::PhonePad, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    settle(a, 2);
    set.shoot(a, "phone-row-off");
    press(a, Btn::A);
    let mut page = |a: &mut App, name: &str| {
        settle(a, 1);
        let view = a.pair_view().expect("no page");
        let r = &mut set.raster;
        let qr = view.url.as_deref().map(|url| {
            let (rgba, side) = slot::romm::qr::qr_rgba(&url.replace("127.0.0.1", "192.168.100.200"), slot_ui::PAIR_QR).unwrap();
            (r.tex(side, side, rgba), side, side)
        });
        let max_w = slot_ui::pair_text_width(a.canvas());
        let lines = view.lines.iter().map(|(slot, text)| {
            let text = text.replace("127.0.0.1", "192.168.100.200");
            (*slot, up(r, slot_ui::pair_face(&text, *slot, max_w)))
        });
        let lines: Vec<_> = lines.collect();
        for (slot, (_, w, _)) in &lines {
            assert!(*w as f32 <= max_w + 1.0, "{slot:?} runs off");
        }
        a.set_pair_faces(Some(PairFaces { qr, lines }));
        set.shoot(a, name);
    };
    page(a, "phone-connecting");
    settle(a, 400);
    assert!(a.phone_pad().is_some(), "never listened");
    page(a, "phone-waiting");
    a.phone_presses(true);
    page(a, "phone-beaten");
    press(a, Btn::B);
    settle(a, 2);
    set.shoot(a, "phone-row-on");
    press(a, Btn::A);
    press(a, Btn::A);
    assert!(!a.phone_is_on());
    a.set_phone_open(Arc::new(|_, _| Err(std::io::ErrorKind::AddrInUse.into())));
    press(a, Btn::A);
    settle(a, 400);
    let mut page = |a: &mut App, name: &str| {
        let view = a.pair_view().expect("no page");
        let max_w = slot_ui::pair_text_width(a.canvas());
        let lines = view.lines.iter().map(|(slot, text)| {
            (*slot, up(&mut set.raster, slot_ui::pair_face(text, *slot, max_w)))
        });
        a.set_pair_faces(Some(PairFaces { qr: None, lines: lines.collect() }));
        set.shoot(a, name);
    };
    page(a, "phone-failed");
    a.apply(Action::QuickMenu);
}

fn check(lang: Lang, pixel: bool, width: u32) {
    let d = tmp_root_with_carts(&[]);
    let put = |rel: &str, bytes: &[u8]| {
        let path = d.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    put("Games/PS1/Jeu.m3u", b"Jeu (Disc 1).iso\nJeu (Disc 2).iso\n");
    put("Games/PS1/Jeu (Disc 1).iso", b"x");
    put("Games/PS1/Jeu (Disc 2).iso", b"x");
    let state = SlotState {
        cart: Some("Jeu".to_string()),
        clock_set: true,
        language: if lang == Lang::Fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    settle(&mut a, 120);
    a.set_power(panel_with_battery(d.path(), Duration::from_secs(300), 1, 76).0);
    a.set_panel((width, OUT_H));
    a.set_platform(Platform::Ps1);
    a.set_game_ready(true);
    a.set_discs(Some((0, 2)));

    set_lang(lang);
    let mut raster = Raster::new();
    let labels = dress(&mut a, &mut raster, d.path(), pixel);
    let style = if pixel { "pixel" } else { "normal" };
    let tongue = if lang == Lang::Fr { "fr" } else { "en" };
    let what = format!("{style}-{tongue}-{width}");
    let dir = std::env::var_os("SCRATCH_PNG_DIR");
    let mut set = Set { what, width, labels, raster, dir, n: 0 };

    // A game with nothing yet: Load, States, Guide and Cheats are off.
    open(&mut a);
    set.shoot(&a, "page1-bare");
    choose(&mut a, QuickRow::More);
    set.walk(&mut a, "more-bare");
    a.apply(Action::QuickMenu);

    // Everything it can have but achievements, which need an account.
    put("Guides/PS1/Jeu.txt", b"guide");
    put("Cheats/PS1/Jeu.cht", b"cheats = 1\ncheat0_desc = \"x\"\ncheat0_code = \"80000000 0000\"\n");
    let shot = ShotDir::new(d.path(), Platform::Ps1, "Jeu").path("2026-12-25_10-00-00-000");
    std::fs::create_dir_all(shot.parent().unwrap()).unwrap();
    std::fs::write(shot, b"png").unwrap();
    open(&mut a);
    choose(&mut a, QuickRow::Save);
    settle(&mut a, 30);
    assert_eq!(a.toast(), Some(Toast::StateSaved));
    set.shoot(&a, "said-saved");
    open(&mut a);
    set.walk(&mut a, "page1");
    choose(&mut a, QuickRow::More);
    settle(&mut a, 2);
    set.shoot(&a, "more-opened-after-save");
    press(&mut a, Btn::Up);
    settle(&mut a, 2);
    set.shoot(&a, "more-undosave");
    a.tick_ms(a.now() + slot::app::UNDO_GRACE_MS + 1);
    settle(&mut a, 2);
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
    set.walk(&mut a, "more-no-undo");
    a.apply(Action::QuickMenu);

    open(&mut a);
    choose(&mut a, QuickRow::Load);
    settle(&mut a, 30);
    assert_eq!(a.toast(), Some(Toast::StateLoaded));
    set.shoot(&a, "said-loaded");
    open(&mut a);
    choose(&mut a, QuickRow::More);
    assert_eq!(a.in_game_menu(), Some(QuickRow::UndoLoad));
    set.walk(&mut a, "more-after-load");
    press(&mut a, Btn::A);
    settle(&mut a, 30);
    assert_eq!(a.toast(), Some(Toast::LoadUndone));
    set.shoot(&a, "said-load-undone");

    // A gamepad plugged in.
    a.set_core(slot_store::Core::Pcsx);
    a.set_second_pad(true);
    open(&mut a);
    choose(&mut a, QuickRow::More);
    common::reach(&mut a, QuickRow::PlayerOne, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    for who in ["console", "pad"] {
        settle(&mut a, 2);
        set.shoot(&a, &format!("more-player-1-{who}"));
        press(&mut a, Btn::Right);
    }
    a.set_second_pad(false);
    a.apply(Action::QuickMenu);

    // A phone as the pad: the way to its page, then what it says.
    phone(&mut a, &mut set, d.path());

    // The longest name of the page.
    a.apply(Action::Reset);
    settle(&mut a, 2);
    open(&mut a);
    choose(&mut a, QuickRow::More);
    assert_eq!(a.in_game_menu(), Some(QuickRow::UndoReset));
    settle(&mut a, 2);
    set.shoot(&a, "more-after-reset");
    a.apply(Action::QuickMenu);

    // The core gives up no state: refused with the shake, whatever the page.
    a.set_snapshot(Box::new(Mute));
    a.tick_ms(a.now() + 10_000);
    settle(&mut a, 2);
    open(&mut a);
    choose(&mut a, QuickRow::Save);
    let asked = a.now();
    while a.screen_shake().abs() < 4.0 && a.refusal_active(a.now()) {
        settle(&mut a, 1);
    }
    assert!(a.refusal_active(a.now()), "{}: no shake {} ms after", set.what, a.now() - asked);
    set.shoot(&a, "refused");
}

#[test]
fn the_in_game_menu_holds_on_the_screen() {
    std::env::remove_var("SLOT_LANG");
    for lang in [Lang::Fr, Lang::En] {
        let pixel = true;
        for width in [640, 720] {
            check(lang, pixel, width);
        }
    }
}
