use slot::sync::conf::SyncConf;
use slot::sync::files::{self, merge_lines};
use slot::sync::proto;
use slot::sync::session::{self, Failure};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[test]
fn hmac_matches_rfc_4231() {
    let mac = proto::hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]);
    assert_eq!(
        proto::hex(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn the_code_seals_the_group_and_a_wrong_code_opens_nothing() {
    let group = proto::random::<32>();
    let asked = proto::random::<16>();
    let line = proto::pair("4821", "0123abcd", &asked);
    let ask = proto::parse_pair(&line).unwrap();
    assert!(proto::pair_ok("4821", &ask));
    assert!(!proto::pair_ok("4822", &ask));
    let answer = proto::random::<16>();
    let welcome = proto::welcome("4821", &ask, "feed0001", &answer, &group, "Salon");
    assert!(
        !welcome.contains(&proto::hex(&group)),
        "the secret travelled in the clear"
    );
    let (id, got, name) = proto::open_welcome("4821", &asked, &welcome).unwrap();
    assert_eq!(
        (id.as_str(), got, name.as_str()),
        ("feed0001", group, "Salon")
    );
    assert!(proto::open_welcome("4822", &asked, &welcome).is_none());
    assert!(proto::open_welcome("4821", &proto::random::<16>(), &welcome).is_none());
}

#[test]
fn a_hello_says_who_and_only_the_group_knows_the_tag() {
    let group = proto::random::<32>();
    let line = proto::hello(&group, "0123abcd", 7, "2.2.0", "Ma console\n");
    let h = proto::parse_hello(&line).unwrap();
    assert_eq!(h.id, "0123abcd");
    assert_eq!(h.gen, 7);
    assert_eq!(h.version, "2.2.0");
    assert_eq!(h.name, "Ma console");
    assert_eq!(h.tag, proto::tag(&group));
    assert_ne!(h.tag, proto::tag(&proto::random::<32>()));
    assert!(proto::parse_hello("FLOPPY1 HELLO ../.. x 1 v n").is_none());
}

#[test]
fn codes_are_four_digits() {
    for _ in 0..50 {
        let c = proto::new_code();
        assert_eq!(c.len(), 4);
        assert!(c.bytes().all(|b| b.is_ascii_digit()));
    }
}

#[test]
fn only_saves_and_lists_may_be_named() {
    for ok in [
        "Saves/GBA/Pokemon Emerald.sav",
        "Saves/PSP/SAVEDATA/ULES00001/DATA.BIN",
        "Saves/RetroAchievements/0123abcd/unlocks.json",
        "Config/favorites.txt",
        "Config/finished.txt",
    ] {
        assert!(files::allowed(ok), "{ok}");
    }
    for no in [
        "Saves/PSP/SYSTEM/controls.ini",
        "Saves/psp/system/ppsspp.ini",
        "Saves/PSP/shaders/filter.fsh",
        "Saves/PSP/PPSSPP_STATE/save.ppst",
        "Saves/PSP/SAVEDATA",
        "Saves/RetroAchievements/0123abcd/auth.json",
        "Saves/retroachievements/0123abcd/AUTH.JSON",
        "Saves/../Config/slot.state",
        "Saves/GBA",
        "Config/slot.state",
        "Config/wifi.conf",
        "System/slot",
        "/Saves/GBA/a.sav",
        "Saves/GBA/.hidden",
        "Collections/sub/x.txt",
        "Collections/RPG.txt",
        "Collections/order.txt",
        "Saves\\GBA\\a.sav",
    ] {
        assert!(!files::allowed(no), "{no}");
    }
}

#[test]
fn lines_merge_keeps_what_either_added_and_drops_what_either_took_away() {
    let base = "gba/A\ngba/B\ngba/C\n";
    let mine = "gba/A\ngba/C\ngba/D\n"; // took B away, added D
    let theirs = "gba/A\ngba/B\ngba/C\ngba/E\n"; // added E
    assert_eq!(
        merge_lines(Some(base), Some(mine), Some(theirs)),
        "gba/A\ngba/C\ngba/D\ngba/E\n"
    );
    // Never synced: everything from both.
    assert_eq!(
        merge_lines(None, Some("gb/X\n"), Some("gb/Y\ngb/X\n")),
        "gb/X\ngb/Y\n"
    );
    // A list gone on one side since the last sync: its lines go.
    assert_eq!(
        merge_lines(Some("gb/X\n"), None, Some("gb/X\ngb/Z\n")),
        "gb/Z\n"
    );
}

#[test]
fn days_are_written_as_dates() {
    assert_eq!(files::day(0), "1970-01-01");
    assert_eq!(files::day(1_797_000_000), "2026-12-11");
    assert_eq!(files::day(951_782_400), "2000-02-29");
}

#[test]
fn the_conf_comes_back_as_saved() {
    let d = tempfile::tempdir().unwrap();
    let mut c = SyncConf::load(d.path());
    assert_eq!(c.id.len(), 16);
    assert!(!c.linked());
    c.group = Some(proto::random::<32>());
    c.meet("feed0001", "Salon").last_sync = 42;
    c.meet("feed0002", "");
    c.save(d.path()).unwrap();
    let back = SyncConf::load(d.path());
    assert_eq!(back, c);
    c.meet("feed0001", "Chambre");
    assert_eq!(c.peers[0].name, "Chambre");
    c.leave(d.path());
    assert!(!c.linked() && c.peers.is_empty());
}

// ------------------------------------------------------------------- two cards, one Wi-Fi

const AGO: u64 = 3600;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn write(root: &Path, path: &str, bytes: &[u8], mtime: u64) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(mtime))
        .unwrap();
}

