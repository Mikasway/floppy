//! B held on the shelf draws one of its games: the shelf glides there, and nothing starts.

mod common;
#[path = "common/patches.rs"]
mod patches;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::{App, Phase, AUTO_UPDATE_FIRST_MS};
use slot::update::{Kind, Release, UpdateEvent, UpdateJob, UpdateJobs};
use slot_gfx::{Draw, TexId, OUT_W};
use slot_input::{Action, Btn, Gestures, RawEvent};
use slot_store::{
    read_slot_state, write_carousel, write_shortcuts, write_slot_state, Binding, CarouselAction,
    CarouselKeys, Device, KidMode, Modifier, Platform, Recent, Shortcut, ShortcutKeys, SlotState,
    Visibility,
};
use tempfile::TempDir;

const TITLE: usize = 900;
const WORD: usize = 901;

const MANY: [&str; 12] = [
    "Amber", "Birch", "Cedar", "Dune", "Ember", "Fjord", "Grove", "Heath", "Isle", "Jade", "Knoll",
    "Loch",
];

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            show_titles: true,
            ..state
        },
    )
    .expect("write slot.state");
    let mut a = App::boot(root);
    faces(&mut a);
    run(&mut a, 3000);
    a
}

fn boot(root: &Path) -> App {
    boot_with(root, SlotState::default())
}

fn faces(a: &mut App) {
    a.set_shelf_title_face(TexId::from_raw(TITLE), 120, slot_ui::TITLE_LINE_H);
    a.set_shelf_platform_face(TexId::from_raw(WORD), 80, slot_ui::TITLE_LINE_H);
}

fn run(a: &mut App, ms: u64) {
    for _ in 0..ms / 10 {
        a.update(0.01);
    }
}

fn feed(a: &mut App, g: &mut Gestures, ev: RawEvent) {
    g.set_entries(a.binding_table().entries());
    g.set_context(a.input_context());
    for action in g.feed(ev, a.now()) {
        a.apply(action);
    }
}

/// `btn` down for `ms`, then up, through the bindings as on the console.
fn hold(a: &mut App, btn: Btn, ms: u64) {
    let mut g = Gestures::new();
    feed(a, &mut g, RawEvent::Down(btn));
    run(a, ms);
    feed(a, &mut g, RawEvent::Up(btn));
}

fn stem(a: &App) -> String {
    a.selected_stem().unwrap_or_default().to_string()
}

fn refused(a: &App) -> bool {
    a.refusal_active(a.now())
}

fn on_shelf(a: &App) -> bool {
    matches!(a.phase(), Phase::Shelf)
}

fn alpha(a: &App, face: usize) -> f32 {
    let mut out = Vec::new();
    a.draw(&mut out);
    let shown = out.iter().find_map(|d| match *d {
        Draw::Tex { tex, alpha, .. } if tex == TexId::from_raw(face) => Some(alpha),
        _ => None,
    });
    shown.unwrap_or(0.0)
}

fn files(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        match e.path() {
            p if p.is_dir() => files(&p, into),
            p => {
                let body = std::fs::read(&p).unwrap();
                into.insert(p, body);
            }
        }
    }
}

fn card_of(d: &TempDir) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    files(d.path(), &mut all);
    all
}

fn gba(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

fn remove(d: &TempDir, stem: &str) {
    std::fs::remove_file(d.path().join(format!("Games/GBA/{stem}.gba"))).unwrap();
}

#[test]
fn b_held_half_a_second_shows_another_game_and_starts_nothing() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut a = boot(d.path());
    let before = card_of(&d);
    let mut g = Gestures::new();
    feed(&mut a, &mut g, RawEvent::Down(Btn::B));
    run(&mut a, 490);
    assert_eq!(stem(&a), "Amber", "drawn too soon");
    run(&mut a, 20);
    assert_eq!(stem(&a), "Birch", "nothing was drawn");
    run(&mut a, 1000);
    feed(&mut a, &mut g, RawEvent::Up(Btn::B));
    run(&mut a, 1000);
    assert_eq!(stem(&a), "Birch");
    assert!(on_shelf(&a), "{:?}", a.phase());
    assert!(!refused(&a));
    assert_eq!(card_of(&d), before, "something was written on the card");
}

