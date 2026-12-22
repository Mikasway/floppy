//! A game that cannot start says why, on the shelf, instead of going in and coming back out.
mod common;

use std::path::Path;

use common::{boot, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// The shelf brought to `stem`, whatever console it is on.
fn at(a: &mut App, stem: &str) {
    for _ in 0..32 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        a.apply(Action::NextShelf);
        for _ in 0..90 {
            a.update(1.0 / 60.0);
        }
    }
    panic!("{stem} is on no shelf");
}

const SHEET: &[u8] = b"FILE \"Rayman (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Rayman (Track 2).bin\" BINARY\n  TRACK 02 AUDIO\n";

#[test]
fn a_disc_without_its_data_stays_on_the_shelf_and_says_which_file() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PS1/Rayman.cue", SHEET);
    put(d.path(), "Games/PS1/Rayman (Track 2).bin", b"audio");
    let mut a = boot(d.path());
    at(&mut a, "Rayman");
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Shelf), "the game went in: {:?}", a.phase());
    let notice = a.launch_notice().expect("nothing said");
    assert_eq!(notice.title, "A file is missing");
    assert_eq!(notice.named, "Rayman (Track 1).bin");
    assert_eq!(notice.advice, "Put it in Games/PS1/");
    assert!(a.launch_notice_shown());
    assert!(a.refusal_active(a.now()), "the cartridge did not shake its head");
    // Nothing was touched on the card.
    assert!(d.path().join("Games/PS1/Rayman.cue").is_file());
    assert!(!d.path().join("Games/PS1/Rayman (Track 1).bin").exists());
}

#[test]
fn the_notice_goes_at_the_next_press_and_the_game_starts_once_whole() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PS1/Rayman.cue", SHEET);
    put(d.path(), "Games/PS1/Rayman (Track 2).bin", b"audio");
    let mut a = boot(d.path());
    at(&mut a, "Rayman");
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    assert!(a.launch_notice_shown(), "A did not ask for the game");
    a.apply(Action::GbaUp(Btn::Left));
    assert!(a.launch_notice_shown(), "a release put it away");
    a.apply(Action::GbaDown(Btn::Left));
    assert!(!a.launch_notice_shown(), "still there after a press");
    assert!(matches!(a.phase(), Phase::Shelf));

    put(d.path(), "Games/PS1/Rayman (Track 1).bin", b"data");
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
    assert_eq!(a.launch_notice(), None);
    assert!(!a.launch_notice_shown());
}

#[test]
fn a_neo_geo_cartridge_without_its_bios_names_the_file_and_the_folder() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/NEOGEO/mslug.neo", b"neo");
    let mut a = boot(d.path());
    at(&mut a, "mslug");
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Shelf));
    let notice = a.launch_notice().expect("nothing said");
    assert_eq!(notice.named, "neogeo.zip or aes.zip");
    assert_eq!(notice.advice, "Put it in BIOS/");

    put(d.path(), "BIOS/neogeo.zip", b"zip");
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn a_game_with_nothing_against_it_goes_in_as_before() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = boot(d.path());
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
    assert_eq!(a.launch_notice(), None);
    assert!(!a.launch_notice_shown());
}

fn pass(a: &mut App, ms: u64) {
    for _ in 0..ms / 16 {
        let now = a.now();
        a.tick_ms(now + 16);
        a.update(0.016);
    }
}

#[test]
fn a_disc_that_only_lacks_its_music_goes_in() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PS1/Rayman.cue", SHEET);
    put(d.path(), "Games/PS1/Rayman (Track 1).bin", b"data");
    let mut a = boot(d.path());
    at(&mut a, "Rayman");
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
    assert_eq!(a.launch_notice(), None);
}

#[test]
fn holding_a_on_a_game_that_cannot_start_asks_once() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PS1/Rayman.cue", SHEET);
    let mut a = boot(d.path());
    at(&mut a, "Rayman");
    a.apply(Action::GbaDown(Btn::A));
    pass(&mut a, 3_000);
    assert!(a.launch_notice_shown(), "the hold did not ask for the game");
    // Asked at every frame, the cartridge would still be shaking its head and the notice
    // would never run out.
    assert!(!a.refusal_active(a.now()), "asked again at every frame");
    pass(&mut a, 8_000);
    assert!(!a.launch_notice_shown(), "the notice never ran out");
    a.apply(Action::GbaUp(Btn::A));
    assert!(!a.launch_notice_shown(), "the release asked again");
}

#[test]
fn a_game_seated_at_power_off_that_can_no_longer_start_says_so_on_the_shelf() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PS1/Rayman.cue", SHEET);
    let mut state = slot_store::read_slot_state(d.path());
    state.cart = Some("Rayman".into());
    state.cart_platform = Some(slot_store::Platform::Ps1);
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let a = boot(d.path());
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(a.launch_notice().is_some(), "nothing said at power on");
    assert!(a.launch_notice_shown());
}
