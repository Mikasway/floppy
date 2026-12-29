//! The booklet: a folder of pictures beside the game's guide, read over the paused game or from
//! the shelf, for every console.

mod common;

use std::path::Path;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::booklet::BookletSync;
use slot::search_faces::Pictures;
use slot_input::{Action, Btn};
use slot_store::{read_booklet_spot, write_slot_state, KidMode, Platform, SlotState};
use slot_ui::{menu_detail_face, Draw, PageFace, QuickRow, TexId, UndoFace, BOOKLET_ZOOM_MAX};

const EMERALD: &str = "Guides/GBA/Emerald";

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// Files of that name are enough here: the pages are read by the screen, not by the app.
fn put_pages(root: &Path, dir: &str, count: usize) {
    std::fs::create_dir_all(root.join(dir)).unwrap();
    for n in 1..=count {
        std::fs::write(root.join(dir).join(format!("{n}.png")), b"x").unwrap();
    }
}

fn playing(pages: usize) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    if pages > 0 {
        put_pages(d.path(), EMERALD, pages);
    }
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    common::reach(&mut a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    (d, a)
}

fn open_in_game(a: &mut App) {
    common::reach(a, QuickRow::Booklet, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    assert!(a.booklet().is_some(), "the booklet did not open");
}

fn boot(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let mut a = App::boot(root);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a
}

fn open_on_shelf(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::GameBooklet] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(a, Btn::A);
    }
    assert!(a.booklet().is_some(), "the booklet did not open");
}

fn on_shelf(pages: usize) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    put_pages(d.path(), EMERALD, pages);
    let mut a = boot(d.path(), SlotState::default());
    open_on_shelf(&mut a);
    (d, a)
}

fn page(a: &App) -> usize {
    a.booklet().expect("the booklet is closed").0.page()
}

fn zoom(a: &App) -> u32 {
    a.booklet().expect("the booklet is closed").0.zoom()
}

fn picture(a: &mut App) {
    a.set_booklet_page(PageFace::Picture((TexId::from_raw(1), 600, 800)));
}

fn tick(a: &mut App) {
    a.tick_ms(a.now() + 16);
}

#[test]
fn the_row_is_under_the_guide_and_only_there_with_pages() {
    let (_d, a) = playing(1);
    let shown = QuickRow::States.shown(&a.in_game_hidden());
    let at = shown.iter().position(|r| *r == QuickRow::Guide).unwrap();
    assert_eq!(shown[at + 1], QuickRow::Booklet);
    let (_d, a) = playing(0);
    assert!(a.in_game_hidden().contains(&QuickRow::Booklet));
}

#[test]
fn y_comes_back_to_the_row_and_the_game_stays_paused() {
    let (_d, mut a) = playing(3);
    open_in_game(&mut a);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    press(&mut a, Btn::Y);
    assert!(a.booklet().is_none());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Booklet));
}

#[test]
fn the_shoulders_turn_the_pages_and_stop_at_both_ends() {
    let (_d, mut a) = playing(3);
    open_in_game(&mut a);
    for (btn, to) in [(Btn::L1, 0), (Btn::R1, 1), (Btn::R1, 2), (Btn::R1, 2), (Btn::L1, 1)] {
        press(&mut a, btn);
        assert_eq!(page(&a), to, "{btn:?}");
    }
    assert_eq!(a.booklet().unwrap().0.count_text(), "2/3");
}

#[test]
fn a_enlarges_b_shrinks_and_b_never_leaves() {
    let (_d, mut a) = playing(2);
    open_in_game(&mut a);
    press(&mut a, Btn::A);
    assert_eq!(zoom(&a), 1, "a page still to come grew");
    picture(&mut a);
    for _ in 0..BOOKLET_ZOOM_MAX + 2 {
        press(&mut a, Btn::A);
    }
    assert_eq!(zoom(&a), BOOKLET_ZOOM_MAX);
    press(&mut a, Btn::R1);
    assert_eq!(zoom(&a), BOOKLET_ZOOM_MAX, "the next page is read at the same size");
    picture(&mut a);
    for _ in 0..BOOKLET_ZOOM_MAX + 2 {
        press(&mut a, Btn::B);
    }
    assert_eq!(zoom(&a), 1);
}

#[test]
fn the_cross_moves_an_enlarged_page_and_repeats_when_held() {
    let (_d, mut a) = playing(1);
    open_in_game(&mut a);
    picture(&mut a);
    let part = |a: &App| a.booklet().unwrap().0.shown(a.canvas()).unwrap().1;
    let whole = part(&a);
    press(&mut a, Btn::Down);
    assert_eq!(part(&a), whole, "a whole page moved");
    for _ in 0..3 {
        press(&mut a, Btn::A);
    }
    let before = part(&a);
    a.apply(Action::GbaDown(Btn::Down));
    let once = part(&a);
    assert!(once[1] > before[1]);
    for _ in 0..60 {
        tick(&mut a);
    }
    assert!(part(&a)[1] > once[1], "held, it moved once");
    a.apply(Action::GbaUp(Btn::Down));
    press(&mut a, Btn::Right);
    assert!(part(&a)[0] > before[0]);
    a.apply(Action::GbaDown(Btn::Left));
    let once = part(&a);
    for _ in 0..60 {
        tick(&mut a);
    }
    assert!(part(&a)[0] < once[0], "held sideways, it moved once");
}