fn read(root: &Path, path: &str) -> Option<Vec<u8>> {
    std::fs::read(root.join(path)).ok()
}

fn card(group: [u8; 32], id: &str) -> (tempfile::TempDir, SyncConf) {
    let d = tempfile::tempdir().unwrap();
    let conf = SyncConf {
        id: id.to_string(),
        group: Some(group),
        peers: Vec::new(),
    };
    (d, conf)
}

/// One sync: `a` calls `b`.
fn sync(
    a: &Path,
    ca: &SyncConf,
    b: &Path,
    cb: &SyncConf,
    busy: bool,
) -> Result<session::Outcome, Failure> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (b, cb) = (b.to_path_buf(), cb.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &b, &cb, busy)
    });
    let out = session::call(TcpStream::connect(addr).unwrap(), a, ca);
    let _ = server.join().unwrap();
    out
}

/// An older console still pushes and deletes its manual collections. This one answers OK
/// without touching `Collections/`, so the older console's sync goes on to `Config/` and `Saves/`.
#[test]
fn an_older_caller_syncs_on_past_its_collections() {
    use std::io::{BufRead, BufReader, Write};
    let group = proto::random::<32>();
    let (b, cb) = card(group, "bbbb0002");
    write(b.path(), "Collections/Old.txt", b"Metroid\n", now() - AGO);
    write(b.path(), "Collections/order.txt", b"Old\n", now() - AGO);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (root, conf) = (b.path().to_path_buf(), cb.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &root, &conf, false)
    });

    let stream = TcpStream::connect(addr).unwrap();
    let mut w = stream.try_clone().unwrap();
    let mut r = BufReader::new(stream);
    let mut line = || {
        let mut l = String::new();
        r.read_line(&mut l).unwrap();
        l.trim_end().to_string()
    };
    let mine = proto::random::<16>();
    writeln!(w, "{} SYNC aaaa0001 {}", proto::MAGIC, proto::hex(&mine)).unwrap();
    let hello = line();
    let theirs: [u8; 16] = proto::unhex(hello.split(' ').nth(2).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let proof = proto::proof(&group, "c", &mine, &theirs);
    writeln!(w, "{}", proto::hex(&proof)).unwrap();
    assert_eq!(line(), "GO");

    let t = now();
    let mut put = |path: &str, bytes: &[u8]| {
        writeln!(w, "PUT {t} {} {path}", bytes.len()).unwrap();
        w.write_all(bytes).unwrap();
    };
    put("Collections/RPG.txt", b"Golden Sun\n");
    put("Collections/order.txt", b"RPG\n");
    put("Config/favorites.txt", b"GBA/Golden Sun.gba\n");
    put("Saves/GBA/mGBA/Golden Sun.srm", b"save");
    assert_eq!(line(), "OK", "PUT Collections/RPG.txt");
    assert_eq!(line(), "OK", "PUT Collections/order.txt");
    assert_eq!(line(), "OK", "PUT Config/favorites.txt");
    assert_eq!(line(), "OK", "PUT Saves/...");
    writeln!(w, "DEL Collections/Old.txt").unwrap();
    assert_eq!(line(), "OK", "DEL Collections/Old.txt");
    writeln!(w, "DEL Collections/order.txt").unwrap();
    assert_eq!(line(), "OK", "DEL Collections/order.txt");
    writeln!(w, "BASE").unwrap();
    assert_eq!(line(), "OK", "BASE");
    writeln!(w, "BYE").unwrap();
    let out = server.join().unwrap().unwrap();

    assert_eq!(out.pulled, 2, "only Config/ and Saves/ count");
    assert_eq!(
        read(b.path(), "Config/favorites.txt").as_deref(),
        Some(&b"GBA/Golden Sun.gba\n"[..])
    );
    assert_eq!(
        read(b.path(), "Saves/GBA/mGBA/Golden Sun.srm").as_deref(),
        Some(&b"save"[..])
    );
    assert_eq!(read(b.path(), "Collections/RPG.txt"), None);
    assert_eq!(
        read(b.path(), "Collections/order.txt").as_deref(),
        Some(&b"Old\n"[..])
    );
    assert_eq!(
        read(b.path(), "Collections/Old.txt").as_deref(),
        Some(&b"Metroid\n"[..])
    );
}

