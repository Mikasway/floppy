//! Each console's own slot: every platform has one, drawn pixel for pixel as its file, and wide
//! enough for the cart that goes in.

use std::collections::HashSet;

use slot_store::Platform;
use slot_ui::{
    decode_png_bytes, draw_bar_legends, draw_empty_slot, footer_ink, picking_legend_faces, quick_legend_faces, seated_box, Canvas, ConsoleSlot, HomeMould, UndoFace, OUT_H, OUT_W, SLOT_H, SLOT_W,
};

#[allow(dead_code)]
#[path = "support/raster.rs"]
mod raster;
use raster::Raster;

fn file_name(slot: ConsoleSlot) -> String {
    match slot {
        ConsoleSlot::Pc => "pc".into(),
        slot => format!("{slot:?}").to_lowercase(),
    }
}

fn png(slot: ConsoleSlot, layer: &str, light: bool) -> Vec<u8> {
    let theme = if light { "light" } else { "dark" };
    let file = format!("{}/../../assets/slots/{}_{layer}_{theme}.png", env!("CARGO_MANIFEST_DIR"), file_name(slot));
    let (rgba, w, h) = decode_png_bytes(&std::fs::read(&file).expect(&file)).unwrap();
    assert_eq!((w, h), (SLOT_W, SLOT_H), "{file}");
    rgba
}

#[test]
fn every_platform_has_its_slot() {
    let mut seen: HashSet<ConsoleSlot> = Platform::ALL.iter().map(|p| ConsoleSlot::of(*p, None)).collect();
    assert_eq!(ConsoleSlot::of(Platform::Gbav, None), ConsoleSlot::Gba);
    // TIC-80 borrows the PC's until it has a drawing of its own.
    assert_eq!(ConsoleSlot::of(Platform::Tic80, None), ConsoleSlot::Pc);
    assert_eq!(seen.len(), Platform::ALL.len() - 2, "two consoles share a slot, GBA Video and TIC-80 apart");
    for mould in [HomeMould::Famicom, HomeMould::FamicomNamco, HomeMould::FamicomKonami] {
        seen.insert(ConsoleSlot::of(Platform::Nes, Some(mould)));
    }
    assert_eq!(ConsoleSlot::of(Platform::Nes, Some(HomeMould::Nes)), ConsoleSlot::Nes);
    #[cfg(not(feature = "nds"))]
    seen.insert(ConsoleSlot::Nds);
    assert_eq!(seen, ConsoleSlot::ALL.into_iter().collect(), "a slot nobody has");
    let looks: HashSet<_> = ConsoleSlot::ALL.iter().map(|s| s.faces(false)).collect();
    assert_eq!(looks.len(), ConsoleSlot::ALL.len(), "two slots look the same");
}

#[test]
fn every_slot_is_drawn_as_its_file() {
    let bar = ((OUT_H - SLOT_H) * OUT_W * 4) as usize;
    for slot in ConsoleSlot::ALL {
        for light in [false, true] {
            let mut r = Raster::new();
            let faces = slot.faces(light).map(|face| r.tex(SLOT_W, SLOT_H, face));
            let mut out = Vec::new();
            draw_empty_slot(Canvas::FRAMED, Some(faces.into()), &mut out);
            r.draw(&out);
            let (back, front) = (png(slot, "back", light), png(slot, "front", light));
            let want: Vec<u8> = back
                .chunks_exact(4)
                .zip(front.chunks_exact(4))
                .flat_map(|(b, f)| if f[3] == 255 { [f[0], f[1], f[2]] } else { [b[0], b[1], b[2]] })
                .collect();
            let drawn: Vec<u8> = r.rgba8()[bar..].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            assert!(drawn == want, "{slot:?}, light {light}: not its file");
        }
    }
}

#[test]
fn every_cart_goes_in_its_consoles_mouth() {
    let w = SLOT_W as usize;
    let slots = Platform::ALL.iter().map(|p| (*p, ConsoleSlot::of(*p, None)));
    for (platform, slot) in slots.chain([(Platform::Nes, ConsoleSlot::Famicom)]) {
        for light in [false, true] {
            let [back, front] = slot.faces(light);
            let seated = seated_box(platform).0 as usize;
            // Three pixels free on each side, down to where the mouth narrows for the thumb.
            for x in (w - seated) / 2 - 3..(w + seated).div_ceil(2) + 3 {
                for y in 0..20 {
                    let i = (y * w + x) * 4 + 3;
                    assert_eq!((back[i], front[i]), (255, 0), "{platform:?}, light {light}: {x},{y}");
                }
            }
        }
    }
}

/// On a 640 screen the longest legends reach the widest slots: nothing of a slot shows round them.
#[test]
fn the_longest_legends_stand_on_the_bar_and_not_on_the_slot() {
    let canvas = Canvas { w: 640.0, h: 480.0 };
    for light in [false, true] {
        let [leave, _, _, visibility, ..] = picking_legend_faces(footer_ink(light));
        let [.., reset] = quick_legend_faces(footer_ink(light));
        let looks: HashSet<_> = ConsoleSlot::ALL
            .iter()
            .map(|slot| {
                let mut r = Raster::new();
                let faces = slot.faces(light).map(|face| r.tex(SLOT_W, SLOT_H, face));
                let mut out = Vec::new();
                draw_empty_slot(canvas, Some(faces.into()), &mut out);
                for (right, row) in [(false, vec![&leave, &reset]), (true, vec![&visibility])] {
                    let up = |f: &&UndoFace| ((r.tex(f.w, f.h, f.rgba.clone()), f.w), 1.0);
                    let row: Vec<_> = row.iter().map(up).collect();
                    draw_bar_legends(canvas, light, &row, right, canvas.h - SLOT_H as f32, &mut out);
                }
                r.draw(&out);
                let px = r.rgba8();
                // Both sides up to the words' inner ends, under the bar's top lines.
                let row = |y: usize| [(0..184), (460..640)].into_iter().flatten().map(move |x| y * OUT_W as usize + x);
                (436..476).flat_map(row).flat_map(|i| px[i * 4..i * 4 + 3].to_vec()).collect::<Vec<u8>>()
            })
            .collect();
        assert_eq!(looks.len(), 1, "light {light}: a slot shows under a legend");
    }
}
