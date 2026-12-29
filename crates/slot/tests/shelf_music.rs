//! The music of the shelf: off until it is asked for, under the games, never beside one.

mod common;
#[path = "common/wav.rs"]
mod made;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{reach, through, tmp_root_with_carts};
use made::wav;
use slot::app::{App, Phase};
use slot::audio::{AudioSink, Ring, StubSink};
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, SlotState, SOUND_MAX};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const RATE: u32 = 8_000;

fn put(root: &Path, file: &str, sound: Vec<u8>) {
    let dir = root.join("Music/Album");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), sound).unwrap();
}

fn good() -> Vec<u8> {
    wav(1, 16, 1, RATE, RATE as usize * 20)
}

fn session(d: &TempDir, shelf_music: u8) -> (Session, StubSink) {
    let state = SlotState { clock_set: true, shelf_music, volume: 100, ..SlotState::default() };
    write_slot_state(d.path(), &state).unwrap();
    let mut sink = StubSink::new();
    sink.open(32_768).unwrap();
    (Session::boot_with(d.path().to_owned(), Box::new(sink.clone())), sink)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn peak(sink: &StubSink) -> u16 {
    let out = sink.device_read(sink.ring().queued_frames().max(64));
    out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
}

fn plays(s: &mut Session, sink: &StubSink) {
    until("the music", || {
        s.update(0.001);
        peak(sink) > 1_000
    });
}

fn on_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    for page in [QuickRow::General, QuickRow::Ambience] {
        reach(a, page, App::quick_menu, |a| through(a, Btn::Down));
        through(a, Btn::A);
    }
    reach(a, QuickRow::ShelfMusic, App::quick_menu, |a| through(a, Btn::Down));
}

fn value(a: &App) -> Option<QuickValue> {
    a.quick_value(QuickRow::ShelfMusic)
}

#[test]
fn it_is_off_until_asked_and_then_reads_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "1.wav", good());
    assert_eq!(read_slot_state(d.path()).shelf_music, 0);
    let (mut s, sink) = session(&d, 0);
    assert!(!std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap().contains("shelf_music"));
    for _ in 0..100 {
        s.update(0.001);
        assert_eq!((s.app().music_order(), peak(&sink)), (None, 0));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(s.app().music().albums().is_empty(), "the folder was read");
    assert!(!sink.ring().awake(), "the output is held open");

    on_row(s.app_mut());
    assert_eq!(value(s.app()), Some(QuickValue::Off));
    for _ in 0..SOUND_MAX {
        through(s.app_mut(), Btn::Right);
    }
    plays(&mut s, &sink);
    assert_eq!(value(s.app()), Some(QuickValue::Level10));
    s.update(2.0);
    assert_eq!(read_slot_state(d.path()).shelf_music, SOUND_MAX);
}

#[test]
fn a_game_fades_it_out_and_it_goes_on_from_there_afterwards() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    put(d.path(), "1.wav", good());
    put(d.path(), "2.wav", good());
    let (mut s, sink) = session(&d, SOUND_MAX);
    plays(&mut s, &sink);
    until("a full ring", || sink.ring().queued_frames() > 2_000);
    s.update(0.0);
    let before = s.app().music_order().unwrap();

    s.app_mut().apply(Action::Insert);
    assert!(matches!(s.app().phase(), Phase::Inserting { .. }), "{:?}", s.app().phase());
    assert_eq!(s.app().music_order(), None);
    s.update(0.0);
    assert!(s.app().music().shelf_order().is_none());
    s.app_mut().apply(Action::Eject);
    until("the shelf again", || {
        s.update(0.02);
        assert!(!matches!(s.app().phase(), Phase::Playing { .. }) || s.app().music_order().is_none());
        if matches!(s.app().phase(), Phase::Playing { .. }) {
            s.app_mut().apply(Action::Eject);
        }
        matches!(s.app().phase(), Phase::Shelf) && s.app().music_order().is_some()
    });
    let after = s.app().music_order().unwrap();
    assert_eq!(after.path, before.path);
    assert!(after.from_ms >= before.from_ms && after.turn > before.turn, "{before:?} {after:?}");
}

