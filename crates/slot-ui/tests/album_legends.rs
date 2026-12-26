//! The saved states, the screenshots, the guide and the help pages wear the menus' V3 buttons:
//! no flat white key left, and nothing on the bottom plate touches anything else, on both
//! screens, in both languages and both styles.

#[allow(dead_code)]
#[path = "support/legend_ink.rs"]
mod legend_ink;

use legend_ink::legend_ink;
use slot_store::{Moment, ShotEntry, StateEntry, PROTECTED_MAX, RING_MAX};
use slot_ui::{
    album_legend_face, check_face, keyboard_faces, protect_tag_face, undo_legend_face, word_face, Canvas, Draw, Gauge,
    Guide, Keyboard, Layout, Polaroids, Printed, ShotViewer, TexId, UndoFace, DOT, DOTS_MAX, GUIDE_HELP_HINT,
    GUIDE_HINTS, LEGEND, LEGEND_MARGIN, PLATE_H, SHOT_HINTS, TICK_SCALE,
};

/// The old keys were squares 20 px wide filled with one light colour: over their dark letter runs
/// a plain light band. No stroke of a V3 button or of a word is that wide.
const BAND: (u32, u32) = (16, 3);

fn white_key(w: u32, h: u32, rgba: &[u8]) -> bool {
    let white = |x: u32, y: u32| {
        rgba[((y * w + x) * 4) as usize..][..4].iter().all(|c| *c > 0xe0)
    };
    let (bw, bh) = BAND;
    (0..(h + 1).saturating_sub(bh)).any(|y| {
        (0..(w + 1).saturating_sub(bw))
            .any(|x| (y..y + bh).all(|y| (x..x + bw).all(|x| white(x, y))))
    })
}

/// Baked legends and the ink each one shows, by texture.
#[derive(Default)]
struct Faces(Vec<UndoFace>);

impl Faces {
    fn bake(&mut self, what: &str, face: UndoFace) -> (TexId, u32) {
        assert!(!white_key(face.w, face.h, &face.rgba), "{what} has an old white key");
        self.0.push(face);
        (TexId::from_raw(self.0.len()), self.0[self.0.len() - 1].w)
    }

