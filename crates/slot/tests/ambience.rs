//! The Ambience page: nothing changes until it is asked, and each of its rows does its own thing.

mod common;

use std::sync::Mutex;

use common::{boot, reach, through, tmp_root_with_carts};
use slot::app::App;
use slot::audio::{Click, Sfx, OUTPUT_HZ};
use slot::port_volume::Keys;
use slot::session::Session;
use slot_input::{Action, Btn, RawEvent};
use slot_store::{read_slot_state, write_slot_state, MenuColors, SlotState, SOUND_MAX};
use slot_ui::{tone, QuickRow};

/// The menu colours and `SLOT_RUN` are the process's.
static ALONE: Mutex<()> = Mutex::new(());

fn alone() -> std::sync::MutexGuard<'static, ()> {
    ALONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn on_row(app: &mut App, row: QuickRow) {
    app.apply(Action::QuickMenu);
    for page in [QuickRow::General, QuickRow::Ambience] {
        reach(app, page, App::quick_menu, |a| through(a, Btn::Down));
        through(app, Btn::A);
    }
    assert_eq!(app.quick_menu(), Some(QuickRow::MenuColors));
    reach(app, row, App::quick_menu, |a| through(a, Btn::Down));
}

fn session(state: SlotState) -> (tempfile::TempDir, Session) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(d.path(), &SlotState { clock_set: true, ..state }).unwrap();
    let s = Session::boot(d.path().to_path_buf());
    (d, s)
}

fn heard(s: &Session) -> Vec<i16> {
    let ring = s.audio_ring();
    let mut out = vec![0i16; ring.queued_frames() * 2];
    ring.fill(&mut out);
    out
}

fn peak(samples: &[i16]) -> u16 {
    samples.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)
}

#[test]
fn an_older_card_keeps_its_colours_and_its_sounds() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let s = read_slot_state(d.path());
    assert_eq!(
        (s.menu_colors, s.cart_sounds, s.button_sounds, s.silent_start),
        (MenuColors::Original, SOUND_MAX, 0, false)
    );
    // Nor does the card say a word of a page nobody opened.
    write_slot_state(d.path(), &SlotState::default()).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    for key in ["menu_colors", "cart_sounds", "button_sounds", "silent_start"] {
        assert!(!text.contains(key), "{key} in {text}");
    }
    // What cannot be read is as if it were not there.
    std::fs::write(d.path().join("Config/slot.state"), format!("{text}menu_colors=pink\ncart_sounds=99\n")).unwrap();
    let s = read_slot_state(d.path());
    assert_eq!((s.menu_colors, s.cart_sounds), (MenuColors::Original, SOUND_MAX));
}

#[test]
fn the_page_is_kept_on_the_card() {
    let set = SlotState {
        menu_colors: MenuColors::Plum,
        cart_sounds: 3,
        button_sounds: 7,
        silent_start: true,
        ..SlotState::default()
    };
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(d.path(), &set).unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(
        (s.menu_colors, s.cart_sounds, s.button_sounds, s.silent_start),
        (MenuColors::Plum, 3, 7, true)
    );
}

#[test]
fn new_colours_start_slot_again_once_the_row_is_left() {
    let _alone = alone();
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    on_row(&mut a, QuickRow::MenuColors);
    for _ in 0..2 {
        through(&mut a, Btn::Right);
        a.update(1.0 / 60.0);
    }
    assert_eq!(tone::current(), MenuColors::Forest, "the ground does not wait");
    assert!(!a.relaunching(), "not while the player is choosing");
    through(&mut a, Btn::Down);
    a.update(1.0 / 60.0);
    assert!(a.relaunching());

    // Back to the colours the faces have: nothing to draw again.
    let mut a = boot(d.path());
    on_row(&mut a, QuickRow::MenuColors);
    through(&mut a, Btn::Right);
    through(&mut a, Btn::Left);
    through(&mut a, Btn::B);
    a.update(1.0 / 60.0);
    assert!(!a.relaunching());
    tone::set(MenuColors::Original);
}

#[test]
fn the_cartridge_sounds_have_a_volume_of_their_own() {
    let play = |cart_sounds| {
        let (_d, mut s) = session(SlotState { cart_sounds, volume: 100, ..SlotState::default() });
        s.play_sfx(Sfx::Insert);
        heard(&s)
    };
    let rate = session(SlotState::default()).1.audio_ring().sample_rate();
    let full = play(SOUND_MAX);
    assert_eq!(full[..], Sfx::Insert.render(rate)[..full.len()], "as it was recorded");
    let half = peak(&play(5));
    assert!(half > 0 && half * 2 < peak(&full), "{half} against {}", peak(&full));
    assert_eq!(peak(&play(0)), 0);
}

