//! A shelf shown as a grid: where its buttons go, what its cells show and what is made ready.

mod common;

use common::{app_booting_at, connect, through, tmp_root_with_carts, write_gb_cart, CLOCK_IS_SET};
use slot::app::App;
use slot::romm::GIFTS;
use slot_input::Btn;
use slot_store::{write_slot_state, Language, Platform, Recent, ShelfView, ShellChoice, ShellFinish, Outline, SlotState};
use slot_ui::{Draw, TexId};
use tempfile::TempDir;

const HEART: usize = 900;
const CHECK: usize = 901;
const TITLE: usize = 902;

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("Game {i:02}")).collect()
}

fn grid_with(n: usize, state: SlotState, also: impl Fn(&TempDir)) -> (TempDir, App) {
    shelf_as(ShelfView::Grid, n, state, also)
}

fn shelf_as(view: ShelfView, n: usize, state: SlotState, also: impl Fn(&TempDir)) -> (TempDir, App) {
    let names = names(n);
    let d = tmp_root_with_carts(&names.iter().map(String::as_str).collect::<Vec<_>>());
    also(&d);
    let mut state = SlotState { clock_set: true, language: Language::English, language_picked: true, ..state };
    state.shelf_views.set("gba", view);
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    connect(&mut a);
    a.set_heart_face(TexId::from_raw(HEART), 22, 22);
    a.set_check_face(TexId::from_raw(CHECK), 44, 44);
    go_to_gba(&mut a);
    assert_eq!(a.shelf_view(), view);
    (d, a)
}

fn plain_shell() -> ShellChoice {
    ShellChoice { outline: Outline::Auto, colour: [200, 40, 40], finish: ShellFinish::Solid }
}

fn grid(n: usize) -> (TempDir, App) {
    grid_with(n, SlotState::default(), |_| {})
}

fn go_to_gba(a: &mut App) {
    for _ in 0..12 {
        if a.shelf_key() != "gba" {
            through(a, Btn::R1);
        }
    }
    assert_eq!(a.shelf_key(), "gba");
}

fn at(a: &App) -> usize {
    a.selected_stem().unwrap()[5..].parse().unwrap()
}

fn select(a: &mut App, to: usize) {
    while at(a) != to {
        through(a, Btn::Right);
    }
}

fn drawn(a: &App) -> Vec<Draw> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out
}

fn places(out: &[Draw], raw: usize) -> Vec<[f32; 4]> {
    let of = |d: &Draw| match *d {
        Draw::Tex { x, y, w, h, tex, .. } if tex == TexId::from_raw(raw) => Some([x, y, w, h]),
        _ => None,
    };
    out.iter().filter_map(of).collect()
}

/// Every game asked for gets a face of its own: 1000 and its place.
fn face_all(a: &mut App) {
    for w in a.face_wants() {
        a.set_cart_face(w.shelf, w.index, TexId::from_raw(1000 * (w.shelf + 1) + w.index));
    }
}

fn shelf_at(a: &App) -> usize {
    a.face_wants().iter().find(|w| w.on_screen).expect("a face already there").shelf
}

/// Up and down keep to the column, end with the last game where the last row is short, and go
/// nowhere on a single row.
#[test]
fn up_and_down_keep_the_column_whatever_the_number_of_games() {
    for (n, moves) in [
        (3, &[(0, Btn::Down, 0), (2, Btn::Down, 2), (1, Btn::Up, 1)][..]),
        (5, &[(0, Btn::Down, 4), (4, Btn::Down, 0), (1, Btn::Down, 4), (0, Btn::Up, 4), (3, Btn::Up, 4), (4, Btn::Up, 0)]),
        (
            13,
            &[
                (1, Btn::Down, 5),
                (5, Btn::Up, 1),
                (8, Btn::Down, 12),
                (10, Btn::Down, 12),
                (12, Btn::Down, 0),
                (12, Btn::Up, 8),
                (0, Btn::Up, 12),
                (2, Btn::Up, 12),
            ],
        ),
        (8, &[(6, Btn::Down, 2), (2, Btn::Up, 6)]),
    ] {
        for (from, btn, to) in moves {
            let (_d, mut a) = grid(n);
            select(&mut a, *from);
            through(&mut a, *btn);
            assert_eq!(at(&a), *to, "{btn:?} from {from} of {n}");
        }
    }
}

