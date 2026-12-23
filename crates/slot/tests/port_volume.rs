mod common;

use common::{app_playing_with_jack, tmp_root_with_carts};
use slot::app::App;
use slot::input::evdev::Keymap;
use slot::port_volume::{volume_nodes, Keys};
use slot_input::Btn::{VolDown, VolUp, A};
use slot_input::Gestures;
use slot_input::RawEvent::{self, Down, Up};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use std::sync::atomic::Ordering;

fn write(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// slot in a game and the keys beside a port, given the same presses at the same times.
fn both(a: &mut App, keys: &mut Keys, headphones: bool, presses: &[(u64, RawEvent)]) {
    let mut gestures = Gestures::new();
    let mut presses = presses.iter().peekable();
    let from = a.now();
    for at in 0..12_000 {
        let now = from + at;
        let mut actions = Vec::new();
        while let Some((_, ev)) = presses.next_if(|(t, _)| *t == at) {
            actions.extend(gestures.feed(*ev, now));
            keys.feed(*ev, now, headphones);
        }
        actions.extend(gestures.tick(now));
        keys.tick(now, headphones);
        for action in actions {
            a.apply_at(action, now);
        }
        assert_eq!(keys.output(headphones), a.output_volume(), "at {at} ms");
    }
    assert!(presses.next().is_none());
}

#[test]
fn the_volume_keys_do_as_slot_does() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, jack) = app_playing_with_jack(d.path(), "Emerald");
    a.flush_state();
    let mut keys = Keys::new(&read_slot_state(d.path()));
    for headphones in [false, true] {
        jack.store(headphones, Ordering::Relaxed);
        let at = a.now() + 1_000;
        a.tick_ms(at);
        both(&mut a, &mut keys, headphones, &[
            // One press, then held to the top, then to the bottom.
            (0, Down(VolUp)), (50, Up(VolUp)),
            (1_000, Down(VolUp)), (3_500, Up(VolUp)),
            (4_000, Down(VolDown)), (8_000, Up(VolDown)),
            (8_100, Down(VolUp)), (8_150, Up(VolUp)),
            // Both together mute and do not ramp, together again they bring the level back.
            (8_500, Down(VolUp)), (8_580, Down(VolDown)), (9_500, Up(VolUp)), (9_500, Up(VolDown)),
            (9_800, Down(VolDown)), (9_800, Down(VolUp)), (9_900, Up(VolUp)), (9_950, Up(VolDown)),
            // Muted again, one key alone is enough to hear.
            (10_300, Down(VolUp)), (10_350, Down(VolDown)), (10_400, Up(VolUp)), (10_400, Up(VolDown)),
            (11_000, Down(VolUp)), (11_050, Up(VolUp)),
        ]);
        assert_eq!(a.output_volume(), 10);
    }
}

#[test]
fn slot_finds_the_level_and_every_other_setting_again() {
    let d = tempfile::tempdir().unwrap();
    let before = SlotState {
        volume: 60,
        volume_hp: 25,
        muted_hp: true,
        brightness: 3,
        nickname: "Mika".into(),
        shelf: Some("PORTS".into()),
        ..SlotState::default()
    };
    std::fs::create_dir(d.path().join("Config")).unwrap();
    write_slot_state(d.path(), &before).unwrap();
    let mut keys = Keys::new(&read_slot_state(d.path()));

    assert_eq!(keys.wakes_in(0), None, "awake with nothing to do");
    assert!(!keys.feed(Down(A), 0, false) && keys.wakes_in(0).is_none(), "the game's buttons");
    keys.feed(Down(VolDown), 10, false);
    assert_eq!(keys.wakes_in(10), Some(20), "a held key would not repeat");
    keys.feed(Up(VolDown), 60, false);
    assert!(keys.wakes_in(60).is_some_and(|ms| ms > 1_000), "awake between two keys");
    assert!(!keys.save_due(500), "a write for every press");
    assert!(keys.save_due(2_010), "a console turned off by its lid would lose the level");
    keys.save(d.path());
    assert_eq!(keys.wakes_in(2_010), None);
    assert_eq!(read_slot_state(d.path()), SlotState { volume: 55, ..before.clone() });

    keys.feed(Down(VolUp), 5_000, true);
    keys.save(d.path());
    let after = SlotState { volume: 55, volume_hp: 30, muted_hp: false, ..before };
    assert_eq!(read_slot_state(d.path()), after, "the headphones' own level");

    // Settings that cannot be read are not replaced by the default ones.
    let file = d.path().join("Config/slot.state");
    std::fs::write(&file, "torn").unwrap();
    keys.feed(Down(VolUp), 9_000, false);
    keys.save(d.path());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "torn");
}

#[test]
fn only_the_nodes_with_a_volume_key_are_read() {
    let d = tempfile::tempdir().unwrap();
    let (dev, sys) = (d.path().join("dev"), d.path().join("sys"));
    // The power key alone (116), the volume keys (114 and 115), the pad's buttons (0x130 on).
    for (node, caps) in [
        ("event0", "10000000000000 0\n"),
        ("event1", "c000000000000 0\n"),
        ("event2", "f000000000000 0 0 0 0\n"),
    ] {
        write(&dev.join(node), "");
        write(&sys.join(node).join("device/capabilities/key"), caps);
    }
    assert_eq!(volume_nodes(Keymap::BaseOs, &dev, &sys), [dev.join("event1")]);
}

/// port.sh runs the binary for the volume keys only when it finds these words in it.
#[test]
fn port_sh_can_tell_this_slot_from_an_older_one() {
    let words = "slot: port volume keys";
    let script = common::repo_root().join("card/System/external/port.sh");
    assert!(std::fs::read_to_string(script).unwrap().contains(&format!("'{words}'")));
    let binary = std::fs::read(env!("CARGO_BIN_EXE_slot")).unwrap();
    assert!(binary.windows(words.len()).any(|w| w == words.as_bytes()));
}
