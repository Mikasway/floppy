mod common;

use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use common::{app_booting_at, app_playing_in, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::audio::{ring_capacity, Ring, Sfx};
use slot::server::{Responder, ServerNet, ServerPaper, NO_WIFI, SERVER_FAILED};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Platform, Recent, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

fn lan() -> Option<Ipv4Addr> {
    Some(Ipv4Addr::LOCALHOST)
}

fn no_lan() -> Option<Ipv4Addr> {
    None
}

fn no_mdns(_: Ipv4Addr) -> Option<Responder> {
    None
}

fn net(ports: &[u16]) -> ServerNet {
    ServerNet {
        ip: lan,
        ports: ports.to_vec(),
        responder: no_mdns,
    }
}

fn free_port() -> u16 {
    TcpListener::bind(("0.0.0.0", 0))
        .and_then(|l| l.local_addr())
        .unwrap()
        .port()
}

fn answers(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// The port stops answering within 2 s. A child process slot starts on another test's thread can
/// hold the listening socket for a moment after the server let it go, until that child execs.
fn goes_quiet(port: u16) -> bool {
    let by = Instant::now() + Duration::from_secs(2);
    while answers(port) {
        if Instant::now() > by {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn on_shelf() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf));
    common::connect(&mut a);
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open(a: &mut App) {
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::Network.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..QuickRow::Server.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert!(matches!(
        a.phase(),
        Phase::QuickMenu {
            row: QuickRow::Server
        }
    ));
    press(a, Btn::A);
    assert!(a.server_open());
}

fn until(a: &mut App, mut done: impl FnMut(&mut App) -> bool) {
    let by = Instant::now() + Duration::from_secs(10);
    while !done(a) {
        assert!(Instant::now() < by, "timed out");
        let t = a.now();
        a.tick_ms(t + 16);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn paper(a: &mut App) -> ServerPaper {
    until(a, |a| a.server_paper().is_some());
    a.server_paper().unwrap().clone()
}

fn code_url(p: &ServerPaper) -> String {
    match p {
        ServerPaper::Code { url, .. } => url.clone(),
        ServerPaper::Plain(text) => panic!("plain paper: {text}"),
    }
}

#[test]
fn server_row_is_listed() {
    let (_d, a) = on_shelf();
    assert!(QuickRow::NETWORK.contains(&QuickRow::Server));
    assert!(!a.hidden_rows().contains(&QuickRow::Server));
}

#[test]
fn server_row_is_hidden_in_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = app_playing_in(d.path(), "Emerald");
    assert!(a.hidden_rows().contains(&QuickRow::Server));
    for page in [
        &QuickRow::PLAY[..],
        &QuickRow::MORE,
        &QuickRow::SETTINGS,
        &QuickRow::PLAY_SCREEN,
    ] {
        assert!(!page.contains(&QuickRow::Server));
    }
}

#[test]
fn opening_starts_the_server() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    let p = paper(&mut a);
    assert!(code_url(&p).starts_with(&format!("http://127.0.0.1:{port}/?pin=")));
    assert!(answers(port));
}

#[test]
fn nothing_listens_before_the_row_is_opened() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    a.apply(Action::QuickMenu);
    assert!(!a.server_open());
    assert!(goes_quiet(port));
}

#[test]
fn b_stops_the_server() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    paper(&mut a);
    assert!(answers(port));
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert!(goes_quiet(port));
    assert!(matches!(
        a.phase(),
        Phase::QuickMenu {
            row: QuickRow::Server
        }
    ));
}

#[test]
fn stop_rescans_the_shelf() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    std::fs::write(d.path().join("Games/GBA/Added.gba"), vec![0u8; 512]).unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert!(a.carts().any(|c| c.stem == "Added"));
    assert!(a.take_rescanned());
}

#[test]
fn stop_drops_a_removed_game_and_keeps_the_selection() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    a.apply(Action::ShelfRight);
    let picked = a.selected_stem().map(str::to_string);
    open(&mut a);
    paper(&mut a);
    let gone = if picked.as_deref() == Some("Emerald") {
        "Fusion"
    } else {
        "Emerald"
    };
    std::fs::remove_file(d.path().join(format!("Games/GBA/{gone}.gba"))).unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert!(a.carts().all(|c| c.stem != gone));
    assert_eq!(a.selected_stem().map(str::to_string), picked);
}

#[test]
fn close_reloads_what_the_server_edited() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    let mut disk = slot_store::read_slot_state(d.path());
    disk.favorites = vec![Recent {
        platform: Platform::Gba,
        stem: "Fusion".into(),
    }];
    write_slot_state(d.path(), &disk).unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    let after = slot_store::read_slot_state(d.path());
    assert_eq!(after.favorites.len(), 1);
    assert!(a.is_favorite(Platform::Gba, "Fusion"));
}

#[test]
fn after_the_reload_a_heart_taken_off_stays_off_though_the_boot_read_nothing() {
    let (d, a) = on_shelf();
    drop(a);
    // The boot finds a list it cannot read: a folder is in its place.
    let list = d.path().join("Config/favorites.txt");
    std::fs::create_dir(&list).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    common::connect(&mut a);
    std::fs::remove_dir(&list).unwrap();
    std::fs::write(&list, "gba/Emerald\ngba/Fusion\n").unwrap();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    for _ in 0..4 {
        if !matches!(a.phase(), Phase::Shelf) {
            press(&mut a, Btn::B);
        }
    }
    let stem = a.selected_stem().unwrap().to_string();
    assert!(a.is_favorite(Platform::Gba, &stem));
    a.apply(Action::Favorite);
    a.flush_state();
    let left = slot_store::read_slot_state(d.path()).favorites;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_ne!(left[0].stem, stem);
}

const TWO_GAMES: &str = "gba/Emerald\ngba/Fusion\n";

/// A shelf whose three lists were read whole at the boot.
fn on_shelf_with_lists() -> (TempDir, App) {
    let (d, a) = on_shelf();
    drop(a);
    for name in ["recents.txt", "favorites.txt", "finished.txt"] {
        std::fs::write(d.path().join("Config").join(name), TWO_GAMES).unwrap();
    }
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    common::connect(&mut a);
    (d, a)
}

/// What the app does while these lists cannot be read: a folder is in the place of each.
fn while_unreadable(d: &TempDir, names: &[&str], act: impl FnOnce()) {
    let config = d.path().join("Config");
    for name in names {
        std::fs::remove_file(config.join(name)).unwrap();
        std::fs::create_dir(config.join(name)).unwrap();
    }
    act();
    for name in names {
        std::fs::remove_dir(config.join(name)).unwrap();
        std::fs::write(config.join(name), TWO_GAMES).unwrap();
    }
}

fn on_card(d: &TempDir, name: &str) -> String {
    std::fs::read_to_string(d.path().join("Config").join(name)).unwrap()
}

fn go_to(a: &mut App, shelf: &str, by: Btn) {
    for _ in 0..8 {
        if a.shelf_platform_name() == Some(shelf) {
            return;
        }
        common::through(a, by);
    }
    panic!("never reached the {shelf} shelf");
}

#[test]
fn a_finished_game_taken_off_on_the_page_loses_its_check_too() {
    // With a new scan of the games at the end, and without one.
    for ip in [lan, no_lan] {
        let (d, mut a) = on_shelf_with_lists();
        a.set_server_net(ServerNet {
            ip,
            ..net(&[free_port()])
        });
        let games = a.shelf_platform_name().unwrap().to_string();
        assert_eq!(a.finished_on_shelf(), Some((2, 2)));
        open(&mut a);
        paper(&mut a);
        std::fs::write(d.path().join("Config/finished.txt"), "").unwrap();
        press(&mut a, Btn::B);
        until(&mut a, |a| !a.server_open());
        a.flush_state();
        assert_eq!(on_card(&d, "finished.txt"), "");
        for _ in 0..4 {
            if !matches!(a.phase(), Phase::Shelf) {
                press(&mut a, Btn::B);
            }
        }
        go_to(&mut a, &games, Btn::R1);
        assert_eq!(a.finished_on_shelf(), None);
    }
}

/// The page opened, `edit` done on the card, the page closed.
fn a_page(a: &mut App, edit: impl FnOnce()) {
    a.set_server_net(net(&[free_port()]));
    open(a);
    paper(a);
    edit();
    press(a, Btn::B);
    until(a, |a| !a.server_open());
    for _ in 0..4 {
        if !matches!(a.phase(), Phase::Shelf) {
            press(a, Btn::B);
        }
    }
}

#[test]
fn a_finished_game_renamed_on_the_page_is_still_finished() {
    let (d, mut a) = on_shelf_with_lists();
    let games = d.path().join("Games/GBA");
    let renamed = "gba/Emerald\ngba/Renamed\n";
    a_page(&mut a, || {
        std::fs::rename(games.join("Fusion.gba"), games.join("Renamed.gba")).unwrap();
        std::fs::write(d.path().join("Config/finished.txt"), renamed).unwrap();
    });
    assert_eq!(a.finished_on_shelf(), Some((2, 2)));
    assert_eq!(on_card(&d, "finished.txt"), renamed);
}

/// The game picked is marked or unmarked, in both lists, on a card that takes no write until
/// `again` is under way: a folder is in the place of the settings.
fn marked_while_refused(d: &TempDir, a: &mut App, again: impl FnOnce(&mut App, &dyn Fn())) {
    let state = d.path().join("Config/slot.state");
    let aside = d.path().join("Config/aside");
    std::fs::rename(&state, &aside).unwrap();
    std::fs::create_dir(&state).unwrap();
    a.apply(Action::Favorite);
    common::turn_finished(a);
    a.flush_state();
    again(a, &|| {
        std::fs::remove_dir(&state).unwrap();
        std::fs::rename(&aside, &state).unwrap();
    });
}

