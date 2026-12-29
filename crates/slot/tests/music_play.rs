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
    m.input(Action::GbaDown(btn), 0);
}

fn title(m: &Music) -> Option<String> {
    m.track().map(|(t, _)| t.title.clone())
}

fn says(m: &mut Music, ms: u64, end: Option<End>, card_in: bool) {
    let turn = m.order().expect("a track in the ring").turn;
    m.heard(Heard { turn, ms, end, ..Heard::default() }, 0, card_in);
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
    assert_eq!((a.music().view(), says_shelf(&a)), (View::List, false));
    common::through(&mut a, Btn::L1);
    assert_eq!((a.shelf_key().as_str(), title(a.music()).as_deref()), ("music", Some("One")));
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
    // The whole tape again, then the same track again, as Y says; then to the end once more.
    for (times, after) in [(1, "One"), (2, "Two"), (3, "One")] {
        let mut m = player(&d);
        [Btn::A, Btn::A, Btn::R1].into_iter().for_each(|b| key(&mut m, b));
        (0..times).for_each(|_| key(&mut m, Btn::Y));
        says(&mut m, 5_000, Some(End::Done), true);
        assert_eq!((title(&m).as_deref(), m.playing()), (Some(after), times < 3), "{times}");
    }
}

#[test]
fn what_the_ring_says_of_the_track_before_is_not_heard() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    let old = m.order().unwrap().turn;
    key(&mut m, Btn::R1);
    m.heard(Heard { turn: old, ms: 5_000, end: Some(End::Done), ..Heard::default() }, 0, true);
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
    let (s, sink) = session(&d);
    (d, s, sink)
}

fn session(d: &TempDir) -> (Session, StubSink) {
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
    (s, sink)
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
    // The player and the list keep L1: back to the shelf first.
    common::through(s.app_mut(), Btn::B);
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
fn a_damaged_mp3_is_listed_and_says_it_cant_be_read() {
    let (_d, mut s, sink) = playing(&[("Album", "01 One.mp3"), ("Album", "02 Two.flac")]);
    until("its message", || {
        s.update(0.001);
        s.app().music().bad().is_some()
    });
    assert_eq!(s.app().music().bad(), Some("01 One.mp3"));
    assert!(!heard(&sink));
}

/// Each format by its name alone, under the title it says itself.
#[test]
fn an_mp3_a_flac_an_ogg_and_an_m4a_are_heard() {
    let d = card(&[]);
    let album = d.path().join("Music/Album");
    std::fs::create_dir_all(&album).unwrap();
    let kinds = ["flac", "m4a", "mp3", "ogg"];
    for (i, kind) in kinds.iter().enumerate() {
        let from = format!("{}/tests/fixtures/music/tone.{kind}", env!("CARGO_MANIFEST_DIR"));
        std::fs::copy(from, album.join(format!("0{i} Name.{kind}"))).unwrap();
    }
    let (mut s, sink) = session(&d);
    for kind in kinds {
        until(kind, || {
            s.update(0.001);
            assert_eq!(s.app().music().bad(), None);
            let (track, _) = s.app().music().track().unwrap();
            track.file.ends_with(kind) && heard(&sink)
        });
        until("its title", || {
            s.update(0.001);
            player_page(s.app()).title == "Été à la mer"
        });
        assert_eq!(player_page(s.app()).artist, "Floppy");
        assert!(s.app().music().track_length().is_some());
        common::through(s.app_mut(), Btn::R1);
    }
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

#[test]
fn left_and_right_go_back_and_forward_ten_seconds() {
    let d = card(&[("Album", "02 Next.wav")]);
    put(d.path(), "Album", "01 Long.wav", 40_000);
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    assert_eq!(m.view(), View::Player);
    until("its length", || {
        m.tick(0, 0.0, true);
        m.track_length().is_some()
    });
    let place = |m: &Music| m.track().unwrap().1;
    says(&mut m, 3_000, None, true);
    let before = m.order().unwrap().turn;
    key(&mut m, Btn::Right);
    let order = m.order().unwrap();
    assert!(place(&m) == 13_000 && order.from_ms == 13_000 && order.turn != before && !order.paused);
    key(&mut m, Btn::Left);
    key(&mut m, Btn::Left);
    assert_eq!(place(&m), 0);
    // Never past the end, so never on the next track.
    (0..9).for_each(|_| key(&mut m, Btn::Right));
    assert_eq!((place(&m), title(&m).as_deref()), (39_000, Some("Long")));
    // Paused, it moves and stays paused, then starts from there.
    key(&mut m, Btn::A);
    key(&mut m, Btn::Left);
    assert_eq!((m.playing(), m.order(), place(&m)), (false, None, 29_000));
    key(&mut m, Btn::A);
    assert_eq!(m.order().unwrap().from_ms, 29_000);
}

#[test]
fn start_opens_the_player_and_b_goes_back_to_the_track() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav"), ("Other", "01 Three.wav")]);
    let mut m = player(&d);
    key(&mut m, Btn::Start);
    assert_eq!(m.view(), View::Shelf, "nothing in it yet");
    key(&mut m, Btn::A);
    key(&mut m, Btn::Start);
    assert_eq!(m.view(), View::List);
    key(&mut m, Btn::A);
    key(&mut m, Btn::R1);
    key(&mut m, Btn::B);
    // Pausing from the list leaves the player there.
    key(&mut m, Btn::A);
    assert_eq!((m.view(), m.playing()), (View::List, false), "the row of the track that plays");
    key(&mut m, Btn::B);
    key(&mut m, Btn::Right);
    key(&mut m, Btn::Start);
    assert_eq!(m.view(), View::Player);
    key(&mut m, Btn::B);
    key(&mut m, Btn::A);
    assert_eq!((title(&m).as_deref(), m.playing()), (Some("Two"), true), "its own tape, its own row");
}

#[test]
fn shuffle_holds_for_the_next_tape_too() {
    let names: Vec<String> = (10..40).map(|i| format!("{i} T{i}.wav")).collect();
    let d = card(&names.iter().map(|n| ("Album", n.as_str())).collect::<Vec<_>>());
    let mut m = player(&d);
    key(&mut m, Btn::A);
    key(&mut m, Btn::A);
    let heard = |m: &mut Music| -> Vec<String> {
        (0..30)
            .map(|_| {
                let t = title(m).unwrap();
                key(m, Btn::R1);
                t
            })
            .collect()
    };
    let tape = heard(&mut m);
    key(&mut m, Btn::X);
    let drawn = heard(&mut m);
    assert!(drawn[0] == tape[0] && drawn != tape);
    key(&mut m, Btn::B);
    key(&mut m, Btn::Down);
    key(&mut m, Btn::A);
    let again = heard(&mut m);
    assert!(again[0] == tape[1] && again[1..4] != tape[2..5], "{again:?}");
}

#[test]
fn the_volume_turns_with_up_and_down_in_the_player_alone() {
    let (_d, mut s, _) = playing(&[("Album", "01 One.wav")]);
    let a = s.app_mut();
    let was = a.volume();
    common::through(a, Btn::Down);
    assert!(a.volume() < was);
    common::through(a, Btn::Up);
    assert_eq!(a.volume(), was);
    common::through(a, Btn::B);
    common::through(a, Btn::Down);
    assert_eq!(a.volume(), was, "the list's rows");
}

/// A child gets the same player: its buttons, but still no menu.
#[test]
fn a_child_has_every_button_of_the_player() {
    let d = card(&[("Album", "01 One.wav"), ("Album", "02 Two.wav")]);
    let mut a = boot(&d, SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() });
    to_music(&mut a);
    until("the albums", || {
        a.update(0.0);
        !a.music().albums().is_empty()
    });
    [Btn::A, Btn::A, Btn::R1].into_iter().for_each(|b| common::through(&mut a, b));
    assert_eq!(title(a.music()).as_deref(), Some("Two"));
    common::through(&mut a, Btn::B);
    common::through(&mut a, Btn::Start);
    assert_eq!(a.music().view(), View::Player);
    a.apply(Action::QuickMenu);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert!(!slot::music::faces::of(&a).unwrap().menu, "nor does the bar say so");
}