#[test]
fn two_consoles_end_with_each_others_saves_and_marks() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    let t = now() - AGO;
    write(a.path(), "Saves/GBA/Emerald.sav", b"emerald", t);
    write(b.path(), "Saves/GB/Tetris.sav", b"tetris", t);
    write(a.path(), "Config/favorites.txt", b"gba/Emerald\n", t);
    write(b.path(), "Config/favorites.txt", b"gb/Tetris\n", t);
    write(b.path(), "Config/finished.txt", b"gb/Tetris\n", t);
    write(a.path(), "Collections/RPG.txt", b"gba/Emerald\n", t);

    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(out.peer, "bbbb0002");
    assert!(out.lists);
    for root in [a.path(), b.path()] {
        assert_eq!(read(root, "Saves/GBA/Emerald.sav").unwrap(), b"emerald");
        assert_eq!(read(root, "Saves/GB/Tetris.sav").unwrap(), b"tetris");
        assert_eq!(read(root, "Config/finished.txt").unwrap(), b"gb/Tetris\n");
    }
    // Hand-made collections are no longer synced.
    assert!(read(b.path(), "Collections/RPG.txt").is_none());
    assert_eq!(
        read(a.path(), "Config/favorites.txt").unwrap(),
        b"gba/Emerald\ngb/Tetris\n"
    );
    assert_eq!(
        read(b.path(), "Config/favorites.txt"),
        read(a.path(), "Config/favorites.txt")
    );
    // A copied save keeps the time it had where it was made.
    let m = std::fs::metadata(b.path().join("Saves/GBA/Emerald.sav")).unwrap();
    assert_eq!(files::mtime_of(&m), t);

    // Nothing changed: nothing moves.
    let again = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!((again.pulled, again.pushed, again.conflicts), (0, 0, 0));

    // B plays on and unmarks Tetris: it reaches A. B's own collection is never deleted.
    write(b.path(), "Collections/RPG.txt", b"gba/Emerald\n", t);
    write(b.path(), "Saves/GB/Tetris.sav", b"tetris, later", t + 60);
    write(b.path(), "Config/finished.txt", b"", t + 60);
    std::fs::remove_file(a.path().join("Collections/RPG.txt")).unwrap();
    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(out.conflicts, 0);
    assert_eq!(
        read(a.path(), "Saves/GB/Tetris.sav").unwrap(),
        b"tetris, later"
    );
    assert_eq!(read(a.path(), "Config/finished.txt").unwrap(), b"");
    assert_eq!(read(b.path(), "Collections/RPG.txt").unwrap(), b"gba/Emerald\n");
    // A deleted save is not deleted on the other console.
    std::fs::remove_file(a.path().join("Saves/GBA/Emerald.sav")).unwrap();
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(read(b.path(), "Saves/GBA/Emerald.sav").unwrap(), b"emerald");
    assert_eq!(read(a.path(), "Saves/GBA/Emerald.sav").unwrap(), b"emerald");
}