fn a_refused_mark_is_kept(again: fn(&mut App, &dyn Fn())) {
    // Put on, then taken off.
    for marked in [false, true] {
        let (d, mut a) = if marked { on_shelf_with_lists() } else { on_shelf() };
        let stem = a.selected_stem().unwrap().to_string();
        assert_eq!(a.is_favorite(Platform::Gba, &stem), marked);
        marked_while_refused(&d, &mut a, again);
        a.set_wifi_off(true);
        a.flush_state();
        let line = format!("gba/{stem}\n");
        let left = match marked {
            true => TWO_GAMES.replace(&line, ""),
            false => line,
        };
        assert_eq!(on_card(&d, "finished.txt"), left);
        assert_eq!(on_card(&d, "favorites.txt"), left);
        assert_eq!(a.is_favorite(Platform::Gba, &stem), !marked);
        assert_eq!(a.finished_on_shelf(), Some((1, 2)));
    }
}

#[test]
fn a_mark_the_card_refused_outlives_the_page() {
    a_refused_mark_is_kept(|a, room| a_page(a, room));
}

#[test]
fn a_mark_the_card_refused_outlives_a_sync() {
    a_refused_mark_is_kept(|a, room| {
        room();
        a.reload_synced();
    });
}

#[test]
fn a_mark_the_card_still_refuses_when_the_page_closes_waits() {
    let (d, mut a) = on_shelf_with_lists();
    let stem = a.selected_stem().unwrap().to_string();
    while_unreadable(&d, &["favorites.txt", "finished.txt"], || {
        a.apply(Action::Favorite);
        common::turn_finished(&mut a);
        a_page(&mut a, || {});
        assert_eq!(a.finished_on_shelf(), Some((1, 2)));
    });
    a.set_wifi_off(true);
    a.flush_state();
    let left = TWO_GAMES.replace(&format!("gba/{stem}\n"), "");
    assert_eq!(on_card(&d, "finished.txt"), left);
    assert_eq!(on_card(&d, "favorites.txt"), left);
}

/// When the card takes writes again, or all of them but one list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Room {
    BeforeThePage,
    AfterThePage,
    /// `finished.txt` cannot be read while the page works.
    ButFinished,
}

/// The picked game put in both lists (or taken off, `marked`) while the card takes no write, then
/// `requests` sent to the page, `{game}` standing for its file. What both lists say after.
fn refused_then_asked(
    marked: bool,
    requests: &[&str],
    synced: bool,
    when: Room,
) -> (App, String, String) {
    let (d, mut a) = if marked { on_shelf_with_lists() } else { on_shelf() };
    let stem = a.selected_stem().unwrap().to_string();
    marked_while_refused(&d, &mut a, |a, room| {
        a.set_server_net(net(&[free_port()]));
        open(a);
        paper(a);
        let mut page = || {
            for request in requests {
                let answer = ask(a, &request.replace("{game}", &format!("{stem}.gba")), &[]);
                assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
            }
        };
        match when {
            Room::BeforeThePage => {
                room();
                page();
            }
            Room::AfterThePage => {
                page();
                room();
            }
            Room::ButFinished => {
                room();
                while_unreadable(&d, &["finished.txt"], page);
            }
        }
        if synced {
            a.reload_synced();
        }
        press(a, Btn::B);
        until(a, |a| !a.server_open());
    });
    a.set_wifi_off(true);
    a.flush_state();
    // A list nothing was ever put in has no file.
    let [list, finished] = ["favorites.txt", "finished.txt"]
        .map(|n| std::fs::read_to_string(d.path().join("Config").join(n)).unwrap_or_default());
    assert_eq!(finished, list);
    (a, stem, list)
}

const PURGE: &str = "DELETE /api/games/GBA/0?purge=true&rom={game}";
const DELETE: &str = "DELETE /api/games/GBA/0?rom={game}";
const RENAME: &str = "POST /api/games/GBA/0/rename?name=Renamed.gba&rom={game}";
/// A name still first of its shelf, to ask for that game again.
const RENAME_FIRST: &str = "POST /api/games/GBA/0/rename?name=Aaa.gba&rom={game}";
const RENAME_AGAIN: &str = "POST /api/games/GBA/0/rename?name=Aab.gba&rom=Aaa.gba";
const PURGE_RENAMED: &str = "DELETE /api/games/GBA/0?purge=true&rom=Aaa.gba";

#[test]
fn a_refused_mark_goes_with_the_game_the_page_purges() {
    for synced in [false, true] {
        let (a, stem, list) = refused_then_asked(false, &[PURGE], synced, Room::BeforeThePage);
        assert_eq!(list, "", "synced: {synced}");
        assert!(!a.is_favorite(Platform::Gba, &stem));
    }
}

#[test]
fn a_refused_mark_follows_the_game_the_page_renames() {
    for synced in [false, true] {
        let (a, stem, list) = refused_then_asked(false, &[RENAME], synced, Room::BeforeThePage);
        assert_eq!(list, "gba/Renamed\n", "synced: {synced}");
        assert!(a.is_favorite(Platform::Gba, "Renamed") && !a.is_favorite(Platform::Gba, &stem));
    }
}

#[test]
fn a_mark_taken_off_stays_off_the_game_the_page_renames() {
    for synced in [false, true] {
        let (a, stem, list) = refused_then_asked(true, &[RENAME], synced, Room::BeforeThePage);
        assert_eq!(list, TWO_GAMES.replace(&format!("gba/{stem}\n"), ""), "synced: {synced}");
        assert!(!a.is_favorite(Platform::Gba, "Renamed"));
    }
}

#[test]
fn a_mark_taken_off_stays_off_though_the_card_refuses_the_rename_too() {
    for when in [Room::AfterThePage, Room::ButFinished] {
        for synced in [false, true] {
            let (a, stem, list) = refused_then_asked(true, &[RENAME], synced, when);
            let left = TWO_GAMES.replace(&format!("gba/{stem}\n"), "");
            assert_eq!(list, left, "{when:?}, synced: {synced}");
            assert!(!a.is_favorite(Platform::Gba, "Renamed"));
        }
    }
}

#[test]
fn a_mark_that_waits_follows_a_game_renamed_twice() {
    for when in [Room::BeforeThePage, Room::AfterThePage] {
        for marked in [false, true] {
            let asked = [RENAME_FIRST, RENAME_AGAIN];
            let (a, stem, list) = refused_then_asked(marked, &asked, false, when);
            let left = match marked {
                true => TWO_GAMES.replace(&format!("gba/{stem}\n"), ""),
                false => "gba/Aab\n".into(),
            };
            assert_eq!(list, left, "{when:?}, marked: {marked}");
            assert_eq!(a.is_favorite(Platform::Gba, "Aab"), !marked);
        }
    }
}

#[test]
fn a_mark_that_waits_goes_with_a_game_renamed_then_purged() {
    for when in [Room::BeforeThePage, Room::AfterThePage] {
        for marked in [false, true] {
            let asked = [RENAME_FIRST, PURGE_RENAMED];
            let (_, stem, list) = refused_then_asked(marked, &asked, false, when);
            let left = match marked {
                true => TWO_GAMES.replace(&format!("gba/{stem}\n"), ""),
                false => String::new(),
            };
            assert_eq!(list, left, "{when:?}, marked: {marked}");
        }
    }
}

#[test]
fn a_refused_mark_outlives_a_game_deleted_without_its_data() {
    let (_, stem, list) = refused_then_asked(false, &[DELETE], false, Room::BeforeThePage);
    assert_eq!(list, format!("gba/{stem}\n"), "as a mark the card took does");
}

#[test]
fn a_mark_that_waits_is_not_for_the_next_game_of_that_name() {
    const TAKE_ITS_NAME: &str = "POST /api/games/GBA/0/rename?name={game}&rom=Fusion.gba";
    for when in [Room::BeforeThePage, Room::AfterThePage] {
        // Put on the first game of that name: the second has none.
        let (_, _, list) = refused_then_asked(false, &[PURGE, TAKE_ITS_NAME], false, when);
        assert_eq!(list, "", "{when:?}");
    }
    // Taken off the first: the second keeps its own.
    for gone in [PURGE, DELETE] {
        let asked = [gone, TAKE_ITS_NAME];
        let (_, stem, list) = refused_then_asked(true, &asked, false, Room::BeforeThePage);
        assert_eq!(list, format!("gba/{stem}\n"), "{gone}");
    }
}

#[test]
fn a_mark_that_waits_stays_when_the_page_works_on_another_game() {
    let cases = [
        ("DELETE /api/games/GBA/1?purge=true&rom=Fusion.gba", ["gba/Emerald\n", ""]),
        ("POST /api/games/GBA/1/rename?name=Zeta.gba&rom=Fusion.gba", ["gba/Emerald\n", "gba/Zeta\n"]),
        // The page of the files moves no mark.
        ("DELETE /api/roms/GBA/{game}", ["gba/Emerald\n", "gba/Fusion\n"]),
    ];
    for (asked, left) in cases {
        for (marked, left) in [false, true].into_iter().zip(left) {
            let (_, _, list) = refused_then_asked(marked, &[asked], false, Room::BeforeThePage);
            assert_eq!(list, left, "{asked}, marked: {marked}");
        }
    }
}

/// The bag only joins its lists to the card's: what the player took off by hand stays off.
#[test]
fn a_mark_taken_off_that_waits_stays_off_after_a_bag_that_has_it() {
    let (d, mut a) = on_shelf_with_lists();
    assert_eq!(a.selected_stem(), Some("Emerald"));
    marked_while_refused(&d, &mut a, |a, room| {
        a.set_server_net(net(&[free_port()]));
        open(a);
        paper(a);
        room();
        let list = "gba/Emerald\ngba/Late\n";
        unpack_bag(a, &bag_of(&[("Config/finished.txt", list), ("Config/favorites.txt", list)]));
        press(a, Btn::B);
        until(a, |a| !a.server_open());
    });
    a.flush_state();
    assert_eq!(on_card(&d, "finished.txt"), "gba/Fusion\ngba/Late\n");
    assert_eq!(on_card(&d, "favorites.txt"), "gba/Fusion\ngba/Late\n");
}

/// The second game of the shelf, played then ejected.
fn play(a: &mut App, stem: &str) {
    let wait = |a: &mut App| (0..120).for_each(|_| a.update(1.0 / 60.0));
    a.set_snapshot(common::StubSnapshot::boxed());
    press(a, Btn::Right);
    assert_eq!(a.selected_stem(), Some(stem));
    a.apply(Action::Insert);
    a.on_core_ready();
    wait(a);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.apply(Action::Eject);
    wait(a);
    assert!(matches!(a.phase(), Phase::Shelf));
    a.finish_writes();
    // A game turns the Wi-Fi off.
    common::connect(a);
}

