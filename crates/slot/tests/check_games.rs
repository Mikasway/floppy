//! Checking the card's games from the menu: how it starts, how it stops, and what it tells.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::Duration;

use common::{boot, connect, tmp_root_with_carts, wait_for_check};
use slot::app::{App, Phase};
use slot::check_games::{CheckGames, Page};
use slot::check_games_faces::CheckSync;
use slot::search_faces::Pictures;
use slot_input::{Action, Btn};
use slot_store::{
    write_slot_state, Blocker, CardCheck, CardReport, Fault, KidMode, Platform, Problem, SlotState,
};
use slot_ui::{result_room, result_row_face, Draw, QuickRow, TexId, UndoFace};
use tempfile::TempDir;

const SHEET: &[u8] = b"FILE \"Rayman (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Rayman (Track 2).bin\" BINARY\n  TRACK 02 AUDIO\n";

fn put(d: &TempDir, rel: &str, bytes: &[u8]) {
    let path = d.path().join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn wait_ms(a: &mut App, ms: u64) {
    let end = a.now() + ms;
    while a.now() < end {
        a.tick_ms(a.now() + 1);
        a.update(0.024);
    }
}

fn to_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::System) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..QuickRow::CheckGames.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::CheckGames));
}

fn checked(a: &mut App) {
    to_row(a);
    press(a, Btn::A);
    wait_for_check(a);
}

/// A check that tells it began, then waits: for `stop`, or for its end to be sent.
fn held(
    a: &mut App,
) -> (
    std::sync::mpsc::Sender<CardCheck>,
    std::sync::mpsc::Receiver<bool>,
) {
    let (end, ending) = channel();
    let (tell, told) = channel();
    a.check_games_mut().start(move |stop, progress| {
        progress(120, 340);
        tell.send(false).unwrap();
        loop {
            if stop.load(Ordering::Relaxed) {
                let _ = tell.send(true);
                return CardCheck::Stopped;
            }
            if let Ok(end) = ending.recv_timeout(Duration::from_millis(1)) {
                return end;
            }
        }
    });
    (end, told)
}

fn soon(told: &std::sync::mpsc::Receiver<bool>) -> bool {
    told.recv_timeout(Duration::from_secs(20))
        .expect("the check never answered")
}

fn rows(a: &App) -> Vec<(String, String)> {
    let count = a.check_games().place().map_or(0, |p| p.0);
    let rows = a.check_games().rows(0, count);
    rows.into_iter().map(|r| (r.title, r.place)).collect()
}

fn pair(title: &str, place: &str) -> (String, String) {
    (title.into(), place.into())
}

/// A card with one of each fault.
fn faulty() -> TempDir {
    let d = tmp_root_with_carts(&["Emerald"]);
    for n in 0..3 {
        put(&d, &format!("Games/NEOGEO/Slug {n}.neo"), b"neo");
    }
    put(&d, "Games/PS1/Rayman.cue", SHEET);
    put(&d, "Games/PS1/Rayman (Track 1).bin", b"data");
    put(&d, "Games/PS1/Crash (Europe).chd", b"not a disc");
    put(&d, "Games/GBA/Hollow (France).gba", b"");
    d
}

fn report(count: usize) -> CardReport {
    let problem = |n: usize| Problem {
        fault: Fault::Empty,
        blocker: Blocker::Unreadable {
            file: format!("Game {n:03}.gba"),
            folder: "Games/GBA/".into(),
        },
        platform: Platform::Gba,
        games: vec![format!("Game {n:03}")],
        count: 1,
        starts: false,
    };
    CardReport {
        games: 340,
        problems: (0..count).map(problem).collect(),
        capped: false,
    }
}

/// The card, file by file.
fn files(at: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => files(&path, into),
            false => {
                into.insert(path.display().to_string(), std::fs::read(&path).unwrap());
            }
        }
    }
}