#[test]
fn the_buttons_click_only_when_asked_and_never_in_a_game() {
    let press = |s: &mut Session, btn| {
        s.feed(vec![RawEvent::Down(btn)], 0);
        s.feed(vec![RawEvent::Up(btn)], 10);
        heard(s)
    };
    let (_d, mut s) = session(SlotState::default());
    assert!(press(&mut s, Btn::Right).is_empty(), "the buttons made no sound before");

    let (_d, mut s) = session(SlotState { button_sounds: SOUND_MAX, ..SlotState::default() });
    let shelf = press(&mut s, Btn::Right);
    assert!(peak(&shelf) > 0);
    assert!(press(&mut s, Btn::VolDown).is_empty());

    let (_d, mut s) = session(SlotState { button_sounds: SOUND_MAX, muted: true, ..SlotState::default() });
    assert_eq!(peak(&press(&mut s, Btn::Right)), 0, "a mute is a mute");
}

#[test]
fn the_clicks_are_short_clean_and_not_all_alike() {
    let all = [Click::Move, Click::Press, Click::Back].map(|c| c.render(OUTPUT_HZ));
    for v in &all {
        assert!(v.len() / 2 < OUTPUT_HZ as usize / 10, "a click, not a note");
        assert!(v.chunks_exact(2).all(|c| c[0] == c[1]));
        assert!(v[..2].iter().chain(&v[v.len() - 8..]).all(|s| s.abs() < 200), "a step at an end");
        assert!((2_000..16_000).contains(&peak(v)), "{}", peak(v));
    }
    assert!(all[0] != all[1] && all[1] != all[2]);
}

#[test]
fn a_silent_start_lasts_until_the_player_reaches_for_the_sound() {
    let _alone = alone();
    let run = tempfile::tempdir().unwrap();
    std::env::set_var("SLOT_RUN", run.path());
    let d = tmp_root_with_carts(&["Emerald"]);
    let on = SlotState { clock_set: true, silent_start: true, volume: 40, ..SlotState::default() };
    write_slot_state(d.path(), &on).unwrap();

    let mut a = App::boot(d.path());
    assert_eq!((a.muted(), a.output_volume()), (true, 0));
    assert!(!read_slot_state(d.path()).muted, "the card's own mute is left alone");
    // Started again before any sound was asked for: still silent.
    assert!(App::boot(d.path()).muted());

    a.apply(Action::VolumeUp);
    assert!(!a.muted() && a.output_volume() > 40);
    assert!(!App::boot(d.path()).muted(), "back from a PC game, the sound stays");

    // The console was off: /run is empty again.
    std::fs::remove_file(run.path().join("slot-heard")).unwrap();
    let mut a = App::boot(d.path());
    a.apply(Action::MuteToggle);
    assert!(!a.muted(), "the mute lifts it too");

    // Asked for in the middle of a session, it waits for the next time the console is on.
    std::fs::remove_file(run.path().join("slot-heard")).unwrap();
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(d.path(), &SlotState { silent_start: false, ..on }).unwrap();
    let mut a = App::boot(d.path());
    assert!(!a.muted() && !run.path().join("slot-heard").exists());
    on_row(&mut a, QuickRow::SilentStart);
    through(&mut a, Btn::Right);
    assert!(!a.muted());
    a.update(2.0);
    assert!(!App::boot(d.path()).muted());
    std::env::remove_var("SLOT_RUN");
}

#[test]
fn new_colours_never_hold_back_the_sleep_nor_the_power() {
    let _alone = alone();
    for stop in [Action::PowerOff, Action::PowerTap, Action::LidClose] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let mut a = boot(d.path());
        on_row(&mut a, QuickRow::MenuColors);
        through(&mut a, Btn::Right);
        a.apply(stop);
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
        assert!(!a.relaunching(), "{stop:?} in {:?}", a.phase());
    }
    tone::set(MenuColors::Original);
}

#[test]
fn a_silent_start_goes_on_in_a_pc_game_and_leaves_the_card_alone() {
    let saved = SlotState { volume: 40, silent_start: true, ..SlotState::default() };
    let keys = || Keys::new(Some(saved.clone())).quiet(true);
    let press = |keys: &mut Keys, btns: &[Btn]| {
        btns.iter().for_each(|b| { keys.feed(RawEvent::Down(*b), 0, false); });
        btns.iter().for_each(|b| { keys.feed(RawEvent::Up(*b), 20, false); });
    };
    assert_eq!((keys().output(false), keys().output(true)), (0, 0));
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(d.path(), &saved).unwrap();
    keys().save(d.path());
    assert!(!read_slot_state(d.path()).muted);

    let mut k = keys();
    press(&mut k, &[Btn::VolUp]);
    assert!(!k.is_quiet() && k.output(false) > 40);
    let mut k = keys();
    press(&mut k, &[Btn::VolUp, Btn::VolDown]);
    assert_eq!(k.output(false), 40, "the mute lifts it too");
}
