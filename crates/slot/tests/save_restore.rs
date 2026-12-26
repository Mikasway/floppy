//! A copy of a game's save put back from the console: MENU, System, Kept Copies. What is in place
//! is kept first, whatever fails leaves the card as it was, and every console says the same.

mod common;
#[path = "common/patches.rs"]
mod patches;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{app_booting_at, app_playing_with, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::persist::Snapshot;
use slot::save_choice::{store, Aside, Choice};
use slot::save_restore::list::{give_back, in_one_file, list};
use slot::save_restore::Origin;
use slot::save_shelter::Place;
use slot::sync::conf::SyncConf;
use slot::sync::{proto, session};
use slot_input::{Action, Btn};
use slot_store::{scan, write_slot_state, Cart, KidMode, Platform, SlotState};
use slot_ui::{QuickRow, Toast};
use tempfile::TempDir;

const SAV: &str = "Saves/GBA/Emerald.sav";
const RESUME: &str = "States/GBA/mgba/Emerald/resume.state";
const COPY: &str = "Backups/sync/2026-12-24/Saves/GBA/Emerald.sav";

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn dated(root: &Path, path: &str, bytes: &[u8], at: u64) {
    put(root, path, bytes);
    let file = std::fs::File::options().write(true).open(root.join(path)).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
}

fn read(root: &Path, path: &str) -> Vec<u8> {
    std::fs::read(root.join(path)).unwrap()
}

/// Every file under `dir`, by its path from `root`.
fn all(root: &Path, dir: &str) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.join(dir)];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(name, std::fs::read(&path).unwrap());
        }
    }
    out
}

/// Emerald, played since the copy of the 24th was made.
fn emerald() -> TempDir {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), SAV, b"now");
    put(d.path(), COPY, b"before");
    d
}

fn cart_of(root: &Path) -> Cart {
    scan(root).unwrap().remove(0)
}

fn boot(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    app_booting_at(root, CLOCK_IS_SET).0
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn to_system(a: &mut App) {
    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::System) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
}

fn to_row(a: &mut App) {
    to_system(a);
    for _ in 0..QuickRow::KeptCopies.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::KeptCopies));
}

/// Until the card is read or written.
fn settled(a: &mut App) {
    let end = Instant::now() + Duration::from_secs(20);
    while a.copies_screen().is_some_and(|c| c.working()) {
        assert!(Instant::now() < end, "it never ends");
        std::thread::sleep(Duration::from_millis(2));
        a.update(1.0 / 60.0);
    }
}

fn open(a: &mut App) {
    to_row(a);
    press(a, Btn::A);
    settled(a);
}

fn names(a: &App) -> Vec<&'static str> {
    let shown = a.copies_screen().and_then(|c| c.shown()).expect("no list");
    shown.rows.iter().map(|r| r.name).collect()
}

/// Down to the first copy, then A.
fn put_first_back(a: &mut App) {
    press(a, Btn::Down);
    press(a, Btn::A);
    settled(a);
}

#[test]
fn a_copy_goes_back_and_the_save_it_replaced_heads_the_list() {
    let d = emerald();
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    assert!(a.sync_waits(), "a sync could change the saves shown");
    assert_eq!(names(&a), ["In place", "Before a sync"]);
    assert_eq!(a.copies_screen().unwrap().shown().unwrap().game, "Emerald");
    put_first_back(&mut a);
    assert_eq!(read(d.path(), SAV), b"before");
    assert_eq!(a.toast(), Some(Toast::SavePutBack));
    assert!(matches!(a.phase(), Phase::Shelf), "the game is not started");
    assert_eq!(read(d.path(), COPY), b"before", "the copy stays");
    // And back again.
    open(&mut a);
    assert_eq!(names(&a), ["In place", "Before put back"]);
    put_first_back(&mut a);
    assert_eq!(read(d.path(), SAV), b"now");
}

#[test]
fn the_save_in_place_and_back_change_nothing() {
    let d = emerald();
    let before = all(d.path(), "");
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    press(&mut a, Btn::A);
    a.update(1.0 / 60.0);
    assert!(a.copies_screen().is_some_and(|c| !c.working() && !c.on_copy()));
    for key in [Action::GbaDown(Btn::B), Action::QuickMenu] {
        press(&mut a, Btn::Down);
        a.apply(key);
        assert!(a.copies_screen().is_none(), "{key:?}");
        assert_eq!(a.quick_menu(), Some(QuickRow::KeptCopies), "{key:?}");
        press(&mut a, Btn::A);
        settled(&mut a);
    }
    for dir in ["Saves", "States", "Backups"] {
        let was: BTreeMap<_, _> =
            before.iter().filter(|(p, _)| p.starts_with(dir)).map(|(p, b)| (p.clone(), b.clone())).collect();
        assert_eq!(all(d.path(), dir), was);
    }
}