#[test]
fn a_on_the_row_lists_one_line_a_file_and_writes_nothing() {
    let d = faulty();
    let mut a = boot(d.path());
    to_row(&mut a);
    let mut before = BTreeMap::new();
    files(d.path(), &mut before);
    press(&mut a, Btn::A);
    assert!(a.check_games().page().is_some());
    wait_for_check(&mut a);
    assert_eq!(a.check_games().page(), Some(Page::List));
    assert_eq!(a.check_games().words(), ["4 problems"]);
    assert_eq!(
        rows(&a),
        [
            pair("neogeo.zip", "Missing \u{b7} 3 games \u{b7} Neo Geo"),
            pair("Hollow (France).gba", "Empty \u{b7} Game Boy Advance"),
            pair("Crash (Europe).chd", "Unreadable \u{b7} PlayStation"),
            pair(
                "Rayman (Track 2).bin",
                "Incomplete \u{b7} Rayman \u{b7} PlayStation"
            ),
        ]
    );
    let mut after = BTreeMap::new();
    files(d.path(), &mut after);
    assert!(before == after, "the card was written to");
}

#[test]
fn a_whole_card_an_empty_one_and_one_that_does_not_read_say_so() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = boot(d.path());
    checked(&mut a);
    assert_eq!(a.check_games().page(), Some(Page::Said));
    assert_eq!(
        a.check_games().words(),
        ["Nothing is missing", "2 games checked"]
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::CheckGames));
    assert_eq!(a.check_games().page(), None);

    for stem in ["Emerald", "Fusion"] {
        std::fs::remove_file(common::rom_path(&d, stem)).unwrap();
    }
    press(&mut a, Btn::A);
    wait_for_check(&mut a);
    assert_eq!(a.check_games().words(), ["No games on the card"]);
    press(&mut a, Btn::B);

    std::fs::remove_dir_all(d.path().join("Games")).unwrap();
    press(&mut a, Btn::A);
    wait_for_check(&mut a);
    assert_eq!(a.check_games().page(), Some(Page::Said));
    assert_eq!(a.check_games().words()[0], "Can't read the card");
    assert_eq!(a.check_games().place(), None, "a game is blamed");
}

/// Past what one check holds, "nothing is missing" would say more than is known.
#[test]
fn a_check_that_left_files_out_does_not_call_the_card_whole() {
    let mut check = CheckGames::default();
    check.start(|_, _| {
        CardCheck::Done(CardReport {
            games: 340,
            problems: Vec::new(),
            capped: true,
        })
    });
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while check.page() == Some(Page::Running) {
        assert!(std::time::Instant::now() < end);
        check.poll(0);
    }
    assert_eq!(
        check.words(),
        ["340 games checked", "Too many files to check them all"]
    );
}

#[test]
fn a_check_whose_thread_died_does_not_run_for_ever() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    to_row(&mut a);
    press(&mut a, Btn::A);
    a.check_games_mut().start(|_, _| panic!("on purpose"));
    wait_for_check(&mut a);
    assert_eq!(a.check_games().words()[0], "Can't read the card");
}

#[test]
fn a_hidden_game_is_neither_told_nor_counted() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(&d, "Games/GBA/Hollow.gba", b"");
    let mut hidden = slot_store::Visibility::load(d.path());
    let game = slot_store::Recent {
        platform: Platform::Gba,
        stem: "Hollow".into(),
    };
    hidden.set_game(&game, true);
    hidden.save(d.path()).unwrap();
    let mut a = boot(d.path());
    checked(&mut a);
    assert_eq!(
        a.check_games().words(),
        ["Nothing is missing", "1 game checked"]
    );
}

#[test]
fn the_row_is_there_and_works_without_wifi() {
    let d = faulty();
    for hardware in [true, false] {
        let mut a = boot(d.path());
        match hardware {
            // Wi-Fi switched off.
            true => {
                connect(&mut a);
                a.wifi_send(slot::wifi::Cmd::Disconnect);
            }
            false => a.set_wifi_probe(d.path().join("net/wlan0")),
        }
        wait_ms(&mut a, 3_000);
        assert!(!a.wifi_up());
        checked(&mut a);
        assert_eq!(
            a.check_games().page(),
            Some(Page::List),
            "hardware {hardware}"
        );
    }
}