fn player_page(a: &App) -> slot_ui::music::PlayerView {
    match slot::music::faces::of(a).expect("the music's screen").page {
        slot_ui::music::Page::Player(view) => view,
        page => panic!("{page:?}"),
    }
}

/// Where the tape starts, and whether anything stands on the last row.
fn drawn(a: &App) -> (usize, bool) {
    let face = slot::music::faces::of(a).unwrap().picture();
    let (w, h) = (face.w as usize, face.h as usize);
    let solid = |x: usize, y: usize| face.rgba[(y * w + x) * 4 + 3] == 255;
    ((0..h).find(|y| solid(40, *y)).unwrap(), (0..w).any(|x| solid(x, h - 1)))
}

/// Playing, nothing of the slot bar is left; paused, it is back with what the buttons do.
#[test]
fn the_slot_bar_leaves_while_it_plays() {
    let (_d, mut s, _) = playing(&[("Album", "01 One.wav")]);
    let a = s.app_mut();
    assert_eq!(player_page(a).out, 0);
    a.update(0.05);
    let on_its_way = player_page(a).out;
    assert!((1..slot_ui::music::BAR).contains(&on_its_way), "{on_its_way}");
    (0..60).for_each(|_| a.update(1.0 / 60.0));
    assert_eq!(player_page(a).out, slot_ui::music::BAR);
    let (top, bar) = drawn(a);
    assert!(!bar);
    common::through(a, Btn::A);
    (0..60).for_each(|_| a.update(1.0 / 60.0));
    assert_eq!((player_page(a).out, player_page(a).playing), (0, false));
    assert_eq!(drawn(a), (top - 8, true), "its room is given back while it plays");
}

/// The bars are those of the file, and fall when it stops.
#[test]
fn the_bars_follow_the_sound() {
    let d = card(&[]);
    std::fs::create_dir_all(d.path().join("Music/Album")).unwrap();
    // A square wave of 500 Hz in the middle of the file, silence around it.
    let mut file = wav(1, 16, 1, RATE, RATE as usize * 6);
    for (i, s) in file[made::DATA..].chunks_exact_mut(2).enumerate() {
        let loud = (RATE as usize..RATE as usize * 6).contains(&i);
        let v: i16 = if !loud { 0 } else if i / 8 % 2 == 0 { 20_000 } else { -20_000 };
        s.copy_from_slice(&v.to_le_bytes());
    }
    std::fs::write(d.path().join("Music/Album/01 One.wav"), file).unwrap();
    let (mut s, sink) = session(&d);
    let mut quiet = false;
    until("the bars", || {
        s.update(0.02);
        sink.device_read(640);
        let bars = player_page(s.app()).levels;
        quiet |= s.app().music().track().unwrap().1 > 300 && bars.iter().all(|b| *b == 0);
        bars.iter().any(|b| *b >= 6)
    });
    assert!(quiet, "none on the silence before");
    let bars = player_page(s.app()).levels;
    let top = (0..bars.len()).max_by_key(|i| bars[*i]).unwrap();
    assert!((5..=9).contains(&top), "{bars:?}");
    common::through(s.app_mut(), Btn::A);
    assert!(player_page(s.app()).levels.is_empty());
}
