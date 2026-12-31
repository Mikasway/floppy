//! The sheet of buttons never lies: each line, pressed as it says, does what it says, and nothing
//! the player set is left out.

mod common;
#[path = "common/wav.rs"]
mod made;

use std::path::Path;

use common::{app_booting_at, app_playing_in, tmp_root_with_carts, StubSnapshot, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::buttons_here::{buttons_here, Does, Here, How, InGame, Line, OnShelf, Press};
use slot::in_game_rows::Can;
use slot::input::Table;
use slot::music::View;
use slot::video_mode::{video_mode_for, VideoMode};
use slot_input::{Action, Btn, Chord, Context, Entry, Gestures, Mod, RawEvent};
use slot_store::{
    write_carousel, write_shortcuts, write_slot_state, Binding, CarouselAction, CarouselKeys,
    Controls, Core, Device, KidMode, Modifier, Platform, Recent, ShelfView, Shortcut, ShortcutKeys, SlotState,
};
use slot_ui::music::{Page, Repeat};
use tempfile::TempDir;

// Pressing what a line says.

/// The presses of a hand, each with how long to wait after it.
fn hand(press: Press) -> Vec<(RawEvent, u64)> {
    let b = press.chord.button;
    let one = |held| vec![(RawEvent::Down(b), held), (RawEvent::Up(b), 60)];
    let mut all = match press.how {
        How::Tap => one(60),
        How::Hold => one(1_200),
        How::Twice => [one(60), one(60)].concat(),
    };
    if let Some(first) = press.chord.modifier {
        let first = match first {
            Mod::Select => Btn::Select,
            Mod::Menu => Btn::Menu,
            Mod::Button(b) => b,
        };
        all.insert(0, (RawEvent::Down(first), 60));
        all.push((RawEvent::Up(first), 60));
    }
    all
}

/// What the gestures send for the button of the line: what the first one of a pair sends by itself
/// is not for it.
fn sent(entries: &[Entry], context: Context, press: Press) -> Vec<Action> {
    let mut g = Gestures::new();
    g.set_entries(entries.to_vec());
    g.set_context(context);
    let (mut now, mut out) = (0, Vec::new());
    for (ev, wait) in hand(press) {
        let mut sent = g.feed(ev, now);
        for _ in 0..wait / 10 {
            now += 10;
            sent.extend(g.tick(now));
        }
        if matches!(ev, RawEvent::Down(b) | RawEvent::Up(b) if b == press.chord.button) {
            out.extend(sent);
        }
    }
    out
}

/// What the gestures are to send for a line.
fn announced(line: &Line) -> Action {
    match line.does {
        Does::Action(Action::FfToggle) | Does::LockFastForward => Action::FfStart,
        Does::Action(action) => action,
        Does::MoveGame => Action::SelectHold,
        _ => Action::GbaDown(line.press.chord.button),
    }
}

fn is_true(line: &Line, out: &[Action]) -> bool {
    let at = out.iter().rposition(|a| *a == announced(line));
    match (line.does, at) {
        (_, None) => false,
        (Does::LockFastForward, Some(at)) => !out[at..].contains(&Action::FfStop),
        _ => true,
    }
}

/// The same press on the console: the gestures, then slot, frame after frame.
fn play(a: &mut App, press: Press) {
    let mut g = Gestures::new();
    let entries = a.button_entries();
    for (ev, wait) in hand(press) {
        g.set_entries(entries.clone());
        g.set_context(a.input_context());
        for action in g.feed(ev, a.now()) {
            a.apply(action);
        }
        for _ in 0..wait / 10 {
            a.update(0.01);
            g.set_context(a.input_context());
            for action in g.tick(a.now()) {
                a.apply(action);
            }
        }
    }
}

// The rule alone.

fn everything(platform: Platform) -> Here {
    Here::Game(InGame {
        platform,
        can: Can { save: true, load: true, states: true, guide: true, cheats: true, linked: false },
        rewind: true,
        fast_forward: true,
        palette: true,
        colour: true,
        link_menu: true,
        shoulders: vec![Btn::L1, Btn::R1],
        ds: [None; 2],
    })
}

fn any_shelf(recents: bool, list: bool) -> Here {
    Here::Shelf(OnShelf {
        game: Some(Platform::Gba),
        several: true,
        view: if list { slot_store::ShelfView::List } else { slot_store::ShelfView::Carts },
        other_shelf: true,
        other_collection: true,
        recents,
        collection: false,
        moves: false,
        wall: false,
        under_wall: false,
        resume_insert: true,
        draws: true,
        music: None,
    })
}

/// A collection of the player's.
fn a_collection(list: bool) -> Here {
    let Here::Shelf(shelf) = any_shelf(false, list) else { unreachable!() };
    Here::Shelf(OnShelf { collection: true, moves: true, ..shelf })
}

/// The same numbers at every run.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 16) as usize % n
    }

    fn binding(&mut self) -> Option<Binding> {
        let button = Device::ALL[self.roll(14)];
        match self.roll(6) {
            0 => None,
            1 | 2 => Binding::plain(button),
            3 => Binding::with(Modifier::Menu, button),
            _ => Binding::pair(Device::ALL[self.roll(14)], button),
        }
    }
}