#[test]
fn a_short_press_of_b_does_nothing() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut a = boot(d.path());
    for _ in 0..3 {
        hold(&mut a, Btn::B, 400);
        run(&mut a, 1000);
        assert_eq!(stem(&a), "Amber");
        assert!(on_shelf(&a) && !refused(&a));
    }
}

/// The press is read once the long frame is over, and the whole frame is counted after it.
#[test]
fn a_long_frame_before_a_short_press_is_not_part_of_it() {
    for dt in [0.6, 1.0] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        let mut a = boot(d.path());
        a.apply(Action::GbaDown(Btn::B));
        a.update(dt);
        assert_eq!(stem(&a), "Amber", "drawn by a frame of {dt} s");
        a.apply(Action::GbaUp(Btn::B));
        run(&mut a, 1000);
        assert_eq!(stem(&a), "Amber", "drawn after a frame of {dt} s");
    }
}

#[test]
fn b_really_held_after_a_long_frame_still_draws() {
    for dt in [0.6, 1.0] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        let mut a = boot(d.path());
        a.apply(Action::GbaDown(Btn::B));
        a.update(dt);
        run(&mut a, 490);
        assert_eq!(stem(&a), "Amber", "drawn too soon after a frame of {dt} s");
        run(&mut a, 20);
        assert_eq!(stem(&a), "Birch", "nothing was drawn after a frame of {dt} s");
    }
}

#[test]
fn a_press_draws_once_and_the_next_one_draws_again() {
    let d = tmp_root_with_carts(&MANY);
    let mut a = boot(d.path());
    for press in 0..5 {
        let mut last = stem(&a);
        let mut moves = 0;
        let mut g = Gestures::new();
        feed(&mut a, &mut g, RawEvent::Down(Btn::B));
        for _ in 0..300 {
            run(&mut a, 10);
            moves += usize::from(stem(&a) != last);
            last = stem(&a);
        }
        feed(&mut a, &mut g, RawEvent::Up(Btn::B));
        assert_eq!(moves, 1, "press {press}");
    }
}

#[test]
fn a_hidden_game_is_never_drawn() {
    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar"]);
    let mut hidden = Visibility::default();
    hidden.set_game(&gba("Birch"), true);
    hidden.save(d.path()).unwrap();
    let mut a = boot(d.path());
    for want in ["Cedar", "Amber", "Cedar", "Amber"] {
        hold(&mut a, Btn::B, 600);
        assert_eq!(stem(&a), want);
    }
}

#[test]
fn a_patched_game_is_drawn_as_any_other() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let patched = patches::patch_gba(d.path(), "Emerald");
    let mut a = boot(d.path());
    assert_eq!(stem(&a), "Emerald");
    hold(&mut a, Btn::B, 1000);
    assert_eq!(stem(&a), patched);
}

#[test]
fn a_game_gone_from_the_card_is_never_drawn() {
    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar", "Dune"]);
    let mut a = boot(d.path());
    remove(&d, "Birch");
    remove(&d, "Dune");
    for want in ["Cedar", "Amber", "Cedar", "Amber", "Cedar", "Amber"] {
        hold(&mut a, Btn::B, 600);
        assert_eq!(stem(&a), want);
    }
}

#[test]
fn with_no_other_game_the_shelf_shakes() {
    let d = tmp_root_with_carts(&["Amber"]);
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 510);
    assert!(refused(&a), "a lone game");

    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar"]);
    let mut a = boot(d.path());
    remove(&d, "Birch");
    remove(&d, "Cedar");
    hold(&mut a, Btn::B, 510);
    assert!(refused(&a), "every other game is gone");
    assert_eq!(stem(&a), "Amber");
}

#[test]
fn an_empty_shelf_does_nothing_at_all() {
    let d = tmp_root_with_carts(&[]);
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 510);
    assert!(on_shelf(&a) && !refused(&a));
}