#[test]
fn a_save_changed_on_both_keeps_the_newer_and_the_older_goes_to_backups() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    let t = now() - AGO;
    write(a.path(), "Saves/GBA/Emerald.sav", b"start", t);
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    write(a.path(), "Saves/GBA/Emerald.sav", b"played on A", t + 10);
    write(
        b.path(),
        "Saves/GBA/Emerald.sav",
        b"played on B, later",
        t + 20,
    );
    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(out.conflicts, 1);
    for root in [a.path(), b.path()] {
        assert_eq!(
            read(root, "Saves/GBA/Emerald.sav").unwrap(),
            b"played on B, later"
        );
    }
    let kept = a
        .path()
        .join(files::BACKUPS)
        .join(files::day(now()))
        .join("Saves/GBA/Emerald.sav");
    assert_eq!(std::fs::read(kept).unwrap(), b"played on A");
}

#[test]
fn a_console_of_another_group_gets_nothing() {
    let (a, ca) = card(proto::random::<32>(), "aaaa0001");
    let (b, cb) = card(proto::random::<32>(), "bbbb0002");
    write(b.path(), "Saves/GBA/Secret.sav", b"mine", now() - AGO);
    let got = sync(a.path(), &ca, b.path(), &cb, false);
    assert!(matches!(got, Err(Failure::Stranger)), "{got:?}");
    assert!(read(a.path(), "Saves/GBA/Secret.sav").is_none());
}

#[test]
fn a_console_in_a_game_touches_nothing() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    write(a.path(), "Saves/GBA/Emerald.sav", b"emerald", now() - AGO);
    let got = sync(a.path(), &ca, b.path(), &cb, true);
    assert!(matches!(got, Err(Failure::Busy)), "{got:?}");
    assert!(read(b.path(), "Saves/GBA/Emerald.sav").is_none());
}

#[test]
fn a_well_formed_line_parses_whatever_its_path_and_the_session_leaves_a_refused_one_out() {
    let sha = "a".repeat(64);
    let token = "Saves/RetroAchievements/0123abcd/auth.json";
    let (path, e) = files::parse_manifest_line(&format!("{sha} 1 2 {token}")).unwrap();
    assert_eq!((path.as_str(), e.mtime, e.size), (token, 1, 2));
    assert!(
        !files::allowed(&path),
        "an older console's token is left out"
    );
    for garbled in [
        format!("{sha} x 2 {token}"),
        format!("abc 1 2 {token}"),
        format!("{sha} 1 2"),
        format!("{sha} 1 2 "),
    ] {
        assert!(files::parse_manifest_line(&garbled).is_none(), "{garbled}");
    }
}

/// Some cores keep the save in their states: resuming an older one would put the old save back.
#[test]
fn a_save_that_comes_sets_the_old_resume_states_aside() {
    let d = tempfile::tempdir().unwrap();
    let ring = |p, c, stem: &str| slot_store::StateRing::new(d.path(), p, c, stem);
    use slot_store::{Core, Platform};
    let gb = ring(Platform::Gb, Core::Gambatte, "Tetris");
    let other = ring(Platform::Gb, Core::Gambatte, "Zelda");
    gb.write_resume(b"old").unwrap();
    other.write_resume(b"mine").unwrap();
    files::put(d.path(), "Saves/GB/Tetris.sav", b"new", 0).unwrap();
    assert!(!gb.has_resume());
    assert!(other.has_resume());
    let aside = d.path().join("States/GB/gambatte/Tetris/resume-before.state");
    assert_eq!(std::fs::read(aside).unwrap(), b"old");
}

