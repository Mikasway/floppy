//! The box of the game in front: its front, its back and its spine, each shown whole, from the
//! shelf and for every console.

mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::App;
use slot::booklet::BookletSync;
use slot::search_faces::Pictures;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, Platform, SlotState};
use slot_ui::{booklet_help_face, menu_detail_face, title_face, BookletKind, PageFace, QuickRow, TexId, UndoFace, BOX_HELP_TITLE};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Files of that name are enough here: the pictures are read by the screen, not by the app.
fn put_box(root: &Path, tag: &str, stem: &str, sides: &[&str]) {
    for side in sides {
        put(root, &format!("Boxes/{tag}/{stem}.{side}.png"), b"x");
    }
}

fn boot(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let mut a = App::boot(root);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a
}

fn to_the_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    common::reach(a, QuickRow::System, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    common::reach(a, QuickRow::GameBox, |a| a.quick_menu(), |a| press(a, Btn::Down));
}

fn opened(sides: &[&str]) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    put_box(d.path(), "GBA", "Emerald", sides);
    let mut a = boot(d.path(), SlotState::default());
    to_the_row(&mut a);
    press(&mut a, Btn::A);
    a.update(1.0 / 60.0);
    assert!(a.booklet().is_some(), "the box did not open, or not for long");
    (d, a)
}

fn page(a: &App) -> usize {
    a.booklet().expect("the box is closed").0.page()
}

fn picture(a: &mut App) {
    a.set_booklet_page(PageFace::Picture((TexId::from_raw(1), 600, 800)));
}

#[test]
fn the_row_is_there_without_a_picture_and_not_for_a_child() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let hidden = |state| {
        let mut a = boot(d.path(), state);
        a.apply(Action::QuickMenu);
        assert!(a.quick_menu().is_some() && a.selected_cart().is_some_and(|c| c.stem == "Emerald"));
        a.hidden_rows().contains(&QuickRow::GameBox)
    };
    assert!(!hidden(SlotState::default()), "the row explains how to add a picture");
    put_box(d.path(), "GBA", "Emerald", &["spine"]);
    assert!(!hidden(SlotState::default()));
    let mut a = boot(d.path(), SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() });
    a.apply(Action::QuickMenu);
    assert!(a.selected_cart().is_some() && a.quick_menu().is_none(), "a child has no menu, so no box");
}

#[test]
fn a_box_without_a_booklet_brings_no_row_for_one() {
    let (_d, a) = opened(&["front"]);
    assert!(a.hidden_rows().contains(&QuickRow::GameBooklet));
}

#[test]
fn the_shoulders_go_round_the_box_and_y_comes_back_to_the_row() {
    let (_d, mut a) = opened(&["back", "spine", "front"]);
    let shown = |a: &App| {
        let (b, pages) = a.booklet().unwrap();
        pages[b.page()].file_name().unwrap().to_str().unwrap().to_string()
    };
    for (btn, name) in [(Btn::L1, "front"), (Btn::R1, "back"), (Btn::R1, "spine"), (Btn::R1, "spine")] {
        press(&mut a, btn);
        assert_eq!(shown(&a), format!("Emerald.{name}.png"));
    }
    press(&mut a, Btn::Y);
    assert!(a.booklet().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::GameBox));
}

#[test]
fn it_opens_on_its_front_each_time_and_writes_nothing() {
    let (d, mut a) = opened(&["front", "back"]);
    press(&mut a, Btn::R1);
    assert_eq!(page(&a), 1);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::A);
    assert_eq!(page(&a), 0);
    assert!(!d.path().join("Config/booklets.txt").exists());
}