#[test]
fn what_opens_or_changes_during_the_press_calls_it_off() {
    type Step = fn(&mut App);
    let steps: [(&str, Step); 7] = [
        ("another shelf", |a| common::through(a, Btn::R1)),
        ("the menu", |a| a.apply(Action::QuickMenu)),
        ("the menu and back", |a| {
            a.apply(Action::QuickMenu);
            run(a, 50);
            a.apply(Action::QuickMenu);
            assert!(on_shelf(a), "{:?}", a.phase());
        }),
        ("the core picker", |a| common::through(a, Btn::Start)),
        ("the label studio", |a| a.apply(Action::SelectTap)),
        ("picking games", |a| {
            a.apply(Action::SelectHold);
            assert!(a.edit().is_some());
        }),
        ("the lid", |a| {
            a.apply(Action::LidClose);
            run(a, 50);
            a.apply(Action::LidOpen);
        }),
    ];
    for (what, step) in steps {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        write_gb_cart(&d, "Cedar", "CEDAR");
        write_gb_cart(&d, "Dune", "DUNE");
        let mut a = boot(d.path());
        let mut g = Gestures::new();
        feed(&mut a, &mut g, RawEvent::Down(Btn::B));
        run(&mut a, 200);
        step(&mut a);
        let shown = stem(&a);
        run(&mut a, 1000);
        assert_eq!(stem(&a), shown, "{what} did not call it off");
        assert!(!refused(&a), "{what}");
    }
}

#[test]
fn an_invitation_during_the_press_calls_it_off() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut a = boot_with(
        d.path(),
        SlotState {
            kid_mode: KidMode::Shelves,
            ..SlotState::default()
        },
    );
    let (ble, remote) = slot::ble::FakeBle::new();
    a.set_ble(Box::new(ble));
    let ap = slot::link_radio::HostAp {
        freq_mhz: 5180,
        bssid: [2, 0, 0, 0, 0, 1],
    };
    a.apply(Action::GbaDown(Btn::B));
    remote.hear(common::heard_host(&d, "Emerald", 7, ap, -60));
    for _ in 0..2000 {
        if a.invite_card().is_some() {
            break;
        }
        a.update(0.0001);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(a.invite_card().is_some(), "the card never opened");
    a.apply(Action::GbaDown(Btn::B));
    assert!(a.invite_card().is_none());
    run(&mut a, 1000);
    assert_eq!(stem(&a), "Emerald");
}

struct Found(Arc<Mutex<Option<UpdateEvent>>>);

impl UpdateJobs for Found {
    fn ask(&mut self, _job: UpdateJob) {}

    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.lock().unwrap().take()
    }
}

#[test]
fn an_update_offered_during_the_press_calls_it_off() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let mut a = boot(d.path());
    let found = Arc::new(Mutex::new(None));
    a.set_update_jobs(Box::new(Found(found.clone())));
    common::connect(&mut a);
    run(&mut a, AUTO_UPDATE_FIRST_MS + 1000);
    a.apply(Action::GbaDown(Btn::B));
    run(&mut a, 200);
    *found.lock().unwrap() = Some(UpdateEvent::Available(vec![Release {
        kind: Kind::Slot,
        running: "1.0.0".into(),
        version: "99.0.0".into(),
        url: "https://example.invalid/slot.zip".into(),
        sha256: [0; 32],
        size: 1,
        test: false,
    }]));
    run(&mut a, 1000);
    assert!(a.update_shown(), "the offer never opened");
    assert_eq!(stem(&a), "Amber", "drawn under the offer");
    a.apply(Action::GbaUp(Btn::B));
    common::through(&mut a, Btn::B);
    assert!(!a.update_shown());
    run(&mut a, 1000);
    assert_eq!(stem(&a), "Amber", "drawn once the offer closed");
}