/// Fusion played on a card that takes no settings, so no list after them, until the page is open,
/// or closed (`late`): the recents once the page did `asked`.
fn played_while_refused(asked: Option<&str>, late: bool) -> String {
    let (d, mut a) = on_shelf_with_lists();
    a.set_server_net(net(&[free_port()]));
    let state = d.path().join("Config/slot.state");
    let aside = d.path().join("Config/aside");
    let room = || {
        std::fs::remove_dir(&state).unwrap();
        std::fs::rename(&aside, &state).unwrap();
    };
    a.flush_state();
    std::fs::rename(&state, &aside).unwrap();
    std::fs::create_dir(&state).unwrap();
    play(&mut a, "Fusion");
    open(&mut a);
    paper(&mut a);
    assert_eq!(on_card(&d, "recents.txt"), TWO_GAMES, "the card took the game played");
    if !late {
        room();
    }
    if let Some(line) = asked {
        let answer = ask(&mut a, line, &[]);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    if late {
        room();
    }
    a.set_wifi_off(true);
    a.flush_state();
    on_card(&d, "recents.txt")
}

#[test]
fn a_game_played_that_the_card_refused_heads_the_recents_after_the_page() {
    let cases = [
        (None, "gba/Fusion\ngba/Emerald\n"),
        (Some("DELETE /api/games/GBA/1?rom=Fusion.gba"), "gba/Fusion\ngba/Emerald\n"),
        (Some("DELETE /api/games/GBA/1?purge=true&rom=Fusion.gba"), "gba/Emerald\n"),
        (Some("POST /api/games/GBA/1/rename?name=Zeta.gba&rom=Fusion.gba"), "gba/Zeta\ngba/Emerald\n"),
        (Some("DELETE /api/games/GBA/0?purge=true&rom=Emerald.gba"), "gba/Fusion\n"),
    ];
    let got = cases.map(|(asked, _)| [false, true].map(|late| played_while_refused(asked, late)));
    assert_eq!(got, cases.map(|(_, left)| [left; 2].map(String::from)));
}

/// A folder is in the place of the recents until the page is closed.
#[test]
fn a_game_played_that_the_card_still_refuses_when_the_page_closes_waits() {
    let (d, mut a) = on_shelf_with_lists();
    while_unreadable(&d, &["recents.txt"], || {
        play(&mut a, "Fusion");
        a_page(&mut a, || {});
    });
    assert_eq!(on_card(&d, "recents.txt"), TWO_GAMES);
    a.set_wifi_off(true);
    a.flush_state();
    assert_eq!(on_card(&d, "recents.txt"), "gba/Fusion\ngba/Emerald\n");
}

/// The lists the card took: as the page leaves them, and still so once it is closed.
#[test]
fn a_game_renamed_or_purged_by_the_page_is_so_in_the_three_lists() {
    let cases = [
        ("POST /api/games/GBA/0/rename?name=Zeta.gba&rom=Emerald.gba", "gba/Zeta\ngba/Fusion\n"),
        ("DELETE /api/games/GBA/0?purge=true&rom=Emerald.gba", "gba/Fusion\n"),
    ];
    for (line, left) in cases {
        let (d, mut a) = on_shelf_with_lists();
        a.set_server_net(net(&[free_port()]));
        open(&mut a);
        let answer = ask(&mut a, line, &[]);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        press(&mut a, Btn::B);
        until(&mut a, |a| !a.server_open());
        a.set_wifi_off(true);
        a.flush_state();
        for name in ["recents.txt", "favorites.txt", "finished.txt"] {
            assert_eq!(on_card(&d, name), left, "{name}: {line}");
        }
    }
}

/// Both lists unreadable at the boot, then whole again, the picked game put in both: what the
/// card has then.
fn marked_after_a_short_boot() -> (TempDir, App, String) {
    let (d, a) = on_shelf();
    drop(a);
    let names = ["favorites.txt", "finished.txt"].map(|n| d.path().join("Config").join(n));
    names.iter().for_each(|list| std::fs::create_dir(list).unwrap());
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    common::connect(&mut a);
    for list in &names {
        std::fs::remove_dir(list).unwrap();
        std::fs::write(list, "gb/Tetris\n").unwrap();
    }
    let stem = a.selected_stem().unwrap().to_string();
    a.apply(Action::Favorite);
    common::turn_finished(&mut a);
    a.flush_state();
    for list in ["favorites.txt", "finished.txt"] {
        assert!(on_card(&d, list).contains(&stem), "{list} was not written");
    }
    (d, a, stem)
}

type Way = fn(&mut App, &dyn Fn());

#[test]
fn a_mark_taken_off_elsewhere_stays_off_though_the_boot_read_nothing() {
    let sync = |d: &TempDir| {
        for list in ["favorites.txt", "finished.txt"] {
            std::fs::write(d.path().join("Config").join(list), "gb/Tetris\n").unwrap();
        }
    };
    let ways: [Way; 2] = [
        |a, edit| {
            edit();
            a.reload_synced();
        },
        |a, edit| a_page(a, edit),
    ];
    for way in ways {
        let (d, mut a, stem) = marked_after_a_short_boot();
        way(&mut a, &|| sync(&d));
        a.set_wifi_off(true);
        a.flush_state();
        assert_eq!(on_card(&d, "favorites.txt"), "gb/Tetris\n");
        assert_eq!(on_card(&d, "finished.txt"), "gb/Tetris\n");
        assert!(!a.is_favorite(Platform::Gba, &stem));
    }
}

#[test]
fn a_reload_that_fails_after_the_server_empties_no_list() {
    let (d, mut a) = on_shelf_with_lists();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    while_unreadable(&d, &["recents.txt", "favorites.txt", "finished.txt"], || {
        press(&mut a, Btn::B);
        until(&mut a, |a| !a.server_open());
    });
    a.set_wifi_off(true);
    a.flush_state();
    assert!(slot_store::read_slot_state(d.path()).wifi_off, "nothing was written");
    assert_eq!(on_card(&d, "recents.txt"), TWO_GAMES);
    assert_eq!(on_card(&d, "favorites.txt"), TWO_GAMES);
    assert_eq!(on_card(&d, "finished.txt"), TWO_GAMES);
}

#[test]
fn a_reload_that_fails_after_a_sync_empties_no_list() {
    let (d, mut a) = on_shelf_with_lists();
    while_unreadable(&d, &["finished.txt"], || a.reload_synced());
    a.set_wifi_off(true);
    a.flush_state();
    assert!(slot_store::read_slot_state(d.path()).wifi_off, "nothing was written");
    assert_eq!(on_card(&d, "finished.txt"), TWO_GAMES);
}

// ------------------------------------- what the player set for one game, after the page

const RENAME_EMERALD: (&str, &str) = ("POST /api/games/GBA/0/rename?name=Zeta.gba&rom=Emerald.gba", "");
const MOVE: (&str, &str) = ("PATCH /api/roms/GBA/Emerald.gba", "{\"to\":\"GBA/Zeta.gba\"}");
const PURGE_EMERALD: (&str, &str) = ("DELETE /api/games/GBA/0?purge=true&rom=Emerald.gba", "");

/// Whether the game wears what was set for Emerald, as the app or its next launch sees it.
type Wears = fn(&TempDir, &mut App, &str) -> bool;

/// One setting of Emerald's: its file, what is in it, and how it shows.
type Setting = (&'static str, &'static str, Wears);

const HIDDEN: Setting = ("visibility.txt", "game=gba/Emerald\n", |_, a, stem| {
    a.carts().all(|c| c.stem != stem)
});
const FILTER: Setting = ("game_screen.json", r#"{"GBA":{"Emerald":["dot",""]}}"#, |_, a, stem| {
    let own = filter_on(a, stem);
    own != filter_on(a, "Fusion")
});
const PROFILE: Setting = ("picture_profiles.json", r#"{"GBA":{"Emerald":"evening"}}"#, |_, a, stem| {
    filter_on(a, stem);
    a.quick_value(QuickRow::GameProfile) == Some(slot_ui::QuickValue::ProfileEvening)
});
const CORE: Setting = ("selected_core.txt", "GBA/Emerald = gpsp\n", |d, _, stem| {
    let mgba = slot_store::Core::Mgba;
    slot_store::core_for_platform(d.path(), stem, Platform::Gba, mgba) == slot_store::Core::Gpsp
});
const STRETCHED: Setting = ("video_mode.txt", "Emerald = stretch\n", |d, _, stem| {
    slot::video_mode::video_mode_for(d.path(), stem) == slot::video_mode::VideoMode::Stretch
});

/// The filter the menu shows for that game, picked on the shelf.
fn filter_on(a: &mut App, stem: &str) -> Option<slot_ui::QuickValue> {
    for _ in 0..4 {
        if !matches!(a.phase(), Phase::Shelf) {
            press(a, Btn::B);
        }
    }
    for _ in 0..4 {
        if a.selected_stem() == Some(stem) {
            return a.quick_value(QuickRow::GameFilter);
        }
        press(a, Btn::Right);
    }
    panic!("{stem} is not on the shelf");
}

fn boot(d: &TempDir) -> App {
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    common::connect(&mut a);
    a
}

/// Emerald has that setting, the page does `line`: whether `stem` wears it once the page is
/// closed, then after a new boot, and what is left in the file.
fn worn_after(
    (file, text, wears): Setting,
    (line, body): (&str, &str),
    stem: &str,
) -> (bool, bool, String) {
    let (d, a) = on_shelf();
    drop(a);
    std::fs::write(d.path().join("Config").join(file), text).unwrap();
    let mut a = boot(&d);
    assert!(wears(&d, &mut a, "Emerald"), "the setting is not on before the page opens");
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let answer = ask(&mut a, line, body.as_bytes());
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let rom = d.path().join("Games/GBA").join(format!("{stem}.gba"));
    if !rom.exists() {
        // Another game, sent under the name of the one that was deleted.
        std::fs::write(rom, vec![0u8; 0x100]).unwrap();
    }
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    let closed = wears(&d, &mut a, stem);
    drop(a);
    let booted = wears(&d, &mut boot(&d), stem);
    let left = on_card(&d, file);
    std::fs::remove_file(d.path().join("Config").join(file)).unwrap();
    assert!(!wears(&d, &mut boot(&d), stem), "{stem} wears it with no line in {file}");
    (closed, booted, left)
}

