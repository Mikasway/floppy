//! The sheet of the buttons and its legend as the whole app draws them: in both styles, both
//! languages and both widths, over a dark game and a bright one. On its own: the style and the
//! language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::time::Duration;

use common::{app_playing_in, panel_with_battery, tmp_root_with_carts};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::buttons_sheet::{SheetSync, TITLE};
use slot::screen::Screen;
use slot_gfx::{Draw, OUT_H};
use slot_input::{Action, Btn};
use slot_store::{
    write_shortcuts, write_slot_state, Binding, Device, Language, Platform, Shortcut, ShortcutKeys,
    SlotState,
};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    album_legend_face, cart_face, clock_legend_faces, footer_ink, quick_row_top, sheet_rows, Canvas,
    QuickRow, TexId, UndoFace, LEGEND_MARGIN, MENU_PAD, MOUTH_H, SHEET_TOP,
};

#[derive(Copy, Clone, Debug)]
struct Look {
    lang: Lang,
    pixel: bool,
    w: u32,
    h: u32,
    /// The game above, the menu below.
    two: bool,
}

/// Left and right of what a face shows.
fn ink(f: &UndoFace) -> (f32, f32) {
    let lit = |x: &u32| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0);
    let left = (0..f.w).find(lit).expect("a drawn face");
    let right = (0..f.w).rev().find(lit).expect("a drawn face") + 1;
    (left as f32, right as f32)
}

/// A bright game, the hard case for words over it, or a dark one.
fn game(bright: bool) -> impl Fn(f32, f32) -> [f32; 4] {
    move |u, v| {
        let (x, y) = ((u * 20.0) as i32, (v * 14.0) as i32);
        let [r, g, b] = match (y, (x + y) % 2 == 0) {
            (0..=8, _) => [0.85, 0.95, 1.0],
            (_, true) => [1.0, 1.0, 0.9],
            (_, false) => [1.0, 0.9, 0.7],
        };
        let k = if bright { 1.0 } else { 0.15 };
        [r * k, g * k, b * k, 1.0]
    }
}

struct Console {
    a: App,
    r: Raster,
    sync: SheetSync,
    /// START and its word, OK, and what is drawn of them.
    legend: (TexId, (f32, f32)),
    ok: (TexId, (f32, f32)),
    look: Look,
    _d: tempfile::TempDir,
}

