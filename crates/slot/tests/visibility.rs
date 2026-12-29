//! Visibility (Select held, then Select): hide and show games, hide and show shelves. These
//! pin how it behaves, whatever else the shelf editing does.

mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, Recent, ShelfMode, SlotState, Visibility};
use slot_ui::{Draw, TexId};
use tempfile::TempDir;

fn game(platform: Platform, stem: &str) -> Recent {
    Recent {
        platform,
        stem: stem.into(),
    }
}

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Apotris", "Drill Dozer"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    d
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .expect("write slot.state");
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    common::through(a, btn);
}

fn go_to(a: &mut App, shelf: &str) {
    for _ in 0..12 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        press(a, Btn::R1);
    }
    panic!("never reached the {shelf} shelf");
}

fn open_visibility(a: &mut App) {
    common::hold(a, Btn::Select, 800);
    press(a, Btn::Select);
}

fn said(a: &App) -> Option<String> {
    a.collection_said().map(|(_, text)| text.to_string())
}

fn favorites(list: &[(Platform, &str)]) -> SlotState {
    SlotState {
        favorites: list.iter().map(|(p, s)| game(*p, s)).collect(),
        ..SlotState::default()
    }
}

#[test]
fn select_held_then_select_opens_visibility_and_says_so() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    assert!(a.edit().is_some());
    assert_eq!(a.picked_count(), Some(1), "the cart in front starts checked");
    press(&mut a, Btn::Select);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    assert!(a.edit().is_some());
}

#[test]
fn x_hides_the_checked_games_everywhere_and_writes_the_file() {
    let d = card();
    let mut a = boot_with(
        d.path(),
        favorites(&[(Platform::Gba, "Apotris"), (Platform::Gb, "Catrap")]),
    );
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.selected_stem(), Some("Apotris"));
    open_visibility(&mut a);
    press(&mut a, Btn::X);
    assert_eq!(said(&a).as_deref(), Some("Games hidden"));
    assert_eq!(a.picked_count(), Some(0), "the checks are cleared once hidden");
    assert!(Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
    // Still on the shelf while Visibility is open.
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::B);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    go_to(&mut a, "Favorites");
    assert_eq!(a.shelf_stems(), ["Catrap"]);
    assert_eq!(slot_store::scan(d.path()).unwrap().len(), 3, "no ROM removed");
}

#[test]
fn a_hidden_game_comes_back_in_visibility_and_y_shows_it_after_a_reboot() {
    let d = card();
    let mut hidden = Visibility::default();
    hidden.set_game(&game(Platform::Gba, "Apotris"), true);
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    open_visibility(&mut a);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    press(&mut a, Btn::A); // Unchecks Drill Dozer.
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    assert_eq!(said(&a).as_deref(), Some("Games shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    assert!(!Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
}

#[test]
fn start_hides_a_system_shelf_and_start_again_shows_it() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf hidden"));
    assert!(Visibility::load(d.path()).shelf_hidden("gba"));
    press(&mut a, Btn::B);
    assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    for _ in 0..12 {
        press(&mut a, Btn::R1);
        assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
    }

    open_visibility(&mut a);
    go_to(&mut a, "Game Boy Advance");
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Shelf shown"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
    assert!(!Visibility::load(d.path()).shelf_hidden("gba"));
}

#[test]
fn start_on_favorites_hides_nothing() {
    let d = card();
    let mut a = boot_with(d.path(), favorites(&[(Platform::Gba, "Drill Dozer")]));
    go_to(&mut a, "Favorites");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(said(&a).as_deref(), Some("Visibility"));
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_platform_name(), Some("Favorites"));
    assert!(!Visibility::load(d.path()).has_hidden_shelves());
}

#[test]
fn select_ends_visibility_like_b() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
}

#[test]
fn ending_on_a_shelf_just_hidden_lands_elsewhere() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy");
    open_visibility(&mut a);
    press(&mut a, Btn::Start);
    press(&mut a, Btn::Select);
    assert!(a.edit().is_none());
    assert_ne!(a.shelf_platform_name(), Some("Game Boy"));
    assert_ne!(a.shelf_key(), "gb");
}