#[test]
fn the_list_stops_at_both_ends() {
    let d = emerald();
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    let at = |a: &App| a.copies_screen().unwrap().shown().unwrap().picked;
    press(&mut a, Btn::Up);
    assert_eq!(at(&a), 0);
    for _ in 0..3 {
        press(&mut a, Btn::Down);
    }
    assert_eq!(at(&a), 1);
}

#[test]
fn turned_off_or_asleep_closes_it_and_a_copy_on_its_way_is_waited_for() {
    for action in [Action::PowerTap, Action::PowerHold] {
        for given in [false, true] {
            let d = emerald();
            let mut a = boot(d.path(), SlotState::default());
            open(&mut a);
            press(&mut a, Btn::Down);
            if given {
                press(&mut a, Btn::A);
            }
            a.apply(action);
            assert!(a.copies_screen().is_none(), "{action:?}");
            let want: &[u8] = if given { b"before" } else { b"now" };
            assert_eq!(read(d.path(), SAV), want, "{action:?}");
        }
    }
}

/// Nothing pressed while the card works goes through.
#[test]
fn no_key_counts_while_a_save_goes_back() {
    let d = emerald();
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    for action in [Action::GbaDown(Btn::B), Action::QuickMenu, Action::Insert, Action::GbaDown(Btn::Up)] {
        a.apply(action);
        assert!(a.copies_screen().is_some_and(|c| c.working() && c.on_copy()), "{action:?}");
    }
    settled(&mut a);
    assert_eq!(read(d.path(), SAV), b"before");
}

#[test]
fn a_game_with_no_copy_says_so() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), SAV, b"now");
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    assert!(a.copies_screen().is_none());
    assert_eq!(a.toast(), Some(Toast::NoCopies));
    assert_eq!(a.quick_menu(), Some(QuickRow::KeptCopies));
}

/// What cannot be of use is not offered: a blank, one of what is in place, the same one twice.
#[test]
fn only_copies_worth_putting_back_are_listed() {
    let d = tmp_root_with_carts(&["Emerald", "Emerald 2"]);
    let root = d.path();
    dated(root, SAV, b"now", 1_798_150_500);
    let day = 1_797_984_000; // 2026-12-23, midnight
    for (at, (origin, name, bytes)) in [
        ("web", "Saves/GBA/Emerald.sav", &b"old"[..]),
        ("before-load", "Saves/GBA/Emerald.sav", b"older"),
        ("sync", "Saves/GBA/Emerald.sav", b"now"),
        ("restore", "Saves/GBA/Emerald.sav", b"old"),
        ("link", "Saves/GBA/Emerald.sav", &[0xff; 64]),
        ("web", "Saves/GBA/Emerald.sav.40", b""),
        ("web", "Saves/GBA/Emerald 2.sav", b"another game"),
        ("web", "States/GBA/mgba/Emerald/resume.state", b"a state"),
    ]
    .into_iter()
    .enumerate()
    {
        dated(root, &format!("Backups/{origin}/2026-12-23/{name}"), bytes, day + 100 - at as u64);
    }
    let cart = scan(root).unwrap().into_iter().find(|c| c.stem == "Emerald").unwrap();
    let listed = list(root, &cart);
    assert_eq!(listed.here, Some(1_798_150_500));
    let origins: Vec<Origin> = listed.copies.iter().map(|c| c.origin).collect();
    assert_eq!(origins, [Origin::Web, Origin::Load]);
    assert_eq!(listed.copies[0].time, day + 100);
}

#[test]
fn a_game_that_lost_its_save_gets_one_back() {
    let d = emerald();
    std::fs::remove_file(d.path().join(SAV)).unwrap();
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    let here = a.copies_screen().unwrap().shown().unwrap().rows[0].clone();
    assert_eq!((here.name, here.date.as_deref()), ("In place", Some("No save")));
    put_first_back(&mut a);
    assert_eq!(read(d.path(), SAV), b"before");
    assert!(!d.path().join("Backups/restore").exists(), "nothing was replaced");
}