fn shuffled(dice: &mut Dice) -> (ShortcutKeys, CarouselKeys) {
    let (mut shortcuts, mut carousel) = (ShortcutKeys::default(), CarouselKeys::default());
    for s in Shortcut::ALL {
        if dice.roll(2) == 0 {
            shortcuts.set(s, dice.binding());
        }
    }
    for c in CarouselAction::ALL {
        if dice.roll(2) == 0 {
            carousel.set(c, dice.binding());
        }
    }
    (shortcuts, carousel)
}

/// Whatever the player set: all that is said is true, and all that is true is said.
fn every_line_is_true_and_none_is_missing(part: usize) {
    let mut dice = Dice(7);
    let (mut lines, mut shadowed) = (0, 0);
    for round in 0..400 {
        let (shortcuts, carousel) = match round {
            0 => Default::default(),
            _ => shuffled(&mut dice),
        };
        if round % 4 != part {
            continue;
        }
        let entries = Table::new(&Controls::default(), &shortcuts, &carousel).entries();
        for (here, context) in [
            (everything(Platform::Gba), Context::Game),
            (any_shelf(false, round % 8 < 4), Context::Shelf),
            (any_shelf(true, round % 8 >= 4), Context::Shelf),
            (a_collection(round % 8 < 4), Context::Shelf),
        ] {
            let sheet = buttons_here(&entries, &here, None);
            for line in &sheet {
                let out = sent(&entries, context, line.press);
                assert!(is_true(line, &out), "round {round}: {line:?} sends {out:?}\n{entries:?}");
                lines += 1;
            }
            for e in entries.iter().filter(|e| e.contexts.has(context)) {
                // The one row that means nothing outside Recents.
                let elsewhere = matches!(&here, Here::Shelf(s) if !s.recents);
                if e.action == Action::ForgetRecent && elsewhere {
                    continue;
                }
                let how = match e.action {
                    Action::FfStart | Action::RewindStart => How::Hold,
                    _ => How::Tap,
                };
                let line = Line { press: Press { chord: e.chord, how }, does: Does::Action(e.action) };
                let works = is_true(&line, &sent(&entries, context, line.press));
                assert_eq!(sheet.contains(&line), works, "round {round}: {line:?}\n{sheet:?}");
                shadowed += usize::from(!works);
            }
        }
    }
    // Neither half of it ran on nothing.
    assert!(lines > 2_500 && shadowed > 25, "{lines} lines, {shadowed} shadowed");
}

// In four parts, side by side: it is long.

#[test]
fn every_line_is_true_and_none_is_missing_however_the_buttons_are_set_1() {
    every_line_is_true_and_none_is_missing(0);
}

#[test]
fn every_line_is_true_and_none_is_missing_however_the_buttons_are_set_2() {
    every_line_is_true_and_none_is_missing(1);
}

#[test]
fn every_line_is_true_and_none_is_missing_however_the_buttons_are_set_3() {
    every_line_is_true_and_none_is_missing(2);
}

#[test]
fn every_line_is_true_and_none_is_missing_however_the_buttons_are_set_4() {
    every_line_is_true_and_none_is_missing(3);
}

#[test]
fn a_button_changed_or_cleared_changes_its_line() {
    let of = |keys: &ShortcutKeys| {
        let entries = Table::new(&Controls::default(), keys, &CarouselKeys::default()).entries();
        let sheet = buttons_here(&entries, &everything(Platform::Gba), None);
        let mut on = sheet.into_iter().filter(|l| l.does == Does::Action(Action::SaveState));
        (on.next().map(|l| l.press), on.next())
    };
    let mut keys = ShortcutKeys::default();
    let at = |modifier, button| Some(Press { chord: Chord { modifier, button }, how: How::Tap });
    assert_eq!(of(&keys), (at(Some(Mod::Select), Btn::R1), None));
    keys.set(Shortcut::SaveState, Binding::with(Modifier::Menu, Device::X));
    assert_eq!(of(&keys), (at(Some(Mod::Menu), Btn::X), None));
    keys.set(Shortcut::SaveState, None);
    assert_eq!(of(&keys), (None, None));
    // The same buttons as Load State, which answers second.
    keys.set(Shortcut::SaveState, Binding::with(Modifier::Select, Device::L1));
    assert_eq!(of(&keys), (at(Some(Mod::Select), Btn::L1), None));
    let entries = Table::new(&Controls::default(), &keys, &CarouselKeys::default()).entries();
    let sheet = buttons_here(&entries, &everything(Platform::Gba), None);
    assert!(!sheet.iter().any(|l| l.does == Does::Action(Action::LoadState)), "{sheet:?}");
}

