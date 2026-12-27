//! The music player: its shelf, its list, what plays, and what stops it.

mod common;
#[path = "common/wav.rs"]
mod made;

use std::path::Path;
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use made::wav;
use slot::app::{App, Phase};
use slot::audio::{AudioSink, StubSink};
use slot::buttons_here::Does;
use slot::music::deck::Heard;
use slot::music::stream::End;
use slot::music::{Music, View, BAD_HOLD_MS};
use slot::server::ServerNet;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, ShelfMode, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

const RATE: u32 = 8_000;

fn put(root: &Path, album: &str, file: &str, ms: u32) {
    let dir = root.join("Music").join(album);
    std::fs::create_dir_all(&dir).unwrap();
    let sound = match file.ends_with(".wav") {
        true => wav(1, 16, 1, RATE, (RATE / 1000 * ms) as usize),
        false => b"ID3 not read yet".to_vec(),
    };
    std::fs::write(dir.join(file), sound).unwrap();
}

fn card(tracks: &[(&str, &str)]) -> TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    tracks.iter().for_each(|(album, file)| put(d.path(), album, file, 5_000));
    d
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The player alone, its albums read.
fn player(d: &TempDir) -> Music {
    let mut m = Music::new(Some(d.path()));
    until("the albums", || {
        m.tick(0, 0.0, true);
        !m.albums().is_empty()
    });
    m
}

fn key(m: &mut Music, btn: Btn) {
    let action = match btn {
        Btn::R1 => Action::NextShelf,
        btn => Action::GbaDown(btn),
    };
    m.input(action, 0);
}

fn title(m: &Music) -> Option<String> {
    m.track().map(|(t, _)| t.title.clone())
}

fn says(m: &mut Music, ms: u64, end: Option<End>, card_in: bool) {
    let turn = m.order().expect("a track in the ring").turn;
    m.heard(Heard { turn, ms, end }, 0, card_in);
}

fn boot(d: &TempDir, state: SlotState) -> App {
    write_slot_state(d.path(), &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(d.path())
}

fn rescan(a: &mut App, d: &TempDir) {
    a.queue_rescan(slot_store::scan(d.path()).unwrap());
    a.update(0.0);
}

/// Whether the sheet of buttons says L1 changes shelf.
fn says_shelf(a: &App) -> bool {
    a.buttons_here().iter().any(|l| l.does == Does::Action(Action::PreviousShelf))
}

fn to_music(a: &mut App) {
    for _ in 0..40 {
        if a.shelf_key() == "music" {
            return;
        }
        common::through(a, Btn::R1);
    }
    panic!("no way to the music from {}", a.shelf_key());
}

#[test]
fn its_shelf_stands_after_the_consoles_once_the_folder_is_there() {
    let bare = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(&bare, SlotState::default());
    for _ in 0..40 {
        common::through(&mut a, Btn::R1);
        assert_ne!(a.shelf_key(), "music");
    }
    for mode in [ShelfMode::All, ShelfMode::Collections] {
        let d = card(&[("Album", "01 One.wav")]);
        let mut a = boot(&d, SlotState { shelf_mode: mode, ..SlotState::default() });
        assert_ne!(a.shelf_key(), "music", "{mode:?}: slot opens on the games");
        to_music(&mut a);
        assert!(a.empty_shelf().is_none() && a.slot_text().is_none(), "{mode:?}");
    }
}

#[test]
fn the_shoulders_change_shelf_there_and_tracks_in_the_list() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav")]);
    let mut a = boot(&d, SlotState::default());
    to_music(&mut a);
    until("the albums", || {
        a.update(0.0);
        !a.music().albums().is_empty()
    });
    assert!(says_shelf(&a));
    common::through(&mut a, Btn::L1);
    assert_ne!(a.shelf_key(), "music");
    common::through(&mut a, Btn::R1);
    common::through(&mut a, Btn::A);
    assert_eq!(a.music().view(), View::List);
    assert!(!says_shelf(&a), "they change track");
    common::through(&mut a, Btn::A);
    common::through(&mut a, Btn::R1);
    assert_eq!((a.shelf_key().as_str(), title(a.music()).as_deref()), ("music", Some("Two")));
    common::through(&mut a, Btn::B);
    common::through(&mut a, Btn::R1);
    assert_ne!(a.shelf_key(), "music");
}

