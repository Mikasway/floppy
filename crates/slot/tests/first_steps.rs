//! What a new card shows, from the language to the page that adds games, each step passed with
//! one button and never seen again. A card already used sees none of it. `SCRATCH_PNG_DIR` keeps
//! the pictures of the two questions.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::first_steps::{first_step_faces, FirstStep};
use slot::app::{App, Phase};
use slot::empty_shelf::EmptyShelf;
use slot::wifi::{Backend, Cmd, Fake, Wifi};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, KidMode, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::QuickRow;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App) {
    for _ in 0..4 {
        let t = a.now();
        a.tick_ms(t + 1_000);
    }
}

fn boot(root: &Path, fake: Fake) -> App {
    let (mut a, _clock) = app_booting_at(root, CLOCK_IS_SET);
    a.set_wifi(Wifi::inline(Box::new(fake)));
    settle(&mut a);
    a
}

/// A new card, its language picked and its clock passed.
fn past_the_clock(root: &Path, fake: Fake) -> App {
    let new = App::boot(root);
    assert!(matches!(new.quick_menu(), Some(QuickRow::ChooseFrench | QuickRow::ChooseEnglish)));
    assert_eq!(new.first_step(), None);
    drop(new);
    // Picks the language.
    let mut a = boot(root, fake);
    assert!(matches!(a.phase(), Phase::SetClock { .. }));
    assert_eq!(a.first_step(), None);
    press(&mut a, Btn::B);
    a
}

#[test]
fn a_new_card_goes_from_the_language_to_the_page() {
    let d = tmp_root_with_carts(&[]);
    let mut a = past_the_clock(d.path(), Fake::demo());
    assert_eq!(a.first_step(), Some(FirstStep::Wifi));
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::NetworkScan { .. }));
    settle(&mut a);
    assert!(a.network_screen().unwrap().lines.iter().any(|l| l.label == "Home"));
    a.wifi_send(Cmd::Join { ssid: "Home".into(), password: "password".into(), hidden: false });
    settle(&mut a);
    assert_eq!(a.first_step(), Some(FirstStep::Games), "connected, on to the games");
    press(&mut a, Btn::A);
    assert!(a.server_open(), "the code is on its way");
    a.end_server();
    assert_eq!(a.first_step(), None);
    assert_eq!(a.empty_shelf(), Some(EmptyShelf::NoGames), "nothing sent: the wall says what to do");
}

#[test]
fn b_passes_each_step_and_none_comes_back() {
    for (saved, step) in [(false, FirstStep::Wifi), (true, FirstStep::Games)] {
        let d = tmp_root_with_carts(&[]);
        let fake = || if saved { Fake::joined() } else { Fake::demo() };
        let mut a = past_the_clock(d.path(), fake());
        assert_eq!(a.first_step(), Some(step));
        press(&mut a, Btn::B);
        settle(&mut a);
        assert_eq!(a.first_step(), None);
        assert_eq!(a.empty_shelf(), Some(EmptyShelf::NoGames));
        assert!(!a.server_open());
        // Not later on, nor at the next start.
        press(&mut a, Btn::B);
        assert_eq!(a.first_step(), None);
        assert_eq!(boot(d.path(), fake()).first_step(), None);
    }
}

/// Switched off on a question: the clock is set, and the card is not new any more.
#[test]
fn a_step_left_unanswered_does_not_come_back() {
    let d = tmp_root_with_carts(&[]);
    let a = past_the_clock(d.path(), Fake::demo());
    assert_eq!(a.first_step(), Some(FirstStep::Wifi));
    drop(a);
    assert!(read_slot_state(d.path()).clock_set);
    let a = boot(d.path(), Fake::demo());
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(a.first_step(), None);
}

#[test]
fn b_in_the_networks_goes_back_to_the_question() {
    let d = tmp_root_with_carts(&[]);
    let mut a = past_the_clock(d.path(), Fake::demo());
    press(&mut a, Btn::A);
    settle(&mut a);
    press(&mut a, Btn::B);
    assert_eq!(a.first_step(), Some(FirstStep::Wifi));
    // A wrong password leaves the network's page up, and B twice comes back too.
    press(&mut a, Btn::A);
    a.wifi_send(Cmd::Join { ssid: "Home".into(), password: "not this one".into(), hidden: false });
    settle(&mut a);
    assert!(!a.wifi_up());
    for _ in 0..3 {
        if a.first_step().is_none() {
            press(&mut a, Btn::B);
        }
    }
    assert_eq!(a.first_step(), Some(FirstStep::Wifi));
}