fn follows(setting: Setting, change: (&str, &str), expected: &str) {
    let (closed, booted, left) = worn_after(setting, change, "Zeta");
    assert!(closed && booted, "{expected} (closed {closed}, booted {booted}, card {left:?})");
}

fn goes_away(setting: Setting, expected: &str) {
    let (closed, booted, left) = worn_after(setting, PURGE_EMERALD, "Emerald");
    let clean = !closed && !booted && !left.contains("Emerald");
    assert!(clean, "{expected} (closed {closed}, booted {booted}, card {left:?})");
}

#[test]
fn renamed_a_hidden_game_stays_hidden_from_a_child() {
    let (d, a) = on_shelf();
    drop(a);
    let mut state = slot_store::read_slot_state(d.path());
    state.kid_mode = slot_store::KidMode::Shelves;
    write_slot_state(d.path(), &state).unwrap();
    std::fs::write(d.path().join("Config/visibility.txt"), HIDDEN.1).unwrap();
    let mut a = boot(&d);
    assert!(a.kid_locked());
    assert!(a.carts().all(|c| c.stem != "Emerald"));
    a.unlock_kid_mode();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let answer = ask(&mut a, RENAME_EMERALD.0, &[]);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    drop(a);
    let a = boot(&d);
    assert!(a.kid_locked());
    let seen: Vec<&str> = a.carts().map(|c| c.stem.as_str()).collect();
    assert!(!seen.contains(&"Zeta"), "a hidden game renamed stays hidden in kid mode: {seen:?}");
}

#[test]
fn renamed_a_hidden_game_stays_hidden() {
    follows(HIDDEN, RENAME_EMERALD, "a hidden game renamed by the page stays hidden");
}

#[test]
fn renamed_a_game_keeps_its_filter() {
    follows(FILTER, RENAME_EMERALD, "a game renamed by the page keeps its own filter");
    follows(PROFILE, RENAME_EMERALD, "a game renamed by the page keeps its own profile");
}

#[test]
fn renamed_a_game_keeps_its_core() {
    follows(CORE, RENAME_EMERALD, "a game renamed by the page keeps the core picked for it");
}

#[test]
fn renamed_a_game_keeps_its_picture() {
    follows(STRETCHED, RENAME_EMERALD, "a game renamed by the page keeps its stretched picture");
}

#[test]
fn moved_a_hidden_game_stays_hidden() {
    follows(HIDDEN, MOVE, "a hidden game renamed among the files stays hidden");
}

#[test]
fn moved_a_game_keeps_its_filter() {
    follows(FILTER, MOVE, "a game renamed among the files keeps its own filter");
}

#[test]
fn moved_a_game_keeps_its_core() {
    follows(CORE, MOVE, "a game renamed among the files keeps the core picked for it");
}

#[test]
fn moved_a_game_keeps_its_picture() {
    follows(STRETCHED, MOVE, "a game renamed among the files keeps its stretched picture");
}

#[test]
fn purged_a_hidden_game_does_not_hide_the_next_of_its_name() {
    goes_away(HIDDEN, "a new game shows, though a deleted one of that name was hidden");
}

#[test]
fn purged_a_game_leaves_no_filter_to_the_next_of_its_name() {
    goes_away(FILTER, "a new game does not take the filter of a deleted one of that name");
    goes_away(PROFILE, "a new game does not take the profile of a deleted one of that name");
}

#[test]
fn purged_a_game_leaves_no_core_to_the_next_of_its_name() {
    goes_away(CORE, "a new game does not take the core of a deleted one of that name");
}

#[test]
fn purged_a_game_leaves_no_picture_to_the_next_of_its_name() {
    goes_away(STRETCHED, "a new game does not take the picture of a deleted one of that name");
}

/// While the page is open, the file is damaged: what memory holds of it stays.
fn outlives_a_damaged_file((file, text, wears): Setting) {
    let (d, a) = on_shelf();
    drop(a);
    let path = d.path().join("Config").join(file);
    std::fs::write(&path, text).unwrap();
    let mut a = boot(&d);
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    std::fs::write(&path, b"{\xff").unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert!(wears(&d, &mut a, "Emerald"), "{file} does not read: what was set is forgotten");
}

#[test]
fn hidden_games_outlive_a_damaged_file() {
    outlives_a_damaged_file(HIDDEN);
}

#[test]
fn filters_outlive_a_damaged_file() {
    outlives_a_damaged_file(FILTER);
}

#[test]
fn nothing_overwrites_the_servers_edits_during_a_session() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    let mut disk = slot_store::read_slot_state(d.path());
    disk.favorites = vec![Recent {
        platform: Platform::Gba,
        stem: "Fusion".into(),
    }];
    write_slot_state(d.path(), &disk).unwrap();
    a.set_wifi_off(true);
    a.flush_state();
    assert_eq!(slot_store::read_slot_state(d.path()).favorites.len(), 1);
}

#[test]
fn screen_blocks_game_launch() {
    let (_d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    for action in [
        Action::Insert,
        Action::Eject,
        Action::QuickMenu,
        Action::GbaDown(Btn::A),
        Action::GbaDown(Btn::Start),
        Action::SelectTap,
    ] {
        a.apply(action);
        assert!(a.server_open());
        assert!(matches!(
            a.phase(),
            Phase::QuickMenu {
                row: QuickRow::Server
            }
        ));
    }
}

#[test]
fn no_wifi_prints_a_plain_message() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(ServerNet {
        ip: no_lan,
        ..net(&[port])
    });
    open(&mut a);
    assert_eq!(paper(&mut a), ServerPaper::Plain(NO_WIFI));
    assert_eq!(NO_WIFI, "NO WI-FI");
    assert!(goes_quiet(port));
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
}

#[test]
fn falls_back_to_2003_when_80_is_taken() {
    let (_d, mut a) = on_shelf();
    let held = TcpListener::bind(("0.0.0.0", 0)).unwrap();
    let first = held.local_addr().unwrap().port();
    a.set_server_net(net(&[first, 2003]));
    open(&mut a);
    let p = paper(&mut a);
    assert!(code_url(&p).starts_with("http://127.0.0.1:2003/?pin="));
    let ServerPaper::Code { ip, .. } = &p else {
        panic!("plain paper");
    };
    assert_eq!(ip, "127.0.0.1:2003");
    assert!(answers(2003));
}

#[test]
fn both_ports_taken_prints_a_plain_message() {
    let (_d, mut a) = on_shelf();
    let one = TcpListener::bind(("0.0.0.0", 0)).unwrap();
    let two = TcpListener::bind(("0.0.0.0", 0)).unwrap();
    a.set_server_net(net(&[
        one.local_addr().unwrap().port(),
        two.local_addr().unwrap().port(),
    ]));
    open(&mut a);
    assert_eq!(paper(&mut a), ServerPaper::Plain(SERVER_FAILED));
    assert_eq!(SERVER_FAILED, "GAMEBIT FAILED");
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
}

#[test]
fn responder_failure_omits_host() {
    let (_d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let ServerPaper::Code { host, .. } = paper(&mut a) else {
        panic!("plain paper");
    };
    assert_eq!(host, None);
}

#[test]
fn a_started_responder_prints_the_host() {
    let Some(probe) = Responder::start(Ipv4Addr::LOCALHOST) else {
        return;
    };
    probe.stop();
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(ServerNet {
        responder: Responder::start,
        ..net(&[port])
    });
    open(&mut a);
    let ServerPaper::Code { host, .. } = paper(&mut a) else {
        panic!("plain paper");
    };
    assert!(host.is_some_and(|h| h.ends_with(&format!(".LOCAL:{port}"))));
}

#[test]
fn a_failed_drawing_stops_and_says_so_and_b_returns() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    paper(&mut a);
    a.server_art_failed();
    until(&mut a, |a| !a.server_open());
    assert!(goes_quiet(port));
    assert!(a.update_shown());
    let (title, _) = a.update_text().unwrap();
    assert_eq!(title, "Gamebit failed");
    press(&mut a, Btn::B);
    let t = a.now();
    a.tick_ms(t + 2000);
    assert!(!a.update_shown());
}

#[test]
fn closing_the_lid_stops_the_server() {
    let (_d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    paper(&mut a);
    a.apply(Action::LidClose);
    until(&mut a, |a| !a.server_open());
    assert!(goes_quiet(port));
}

fn power_goes_down_after_the_server(mut a: App, d: TempDir, port: u16) {
    let mut disk = slot_store::read_slot_state(d.path());
    disk.favorites = vec![Recent {
        platform: Platform::Gba,
        stem: "Fusion".into(),
    }];
    write_slot_state(d.path(), &disk).unwrap();
    until(&mut a, |a| a.ready_to_power_off());
    assert!(!a.server_open());
    assert!(goes_quiet(port));
    a.flush_state();
    assert_eq!(slot_store::read_slot_state(d.path()).favorites.len(), 1);
    assert!(a.is_favorite(Platform::Gba, "Fusion"));
}

#[test]
fn holding_power_stops_the_server_before_powering_off() {
    let (d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    paper(&mut a);
    a.apply(Action::PowerHold);
    power_goes_down_after_the_server(a, d, port);
}

#[test]
fn powering_off_in_a_session_remembers_the_shelf() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    a.apply(Action::ShelfRight);
    let picked = a.selected_stem().map(str::to_string);
    open(&mut a);
    paper(&mut a);
    a.apply(Action::PowerHold);
    until(&mut a, |a| a.ready_to_power_off());
    a.flush_state();
    let cart = slot_store::read_slot_state(d.path()).shelf_cart;
    assert_eq!(cart.map(|c| c.stem), picked);
}

#[test]
fn a_critical_battery_stops_the_server_before_powering_off() {
    let (d, mut a) = on_shelf();
    let port = free_port();
    a.set_server_net(net(&[port]));
    open(&mut a);
    paper(&mut a);
    a.on_battery(slot_power::Battery {
        percent: 1,
        charge: slot_power::Charge::Discharging,
    });
    power_goes_down_after_the_server(a, d, port);
}

#[test]
fn a_plain_session_keeps_a_brightness_change() {
    let (d, mut a) = on_shelf();
    a.set_server_net(ServerNet {
        ip: no_lan,
        ..net(&[free_port()])
    });
    let before = slot_store::read_slot_state(d.path()).brightness;
    open(&mut a);
    paper(&mut a);
    a.apply(Action::BrightnessDown);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    assert_ne!(slot_store::read_slot_state(d.path()).brightness, before);
}

#[test]
fn the_screen_takes_only_volume_mute_and_brightness() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    a.apply(Action::BlueLightUp);
    a.apply(Action::ShaderNext);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    let after = slot_store::read_slot_state(d.path());
    let base = SlotState::default();
    assert_eq!(after.blue_light, base.blue_light);
}

