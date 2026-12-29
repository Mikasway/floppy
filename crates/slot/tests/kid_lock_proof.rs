//! The lock as a whole: every action slot knows, thrown at a card in Kid Mode in any order. No
//! setting, collection or game of the card changes, and no game off the child's shelves starts.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, write_gb_cart, StubSnapshot, CLOCK_IS_SET};
use slot::app::Phase;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, KidMode, Platform, Recent, SlotState};

const BUTTONS: [Btn; 15] = [
    Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::A, Btn::B, Btn::X, Btn::Y, Btn::L1, Btn::R1, Btn::L2, Btn::R2,
    Btn::Start, Btn::Select, Btn::Menu,
];

/// All but the power button's, which work as usual and end the session.
fn actions() -> Vec<Action> {
    use Action::*;
    let mut all = vec![
        SelectTap, ShelfLeft, ShelfRight, Insert, Eject, Polaroids, SaveState, LoadState, Screenshot, RewindStart,
        RewindStop, FfStart, FfStop, FfToggle, BrightnessUp, BrightnessDown, BlueLightUp, BlueLightDown, SunlightUp,
        SunlightDown, Reset, Guide, VolumeUp, VolumeDown, QuickMenu, GameMenu, MuteToggle, ColourCorrectionToggle,
        PaletteNext, PalettePrev, ShaderNext, ShaderPrev, LidClose, LidOpen, RepairCard, Restart, PreviousShelf,
        NextShelf, Favorite, ForgetRecent, SelectHold, FavoriteHold, ForgetRecentHold, PreviousCollection,
        NextCollection,
    ];
    for b in BUTTONS {
        all.extend([GbaDown(b), GbaUp(b), MenuChordDown(b), MenuChordUp(b)]);
    }
    all
}

fn files(root: &Path, dir: &str, found: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
        let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
        match entry.path().is_dir() {
            true => files(root, &path, found),
            false => {
                found.insert(path, std::fs::read(entry.path()).unwrap());
            }
        }
    }
}

/// What the child must leave as it was: the games, the collections and the settings.
fn kept(root: &Path) -> (BTreeMap<String, Vec<u8>>, SlotState) {
    let mut found = BTreeMap::new();
    files(root, "Games", &mut found);
    files(root, "Collections", &mut found);
    let state = read_slot_state(root);
    let state = SlotState {
        // Where the child is, what they played, the sound and the light: theirs to move.
        cart: None,
        cart_platform: None,
        recents: Vec::new(),
        shelf: None,
        shelf_cart: None,
        collection: None,
        volume: 0,
        volume_hp: 0,
        muted: false,
        muted_hp: false,
        brightness: 0,
        dim: 0,
        unread: Default::default(),
        known: Default::default(),
        ..state
    };
    (found, state)
}

/// Throws `presses` actions at a locked card. The games that started.
fn thrown(mode: KidMode, shelf: &str, seed: u64, presses: usize) -> Vec<String> {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_gb_cart(&d, "Alleyway", "ALLEYWAY");
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Done.txt"), "gba/Fusion\n").unwrap();
    std::fs::write(d.path().join("Collections/Kid Games.txt"), "gba/Fusion\n").unwrap();
    let state = SlotState {
        clock_set: true,
        language_picked: true,
        kid_mode: mode,
        kid_shelf: shelf.into(),
        favorites: vec![Recent { platform: Platform::Gba, stem: "Fusion".into() }],
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_snapshot(StubSnapshot::boxed());
    a.update(1.0);
    a.flush_state();
    let before = kept(d.path());

    let all = actions();
    let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut roll = |n: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 16) as usize % n
    };
    let mut started: Vec<String> = Vec::new();
    for at in 0..presses {
        // A child presses A more than the rest, and lets go of it.
        match roll(4) {
            0 => {
                a.apply(Action::GbaDown(Btn::A));
                a.apply(Action::GbaUp(Btn::A));
            }
            _ => a.apply(all[roll(all.len())]),
        }
        for _ in 0..roll(4) {
            a.update(0.3);
        }
        if matches!(a.phase(), Phase::Inserting { .. }) {
            a.on_core_ready();
        }
        assert!(a.kid_locked(), "press {at}, seed {seed}: unlocked");
        assert_eq!(a.quick_menu(), None, "press {at}, seed {seed}: the menu opened");
        assert!(!a.server_open(), "press {at}, seed {seed}: Gamebit opened");
        if let Some(cart) = a.seated_cart() {
            if !started.contains(&cart.stem) {
                started.push(cart.stem.clone());
            }
        }
    }
    a.flush_state();
    assert!(before == kept(d.path()), "{mode:?} on {shelf}, seed {seed}: the card changed\n{:?}\n{:?}", before, kept(d.path()));
    started.sort();
    started
}

#[test]
fn no_button_of_a_locked_card_changes_a_setting_a_collection_or_a_game() {
    for (mode, shelf, games) in [
        (KidMode::OneShelf, "all", &["Alleyway", "Emerald", "Fusion"][..]),
        (KidMode::OneShelf, "collection/Done", &["Fusion"]),
        (KidMode::OneShelf, "collection/Gone", &[]),
        (KidMode::OneShelf, "picked", &["Fusion"]),
        (KidMode::Shelves, "all", &["Alleyway", "Emerald", "Fusion"]),
    ] {
        let mut started: Vec<String> = (1..=8).flat_map(|seed| thrown(mode, shelf, seed, 250)).collect();
        started.sort();
        started.dedup();
        assert!(started.iter().all(|g| games.contains(&g.as_str())), "{mode:?} on {shelf}: {started:?}");
        assert_eq!(started.is_empty(), games.is_empty(), "{mode:?} on {shelf}: nothing was tried");
    }
}