#[test]
fn each_side_is_whole_when_it_comes_even_after_a_zoom() {
    let (_d, mut a) = opened(&["front", "back"]);
    picture(&mut a);
    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    assert_eq!(a.booklet().unwrap().0.zoom(), 3);
    press(&mut a, Btn::R1);
    picture(&mut a);
    let b = a.booklet().unwrap().0;
    assert_eq!(b.zoom(), 1);
    assert_eq!(b.shown(a.canvas()).unwrap().1, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn it_closes_when_the_console_stops() {
    for stop in [Action::LidClose, Action::PowerTap, Action::PowerHold] {
        let (_d, mut a) = opened(&["front"]);
        a.apply(stop);
        a.tick_ms(a.now() + 16);
        assert!(a.booklet().is_none(), "{stop:?}");
    }
}

#[test]
fn pictures_gone_since_the_menu_opened_show_the_instructions() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put_box(d.path(), "GBA", "Emerald", &["front"]);
    let mut a = boot(d.path(), SlotState::default());
    to_the_row(&mut a);
    std::fs::remove_file(d.path().join("Boxes/GBA/Emerald.front.png")).unwrap();
    press(&mut a, Btn::A);
    let mut sync = BookletSync::default();
    let mut kept = Kept::default();
    sync.sync(&mut a, &mut kept);
    let (book, pages) = a.booklet().unwrap();
    assert!(pages.is_empty());
    assert!(matches!(book.face(), PageFace::Said(_)));
    assert!(kept.0.contains(&slot_ui::missing_box_face().rgba));
    assert!(!a.refusal_active(a.now()));

    for button in [Btn::L1, Btn::R1, Btn::Select] {
        press(&mut a, button);
        sync.sync(&mut a, &mut kept);
        assert!(matches!(a.booklet().unwrap().0.face(), PageFace::Said(_)));
    }
    a.apply(Action::SelectTap);
    assert_eq!(page(&a), 0);
    press(&mut a, Btn::Y);
    assert!(a.booklet().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::GameBox));
}

#[test]
fn every_console_and_the_ports_have_the_row() {
    for platform in Platform::ALL {
        let d = tmp_root_with_carts(&[]);
        let tag = platform.dir_name();
        let (ext, body) = match platform {
            Platform::Ps1 => ("iso", vec![0; 0x8000]),
            Platform::Port => (platform.extensions()[0], b"blobbyvolley2\n".to_vec()),
            p => (p.extensions()[0], vec![0; 0x8000]),
        };
        put(d.path(), &format!("Games/{tag}/Jeu.{ext}"), &body);
        put(d.path(), "BIOS/neogeo.zip", b"zip");
        let mut a = boot(d.path(), SlotState::default());
        let stem = a.selected_cart().unwrap_or_else(|| panic!("{platform:?}: not on the shelf")).stem.clone();
        put_box(d.path(), tag, &stem, &["front", "back"]);
        to_the_row(&mut a);
        press(&mut a, Btn::A);
        press(&mut a, Btn::R1);
        assert_eq!(page(&a), 1, "{platform:?}");
    }
}

/// The pictures handed over, as they are.
#[derive(Default)]
struct Kept(Vec<Vec<u8>>);

impl Pictures for Kept {
    fn put(&mut self, _: Option<TexId>, face: &UndoFace) -> TexId {
        self.0.push(face.rgba.clone());
        TexId::from_raw(self.0.len() - 1)
    }
}

/// The words are those of a box, whichever of the two was read before with the same pictures.
#[test]
fn a_box_never_speaks_of_a_page_nor_of_a_booklet() {
    let (d, mut a) = opened(&["front"]);
    let (mut sync, mut kept) = (BookletSync::default(), Kept::default());
    let mut said = |a: &mut App| {
        kept.0.clear();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while a.booklet().unwrap().0.face() == PageFace::Coming {
            assert!(std::time::Instant::now() < end, "the picture never came");
            sync.sync(a, &mut kept);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        kept.0.clone()
    };
    let [page, picture] = ["This page can't be read", "This picture can't be read"].map(|t| menu_detail_face(t).rgba);
    let [book, boxed] = [slot_ui::BOOKLET_HELP_TITLE, BOX_HELP_TITLE].map(|t| title_face(t).rgba);
    let [turn, go_round] = [BookletKind::Booklet, BookletKind::Box].map(|kind| booklet_help_face(kind).rgba);
    let words = said(&mut a);
    assert!(words.contains(&picture) && words.contains(&boxed) && words.contains(&go_round));
    assert!(!words.contains(&page) && !words.contains(&book) && !words.contains(&turn));
    // The booklet right after, with no frame between the two.
    put(d.path(), "Guides/GBA/Emerald/1.png", b"x");
    let mut a = boot(d.path(), SlotState::default());
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::GameBooklet] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    let words = said(&mut a);
    assert!(words.contains(&page) && words.contains(&book));
    assert!(!words.contains(&picture) && !words.contains(&boxed));
}