// ------------------------------------------------------------------- the moving bag

/// A bag made by hand, as the page would send one.
fn bag_of(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in [("floppy-bag.json", "{\"format\":1}")].iter().chain(files) {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Sends the bag to the server the app opened, and has it unpacked.
fn unpack_bag(a: &mut App, bag: &[u8]) {
    let seen = ask(a, "POST /api/bag", bag);
    assert!(seen.starts_with("HTTP/1.1 200"), "{seen}");
    let (_, id) = seen.split_once("\"id\":\"").unwrap();
    let id = id.split('"').next().unwrap();
    let answer = ask(a, &format!("POST /api/bag?apply={id}"), &[]);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

/// What the server the app opened answers.
fn ask(a: &mut App, line: &str, body: &[u8]) -> String {
    use std::io::{Read, Write};
    let ServerPaper::Code { pin, ip, .. } = paper(a) else {
        panic!("no server");
    };
    // `slot:` in base64, then the PIN.
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut auth = String::new();
    for three in format!("slot:{pin}").as_bytes().chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b));
        assert_eq!(three.len(), 3);
        auth.extend((0..4).rev().map(|i| DIGITS[(n >> (6 * i) & 63) as usize] as char));
    }
    let port = ip.rsplit_once(':').map_or("80", |(_, port)| port);
    let mut s = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    let head = format!(
        "{line} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {auth}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    s.write_all(&[head.as_bytes(), body].concat()).unwrap();
    let mut answer = Vec::new();
    s.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

/// The text of `slot.state` once `change` was made to the card's own.
fn state_with(d: &TempDir, change: impl FnOnce(&mut SlotState)) -> String {
    let there = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(there.path().join("Config")).unwrap();
    let mut state = slot_store::read_slot_state(d.path());
    change(&mut state);
    write_slot_state(there.path(), &state).unwrap();
    std::fs::read_to_string(there.path().join("Config/slot.state")).unwrap()
}

#[test]
fn a_bag_unpacked_by_the_page_outlives_its_closing() {
    let (d, mut a) = on_shelf();
    let state = state_with(&d, |s| {
        s.volume = 12;
        s.wallpaper = slot_store::WallpaperPick::File("Gone.png".into());
        s.overlay_gba = Some("Gone".into());
        s.nickname = "Theirs".into();
    });
    let bag = [
        ("Config/slot.state", state.as_str()),
        ("Config/favorites.txt", "gba/Fusion\n"),
        ("Config/finished.txt", "gba/Emerald\n"),
        ("Config/recents.txt", "gba/Fusion\n"),
        ("Config/visibility.txt", "shelf=recents\n"),
        ("Config/controls.txt", "turbo_a=none\n"),
        ("Config/shortcuts.txt", "fast_forward=none\n"),
        ("Config/carousel.txt", "favorite=none\n"),
        ("Config/selected_core.txt", "Emerald = gpsp\n"),
        ("Config/video_mode.txt", "Emerald = stretch\n"),
        ("Config/cart_shell.txt", "Not On This Card = rounded 3366aa clear\n"),
        ("Config/game_screen.json", "{\"GBA\":{\"Emerald\":[\"grid\",\"fill\"]}}"),
        ("Config/game_controls.json", r#"{"GBA":{"Emerald":{"a":"x","rumble":"off"}}}"#),
        ("Config/picture_profiles.json", "{\"GBA\":{\"Emerald\":\"evening\"}}"),
        ("Config/guides.txt", "GBA/Emerald.txt = 1 2 3 1\n"),
        ("Labels/cart_shell.txt", "Not On This Card = rounded 3366aa clear\n"),
    ];
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    unpack_bag(&mut a, &bag_of(&bag));
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    for (name, body) in &bag[1..] {
        let there = std::fs::read_to_string(d.path().join(name)).unwrap();
        assert_eq!(there, *body, "{name}");
    }
    let now = slot_store::read_slot_state(d.path());
    assert_eq!((now.volume, now.nickname.as_str()), (12, ""));
    assert!(now.clock_set);
    assert!(a.is_favorite(Platform::Gba, "Fusion"));
    // The letters and the language only change with a new start.
    assert!(a.relaunching());
    // The pictures it names did not come along.
    assert_eq!(a.resolved_wallpaper(), slot_store::WallpaperPick::None);
    assert!(a.resolved_overlay(Platform::Gba).is_none());
    // A shell for a game that is not there touches no other.
    assert_eq!(a.carts().filter(|c| c.shell.is_some()).count(), 0);
}

#[test]
fn a_bag_of_saves_and_lists_starts_nothing_again() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let bag = bag_of(&[("Saves/GBA/Emerald.sav", "new"), ("Config/finished.txt", "gba/Emerald\n")]);
    unpack_bag(&mut a, &bag);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    assert!(!a.relaunching());
    assert_eq!(on_card(&d, "finished.txt"), "gba/Emerald\n");
    assert!(!d.path().join("Cache/bag/applied").exists());
}

/// The status that came is the game's once the page closes, without a new start.
#[test]
fn the_statuses_of_a_bag_are_on_their_games_once_the_page_closes() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    unpack_bag(&mut a, &bag_of(&[("Config/status.txt", "playing gba/Emerald\n")]));
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    assert!(!a.relaunching());
    let playing = slot::status_list::Mark::Status(slot_store::GameStatus::Playing);
    assert_eq!(a.mark_of(Platform::Gba, "Emerald"), playing);
    assert_eq!(on_card(&d, "status.txt"), "playing gba/Emerald\n");
    assert!(!d.path().join("Config/series.txt").exists());
}

#[test]
fn a_bag_does_not_hold_back_the_power_nor_the_sleep() {
    for end in [Action::PowerHold, Action::LidClose] {
        let (d, mut a) = on_shelf();
        let state = state_with(&d, |s| s.volume = 12);
        a.set_server_net(net(&[free_port()]));
        open(&mut a);
        unpack_bag(&mut a, &bag_of(&[("Config/slot.state", state.as_str())]));
        a.apply(end);
        until(&mut a, |a| !a.server_open());
        a.flush_state();
        assert!(!a.relaunching());
        assert_eq!(slot_store::read_slot_state(d.path()).volume, 12);
    }
}

/// Closes the lid on a page that just unpacked other settings.
fn asleep_after_a_bag(a: &mut App, d: &TempDir) {
    let state = state_with(d, |s| s.volume = 12);
    a.set_server_net(net(&[free_port()]));
    open(a);
    unpack_bag(a, &bag_of(&[("Config/slot.state", state.as_str())]));
    a.apply(Action::LidClose);
    until(a, |a| !a.server_open());
    assert!(!a.relaunching());
}

#[test]
fn a_bag_unpacked_before_a_sleep_starts_floppy_again_at_the_wake() {
    let (d, mut a) = on_shelf();
    asleep_after_a_bag(&mut a, &d);
    let t = a.now();
    a.tick_ms(t + 1000);
    assert!(!a.relaunching(), "while asleep");
    a.apply(Action::LidOpen);
    assert!(matches!(a.phase(), Phase::Shelf));
    let t = a.now();
    a.tick_ms(t + 16);
    assert!(a.relaunching());
}

#[test]
fn a_new_start_for_a_bag_waits_for_the_player_to_be_done_on_the_shelf() {
    let (d, mut a) = on_shelf();
    asleep_after_a_bag(&mut a, &d);
    a.apply(Action::LidOpen);
    a.apply(Action::SelectHold);
    assert!(a.edit().is_some());
    let t = a.now();
    a.tick_ms(t + 16);
    assert!(!a.relaunching(), "with games being selected");
    press(&mut a, Btn::B);
    until(&mut a, |a| a.relaunching());
}

#[test]
fn a_console_turned_off_in_its_sleep_does_not_start_again_for_a_bag() {
    let (d, mut a) = on_shelf();
    asleep_after_a_bag(&mut a, &d);
    a.apply(Action::PowerHold);
    until(&mut a, |a| a.ready_to_power_off());
    assert!(!a.relaunching());
}

/// A game with something to save.
struct Unsaved;

impl slot::persist::Snapshot for Unsaved {
    fn state(&self) -> Option<Vec<u8>> {
        None
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(vec![7; 32])
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
}

#[test]
fn a_save_the_card_refuses_holds_back_the_new_start_a_bag_asks_for() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = common::app_playing_with(d.path(), "Emerald", Box::new(Unsaved));
    let saves = d.path().join("Saves");
    std::fs::remove_dir_all(&saves).unwrap();
    std::fs::write(&saves, b"").unwrap();
    a.apply(Action::Eject);
    until(&mut a, |a| {
        a.update(1.0 / 60.0);
        matches!(a.phase(), Phase::Shelf)
    });
    a.settle_saves();
    assert!(a.failing_save().is_some());
    common::connect(&mut a);
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    // Another game was played since: none is seated any more.
    let mut there = slot_store::read_slot_state(d.path());
    (there.cart, there.cart_platform) = (None, None);
    write_slot_state(d.path(), &there).unwrap();
    let state = state_with(&d, |s| s.volume = 12);
    let bag = bag_of(&[("Config/slot.state", state.as_str())]);
    // The one in memory would be missing from a bag, and would be written over one that comes.
    let asked = [("GET /api/bag", &[][..]), ("POST /api/bag", &bag), ("POST /api/bag?apply", &[])];
    for (line, body) in asked {
        let answer = ask(&mut a, line, body);
        assert!(answer.starts_with("HTTP/1.1 409"), "{line}: {answer}");
        assert!(answer.contains("\"save_waiting\""), "{line}: {answer}");
    }
    // As a bag unpacked all the same would leave the card.
    std::fs::write(d.path().join("Config/slot.state"), &state).unwrap();
    std::fs::create_dir_all(d.path().join("Cache/bag")).unwrap();
    std::fs::write(d.path().join("Cache/bag/applied"), "Config/slot.state").unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    for _ in 0..4 {
        press(&mut a, Btn::B);
    }
    until(&mut a, |a| matches!(a.phase(), Phase::Shelf));
    assert!(!a.relaunching(), "with a save only in memory");
    std::fs::remove_file(&saves).unwrap();
    until(&mut a, |a| a.relaunching());
    assert!(a.failing_save().is_none());
}

#[test]
fn a_bag_is_made_once_the_card_took_the_save_it_refused() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = common::app_playing_with(d.path(), "Emerald", Box::new(Unsaved));
    let saves = d.path().join("Saves");
    std::fs::remove_dir_all(&saves).unwrap();
    std::fs::write(&saves, b"").unwrap();
    a.apply(Action::Eject);
    until(&mut a, |a| {
        a.update(1.0 / 60.0);
        matches!(a.phase(), Phase::Shelf)
    });
    a.settle_saves();
    assert!(a.failing_save().is_some());
    common::connect(&mut a);
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    // The shelf left no game in the slot, though its save is still to be written.
    assert_eq!(slot_store::read_slot_state(d.path()).cart, None);
    let answer = ask(&mut a, "GET /api/bag", b"");
    assert!(answer.contains("\"save_waiting\""), "{answer}");
    std::fs::remove_file(&saves).unwrap();
    until(&mut a, |a| {
        a.update(1.0 / 60.0);
        a.held_saves().is_empty()
    });
    let t = a.now();
    a.tick_ms(t + 16);
    let answer = ask(&mut a, "GET /api/bag", b"");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    // Nor is the game back in the slot once the page closes.
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    assert_eq!(slot_store::read_slot_state(d.path()).cart, None);
}