/// The network is known but not up yet: that is said, and the question waits.
#[test]
fn the_code_waits_for_the_network() {
    let d = tmp_root_with_carts(&[]);
    let mut fake = Fake::demo();
    fake.add("Home", "password", false);
    let mut a = past_the_clock(d.path(), fake);
    assert_eq!(a.first_step(), Some(FirstStep::Games));
    if a.wifi_up() {
        a.wifi_send(Cmd::Disconnect);
        settle(&mut a);
    }
    press(&mut a, Btn::A);
    assert!(!a.server_open());
    assert_eq!(a.first_step(), Some(FirstStep::Games));
    assert_eq!(a.update_text().unwrap().0, "Not connected");
    press(&mut a, Btn::B);
    assert_eq!(a.first_step(), Some(FirstStep::Games));
}

#[test]
fn a_card_already_used_sees_nothing_new() {
    for (carts, saved) in [(&[][..], false), (&[][..], true), (&["Emerald"][..], false)] {
        let d = tmp_root_with_carts(carts);
        // From before the language was asked for, with a clock that lost its time since.
        write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
        let fake = || if saved { Fake::joined() } else { Fake::demo() };
        assert_eq!(boot(d.path(), fake()).first_step(), None);
        let (mut a, _clock) = app_booting_at(d.path(), 0);
        a.set_wifi(Wifi::inline(Box::new(fake())));
        assert!(matches!(a.phase(), Phase::SetClock { .. }), "the time is asked for again");
        a.confirm_clock();
        assert_eq!(a.first_step(), None);
    }
}

/// Settings are shut to a child, and Wi-Fi turned off stays off.
#[test]
fn neither_a_child_nor_a_card_with_wifi_off_is_asked() {
    for state in [
        SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() },
        SlotState { wifi_off: true, language_picked: true, ..SlotState::default() },
    ] {
        let d = tmp_root_with_carts(&[]);
        write_slot_state(d.path(), &state).unwrap();
        let mut a = boot(d.path(), Fake::demo());
        assert!(matches!(a.phase(), Phase::SetClock { .. }));
        a.confirm_clock();
        assert!(matches!(a.phase(), Phase::Shelf));
        assert_eq!(a.first_step(), None);
    }
}

/// Pixel mode and the language are global: this runs again in a process of its own.
#[test]
fn both_questions_are_drawn_inside_the_screen() {
    const ALONE: &str = "SLOT_FIRST_STEPS_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["both_questions_are_drawn_inside_the_screen", "--exact", "--nocapture"])
            .env(ALONE, "1")
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        let told = String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success() && said.contains("1 passed"), "{said}{told}");
        return;
    }
    for (lang, tag) in [(Lang::Fr, "fr"), (Lang::En, "en")] {
        for pixel in [false, true] {
            for panel in [(640, 480), (720, 480)] {
                let d = tmp_root_with_carts(&[]);
                let mut a = past_the_clock(d.path(), Fake::demo());
                a.set_panel(panel);
                set_lang(lang);
                set_pixel(pixel);
                let mut r = Raster::new();
                let size = (a.canvas().w as u32, a.canvas().h as u32);
                dress(&mut a, &mut r, size, pixel);
                let faces = first_step_faces();
                // The legends stop before the slot in the middle of the bar.
                for f in faces.iter().flat_map(|f| &f[f.len() - 4..]) {
                    assert!(f.w <= 180, "{tag} pixel={pixel}: a legend of {} px", f.w);
                }
                for f in faces.iter().flatten() {
                    let room = a.canvas().w - 2.0 * (slot_ui::FRAME_MARGIN + slot_ui::FRAME_SIDE);
                    let w = (f.w - 2 * slot_ui::MENU_PAD) as f32;
                    assert!(w <= room, "{tag} pixel={pixel}: {w} px of {room}");
                }
                a.set_first_step_faces(faces.map(|f| f.into_iter().map(|f| up(&mut r, f)).collect()));
                let mut seen = Vec::new();
                for step in ["wifi", "games"] {
                    let mut out = Vec::new();
                    a.draw(&mut out);
                    let px = shoot(&mut r, &out, size);
                    let style = if pixel { "pixel" } else { "normal" };
                    save_png(&px, size, &format!("{step}-{style}-{tag}-{}", panel.0));
                    seen.push(px);
                    if step == "wifi" {
                        press(&mut a, Btn::A);
                        a.wifi_send(Cmd::Join { ssid: "Home".into(), password: "password".into(), hidden: false });
                        settle(&mut a);
                    }
                    assert_eq!(a.first_step(), Some(FirstStep::Games));
                }
                assert_ne!(seen[0], seen[1]);
            }
        }
    }
    set_pixel(false);
}