// On the console.

fn does(a: &App) -> Vec<Does> {
    a.buttons_here().into_iter().map(|l| l.does).collect()
}

fn says(a: &App, what: Does) -> bool {
    does(a).contains(&what)
}

fn line(a: &App, what: Does) -> Press {
    let sheet = a.buttons_here();
    sheet.iter().find(|l| l.does == what).unwrap_or_else(|| panic!("no {what:?}: {sheet:?}")).press
}

fn act(action: Action) -> Does {
    Does::Action(action)
}

fn game_file(root: &Path, platform: Platform, stem: &str) {
    // A sheet with nothing in it does not start.
    let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
    let game = root.join(format!("Games/{}/{stem}.{ext}", platform.dir_name()));
    std::fs::create_dir_all(game.parent().unwrap()).unwrap();
    std::fs::write(&game, vec![0u8; 0x200]).unwrap();
    common::ready_dreamcast(root, &game);
    std::fs::create_dir_all(root.join("BIOS")).unwrap();
    std::fs::write(root.join("BIOS/neogeo.zip"), b"zip").unwrap();
}

/// A game of `platform` under way, with a state to load.
fn playing(platform: Platform) -> (TempDir, App) {
    let d = tmp_root_with_carts(&[]);
    game_file(d.path(), platform, "Jeu");
    let mut a = app_playing_in(d.path(), "Jeu");
    a.set_platform(platform);
    a.set_palette_live(platform == Platform::Gb);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{platform:?} does not play");
    a.apply(Action::SaveState);
    for _ in 0..10 {
        a.update(0.5);
    }
    (d, a)
}

/// One sheet for each console: what its games cannot do is not on it.
#[test]
fn each_console_has_its_own_sheet() {
    for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Port) {
        let (_d, mut a) = playing(platform);
        let mut want = vec![act(Action::SaveState), act(Action::LoadState)];
        let handheld = matches!(platform, Platform::Gba | Platform::Gbav | Platform::Gb | Platform::Gbc);
        #[cfg(feature = "nds")]
        let ds = platform == Platform::Nds;
        #[cfg(not(feature = "nds"))]
        let ds = false;
        // Off for home consoles until it is turned on.
        if handheld {
            want.push(act(Action::RewindStart));
        }
        match platform {
            // L2 and R2 are the game's: SELECT + R2 locks the speed.
            Platform::Ps1 | Platform::Dc => want.push(act(Action::FfToggle)),
            _ if ds => {}
            _ => want.extend([act(Action::FfStart)]),
        }
        want.push(act(Action::Screenshot));
        want.extend([Action::BrightnessDown, Action::BrightnessUp].map(act));
        want.extend([Action::BlueLightDown, Action::BlueLightUp].map(act));
        if a.core() != Core::Gambatte || handheld {
            want.push(act(Action::ColourCorrectionToggle));
        }
        if platform == Platform::Gb {
            want.extend([Action::PalettePrev, Action::PaletteNext].map(act));
        }
        if !ds {
            want.extend([Action::ShaderPrev, Action::ShaderNext].map(act));
        }
        if !ds && !matches!(platform, Platform::Ps1 | Platform::Dc) {
            want.push(Does::LockFastForward);
        }
        if ds {
            want.push(Does::SwitchScreens);
        }
        want.extend([Action::QuickMenu, Action::Polaroids, Action::Eject].map(act));
        let mut got = does(&a);
        // Which games can be linked is told by the link screen: see below.
        got.retain(|d| *d != act(Action::GameMenu));
        if matches!(platform, Platform::Gb | Platform::Gbc) {
            want.extend([Does::Stretch, Does::ActualSize]);
        }
        assert_eq!(got, want, "{platform:?}");
        // The sheet opens from the menu, and is about the game all the same.
        let before = a.buttons_here();
        a.apply(Action::QuickMenu);
        assert!(a.in_game_menu().is_some(), "setup");
        assert_eq!(a.buttons_here(), before, "{platform:?}, from the menu");
    }
}

