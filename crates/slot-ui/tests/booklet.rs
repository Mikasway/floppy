//! A page of the booklet on screen: whole, enlarged, moved, and what is asked of the reader.

use slot_gfx::{Canvas, Draw, TexId};
use slot_ui::{booklet_room, Booklet, PageFace, BOOKLET_SIDE, BOOKLET_ZOOM_MAX};

const CANVAS: Canvas = Canvas { w: 720.0, h: 480.0 };

fn with_page(b: &mut Booklet, w: u32, h: u32) {
    b.set_face(PageFace::Picture((TexId::from_raw(1), w, h)));
}

/// A tall page, enlarged `zoom` times.
fn tall(zoom: u32) -> Booklet {
    let mut b = Booklet::new(3, 0);
    with_page(&mut b, 600, 900);
    for _ in 1..zoom {
        b.zoom_by(1, CANVAS);
    }
    assert_eq!(b.zoom(), zoom);
    b
}

fn part(b: &Booklet) -> [f32; 4] {
    b.shown(CANVAS).unwrap().1
}

fn rects(b: &Booklet) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    b.draw(CANVAS, None, &mut out);
    let rect = |d: &Draw| match *d {
        Draw::Rect { x, y, w, h, .. } if w < 10.0 => Some([x, y, w, h]),
        _ => None,
    };
    out.iter().filter_map(rect).collect()
}

#[test]
fn a_whole_page_is_whole_and_in_the_middle_of_its_room() {
    let b = tall(1);
    let ([x, y, w, h], uv) = b.shown(CANVAS).unwrap();
    let [left, top, room_w, room_h] = booklet_room(CANVAS);
    assert_eq!(uv, [0.0, 0.0, 1.0, 1.0]);
    assert!((h - room_h).abs() < 0.01 && y == top);
    assert!((x + w / 2.0 - (left + room_w / 2.0)).abs() <= 1.0);
    assert!((h / w - 1.5).abs() < 0.001);
    assert!(rects(&b).is_empty(), "a bar beside a whole page");
}

#[test]
fn an_enlarged_page_stops_at_its_edges_and_comes_back_at_once() {
    for (dx, dy) in [(1, 0), (0, 1)] {
        let axis = dy as usize;
        let mut b = tall(BOOKLET_ZOOM_MAX);
        for to in [1, -1] {
            for _ in 0..200 {
                b.pan(dx * to, dy * to, CANVAS);
            }
            let end = part(&b);
            let edge = if to > 0 { 1.0 - end[axis + 2] } else { 0.0 };
            assert!((end[axis] - edge).abs() < 0.001, "{end:?}");
            b.pan(-dx * to, -dy * to, CANVAS);
            assert!((part(&b)[axis] - end[axis]).abs() > 0.01, "one press did nothing");
            assert_eq!(part(&b)[1 - axis], end[1 - axis], "it moved the other way too");
        }
    }
}

#[test]
fn a_page_grows_from_what_is_on_screen() {
    // From the middle of a whole page.
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.001, "{a} is not {b}");
    let uv = part(&tall(3));
    near(uv[1] + uv[3] / 2.0, 0.5);
    near(uv[0] + uv[2] / 2.0, 0.5);
    // From its top once turned to: the top is what was seen.
    let mut b = tall(2);
    b.turn(1);
    assert_eq!((b.page(), b.zoom(), b.face()), (1, 2, PageFace::Coming));
    with_page(&mut b, 600, 900);
    let before = part(&b);
    assert_eq!(before[1], 0.0, "read from its top");
    b.zoom_by(1, CANVAS);
    let after = part(&b);
    near(after[1] + after[3] / 2.0, before[1] + before[3] / 2.0);
    // From the middle of a whole one, though it was turned to.
    let mut b = tall(1);
    b.turn(1);
    with_page(&mut b, 600, 900);
    b.zoom_by(1, CANVAS);
    near(part(&b)[1] + part(&b)[3] / 2.0, 0.5);
}

#[test]
fn a_turn_past_either_end_leaves_the_page_as_it_is() {
    let mut b = tall(3);
    let before = part(&b);
    b.turn(-1);
    assert_eq!((b.page(), part(&b)), (0, before));
    b.turn(2);
    with_page(&mut b, 600, 900);
    let last = part(&b);
    b.turn(1);
    assert_eq!((b.page(), part(&b)), (2, last));
}

#[test]
fn the_picture_asked_for_grows_with_the_page_up_to_the_most_kept() {
    let [_, _, w, h] = booklet_room(CANVAS);
    assert_eq!(tall(1).wants(CANVAS).room, (w as u32, h as u32));
    assert_eq!(tall(2).wants(CANVAS).room, (2 * w as u32, (2.0 * h) as u32));
    let (w, h) = tall(4).wants(CANVAS).room;
    assert_eq!(w, BOOKLET_SIDE);
    assert!(h < BOOKLET_SIDE);
}

/// A hair smaller than its room, a page is drawn point for point: stretched, its letters blur.
#[test]
fn a_page_that_nearly_fills_its_room_is_not_stretched() {
    let room = booklet_room(CANVAS)[3];
    for (less, exact) in [(2.0, true), (20.0, false)] {
        let mut b = Booklet::new(1, 0);
        with_page(&mut b, 200, (room - less) as u32);
        let [_, _, w, _] = b.shown(CANVAS).unwrap().0;
        assert_eq!(w == 200.0, exact, "{less} less than the room: {w} wide");
    }
}

#[test]
fn the_bar_goes_from_one_end_of_its_track_to_the_other() {
    let mut b = tall(3);
    b.pan(0, -1, CANVAS);
    for (by, down) in [(-1, false), (1, true)] {
        for _ in 0..200 {
            b.pan(0, by, CANVAS);
        }
        let [track, thumb] = rects(&b)[..] else { panic!("no bar") };
        assert!(thumb[3] < track[3]);
        let gap = match down {
            false => thumb[1] - track[1],
            true => track[1] + track[3] - thumb[1] - thumb[3],
        };
        assert!(gap.abs() < 0.01, "{gap} from the end");
    }
}