#[test]
fn a_save_that_does_not_land_leaves_the_resume_state_where_it_was() {
    use slot_store::{Core, Platform, StateRing};
    let d = tempfile::tempdir().unwrap();
    let gb = StateRing::new(d.path(), Platform::Gb, Core::Gambatte, "Tetris");
    gb.write_resume(b"mine").unwrap();
    std::fs::create_dir_all(d.path().join("Saves")).unwrap();
    std::fs::write(d.path().join("Saves/GB"), b"").unwrap();
    assert!(files::put(d.path(), "Saves/GB/Tetris.sav", b"new", 0).is_err());
    assert!(gb.has_resume(), "refused save");
    std::fs::remove_file(d.path().join("Saves/GB")).unwrap();
    write(d.path(), "Saves/GB/Tetris.sav", b"mine", now() - AGO);
    files::put(d.path(), "Saves/GB/Tetris.srm", b"other", 0).unwrap();
    assert!(gb.has_resume(), "a .srm the game does not read");
}

// ------------------------------------------------------- a list that is there and not read

const FAVORITES: &str = "Config/favorites.txt";
const AGREED: &[u8] = b"gba/Emerald\ngb/Tetris\n";

fn a_folder(list: &Path) {
    std::fs::remove_file(list).unwrap();
    std::fs::create_dir(list).unwrap();
}

fn past_its_bound(list: &Path) {
    let f = std::fs::File::options().write(true).open(list).unwrap();
    f.set_len(files::MAX_FILE + 1).unwrap();
}

#[cfg(unix)]
fn a_link(list: &Path) {
    let kept = list.with_extension("kept");
    std::fs::rename(list, &kept).unwrap();
    std::os::unix::fs::symlink(&kept, list).unwrap();
}

/// What stands at `list`, without following it: folder, link, size.
fn standing(list: &Path) -> (bool, bool, u64) {
    let m = std::fs::symlink_metadata(list).unwrap();
    let size = if m.is_file() { m.len() } else { 0 };
    (m.is_dir(), m.is_symlink(), size)
}

/// Two consoles agree on their favorites, then one's cannot be read. `broken_calls` and
/// `mended_calls`: whether that console is the one calling, in that sync and in the next one.
fn a_list_not_read(damage: fn(&Path), broken_calls: bool, mended_calls: bool) {
    let said = format!("broken calls: {broken_calls}, mended calls: {mended_calls}");
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    let sync_from = |a_calls: bool| match a_calls {
        true => sync(a.path(), &ca, b.path(), &cb, false),
        false => sync(b.path(), &cb, a.path(), &ca, false),
    };
    let t = now() - AGO;
    write(a.path(), FAVORITES, AGREED, t);
    write(b.path(), FAVORITES, AGREED, t);
    // One sync, whoever calls: both note what was agreed.
    sync_from(true).unwrap();

    let list = a.path().join(FAVORITES);
    damage(&list);
    let damaged = standing(&list);
    let grown = [AGREED, b"gb/Zelda\n"].concat();
    write(b.path(), FAVORITES, &grown, t + 10);
    write(a.path(), "Saves/GBA/Emerald.sav", b"from A", t);
    write(b.path(), "Saves/GB/Tetris.sav", b"from B", t);
    let out = sync_from(broken_calls);
    let left = read(b.path(), FAVORITES).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&left),
        String::from_utf8_lossy(&grown),
        "the other console's list, {said}"
    );
    out.unwrap();
    assert_eq!(standing(&list), damaged, "written over, {said}");
    // The rest of the sync went on.
    assert_eq!(read(b.path(), "Saves/GBA/Emerald.sav").unwrap(), b"from A");
    assert_eq!(read(a.path(), "Saves/GB/Tetris.sav").unwrap(), b"from B");

    // Read again, as it was: what the other console added meanwhile was not taken away here.
    match damaged.0 {
        true => std::fs::remove_dir(&list).unwrap(),
        false => std::fs::remove_file(&list).unwrap(),
    }
    write(a.path(), FAVORITES, b"gba/Emerald\n", t + 20);
    sync_from(mended_calls).unwrap();
    for root in [a.path(), b.path()] {
        let mut now: Vec<String> = String::from_utf8(read(root, FAVORITES).unwrap())
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        now.sort();
        assert_eq!(now, ["gb/Zelda", "gba/Emerald"], "once mended, {said}");
    }
}

fn whichever_calls(damage: fn(&Path)) {
    for broken_calls in [false, true] {
        for mended_calls in [true, false] {
            a_list_not_read(damage, broken_calls, mended_calls);
        }
    }
}

#[test]
fn a_folder_in_place_of_a_list_empties_no_console() {
    whichever_calls(a_folder);
}