#[test]
fn it_counts_the_games_as_they_go_by() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    to_row(&mut a);
    press(&mut a, Btn::A);
    let (_end, told) = held(&mut a);
    assert!(!soon(&told));
    wait_ms(&mut a, 500);
    assert_eq!(a.check_games().page(), Some(Page::Running));
    assert_eq!(a.check_games().words(), ["Checking Games", "120 of 340"]);
}

#[test]
fn b_stops_it_and_an_answer_that_comes_late_opens_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    to_row(&mut a);
    for key in [Action::GbaDown(Btn::B), Action::QuickMenu] {
        press(&mut a, Btn::A);
        let (_end, told) = held(&mut a);
        assert!(!soon(&told));
        a.apply(key);
        assert!(soon(&told), "the check goes on");
        assert_eq!(a.quick_menu(), Some(QuickRow::CheckGames));
        assert_eq!(a.check_games().page(), None);
    }
    // One that does not hear the stop, and answers all the same.
    press(&mut a, Btn::A);
    let (go, gone) = channel::<()>();
    let (tell, told) = channel();
    a.check_games_mut().start(move |_, _| {
        gone.recv().unwrap();
        tell.send(true).unwrap();
        CardCheck::Done(report(3))
    });
    press(&mut a, Btn::B);
    go.send(()).unwrap();
    assert!(soon(&told));
    std::thread::sleep(Duration::from_millis(50));
    wait_ms(&mut a, 200);
    assert_eq!(a.check_games().page(), None, "a list nobody waits for");
    assert_eq!(a.quick_menu(), Some(QuickRow::CheckGames));
}

#[test]
fn the_lid_and_the_power_button_stop_it() {
    for way in [Action::LidClose, Action::PowerTap, Action::PowerHold] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let mut a = boot(d.path());
        to_row(&mut a);
        press(&mut a, Btn::A);
        let (_end, told) = held(&mut a);
        assert!(!soon(&told));
        a.apply(way);
        a.update(0.1);
        assert!(soon(&told), "{way:?}: the check goes on");
        assert_eq!(a.check_games().page(), None, "{way:?}");
    }
}

#[test]
fn the_list_is_gone_once_the_lid_opens_again() {
    let d = faulty();
    let mut a = boot(d.path());
    checked(&mut a);
    a.apply(Action::LidClose);
    a.update(0.1);
    a.apply(Action::LidOpen);
    a.update(0.1);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(a.check_games().page(), None);
}

#[test]
fn a_tells_where_the_file_goes_and_b_gives_the_list_back_where_it_was() {
    let d = faulty();
    let mut a = boot(d.path());
    checked(&mut a);
    let mut told = Vec::new();
    for at in 0..4 {
        assert_eq!(a.check_games().place(), Some((4, at)));
        press(&mut a, Btn::A);
        assert_eq!(a.check_games().page(), Some(Page::Detail));
        // It is read for as long as it takes, unlike the one of a launch.
        wait_ms(&mut a, 20_000);
        for btn in [Btn::A, Btn::Down, Btn::Up] {
            press(&mut a, btn);
            assert_eq!(a.check_games().page(), Some(Page::Detail), "{btn:?}");
        }
        let notice = a.check_games().notice().expect("nothing said");
        told.push([notice.title, notice.named, notice.advice]);
        press(&mut a, Btn::B);
        assert_eq!(a.check_games().page(), Some(Page::List));
        assert_eq!(a.check_games().place(), Some((4, at)));
        press(&mut a, Btn::Down);
    }
    let again = "Copy it to the card again";
    let unread = "This file can't be read";
    assert_eq!(
        told,
        [
            [
                "A file is missing",
                "neogeo.zip or aes.zip",
                "Put it in BIOS/"
            ],
            [unread, "Hollow (France).gba", again],
            [unread, "Crash (Europe).chd", again],
            [
                "A file is missing",
                "Rayman (Track 2).bin",
                "Put it in Games/PS1/"
            ],
        ]
    );
    assert_eq!(a.check_games().place(), Some((4, 0)), "the list goes round");
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::CheckGames));
}

