//! The page unpacked a moving bag: what the application keeps in memory is read again from the
//! card, before it is written back over what just came.

use std::path::Path;

use slot_store::{
    known_slot_state, read_carousel, read_collections, read_controls, read_shortcuts, read_slot_state, CarouselKeys,
    Collection, Controls, GameStatuses, ShortcutKeys, SlotState, Visibility,
};

use crate::game_screen::GameScreens;
use crate::picture_profile::Profiles;
use crate::server::{applied, clear_applied, keep_card_keys};

/// What the application holds of the files a bag may replace. The others are read from the card
/// each time they are asked for.
pub(crate) struct Memory<'a> {
    pub state: &'a mut SlotState,
    pub statuses: &'a mut GameStatuses,
    pub collections: &'a mut Vec<Collection>,
    pub visibility: &'a mut Visibility,
    pub controls: &'a mut Controls,
    pub shortcuts: &'a mut ShortcutKeys,
    pub carousel: &'a mut CarouselKeys,
    pub screens: &'a mut GameScreens,
    pub profiles: &'a mut Profiles,
}

/// True when `slot.state` changed: part of it (language, letters, zone, cores) is only taken up
/// by a new start.
pub(crate) fn read_again(root: &Path, memory: Memory) -> bool {
    let Some(settings) = applied(root) else {
        return false;
    };
    let lists = read_slot_state(root);
    let fresh = known_slot_state(root).filter(|_| settings);
    let changed = fresh.is_some();
    if settings && !changed {
        eprintln!("slot: bag: the settings it brought do not read: those in memory stay");
    }
    if let Some(mut fresh) = fresh {
        // Those a bag leaves alone may have been changed on the console meanwhile.
        keep_card_keys(&mut fresh, memory.state);
        *memory.state = fresh;
    }
    memory.state.recents = lists.recents;
    memory.state.favorites = lists.favorites;
    memory.state.finished = lists.finished;
    memory.state.unread = lists.unread;
    memory.state.known = lists.known;
    *memory.statuses = GameStatuses::read(root);
    *memory.collections = read_collections(root);
    *memory.visibility = Visibility::load(root);
    *memory.controls = read_controls(root);
    *memory.shortcuts = read_shortcuts(root);
    *memory.carousel = read_carousel(root);
    *memory.screens = GameScreens::load(root);
    *memory.profiles = Profiles::load(root);
    clear_applied(root);
    changed
}

/// The new start those settings wait for. A sleep, or a save the card still refuses, puts it off.
#[derive(Default)]
pub(crate) struct NewStart(bool);

impl NewStart {
    pub fn ask(&mut self, wanted: bool) {
        self.0 |= wanted;
    }