#[test]
fn menu_is_the_help_and_the_help_has_every_key() {
    let (_d, mut a) = playing(3);
    open_in_game(&mut a);
    a.apply(Action::QuickMenu);
    assert!(a.booklet().unwrap().0.help());
    press(&mut a, Btn::R1);
    press(&mut a, Btn::Y);
    assert_eq!(page(&a), 0);
    press(&mut a, Btn::B);
    assert!(!a.booklet().unwrap().0.help());
    a.apply(Action::QuickMenu);
    a.apply(Action::QuickMenu);
    assert!(!a.booklet().unwrap().0.help());
}

#[test]
fn the_page_left_is_opened_next_time_in_game_as_on_the_shelf() {
    let (d, mut a) = playing(5);
    open_in_game(&mut a);
    for _ in 0..3 {
        press(&mut a, Btn::R1);
    }
    press(&mut a, Btn::Y);
    assert_eq!(read_booklet_spot(d.path(), &d.path().join(EMERALD)), 3);
    press(&mut a, Btn::A);
    assert_eq!(page(&a), 3);
    let mut a = boot(d.path(), SlotState::default());
    open_on_shelf(&mut a);
    assert_eq!(page(&a), 3);
}

#[test]
fn a_page_kept_that_is_gone_is_the_last_one() {
    let (d, mut a) = playing(2);
    slot_store::write_booklet_spot(d.path(), &d.path().join(EMERALD), 40).unwrap();
    open_in_game(&mut a);
    assert_eq!(page(&a), 1);
}

#[test]
fn the_page_is_kept_when_the_console_stops_or_the_game_goes() {
    type Stop = fn(&mut App);
    let stops: [(&str, Stop); 4] = [
        ("the lid", |a| a.apply(Action::LidClose)),
        ("a tap of power", |a| a.apply(Action::PowerTap)),
        ("power held", |a| a.apply(Action::PowerHold)),
        ("eject", |a| a.apply(Action::Eject)),
    ];
    for (what, stop) in stops {
        for shelf in [false, true] {
            if shelf && what == "eject" {
                continue;
            }
            let (d, mut a) = if shelf { on_shelf(4) } else { playing(4) };
            if !shelf {
                open_in_game(&mut a);
            }
            press(&mut a, Btn::R1);
            press(&mut a, Btn::R1);
            stop(&mut a);
            // Asleep at once, there may be no other turn before the power goes.
            if what != "eject" {
                assert!(a.booklet().is_none(), "{what}, shelf {shelf}: open until the next turn");
            }
            tick(&mut a);
            assert!(a.booklet().is_none(), "{what}, shelf {shelf}: still open");
            assert_eq!(read_booklet_spot(d.path(), &d.path().join(EMERALD)), 2, "{what}, shelf {shelf}");
        }
    }
}

#[test]
fn a_link_has_no_booklet_and_closes_the_one_open() {
    let (_d, mut a) = playing(2);
    open_in_game(&mut a);
    a.begin_link(0);
    tick(&mut a);
    assert!(a.booklet().is_none());
    assert!(a.in_game_hidden().contains(&QuickRow::Booklet));
}

#[test]
fn a_folder_gone_since_the_menu_opened_is_refused() {
    let (d, mut a) = playing(1);
    std::fs::remove_dir_all(d.path().join(EMERALD)).unwrap();
    common::reach(&mut a, QuickRow::Booklet, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    assert!(a.booklet().is_none());
    assert!(a.refusal_active(a.now()));
}

#[test]
fn on_the_shelf_y_comes_back_to_the_row_and_menu_does_not_leave() {
    let (_d, mut a) = on_shelf(2);
    a.apply(Action::QuickMenu);
    assert!(a.booklet().unwrap().0.help());
    press(&mut a, Btn::B);
    press(&mut a, Btn::Y);
    assert!(a.booklet().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::GameBooklet));
}

#[test]
fn a_child_and_a_game_without_pages_have_no_such_row_on_the_shelf() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let hidden = |state| {
        let mut a = boot(d.path(), state);
        a.apply(Action::QuickMenu);
        a.hidden_rows().contains(&QuickRow::GameBooklet)
    };
    assert!(hidden(SlotState::default()));
    put_pages(d.path(), EMERALD, 1);
    assert!(!hidden(SlotState::default()));
    assert!(hidden(SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() }));
}