/// Some cores have the save in their states: one from before would undo what was put back.
#[test]
fn the_resume_state_is_kept_then_set_aside() {
    let d = emerald();
    put(d.path(), RESUME, b"moment");
    let cart = cart_of(d.path());
    let id = list(d.path(), &cart).copies[0].id.clone();
    give_back(d.path(), &cart, &id).unwrap();
    assert!(!d.path().join(RESUME).exists());
    let kept = all(d.path(), "Backups/restore");
    let state = kept.iter().find(|(path, _)| path.ends_with(RESUME));
    assert_eq!(state.map(|(_, bytes)| &bytes[..]), Some(&b"moment"[..]));
}

/// Each way it can fail: the save, its resume state and the copy are what they were.
#[test]
fn whatever_fails_leaves_the_card_as_it_was() {
    type Break = fn(&Path);
    let ways: [(&str, Break); 3] = [
        ("no copy of the save in place", |root| put(root, "Backups/restore", b"")),
        ("no copy of the resume state", |root| {
            let day = slot::sync::files::day(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs());
            put(root, &format!("Backups/restore/{day}/States"), b"");
        }),
        ("the copy is gone", |root| std::fs::remove_file(root.join(COPY)).unwrap()),
    ];
    for (why, broken) in ways {
        let d = emerald();
        put(d.path(), RESUME, b"moment");
        let mut a = boot(d.path(), SlotState::default());
        open(&mut a);
        broken(d.path());
        put_first_back(&mut a);
        assert!(a.copies_screen().is_none(), "{why}");
        assert_eq!(a.toast(), Some(Toast::SaveNotChanged), "{why}");
        assert_eq!(read(d.path(), SAV), b"now", "{why}");
        assert_eq!(read(d.path(), RESUME), b"moment", "{why}");
    }
}

/// The copy lands under a name the card has for another file: written, and never found again.
#[test]
fn a_copy_that_would_not_be_found_again_is_no_copy() {
    let d = emerald();
    // The clock went back since: the next copy is one second after this one.
    put(d.path(), &format!("Backups/restore/2030-01-01/{SAV}.1893456100"), b"other");
    put(d.path(), &format!("{SAV}.1893456101"), b"its own");
    let cart = cart_of(d.path());
    let listed = list(d.path(), &cart);
    let sync = listed.copies.iter().find(|c| c.origin == Origin::Sync).unwrap();
    give_back(d.path(), &cart, &sync.id).unwrap_err();
    assert_eq!(read(d.path(), SAV), b"now");
}

/// The write itself fails: a folder has the name of the save.
#[test]
fn a_write_cut_short_brings_the_resume_state_back() {
    let d = emerald();
    std::fs::remove_file(d.path().join(SAV)).unwrap();
    std::fs::create_dir_all(d.path().join(SAV).join("x")).unwrap();
    put(d.path(), RESUME, b"moment");
    let cart = cart_of(d.path());
    let id = list(d.path(), &cart).copies[0].id.clone();
    give_back(d.path(), &cart, &id).unwrap_err();
    assert_eq!(read(d.path(), RESUME), b"moment");
    assert_eq!(read(d.path(), COPY), b"before");
}

/// The console read its save under another name than the copy's: that file takes it.
#[test]
fn it_goes_where_the_game_reads_its_save() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "Saves/GBA/Emerald.srm", b"now");
    put(d.path(), COPY, b"before");
    let cart = cart_of(d.path());
    let listed = list(d.path(), &cart);
    assert!(listed.here.is_some());
    give_back(d.path(), &cart, &listed.copies[0].id).unwrap();
    assert_eq!(read(d.path(), "Saves/GBA/Emerald.srm"), b"before");
    assert!(!d.path().join(SAV).exists());
}

#[test]
fn a_patched_game_has_its_own_copies_and_nothing_else_moves() {
    let d = emerald();
    let stem = patches::patch_gba(d.path(), "Emerald");
    let own = format!("Saves/GBA/{stem}.sav");
    put(d.path(), &own, b"patched now");
    put(d.path(), &format!("Backups/web/2026-12-24/{own}"), b"patched before");
    put(d.path(), "Saves/GBA/Ruby.sav", b"ruby");
    let mut want = all(d.path(), "Saves");
    let mut a = boot(d.path(), SlotState::default());
    common::through(&mut a, Btn::Right);
    open(&mut a);
    assert_eq!(names(&a), ["In place", "Before an upload"]);
    put_first_back(&mut a);
    want.insert(own, b"patched before".to_vec());
    assert_eq!(all(d.path(), "Saves"), want);
}