/// A bag would leave without it, and it would land over what one brings.
#[test]
fn a_quick_state_the_card_refuses_holds_the_bag_back() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    let states = d.path().join("States/GBA/mgba/Emerald");
    let _ = std::fs::remove_dir_all(&states);
    std::fs::create_dir_all(states.parent().unwrap()).unwrap();
    std::fs::write(&states, b"").unwrap();
    a.apply(Action::SaveState);
    assert!(!a.held_states().is_empty(), "setup");
    a.apply(Action::Eject);
    until(&mut a, |a| {
        a.update(1.0 / 60.0);
        matches!(a.phase(), Phase::Shelf)
    });
    // Its resume state was refused too, for the same reason: it has a shelter, and may go.
    a.settle_saves();
    std::fs::remove_file(&states).unwrap();
    a.held_saves().retry(a.card_writes());
    assert!(a.held_saves().is_empty() && !a.held_states().is_empty(), "setup");
    std::fs::rename(&states, d.path().join("aside")).unwrap();
    std::fs::write(&states, b"").unwrap();
    common::connect(&mut a);
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let answer = ask(&mut a, "GET /api/bag", b"");
    assert!(answer.contains("\"save_waiting\""), "{answer}");
    std::fs::remove_file(&states).unwrap();
    std::fs::rename(d.path().join("aside"), &states).unwrap();
    until(&mut a, |a| {
        a.update(1.0 / 60.0);
        a.held_states().is_empty()
    });
    let t = a.now();
    a.tick_ms(t + 16);
    let answer = ask(&mut a, "GET /api/bag", b"");
    assert!(!answer.contains("\"save_waiting\""), "{answer}");
}

fn solid_png(path: &std::path::Path, w: u32, h: u32, rgb: [u8; 3]) {
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(&rgb.repeat((w * h) as usize))
        .unwrap();
}

#[test]
fn stop_hands_new_and_replaced_labels_to_the_rebuild() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    paper(&mut a);
    let dir = d.path().join("Labels/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    solid_png(&dir.join("Emerald.png"), 64, 32, [200, 20, 20]);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    let cart = a.carts().find(|c| c.stem == "Emerald").unwrap();
    assert!(cart.label.is_some());
    assert!(!slot::label_cache::fresh(d.path(), cart));
    let again = cart.clone();
    let stale = a.take_stale_labels();
    assert_eq!(
        stale.iter().map(|c| c.stem.as_str()).collect::<Vec<_>>(),
        ["Emerald"]
    );
    let _ = slot::label_cache::label_art(d.path(), &stale[0]);
    let stamp = std::time::SystemTime::now() + Duration::from_secs(5);
    open_from_menu(&mut a);
    paper(&mut a);
    solid_png(&dir.join("Emerald.png"), 64, 32, [20, 20, 200]);
    std::fs::File::options()
        .write(true)
        .open(dir.join("Emerald.png"))
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    assert!(!slot::label_cache::fresh(d.path(), &again));
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert_eq!(a.take_stale_labels().len(), 1);
}