/// Every line pressed on a console of its own: slot never shakes its head at one.
fn none_is_refused(what: &str, new: impl Fn() -> (TempDir, App)) {
    let sheet = new().1.buttons_here();
    assert!(!sheet.is_empty(), "{what}: nothing on the sheet");
    for line in sheet {
        let (_d, mut a) = new();
        assert!(!a.refusal_active(a.now()), "setup");
        let from = a.now();
        play(&mut a, line.press);
        let refused = (from..=a.now()).step_by(10).any(|t| a.refusal_active(t));
        assert!(!refused, "{what}: {line:?} is refused");
        if line.does == act(Action::GameMenu) {
            assert!(a.game_menu().is_some(), "{what}: {line:?}: {:?}", a.toast());
        }
    }
}

#[test]
fn no_line_is_refused_in_a_game_nor_in_a_linked_one() {
    for platform in [Platform::Gba, Platform::Gb, Platform::Ps1, Platform::Snes] {
        none_is_refused(&format!("{platform:?}"), || playing(platform));
    }
    let linked = || {
        let (d, mut a) = playing(Platform::Gba);
        a.begin_link(0);
        (d, a)
    };
    none_is_refused("linked", linked);
    let (_d, a) = linked();
    for gone in [
        act(Action::LoadState),
        act(Action::Polaroids),
        act(Action::RewindStart),
        act(Action::FfStart),
        Does::LockFastForward,
    ] {
        assert!(!says(&a, gone), "{gone:?} in a linked game");
    }
    assert!(says(&a, act(Action::SaveState)) && says(&a, act(Action::GameMenu)));
}

#[test]
fn with_no_state_nothing_says_load_nor_album() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = app_playing_in(d.path(), "Emerald");
    assert!(says(&a, act(Action::SaveState)));
    assert!(!says(&a, act(Action::LoadState)) && !says(&a, act(Action::Polaroids)));
}

// On the shelf.

const MANY: [&str; 4] = ["Amber", "Birch", "Cedar", "Dune"];

fn shelf_with(state: SlotState) -> (TempDir, App) {
    let d = tmp_root_with_carts(&MANY);
    common::write_gb_cart(&d, "Tetris", "TETRIS");
    let a = shelf_in(d.path(), state);
    (d, a)
}