#[test]
fn an_entirely_hidden_library_can_be_recovered() {
    let d = card();
    let mut hidden = Visibility::default();
    for cart in slot_store::scan(d.path()).unwrap() {
        hidden.set_game(&game(cart.platform, &cart.stem), true);
    }
    hidden.save(d.path()).unwrap();

    let mut a = boot_with(d.path(), SlotState::default());
    assert_eq!(a.carts().count(), 0);
    open_visibility(&mut a);
    assert_eq!(a.carts().count(), 3);
    assert!(a.selected_stem().is_some());
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    press(&mut a, Btn::B);
    assert_eq!(a.carts().count(), 1);
}

#[test]
fn x_and_y_without_visibility_write_no_visibility() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    common::hold(&mut a, Btn::Select, 800);
    a.apply(Action::ForgetRecent);
    a.apply(Action::Favorite);
    press(&mut a, Btn::B);
    assert!(!d.path().join("Config/visibility.txt").exists());
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
}

const LEGENDS: usize = 9000;
const NAME: usize = 9100;
const CARTS: usize = 9200;

/// What the shelf draws: where each texture stands, as left, top, right and bottom.
fn drawn(a: &App) -> Vec<(usize, [f32; 4])> {
    let mut out = Vec::new();
    a.draw(&mut out);
    let id = |tex: TexId| (LEGENDS..CARTS + 40).find(|&i| tex == TexId::from_raw(i));
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } => Some((id(tex)?, [x, y, x + w, y + h])),
            Draw::Quad { corners, tex, .. } => {
                let edge = |k: usize, pick: fn(f32, f32) -> f32| corners.map(|c| c[k]).into_iter().reduce(pick).unwrap();
                Some((id(tex)?, [edge(0, f32::min), edge(1, f32::min), edge(0, f32::max), edge(1, f32::max)]))
            }
            _ => None,
        })
        .collect()
}

fn legends(a: &App) -> Vec<(usize, [f32; 4])> {
    drawn(a).into_iter().filter(|(i, _)| *i < NAME).collect()
}

fn dress(a: &mut App) {
    let faces = slot_ui::picking_legend_faces([255; 3]);
    let set = std::array::from_fn(|i| (TexId::from_raw(LEGENDS + i), faces[i].w));
    a.set_picking_faces([set; 2]);
    let name = slot_ui::title_line_face("Game Boy");
    a.set_shelf_platform_face(TexId::from_raw(NAME), name.w, name.h);
    for (i, want) in a.face_wants().into_iter().enumerate().take(40) {
        a.set_cart_face(want.shelf, want.index, TexId::from_raw(CARTS + i));
    }
    a.update(0.016); // The shelf's name starts to show.
    let now = a.now();
    a.tick_ms(now + 100);
}

