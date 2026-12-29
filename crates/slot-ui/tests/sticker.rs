use std::sync::{Mutex, PoisonError};

use slot_ui::{sticker_lines, StickerFields};

/// The style is one switch for the whole process: a test holds the lock while it draws.
static STYLE: Mutex<()> = Mutex::new(());

fn fields() -> StickerFields<'static> {
    StickerFields {
        battery: Some(87),
        serial: "04738857",
        version: "0.1.0",
        baseos: None,
        os: "BASEOS",
        model: "RG34XX SP",
        screen: Some((720, 480)),
    }
}

#[test]
fn the_plate_reads_what_the_console_says() {
    let lines = sticker_lines(&fields());
    for owed in [
        "ANBERNIC RG34XX SP",
        "MODEL NO. FLP-34SP",
        "BATTERY : LI-ION (87%)",
        "SCREEN : 720 X 480",
        "DRIVE A: READY",
        "INSERT CART TO PLAY",
        "MADE ON AN SD CARD",
    ] {
        assert!(lines.iter().any(|l| l == owed), "no line {owed}: {lines:?}");
    }
}

#[test]
fn nothing_of_another_console_is_left() {
    let all = sticker_lines(&fields()).join("\n");
    for gone in ["AGS-102", "5V", "1.5A", "S/LOT-USA", "ITHACA"] {
        assert!(!all.contains(gone), "{gone} is still there: {all}");
    }
}

#[test]
fn a_value_that_cannot_be_read_has_no_line() {
    let all = sticker_lines(&StickerFields {
        battery: None,
        screen: None,
        baseos: Some(""),
        ..fields()
    })
    .join("\n");
    for gone in ["BATTERY", "SCREEN", "BASEOS \n"] {
        assert!(!all.contains(gone), "{gone:?} has no value: {all}");
    }
}

#[test]
fn an_unknown_console_is_called_floppy_and_has_no_model_number() {
    let floppy = drawn(false, &StickerFields { model: "", ..fields() });
    for model in ["", " ", "RG#SP", "TrimUI Brick", "Anbernic"] {
        let f = StickerFields { model, ..fields() };
        let lines = sticker_lines(&f);
        assert!(lines.iter().any(|l| l == "FLOPPY"), "{model:?}: {lines:?}");
        for made_up in ["ANBERNIC", "RG SP", "MODEL NO."] {
            assert!(!lines.join("\n").contains(made_up), "{model:?} says {made_up}");
        }
        assert!(drawn(false, &f).rgba == floppy.rgba, "{model:?} did not draw FLOPPY");
    }
}

#[test]
fn only_the_rg34xx_sp_has_the_flp_34sp_number() {
    for model in ["RG34XX", "RG35XX SP", "RG SP", "RG40XX H"] {
        let lines = sticker_lines(&StickerFields { model, ..fields() });
        assert!(lines.contains(&format!("ANBERNIC {}", model)), "{lines:?}");
        assert!(!lines.join("\n").contains("MODEL NO."), "{model}: {lines:?}");
    }
}

#[test]
fn a_model_that_already_names_its_maker_does_not_say_it_twice() {
    let twice = StickerFields { model: "Anbernic RG34XX SP", ..fields() };
    assert_eq!(sticker_lines(&twice), sticker_lines(&fields()));
    assert!(drawn(false, &twice).rgba == drawn(false, &fields()).rgba);
}

/// Attributions owed under the GPL and the other licences: all of them stay.
#[test]
fn every_credit_is_kept() {
    let all = sticker_lines(&fields()).join(" ");
    for owed in [
        "FLOPPY BY MIKASWAY, AI-ASSISTED",
        "BUILT ON SLOT BY BRANDON T. KOWALSKI",
        "SLOT \u{a9} 2026 BRANDON T. KOWALSKI",
        "MARKUS",
        "MGBA",
        "GPSP",
        "GAMBATTE",
        "BASEOS BY PVAIBHAV",
        "OPEN SANS",
        "NERD FONTS SYMBOLS BY RYAN L MCINTYRE",
        "GIGAHERZ'S LCD3X",
        "CART SOUNDS",
        "SEE README",
    ] {
        assert!(all.contains(owed), "the credits do not mention {owed}: {all}");
    }
}

#[test]
fn the_serial_row_matches_the_encoded_hash() {
    let all = sticker_lines(&fields()).join("\n");
    assert!(all.contains("0473885 7"), "{all}");
}

#[test]
fn every_line_is_already_upper_case() {
    for line in sticker_lines(&fields()) {
        assert_eq!(line, line.to_uppercase(), "{line}");
    }
}

#[test]
fn the_version_rides_above_the_readme_line() {
    let lines = sticker_lines(&fields());
    let home = lines.iter().position(|l| l == "MORE CREDITS: SEE README.").unwrap();
    assert_eq!(lines[home - 1], "VERSION 0.1.0");
}

#[test]
fn the_baseos_version_sits_under_slots() {
    let lines = sticker_lines(&StickerFields {
        baseos: Some("1.5.2"),
        ..fields()
    });
    let home = lines.iter().position(|l| l == "MORE CREDITS: SEE README.").unwrap();
    assert_eq!(lines[home - 2..home], ["VERSION 0.1.0", "BASEOS 1.5.2"]);
}