    /// Everything on the bottom plate, left to right, as its ink's two ends.
    fn plate(&self, canvas: Canvas, out: &[Draw]) -> Vec<(f32, f32)> {
        let top = canvas.h - PLATE_H;
        let mut spans: Vec<(f32, f32)> = out
            .iter()
            .filter_map(|d| match *d {
                Draw::Tex { x, y, w, h, tex, .. } if y + h > top => {
                    let i = (1..=self.0.len()).find(|&i| TexId::from_raw(i) == tex)?;
                    let face = &self.0[i - 1];
                    assert_eq!((w, h), (face.w as f32, face.h as f32), "a face is scaled");
                    assert!(inside(face, y, top, canvas.h), "ink off the plate");
                    let ink = legend_ink(face);
                    Some((x + ink.start as f32, x + ink.end as f32))
                }
                Draw::Rect { x, y, w, .. } if y > top => Some((x, x + w)),
                _ => None,
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans
    }
}

fn inside(face: &UndoFace, y: f32, top: f32, bottom: f32) -> bool {
    (0..face.h)
        .filter(|r| (0..face.w).any(|x| face.rgba[((r * face.w + x) * 4 + 3) as usize] > 16))
        .all(|r| y + r as f32 >= top && y + r as f32 + 1.0 <= bottom)
}

/// The smallest gap between two neighbours, after checking both ends keep their margin.
fn check(at: &str, canvas: Canvas, spans: &[(f32, f32)], least: f32) {
    let (first, last) = (spans[0].0, spans[spans.len() - 1].1);
    assert!(first >= LEGEND_MARGIN - 2.0 && last <= canvas.w - LEGEND_MARGIN + 2.0, "{at}: {first}..{last}");
    for p in spans.windows(2) {
        let gap = p[1].0 - p[0].1;
        // Two dots are closer than two legends.
        let dots = [p[0], p[1]].iter().all(|s| s.1 - s.0 == DOT);
        assert!(dots || gap >= least, "{at}: {gap} px between {:?} and {:?}", p[0], p[1]);
    }
}

fn measure(at: &str, canvas: Canvas) {
    let (gauge, clock) = (Gauge::default(), Printed::default());

    let mut faces = Faces::default();
    for undo in [None, Some("undo save"), Some("undo load"), Some("undo reset")] {
        let entry = |_| StateEntry {
            stamp: String::new(),
            state: "".into(),
            thumb: "".into(),
            protected: false,
        };
        // A full ring and the moments slot keeps by itself.
        let full = RING_MAX + Moment::ALL.len();
        let mut p = Polaroids::new((0..full).map(entry).collect());
        let mut row: Vec<_> =
            LEGEND.iter().map(|(k, l)| faces.bake(l, album_legend_face(k, l, *k == "A"))).collect();
        row.extend(undo.map(|l| faces.bake(l, undo_legend_face(l))));
        let legends = row.len();
        p.set_hint_faces(row);
        p.set_undo(undo);
        let mut out = Vec::new();
        p.draw_chrome(canvas, gauge, None, clock, &mut out);
        let spans = faces.plate(canvas, &out);
        assert_eq!(spans.len(), legends + full, "{at} states");
        check(&format!("{at} states {undo:?}"), canvas, &spans, 6.0);
    }

    // Ten more protected: the row shows as many dots, and the one on screen is always among them.
    let mut faces = Faces::default();
    let entry = |i: usize| StateEntry {
        stamp: String::new(),
        state: "".into(),
        thumb: "".into(),
        protected: i.is_multiple_of(2),
    };
    let most = DOTS_MAX + PROTECTED_MAX;
    let mut p = Polaroids::new((0..most).map(entry).collect());
    p.set_undo(Some("undo save"));
    let mut row: Vec<_> =
        LEGEND.iter().map(|(k, l)| faces.bake(l, album_legend_face(k, l, *k == "A"))).collect();
    row.push(faces.bake("undo", undo_legend_face("undo save")));
    p.set_hint_faces(row);
    let tags = [false, true].map(|on| {
        let face = protect_tag_face(on);
        assert!(!white_key(face.w, face.h, &face.rgba), "the tag has an old white key");
        (TexId::from_raw(8000 + usize::from(on)), face.w, face.h)
    });
    p.set_protect_faces(Some(tags));
    for i in 0..most {
        assert_eq!(p.index, i);
        let mut out = Vec::new();
        p.draw_chrome(canvas, gauge, None, clock, &mut out);
        let spans = faces.plate(canvas, &out);
        assert_eq!(spans.len(), LEGEND.len() + 1 + DOTS_MAX, "{at} state {i}");
        check(&format!("{at} state {i}"), canvas, &spans, 6.0);
        let lit = out.iter().filter(|d| matches!(d, Draw::Rect { w, colour, .. } if *w == DOT && colour[3] == 1.0));
        assert_eq!(lit.count(), 1, "{at} state {i}: which one is on screen");
        // The tag stands whole on the photo, and says what the state is.
        let tag = out.iter().find_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if tags.iter().any(|t| t.0 == tex) => Some((x, y, w, h, tex)),
            _ => None,
        });
        let (x, y, w, h, tex) = tag.expect("no tag");
        assert_eq!(tex, tags[usize::from(i % 2 == 0)].0, "{at} state {i}");
        assert!(x >= canvas.w / 2.0 && x + w <= canvas.w && y > PLATE_H && y + h < canvas.h - PLATE_H);
        p.right();
    }