/// Opening Visibility on `shelf` moves neither its carts nor its name, and whatever is chosen its
/// legends stand on the bar, in one row at their own size, apart, on the screen and off the slot.
/// The shelf's own stands over the shelf, clear of its name and its carts.
fn visibility_is_laid_out(a: &mut App, shelf: &str, count: usize, at: &str) {
    go_to(a, shelf);
    common::hold(a, Btn::Select, 800);
    dress(a);
    let wall = |a: &App| drawn(a).into_iter().filter(|(i, _)| *i >= NAME).collect::<Vec<_>>();
    let before = wall(a);
    assert!(before.iter().any(|d| d.0 == NAME) && before.iter().any(|d| d.0 >= CARTS), "{at}: {before:?}");
    press(a, Btn::Select);
    assert_eq!(wall(a), before, "{at}: opening Visibility moves the shelf");
    let canvas = a.canvas();
    let mut talks = true;
    // The game in front checked, then not; the shelf shown, then hidden.
    for btn in [Btn::A, Btn::Start, Btn::A, Btn::Start] {
        // Opening Visibility and hiding a shelf say so, over the place of the shelf's legend.
        assert!(!talks || legends(a).iter().all(|d| d.0 != SHELF), "{at}: the shelf's legend over the words said");
        let now = a.now();
        a.tick_ms(now + 2_000);
        let (over, on_bar): (Vec<_>, Vec<_>) = legends(a).into_iter().partition(|d| d.0 == SHELF);
        assert_eq!(over.len(), (shelf != "Favorites") as usize, "{at}: the shelf's legend");
        for (_, [l, t, r, b]) in over {
            assert_eq!(b - t, slot_ui::MOUTH_H, "{at}: the shelf's legend is squeezed");
            assert!(r - slot_ui::HINT_EDGE as f32 <= canvas.w && t >= -slot_ui::MOUTH_H / 2.0, "{at}");
            // Its ink: the button, the tallest of it, is 30 px high round the middle of the face.
            let ink = [l, t + slot_ui::LEGEND_INK_MID - 15.0, r, t + slot_ui::LEGEND_INK_MID + 15.0];
            for (id, [cl, ct, cr, cb]) in wall(a) {
                let apart = ink[2] <= cl || cr <= ink[0] || ink[3] <= ct || cb <= ink[1];
                assert!(apart, "{at}: the shelf's legend {ink:?} covers {id} {:?}", [cl, ct, cr, cb]);
            }
        }
        let seen: Vec<[f32; 4]> = on_bar.into_iter().map(|d| d.1).collect();
        let mouth = canvas.centred(slot_ui::MOUTH_W);
        for &[l, t, r, b] in &seen {
            assert_eq!(b - t, slot_ui::MOUTH_H, "{at}: a legend is squeezed");
            assert_eq!(b, canvas.h, "{at}: a legend is off the bar");
            assert!(l >= 0.0 && r - slot_ui::HINT_EDGE as f32 <= canvas.w, "{at}: {l}..{r}");
            let (first, last) = (l + slot_ui::HINT_EDGE as f32, r - slot_ui::HINT_EDGE as f32);
            assert!(last <= mouth - 3.0 || first >= mouth + slot_ui::MOUTH_W + 3.0, "{at}: {l}..{r} on the slot");
        }
        assert_eq!(seen.len(), count, "{at}: the legends");
        for p in seen.windows(2) {
            let gap = p[1][0] - (p[0][2] - slot_ui::HINT_EDGE as f32);
            assert!(gap >= 8.0, "{at}: {gap} px apart");
        }
        press(a, btn);
        talks = btn == Btn::Start;
    }
}

const HIDE: usize = LEGENDS + 4;
const SHOW: usize = LEGENDS + 5;
const SHELF: usize = LEGENDS + 6;

/// Which of Hide and Show the bar says.
fn hide_and_show(a: &App) -> (bool, bool) {
    let said = legends(a);
    let says = |id| said.iter().any(|l| l.0 == id);
    (says(HIDE), says(SHOW))
}

/// How strongly the bar shows each legend.
fn strengths(a: &App) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    a.draw(&mut out);
    let id = |tex: TexId| (LEGENDS..NAME).find(|&i| tex == TexId::from_raw(i));
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { tex, alpha, .. } => Some((id(tex)?, alpha)),
            _ => None,
        })
        .collect()
}

/// Two GBA games, Apotris hidden, Visibility open on `shelf` with only the cart in front checked.
fn one_of_two_hidden(shelf: &str) -> (TempDir, App) {
    let d = card();
    let mut hidden = Visibility::default();
    hidden.set_game(&game(Platform::Gba, "Apotris"), true);
    hidden.save(d.path()).unwrap();
    let both = [(Platform::Gba, "Apotris"), (Platform::Gba, "Drill Dozer")];
    let mut a = boot_with(d.path(), favorites(&both));
    go_to(&mut a, shelf);
    open_visibility(&mut a);
    dress(&mut a);
    // The word said on opening has the top of the screen to itself, then goes.
    let now = a.now();
    a.tick_ms(now + 2_000);
    (d, a)
}

#[test]
fn a_hidden_game_alone_says_show_and_y_shows_it_again() {
    let (d, mut a) = one_of_two_hidden("Game Boy Advance");
    assert_eq!(hide_and_show(&a), (true, false), "Drill Dozer, checked, can be hidden");
    press(&mut a, Btn::A);
    assert_eq!(a.picked_count(), Some(0));
    assert_eq!(hide_and_show(&a), (true, false), "nothing checked");
    for (id, alpha) in strengths(&a) {
        assert_eq!(alpha < 1.0, id == HIDE, "nothing checked greys Hide alone: legend {id} at {alpha}");
    }
    press(&mut a, Btn::Left);
    press(&mut a, Btn::A);
    assert_eq!((a.selected_stem(), a.picked_count()), (Some("Apotris"), Some(1)));
    assert_eq!(hide_and_show(&a), (false, true), "only a hidden game is checked");
    assert!(strengths(&a).iter().all(|l| l.1 == 1.0), "every key has something to do");
    press(&mut a, Btn::Y);
    assert_eq!(said(&a).as_deref(), Some("Games shown"));
    assert!(!Visibility::load(d.path()).game_hidden(Platform::Gba, "Apotris"));
}

