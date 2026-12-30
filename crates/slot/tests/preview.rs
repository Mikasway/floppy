//! What a game looks like before it is played, from the shelf, on the screen of its box: its
//! title and its pictures, then the player's screenshots.

mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::App;
use slot::booklet::BookletSync;
use slot::search_faces::Pictures;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, SlotState};
use slot_ui::{booklet_help_face, menu_detail_face, title_face, BookletKind, PageFace, QuickRow, TexId, UndoFace};

const SHOT: &str = "2026-01-02_03-04-05-678.png";

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// A file of that name is enough: the pictures are read by the screen, not by the app.
fn put(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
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
    common::reach(a, QuickRow::GamePreview, |a| a.quick_menu(), |a| press(a, Btn::Down));
}

fn opened() -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    for rel in ["Previews/GBA/Emerald.title.png", "Previews/GBA/Emerald.game.png"] {
        put(d.path(), rel);
    }
    put(d.path(), &format!("Screenshots/GBA/Emerald/{SHOT}"));
    let mut a = boot(d.path(), SlotState::default());
    to_the_row(&mut a);
    press(&mut a, Btn::A);
    a.update(1.0 / 60.0);
    assert!(a.booklet().is_some(), "it did not open, or not for long");
    (d, a)
}

#[test]
fn the_row_is_there_only_with_a_picture() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let hidden = |state| {
        let mut a = boot(d.path(), state);
        a.apply(Action::QuickMenu);
        assert!(a.selected_cart().is_some());
        a.hidden_rows().contains(&QuickRow::GamePreview)
    };
    assert!(hidden(SlotState::default()));
    put(d.path(), "Previews/GBA/Ruby.title.png");
    assert!(hidden(SlotState::default()), "another game's");
    put(d.path(), &format!("Screenshots/GBA/Emerald/{SHOT}"));
    assert!(!hidden(SlotState::default()), "a screenshot is enough");
    let kid = SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() };
    assert!(hidden(kid), "not for a child, as the box");
}

#[test]
fn the_shoulders_go_from_a_picture_to_the_next_and_y_comes_back_to_the_row() {
    let (_d, mut a) = opened();
    let shown = |a: &App| {
        let (b, pages) = a.booklet().unwrap();
        pages[b.page()].file_name().unwrap().to_str().unwrap().to_string()
    };
    assert_eq!(shown(&a), "Emerald.title.png");
    for name in ["Emerald.game.png", SHOT, SHOT] {
        press(&mut a, Btn::R1);
        assert_eq!(shown(&a), name);
    }
    press(&mut a, Btn::L1);
    a.set_booklet_page(PageFace::Picture((TexId::from_raw(1), 240, 160)));
    press(&mut a, Btn::A);
    assert_eq!(a.booklet().unwrap().0.zoom(), 2);
    press(&mut a, Btn::R1);
    assert_eq!(a.booklet().unwrap().0.zoom(), 1, "each comes whole");
    press(&mut a, Btn::Y);
    assert!(a.booklet().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::GamePreview));
}

#[test]
fn it_closes_when_the_console_stops() {
    for stop in [Action::LidClose, Action::PowerTap, Action::PowerHold] {
        let (_d, mut a) = opened();
        a.apply(stop);
        a.tick_ms(a.now() + 16);
        assert!(a.booklet().is_none(), "{stop:?}");
    }
}

#[test]
fn pictures_gone_since_the_menu_opened_are_refused() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "Previews/GBA/Emerald.title.png");
    let mut a = boot(d.path(), SlotState::default());
    to_the_row(&mut a);
    std::fs::remove_file(d.path().join("Previews/GBA/Emerald.title.png")).unwrap();
    press(&mut a, Btn::A);
    assert!(a.booklet().is_none() && a.refusal_active(a.now()));
}

#[derive(Default)]
struct Kept(Vec<Vec<u8>>);

impl Pictures for Kept {
    fn put(&mut self, _: Option<TexId>, face: &UndoFace) -> TexId {
        self.0.push(face.rgba.clone());
        TexId::from_raw(self.0.len() - 1)
    }
}

#[test]
fn its_words_are_its_own() {
    let (_d, mut a) = opened();
    let (mut sync, mut kept) = (BookletSync::default(), Kept::default());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while a.booklet().unwrap().0.face() == PageFace::Coming {
        assert!(std::time::Instant::now() < end, "the picture never came");
        sync.sync(&mut a, &mut kept);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    for said in [
        title_face(slot_ui::PREVIEW_HELP_TITLE),
        booklet_help_face(BookletKind::Preview),
        menu_detail_face("This picture can't be read"),
    ] {
        assert!(kept.0.contains(&said.rgba));
    }
}
