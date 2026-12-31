mod common;

use std::time::{Duration, Instant};

use slot::app::Phase;
use slot::emu::Speed;
use slot::session::Session;
use slot_input::{Btn, Millis, RawEvent};
use slot_store::{
    write_shortcuts, write_slot_state, Binding, Core, Device, Modifier, Shortcut, ShortcutKeys,
    SlotState,
};
use slot_ui::QuickRow;
use tempfile::TempDir;

const BAIL: Duration = Duration::from_secs(5);

fn session_playing() -> (Session, TempDir, Millis) {
    session_playing_with(&ShortcutKeys::default())
}

fn session_playing_with(keys: &ShortcutKeys) -> (Session, TempDir, Millis) {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_shortcuts(d.path(), keys).expect("write shortcuts");
    common::write_retail_header(&d, "Emerald", "POKEMON RUBY", "AXVE");
    slot_store::write_selected_core(d.path(), slot_store::Platform::Gba, "Emerald", Core::Mgba)
        .expect("write core");
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            ..Default::default()
        },
    )
    .expect("write slot.state");
    let mut s = Session::boot(d.path().to_path_buf());
    let mut now: Millis = 0;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        step(&mut s, &mut now, &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    (s, d, now)
}

fn step(s: &mut Session, now: &mut Millis, events: &[RawEvent]) {
    *now += 16;
    s.feed(events.iter().copied(), *now);
    s.update(1.0 / 60.0);
}

fn tap(s: &mut Session, now: &mut Millis, btn: Btn) {
    step(s, now, &[RawEvent::Down(btn)]);
    step(s, now, &[RawEvent::Up(btn)]);
}

fn runs_at(s: &mut Session, now: &mut Millis, want: Speed) -> bool {
    let deadline = Instant::now() + BAIL;
    while s.observed_speed() != Some(want) {
        if Instant::now() >= deadline {
            return false;
        }
        step(s, now, &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

fn open_menu(s: &mut Session, now: &mut Millis) {
    tap(s, now, Btn::Menu);
    for _ in 0..30 {
        if s.app().in_game_menu().is_some() {
            return;
        }
        step(s, now, &[]);
    }
    panic!("a tap of MENU never opened the in-game menu");
}

/// Walks the open in-game menu down to a row of its Screen page. Each row is looked for by name,
/// since the rows a page shows, and so the presses it takes, change with the game and the build.
fn go_to(s: &mut Session, now: &mut Millis, row: QuickRow) {
    for step in [QuickRow::More, QuickRow::Settings, QuickRow::PlayScreen, row] {
        for _ in 0..16 {
            if s.app().in_game_menu() == Some(step) {
                break;
            }
            tap(s, now, Btn::Down);
        }
        assert_eq!(s.app().in_game_menu(), Some(step), "never reached {step:?}");
        if step != row {
            tap(s, now, Btn::A);
        }
    }
}

#[test]
fn menu_alone_cancels_capture_without_saving_or_resuming() {
    let (mut s, d, mut now) = session_playing();
    open_menu(&mut s, &mut now);
    for row in [
        QuickRow::More,
        QuickRow::Settings,
        QuickRow::PlayControls,
        QuickRow::GameA,
    ] {
        common::reach(
            &mut s,
            row,
            |s| s.app().in_game_menu(),
            |s| tap(s, &mut now, Btn::Down),
        );
        tap(&mut s, &mut now, Btn::A);
    }
    let before = s.app().controls();
    let path = d.path().join("Config/controls.txt");
    assert!(!path.exists());
    assert_eq!(s.app().capture_row(), Some(QuickRow::GameA));
    step(&mut s, &mut now, &[RawEvent::Down(Btn::Menu)]);
    assert!(s.app().capturing());
    step(&mut s, &mut now, &[RawEvent::Up(Btn::Menu)]);
    assert!(!s.app().capturing());
    for _ in 0..30 {
        step(&mut s, &mut now, &[]);
    }
    assert_eq!(s.app().in_game_menu(), Some(QuickRow::GameA));
    assert_eq!(s.app().controls(), before);
    assert!(!path.exists());
    assert_eq!(s.pad_sent(), 0);
    assert!(runs_at(&mut s, &mut now, Speed::Paused));
}

#[test]
fn the_in_game_menu_pauses_the_game_and_resume_runs_it_again() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    open_menu(&mut s, &mut now);
    assert_eq!(s.app().in_game_menu(), Some(QuickRow::Resume));
    assert!(
        runs_at(&mut s, &mut now, Speed::Paused),
        "the game ran on behind the menu"
    );
    tap(&mut s, &mut now, Btn::B);
    assert_eq!(s.app().in_game_menu(), None);
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "resume left the game paused"
    );
}

#[test]
fn colour_correction_changed_behind_the_menu_redraws_the_paused_frame() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    open_menu(&mut s, &mut now);
    assert!(runs_at(&mut s, &mut now, Speed::Paused));
    go_to(&mut s, &mut now, QuickRow::ColourCorrection);
    let shown = s.emu().map(|e| e.published_count()).expect("no core");
    tap(&mut s, &mut now, Btn::Right);
    let deadline = Instant::now() + BAIL;
    while s.emu().map(|e| e.published_count()) == Some(shown) {
        assert!(
            Instant::now() < deadline,
            "the paused frame was never redrawn"
        );
        step(&mut s, &mut now, &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(s.observed_speed(), Some(Speed::Paused));
}

#[test]
fn frame_blending_changed_behind_the_menu_reaches_the_gpu_and_leaves_the_core_paused() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    open_menu(&mut s, &mut now);
    assert!(runs_at(&mut s, &mut now, Speed::Paused));
    go_to(&mut s, &mut now, QuickRow::Blending);
    assert_eq!(s.app().frame_blend(), slot_gfx::FrameBlend::Off);
    tap(&mut s, &mut now, Btn::Right);
    assert_eq!(s.app().frame_blend(), slot_gfx::FrameBlend::Mix);
    assert!(runs_at(&mut s, &mut now, Speed::Paused));
}

#[test]
fn locked_fast_forward_pauses_behind_the_menu_and_comes_back_locked() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    tap(&mut s, &mut now, Btn::R2);
    tap(&mut s, &mut now, Btn::R2);
    assert!(
        runs_at(&mut s, &mut now, Speed::Fast),
        "a double tap of R2 never locked fast forward"
    );
    open_menu(&mut s, &mut now);
    assert!(
        runs_at(&mut s, &mut now, Speed::Paused),
        "fast forward ran on behind the menu"
    );
    tap(&mut s, &mut now, Btn::B);
    assert!(
        runs_at(&mut s, &mut now, Speed::Fast),
        "fast forward came back unlocked"
    );
}

