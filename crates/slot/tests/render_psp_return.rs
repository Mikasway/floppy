//! Back from PPSSPP: the UMD comes out of the PSP's slot. And the bar of PPSSPP's menu, drawn from
//! the picture it ships as `FloppyMenuView::DrawBar` does, is that of slot. On its own: the look is
//! the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::Phase;
use slot_gfx::{Draw, OUT_W};
use slot_store::{write_slot_state, Appearance, Platform, Recent, SlotState};
use slot_ui::{footer_ink, hud_word, TexId, MOUTH_H, SLOT_H, SLOT_W};

const GAME: &str = "Meteor Garden (Europe)";
const H: u32 = 480;

/// Columns `from..to` of the bar.
fn bar(px: &[u8], w: u32, from: u32, to: u32) -> Vec<u8> {
    let row = |y: u32| (((y * w + from) * 4) as usize)..(((y * w + to) * 4) as usize);
    (H - SLOT_H..H).flat_map(|y| px[row(y)].iter().copied()).collect()
}

/// PPSSPP's menu bar, with the game in it.
fn menu_bar(r: &mut Raster, (game, side): (TexId, f32), w: u32, light: bool) -> Vec<Draw> {
    let png = include_bytes!("../../../cores/ppsspp/floppy/assets/floppy-menu.png");
    let mut png = png::Decoder::new(std::io::Cursor::new(&png[..])).read_info().unwrap();
    let mut sheet = vec![0; png.output_buffer_size()];
    png.next_frame(&mut sheet).unwrap();
    let sheet = r.tex(SLOT_W, 5 * SLOT_H, sheet);
    let (wide, top) = (w as f32, H as f32 - MOUTH_H);
    let cut = (SLOT_W - w) as f32 / 2.0 / SLOT_W as f32;
    let band = |row: u32| Draw::Part {
        x: 0.0, y: top, w: wide, h: MOUTH_H, tex: sheet, alpha: 1.0,
        uv: [cut, row as f32 / 5.0, 1.0 - 2.0 * cut, 0.2],
    };
    let game = Draw::Part {
        x: (wide - side) / 2.0, y: top + 6.0, w: side, h: MOUTH_H - 6.0, tex: game, alpha: 1.0,
        uv: [0.0, 0.0, 1.0, (MOUTH_H - 6.0) / side],
    };
    let first = if light { 2 } else { 0 };
    vec![band(first), game, band(first + 1)]
}

#[test]
fn the_umd_comes_out_of_the_slot_ppsspps_menu_showed_it_in() {
    let run = tempfile::tempdir().unwrap();
    std::env::set_var("SLOT_RUN", run.path());
    let game = Recent { platform: Platform::Psp, stem: GAME.into() };
    for (w, light) in [(640, false), (640, true), (720, false), (720, true)] {
        let d = tmp_root_with_carts(&["Zzz"]);
        let games = d.path().join("Games/PSP");
        std::fs::create_dir_all(&games).unwrap();
        for stem in ["Comet Alley (Europe)", GAME, "Quiet Orbit (Europe)"] {
            std::fs::write(games.join(format!("{stem}.iso")), [0; 0x200]).unwrap();
        }
        let appearance = if light { Appearance::Light } else { Appearance::Dark };
        let state = SlotState {
            clock_set: true,
            language_picked: true,
            appearance,
            shelf: Some("psp".into()),
            shelf_cart: Some(game.clone()),
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        slot::outside_back::leave(run.path(), &game);
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        assert!(matches!(a.phase(), Phase::Ejecting { .. }), "{:?}", a.phase());
        a.set_panel((w, H));
        let mut r = Raster::new();
        dress(&mut a, &mut r, (w, H), true);
        let (clock, cw, _) = up(&mut r, hud_word("21:48", footer_ink(light)));
        a.set_shelf_clock_face(clock, cw);
        let (percent, pw, _) = up(&mut r, hud_word("76%", footer_ink(light)));
        a.set_battery_percent_face(percent, pw);
        let slot = a.wanted_slot();
        let faces = slot.faces(light).map(|f| r.tex(OUT_W, SLOT_H, f));
        a.set_console_slot(slot, faces);
        let mut umd = None;
        for want in a.face_wants() {
            let cart = a.face_cart(want.shelf, want.index).unwrap().clone();
            let (face, _) = slot::cart_build::build(d.path(), &cart, want.opens);
            let side = face.w as f32;
            let tex = r.tex(face.w, face.h, face.rgba);
            if cart.stem == GAME {
                umd = Some((tex, side));
            }
            a.set_cart_face(want.shelf, want.index, tex);
        }
        let (umd, side) = umd.expect("the game coming out has no picture");
        let theme = if light { "clair" } else { "sombre" };
        let mut tops = Vec::new();
        for step in 0..60 {
            if step % 6 == 0 {
                let mut out = Vec::new();
                a.draw(&mut out);
                let px = shoot(&mut r, &out, (w, H));
                save_png(&px, (w, H), &format!("retour-{theme}-{w}-{:02}", step / 6));
                if step == 0 {
                    let menu = menu_bar(&mut r, (umd, side), w, light);
                    let menu = shoot(&mut r, &menu, (w, H));
                    save_png(&menu, (w, H), &format!("menu-ppsspp-{theme}-{w}"));
                    let mouth = |px: &[u8]| bar(px, w, w / 2 - 130, w / 2 + 130);
                    assert!(mouth(&menu) == mouth(&px), "{theme} {w}: not the shelf's slot");
                }
                tops.extend(out.iter().find_map(|d| match d {
                    Draw::Tex { y, tex, .. } if *tex == umd => Some(*y),
                    _ => None,
                }));
            }
            a.update(1.0 / 60.0);
        }
        assert!(matches!(a.phase(), Phase::Shelf));
        assert_eq!(tops.len(), 10, "the UMD is on every frame");
        assert!(tops[0] > H as f32 - MOUTH_H && tops[9] < tops[0] - 200.0, "it did not rise: {tops:?}");
        assert!(tops.windows(2).all(|t| t[1] <= t[0] + 12.0), "{tops:?}");
    }
    std::env::remove_var("SLOT_RUN");
}