#[test]
fn a_list_past_its_bound_empties_no_console() {
    whichever_calls(past_its_bound);
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_list_empties_no_console() {
    whichever_calls(a_link);
}

/// A list the player did delete still takes its lines away on the other console.
#[test]
fn a_deleted_list_still_goes_on_both() {
    for a_calls in [true, false] {
        let group = proto::random::<32>();
        let (a, ca) = card(group, "aaaa0001");
        let (b, cb) = card(group, "bbbb0002");
        write(a.path(), FAVORITES, AGREED, now() - AGO);
        sync(a.path(), &ca, b.path(), &cb, false).unwrap();
        assert_eq!(read(b.path(), FAVORITES).unwrap(), AGREED);
        std::fs::remove_file(a.path().join(FAVORITES)).unwrap();
        match a_calls {
            true => sync(a.path(), &ca, b.path(), &cb, false).unwrap(),
            false => sync(b.path(), &cb, a.path(), &ca, false).unwrap(),
        };
        assert_eq!(read(b.path(), FAVORITES).unwrap(), b"");
    }
}

/// Saved in ANSI on a PC: neither rewritten with broken accents, nor in the way of the saves.
#[test]
fn a_list_that_is_not_utf_8_is_left_as_it_is() {
    for a_calls in [true, false] {
        let group = proto::random::<32>();
        let (a, ca) = card(group, "aaaa0001");
        let (b, cb) = card(group, "bbbb0002");
        let ansi = b"gba/Pok\xe9mon\n";
        write(a.path(), FAVORITES, ansi, now() - AGO);
        write(b.path(), FAVORITES, AGREED, now() - AGO);
        write(a.path(), "Saves/GBA/Emerald.sav", b"from A", now() - AGO);
        let out = match a_calls {
            true => sync(a.path(), &ca, b.path(), &cb, false),
            false => sync(b.path(), &cb, a.path(), &ca, false),
        };
        assert!(out.is_ok(), "a calls: {a_calls}: {out:?}");
        assert_eq!(read(a.path(), FAVORITES).unwrap(), ansi);
        assert_eq!(read(b.path(), FAVORITES).unwrap(), AGREED);
        assert_eq!(read(b.path(), "Saves/GBA/Emerald.sav").unwrap(), b"from A");
    }
}

/// An older console knows nothing of lists left out: it is told the list is there, then that it
/// cannot have it, and stops before it takes it for a deleted one.
#[test]
fn an_older_caller_is_not_told_that_the_list_is_gone() {
    use std::io::{BufRead, BufReader, Write};
    let group = proto::random::<32>();
    let (b, cb) = card(group, "bbbb0002");
    write(b.path(), FAVORITES, AGREED, now() - AGO);
    a_folder(&b.path().join(FAVORITES));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (root, conf) = (b.path().to_path_buf(), cb.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &root, &conf, false)
    });
    let stream = TcpStream::connect(addr).unwrap();
    let mut w = stream.try_clone().unwrap();
    let mut r = BufReader::new(stream);
    let mut line = || {
        let mut l = String::new();
        r.read_line(&mut l).unwrap();
        l.trim_end().to_string()
    };
    let mine = proto::random::<16>();
    writeln!(w, "{} SYNC aaaa0001 {}", proto::MAGIC, proto::hex(&mine)).unwrap();
    let theirs: [u8; 16] = proto::unhex(line().split(' ').nth(2).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let proof = proto::proof(&group, "c", &mine, &theirs);
    writeln!(w, "{}", proto::hex(&proof)).unwrap();
    assert_eq!(line(), "GO");
    writeln!(w, "LIST").unwrap();
    let (path, _) = files::parse_manifest_line(&line()).expect("the list was not named");
    assert_eq!(path, FAVORITES);
    assert_eq!(line(), "END");
    writeln!(w, "GET {FAVORITES}").unwrap();
    assert_eq!(line(), "NONE");
    writeln!(w, "PUT 1 5 {FAVORITES}\ngb/X").unwrap();
    assert_eq!(line(), "NO", "written over");
    writeln!(w, "BYE").unwrap();
    server.join().unwrap().unwrap();
    assert!(b.path().join(FAVORITES).is_dir());
}