fn playing(look: Look, platform: Platform, keys: ShortcutKeys) -> Console {
    let Look { lang, pixel, w, h, two } = look;
    let d = tmp_root_with_carts(&[]);
    let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
    let rom = d.path().join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(rom, vec![0u8; 0x200]).unwrap();
    std::fs::create_dir_all(d.path().join("BIOS")).unwrap();
    std::fs::write(d.path().join("BIOS/neogeo.zip"), b"zip").unwrap();
    write_shortcuts(d.path(), &keys).unwrap();
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if lang == Lang::Fr { Language::French } else { Language::English },
        language_picked: true,
        cart: Some("Jeu".into()),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = app_playing_in(d.path(), "Jeu");
    a.set_platform(platform);
    a.set_palette_live(platform == Platform::Gb);
    a.set_game_ready(true);
    a.set_power(panel_with_battery(d.path(), Duration::from_secs(300), 1, 76).0);
    a.set_two_panels(two);
    a.set_panel((w, h));
    set_lang(lang);
    set_pixel(pixel);
    let mut r = Raster::new();
    dress(&mut a, &mut r, (w, h), pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts.iter().map(|c| {
        let f = cart_face(c);
        r.tex(f.w, f.h, f.rgba)
    });
    let carts = carts.collect();
    a.set_faces(carts);
    let clock = [false, true].map(|light| clock_legend_faces(footer_ink(light)));
    let ok_ink = ink(&clock[0][0]);
    let clock = clock.map(|set| {
        set.map(|f| {
            let (tex, w, _) = up(&mut r, f);
            (tex, w)
        })
    });
    a.set_clock_legend_faces(clock);
    let face = album_legend_face("START", TITLE, true);
    let legend_ink = ink(&face);
    let (tex, w, _) = up(&mut r, face);
    a.set_buttons_legend((tex, w));
    a.apply(Action::SaveState);
    for _ in 0..10 {
        a.update(0.5);
    }
    let (legend, ok) = ((tex, legend_ink), (clock[0][0].0, ok_ink));
    Console { a, r, sync: SheetSync::default(), legend, ok, look, _d: d }
}

impl Console {
    fn press(&mut self, btn: Btn) {
        self.a.apply(Action::GbaDown(btn));
        self.a.apply(Action::GbaUp(btn));
    }

    fn drawn(&mut self) -> Vec<Draw> {
        for _ in 0..40 {
            self.a.tick_ms(self.a.now() + 16);
            self.a.update(0.016);
        }
        self.sync.sync(&mut self.a, &mut self.r);
        let mut out = Vec::new();
        let screen = if self.look.two { Screen::Bottom } else { Screen::Top };
        self.a.draw_screen(screen, &mut out);
        out
    }

    fn save(&mut self, out: &[Draw], name: &str, bright: bool) {
        // Slow, and nothing here reads the pixels. With two panels the game is on the other one.
        if std::env::var_os("SCRATCH_PNG_DIR").is_none() || (bright && self.look.two) {
            return;
        }
        let Look { lang, pixel, w, h, two } = self.look;
        let style = if pixel { "pixel" } else { "normal" };
        let name = format!("{style}-{lang:?}-{w}-{name}").to_lowercase();
        if two {
            let canvas = self.a.canvas();
            let size = (canvas.w as u32, canvas.h as u32);
            return save_png(&shoot(&mut self.r, out, size), size, &name);
        }
        let whole = [0.0, 0.0, w as f32, OUT_H as f32];
        self.r.fill([0.0, 0.0, 720.0, OUT_H as f32], |_, _| [0.0, 0.0, 0.0, 1.0]);
        for d in out {
            match d {
                Draw::Game => self.r.fill(whole, game(bright)),
                d => self.r.draw(std::slice::from_ref(d)),
            }
        }
        let px = self.r.rgba8();
        let px: Vec<u8> =
            px.chunks(720 * 4).flat_map(|row| row[..w as usize * 4].to_vec()).collect();
        save_png(&px, (w, h), &name);
    }
}

fn place(out: &[Draw], tex: TexId) -> Option<[f32; 4]> {
    out.iter().find_map(|d| match *d {
        Draw::Tex { x, y, w, h, tex: t, .. } if t == tex => Some([x, y, w, h]),
        _ => None,
    })
}

/// The faces of the sheet: all that is as wide as no other.
fn page_of(c: &Console, out: &[Draw]) -> [f32; 4] {
    let per_page = sheet_rows(c.a.canvas()) as f32;
    out.iter()
        .find_map(|d| match *d {
            Draw::Tex { x, y, w, h, .. }
                if h % slot_ui::SHEET_PITCH as f32 == 0.0
                    && h <= per_page * slot_ui::SHEET_PITCH as f32
                    && w > 300.0 =>
            {
                Some([x, y, w, h])
            }
            _ => None,
        })
        .expect("no page is drawn")
}

/// `margin`: the clear columns the sheet has at both ends.
fn every_page(c: &mut Console, name: &str, margin: f32) {
    let what = format!("{:?} {name}", c.look);
    let canvas: Canvas = c.a.canvas();
    c.a.apply(Action::QuickMenu);
    let menu = c.drawn();
    let (legend, ok) = (c.legend, c.ok);
    let [x, y, ..] = place(&menu, legend.0).unwrap_or_else(|| panic!("{what}: no legend"));
    let [ok_x, ..] = place(&menu, ok.0).unwrap_or_else(|| panic!("{what}: no OK"));
    assert_eq!(x + legend.1 .1, ok_x + ok.1 .1, "{what}: START and A end on one line");
    assert!((canvas.w - LEGEND_MARGIN - x - legend.1 .1).abs() <= 1.0, "{what}: the margin");
    // Under the last row, and off the bar.
    let last = QuickRow::PLAY[QuickRow::PLAY.len() - 1];
    let row = quick_row_top(canvas, last, &c.a.in_game_hidden());
    let middle = y + slot_ui::LEGEND_INK_MID;
    assert!(row + 40.0 < middle - 15.0, "{what}: the legend is on {last:?}");
    assert!(middle + 15.0 <= canvas.h - MOUTH_H, "{what}: the legend is on the bar");
    c.save(&menu, &format!("{name}-menu"), false);
    c.save(&menu, &format!("{name}-menu-clair"), true);

    c.press(Btn::Start);
    let rows = c.a.button_rows().len();
    let pages = rows.div_ceil(sheet_rows(canvas));
    let mut columns = None;
    for page in 0..pages {
        assert_eq!(c.a.button_sheet(), Some(page), "{what}");
        let out = c.drawn();
        assert!(place(&out, legend.0).is_none(), "{what}: the legend is under the sheet");
        let [x, y, w, h] = page_of(c, &out);
        assert!(x >= margin, "{what}: page {page} starts at {x}");
        let end = x + w - MENU_PAD as f32;
        assert!(end <= canvas.w - margin, "{what}: page {page} ends at {end}");
        assert!(y >= SHEET_TOP && y + h <= canvas.h - MOUTH_H, "{what}: page {page}: {y} + {h}");
        assert_eq!(*columns.get_or_insert((x, y, w)), (x, y, w), "{what}: page {page} moved");
        c.save(&out, &format!("{name}-page{}", page + 1), false);
        c.save(&out, &format!("{name}-page{}-clair", page + 1), true);
        c.press(Btn::Right);
    }
    assert_eq!(c.a.button_sheet(), Some(pages - 1), "{what}: Right stops at the last page");
    c.press(Btn::Start);
    assert!(place(&c.drawn(), legend.0).is_some(), "{what}: the menu came back without it");
    // The first page of the menu alone has it.
    common::reach(&mut c.a, QuickRow::More, |a| a.in_game_menu(), |a| {
        a.apply(Action::GbaDown(Btn::Down));
        a.apply(Action::GbaUp(Btn::Down));
    });
    c.press(Btn::A);
    assert!(place(&c.drawn(), legend.0).is_none(), "{what}: it is on More too");
}

/// Everything set, and the longest of each: the pairs that share nothing are two rows.
fn all_set() -> ShortcutKeys {
    let mut keys = ShortcutKeys::default();
    let l1 = |b| Binding::pair(Device::L1, b);
    keys.set(Shortcut::Reset, l1(Device::X));
    keys.set(Shortcut::Guide, l1(Device::Y));
    keys.set(Shortcut::FastForwardToggle, l1(Device::Start));
    keys.set(Shortcut::PaletteBack, l1(Device::A));
    keys.set(Shortcut::ShaderBack, l1(Device::B));
    keys.set(Shortcut::BlueLightUp, l1(Device::Up));
    keys.set(Shortcut::BrightnessUp, l1(Device::Down));
    keys
}

fn in_look(lang: Lang, pixel: bool) {
    std::env::remove_var("SLOT_LANG");
    let shot = std::env::var_os("SCRATCH_PNG_DIR").is_some();
    for w in [640, 720] {
        let look = Look { lang, pixel, w, h: OUT_H, two: false };
        for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Port) {
            // The pictures: a Game Boy, whose sheet is the longest, and the PlayStation.
            if shot && !matches!(platform, Platform::Gb | Platform::Ps1) {
                continue;
            }
            let mut c = playing(look, platform, ShortcutKeys::default());
            every_page(&mut c, &format!("{platform:?}"), LEGEND_MARGIN);
        }
        every_page(&mut playing(look, Platform::Gb, all_set()), "tout-regle", LEGEND_MARGIN);
        // The longest chords there are, held or beside the longest words.
        let mut long = ShortcutKeys::default();
        long.set(Shortcut::Rewind, Binding::pair(Device::Select, Device::L2));
        long.set(Shortcut::FastForward, Binding::pair(Device::Select, Device::R2));
        long.set(Shortcut::ColorCorrection, Binding::pair(Device::Select, Device::Start));
        every_page(&mut playing(look, Platform::Gba, long), "longs", 4.0);
        let few = Shortcut::ALL.into_iter().fold(ShortcutKeys::default(), |mut keys, s| {
            if !matches!(s, Shortcut::SaveState | Shortcut::LoadState | Shortcut::FastForward) {
                keys.set(s, None);
            }
            keys
        });
        every_page(&mut playing(look, Platform::Gba, few), "une-page", LEGEND_MARGIN);
    }
    #[cfg(feature = "nds")]
    for platform in [Platform::Nds, Platform::Gb] {
        let look = Look { lang, pixel, w: 1024, h: 768, two: true };
        let mut c = playing(look, platform, ShortcutKeys::default());
        every_page(&mut c, &format!("{platform:?}-deux-ecrans"), LEGEND_MARGIN);
    }
}

/// The style and the language are the process's: each look runs again in one of its own.
#[test]
fn the_sheet_holds_on_the_screen() {
    const LOOK: &str = "SLOT_SHEET_LOOK";
    if let Ok(look) = std::env::var(LOOK) {
        let lang = if look.starts_with("fr") { Lang::Fr } else { Lang::En };
        return in_look(lang, look.ends_with("pixel"));
    }
    let runs = ["fr-normal", "fr-pixel", "en-normal", "en-pixel"].map(|look| {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["the_sheet_holds_on_the_screen", "--exact"])
            .env(LOOK, look)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("the test runs again on its own")
    });
    for run in runs {
        let run = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        let err = String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success() && said.contains("1 passed"), "{said}{err}");
    }
}