/// An empty BIOS is there: it is not told missing.
#[test]
fn an_empty_bios_is_to_be_copied_again() {
    let d = tmp_root_with_carts(&[]);
    put(&d, "Games/NEOGEO/Slug.neo", b"neo");
    put(&d, "BIOS/neogeo.zip", b"");
    let mut a = boot(d.path());
    checked(&mut a);
    assert_eq!(
        rows(&a),
        [pair("neogeo.zip", "Empty \u{b7} Slug \u{b7} Neo Geo")]
    );
    press(&mut a, Btn::A);
    let notice = a.check_games().notice().unwrap();
    assert_eq!(
        (&*notice.title, &*notice.named),
        ("This file can't be read", "neogeo.zip")
    );
}

#[test]
fn past_two_hundred_the_rows_stop_and_the_count_stays_true() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    to_row(&mut a);
    press(&mut a, Btn::A);
    a.check_games_mut()
        .start(|_, _| CardCheck::Done(report(731)));
    wait_for_check(&mut a);
    assert_eq!(a.check_games().words(), ["731 problems"]);
    assert_eq!(a.check_games().place(), Some((200, 0)));
    press(&mut a, Btn::Up);
    assert_eq!(a.check_games().place(), Some((200, 199)));
    press(&mut a, Btn::L1);
    assert_eq!(a.check_games().place(), Some((200, 193)));
}

#[test]
fn a_child_does_not_come_to_it() {
    let d = faulty();
    let mut a = boot(d.path());
    drop(a);
    for kid_mode in [KidMode::OneShelf, KidMode::Shelves] {
        let state = SlotState {
            clock_set: true,
            kid_mode,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        a = App::boot(d.path());
        a.apply(Action::QuickMenu);
        assert_eq!(a.quick_menu(), None, "{kid_mode:?}");
        assert_eq!(a.check_games().page(), None);
    }
}

/// The pictures handed over, as they are.
#[derive(Default)]
struct Kept(Vec<Vec<u8>>);

impl Pictures for Kept {
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId {
        let at = old.map_or(self.0.len(), |id| {
            (0..self.0.len())
                .find(|&at| TexId::from_raw(at) == id)
                .unwrap()
        });
        self.0.resize(self.0.len().max(at + 1), Vec::new());
        self.0[at] = face.rgba.clone();
        TexId::from_raw(at)
    }
}

#[test]
fn the_rows_on_screen_wear_their_own_words_and_no_others_are_made() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    let mut sync = CheckSync::default();
    let mut pictures = Kept::default();
    to_row(&mut a);
    press(&mut a, Btn::A);
    a.check_games_mut()
        .start(|_, _| CardCheck::Done(report(50)));
    wait_for_check(&mut a);
    for btn in [
        Btn::Down,
        Btn::R1,
        Btn::R1,
        Btn::A,
        Btn::B,
        Btn::L1,
        Btn::Up,
        Btn::Up,
    ] {
        press(&mut a, btn);
        sync.sync(&mut a, &mut pictures);
        if a.check_games().page() == Some(Page::Detail) {
            continue;
        }
        let (count, selected) = a.check_games().place().expect("no list");
        let (start, len) = slot_ui::net_window(a.canvas(), count, selected);
        let mut out = Vec::new();
        a.draw(&mut out);
        let room = result_room(a.canvas());
        for (row, at) in a.check_games().rows(start, len).iter().zip(start..) {
            let words = result_row_face(&row.title, &row.place, room, at == selected).rgba;
            let worn = out.iter().any(|d| match d {
                Draw::Tex { tex, .. } | Draw::Part { tex, .. } => (0..pictures.0.len())
                    .any(|i| TexId::from_raw(i) == *tex && pictures.0[i] == words),
                _ => false,
            });
            assert!(worn, "{selected}: {} is not drawn", row.title);
        }
        assert!(
            pictures.0.len() <= 4 * len + 8,
            "{} pictures",
            pictures.0.len()
        );
    }
}