#[test]
fn stop_leaves_labels_that_were_stale_before_it_opened() {
    let (d, mut a) = on_shelf();
    a.set_server_net(net(&[free_port()]));
    let dir = d.path().join("Labels/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    solid_png(&dir.join("Emerald.png"), 64, 32, [200, 20, 20]);
    open(&mut a);
    paper(&mut a);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    let cart = a.carts().find(|c| c.stem == "Emerald").unwrap().clone();
    let _ = a.take_stale_labels();
    let _ = slot::label_cache::label_art(d.path(), &cart);
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(dir.join("Emerald.png"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert!(!slot::label_cache::fresh(d.path(), &cart));
    open_from_menu(&mut a);
    paper(&mut a);
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert_eq!(a.take_stale_labels(), Vec::new());
}

fn open_from_menu(a: &mut App) {
    if !matches!(
        a.phase(),
        Phase::QuickMenu {
            row: QuickRow::Server
        }
    ) {
        panic!("not on the Server row");
    }
    press(a, Btn::A);
    assert!(a.server_open());
}

#[test]
fn a_second_clip_does_not_cut_the_first() {
    let r = Ring::new(ring_capacity(48_000));
    r.reopen(48_000);
    let mut out = vec![0i16; 1024];
    while r.queued_frames() > 0 {
        r.fill(&mut out);
    }
    let long = 100_000;
    r.mix(&vec![1000i16; long]);
    r.fill(&mut out);
    r.mix(&vec![500i16; 2048]);
    let mut seen = Vec::new();
    while r.queued_frames() > 0 {
        r.fill(&mut out);
        seen.extend_from_slice(&out);
    }
    assert_eq!(seen.len() + 1024, 100_000usize.div_ceil(1024) * 1024);
    assert!(seen[..1024].iter().all(|s| *s == 1500));
    let end = long - 1024;
    assert!(seen[end - 200..end].iter().all(|s| *s == 1000));
}

#[test]
fn the_sounds_play_at_their_levels() {
    fn peak(pcm: &[u8]) -> f32 {
        pcm.chunks_exact(2)
            .map(|b| (i16::from_le_bytes([b[0], b[1]]) as f32).abs())
            .fold(0.0, f32::max)
    }
    let rendered = |s: Sfx| {
        s.render(48_000)
            .iter()
            .map(|v| (*v as f32).abs())
            .fold(0.0, f32::max)
    };
    let buzz = peak(include_bytes!("../../../assets/server/buzz.pcm"));
    let tear = peak(include_bytes!("../../../assets/server/tear.pcm"));
    assert!((rendered(Sfx::PrintBuzz) - buzz * 0.40).abs() < 2.0);
    assert!((rendered(Sfx::Tear) - tear * 0.45).abs() < 2.0);
}

#[test]
fn hush_silences_a_clip_longer_than_the_ring() {
    let r = Ring::new(ring_capacity(48_000));
    r.reopen(48_000);
    let mut out = vec![0i16; 1024];
    while r.queued_frames() > 0 {
        r.fill(&mut out);
    }
    r.mix(&vec![1000i16; 200_000]);
    r.fill(&mut out);
    assert!(out.iter().any(|s| *s != 0));
    r.hush();
    for _ in 0..200 {
        r.fill(&mut out);
        assert!(out.iter().all(|s| *s == 0));
    }
}

#[cfg(target_os = "macos")]
mod screen {
    use super::*;
    use common::clocked;
    use slot::audio::{AudioSink, StubSink};
    use slot::frontend::Frontend;
    use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
    use slot_input::{InputSource, Millis, RawEvent};
    use slot_power::SimPlatform;
    use std::collections::VecDeque;

    const PRINT_AT: Millis = 260 + 640 + 260;
    const TEAR_AT: Millis = PRINT_AT + 3200 + 350 + 710;
    const REST: Millis = 260 + 640 + 260 + 3200 + 350 + 960 + 340 + 140 + 560;

    struct Script(VecDeque<Vec<RawEvent>>);

    impl InputSource for Script {
        fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
            self.0.pop_front().unwrap_or_default()
        }
    }

    struct Rig {
        c: Compositor,
        f: Frontend,
        input: Script,
        now: Millis,
        d: TempDir,
        window: (u32, u32),
        menu: Vec<u8>,
        _surface: HeadlessSurface,
    }

    impl Rig {
        fn new(net: ServerNet) -> Option<Rig> {
            let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
            clocked(d.path());
            let platform = Box::new(SimPlatform::at(d.path().to_path_buf()));
            Rig::on(
                net,
                d,
                Frontend::boot_with(platform, Box::new(StubSink::draining())),
                (OUT_W, OUT_H),
            )
        }

        fn sized(net: ServerNet, window: (u32, u32)) -> Option<Rig> {
            let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
            clocked(d.path());
            let platform = Box::new(SimPlatform::at(d.path().to_path_buf()));
            Rig::on(
                net,
                d,
                Frontend::boot_with(platform, Box::new(StubSink::draining())),
                window,
            )
        }

        fn on(net: ServerNet, d: TempDir, mut f: Frontend, window: (u32, u32)) -> Option<Rig> {
            let surface = HeadlessSurface::new().ok()?;
            let mut c = Compositor::new(&surface).ok()?;
            c.fit(window);
            f.upload_faces(&mut c);
            f.app_mut().set_server_net(net);
            common::connect(f.app_mut());
            let mut r = Rig {
                c,
                f,
                input: Script(VecDeque::new()),
                now: 1000,
                d,
                window,
                menu: Vec::new(),
                _surface: surface,
            };
            r.tap(Btn::Menu);
            for _ in 0..QuickRow::Network.position(&[]) {
                r.tap(Btn::Down);
            }
            r.tap(Btn::A);
            for _ in 0..QuickRow::Server.position(&[]) {
                r.tap(Btn::Down);
            }
            r.menu = r.shot("menu");
            r.tap(Btn::A);
            Some(r)
        }

        fn step(&mut self, ms: Millis) {
            self.now += ms;
            self.f
                .advance_at(&mut self.input, self.now, ms as f32 / 1000.0);
            self.f.render(&mut self.c, self.window);
        }

        fn tap(&mut self, btn: Btn) {
            self.input.0.push_back(vec![RawEvent::Down(btn)]);
            self.step(16);
            self.input.0.push_back(vec![RawEvent::Up(btn)]);
            self.step(16);
        }

        fn run(&mut self, ms: Millis) {
            let end = self.now + ms;
            while self.now < end {
                self.step(16);
            }
        }

        fn wait_scene(&mut self) {
            let by = Instant::now() + Duration::from_secs(20);
            while !self.f.app().server_paper_ready() {
                assert!(Instant::now() < by, "the scene never started");
                self.step(16);
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_closed(&mut self) {
            let by = Instant::now() + Duration::from_secs(20);
            while self.f.app().server_open() {
                assert!(Instant::now() < by, "the screen never closed");
                self.step(16);
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn shot(&mut self, name: &str) -> Vec<u8> {
            self.f.render(&mut self.c, self.window);
            let px = self.c.read_frame();
            if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
                let path = format!("{dir}/server-{name}.png");
                let file = std::fs::File::create(&path).expect("create png");
                let (w, h) = self.window;
                let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
                e.set_color(png::ColorType::Rgba);
                e.set_depth(png::BitDepth::Eight);
                e.write_header()
                    .expect("png header")
                    .write_image_data(&px)
                    .expect("png data");
            }
            px
        }
    }

    fn at(px: &[u8], x: usize, y: usize) -> [u8; 3] {
        let o = (y * OUT_W as usize + x) * 4;
        [px[o], px[o + 1], px[o + 2]]
    }

    fn paper_lit(px: &[u8]) -> usize {
        (60..440)
            .flat_map(|y| (450..660).map(move |x| (x, y)))
            .filter(|&(x, y)| at(px, x, y).iter().all(|c| *c > 200))
            .count()
    }

    #[test]
    fn a_skips_the_print_and_leaves_the_paper_at_rest() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        r.run(1500);
        let printing = r.shot("printing");
        r.tap(Btn::A);
        r.run(32);
        let skipped = r.shot("skipped");
        r.run(REST);
        let rest = r.shot("rested");
        assert!(paper_lit(&skipped) > paper_lit(&printing));
        assert_eq!(skipped, rest);
        assert!(r.f.app().server_open());
    }

    #[test]
    fn the_paper_rests_on_screen_and_b_brings_the_menu_back() {
        let port = free_port();
        let Some(mut r) = Rig::new(net(&[port])) else {
            return;
        };
        r.wait_scene();
        r.run(130);
        let fading = r.shot("fade");
        let split = |a: u8, b: u8| a.abs_diff(b) > 4;
        let changed = fading
            .iter()
            .zip(&r.menu)
            .filter(|(a, b)| split(**a, **b))
            .count();
        assert!(changed > 0);
        r.run(800);
        let risen = r.shot("rise");
        assert_ne!(fading, risen);
        r.run(REST);
        let rest = r.shot("rest");
        assert!(paper_lit(&rest) > 20_000, "{}", paper_lit(&rest));
        assert!(answers(port));
        r.tap(Btn::B);
        r.wait_closed();
        r.step(16);
        assert!(goes_quiet(port));
        let back = r.shot("back");
        assert!(paper_lit(&back) < 2_000, "{}", paper_lit(&back));
        assert!(matches!(
            r.f.app().phase(),
            Phase::QuickMenu {
                row: QuickRow::Server
            }
        ));
        let off = back
            .iter()
            .zip(&r.menu)
            .filter(|(a, b)| split(**a, **b))
            .count();
        assert!(off < 2_000, "the menu came back different: {off}");
    }

    #[test]
    fn b_during_the_print_still_returns_only_when_the_scene_is_done() {
        let port = free_port();
        let Some(mut r) = Rig::new(net(&[port])) else {
            return;
        };
        r.wait_scene();
        r.run(2000);
        r.tap(Btn::B);
        r.run(200);
        assert!(r.f.app().server_open());
        r.wait_closed();
    }

    #[test]
    fn the_failure_papers_print() {
        let taken = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let taken_port = taken.local_addr().unwrap().port();
        let no_wifi = ServerNet {
            ip: no_lan,
            ..net(&[free_port()])
        };
        for (name, net) in [("no-wifi", no_wifi), ("failed", net(&[taken_port]))] {
            let Some(mut r) = Rig::new(net) else {
                return;
            };
            r.wait_scene();
            r.run(REST);
            let px = r.shot(name);
            assert!(paper_lit(&px) > 20_000);
            r.tap(Btn::B);
            r.wait_closed();
        }
    }

    #[test]
    fn the_resting_screen_fits_the_640_panel() {
        let Some(mut r) = Rig::sized(net(&[free_port()]), (640, 480)) else {
            return;
        };
        r.wait_scene();
        r.run(REST);
        let px = r.shot("rest-640");
        assert_eq!(r.c.frame_size(), (640, 480));
        let at = |x: usize, y: usize| {
            let o = (y * 640 + x) * 4;
            [px[o], px[o + 1], px[o + 2]]
        };
        let lit = (60..440)
            .flat_map(|y| (404..628).map(move |x| (x, y)))
            .filter(|&(x, y)| at(x, y).iter().all(|c| *c > 200))
            .count();
        assert!(lit > 20_000, "{lit}");
        for y in 60..440 {
            assert!(
                !at(632, y).iter().all(|c| *c > 200),
                "paper past the edge at {y}"
            );
        }
        let legend = (405..429)
            .flat_map(|y| (404..628).map(move |x| (x, y)))
            .filter(|&(x, y)| at(x, y).iter().all(|c| *c < 100))
            .count();
        assert!(legend > 20, "{legend}");
    }

    #[test]
    fn a_replaced_wallpaper_with_the_same_name_shows_after_a_rescan() {
        let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
        clocked(d.path());
        std::fs::create_dir_all(d.path().join("Wallpapers")).unwrap();
        let file = d.path().join("Wallpapers/w.png");
        solid_png(&file, 720, 480, [230, 20, 20]);
        let mut state = slot_store::read_slot_state(d.path());
        state.wallpaper = slot_store::WallpaperPick::File("w.png".into());
        write_slot_state(d.path(), &state).unwrap();
        let platform = Box::new(SimPlatform::at(d.path().to_path_buf()));
        let f = Frontend::boot_with(platform, Box::new(StubSink::draining()));
        let Some(mut r) = Rig::on(net(&[free_port()]), d, f, (OUT_W, OUT_H)) else {
            return;
        };
        r.wait_scene();
        solid_png(&file, 720, 480, [20, 20, 230]);
        r.tap(Btn::B);
        r.wait_closed();
        r.run(100);
        let px = r.shot("wallpaper");
        let [red, _, blue] = at(&px, 5, 5);
        assert!(blue > red, "{red} {blue}");
    }

    fn cue_rig() -> Option<(Rig, std::sync::Arc<Ring>)> {
        let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
        let mut state = slot_store::read_slot_state(d.path());
        state.clock_set = true;
        state.wallpapers_given = true;
        state.pixel_wallpapers_given = true;
        slot_store::write_slot_state(d.path(), &state).unwrap();
        let mut sink = StubSink::new();
        sink.open(48_000).unwrap();
        let ring = sink.ring();
        let platform = Box::new(SimPlatform::at(d.path().to_path_buf()));
        let f = Frontend::boot_with(platform, Box::new(sink));
        Some((Rig::on(net(&[free_port()]), d, f, (OUT_W, OUT_H))?, ring))
    }

    fn drained_loud(ring: &Ring) -> bool {
        let mut out = vec![0i16; 2048];
        let mut loud = false;
        for _ in 0..40 {
            ring.fill(&mut out);
            loud |= out.iter().any(|s| *s != 0);
        }
        loud
    }

    #[test]
    fn the_buzz_plays_and_a_lid_close_silences_it() {
        let Some((mut r, ring)) = cue_rig() else {
            return;
        };
        r.wait_scene();
        r.run(PRINT_AT - 100);
        assert!(!drained_loud(&ring));
        r.run(200);
        assert!(drained_loud(&ring));
        r.f.app_mut().apply(Action::LidClose);
        r.step(16);
        r.step(16);
        assert!(!drained_loud(&ring));
        ring.fill(&mut vec![0i16; 2048]);
        assert!(!drained_loud(&ring));
    }

    #[test]
    fn b_silences_the_buzz() {
        let Some((mut r, ring)) = cue_rig() else {
            return;
        };
        r.wait_scene();
        r.run(PRINT_AT + 100);
        assert!(drained_loud(&ring));
        r.tap(Btn::B);
        assert!(!drained_loud(&ring));
    }

    #[test]
    fn the_tear_plays_after_the_print() {
        let Some((mut r, ring)) = cue_rig() else {
            return;
        };
        r.wait_scene();
        r.run(TEAR_AT - 100);
        ring.hush();
        assert!(!drained_loud(&ring));
        r.run(200);
        assert!(drained_loud(&ring));
    }

    #[test]
    fn stopping_the_frontend_stops_the_server_and_keeps_its_edits() {
        let port = free_port();
        let Some(mut r) = Rig::new(net(&[port])) else {
            return;
        };
        r.wait_scene();
        let mut disk = slot_store::read_slot_state(r.d.path());
        let brightness = disk.brightness;
        disk.favorites = vec![Recent {
            platform: Platform::Gba,
            stem: "Fusion".into(),
        }];
        write_slot_state(r.d.path(), &disk).unwrap();
        r.f.app_mut().apply(Action::BrightnessDown);
        r.f.stop();
        assert!(!r.f.app().server_open());
        assert!(goes_quiet(port));
        let after = slot_store::read_slot_state(r.d.path());
        assert_eq!(after.favorites.len(), 1);
        assert_ne!(after.brightness, brightness);
    }

    #[test]
    fn a_stop_shows_the_rebuild_for_changed_labels() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        let dir = r.d.path().join("Labels/GBA");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..8 {
            std::fs::write(
                r.d.path().join(format!("Games/GBA/L{i}.gba")),
                vec![0u8; 512],
            )
            .unwrap();
            solid_png(&dir.join(format!("L{i}.png")), 640, 320, [200, 20, 20]);
        }
        r.input.0.push_back(vec![RawEvent::Down(Btn::B)]);
        let mut seen = false;
        for _ in 0..5000 {
            r.step(16);
            seen |= r.f.rebuilding_labels();
            if seen && !r.f.rebuilding_labels() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(seen);
        assert!(!r.f.app().server_open());
        for cart in r.f.app().carts().filter(|c| c.stem.starts_with('L')) {
            assert!(slot::label_cache::fresh(r.d.path(), cart));
        }
    }

    #[test]
    fn a_quick_rebuild_never_reaches_the_screen() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        let dir = r.d.path().join("Labels/GBA");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..8 {
            std::fs::write(
                r.d.path().join(format!("Games/GBA/Q{i}.gba")),
                vec![0u8; 512],
            )
            .unwrap();
            solid_png(&dir.join(format!("Q{i}.png")), 640, 320, [200, 20, 20]);
        }
        r.input.0.push_back(vec![RawEvent::Down(Btn::B)]);
        let mut seen = false;
        for _ in 0..5000 {
            r.step(16);
            seen |= r.f.rebuilding_labels();
            if seen && !r.f.rebuilding_labels() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(seen);
        assert!(!r.f.rebuild_drawn());
    }

    #[test]
    fn buttons_work_while_a_small_rebuild_runs() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        let dir = r.d.path().join("Labels/GBA");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..8 {
            std::fs::write(
                r.d.path().join(format!("Games/GBA/B{i}.gba")),
                vec![0u8; 512],
            )
            .unwrap();
            solid_png(&dir.join(format!("B{i}.png")), 640, 320, [200, 20, 20]);
        }
        r.input.0.push_back(vec![RawEvent::Down(Btn::B)]);
        r.step(16);
        r.input.0.push_back(vec![RawEvent::Up(Btn::B)]);
        for _ in 0..5000 {
            r.step(16);
            if r.f.rebuilding_labels() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(r.f.rebuilding_labels());
        let before = r.f.app().quick_menu();
        assert!(before.is_some(), "{:?}", r.f.app().phase());
        r.f.advance(&mut r.input);
        r.input.0.push_back(vec![RawEvent::Down(Btn::Down)]);
        r.f.advance(&mut r.input);
        r.input.0.push_back(vec![RawEvent::Up(Btn::Down)]);
        r.f.advance(&mut r.input);
        assert!(r.f.rebuilding_labels());
        assert_ne!(r.f.app().quick_menu(), before);
    }

    fn slow_mdns(_: std::net::Ipv4Addr) -> Option<slot::server::Responder> {
        std::thread::sleep(Duration::from_millis(1500));
        None
    }

    #[test]
    fn the_scene_starts_before_the_paper_is_ready() {
        let net = ServerNet {
            responder: slow_mdns,
            ..net(&[free_port()])
        };
        let Some(mut r) = Rig::new(net) else {
            return;
        };
        while !r.f.app().server_scene_running() {
            r.step(16);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(r.f.app().server_paper().is_none());
    }

    #[test]
    fn a_hurried_stop_never_rebuilds_labels_and_the_lid_still_wakes() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        let dir = r.d.path().join("Labels/GBA");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..40 {
            let rom = r.d.path().join(format!("Games/GBA/M{i:02}.gba"));
            std::fs::write(rom, vec![0u8; 512]).unwrap();
        }
        solid_png(&dir.join("M20.png"), 64, 32, [200, 20, 20]);
        r.input.0.push_back(vec![RawEvent::Down(Btn::Lid)]);
        r.step(16);
        r.wait_closed();
        let cart = r.f.app().carts().find(|c| c.stem == "M20").unwrap().clone();
        assert!(cart.label.is_some());
        assert!(matches!(r.f.app().phase(), Phase::Doze { .. }));
        for _ in 0..100 {
            r.step(16);
            std::thread::sleep(Duration::from_millis(2));
            assert!(!r.f.rebuilding_labels());
        }
        let root = r.d.path().to_path_buf();
        assert_eq!(slot::label_cache::stale(&root, r.f.app().carts()).len(), 1);
        r.input.0.push_back(vec![RawEvent::Up(Btn::Lid)]);
        r.f.advance(&mut r.input);
        assert!(!matches!(r.f.app().phase(), Phase::Doze { .. }));
    }

    #[test]
    fn a_rescan_with_a_new_game_returns_to_the_menu() {
        let Some(mut r) = Rig::new(net(&[free_port()])) else {
            return;
        };
        r.wait_scene();
        std::fs::write(r.d.path().join("Games/GBA/Added.gba"), vec![0u8; 512]).unwrap();
        r.tap(Btn::B);
        r.wait_closed();
        assert!(r.f.app().carts().any(|c| c.stem == "Added"));
    }
}

/// The time a game was played goes by its new name, on the card and once it is played again.
#[test]
fn the_time_played_follows_a_game_the_page_renames() {
    let (d, mut a) = on_shelf();
    let played = d.path().join("Config/played.txt");
    std::fs::write(&played, "600 7 gba/Fusion\n60 7 gba/Emerald\n").unwrap();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let line = "POST /api/games/GBA/1/rename?name=Zeta.gba&rom=Fusion.gba";
    let answer = ask(&mut a, line, &[]);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    assert_eq!(std::fs::read_to_string(&played).unwrap(), "600 7 gba/Zeta\n60 7 gba/Emerald\n");
    until(&mut a, |a| {
        press(a, Btn::B);
        matches!(a.phase(), Phase::Shelf)
    });
    play(&mut a, "Zeta");
    a.settle_habits();
    let text = std::fs::read_to_string(&played).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines.len(), lines[1]), (2, "60 7 gba/Emerald"), "{text}");
    assert!(lines[0].starts_with("600 ") && lines[0].ends_with(" gba/Zeta"), "{text}");
}

/// A game the page puts on the card is new; one it renames is not.
#[test]
fn a_game_the_page_adds_is_new_and_one_it_renames_is_not() {
    let (d, mut a) = on_shelf();
    let added = || std::fs::read_to_string(d.path().join("Config/added.txt")).unwrap();
    assert_eq!(added(), "gba/Emerald\ngba/Fusion\n");
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    let answer = ask(&mut a, "POST /api/games/GBA/1/rename?name=Zeta.gba&rom=Fusion.gba", &[]);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    std::fs::write(d.path().join("Games/GBA/Alpha.gba"), vec![0u8; 512]).unwrap();
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    let text = added();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1..], ["gba/Emerald", "gba/Zeta"], "{text}");
    assert!(lines[0].ends_with(" gba/Alpha"), "{text}");
}

