use std::sync::{Mutex, PoisonError};

use slot_ui::text::set_pixel;
use slot_ui::{sticker_face, sticker_lines, StickerFields, UndoFace};

/// The style is one switch for the whole process: a test holds the lock while it draws.
static STYLE: Mutex<()> = Mutex::new(());

fn drawn(pixel: bool, f: &StickerFields) -> UndoFace {
    let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(pixel);
    let face = sticker_face(f);
    set_pixel(false);
    face
}

fn ds_drawn() -> UndoFace {
    let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);
    slot_ui::ds_sticker_face(&fields())
}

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

/// Every pixel the text changed, against the bare sticker.
fn inked(pixel: bool, f: &StickerFields) -> Vec<(u32, u32)> {
    let paper = image(include_bytes!("../../../assets/sticker.png"));
    let face = drawn(pixel, f);
    (0..face.w * face.h)
        .filter(|i| {
            let at = (*i * 4) as usize;
            // The bare sticker's own edge is a shade off once it is loaded: that is no ink.
            (at..at + 3).any(|k| face.rgba[k].abs_diff(paper[k]) > 40) && face.rgba[at + 3] > 0
        })
        .map(|i| (i % face.w, i / face.w))
        .collect()
}

/// The columns inked on the row of the ready line and the name.
fn under_the_panel(ink: &[(u32, u32)]) -> Vec<u32> {
    let on_row = ink.iter().filter(|p| (130..165).contains(&p.1) && p.0 >= 199);
    on_row.map(|p| p.0).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// The credits are owed on the sticker itself, not only in the list of its lines.
#[test]
fn every_line_of_the_left_column_is_drawn() {
    for pixel in [false, true] {
        let rows: std::collections::BTreeSet<u32> =
            inked(pixel, &fields()).iter().filter(|p| p.0 < 192).map(|p| p.1).collect();
        let drawn = rows.iter().filter(|y| !rows.contains(&(*y + 1))).count();
        let owed = slot_ui::head_rows(&fields()).len() + slot_ui::MAKERS.len() + slot_ui::CREDITS.len();
        assert_eq!(drawn, owed, "pixel {pixel}");
    }
}

fn image(bytes: &[u8]) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut px = vec![0; r.output_buffer_size()];
    r.next_frame(&mut px).unwrap();
    px
}

/// The white panel is x 199..649, y 12..126; the notch under it leaves the sticker's body to the
/// credits on the left and to the name and versions on the right.
#[test]
fn no_text_leaves_the_sticker_or_runs_into_its_neighbour() {
    let paper = image(include_bytes!("../../../assets/sticker.png"));
    let alpha = |x: i32, y: i32| match (0..660).contains(&x) && (0..228).contains(&y) {
        true => paper[((y * 660 + x) * 4 + 3) as usize],
        false => 0,
    };
    let models = [
        "", "RG28XX", "RG34XX", "RG34XX SP", "RG35XX Plus / RG35XX 2024", "RG35XX H",
        "RG35XX Pro", "RG35XX SP", "RG40XX H", "RG40XX V", "RG CubeXX", "RG SP",
        "RG WWWWWWWWWWWWWWWW",
    ];
    for pixel in [false, true] {
        // FLOPPY is short: the widest gap of its row is the one after READY.
        let row = under_the_panel(&inked(pixel, &StickerFields { model: "", ..fields() }));
        let ready_end = row.windows(2).max_by_key(|w| w[1] - w[0]).unwrap()[0];
        for model in models {
            let ink = inked(pixel, &StickerFields {
                battery: Some(100),
                baseos: Some("10.10.10"),
                version: "10.10.10",
                model,
                ..fields()
            });
            let what = format!("{model:?}, pixel {pixel}");
            for &(x, y) in &ink {
                for (dx, dy) in [(-4, 0), (4, 0), (0, -4), (0, 4)] {
                    assert_eq!(alpha(x as i32 + dx, y as i32 + dy), 255, "{what}: ink at {x},{y}");
                }
                assert!(x < 649, "{what}: ink right of the panel at {x},{y}");
            }
            for x in 192..199 {
                assert!(!ink.iter().any(|p| p.0 == x), "{what}: the credits reach the panel at {x}");
            }
            let next = under_the_panel(&ink).into_iter().find(|x| *x > ready_end).unwrap();
            assert!(next - ready_end >= 8, "{what}: the name starts {} px after READY", next - ready_end);
        }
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
fn the_wordmarks_top_edge_is_antialiased_not_a_hard_step() {
    const INK: [u8; 3] = [0xff, 0xff, 0xff];
    let face = drawn(false, &fields());
    let get = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * face.w + x) * 4) as usize;
        [face.rgba[i], face.rgba[i + 1], face.rgba[i + 2]]
    };
    let dark = |c: [u8; 3]| (c[0] as u32 + c[1] as u32 + c[2] as u32) < 120;
    let edges: Vec<[u8; 3]> = (400..413)
        .filter_map(|x| {
            (129..142).find_map(|y| {
                let above = get(x, y - 1);
                let here = get(x, y);
                (dark(above) && !dark(here)).then_some(here)
            })
        })
        .collect();
    assert!(
        edges.iter().any(|&e| e != INK),
        "every sampled column's top edge jumps straight from the ground to the ink: {edges:?}"
    );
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

fn wordmark_left_edge(model: &str) -> u32 {
    let face = drawn(false, &StickerFields { model, ..fields() });
    let lit = |x: u32, y: u32| {
        let i = ((y * face.w + x) * 4) as usize;
        face.rgba[i..i + 3].iter().all(|&c| c > 200)
    };
    // Right of the ready line, which shares these rows.
    (296..face.w)
        .find(|&x| (136..164).any(|y| lit(x, y)))
        .unwrap()
}

#[test]
fn a_longer_model_name_reaches_further_left_from_the_same_right_edge() {
    assert!(wordmark_left_edge("RG35XX SP") + 60 < wordmark_left_edge("RG SP"));
}

#[test]
fn the_model_is_set_in_capitals_whatever_baseos_wrote() {
    let upper = drawn(false, &StickerFields {
        model: "RG35XX SP",
        ..fields()
    });
    let lower = drawn(false, &StickerFields {
        model: "rg35xx sp",
        ..fields()
    });
    assert!(upper.rgba == lower.rgba);
}

#[test]
fn a_model_baseos_gives_two_names_shows_the_first() {
    let both = drawn(false, &StickerFields {
        model: "RG35XX Plus / RG35XX 2024",
        ..fields()
    });
    let plus = drawn(false, &StickerFields {
        model: "RG35XX Plus",
        ..fields()
    });
    assert!(both.rgba == plus.rgba);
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

#[test]
fn the_ds_label_is_its_own_shape() {
    let face = ds_drawn();
    assert_eq!(
        (face.w, face.h),
        (slot_ui::DS_STICKER_W, slot_ui::DS_STICKER_H)
    );
    let alpha = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize];
    assert_eq!(alpha(0, 0), 0, "the corners are not rounded off");
    assert_eq!(alpha(face.w / 2, face.h / 2), 255);
}

#[test]
fn the_sp_label_is_not_the_ds_label() {
    assert_ne!(
        drawn(false, &fields()).w,
        ds_drawn().w
    );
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
            set_pixel(true);
            let face = slot_ui::pixel_sticker_face(&f, w);
            set_pixel(false);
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
