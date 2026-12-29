//! What the ticket is for: reading the address and the PIN, and scanning the code.
//! One test: the pixel style is a setting of the whole process.

use qrcode::{EcLevel, QrCode, Version};
use slot_ui::{receipt_blank, receipt_face, text, ReceiptText, UndoFace};

const MODULES: usize = 29;
const QUIET: usize = 4;

fn modules() -> Vec<Vec<bool>> {
    let url = b"http://192.168.100.200:2003/?pin=4821";
    let code = QrCode::with_version(url, Version::Normal(3), EcLevel::M).unwrap();
    code.to_colors()
        .chunks(MODULES)
        .map(|r| r.iter().map(|c| *c == qrcode::Color::Dark).collect())
        .collect()
}

fn light(f: &UndoFace, x: usize, y: usize) -> f32 {
    let px = &f.rgba[(y * f.w as usize + x) * 4..][..3];
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    0.2126 * lin(px[0]) + 0.7152 * lin(px[1]) + 0.0722 * lin(px[2])
}

/// Contrast of a pixel with white paper in the same place, as WCAG counts it.
fn contrast(f: &UndoFace, x: usize, y: usize, paper: f32) -> f32 {
    (paper + 0.05) / (light(f, x, y) + 0.05)
}

/// How many pixels between `rows` are full ink, and how many are neither ink nor paper.
fn ink_and_smudge(f: &UndoFace, rows: std::ops::Range<usize>) -> (usize, usize) {
    let (mut ink, mut smudge) = (0, 0);
    for y in rows {
        let paper = light(f, 6, y);
        for x in 10..f.w as usize - 10 {
            match contrast(f, x, y, paper) {
                c if c >= 9.0 => ink += 1,
                c if c >= 1.4 => smudge += 1,
                _ => {}
            }
        }
    }
    (ink, smudge)
}

/// The height of each run of rows with ink.
fn line_heights(f: &UndoFace, rows: std::ops::Range<usize>) -> Vec<usize> {
    let inked: Vec<bool> = rows
        .map(|y| (10..216).any(|x| contrast(f, x, y, light(f, 6, y)) > 4.0))
        .collect();
    let runs = inked.split(|on| !on).map(<[bool]>::len);
    runs.filter(|h| *h > 0).collect()
}

fn first_ink_row(f: &UndoFace) -> usize {
    (10..f.h as usize)
        .find(|&y| (10..216).any(|x| contrast(f, x, y, light(f, 6, y)) > 4.0))
        .unwrap()
}

fn code_is_exact(f: &UndoFace, modules: &[Vec<bool>]) {
    let top = first_ink_row(f);
    let side = (0..f.w as usize)
        .filter(|&x| contrast(f, x, top, light(f, 6, top)) > 4.0)
        .fold((usize::MAX, 0), |(a, b), x| (a.min(x), b.max(x)));
    let size = (side.1 + 1 - side.0) / MODULES;
    let blank = |y: &usize| (10..216).all(|x| contrast(f, x, *y, light(f, 6, *y)) < 1.4);
    let below = (top + MODULES * size..f.h as usize)
        .take_while(blank)
        .count();
    let quiet = side.0.min(f.w as usize - 1 - side.1);
    assert!(
        [quiet, top, below].iter().all(|px| *px >= QUIET * size),
        "blank round the code: {quiet} px beside, {top} above, {below} below, a module is {size}"
    );
    for (r, row) in modules.iter().enumerate() {
        for (c, dark) in row.iter().enumerate() {
            for (dy, dx) in (0..size).flat_map(|dy| (0..size).map(move |dx| (dy, dx))) {
                let (x, y) = (side.0 + c * size + dx, top + r * size + dy);
                let seen = contrast(f, x, y, light(f, 6, y));
                let ok = if *dark { seen >= 9.0 } else { seen < 1.4 };
                assert!(ok, "module {c},{r} at {x},{y}: {seen}");
            }
        }
    }
}

#[test]
fn the_ticket_reads_and_scans_in_both_styles() {
    let modules = modules();
    let mut wrong = Vec::new();
    for pixel in [true, false] {
        text::set_pixel(pixel);
        // The pixel font has no grey; a drawn letter only on its edges.
        let most = if pixel { 0.0 } else { 1.0 };
        for (host, ip) in [
            (Some("RG35XXPLUS.LOCAL:2003"), "192.168.100.200:2003"),
            (
                Some("ANBERNIC-RG35XXPLUS.LOCAL:2003"),
                "192.168.100.200:2003",
            ),
            (Some("RG35XXPLUS.LOCAL"), "192.168.1.42"),
            (Some("FLOPPY.LOCAL"), "192.168.1.42"),
            (None, "192.168.1.42"),
        ] {
            let f = receipt_face(
                &modules,
                &ReceiptText {
                    host: host.map(str::to_string),
                    ip: ip.to_string(),
                    pin: "4821".to_string(),
                },
            );
            let (ink, smudge) = ink_and_smudge(&f, 250..362);
            if ink == 0 || smudge as f32 > most * ink as f32 {
                wrong.push(format!("pixel {pixel}, {ip}: {ink} ink, {smudge} smudged"));
            }
            for (x, y) in (0..10)
                .chain(216..226)
                .flat_map(|x| (8..417).map(move |y| (x, y)))
            {
                let paper = light(&f, 113, 20) * 0.7;
                assert!(
                    light(&f, x, y) > paper,
                    "{host:?}: ink in the margin at {x},{y}"
                );
            }
            // Under the instruction, the address and the PIN stand at least sixteen pixels tall in the pixel font.
            if pixel {
                let short = line_heights(&f, 205..364)
                    .iter()
                    .skip(1)
                    .filter(|h| **h < 16)
                    .count();
                if short > 0 {
                    wrong.push(format!("{host:?}, {ip}: {short} small lines"));
                }
            }
            if std::panic::catch_unwind(|| code_is_exact(&f, &modules)).is_err() {
                wrong.push(format!("pixel {pixel}, {ip}: the code"));
            }
        }
        let (ink, smudge) = ink_and_smudge(&receipt_blank(&["NO WI-FI"]), 10..362);
        if ink == 0 || smudge as f32 > most * ink as f32 {
            wrong.push(format!("pixel {pixel}, blank: {ink} ink, {smudge} smudged"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