#[test]
fn every_console_with_one_file_a_game_has_the_same_list() {
    let games = [
        ("GBA", "gba"),
        ("GB", "gb"),
        ("GBC", "gbc"),
        ("NES", "nes"),
        ("SNES", "sfc"),
        ("MD", "md"),
        ("SMS", "sms"),
        ("GG", "gg"),
        ("PS1", "chd"),
        ("NDS", "nds"),
    ];
    let mut seen = Vec::new();
    for (dir, ext) in games {
        if dir == "NDS" && !cfg!(feature = "nds") {
            continue;
        }
        let d = tmp_root_with_carts(&[]);
        put(d.path(), &format!("Games/{dir}/Game.{ext}"), &[0; 0x8000]);
        let sav = format!("Saves/{dir}/Game.sav");
        put(d.path(), &sav, b"now");
        put(d.path(), &format!("Backups/sync/2026-12-24/{sav}"), b"before");
        let mut a = boot(d.path(), SlotState::default());
        seen.push(cart_of(d.path()).platform);
        assert!(a.shelf_menu_off().is_empty(), "{dir}");
        open(&mut a);
        assert_eq!(names(&a), ["In place", "Before a sync"], "{dir}");
        put_first_back(&mut a);
        assert_eq!(a.toast(), Some(Toast::SavePutBack), "{dir}");
        assert_eq!(read(d.path(), &sav), b"before", "{dir}");
    }
    // A video has no save.
    seen.push(Platform::Gbav);
    let left: Vec<Platform> = Platform::ALL.into_iter().filter(|p| !seen.contains(p)).collect();
    assert_eq!(left, [Platform::Psp, Platform::NeoGeo, Platform::Port]);
    assert!(!left.into_iter().any(in_one_file));
}

/// Their saves are several files: the row says why it is of no use yet, and nothing opens.
#[test]
fn psp_ports_and_neo_geo_say_not_yet() {
    for (rom, save) in [
        ("Games/PSP/Game.iso", "Saves/PSP/SAVEDATA/ULES00001/DATA.BIN"),
        ("Games/PORTS/Blobby Volley 2.port", "Saves/PORTS/blobbyvolley2/config.xml"),
        ("Games/NEOGEO/mslug.neo", "Saves/NEOGEO/mslug.srm"),
    ] {
        let d = tmp_root_with_carts(&[]);
        let body = if rom.ends_with(".port") { b"blobbyvolley2\n".to_vec() } else { vec![0; 0x8000] };
        put(d.path(), rom, &body);
        put(d.path(), save, b"now");
        put(d.path(), &format!("Backups/sync/2026-12-24/{save}"), b"before");
        let mut a = boot(d.path(), SlotState::default());
        assert_eq!(a.shelf_menu_off(), [QuickRow::KeptCopies], "{rom}");
        to_row(&mut a);
        press(&mut a, Btn::A);
        assert!(a.copies_screen().is_none(), "{rom}");
        assert_eq!(a.toast(), Some(Toast::CopiesNotYet), "{rom}");
        let cart = cart_of(d.path());
        assert!(list(d.path(), &cart).copies.is_empty());
        give_back(d.path(), &cart, &format!("sync/2026-12-24/{save}")).unwrap_err();
        assert_eq!(read(d.path(), save), b"now", "{rom}");
    }
}

#[test]
fn a_child_and_an_empty_shelf_have_no_such_row() {
    let d = emerald();
    let a = boot(d.path(), SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() });
    assert!(a.hidden_rows().contains(&QuickRow::KeptCopies));
    let empty = tmp_root_with_carts(&[]);
    let a = boot(empty.path(), SlotState::default());
    assert!(a.hidden_rows().contains(&QuickRow::KeptCopies));
    let a = boot(d.path(), SlotState::default());
    assert!(!a.hidden_rows().contains(&QuickRow::KeptCopies));
}