    // A thousand shots squeeze the count against its neighbour, but never onto it.
    for (total, least) in [(200, 6.0), (1000, 4.0)] {
        let mut faces = Faces::default();
        let shots = (0..total).map(|_| ShotEntry { stamp: String::new(), path: "".into() }).collect();
        let mut v = ShotViewer::new(shots);
        v.index = total - 1;
        v.set_hint_faces(SHOT_HINTS.iter().map(|(k, l)| faces.bake(l, album_legend_face(k, l, false))).collect());
        let mut look = |v: &mut ShotViewer, screen: &str| {
            v.set_count_face(Some(faces.bake("count", word_face(&v.count_text()))));
            let mut out = Vec::new();
            v.draw(canvas, None, gauge, None, clock, &mut out);
            // The zoomed view's little map is a rectangle in another: they overlap on purpose.
            let mut spans = faces.plate(canvas, &out);
            spans.dedup_by(|b, a| b.0 >= a.0 && b.1 <= a.1);
            assert_eq!(spans.len(), v.legend().len() + 1, "{at} {screen}");
            check(&format!("{at} {total} {screen}"), canvas, &spans, least);
        };
        look(&mut v, "shots");
        v.toggle_selecting();
        v.tick_selected();
        look(&mut v, "picking shots");
        v.toggle_selecting();
        v.open();
        look(&mut v, "a shot");
        v.set_face(Some((TexId::from_raw(9000), 720, 480)));
        v.zoom_in(canvas);
        look(&mut v, "a zoomed shot");
    }

    let mut faces = Faces::default();
    let mut g = Guide::new(vec!["one line".into()], None, canvas);
    let hints = GUIDE_HINTS.iter().chain([&GUIDE_HELP_HINT]);
    g.set_hint_faces(hints.map(|(k, l)| faces.bake(l, album_legend_face(k, l, *k == "MENU"))).collect());
    // Y Close on the left and MENU Help on the right; then B Back alone, on the left.
    for (screen, legends) in [("guide", vec![(1, true), (2, false)]), ("guide help", vec![(3, true)])] {
        let mut out = Vec::new();
        g.draw(canvas, gauge, None, clock, &mut out);
        let spans = faces.plate(canvas, &out);
        assert_eq!(spans.len(), legends.len(), "{at} {screen}");
        let drawn: Vec<_> = out
            .iter()
            .filter_map(|d| match *d {
                Draw::Tex { x, tex, .. } => {
                    (1..=3).find(|&i| TexId::from_raw(i) == tex).map(|i| (i, x < canvas.w / 2.0))
                }
                _ => None,
            })
            .collect();
        assert_eq!(drawn, legends, "{at} {screen}: the wrong legend, or on the wrong side");
        check(&format!("{at} {screen}"), canvas, &spans, 6.0);
        g.toggle_help();
    }

    let kb = keyboard_faces(&Keyboard::new(Layout::General, "Name", None, ""), canvas, false);
    faces.bake("keyboard help", kb.help_back);
}

/// Pixel mode and the language are global: this test runs again in a process of its own.
#[test]
fn no_old_key_and_no_overlap_on_the_album_screens() {
    const ALONE: &str = "SLOT_ALBUM_LEGENDS_ALONE";
    let name = "no_old_key_and_no_overlap_on_the_album_screens";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--test-threads=1", "--nocapture"])
            .env(ALONE, "1")
            // SLOT_LANG pins English over set_lang: French is measured too.
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    let check = check_face(TICK_SCALE);
    assert!(!white_key(check.w, check.h, &check.rgba), "a ticked shot wears an old white key");
    for pixel in [true, false] {
        slot_ui::text::set_pixel(pixel);
        for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
            slot_ui::i18n::set_lang(lang);
            for w in [640, 720] {
                measure(&format!("pixel {pixel} {lang:?} {w}"), Canvas::of((w, 480)));
            }
        }
    }
}

/// The measure sees the old key: a filled light square and its dark letter, 10 px tall.
#[test]
fn the_measure_sees_an_old_key() {
    let mut rgba = [0xf6, 0xf4, 0xef, 0xff].repeat(20 * 20);
    for (x, y) in (5..15).flat_map(|y| (6..14).map(move |x| (x, y))) {
        rgba[(y * 20 + x) * 4..][..3].fill(0x1a);
    }
    assert!(white_key(20, 20, &rgba));
}