#[test]
fn a_rescan_keeps_the_player_there_until_the_folder_goes() {
    let d = card(&[("Album", "01 One.wav")]);
    let mut a = boot(&d, SlotState::default());
    to_music(&mut a);
    rescan(&mut a, &d);
    assert_eq!(a.shelf_key(), "music");
    std::fs::remove_dir_all(d.path().join("Music")).unwrap();
    rescan(&mut a, &d);
    assert_eq!(a.shelf_stems().len(), 2, "back among the games: {}", a.shelf_key());
}

/// The last console's only game goes: its neighbour is the music, but the player was among games.
#[test]
fn a_console_left_empty_does_not_lead_to_the_music() {
    let d = card(&[("Album", "01 One.wav")]);
    common::write_gb_cart(&d, "Tetris", "TETRIS");
    let mut a = boot(&d, SlotState::default());
    to_music(&mut a);
    common::through(&mut a, Btn::L1);
    let last = a.selected_cart().expect("a game").rom.clone();
    assert_eq!(a.shelf_stems().len(), 1, "setup: it is alone on {}", a.shelf_key());
    std::fs::remove_file(last).unwrap();
    rescan(&mut a, &d);
    assert_ne!(a.shelf_key(), "music");
    assert!(a.selected_cart().is_some());
}

#[test]
fn a_child_on_one_shelf_has_no_music() {
    let d = card(&[("Album", "01 One.wav")]);
    let mut a = boot(&d, SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() });
    for _ in 0..10 {
        common::through(&mut a, Btn::R1);
        assert_ne!(a.shelf_key(), "music");
    }
}

#[test]
fn one_track_follows_another_and_the_tape_stops_at_its_end() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    assert!(m.playing());
    let first = m.order().unwrap();
    says(&mut m, 5_000, Some(End::Done), true);
    let second = m.order().unwrap();
    assert!(second.turn != first.turn && second.from_ms == 0 && second.path.ends_with("02 Two.wav"));
    says(&mut m, 5_000, Some(End::Done), true);
    assert_eq!((m.playing(), m.order(), title(&m).as_deref()), (false, None, Some("One")));
}

#[test]
fn what_the_ring_says_of_the_track_before_is_not_heard() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    let old = m.order().unwrap().turn;
    key(&mut m, Btn::R1);
    m.heard(Heard { turn: old, ms: 5_000, end: Some(End::Done) }, 0, true);
    assert_eq!((title(&m).as_deref(), m.track().unwrap().1), (Some("Two"), 0));
}

