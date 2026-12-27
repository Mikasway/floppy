//! A name longer than its row in the normal style: it ends after a whole letter with three dots,
//! clear of the value beside it, as it does in pixel mode (`pixel_rows.rs`). Read on the picture,
//! in two lists and at both widths. `SCRATCH_PNG_DIR` keeps the pictures, pixel mode's too.

#[allow(dead_code)]
#[path = "support/raster.rs"]
mod raster;

use raster::{write_png, Raster};
use slot_ui::text::set_pixel;
use slot_ui::{
    check_box_face, quick_list_label_cuts, quick_list_label_face, quick_name_cuts, quick_name_face,
    quick_pointer_face, quick_value_face, Canvas, CheckLine, CheckList, Draw, NetLine, NetworkList,
    TexId, UndoFace, MENU_PAD, OUT_W,
};

type Face = (TexId, u32, u32);

/// Letters of one width, one long word, and names that part between words.
const NAMES: [&str; 5] = [
    "HHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHH",
    "H HH HHH HHHH HHHHH HHHHHH HHHHHHH HHHHHHHH",
    "Les jeux de mon enfance a finir cet hiver",
    "Jeux de role et d'aventure des annees quatre-vingt-dix sur cartouche",
    "Catrap",
];

fn up(r: &mut Raster, f: UndoFace) -> Face {
    (r.tex(f.w, f.h, f.rgba), f.w, f.h)
}

fn pair(r: &mut Raster, face: impl Fn(bool) -> UndoFace) -> [Face; 2] {
    [false, true].map(|lit| up(r, face(lit)))
}

/// One list drawn: its picture's name, the picture, and each row's name and value.
struct Shot {
    what: String,
    px: Vec<u8>,
    out: Vec<Draw>,
    rows: Vec<([Face; 2], [Face; 2])>,
}

fn collections(canvas: Canvas) -> Shot {
    let mut r = Raster::new();
    let boxes = [false, true].map(|on| pair(&mut r, |lit| check_box_face(on, lit)));
    let pointer = Some(up(&mut r, quick_pointer_face()));
    let rows: Vec<_> = NAMES
        .iter()
        .map(|n| (pair(&mut r, |lit| quick_name_face(n, lit)), pair(&mut r, |lit| quick_name_face("12", lit))))
        .collect();
    let lines: Vec<_> = NAMES
        .iter()
        .zip(&rows)
        .map(|(n, row)| CheckLine { label: row.0, cuts: quick_name_cuts(n), count: Some(row.1), on: Some(true) })
        .collect();
    let mut out = Vec::new();
    CheckList { lines: &lines, boxes, selected: 1, pointer, ground: None, canvas }.draw(&mut out);
    r.draw(&out);
    Shot { what: "collections".into(), px: r.rgba8(), out, rows }
}

fn cheats(canvas: Canvas) -> Shot {
    let mut r = Raster::new();
    let pointer = Some(up(&mut r, quick_pointer_face()));
    let rows: Vec<_> = NAMES
        .iter()
        .map(|n| (pair(&mut r, |lit| quick_list_label_face(n, lit)), pair(&mut r, |lit| quick_value_face("Off", lit))))
        .collect();
    let lines: Vec<_> = NAMES
        .iter()
        .zip(&rows)
        .map(|(n, row)| NetLine { label: row.0, cuts: quick_list_label_cuts(n), value: Some(row.1), lock: false, bars: None })
        .collect();
    let mut out = Vec::new();
    NetworkList { lines: &lines, icons: None, selected: 1, message: None, pointer, ground: None, canvas }
        .draw_with_scrolling_label(&mut out, 0);
    r.draw(&out);
    Shot { what: "cheats".into(), px: r.rgba8(), out, rows }
}

fn place(out: &[Draw], pair: [Face; 2]) -> (f32, f32, f32) {
    out.iter()
        .find_map(|d| match *d {
            Draw::Part { x, y, h, tex, .. } | Draw::Tex { x, y, h, tex, .. } if pair.iter().any(|f| f.0 == tex) => Some((x, y, h)),
            _ => None,
        })
        .expect("drawn")
}

/// The runs of inked columns between `x0` and `x1`: first column, columns, first row, rows.
fn runs(px: &[u8], x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<[usize; 4]> {
    let at = |x: usize, y: usize| px[(y * OUT_W as usize + x) * 4] as i32;
    let ground = at(x0, y0);
    let mut runs: Vec<[usize; 4]> = Vec::new();
    let mut open = false;
    for x in x0..x1 {
        let ink: Vec<usize> = (y0..y1).filter(|&y| (at(x, y) - ground).abs() > 40).collect();
        let (Some(&top), Some(&low)) = (ink.first(), ink.last()) else {
            open = false;
            continue;
        };
        if !open {
            runs.push([x, 0, top, low]);
        }
        open = true;
        let run = runs.last_mut().unwrap();
        *run = [run[0], x + 1 - run[0], run[2].min(top), run[3].max(low)];
    }
    runs.into_iter().map(|[x, w, top, low]| [x, w, top, low + 1 - top]).collect()
}

fn faults(shot: &Shot) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, row) in NAMES.iter().zip(&shot.rows) {
        let (x, y, h) = place(&shot.out, row.0);
        let value = place(&shot.out, row.1).0 + MENU_PAD as f32;
        let ink = runs(&shot.px, x.max(0.0) as usize, value as usize, y as usize, (y + h) as usize);
        let mut say = |s: String| bad.push(format!("{}, {name}: {s}", shot.what));
        let dots = &ink[ink.len().saturating_sub(3)..];
        let dotted = dots.iter().all(|d| d[1] <= 5 && d[3] <= 5 && d[2] == dots[0][2]);
        if *name == "Catrap" {
            if dotted {
                say("a short name has dots".into());
            }
            continue;
        }
        if !dotted {
            say(format!("no three dots at its end: {dots:?}"));
            continue;
        }
        let end = dots[2][0] + dots[2][1];
        if value - (end as f32) < 23.0 {
            say(format!("the dots end at {end}, the value starts at {value}"));
        }
        let (letters, first) = (&ink[..ink.len() - 3], ink[0][1]);
        if name.starts_with('H') && letters.iter().any(|l| l[1].abs_diff(first) > 1) {
            say(format!("a letter is cut: {letters:?}"));
        }
    }
    bad
}

#[test]
fn a_long_name_in_the_normal_style_ends_with_three_dots() {
    std::env::remove_var("SLOT_LANG");
    let mut bad = Vec::new();
    for pixel in [false, true] {
        set_pixel(pixel);
        for w in [640.0, 720.0] {
            let canvas = Canvas { w, h: 480.0 };
            for shot in [collections(canvas), cheats(canvas)] {
                let style = if pixel { "pixel" } else { "normal" };
                write_png(&shot.px, &format!("{}-{style}-{w}", shot.what));
                if !pixel {
                    bad.extend(faults(&shot).into_iter().map(|b| format!("{w}: {b}")));
                }
            }
        }
    }
    set_pixel(false);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