/// A sheet that writes an accent as a letter and its mark, which the file's own name joins.
const APART: &str = "FILE \"Poke\u{301}mon.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n";
const SHEET_AT: &str = "Games/PS1/Pok\u{e9}mon Disc.cue";

fn misspelled() -> TempDir {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(&d, SHEET_AT, APART.as_bytes());
    put(&d, "Games/PS1/Pok\u{e9}mon.bin", b"data");
    d
}

/// Where the copies of the sheets are, and what they hold.
fn copies(d: &TempDir) -> Vec<Vec<u8>> {
    let mut all = BTreeMap::new();
    let kept = d.path().join("Backups/repair");
    if kept.is_dir() {
        files(&kept, &mut all);
    }
    all.into_values().collect()
}

#[test]
fn a_misspelled_name_is_shown_before_and_after_then_repaired_on_a_yes() {
    let d = misspelled();
    let sheet = d.path().join(SHEET_AT);
    let mut a = boot(d.path());
    checked(&mut a);
    assert_eq!(a.check_games().words(), ["1 problem"]);
    press(&mut a, Btn::A);
    assert_eq!(a.check_games().page(), Some(Page::Detail));
    assert_eq!(a.check_games().notice().unwrap().title, "A file name is misspelled");
    assert_eq!(a.check_games().legend_words(), ["Back", "Repair"]);
    press(&mut a, Btn::A);
    assert_eq!(a.check_games().page(), Some(Page::Repair));
    assert_eq!(a.check_games().words(), ["1 line to repair"]);
    assert_eq!(
        rows(&a),
        [
            pair("Poke\u{301}mon.bin", "Line 1 \u{b7} Before \u{b7} split accents"),
            pair("Pok\u{e9}mon.bin", "Line 1 \u{b7} After \u{b7} joined accents"),
        ]
    );
    // The question stands on doing nothing: A pressed all along writes nothing.
    press(&mut a, Btn::A);
    assert_eq!(a.check_games().words(), ["Repair this file?"]);
    assert_eq!(a.check_games().place(), Some((2, 0)));
    press(&mut a, Btn::A);
    assert_eq!(a.check_games().page(), Some(Page::Detail));
    assert_eq!(std::fs::read(&sheet).unwrap(), APART.as_bytes());
    assert_eq!(copies(&d), Vec::<Vec<u8>>::new());

    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(a.check_games().words()[0], "File repaired");
    assert_eq!(std::fs::read_to_string(&sheet).unwrap(), APART.replace("e\u{301}", "\u{e9}"));
    assert_eq!(copies(&d), [APART.as_bytes()]);
    // The card is read again: the list would tell what is no more.
    press(&mut a, Btn::B);
    wait_for_check(&mut a);
    assert_eq!(a.check_games().words(), ["Nothing is missing", "2 games checked"]);
}

#[test]
fn b_leaves_a_repair_one_page_at_a_time() {
    let d = misspelled();
    let mut a = boot(d.path());
    checked(&mut a);
    for _ in 0..3 {
        press(&mut a, Btn::A);
    }
    for page in [Page::Repair, Page::Detail, Page::List] {
        press(&mut a, Btn::B);
        assert_eq!(a.check_games().page(), Some(page));
    }
    assert_eq!(copies(&d), Vec::<Vec<u8>>::new());
}

#[test]
fn a_sheet_that_can_not_be_copied_is_not_repaired() {
    let d = misspelled();
    let mut a = boot(d.path());
    checked(&mut a);
    put(&d, "Backups/repair", b"in the way");
    for btn in [Btn::A, Btn::A, Btn::A, Btn::Down, Btn::A] {
        press(&mut a, btn);
    }
    assert_eq!(
        a.check_games().words(),
        ["Nothing was changed", "The original could not be copied"]
    );
    assert_eq!(std::fs::read(d.path().join(SHEET_AT)).unwrap(), APART.as_bytes());
}