/// PSP games and ports have no menu of slot's while they run: the shelf is their only way in.
#[test]
fn every_game_has_its_booklet_on_the_shelf_and_every_menu_of_slot_has_it_in_game() {
    for platform in Platform::ALL {
        let d = tmp_root_with_carts(&[]);
        let tag = platform.dir_name();
        let ext = match platform {
            Platform::Ps1 => "iso",
            p => p.extensions()[0],
        };
        let body = match platform {
            Platform::Port => b"blobbyvolley2\n".to_vec(),
            _ => vec![0; 0x8000],
        };
        for (file, bytes) in [(format!("Games/{tag}/Jeu.{ext}"), body), ("BIOS/neogeo.zip".into(), b"zip".to_vec())] {
            let file = d.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
            common::ready_dreamcast(d.path(), &file);
        }
        let mut a = boot(d.path(), SlotState::default());
        let stem = a.selected_cart().unwrap_or_else(|| panic!("{platform:?}: not on the shelf")).stem.clone();
        put_pages(d.path(), &format!("Guides/{tag}/{stem}"), 2);
        open_on_shelf(&mut a);
        press(&mut a, Btn::R1);
        assert_eq!(page(&a), 1, "{platform:?}");
        if platform == Platform::Port {
            continue;
        }
        let mut a = app_playing_in(d.path(), "Jeu");
        a.set_platform(platform);
        a.apply(Action::QuickMenu);
        assert!(!a.in_game_hidden().contains(&QuickRow::Booklet), "{platform:?}");
    }
}

/// The pictures handed over, as they are.
#[derive(Default)]
struct Kept(Vec<UndoFace>);

impl Pictures for Kept {
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId {
        let new = self.0.len();
        let at = old.map_or(new, |id| (0..new).find(|&i| TexId::from_raw(i) == id).unwrap());
        let face = UndoFace { rgba: face.rgba.clone(), w: face.w, h: face.h };
        match at == new {
            true => self.0.push(face),
            false => self.0[at] = face,
        }
        TexId::from_raw(at)
    }
}

/// How many pictures the booklet draws, its page there: the number, the page and the two legends.
fn drawn(sync: &mut BookletSync, a: &mut App, kept: &mut Kept) -> usize {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        sync.sync(a, kept);
        let b = a.booklet().unwrap().0;
        if b.face() != PageFace::Coming {
            let mut out = Vec::new();
            b.draw(a.canvas(), None, &mut out);
            b.draw_legends(a.canvas(), false, 440.0, &mut out);
            return out.iter().filter(|d| matches!(d, Draw::Tex { .. } | Draw::Part { .. })).count();
        }
        assert!(std::time::Instant::now() < end, "the page never came");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn three_real_pages() -> (tempfile::TempDir, App) {
    let (d, mut a) = playing(3);
    for n in 1..=3 {
        let file = std::fs::File::create(d.path().join(format!("{EMERALD}/{n}.png"))).unwrap();
        let e = png::Encoder::new(file, 61, 97);
        e.write_header().unwrap().write_image_data(&[90; 61 * 97]).unwrap();
    }
    open_in_game(&mut a);
    (d, a)
}

#[test]
fn the_number_over_the_page_is_the_one_shown() {
    let (_d, mut a) = three_real_pages();
    let (mut sync, mut kept) = (BookletSync::default(), Kept::default());
    let whole = drawn(&mut sync, &mut a, &mut kept);
    for text in ["1/3", "2/3", "3/3"] {
        assert_eq!(drawn(&mut sync, &mut a, &mut kept), whole);
        let face = menu_detail_face(text).rgba;
        assert!(kept.0.iter().any(|f| f.rgba == face), "{text} is not on screen");
        press(&mut a, Btn::R1);
    }
}

#[test]
fn closed_and_opened_between_two_frames_it_is_whole_again() {
    let (_d, mut a) = three_real_pages();
    let (mut sync, mut kept) = (BookletSync::default(), Kept::default());
    let whole = drawn(&mut sync, &mut a, &mut kept);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::A);
    assert_eq!(drawn(&mut sync, &mut a, &mut kept), whole);
}

#[test]
fn closed_it_gives_its_large_picture_back() {
    let (_d, mut a) = three_real_pages();
    let (mut sync, mut kept) = (BookletSync::default(), Kept::default());
    let whole = drawn(&mut sync, &mut a, &mut kept);
    let pages = |kept: &Kept| kept.0.iter().filter(|f| (f.w, f.h) == (61, 97)).count();
    assert_eq!(pages(&kept), 1);
    press(&mut a, Btn::Y);
    sync.sync(&mut a, &mut kept);
    assert_eq!(pages(&kept), 0);
    press(&mut a, Btn::A);
    assert_eq!(drawn(&mut sync, &mut a, &mut kept), whole);
}