fn shelf_in(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    for _ in 0..40 {
        a.update(0.05);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a
}

fn shelf() -> (TempDir, App) {
    shelf_with(SlotState::default())
}

fn on_recents() -> (TempDir, App) {
    let recent = Recent { platform: Platform::Gba, stem: "Birch".into() };
    let (d, mut a) = shelf_with(SlotState { show_recents: true, recents: vec![recent], ..Default::default() });
    for _ in 0..6 {
        if says(&a, act(Action::ForgetRecent)) {
            return (d, a);
        }
        common::through(&mut a, Btn::L1);
        a.update(0.5);
    }
    panic!("never reached Recents: {:?}", a.buttons_here());
}

#[test]
fn the_shelf_says_what_its_buttons_do() {
    let (_d, mut a) = shelf();
    let want = [
        Does::Play,
        Does::PlayFromStart,
        act(Action::PreviousShelf),
        act(Action::NextShelf),
        act(Action::Favorite),
        act(Action::BrightnessDown),
        act(Action::BrightnessUp),
        act(Action::BlueLightDown),
        act(Action::BlueLightUp),
        act(Action::FavoriteHold),
        act(Action::ForgetRecentHold),
        act(Action::SelectTap),
        act(Action::SelectHold),
        Does::ChooseCore,
        Does::PreviousLetter,
        Does::NextLetter,
        Does::DrawGame,
    ];
    assert_eq!(does(&a), want);
    let before = a.buttons_here();
    a.apply(Action::QuickMenu);
    assert!(a.quick_menu().is_some(), "setup");
    assert_eq!(a.buttons_here(), before, "the sheet is about the shelf under the menu");
    none_is_refused("shelf", shelf);
}

/// The letters are where the shelf's view puts them, and each goes to its own.
#[test]
fn the_letters_of_the_sheet_follow_the_view() {
    for (view, keys) in [(ShelfView::Carts, [Btn::Up, Btn::Down]), (ShelfView::List, [Btn::Left, Btn::Right])] {
        let there = || {
            let mut state = SlotState::default();
            state.shelf_views.set("gba", view);
            shelf_with(state)
        };
        none_is_refused(&format!("{view:?}"), there);
        for (does, key, to) in [(Does::PreviousLetter, keys[0], "Dune"), (Does::NextLetter, keys[1], "Birch")] {
            let (_d, mut a) = there();
            assert_eq!(a.selected_stem(), Some("Amber"), "setup");
            let press = line(&a, does);
            assert_eq!(press.chord.button, key, "{view:?}");
            play(&mut a, press);
            assert_eq!(a.selected_stem(), Some(to), "{view:?}: {does:?}");
        }
    }
    let there = || {
        let mut state = SlotState::default();
        state.shelf_views.set("gba", ShelfView::Grid);
        shelf_with(state)
    };
    none_is_refused("Grid", there);
    let (_d, a) = there();
    assert!(!says(&a, Does::PreviousLetter));
    assert!(!says(&a, Does::NextLetter));
}

#[test]
fn on_recents_the_button_takes_the_game_off_and_gives_no_status() {
    let (_d, mut a) = on_recents();
    assert!(!says(&a, act(Action::ForgetRecentHold)));
    let press = line(&a, act(Action::ForgetRecent));
    assert_eq!(a.selected_stem(), Some("Birch"));
    play(&mut a, press);
    assert!(!says(&a, act(Action::ForgetRecent)), "it is still there");
}

/// Its label and its program come with it: nothing to choose, and slot would refuse.
#[test]
fn a_pc_game_has_no_studio_nor_core() {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/PORTS")).unwrap();
    std::fs::write(d.path().join("Games/PORTS/Blobby.port"), b"blobbyvolley2\n").unwrap();
    let a = shelf_in(d.path(), SlotState::default());
    assert_eq!(a.selected_cart().map(|c| c.platform), Some(Platform::Port), "setup");
    assert!(!says(&a, act(Action::SelectTap)) && !says(&a, Does::ChooseCore));
    assert!(says(&a, Does::Play) && says(&a, act(Action::ForgetRecentHold)));
}

#[test]
fn an_empty_shelf_says_nothing_of_games() {
    let d = tmp_root_with_carts(&[]);
    let a = shelf_in(d.path(), SlotState::default());
    let screen = [Action::BrightnessDown, Action::BrightnessUp, Action::BlueLightDown, Action::BlueLightUp];
    assert_eq!(does(&a), screen.map(act));
}

// On the shelf of the music.

/// A tape of two tracks in front, its length read when the player is up.
fn on_music(kid_mode: KidMode, keys: &[Btn]) -> (TempDir, App) {
    let d = tmp_root_with_carts(&MANY);
    let tape = d.path().join("Music/Album");
    std::fs::create_dir_all(&tape).unwrap();
    for file in ["01 One.wav", "02 Two.wav"] {
        std::fs::write(tape.join(file), made::wav(1, 8, 1, 4_000, 4_000 * 60)).unwrap();
    }
    let mut a = shelf_in(d.path(), SlotState { kid_mode, ..Default::default() });
    let wait = |a: &mut App, what: &str, done: &dyn Fn(&App) -> bool| {
        for _ in 0..5_000 {
            a.update(0.001);
            if done(a) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("never: {what}");
    };
    for _ in 0..10 {
        if a.shelf_key() != "music" {
            common::through(&mut a, Btn::R1);
        }
    }
    wait(&mut a, "the tape", &|a| !a.music().albums().is_empty());
    for key in keys {
        common::through(&mut a, *key);
    }
    if a.music().view() == View::Player {
        wait(&mut a, "its length", &|a| a.music().track_length().is_some());
    }
    (d, a)
}

const THERE: [(&str, &[Btn]); 5] = [
    ("shelf", &[]),
    ("shelf, a track in the player", &[Btn::A, Btn::A, Btn::B, Btn::B]),
    ("list", &[Btn::A]),
    ("list, a track in the player", &[Btn::A, Btn::A, Btn::B]),
    ("player", &[Btn::A, Btn::A]),
];

/// The sheet says all that the player's own buttons do, in each of its screens.
#[test]
fn the_music_says_what_its_buttons_do() {
    let turns = [Does::PreviousTrack, Does::NextTrack];
    let want: [Vec<Does>; 5] = [
        vec![Does::OpenTape],
        vec![Does::OpenTape, Does::OpenPlayer],
        vec![Does::PlayOrPause],
        vec![Does::PlayOrPause, turns[0], turns[1], Does::OpenPlayer],
        vec![
            Does::PlayOrPause,
            turns[0],
            turns[1],
            Does::BackTenSeconds,
            Does::ForwardTenSeconds,
            Does::Quieter,
            Does::Louder,
            Does::Shuffle,
            Does::Repeat,
            Does::TurnOffMusic,
        ],
    ];
    for ((what, keys), mut want) in THERE.into_iter().zip(want) {
        let (_d, mut a) = on_music(KidMode::Off, keys);
        let shelves = [Action::PreviousShelf, Action::NextShelf].map(act);
        assert_eq!(shelves.iter().all(|d| says(&a, *d)), what.starts_with("shelf"), "{what}");
        assert_eq!(shelves.iter().any(|d| says(&a, *d)), what.starts_with("shelf"), "{what}");
        let own = |a: &App| does(a).into_iter().filter(|d| !matches!(d, Does::Action(_))).collect::<Vec<_>>();
        assert_eq!(own(&a), want, "{what}");
        a.apply(Action::QuickMenu);
        assert_eq!(own(&a), want, "{what}, under the menu");
        // A child's shoulders and START are the player's there too.
        let (_d, a) = on_music(KidMode::Shelves, keys);
        assert_eq!(own(&a), std::mem::take(&mut want), "{what}, a child's");
    }
}

/// What the player shows of itself: each line of the sheet changes the part it is about.
#[derive(Debug, PartialEq)]
struct Shown {
    view: View,
    playing: bool,
    track: Option<String>,
    ms: Option<u64>,
    volume: u8,
    set: Option<(bool, Repeat)>,
}

fn shown(a: &App) -> Shown {
    let track = a.music().track();
    let set = match slot::music::faces::of(a).map(|scene| scene.page) {
        Some(Page::Player(p)) => Some((p.shuffle, p.repeat)),
        _ => None,
    };
    Shown {
        view: a.music().view(),
        playing: a.music().playing(),
        track: track.map(|(t, _)| t.title.clone()),
        ms: track.map(|(_, ms)| ms),
        volume: a.volume(),
        set,
    }
}

#[test]
fn each_line_of_the_music_does_what_it_says() {
    for kid in [KidMode::Off, KidMode::Shelves] {
        for (what, keys) in THERE {
            let sheet = on_music(kid, keys).1.buttons_here();
            for line in sheet.into_iter().filter(|l| !matches!(l.does, Does::Action(_))) {
                let (_d, mut a) = on_music(kid, keys);
                if line.does == Does::BackTenSeconds {
                    common::through(&mut a, Btn::Right);
                }
                let was = shown(&a);
                play(&mut a, line.press);
                let now = shown(&a);
                let done = match line.does {
                    Does::OpenTape => now.view == View::List,
                    Does::OpenPlayer => now.view == View::Player,
                    Does::PlayOrPause => now.playing != was.playing,
                    Does::PreviousTrack | Does::NextTrack => now.track != was.track,
                    Does::BackTenSeconds => (was.ms, now.ms) == (Some(10_000), Some(0)),
                    Does::ForwardTenSeconds => (was.ms, now.ms) == (Some(0), Some(10_000)),
                    Does::Quieter => now.volume < was.volume,
                    Does::Louder => now.volume > was.volume,
                    Does::TurnOffMusic => now.track.is_none() && !now.playing,
                    Does::Shuffle => now.set.unwrap().0 != was.set.unwrap().0,
                    Does::Repeat => now.set.unwrap().1 != was.set.unwrap().1,
                    other => panic!("{what}: {other:?} is not the music's"),
                };
                assert!(done, "{what}, {kid:?}: {line:?}\n{was:?}\n{now:?}");
            }
        }
    }
}

/// With nothing on the card A reads it again, and the sheet says so.
#[test]
fn with_no_tape_a_reads_the_card_again() {
    let d = tmp_root_with_carts(&MANY);
    std::fs::create_dir_all(d.path().join("Music")).unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    for _ in 0..10 {
        if a.shelf_key() != "music" {
            common::through(&mut a, Btn::R1);
        }
    }
    for _ in 0..200 {
        a.update(0.001);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(says(&a, Does::ReadMusic) && !says(&a, Does::OpenTape), "{:?}", a.buttons_here());
}

// A child's console.

#[test]
fn a_child_is_told_only_what_still_works() {
    let kid = |mode| SlotState { kid_mode: mode, ..Default::default() };
    for mode in [KidMode::Shelves, KidMode::OneShelf] {
        let new = || shelf_with(kid(mode));
        let (_d, a) = new();
        let mut want = vec![Does::Play];
        want.extend(match mode {
            KidMode::Shelves => [Action::PreviousShelf, Action::NextShelf].map(act),
            _ => [Action::BrightnessDown, Action::BrightnessUp].map(act),
        });
        want.extend([Does::PreviousLetter, Does::NextLetter, Does::DrawGame]);
        assert_eq!(does(&a), want, "{mode:?}");
        none_is_refused("child, shelf", new);

        let game = || {
            let d = tmp_root_with_carts(&["Emerald"]);
            let state = SlotState { cart: Some("Emerald".into()), clock_set: true, ..kid(mode) };
            write_slot_state(d.path(), &state).unwrap();
            let mut a = App::boot(d.path());
            a.set_snapshot(StubSnapshot::boxed());
            a.on_core_ready();
            for _ in 0..120 {
                a.update(1.0 / 60.0);
            }
            (d, a)
        };
        let (_d, mut a) = game();
        let want = [Action::BrightnessDown, Action::BrightnessUp, Action::Eject].map(act);
        assert_eq!(does(&a), want, "{mode:?}");
        none_is_refused("child, game", game);
        // MENU takes the game out, and that is what is said.
        let out = line(&a, act(Action::Eject));
        assert_eq!(out, Press { chord: Chord { modifier: None, button: Btn::Menu }, how: How::Tap });
        play(&mut a, out);
        assert!(!matches!(a.phase(), Phase::Playing { .. }), "{mode:?}");
    }
}

// The buttons nobody sets: each does what its line says.

#[test]
fn a_plays_and_held_plays_from_the_start() {
    let (_d, mut a) = shelf();
    let (tap, held) = (line(&a, Does::Play), line(&a, Does::PlayFromStart));
    assert_eq!((tap.chord, tap.how, held.how), (held.chord, How::Tap, How::Hold));
    play(&mut a, tap);
    assert!(matches!(a.phase(), Phase::Inserting { .. }) && !a.starting_clean());
    let (_d, mut a) = shelf();
    play(&mut a, held);
    assert!(a.starting_clean(), "{:?}", a.phase());
    // With Resume on Insert off, both are the same: one line is enough.
    let (_d, a) = shelf_with(SlotState { resume_insert: false, ..Default::default() });
    assert!(says(&a, Does::Play) && !says(&a, Does::PlayFromStart));
}

#[test]
fn y_held_opens_the_collections_and_follows_the_button_it_is_set_to() {
    let (d, mut a) = shelf();
    let press = line(&a, act(Action::FavoriteHold));
    assert_eq!((press.chord.button, press.how), (Btn::Y, How::Hold));
    play(&mut a, press);
    assert!(a.tick_list_view().is_some());
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::Favorite, Binding::plain(Device::L2));
    keys.set(CarouselAction::PreviousCollection, None);
    write_carousel(d.path(), &keys).unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    let press = line(&a, act(Action::FavoriteHold));
    assert_eq!(press.chord.button, Btn::L2);
    play(&mut a, press);
    assert!(a.tick_list_view().is_some());
    // Recents has it too, where X held gives no status.
    let (_d, a) = on_recents();
    assert!(says(&a, act(Action::FavoriteHold)));
}

#[test]
fn x_held_gives_a_status_and_follows_the_button_it_is_set_to() {
    let (d, mut a) = shelf();
    let press = line(&a, act(Action::ForgetRecentHold));
    assert_eq!((press.chord.button, press.how), (Btn::X, How::Hold));
    play(&mut a, press);
    assert!(a.status_view().is_some());
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::ForgetRecent, Binding::plain(Device::L2));
    keys.set(CarouselAction::PreviousCollection, None);
    write_carousel(d.path(), &keys).unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    let press = line(&a, act(Action::ForgetRecentHold));
    assert_eq!(press.chord.button, Btn::L2);
    play(&mut a, press);
    assert!(a.status_view().is_some());
    // Two buttons together cannot be held for it.
    keys.set(CarouselAction::ForgetRecent, Binding::pair(Device::A, Device::B));
    write_carousel(d.path(), &keys).unwrap();
    let a = shelf_in(d.path(), SlotState::default());
    assert!(!says(&a, act(Action::ForgetRecentHold)));
}

#[test]
fn select_opens_the_studio_and_held_checks_games() {
    let (_d, mut a) = shelf();
    let press = line(&a, act(Action::SelectTap));
    play(&mut a, press);
    assert!(a.studio().is_some() && a.edit().is_none());
    let (_d, mut a) = shelf();
    let press = line(&a, act(Action::SelectHold));
    play(&mut a, press);
    assert!(a.edit().is_some() && a.studio().is_none());
}

/// In the list of collections START opens the page of one, and there X deletes it: A only asks.
#[test]
fn start_on_a_collection_and_only_x_deletes_it() {
    let (d, _) = shelf();
    let file = d.path().join("Collections/Mix.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "gba/Birch\n").unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    let press = line(&a, act(Action::FavoriteHold));
    play(&mut a, press);
    let mut tap = |button| {
        play(&mut a, Press { chord: Chord { modifier: None, button }, how: How::Tap });
        a.asks_to_delete_collection()
    };
    assert!(!tap(Btn::Start) && !tap(Btn::Down) && tap(Btn::A), "setup");
    assert!(tap(Btn::A) && file.is_file());
    assert!(!tap(Btn::X) && !file.exists());
}

/// On the shelf of a collection, Select held takes the game instead: right moves it, A puts it down.
#[test]
fn select_held_on_a_collection_takes_the_game() {
    let (d, _) = shelf();
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Mix.txt"), "gba/Birch\ngb/Tetris\n").unwrap();
    std::fs::write(d.path().join("Collections/One.txt"), "gba/Birch\n").unwrap();
    let on = |name: &str| {
        let shelf = Some(format!("collection/{name}"));
        let birch = Recent { platform: Platform::Gba, stem: "Birch".into() };
        let a = shelf_in(d.path(), SlotState { shelf: shelf.clone(), shelf_cart: Some(birch), ..Default::default() });
        assert_eq!(Some(a.shelf_key()), shelf, "setup");
        a
    };
    let mut a = on("Mix");
    assert!(!says(&a, act(Action::SelectHold)));
    let press = line(&a, Does::MoveGame);
    assert_eq!((press.chord.button, press.how), (Btn::Select, How::Hold));
    play(&mut a, press);
    assert!(matches!(a.edit(), Some(slot::editing::Edit::Moving { .. })));
    for button in [Btn::Right, Btn::A] {
        play(&mut a, Press { chord: Chord { modifier: None, button }, how: How::Tap });
    }
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_stems(), ["Tetris", "Birch"]);
    // Nothing of it is left to write over the next start.
    a.flush_state();
    drop(a);
    // Alone, a game has nowhere to go.
    let a = on("One");
    assert!(!says(&a, Does::MoveGame) && !says(&a, act(Action::SelectHold)));
}

#[test]
fn start_chooses_the_core() {
    let (_d, mut a) = shelf();
    let press = line(&a, Does::ChooseCore);
    play(&mut a, press);
    assert!(a.core_picker().is_some());
}

#[test]
fn up_and_down_change_letter_and_b_held_draws_a_game() {
    for what in [Does::PreviousLetter, Does::NextLetter, Does::DrawGame] {
        let (_d, mut a) = shelf();
        let before = a.selected_stem().map(str::to_string);
        assert!(before.is_some(), "setup");
        let press = line(&a, what);
        play(&mut a, press);
        for _ in 0..40 {
            a.update(0.05);
        }
        assert!(matches!(a.phase(), Phase::Shelf));
        // Up on the first letter has nowhere to go; the others have.
        if what != Does::PreviousLetter {
            assert_ne!(a.selected_stem().map(str::to_string), before, "{what:?}");
        }
    }
    // B set to something else draws nothing.
    let (d, _) = shelf();
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::Favorite, Binding::plain(Device::B));
    write_carousel(d.path(), &keys).unwrap();
    assert!(!says(&shelf_in(d.path(), SlotState::default()), Does::DrawGame));
}