#[test]
fn the_player_goes_first() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "1.wav", good());
    let (mut s, sink) = session(&d, 5);
    plays(&mut s, &sink);
    assert_eq!(s.app().music_volume(), 50);
    for _ in 0..40 {
        if s.app().shelf_key() == "music" {
            break;
        }
        through(s.app_mut(), Btn::R1);
    }
    assert_eq!(s.app().shelf_key(), "music");
    s.update(0.0);
    assert_eq!(s.app().music_order(), None, "the tapes are the player's");
    through(s.app_mut(), Btn::A);
    through(s.app_mut(), Btn::A);
    let player = s.app().music_order().expect("the player's track");
    assert_eq!(s.app().music_volume(), 100, "at the console's own volume");
    // Beside the games, playing or paused, the track is still the player's.
    for paused in [false, true] {
        if paused {
            for _ in 0..40 {
                if s.app().shelf_key() == "music" {
                    break;
                }
                through(s.app_mut(), Btn::R1);
            }
            through(s.app_mut(), Btn::Start);
            through(s.app_mut(), Btn::A);
            assert!(!s.app().music().playing());
        }
        through(s.app_mut(), Btn::B);
        through(s.app_mut(), Btn::B);
        through(s.app_mut(), Btn::L1);
        assert_ne!(s.app().shelf_key(), "music");
        s.update(0.0);
        let order = s.app().music_order().unwrap();
        assert_eq!((order.turn, order.paused), (player.turn, paused));
    }
    // Nor when the track was moved while it was paused.
    for moved in [Btn::Right, Btn::R1] {
        while s.app().shelf_key() != "music" {
            through(s.app_mut(), Btn::R1);
        }
        through(s.app_mut(), Btn::Start);
        through(s.app_mut(), moved);
        through(s.app_mut(), Btn::B);
        through(s.app_mut(), Btn::B);
        through(s.app_mut(), Btn::L1);
        assert_ne!(s.app().shelf_key(), "music");
        s.update(0.0);
        assert_eq!(s.app().music().shelf_order(), None, "{moved:?}");
    }
}

#[test]
fn a_mute_stops_it_and_the_lid_too() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "1.wav", good());
    let (mut s, sink) = session(&d, SOUND_MAX);
    plays(&mut s, &sink);
    s.app_mut().apply(Action::MuteToggle);
    s.update(0.001);
    assert_eq!(s.app().music_order(), None);
    s.app_mut().apply(Action::MuteToggle);
    plays(&mut s, &sink);
    s.app_mut().apply(Action::LidClose);
    s.update(0.001);
    assert_eq!(s.app().music_order(), None, "{:?}", s.app().phase());
}

#[test]
fn a_card_with_nothing_to_play_says_so() {
    let bare = tmp_root_with_carts(&["Emerald"]);
    let bad = tmp_root_with_carts(&["Emerald"]);
    put(bad.path(), "1.mp3", b"ID3 not read".to_vec());
    put(bad.path(), "2.wav", b"RIFF".to_vec());
    let empty = tmp_root_with_carts(&["Emerald"]);
    std::fs::create_dir_all(empty.path().join("Music")).unwrap();
    for d in [bare, bad, empty] {
        let (mut s, _sink) = session(&d, 4);
        until("it is said", || {
            s.update(0.001);
            value(s.app()) == Some(QuickValue::NoMusic)
        });
        for _ in 0..50 {
            s.update(0.001);
            assert_eq!(s.app().music_order(), None);
        }
        on_row(s.app_mut());
        through(s.app_mut(), Btn::Right);
        assert_eq!(s.app().shelf_music(), 4);
        through(s.app_mut(), Btn::Left);
        assert_eq!(value(s.app()), Some(QuickValue::Off), "off at once");
    }
}

#[test]
fn a_fade_goes_down_to_nothing_and_keeps_its_length() {
    let ring = Ring::new(1_000);
    ring.fade();
    ring.push(&[10_000; 1_600]);
    ring.fade();
    assert_eq!(ring.queued_frames(), 800);
    let mut out = [0i16; 1_600];
    ring.fill(&mut out);
    assert!(out[0] > 9_900 && out[1_599] == 0);
    assert!(out.windows(2).all(|w| w[0] >= w[1] && w[0] - w[1] < 20), "a step is a click");
}