#[test]
fn the_ds_label_carries_the_same_facts_as_the_sp_label() {
    let all = slot_ui::ds_sticker_lines(&StickerFields {
        baseos: Some("0.0.1"),
        ..fields()
    })
    .join("\n");
    for owed in [
        "NTR-002",
        "5V",
        "1.5A",
        "87%",
        "0473885 7",
        "VERSION 0.1.0",
        "DSOS 0.0.1",
        "DSPERATE",
        "MARKUS",
        "LCD3X",
        "MADE IN ITHACA",
        "S/LOT-USA",
        "RUSS APPROVED",
        "FOR CONSUMER SERVICE: SLOT-CFW.FYI",
        "BRANDON T. KOWALSKI",
    ] {
        assert!(
            all.to_uppercase().contains(owed),
            "the DS label is missing {owed}: {all}"
        );
    }
    assert!(all.contains(slot_ui::DC));
    assert!(!all.contains("UNDERLYING OS"), "{all}");
}

/// The pixel style's own label, on both screens: nothing owed is dropped and no letter stands in
/// for a missing one.
#[test]
fn the_pixel_label_says_all_that_the_label_says() {
    for (w, _) in [(640, 0), (720, 0)] {
        let ds = StickerFields { baseos: Some("0.0.1"), os: "DSOS", ..fields() };
        let ds = slot_ui::pixel_sticker_layout(&ds, w);
        assert!(ds.iter().any(|l| l.text == "DSOS 0.0.1"), "the RG DS+'s system is misnamed");
        let f = StickerFields { baseos: Some("1.5.2"), ..fields() };
        let lines = slot_ui::pixel_sticker_layout(&f, w);
        let said = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        for owed in slot_ui::CREDITS.join(" ").split_whitespace() {
            assert!(said.contains(owed), "{owed} is missing: {said}");
        }
        for line in sticker_lines(&f) {
            // The serial is drawn on the panel, with its check digit in a box.
            if slot_ui::CREDITS.contains(&line.as_str()) || line == "0473885 7" {
                continue;
            }
            let line = line.replace(" : ", " ").replace('\u{a9}', "(C)");
            assert!(said.contains(&line), "{line} is missing: {said}");
        }
        for l in &lines {
            for ch in l.text.chars().filter(|c| *c != ' ') {
                assert!(slot_ui::lettering::has_glyph(l.size.face, ch), "no {ch} in {}", l.text);
            }
        }
    }
}

/// Drawn at the size it is shown, whole squares only: every pixel of it is paint or nothing.
#[test]
fn the_pixel_label_is_shown_at_its_own_size_and_nothing_runs_out_of_it() {
    use slot_ui::lettering::{advance_px, Size};
    for w in [640u32, 720] {
        for model in ["", "RG34XX SP", "RG35XX Plus / RG35XX 2024", "RG WWWWWWWWWWWWWWWW"] {
            let f = StickerFields {
                battery: Some(100),
                baseos: Some("10.10.10"),
                version: "10.10.10",
                model,
                ..fields()
            };
            let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);

            let face = slot_ui::pixel_sticker_face(&f, w);

            let canvas = slot_ui::Canvas { w: w as f32, h: 480.0 };
            let at = slot_ui::sticker_rect_sized(canvas, face.w, face.h);
            assert_eq!((at.2, at.3), (face.w as f32, face.h as f32), "stretched on {w}");
            assert!(at.1 + at.3 <= 428.0, "over the footer on {w}");
            assert!(face.rgba.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255));
            let lines = slot_ui::pixel_sticker_layout(&f, w);
            // The panel and the words set to the right end on one line.
            let edge = face.w - 16;
            // The big capitals are shaded: pale, not all white.
            let white = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4) as usize] > 0x60;
            assert!(white(edge - 1, 60) && !white(edge, 60), "the panel's edge on {w}");
            for l in lines.iter().filter(|l| l.x > face.w / 2) {
                let rows = l.y..l.y + l.size.cap_px();
                let last = (l.x..face.w).rev().find(|x| rows.clone().any(|y| white(*x, y)));
                assert_eq!(last, Some(edge - 1), "{w} {model}: {} ends short", l.text);
            }
            // The check digit in the middle of its box.
            let dark: Vec<bool> = (face.w / 2..edge - 4).map(|x| (96..116).any(|y| !white(x, y))).collect();
            // From the right: the panel, the box's side, a gap, the digit, a gap, its other side.
            let runs: Vec<usize> = dark.chunk_by(|a, b| a == b).rev().map(<[bool]>::len).take(6).collect();
            assert_eq!(runs[2], runs[4], "{w} {model}: the check digit in its box: {runs:?}");
            // Clear of the notch under them.
            for l in &lines {
                let under = l.y + l.size.cap_px() + 6;
                for x in l.x..l.x + advance_px(l.size, &l.text) {
                    let at = ((under.min(face.h - 6) * face.w + x) * 4 + 3) as usize;
                    assert_eq!(face.rgba[at], 255, "{w} {model}: {} touches the notch", l.text);
                }
            }
            for (i, a) in lines.iter().enumerate() {
                assert!(a.size.scale == 2 && a.size.cap_px() >= Size::S2X2.cap_px());
                let right = a.x + advance_px(a.size, &a.text);
                assert!(a.x >= 16 && right <= face.w - 14, "{w} {model}: {}", a.text);
                for x in [a.x, right - 1] {
                    for y in [a.y, a.y + a.size.cap_px()] {
                        assert_eq!(face.rgba[((y * face.w + x) * 4 + 3) as usize], 255, "{}", a.text);
                    }
                }
                for b in &lines[i + 1..] {
                    let apart = a.y.max(b.y) >= (a.y + a.size.cap_px()).min(b.y + b.size.cap_px());
                    let clear = right + 8 <= b.x || b.x + advance_px(b.size, &b.text) + 8 <= a.x;
                    assert!(apart || clear, "{w} {model}: {} runs into {}", a.text, b.text);
                }
            }
        }
    }
}