#[test]
fn menu_opens_the_menu_twice_the_album_and_held_takes_the_game_out() {
    let (_d, mut a) = playing(Platform::Gba);
    let press = line(&a, act(Action::QuickMenu));
    play(&mut a, press);
    assert!(a.in_game_menu().is_some());
    let (_d, mut a) = playing(Platform::Gba);
    let press = line(&a, act(Action::Polaroids));
    assert_eq!((press.chord.button, press.how), (Btn::Menu, How::Twice));
    play(&mut a, press);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }), "{:?}", a.phase());
    let (_d, mut a) = playing(Platform::Gba);
    let press = line(&a, act(Action::Eject));
    assert_eq!((press.chord.button, press.how), (Btn::Menu, How::Hold));
    play(&mut a, press);
    assert!(!matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
}

#[test]
fn select_and_menu_are_there_only_when_the_game_can_be_linked() {
    let (_d, mut a) = playing(Platform::Gba);
    let press = line(&a, act(Action::GameMenu));
    play(&mut a, press);
    assert!(a.game_menu().is_some());
    let (d, mut a) = playing(Platform::Gba);
    a.set_wifi_probe(d.path().join("no-wlan0"));
    assert!(!says(&a, act(Action::GameMenu)), "with no Wi-Fi");
    a.apply(Action::GameMenu);
    assert!(a.game_menu().is_none(), "setup: it opened");
}

#[test]
fn the_shoulders_of_a_game_boy_game_change_the_picture() {
    let (d, mut a) = playing(Platform::Gb);
    for (what, mode) in [(Does::Stretch, VideoMode::Stretch), (Does::ActualSize, VideoMode::Actual)] {
        let press = line(&a, what);
        play(&mut a, press);
        assert_eq!(video_mode_for(d.path(), "Jeu"), mode, "{what:?}");
    }
    // A shortcut set to L1 takes it.
    let (d, _) = playing(Platform::Gb);
    let mut keys = ShortcutKeys::default();
    keys.set(Shortcut::Screenshot, Binding::plain(Device::L1));
    write_shortcuts(d.path(), &keys).unwrap();
    let mut a = app_playing_in(d.path(), "Jeu");
    a.set_platform(Platform::Gb);
    assert!(!says(&a, Does::Stretch) && says(&a, Does::ActualSize), "{:?}", a.buttons_here());
}