#[test]
fn a_mixed_choice_can_be_hidden_or_shown_whatever_the_bar_says() {
    // On a console's shelf START takes the room of one of the two; Favorites has room for both.
    for (shelf, bar) in [("Game Boy Advance", (true, false)), ("Favorites", (true, true))] {
        for (btn, hidden) in [(Btn::X, true), (Btn::Y, false)] {
            let (d, mut a) = one_of_two_hidden(shelf);
            press(&mut a, Btn::Left);
            press(&mut a, Btn::A);
            assert_eq!(a.picked_count(), Some(2), "{shelf}");
            assert_eq!(hide_and_show(&a), bar, "{shelf}");
            press(&mut a, btn);
            let now = Visibility::load(d.path());
            for stem in ["Apotris", "Drill Dozer"] {
                assert_eq!(now.game_hidden(Platform::Gba, stem), hidden, "{shelf} {btn:?} {stem}");
            }
        }
    }
}

/// The Visibility legends keep the size of every other footer row, on every screen, style and
/// language. They were squeezed together, down to 56 %, when their words were too long.
/// Pixel mode and the language are global: this test runs again in a process of its own.
#[test]
fn the_visibility_legends_stand_in_one_row_at_their_own_size() {
    const ALONE: &str = "SLOT_VISIBILITY_LEGENDS_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["the_visibility_legends_stand_in_one_row_at_their_own_size", "--exact", "--nocapture"])
            .env(ALONE, "1")
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    for language in [Language::French, Language::English] {
        for pixel_ui in [false, true] {
            for panel in [(640, 480), (720, 480), (1024, 768)] {
                // Favorites has no shelf to hide: no START there.
                for (shelf, count) in [("Game Boy Advance", 3), ("Game Boy", 3), ("Favorites", 3)] {
                    let d = card();
                    let state = SlotState {
                        language,
                        language_picked: true,
                        pixel_ui,
                        ..favorites(&[(Platform::Gb, "Catrap")])
                    };
                    let mut a = boot_with(d.path(), state);
                    a.set_panel(panel);
                    let at = format!("{language:?} pixel={pixel_ui} {panel:?} {shelf}");
                    visibility_is_laid_out(&mut a, shelf, count, &at);
                }
            }
        }
    }
    slot_ui::text::set_pixel(false);
}

/// A card with no game: Select held asked the empty shelf for its front cart and stopped the app.
/// Every key of the mode leaves it standing, with no cart drawn, and B goes back to the shelf.
#[test]
fn select_held_on_a_card_with_no_game_shows_an_empty_shelf() {
    let d = tmp_root_with_carts(&[]);
    let mut a = boot_with(d.path(), SlotState::default());
    dress(&mut a);
    assert!(a.shelf_stems().is_empty());
    for visibility in [false, true] {
        common::hold(&mut a, Btn::Select, 800);
        if visibility {
            press(&mut a, Btn::Select);
        }
        assert!(a.edit().is_some(), "visibility={visibility}: Select held opened nothing");
        for btn in [
            Btn::A, Btn::X, Btn::Y, Btn::Start, Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::R1, Btn::L1,
        ] {
            let lit = strengths(&a);
            assert!(lit.len() > 1, "visibility={visibility}: {lit:?}");
            assert!(lit.iter().any(|&(_, alpha)| alpha < 1.0), "visibility={visibility}: A is not dimmed, {lit:?}");
            press(&mut a, btn);
            a.update(1.0 / 60.0);
            assert_eq!(a.picked_count(), Some(0), "visibility={visibility} {btn:?}");
        }
        press(&mut a, Btn::B);
        assert!(a.edit().is_none(), "visibility={visibility}: B did not leave");
        drawn(&a);
    }
}