/// The save the player puts back is the answer to the question of its game, and of no other.
#[test]
fn the_question_waiting_for_that_game_is_answered() {
    let d = emerald();
    let note = |game: &str| Choice {
        game: game.into(),
        from: "bbbb0002".into(),
        from_name: "Salon".into(),
        files: vec![Aside { path: game.into(), copy: format!("Backups/sync/2026-12-24/{game}") }],
        ..Choice::default()
    };
    put(d.path(), "Backups/sync/2026-12-24/Saves/GBA/Ruby.sav", b"ruby");
    store::save(d.path(), &[note(SAV), note("Saves/GBA/Ruby.sav")]).unwrap();
    let mut a = boot(d.path(), SlotState::default());
    open(&mut a);
    put_first_back(&mut a);
    let left: Vec<String> = store::load(d.path()).into_iter().map(|c| c.game).collect();
    assert_eq!(left, ["Saves/GBA/Ruby.sav"]);
    press(&mut a, Btn::A);
    assert!(a.save_question().is_none(), "asked all the same");
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
}

/// The card was changed for another one that has the same game.
#[test]
fn nothing_goes_back_to_the_card_put_in_meanwhile() {
    const ID: &str = "Config/card-id.txt";
    let d = emerald();
    let own = tempfile::tempdir().unwrap();
    put(d.path(), ID, &[b'a'; 32]);
    let mut a = boot(d.path(), SlotState::default());
    a.open_shelter(&Place::sound(own.path().to_owned()));
    open(&mut a);
    put(d.path(), ID, &[b'b'; 32]);
    put_first_back(&mut a);
    assert_eq!(a.toast(), Some(Toast::SaveNotChanged));
    assert_eq!(read(d.path(), SAV), b"now");
    // Nor is the list of that card shown.
    press(&mut a, Btn::A);
    assert!(a.copies_screen().is_none());
}

struct Playing;

impl Snapshot for Playing {
    fn state(&self) -> Option<Vec<u8>> {
        Some(vec![3; 64])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(vec![7; 32])
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
}

/// The card refused the last save: written later, it would undo the one put back.
#[test]
fn a_save_still_to_be_written_comes_first() {
    for heals in [false, true] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let mut a = app_playing_with(d.path(), "Emerald", Box::new(Playing));
        let _ = std::fs::remove_dir_all(d.path().join("Saves"));
        put(d.path(), "Saves", b"");
        put(d.path(), COPY, b"before");
        a.apply(Action::Eject);
        a.settle_saves();
        let end = Instant::now() + Duration::from_secs(20);
        while !matches!(a.phase(), Phase::Shelf) {
            assert!(Instant::now() < end, "never on the shelf");
            a.update(1.0 / 60.0);
        }
        a.finish_writes();
        assert!(!a.held_saves().is_empty(), "the card took it");
        if heals {
            std::fs::remove_file(d.path().join("Saves")).unwrap();
        }
        open(&mut a);
        if !heals {
            assert!(a.copies_screen().is_none());
            assert_eq!(a.toast(), Some(Toast::SaveNotChanged));
            continue;
        }
        assert_eq!(read(d.path(), SAV), [7; 32]);
        put_first_back(&mut a);
        a.settle_saves();
        assert_eq!(read(d.path(), SAV), b"before", "written over by the late one");
    }
}

/// The save put back is the newest: the next sync carries it, and asks nobody.
#[test]
fn the_next_sync_gives_it_to_the_other_console() {
    let (here, there) = (emerald(), tempfile::tempdir().unwrap());
    let group = proto::random::<32>();
    let conf = |id: &str, other: &str| {
        let mut conf = SyncConf { id: id.into(), group: Some(group), peers: Vec::new() };
        conf.meet(other, "Salon");
        conf
    };
    let (mine, theirs) = (conf("aaaa0001", "bbbb0002"), conf("bbbb0002", "aaaa0001"));
    let sync = || {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| session::answer(listener.accept().unwrap().0, there.path(), &theirs, false));
            session::call(to, here.path(), &mine, "bbbb0002").unwrap()
        })
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    dated(here.path(), SAV, b"now", now - 1000);
    sync();
    assert_eq!(read(there.path(), SAV), b"now");
    let cart = cart_of(here.path());
    let id = list(here.path(), &cart).copies[0].id.clone();
    give_back(here.path(), &cart, &id).unwrap();
    assert_eq!(sync().conflicts, 0);
    for d in [&here, &there] {
        assert_eq!(read(d.path(), SAV), b"before");
        assert!(store::load(d.path()).is_empty());
    }
}
