//! The Dreamcast's shelf as the whole app draws it: in both styles and both languages, with a
//! game's own disc and with a printed one. On its own: the style and the language are the
//! process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, SlotState};
use slot_ui::cart_face;
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;

fn put(root: &std::path::Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// The end of a DiscJuggler image: its version, and where its header is.
const CDI: &[u8] = b"image\x06\x00\x00\x80\x05\x00\x00\x00";

/// An orange disc, as the pictures fetched are: whole, see-through around.
fn disc_png() -> Vec<u8> {
    let side = 512u32;
    let rgba: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 - 255.5, (i / side) as f32 - 255.5);
            let wave = ((x * 0.03).sin() * 40.0) as u8;
            [230, 110 + wave, 30, if x.hypot(y) < 254.0 { 255 } else { 0 }]
        })
        .collect();
    let mut png = Vec::new();
    let mut e = png::Encoder::new(&mut png, side, side);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgba).unwrap();
    png
}

#[test]
fn the_dreamcast_has_its_shelf_of_discs_and_asks_for_its_bios() {
    for (pixel, lang) in [(false, Lang::Fr), (false, Lang::En), (true, Lang::Fr), (true, Lang::En)] {
        let d = tmp_root_with_carts(&["Zzz"]);
        assert!(!slot_store::scan(d.path()).unwrap().iter().any(|c| c.platform == Platform::Dc));
        put(d.path(), "Games/DC/Meteor Garden (Europe).cdi", CDI);
        put(d.path(), "Games/DC/Night Harbour (Europe).cdi", CDI);
        put(d.path(), "Labels/DC/Meteor Garden (Europe).png", &disc_png());
        let state = SlotState {
            clock_set: true,
            pixel_ui: pixel,
            language: if lang == Lang::Fr { Language::French } else { Language::English },
            language_picked: true,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.set_panel((720, 480));
        set_pixel(pixel);
        set_lang(lang);
        let mut r = Raster::new();
        dress(&mut a, &mut r, (720, 480), pixel);
        for _ in 0..12 {
            if a.shelf_key() != "dc" {
                through(&mut a, Btn::R1);
            }
        }
        assert_eq!(a.shelf_key(), "dc");
        let mut discs = Vec::new();
        for want in a.face_wants() {
            let cart = a.face_cart(want.shelf, want.index).unwrap();
            if cart.platform != Platform::Dc {
                continue;
            }
            let face = cart_face(cart);
            assert_eq!((face.w, face.h), (slot_ui::DISC_W, slot_ui::DISC_H));
            assert_eq!(face.rgba[3], 0, "a disc has no corner");
            let tex = r.tex(face.w, face.h, face.rgba);
            discs.push(tex);
            a.set_cart_face(want.shelf, want.index, tex);
        }
        assert_eq!(discs.len(), 2);
        let mut frame = |a: &mut slot::app::App, name: &str| {
            for _ in 0..60 {
                a.update(1.0 / 60.0);
            }
            let mut out = Vec::new();
            a.draw(&mut out);
            assert!(out.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if discs.contains(tex))), "{name}: no disc");
            if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
                let px = shoot(&mut r, &out, (720, 480));
                let style = if pixel { "pixel" } else { "normal" };
                save_png(&px, (720, 480), &format!("{name}-{style}-{lang:?}").to_lowercase());
            }
        };
        frame(&mut a, "etagere-dc");
        // The printed title in front, at its full size.
        through(&mut a, Btn::Right);
        frame(&mut a, "etagere-dc-titre");
        through(&mut a, Btn::Left);
        a.apply(Action::Insert);
        let notice = a.launch_notice().expect("nothing said about the BIOS");
        assert_eq!((notice.named.as_str(), notice.advice.as_str()), ("boot.bin", "Put it in BIOS/dc/"));
        put(d.path(), "BIOS/dc/boot.bin", b"x");
        a.apply(Action::Insert);
        a.apply(Action::Insert);
        assert!(a.launch_notice().is_none(), "the BIOS is there");
    }
}
