//! The shelves the search looks through, seen from inside: a locked kid's own shelf only. MENU
//! is refused to the kid, so no press gets there today; the search must hold on its own.

use slot_store::{write_slot_state, KidMode, Platform, SlotState};

use super::{App, Rack};

#[test]
fn a_kid_on_one_shelf_has_only_that_shelf_to_search() {
    let card = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(card.path().join("Config")).unwrap();
    for (platform, ext) in [(Platform::Gba, "gba"), (Platform::Nes, "nes")] {
        let games = card.path().join("Games").join(platform.dir_name());
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join(format!("Game.{ext}")), [0u8; 0x100]).unwrap();
    }
    let boot = |kid_mode| {
        let state = SlotState {
            clock_set: true,
            kid_mode,
            kid_shelf: Rack::Of(Platform::Nes).key(),
            ..SlotState::default()
        };
        write_slot_state(card.path(), &state).unwrap();
        let app = App::boot(card.path());
        let wall = app.wall().into_iter().map(|at| app.shelves[at].0.key());
        wall.collect::<Vec<_>>()
    };
    assert_eq!(boot(KidMode::OneShelf), [Rack::Of(Platform::Nes).key()]);
    assert!(boot(KidMode::Off).len() > 1);
}