#[test]
fn a_cell_wears_the_heart_and_the_check_of_its_game() {
    let marked = |i: usize| Recent { platform: Platform::Gba, stem: names(13)[i].clone() };
    let state = SlotState { favorites: vec![marked(1), marked(12)], finished: vec![marked(2)], ..SlotState::default() };
    let (_d, mut a) = grid_with(13, state, |_| {});
    face_all(&mut a);
    let gba = 1000 * (shelf_of_gba(&a) + 1);
    let out = drawn(&a);
    for (mark, game) in [(HEART, 1), (CHECK, 2)] {
        let (marks, cart) = (places(&out, mark), places(&out, gba + game)[0]);
        assert_eq!(marks.len(), 1, "mark {mark}");
        let [x, y, w, h] = marks[0];
        let centre = [x + w / 2.0, y + h / 2.0];
        let [cx, cy, cw, ch] = cart;
        let corner = if mark == HEART { cx } else { cx + cw };
        assert!((centre[0] - corner).abs() < 12.0, "{mark}: {centre:?} beside {cart:?}");
        assert!(centre[1] > cy - 8.0 && centre[1] < cy + ch / 2.0, "{mark}: {centre:?} beside {cart:?}");
        assert!(w < cw / 3.0 && h < ch / 2.0, "{mark}: {w} x {h} covers {cart:?}");
    }
    // Y does something the player sees.
    through(&mut a, Btn::Y);
    assert_eq!(places(&drawn(&a), HEART).len(), 2);
}

fn shelf_of_gba(a: &App) -> usize {
    (0..20).find(|s| a.face_cart(*s, 12).is_some_and(|c| c.platform == Platform::Gba)).unwrap()
}

/// On the row and in the grid: the old picture stays until the new one lands, then is given back.
#[test]
fn a_new_shell_keeps_the_old_picture_until_the_new_one_lands() {
    for view in [ShelfView::Carts, ShelfView::Grid] {
        let (_d, mut a) = shelf_as(view, 3, SlotState::default(), |_| {});
        let shelf = shelf_at(&a);
        let (old, new) = (TexId::from_raw(50), TexId::from_raw(51));
        let cart = a.face_wants()[0];
        let game = a.face_cart(shelf, cart.index).unwrap().clone();
        a.set_cart_face(shelf, cart.index, old);
        let wanted = |a: &App| a.face_wants().iter().any(|w| (w.shelf, w.index) == (shelf, cart.index));
        assert!(!wanted(&a));
        a.set_cart_shell(game.platform, &game.stem, Some(plain_shell()));
        assert!(wanted(&a), "the new shell is not asked for");
        assert!(!a.shed_faces().contains(&old), "the picture on screen was given back");
        assert_eq!(places(&drawn(&a), 50).len(), 1, "{view:?}: no picture while the new one is drawn");
        assert_eq!(a.set_cart_face(shelf, cart.index, new), Some(old), "the old picture is never freed");
        assert!(!wanted(&a), "drawn again for nothing");
        assert_eq!((places(&drawn(&a), 50).len(), places(&drawn(&a), 51).len()), (0, 1));
    }
}

#[test]
fn an_old_picture_that_leaves_the_screen_is_freed_like_any_other() {
    let (_d, mut a) = grid(60);
    let shelf = shelf_at(&a);
    let old = TexId::from_raw(50);
    a.set_cart_face(shelf, 0, old);
    a.set_cart_shell(Platform::Gba, "Game 00", Some(plain_shell()));
    select(&mut a, 30);
    assert!(a.shed_faces().contains(&old));
}

fn all_gifts(d: &TempDir) {
    let gifts: String = names(30).iter().map(|n| format!("GBA/{n}\n")).collect();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join(GIFTS), gifts).unwrap();
}

#[test]
fn every_gift_of_the_page_is_wrapped_and_none_shows_before_its_box() {
    let (_d, mut a) = grid_with(30, SlotState::default(), all_gifts);
    face_all(&mut a);
    let gba = 1000 * (shelf_of_gba(&a) + 1);
    let shown = |a: &App| (0..12).filter(|i| !places(&drawn(a), gba + i).is_empty()).count();
    assert_eq!(shown(&a), 0, "a gift is seen before it is unwrapped");
    let wants: Vec<usize> = a.gift_wants().into_iter().map(|(i, _)| i).collect();
    assert_eq!(wants[..12], (0..12).collect::<Vec<_>>()[..], "the page first");
    for i in 0..12 {
        a.set_gift_box(i, TexId::from_raw(700));
    }
    assert_eq!(places(&drawn(&a), 700).len(), 12);
}

