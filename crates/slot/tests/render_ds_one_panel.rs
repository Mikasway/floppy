//! The two screens of a DS game on one panel, and the page of the game's controls on three
//! consoles, drawn to `SCRATCH_PNG_DIR`. The software raster draws no game: the test puts a
//! picture where `slot::ds_view` puts the screens.
#![cfg(feature = "nds")]

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{reach, tmp_root_with_carts, StubSnapshot};
use picture::{dress_with_pages, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::button_name_faces::ButtonNames;
use slot::ds_screens::{both, Shown};
use slot::search_faces::Pictures;
use slot_gfx::{Draw, TexId, DS_SCREEN_H, DS_SCREEN_W};
use slot_input::{Action, Btn};
use slot_store::{Language, Platform, SlotState};
use slot_ui::{quick_value_face, QuickRow, UndoFace};

const PANELS: [(u32, u32); 3] = [(720, 480), (640, 480), (720, 720)];

fn press(a: &mut App, b: Btn) {
    a.apply(Action::GbaDown(b));
    a.apply(Action::GbaUp(b));
}

fn playing(platform: Platform, panel: (u32, u32)) -> (tempfile::TempDir, App) {
    std::env::remove_var("SLOT_LANG");
    let d = tmp_root_with_carts(&[]);
    let (dir, ext) = match platform {
        Platform::Ps1 => ("PS1", "cue"),
        Platform::Md => ("MD", "md"),
        _ => ("NDS", "nds"),
    };
    let dir = d.path().join("Games").join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let game: &[u8] = match platform {
        Platform::Ps1 => b"FILE \"Kart.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
        _ => &[0; 0x9000],
    };
    std::fs::write(dir.join(format!("Kart.{ext}")), game).unwrap();
    if platform == Platform::Ps1 {
        std::fs::write(dir.join("Kart.bin"), [0; 0x9000]).unwrap();
    }
    let state = SlotState {
        cart: Some("Kart".into()),
        cart_platform: Some(platform),
        clock_set: true,
        language_picked: true,
        language: Language::French,
        ..SlotState::default()
    };
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    slot_ui::i18n::set_lang(slot_ui::i18n::Lang::Fr);
    a.set_panel(panel);
    a.set_left_stick(true);
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    a.set_game_ready(true);
    for _ in 0..400 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.playing_platform(), platform);
    (d, a)
}

/// Checks a pixel wide and an edge, so a screen cut or out of shape shows.
fn screen(raster: &mut Raster, top: bool) -> TexId {
    let (w, h) = (DS_SCREEN_W, DS_SCREEN_H);
    let ground = if top { [70, 120, 200] } else { [215, 200, 150] };
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            let dots = (x / 32 + y / 32) % 2 == 0 && (x + y) % 2 == 0;
            let [r, g, b] = match (edge, dots) {
                (true, _) => [230, 40, 40],
                (_, true) => ground.map(|c| c - 40),
                _ => ground,
            };
            rgba.extend([r, g, b, 255]);
        }
    }
    raster.put(None, &UndoFace { w, h, rgba })
}

fn shot(a: &App, raster: &mut Raster, screens: [TexId; 2], size: (u32, u32), name: &str) {
    let mut out = Vec::new();
    a.draw(&mut out);
    let view = a.ds_view();
    let [large, small] = if view.top { screens } else { [screens[1], screens[0]] };
    let tex = |[x, y, w, h]: [f32; 4], tex| Draw::Tex { x, y, w, h, tex, alpha: 1.0 };
    let game = match view.both {
        true => both(a.canvas()).into_iter().zip([large, small]).map(|(r, t)| tex(r, t)).collect(),
        false => {
            let h = (size.0 as f32 * 0.75).min(size.1 as f32);
            let w = h / 0.75;
            vec![tex([(size.0 as f32 - w) / 2.0, (size.1 as f32 - h) / 2.0, w, h], large)]
        }
    };
    let at = out.iter().position(|d| matches!(d, Draw::Game)).expect("the game");
    out.splice(at..=at, game);
    save_png(&shoot(raster, &out, size), size, name);
}

#[test]
fn the_three_layouts() {
    if std::env::var_os("SCRATCH_PNG_DIR").is_none() {
        return;
    }
    for panel in PANELS {
        let (_d, mut a) = playing(Platform::Nds, panel);
        let mut raster = Raster::new();
        dress_with_pages(&mut a, &mut raster, panel, true, &[QuickRow::LocalScope.page()]);
        let screens = [true, false].map(|top| screen(&mut raster, top));
        a.steer_stylus([i16::MAX, 0]);
        let name = |what: &str| format!("ds-{what}-{}x{}", panel.0, panel.1);
        shot(&a, &mut raster, screens, panel, &name("both"));
        a.switch_ds_screens();
        a.steer_stylus([0, i16::MAX]);
        shot(&a, &mut raster, screens, panel, &name("both-switched"));
        a.switch_ds_screens();
        controls(&mut a, QuickRow::LocalLayout);
        for shown in [Shown::Top, Shown::Bottom] {
            press(&mut a, Btn::Right);
            assert_eq!(a.ds_view(), shown.view(false));
            while a.in_game_menu().is_some() {
                press(&mut a, Btn::B);
            }
            for _ in 0..60 {
                a.update(1.0 / 60.0);
            }
            a.steer_stylus([i16::MAX, 0]);
            shot(&a, &mut raster, screens, panel, &name(shown.key()));
            controls(&mut a, QuickRow::LocalLayout);
        }
    }
}

fn controls(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    reach(a, QuickRow::More, App::in_game_menu, |a| press(a, Btn::Down));
    press(a, Btn::A);
    reach(a, QuickRow::GameControls, App::in_game_menu, |a| press(a, Btn::Down));
    press(a, Btn::A);
    reach(a, row, App::in_game_menu, |a| press(a, Btn::Down));
}

#[test]
fn the_page_of_the_controls_on_three_consoles() {
    if std::env::var_os("SCRATCH_PNG_DIR").is_none() {
        return;
    }
    for panel in PANELS {
        for (platform, tag) in [(Platform::Nds, "ds"), (Platform::Ps1, "ps1"), (Platform::Md, "md")] {
            let (_d, mut a) = playing(platform, panel);
            let mut raster = Raster::new();
            dress_with_pages(&mut a, &mut raster, panel, true, &[QuickRow::LocalScope.page()]);
            controls(&mut a, QuickRow::LocalScope);
            ButtonNames::default().sync(&mut a, &mut raster);
            for text in a.binding_texts() {
                let faces = [false, true].map(|lit| up(&mut raster, quick_value_face(&text, lit)));
                a.add_binding_face(text, faces);
            }
            for (row, part) in [(QuickRow::LocalScope, 1), (QuickRow::LocalTurboB, 2)] {
                reach(&mut a, row, App::in_game_menu, |a| press(a, Btn::Down));
                for _ in 0..60 {
                    a.update(1.0 / 60.0);
                }
                let mut out = Vec::new();
                a.draw(&mut out);
                let px = shoot(&mut raster, &out, panel);
                save_png(&px, panel, &format!("controls-{tag}-{part}-{}x{}", panel.0, panel.1));
            }
        }
    }
}