#[test]
fn a_starts_the_drawn_game() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 600);
    run(&mut a, 1000);
    common::through(&mut a, Btn::A);
    match a.phase() {
        Phase::Inserting { cart, .. } => assert_eq!(cart, "Birch"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pressed_during_the_glide_takes_the_drawn_game_from_the_middle() {
    for wait in [0, 50, 100, 150] {
        let d = tmp_root_with_carts(&MANY);
        let mut a = boot(d.path());
        for w in a.face_wants() {
            a.set_cart_face(w.shelf, w.index, TexId::from_raw(1000 + w.index));
        }
        hold(&mut a, Btn::B, 510);
        run(&mut a, wait);
        let drawn = stem(&a);
        assert_ne!(drawn, "Amber", "nothing was drawn");
        common::through(&mut a, Btn::A);
        match a.phase() {
            Phase::Inserting { cart, .. } => assert_eq!(*cart, drawn),
            other => panic!("{other:?}"),
        }
        let face = TexId::from_raw(1000 + MANY.iter().position(|m| *m == drawn).unwrap());
        let mut out = Vec::new();
        a.draw(&mut out);
        let middle = out.iter().find_map(|d| match *d {
            Draw::Tex { x, w, tex, .. } if tex == face => Some(x + w / 2.0),
            _ => None,
        });
        let middle = middle.expect("the drawn cart is not on screen");
        assert!((middle - OUT_W as f32 / 2.0).abs() < 0.5, "after {wait} ms: {middle}");
    }
}

#[test]
fn a_pressed_while_b_is_held_starts_the_game_that_was_there() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut a = boot(d.path());
    a.apply(Action::GbaDown(Btn::B));
    run(&mut a, 400);
    a.apply(Action::GbaDown(Btn::A));
    run(&mut a, 200);
    a.apply(Action::GbaUp(Btn::A));
    match a.phase() {
        Phase::Inserting { cart, .. } => assert_eq!(cart, "Amber"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn b_given_to_a_shelf_action_keeps_to_that_action() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::Favorite, Binding::plain(Device::B));
    write_carousel(d.path(), &keys).unwrap();
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 1000);
    run(&mut a, 100);
    assert_eq!(stem(&a), "Amber", "B drew a game as well");
    assert_eq!(read_slot_state(d.path()).favorites, [gba("Amber")]);
}

#[test]
fn b_given_to_the_brightness_keeps_to_it() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut keys = ShortcutKeys::default();
    keys.set(Shortcut::BrightnessUp, Binding::plain(Device::B));
    write_shortcuts(d.path(), &keys).unwrap();
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 1000);
    assert_eq!(stem(&a), "Amber");
}

#[test]
fn b_that_starts_a_two_button_shortcut_draws_nothing() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut keys = CarouselKeys::default();
    keys.set(
        CarouselAction::Favorite,
        Binding::pair(Device::B, Device::Y),
    );
    write_carousel(d.path(), &keys).unwrap();
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 1000);
    run(&mut a, 1000);
    assert_eq!(stem(&a), "Amber", "B alone");
    let mut g = Gestures::new();
    feed(&mut a, &mut g, RawEvent::Down(Btn::B));
    feed(&mut a, &mut g, RawEvent::Down(Btn::Y));
    run(&mut a, 1000);
    assert_eq!(stem(&a), "Amber", "B and Y");
    assert_eq!(read_slot_state(d.path()).favorites, [gba("Amber")]);
}

#[test]
fn a_shortcut_on_select_and_b_leaves_b_alone_to_draw() {
    let d = tmp_root_with_carts(&["Amber", "Birch"]);
    let mut keys = CarouselKeys::default();
    keys.set(
        CarouselAction::Favorite,
        Binding::with(Modifier::Select, Device::B),
    );
    write_carousel(d.path(), &keys).unwrap();
    let mut a = boot(d.path());
    hold(&mut a, Btn::B, 600);
    assert_eq!(stem(&a), "Birch");
}

#[test]
fn a_direction_still_held_does_not_walk_on_from_the_drawn_game() {
    for dir in [Btn::Left, Btn::Right, Btn::Up, Btn::Down] {
        let d = tmp_root_with_carts(&MANY);
        let mut a = boot(d.path());
        a.apply(Action::GbaDown(Btn::B));
        run(&mut a, 450);
        a.apply(Action::GbaDown(dir));
        let before = stem(&a);
        run(&mut a, 60);
        let drawn = stem(&a);
        assert_ne!(drawn, before, "{dir:?}: nothing was drawn");
        run(&mut a, 2000);
        assert_eq!(stem(&a), drawn, "{dir:?}");
    }
}

