//! The title of a PC game without a picture, in pixel mode: a setting of the whole process.

use slot_store::{Cart, Platform};
use slot_ui::{cart_face, case_inside, CartFace, CASE_WELL};

fn cart(stem: &str) -> Cart {
    Cart {
        platform: Platform::Port,
        stem: stem.into(),
        rom: format!("Games/PORTS/{stem}.port").into(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// Which pixels of the box are letters, row by row.
fn letters(face: &CartFace, (x, y, w, h): (u32, u32, u32, u32), ground: [u8; 3]) -> Vec<Vec<bool>> {
    let at = |x: u32, y: u32| &face.rgba[((y * face.w + x) * 4) as usize..][..3];
    let far = |px: &[u8]| px.iter().zip(ground).map(|(a, b)| a.abs_diff(b) as u32).sum::<u32>() > 150;
    (y..y + h).map(|y| (x..x + w).map(|x| far(at(x, y))).collect()).collect()
}

/// How tall each line of letters is.
fn lines(rows: &[Vec<bool>]) -> Vec<usize> {
    rows.split(|r| !r.contains(&true)).map(<[_]>::len).filter(|n| *n > 0).collect()
}

const GOING: &str = "VERY LONG PORT TITLE THAT KEEPS GOING";

#[test]
fn a_pixel_title_keeps_its_letters_whole_and_its_start() {
    slot_ui::text::set_pixel(true);
    let well = |stem: &str| {
        let ground = slot_ui::label_colour(&slot_ui::label_text(&cart(stem)));
        letters(&cart_face(&cart(stem)), CASE_WELL, ground)
    };
    // Six lines are all the case takes: the first five of a longer title are those of one that fits.
    let (fits, longer) = (well(&[GOING; 3].join(" ")), well(&[GOING; 5].join(" ")));
    assert_eq!(lines(&fits).len(), 6);
    assert_eq!(lines(&longer).len(), 6);
    let last = longer.iter().rposition(|r| r.contains(&true)).unwrap() - 10;
    assert_eq!(fits[..last], longer[..last], "the title lost its start");

    // The CD's own room, over its hole, in the case's texture.
    let stem = "HIKE THE MILE HIGH HILL WITH THE HEIFER";
    let shut = cart_face(&cart(stem));
    let inside = case_inside(&cart(stem), &shut, None);
    let ground = slot_ui::label_colour(&slot_ui::label_text(&cart(stem)));
    let rows = letters(&inside, (42, slot_ui::CASE_H + 2 + 8, 96, 68), ground);
    let tall = lines(&rows);
    assert_eq!(tall, [10, 10, 10], "a line of the CD's title is cut");
}