#[test]
fn a_refusal_shakes_the_grid() {
    let (_d, mut a) = grid(13);
    face_all(&mut a);
    let gba = 1000 * (shelf_of_gba(&a) + 1);
    let x = |a: &App| places(&drawn(a), gba)[0][0];
    let still = x(&a);
    a.refuse();
    assert_ne!(x(&a), still, "nothing said no");
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(x(&a), still);
}

#[test]
fn the_pages_beside_and_the_page_of_the_next_shelf_are_made_ready() {
    let (_d, mut a) = grid(60);
    select(&mut a, 11);
    let gba = shelf_at(&a);
    let asked = |a: &App| a.face_wants().iter().filter(|w| w.shelf == gba).map(|w| w.index).collect::<Vec<_>>();
    let wants = asked(&a);
    assert_eq!(wants[..12], (0..12).collect::<Vec<_>>()[..], "the page first");
    for i in (12..24).chain(48..60) {
        assert!(wants.contains(&i), "{i} is one press away and not asked for");
    }
    // All that is asked for is kept, or it would be drawn again at each frame.
    for from in [0, 11, 12, 59] {
        select(&mut a, from);
        a.shed_faces();
        face_all(&mut a);
        assert!(a.shed_faces().is_empty() && a.face_wants().is_empty(), "from {from}");
    }
    select(&mut a, 11);
    // What was made ready is kept, and shown by the press that turns the page.
    face_all(&mut a);
    a.shed_faces();
    through(&mut a, Btn::Right);
    a.shed_faces();
    assert!(a.face_wants().iter().all(|w| !w.on_screen), "the next page came in bare");

    let (_d, mut a) = grid_with(13, SlotState::default(), |d| write_gb_cart(d, "Tetris", "TETRIS"));
    let gba = shelf_at(&a);
    for btn in [Btn::R1, Btn::L1] {
        through(&mut a, btn);
        if a.shelf_key() == "gb" {
            break;
        }
        go_to_gba(&mut a);
    }
    assert_eq!(a.shelf_key(), "gb");
    let near: Vec<usize> = a.face_wants().iter().filter(|w| w.shelf == gba).map(|w| w.index).collect();
    assert!((0..12).all(|i| near.contains(&i)), "the page of the shelf beside: {near:?}");
}

/// The shelf's name is over the grid, not in the title's place: the title does not wait for it.
#[test]
fn the_title_is_there_at_once() {
    let (_d, mut a) = grid_with(13, SlotState { show_titles: true, ..SlotState::default() }, |_| {});
    through(&mut a, Btn::R1);
    through(&mut a, Btn::L1);
    a.set_shelf_title_face(TexId::from_raw(TITLE), 100, 20);
    a.set_shelf_platform_face(TexId::from_raw(903), 100, 20);
    a.update(1.0 / 60.0);
    let alpha = drawn(&a).iter().find_map(|d| match *d {
        Draw::Tex { tex, alpha, .. } | Draw::Part { tex, alpha, .. } if tex == TexId::from_raw(TITLE) => Some(alpha),
        _ => None,
    });
    assert_eq!(alpha, Some(1.0));
}

#[test]
fn the_studio_does_not_keep_a_picture_about_to_be_replaced() {
    let (_d, mut a) = grid(3);
    let cart = a.face_wants()[0];
    let old = TexId::from_raw(50);
    a.set_cart_face(cart.shelf, cart.index, old);
    a.set_cart_shell(Platform::Gba, "Game 00", Some(plain_shell()));
    a.apply(slot_input::Action::SelectTap);
    assert!(a.studio().is_some());
    assert_eq!(a.set_cart_face(cart.shelf, cart.index, TexId::from_raw(51)), Some(old));
    a.update(1.0 / 60.0);
    assert!(places(&drawn(&a), 50).is_empty(), "a picture given back is still drawn");
}