    /// Whether to start again now: once, and only when `calm`.
    pub fn take(&mut self, calm: bool) -> bool {
        calm && std::mem::take(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{mark_applied, BAG_CONFIG_FILES};
    use slot_store::{Appearance, Cart, Platform};

    /// Every file of a bag, with a value the application does not have at its start.
    fn text(name: &str) -> &'static str {
        match name {
            "Config/favorites.txt" | "Config/finished.txt" | "Config/recents.txt" => "gba/Alpha\n",
            "Config/slot.state" => "",
            "Config/status.txt" => "hold gba/Alpha\n",
            "Config/visibility.txt" => "game=gba/Alpha\n",
            "Config/controls.txt" | "Config/shortcuts.txt" | "Config/carousel.txt" => "",
            "Config/game_screen.json" => r#"{"GBA":{"Alpha":["grid","fill"]}}"#,
            "Config/picture_profiles.json" => r#"{"GBA":{"Alpha":"evening"}}"#,
            // Read from the card each time.
            "Config/selected_core.txt" | "Config/video_mode.txt" | "Config/guides.txt" => "",
            // Read when the page closes, bag or not.
            "Config/played.txt" | crate::game_controls::FILE => "",
            // Read by the scan that ends the server.
            "Config/cart_shell.txt" | "Labels/cart_shell.txt" | slot_store::CART_FORM_FILE => "",
            other => panic!("{other} is in the bag: is it read again?"),
        }
    }

    #[test]
    fn everything_a_bag_replaces_is_read_again() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        for dir in ["Config", "Labels", "Games/GBA", "Cache/bag"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("Games/GBA/Alpha.gba"), b"rom").unwrap();
        let cart: Cart = slot_store::scan(root).unwrap().remove(0);
        let mut state = SlotState::default();
        let mut statuses = GameStatuses::default();
        let mut visibility = Visibility::default();
        let mut controls = Controls::default();
        let mut shortcuts = ShortcutKeys::default();
        let mut carousel = CarouselKeys::default();
        let mut screens = GameScreens::default();
        let mut profiles = Profiles::default();

        for name in BAG_CONFIG_FILES {
            std::fs::write(root.join(name), text(name)).unwrap();
        }
        let theirs = SlotState {
            appearance: Appearance::Light,
            volume: 12,
            wifi_off: true,
            nickname: "Theirs".into(),
            favorites: read_slot_state(root).favorites,
            finished: read_slot_state(root).finished,
            recents: read_slot_state(root).recents,
            ..SlotState::default()
        };
        slot_store::write_slot_state(root, &theirs).unwrap();
        let mut other_controls = Controls::default();
        other_controls.set_game(slot_store::GameButton::TurboA, None);
        slot_store::write_controls(root, &other_controls).unwrap();
        let mut other_shortcuts = ShortcutKeys::default();
        other_shortcuts.set(slot_store::Shortcut::ALL[0], None);
        slot_store::write_shortcuts(root, &other_shortcuts).unwrap();
        let mut other_carousel = CarouselKeys::default();
        other_carousel.set(slot_store::CarouselAction::Favorite, None);
        slot_store::write_carousel(root, &other_carousel).unwrap();

        std::fs::create_dir_all(root.join("Collections")).unwrap();
        std::fs::write(root.join("Collections/Mix.txt"), b"gba/Alpha\n").unwrap();
        let mut collections = Vec::new();
        let mut again = |state: &mut SlotState| {
            let changed = read_again(
                root,
                Memory {
                    state,
                    statuses: &mut statuses,
                    collections: &mut collections,
                    visibility: &mut visibility,
                    controls: &mut controls,
                    shortcuts: &mut shortcuts,
                    carousel: &mut carousel,
                    screens: &mut screens,
                    profiles: &mut profiles,
                },
            );
            (changed, visibility.game_hidden(Platform::Gba, "Alpha"))
        };
        assert_eq!(again(&mut state), (false, false), "no bag was unpacked");
        assert_eq!(state, SlotState::default());

        mark_applied(root, true).unwrap();
        assert_eq!(again(&mut state), (true, true));
        assert_eq!((state.appearance, state.volume), (Appearance::Light, 12));
        assert_eq!((state.wifi_off, state.nickname.as_str()), (false, ""));
        assert_eq!(state.finished.len(), 1);
        assert_eq!((state.favorites.len(), state.recents.len()), (1, 1));
        // Read once: what the player changes next is not taken back.
        state.volume = 40;
        assert!(!again(&mut state).0);
        // Another bag, with no settings in it: only a mark the player had taken off.
        let finished = root.join("Config/finished.txt");
        state.finished.clear();
        slot_store::write_slot_state(root, &state).unwrap();
        std::fs::write(&finished, text("Config/finished.txt")).unwrap();
        mark_applied(root, false).unwrap();
        assert!(!again(&mut state).0);
        assert_eq!((state.volume, state.finished.len()), (40, 1));
        // Taken off again, it does not come back from the card.
        state.finished.clear();
        slot_store::write_slot_state(root, &state).unwrap();
        assert_eq!(std::fs::read_to_string(&finished).unwrap(), "");

        assert_eq!(statuses.of(Platform::Gba, "Alpha"), Some(slot_store::GameStatus::OnHold));
        assert_eq!(controls, other_controls);
        assert_eq!(shortcuts, other_shortcuts);
        assert_eq!(carousel, other_carousel);
        assert!(screens.get(&cart).shader.is_some());
        assert!(profiles.own(&cart).is_some());
        assert_eq!(collections.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Mix"]);
    }
}