#[test]
fn the_title_waits_for_the_shelf_to_arrive() {
    let d = tmp_root_with_carts(&MANY);
    let mut a = boot(d.path());
    assert_eq!(alpha(&a, TITLE), 1.0);
    a.apply(Action::GbaDown(Btn::B));
    run(&mut a, 510);
    assert_ne!(stem(&a), "Amber", "nothing was drawn");
    let mut frames = 0;
    while alpha(&a, TITLE) == 0.0 {
        assert_eq!(alpha(&a, WORD), 0.0, "a word in the slot, frame {frames}");
        frames += 1;
        assert!(frames < 100, "the title never came");
        run(&mut a, 10);
    }
    assert!(frames > 10, "the title was up after {frames} frames");
    for _ in 0..300 {
        assert_eq!((alpha(&a, TITLE), alpha(&a, WORD)), (1.0, 0.0));
        run(&mut a, 10);
    }
}

#[test]
fn an_ordinary_step_keeps_its_title_up() {
    let d = tmp_root_with_carts(&MANY);
    let mut a = boot(d.path());
    for btn in [Btn::Right, Btn::Right, Btn::Left] {
        common::through(&mut a, btn);
        for _ in 0..50 {
            assert_eq!(alpha(&a, TITLE), 1.0);
            run(&mut a, 10);
        }
    }
    hold(&mut a, Btn::B, 510);
    assert_eq!(alpha(&a, TITLE), 0.0);
    common::through(&mut a, Btn::Right);
    assert_eq!(alpha(&a, TITLE), 1.0, "a step out of the glide");
}

#[test]
fn the_letter_or_finished_count_still_up_makes_way_for_the_drawn_game() {
    for btn in [Btn::Down, Btn::R1] {
        let d = tmp_root_with_carts(&MANY);
        for stem in ["Moor", "Nook", "Oasis"] {
            write_gb_cart(&d, stem, &stem.to_uppercase());
        }
        let finished = vec![Recent { platform: Platform::Gb, stem: "Moor".into() }];
        let mut a = boot_with(d.path(), SlotState { finished, ..SlotState::default() });
        common::through(&mut a, btn);
        faces(&mut a);
        run(&mut a, 200);
        assert!(alpha(&a, WORD) > 0.0, "{btn:?}: no word in the slot");
        let before = stem(&a);
        hold(&mut a, Btn::B, 510);
        assert_ne!(stem(&a), before, "{btn:?}: nothing was drawn");
        faces(&mut a);
        for _ in 0..300 {
            assert_eq!(alpha(&a, WORD), 0.0, "{btn:?}");
            run(&mut a, 10);
        }
        assert_eq!(alpha(&a, TITLE), 1.0, "{btn:?}");
    }
}

#[test]
fn in_kid_mode_the_draw_stays_on_the_shelf_the_kid_sees() {
    for mode in [KidMode::OneShelf, KidMode::Shelves] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        write_gb_cart(&d, "Cedar", "CEDAR");
        let state = SlotState {
            kid_mode: mode,
            kid_shelf: "gba".into(),
            ..SlotState::default()
        };
        let mut a = boot_with(d.path(), state);
        assert!(a.kid_locked());
        hold(&mut a, Btn::B, 400);
        run(&mut a, 500);
        assert_eq!(stem(&a), "Amber", "{mode:?}: a short press");
        for want in ["Birch", "Amber", "Birch"] {
            hold(&mut a, Btn::B, 600);
            assert_eq!(stem(&a), want, "{mode:?}");
        }
        assert!(on_shelf(&a) && a.kid_locked());
        assert!(a.quick_menu().is_none() && a.edit().is_none() && a.core_picker().is_none());
    }
}