/// START in Visibility on a card with no game hides nothing: no console's shelf is under it.
#[test]
fn start_on_an_empty_shelf_hides_nothing() {
    for shelf_mode in [ShelfMode::All, ShelfMode::Collections] {
        // The shelf remembered from a card that still had games is no console's either.
        for shelf in [None, Some("gba".to_string())] {
            let d = tmp_root_with_carts(&[]);
            let mut a = boot_with(
                d.path(),
                SlotState { shelf_mode, shelf: shelf.clone(), ..SlotState::default() },
            );
            open_visibility(&mut a);
            press(&mut a, Btn::Start);
            assert_eq!(said(&a).as_deref(), Some("Visibility"), "{shelf_mode:?} {shelf:?}");
            press(&mut a, Btn::B);
            assert!(!Visibility::load(d.path()).has_hidden_shelves(), "{shelf_mode:?} {shelf:?}");
        }
    }
}

/// Every shelf could be hidden, one START at a time: the console then showed an empty wall, with
/// nothing to say why. The last one with a game to show stays.
#[test]
fn the_last_visible_shelf_cannot_be_hidden() {
    for shelf_mode in [ShelfMode::All, ShelfMode::Collections] {
        let d = card();
        let mut a = boot_with(d.path(), SlotState { shelf_mode, ..SlotState::default() });
        open_visibility(&mut a);
        go_to(&mut a, "Game Boy Advance");
        press(&mut a, Btn::Start);
        assert_eq!(said(&a).as_deref(), Some("Shelf hidden"), "{shelf_mode:?}");
        go_to(&mut a, "Game Boy");
        press(&mut a, Btn::Start);
        assert_eq!(said(&a).as_deref(), Some("Keep one shelf visible"), "{shelf_mode:?}");
        let kept = Visibility::load(d.path());
        assert!(kept.shelf_hidden("gba") && !kept.shelf_hidden("gb"), "{shelf_mode:?}");
        press(&mut a, Btn::B);
        if shelf_mode == ShelfMode::All {
            assert_eq!(a.shelf_stems(), ["Catrap"]);
            assert_eq!(App::boot(d.path()).shelf_stems(), ["Catrap"], "after a reboot");
        }
    }
}

/// The same wall emptied by its games: hiding the last ones shown is refused, the checks stay.
#[test]
fn the_last_visible_games_cannot_be_hidden() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    open_visibility(&mut a);
    go_to(&mut a, "Game Boy Advance");
    press(&mut a, Btn::Start);
    go_to(&mut a, "Game Boy");
    if a.picked_count() == Some(1) {
        press(&mut a, Btn::A); // Catrap beside the game checked when the choice began.
    }
    assert_eq!(a.picked_count(), Some(2));
    press(&mut a, Btn::X);
    assert_eq!(said(&a).as_deref(), Some("Keep one shelf visible"));
    assert_eq!(a.picked_count(), Some(2), "the choice is kept");
    assert!(!Visibility::load(d.path()).has_hidden_games());
    press(&mut a, Btn::B);
    assert_eq!(a.shelf_stems(), ["Catrap"]);
}

/// What a linked console hid is on the shelf at once.
#[test]
fn what_a_sync_hides_or_shows_is_on_the_shelf_at_once() {
    let d = card();
    let file = d.path().join("Config/visibility.txt");
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    std::fs::write(&file, "game=gba/Apotris\n").unwrap();
    a.reload_synced();
    assert_eq!(a.shelf_stems(), ["Drill Dozer"]);
    std::fs::write(&file, "").unwrap();
    a.reload_synced();
    assert_eq!(a.shelf_stems(), ["Apotris", "Drill Dozer"]);
    // The shelf in front hidden: another one takes its place.
    std::fs::write(&file, "shelf=gba\n").unwrap();
    a.reload_synced();
    assert_ne!(a.shelf_platform_name(), Some("Game Boy Advance"));
}

/// The player hides a game before the shelf has read what a sync brought.
#[test]
fn a_game_hidden_before_the_shelf_reads_again_keeps_what_came() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    go_to(&mut a, "Game Boy Advance");
    open_visibility(&mut a);
    std::fs::write(d.path().join("Config/visibility.txt"), "shelf=gb\n").unwrap();
    press(&mut a, Btn::X);
    let now = Visibility::load(d.path());
    assert!(now.shelf_hidden("gb") && now.game_hidden(Platform::Gba, "Apotris"));
}