#[test]
fn a_pause_and_a_rest_keep_the_place() {
    let d = card(&[("Album", "01 One.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    let turn = m.order().unwrap().turn;
    says(&mut m, 1_200, None, true);
    key(&mut m, Btn::A);
    let paused = m.order().unwrap();
    assert!(paused.paused && paused.turn == turn, "the track stays in the ring");
    key(&mut m, Btn::A);
    assert!(!m.order().unwrap().paused);
    m.rest();
    assert_eq!(m.order(), None);
    key(&mut m, Btn::A);
    let again = m.order().unwrap();
    assert!(again.from_ms == 1_200 && again.turn != turn, "{again:?}");
}

#[test]
fn a_file_that_cant_be_read_says_so_and_is_passed_over() {
    let d = card(&[("Album", "01 One.mp3"), ("Album", "02 Two.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    says(&mut m, 0, Some(End::Bad), true);
    assert_eq!((m.bad(), m.playing()), (Some("01 One.mp3"), false));
    m.tick(BAD_HOLD_MS - 1, 0.0, true);
    assert!(m.bad().is_some(), "still up");
    m.tick(BAD_HOLD_MS, 0.0, true);
    assert_eq!((m.bad(), m.playing(), title(&m).as_deref()), (None, true, Some("Two")));

    // B stops there, A goes on at once, and out of sight nothing waits.
    for (step, playing) in [(Some(Btn::B), false), (Some(Btn::A), true), (None, true)] {
        let mut m = player(&d);
        key(&mut m, Btn::A);
        key(&mut m, Btn::A);
        says(&mut m, 0, Some(End::Bad), true);
        match step {
            Some(btn) => key(&mut m, btn),
            None => m.tick(1, 0.0, false),
        }
        assert_eq!((m.bad(), m.playing()), (None, playing), "{step:?}");
    }
}

#[test]
fn after_three_in_a_row_it_stops_by_itself() {
    let names = ["01 A.mp3", "02 B.mp3", "03 C.mp3", "04 D.mp3"];
    let d = card(&names.map(|n| ("Album", n)));
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    for name in &names[..3] {
        says(&mut m, 0, Some(End::Bad), true);
        assert_eq!(m.bad(), Some(*name));
        m.tick(BAD_HOLD_MS, 0.0, true);
    }
    assert_eq!((m.bad(), m.playing()), (Some(names[2]), false));
}

#[test]
fn a_card_taken_out_is_not_the_files_fault() {
    let d = card(&[("Album", "01 One.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    says(&mut m, 900, None, true);
    says(&mut m, 900, Some(End::Bad), false);
    assert_eq!((m.bad(), m.playing(), m.track().unwrap().1), (None, false, 900));
}

/// A session on a ring the test empties, a track of `tracks` playing in it.
fn playing(tracks: &[(&str, &str)]) -> (TempDir, Session, StubSink) {
    let d = card(tracks);
    write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
    let mut sink = StubSink::new();
    sink.open(32_768).unwrap();
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(sink.clone()));
    to_music(s.app_mut());
    until("the albums", || {
        s.update(0.0);
        !s.app().music().albums().is_empty()
    });
    common::through(s.app_mut(), Btn::A);
    common::through(s.app_mut(), Btn::A);
    (d, s, sink)
}

fn heard(sink: &StubSink) -> bool {
    sink.device_read(sink.ring().queued_frames().max(64)).iter().any(|s| s.unsigned_abs() > 1_000)
}

#[test]
fn a_wav_is_heard_and_a_game_silences_it() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.wav")]);
    until("the music", || {
        s.update(0.001);
        heard(&sink)
    });
    assert!(sink.ring().awake(), "the output stays open");
    // The list keeps L1: back to the shelf first.
    common::through(s.app_mut(), Btn::B);
    common::through(s.app_mut(), Btn::L1);
    assert!(s.app().music().playing(), "it goes on beside the games");
    until("a game in front", || {
        s.update(0.001);
        s.app().selected_stem().is_some()
    });
    s.app_mut().apply(Action::Insert);
    assert!(matches!(s.app().phase(), Phase::Inserting { .. }), "{:?}", s.app().phase());
    s.update(0.001);
    assert_eq!(s.app().music_order(), None);
    assert!(!s.app().music().playing());
    let place = s.app().music().track().unwrap().1;
    for _ in 0..20 {
        s.update(0.001);
        assert!(!heard(&sink), "music under the game");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(s.app().music().track().unwrap().1, place);
}

#[test]
fn an_mp3_is_listed_and_says_it_cant_be_read() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.mp3"), ("Album", "02 Two.flac")]);
    until("its message", || {
        s.update(0.001);
        s.app().music().bad().is_some()
    });
    assert_eq!(s.app().music().bad(), Some("01 One.mp3"));
    assert!(!heard(&sink));
}

#[test]
fn the_lid_stops_it_and_it_waits_for_the_player() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.wav")]);
    until("the music", || {
        s.update(0.001);
        heard(&sink)
    });
    s.app_mut().apply(Action::LidClose);
    assert!(matches!(s.app().phase(), Phase::Doze { .. }), "{:?}", s.app().phase());
    s.update(0.001);
    assert_eq!(s.app().music_order(), None);
    s.app_mut().apply(Action::LidOpen);
    s.update(0.001);
    assert!(matches!(s.app().phase(), Phase::Shelf), "{:?}", s.app().phase());
    assert!(!s.app().music().playing(), "not by itself");
    common::through(s.app_mut(), Btn::A);
    assert!(s.app().music_order().is_some());
}

/// The page has the card to itself, and it opens from the settings, where the music goes on.
#[test]
fn the_web_page_stops_it() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.wav")]);
    until("the music", || {
        s.update(0.001);
        heard(&sink)
    });
    let a = s.app_mut();
    common::connect(a);
    a.set_server_net(ServerNet { ip: || None, ports: Vec::new(), responder: |_| None });
    a.apply(Action::QuickMenu);
    for row in [QuickRow::Network, QuickRow::Server] {
        assert!(a.music_order().is_some(), "setup: it plays in the settings");
        for _ in 0..row.position(&a.hidden_rows()) {
            common::through(a, Btn::Down);
        }
        common::through(a, Btn::A);
    }
    assert!(a.server_open(), "setup");
    s.update(0.001);
    assert_eq!((s.app().music_order(), s.app().music().playing()), (None, false));
}

#[test]
fn it_goes_on_in_the_settings() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.wav")]);
    s.app_mut().apply(Action::QuickMenu);
    assert!(matches!(s.app().phase(), Phase::QuickMenu { .. }));
    until("the music", || {
        s.update(0.001);
        heard(&sink)
    });
    assert!(s.app().music().playing());
}