#[test]
fn in_kid_mode_with_nothing_on_the_kids_shelf_nothing_is_drawn() {
    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar"]);
    write_gb_cart(&d, "Dune", "DUNE");
    let mut hidden = Visibility::default();
    hidden.set_game(&gba("Cedar"), true);
    let dune = Recent {
        platform: Platform::Gb,
        stem: "Dune".into(),
    };
    hidden.set_game(&dune, true);
    hidden.save(d.path()).unwrap();
    let state = SlotState {
        kid_mode: KidMode::OneShelf,
        kid_shelf: "gb".into(),
        ..SlotState::default()
    };
    let mut a = boot_with(d.path(), state);
    assert!(a.kid_locked());
    for _ in 0..6 {
        assert_eq!(a.selected_stem(), None);
        hold(&mut a, Btn::B, 600);
    }
    assert!(a.kid_locked());
}

#[test]
fn in_kid_mode_b_given_to_an_action_by_the_parent_draws_nothing() {
    for mode in [KidMode::OneShelf, KidMode::Shelves] {
        for favorite in [true, false] {
            let d = tmp_root_with_carts(&["Amber", "Birch"]);
            if favorite {
                let mut keys = CarouselKeys::default();
                keys.set(CarouselAction::Favorite, Binding::plain(Device::B));
                write_carousel(d.path(), &keys).unwrap();
            } else {
                let mut keys = ShortcutKeys::default();
                keys.set(Shortcut::BrightnessUp, Binding::plain(Device::B));
                write_shortcuts(d.path(), &keys).unwrap();
            }
            let state = SlotState {
                kid_mode: mode,
                kid_shelf: "gba".into(),
                ..SlotState::default()
            };
            let mut a = boot_with(d.path(), state);
            assert!(a.kid_locked());
            hold(&mut a, Btn::B, 1000);
            assert_eq!(stem(&a), "Amber", "{mode:?}, favorite {favorite}");
        }
    }
}

/// A card where `bind` gave B away, opened out of kid mode and in both of its modes.
fn each_mode(bind: fn(&Path), check: fn(&mut App, KidMode)) {
    for mode in [KidMode::Off, KidMode::OneShelf, KidMode::Shelves] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        bind(d.path());
        let state = SlotState {
            kid_mode: mode,
            kid_shelf: "gba".into(),
            ..SlotState::default()
        };
        let mut a = boot_with(d.path(), state);
        assert_eq!(a.kid_locked(), mode != KidMode::Off);
        check(&mut a, mode);
    }
}

fn give_favorite(root: &Path, binding: Option<Binding>) {
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::Favorite, binding);
    write_carousel(root, &keys).unwrap();
}

fn draws_nothing(a: &mut App, mode: KidMode) {
    hold(a, Btn::B, 1000);
    run(a, 1000);
    assert_eq!(stem(a), "Amber", "{mode:?}");
}

fn draws(a: &mut App, mode: KidMode) {
    hold(a, Btn::B, 600);
    assert_eq!(stem(a), "Birch", "{mode:?}");
}

#[test]
fn b_first_of_a_two_button_favorite_draws_nothing_in_any_mode() {
    each_mode(|r| give_favorite(r, Binding::pair(Device::B, Device::Y)), draws_nothing);
}

#[test]
fn b_second_of_a_two_button_favorite_draws_nothing_in_any_mode() {
    each_mode(|r| give_favorite(r, Binding::pair(Device::A, Device::B)), draws_nothing);
}

#[test]
fn b_and_up_given_to_the_brightness_draws_nothing_in_any_mode() {
    each_mode(
        |r| {
            let mut keys = ShortcutKeys::default();
            keys.set(Shortcut::BrightnessUp, Binding::pair(Device::B, Device::Up));
            write_shortcuts(r, &keys).unwrap();
        },
        draws_nothing,
    );
}

#[test]
fn b_after_select_menu_or_start_leaves_b_alone_to_draw_in_any_mode() {
    each_mode(
        |r| give_favorite(r, Binding::with(Modifier::Select, Device::B)),
        draws,
    );
    each_mode(
        |r| give_favorite(r, Binding::with(Modifier::Menu, Device::B)),
        draws,
    );
    each_mode(|r| give_favorite(r, Binding::pair(Device::Start, Device::B)), draws);
}