// ------------------------------------- a collection renamed or deleted on the page

/// A child on the collection Mix, hidden and in a grid, the parent on the page: `asked`, then the
/// page closed.
fn mix_after(asked: &[(&str, &str)]) -> (TempDir, App) {
    let (d, a) = on_shelf();
    drop(a);
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Mix.txt"), "gba/Fusion\n").unwrap();
    std::fs::write(d.path().join("Config/visibility.txt"), "shelf=collection/Mix\n").unwrap();
    let mut state = slot_store::read_slot_state(d.path());
    state.kid_mode = slot_store::KidMode::OneShelf;
    state.kid_shelf = "collection/Mix".into();
    state.shelf_views.set("collection/Mix", slot_store::ShelfView::Grid);
    write_slot_state(d.path(), &state).unwrap();
    let mut a = boot(&d);
    a.unlock_kid_mode();
    a.set_server_net(net(&[free_port()]));
    open(&mut a);
    for (line, body) in asked {
        let answer = ask(&mut a, line, body.as_bytes());
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    press(&mut a, Btn::B);
    until(&mut a, |a| !a.server_open());
    a.flush_state();
    drop(a);
    let a = boot(&d);
    assert!(a.kid_locked());
    (d, a)
}

#[test]
fn a_collection_renamed_on_the_page_keeps_what_was_set_for_it() {
    let to = |line, body| (line, body);
    for asked in [
        vec![to("PATCH /api/collections/Mix", r#"{"name":"Soir"}"#)],
        vec![
            to("PATCH /api/collections/Mix", r#"{"name":"Autre"}"#),
            to("PATCH /api/collections/Autre", r#"{"name":"Soir"}"#),
        ],
    ] {
        let (d, a) = mix_after(&asked);
        assert_eq!((a.shelf_key().as_str(), a.shelf_stems()), ("collection/Soir", vec!["Fusion"]));
        assert_eq!(on_card(&d, "visibility.txt"), "shelf=collection/Soir\n");
        let state = slot_store::read_slot_state(d.path());
        assert_eq!(state.shelf_views.get("collection/Soir"), slot_store::ShelfView::Grid);
    }
}

#[test]
fn a_collection_deleted_on_the_page_opens_no_other_shelf_to_the_child() {
    let (d, a) = mix_after(&[("DELETE /api/collections/Mix", "")]);
    assert!(a.shelf_stems().is_empty(), "{:?}", a.shelf_stems());
    assert_eq!(on_card(&d, "visibility.txt"), "", "the next one of that name is not hidden");
}