#[test]
fn a_double_tap_of_menu_in_game_opens_the_switcher_and_b_goes_back_to_the_game() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    s.app_mut().apply(slot_input::Action::SaveState);
    tap(&mut s, &mut now, Btn::Menu);
    tap(&mut s, &mut now, Btn::Menu);
    assert!(
        matches!(s.app().phase(), Phase::Polaroids { .. }),
        "{:?}",
        s.app().phase()
    );
    for _ in 0..30 {
        step(&mut s, &mut now, &[]);
    }
    tap(&mut s, &mut now, Btn::B);
    assert!(matches!(s.app().phase(), Phase::Playing { .. }));
    assert_eq!(s.app().in_game_menu(), None);
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game stayed paused"
    );
}

#[test]
fn fast_forward_cannot_be_locked_from_inside_the_menu() {
    let (mut s, _d, mut now) = session_playing();
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    open_menu(&mut s, &mut now);
    tap(&mut s, &mut now, Btn::R2);
    tap(&mut s, &mut now, Btn::R2);
    tap(&mut s, &mut now, Btn::B);
    assert_eq!(s.app().in_game_menu(), None);
    assert!(runs_at(&mut s, &mut now, Speed::Normal));
    for _ in 0..20 {
        step(&mut s, &mut now, &[]);
        std::thread::sleep(Duration::from_millis(1));
        assert_eq!(
            s.observed_speed(),
            Some(Speed::Normal),
            "R2 pressed in the menu fast forwarded the game on resume"
        );
    }
}

#[test]
fn select_and_start_bound_to_reset_offers_undo_reset_in_the_menu() {
    let mut keys = ShortcutKeys::default();
    keys.set(
        Shortcut::Reset,
        Binding::with(Modifier::Select, Device::Start),
    );
    let (mut s, _d, mut now) = session_playing_with(&keys);
    assert!(
        runs_at(&mut s, &mut now, Speed::Normal),
        "the game never ran"
    );
    step(&mut s, &mut now, &[RawEvent::Down(Btn::Select)]);
    step(&mut s, &mut now, &[RawEvent::Down(Btn::Start)]);
    step(&mut s, &mut now, &[RawEvent::Up(Btn::Start)]);
    step(&mut s, &mut now, &[RawEvent::Up(Btn::Select)]);
    for _ in 0..30 {
        step(&mut s, &mut now, &[]);
    }
    assert_eq!(s.app().undo_label(), Some("undo reset"));
    open_menu(&mut s, &mut now);
    assert!(!s.app().in_game_hidden().contains(&QuickRow::UndoReset));
}

/// Through the real buttons: none of what is pressed at the keyboard reaches the game, which
/// stays paused, its sound with it.
#[test]
fn the_game_hears_nothing_of_a_note_being_typed() {
    let (mut s, d, mut now) = session_playing();
    assert!(runs_at(&mut s, &mut now, Speed::Normal), "the game never ran");
    open_menu(&mut s, &mut now);
    for row in [QuickRow::More, QuickRow::Notes] {
        for _ in 0..16 {
            if s.app().in_game_menu() == Some(row) {
                break;
            }
            tap(&mut s, &mut now, Btn::Down);
        }
        assert_eq!(s.app().in_game_menu(), Some(row));
        tap(&mut s, &mut now, Btn::A);
    }
    tap(&mut s, &mut now, Btn::A);
    assert!(s.app().keyboard().is_some(), "no keyboard");
    assert!(runs_at(&mut s, &mut now, Speed::Paused));
    let shown = s.frames_published();
    let every = [Btn::A, Btn::B, Btn::X, Btn::A, Btn::Select, Btn::L1, Btn::R1, Btn::Up, Btn::Down];
    for btn in every {
        step(&mut s, &mut now, &[RawEvent::Down(btn)]);
        assert_eq!(s.pad_sent(), 0, "{btn:?} reached the game");
        step(&mut s, &mut now, &[RawEvent::Up(btn)]);
    }
    std::thread::sleep(Duration::from_millis(50));
    step(&mut s, &mut now, &[]);
    assert_eq!(s.observed_speed(), Some(Speed::Paused));
    assert_eq!(s.frames_published(), shown, "the game ran behind the keyboard");
    step(&mut s, &mut now, &[RawEvent::Down(Btn::Start)]);
    assert!(s.app().keyboard().is_none());
    assert_eq!(s.pad_sent(), 0, "START reached the game");
    step(&mut s, &mut now, &[RawEvent::Up(Btn::Start)]);
    assert_eq!(s.observed_speed(), Some(Speed::Paused), "the game ran behind the list");
    assert!(d.path().join("Notes/GBA/Emerald.txt").is_file());
}
