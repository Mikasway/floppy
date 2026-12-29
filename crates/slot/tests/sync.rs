use slot::sync::conf::SyncConf;
use slot::sync::files::{self, merge_lines};
use slot::sync::proto;
use slot::sync::session::{self, Failure};
use std::io::{BufRead, BufReader, Write};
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
        "Config/status.txt",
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

/// Mine first, in their order, then theirs that are new; a line said twice counts once.
#[test]
fn lines_merge_in_order_and_once() {
    let mine = "\u{feff}gba/C\r\n gba/A \ngba/C\n\ngba/B\n";
    let theirs = "gba/E\ngba/B\ngba/D\ngba/E\ngba/A\n";
    assert_eq!(
        merge_lines(Some("gba/D\ngba/D\ngba/A\n"), Some(mine), Some(theirs)),
        "gba/C\ngba/A\ngba/B\ngba/E\n"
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
    let (b, conf) = (b.to_path_buf(), cb.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &b, &conf, busy)
    });
    let out = session::call(TcpStream::connect(addr).unwrap(), a, ca, &cb.id);
    let _ = server.join().unwrap();
    out
}

/// An older console still pushes and deletes its manual collections. This one answers OK
/// without touching `Collections/`, so the older console's sync goes on to `Config/` and `Saves/`.
#[test]
fn an_older_caller_syncs_on_past_its_collections() {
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

/// Two consoles that agree on one PSP save of two files, as at `t`.
fn a_psp_save_on_both(t: u64) -> ((tempfile::TempDir, SyncConf), (tempfile::TempDir, SyncConf)) {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    write(a.path(), PSP_DATA, b"data, start", t);
    write(a.path(), PSP_PARAM, b"param, start", t);
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    ((a, ca), (b, cb))
}

const PSP_DATA: &str = "Saves/PSP/SAVEDATA/ULES00001SAVE/DATA.BIN";
const PSP_PARAM: &str = "Saves/PSP/SAVEDATA/ULES00001SAVE/PARAM.SFO";

#[test]
fn a_psp_save_changed_on_both_comes_whole_from_one_console() {
    // Whichever of the two calls.
    for a_calls in [true, false] {
        let t = now() - AGO;
        let ((a, ca), (b, cb)) = a_psp_save_on_both(t);
        write(a.path(), PSP_DATA, b"data, A", t + 10);
        write(a.path(), PSP_PARAM, b"param, A", t + 10);
        write(b.path(), PSP_PARAM, b"param, B", t + 20);
        if a_calls {
            sync(a.path(), &ca, b.path(), &cb, false).unwrap();
        } else {
            sync(b.path(), &cb, a.path(), &ca, false).unwrap();
        }
        for root in [a.path(), b.path()] {
            assert_eq!(read(root, PSP_PARAM).unwrap(), b"param, B");
            assert_eq!(read(root, PSP_DATA).unwrap(), b"data, start");
        }
        let kept = a.path().join(files::BACKUPS).join(files::day(now()));
        assert_eq!(read(&kept, PSP_DATA).unwrap(), b"data, A");
        assert_eq!(read(&kept, PSP_PARAM).unwrap(), b"param, A");
    }
}

#[test]
fn a_psp_save_changed_on_one_console_goes_to_the_other() {
    let t = now() - AGO;
    let ((a, ca), (b, cb)) = a_psp_save_on_both(t);
    write(b.path(), PSP_DATA, b"data, B", t + 10);
    write(b.path(), PSP_PARAM, b"param, B", t + 10);
    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!((out.pulled, out.pushed, out.conflicts), (2, 0, 0));
    for root in [a.path(), b.path()] {
        assert_eq!(read(root, PSP_DATA).unwrap(), b"data, B");
        assert_eq!(read(root, PSP_PARAM).unwrap(), b"param, B");
    }
}

#[test]
fn two_psp_saves_changed_each_on_its_console_both_arrive() {
    let other = "Saves/PSP/SAVEDATA/ULES00001SAVE2/DATA.BIN";
    let t = now() - AGO;
    let ((a, ca), (b, cb)) = a_psp_save_on_both(t);
    write(a.path(), other, b"second, start", t);
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    write(a.path(), PSP_DATA, b"data, A", t + 10);
    write(b.path(), other, b"second, B", t + 20);
    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(out.conflicts, 0);
    for root in [a.path(), b.path()] {
        assert_eq!(read(root, PSP_DATA).unwrap(), b"data, A");
        assert_eq!(read(root, other).unwrap(), b"second, B");
    }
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

// ------------------------------------------------------------------- a save that is not read

const TETRIS: &str = "Saves/GB/Tetris.sav";

/// Nothing opens `path` until what comes back is dropped. `None` when that cannot be had here
/// (root reads everything).
#[cfg(windows)]
fn unreadable(path: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut alone = std::fs::File::options();
    Some(alone.read(true).share_mode(0).open(path).unwrap())
}

#[cfg(unix)]
struct Unreadable(std::path::PathBuf, std::fs::Permissions);

#[cfg(unix)]
impl Drop for Unreadable {
    fn drop(&mut self) {
        std::fs::set_permissions(&self.0, self.1.clone()).unwrap();
    }
}

#[cfg(unix)]
fn unreadable(path: &Path) -> Option<Unreadable> {
    use std::os::unix::fs::PermissionsExt;
    let was = std::fs::metadata(path).unwrap().permissions();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o0)).unwrap();
    let held = Unreadable(path.to_path_buf(), was);
    let read = std::fs::read(path).is_ok() || std::fs::read_dir(path).is_ok();
    if read {
        // Not eprintln: that one is only shown when the test fails.
        let mut err = std::io::stderr();
        let path = path.display();
        let _ = writeln!(err, "NOT PROVEN, this user reads everything: {path}");
    }
    (!read).then_some(held)
}

/// `a` cannot read `locked`, that `b` has too: nothing moves. Once it reads, all of it does.
fn nothing_moves_while_not_read(locked: &str) {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    let t = now() - AGO;
    write(a.path(), TETRIS, b"start", t);
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    write(b.path(), TETRIS, b"later", t + 60);
    write(b.path(), "Saves/ATARI/Pong.sav", b"pong", t);
    write(a.path(), "Saves/ATARI/Combat.sav", b"combat", t);

    let Some(held) = unreadable(&a.path().join(locked)) else {
        return;
    };
    let out = sync(a.path(), &ca, b.path(), &cb, false);
    drop(held);
    assert!(matches!(out, Err(Failure::Unread)), "{out:?}");
    assert_eq!(read(a.path(), TETRIS).unwrap(), b"start");
    assert_eq!(read(a.path(), "Saves/ATARI/Pong.sav"), None);
    assert_eq!(read(b.path(), "Saves/ATARI/Combat.sav"), None);

    let out = sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    assert_eq!(out.conflicts, 0, "what was agreed is still known");
    assert_eq!(read(a.path(), TETRIS).unwrap(), b"later");
    assert_eq!(read(a.path(), "Saves/ATARI/Pong.sav").unwrap(), b"pong");
}

#[test]
fn a_save_not_read_here_stops_the_sync_before_anything_moves() {
    nothing_moves_while_not_read(TETRIS);
}

#[cfg(unix)]
#[test]
fn a_folder_not_read_here_stops_the_sync_before_anything_moves() {
    nothing_moves_while_not_read("Saves/GB");
}

/// The save stops the sync, once both consoles have forgotten what was agreed for the list: taken
/// away to mend it, it is not taken for a list that was emptied.
#[test]
fn a_list_and_a_save_not_read_together_lose_nothing() {
    const LIST: &str = "Config/favorites.txt";
    for a_calls in [true, false] {
        let group = proto::random::<32>();
        let (a, ca) = card(group, "aaaa0001");
        let (b, cb) = card(group, "bbbb0002");
        let t = now() - AGO;
        write(a.path(), TETRIS, b"mine", t);
        write(a.path(), LIST, b"gb/Tetris\n", t);
        sync(a.path(), &ca, b.path(), &cb, false).unwrap();

        std::fs::remove_file(a.path().join(LIST)).unwrap();
        std::fs::create_dir(a.path().join(LIST)).unwrap();
        let Some(held) = unreadable(&a.path().join(TETRIS)) else {
            return;
        };
        let out = sync(a.path(), &ca, b.path(), &cb, false);
        drop(held);
        assert!(matches!(out, Err(Failure::Unread)), "{out:?}");

        std::fs::remove_dir(a.path().join(LIST)).unwrap();
        match a_calls {
            true => sync(a.path(), &ca, b.path(), &cb, false),
            false => sync(b.path(), &cb, a.path(), &ca, false),
        }
        .unwrap();
        for root in [a.path(), b.path()] {
            assert_eq!(read(root, LIST).unwrap(), b"gb/Tetris\n", "{a_calls}");
        }
    }
}

/// The card takes both names for the same save.
#[test]
fn a_save_not_read_here_is_known_under_another_case() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    write(a.path(), TETRIS, b"mine", now() - AGO);
    write(b.path(), "Saves/gb/tetris.sav", b"theirs", now());
    let Some(held) = unreadable(&a.path().join(TETRIS)) else {
        return;
    };
    let out = sync(a.path(), &ca, b.path(), &cb, false);
    drop(held);
    assert!(matches!(out, Err(Failure::Unread)), "{out:?}");
    assert_eq!(read(a.path(), TETRIS).unwrap(), b"mine");
    assert!(files::within("Saves/GB", "Saves/gb/tetris.sav"));
    assert!(!files::within("Saves/GB", "Saves/gba/tetris.sav"));
}

/// Agreed once, taken away there, not read here for one sync: it is not taken for one that is
/// gone from both, and goes back as soon as it reads.
#[test]
fn a_save_not_read_here_and_gone_there_is_only_skipped() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    let t = now() - AGO;
    write(a.path(), TETRIS, b"mine", t);
    sync(a.path(), &ca, b.path(), &cb, false).unwrap();
    for a_calls in [true, false] {
        let both = || match a_calls {
            true => sync(a.path(), &ca, b.path(), &cb, false),
            false => sync(b.path(), &cb, a.path(), &ca, false),
        };
        std::fs::remove_file(b.path().join(TETRIS)).unwrap();
        let other = format!("Saves/GBA/{a_calls}.sav");
        write(b.path(), &other, b"other", t);
        let Some(held) = unreadable(&a.path().join(TETRIS)) else {
            return;
        };
        both().unwrap();
        drop(held);
        assert_eq!(read(a.path(), &other).unwrap(), b"other");
        assert_eq!(read(a.path(), TETRIS).unwrap(), b"mine");
        assert_eq!(read(b.path(), TETRIS), None);
        both().unwrap();
        assert_eq!(read(a.path(), TETRIS).unwrap(), b"mine");
        assert_eq!(read(b.path(), TETRIS).unwrap(), b"mine");
    }
}

/// One end of a sync, played line by line.
struct Hand {
    r: BufReader<TcpStream>,
    w: TcpStream,
}

impl Hand {
    fn new(w: TcpStream) -> Hand {
        let r = BufReader::new(w.try_clone().unwrap());
        Hand { r, w }
    }

    fn line(&mut self) -> String {
        let mut l = String::new();
        self.r.read_line(&mut l).unwrap();
        l.trim_end().to_string()
    }

    fn say(&mut self, line: &str) {
        self.w.write_all(format!("{line}\n").as_bytes()).unwrap();
    }

    /// The nonce, word `at` of the line that comes.
    fn nonce(&mut self, at: usize) -> [u8; 16] {
        let hex = self.line().split(' ').nth(at).unwrap().to_string();
        proto::unhex(&hex).unwrap().try_into().unwrap()
    }

    /// `aaaa0001`, that calls.
    fn calling(stream: TcpStream, group: &[u8; 32]) -> Hand {
        let mut hand = Hand::new(stream);
        let mine = proto::random::<16>();
        let nonce = proto::hex(&mine);
        hand.say(&format!("{} SYNC aaaa0001 {nonce}", proto::MAGIC));
        let theirs = hand.nonce(2);
        hand.say(&proto::hex(&proto::proof(group, "c", &mine, &theirs)));
        assert_eq!(hand.line(), "GO");
        hand
    }

    /// `bbbb0002`, that is called.
    fn called(stream: TcpStream, group: &[u8; 32]) -> Hand {
        let mut hand = Hand::new(stream);
        let theirs = hand.nonce(3);
        let mine = proto::random::<16>();
        let proof = proto::hex(&proto::proof(group, "s", &theirs, &mine));
        hand.say(&format!("OK bbbb0002 {} {proof}", proto::hex(&mine)));
        hand.line();
        hand.say("GO");
        hand
    }
}

/// Skipped, then read again by the time the sync is noted: it is not noted as agreed.
#[test]
fn a_save_skipped_by_the_caller_is_not_agreed() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    write(a.path(), TETRIS, b"mine", now() - AGO);
    let Some(held) = unreadable(&a.path().join(TETRIS)) else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let root = a.path().to_path_buf();
    let caller = std::thread::spawn(move || session::call(to, &root, &ca, "bbbb0002"));
    let mut hand = Hand::called(listener.accept().unwrap().0, &group);
    assert_eq!(hand.line(), "LIST");
    hand.say("END");
    assert_eq!(hand.line(), "BASE");
    drop(held);
    hand.say("OK");
    assert_eq!(hand.line(), "CHOICES");
    hand.say("NO");
    caller.join().unwrap().unwrap();
    assert!(!files::read_base(a.path(), "bbbb0002").contains_key(TETRIS));
}

#[test]
fn a_save_not_read_where_it_is_called_is_not_agreed() {
    let group = proto::random::<32>();
    let (b, cb) = card(group, "bbbb0002");
    write(b.path(), TETRIS, b"mine", now() - AGO);
    let Some(held) = unreadable(&b.path().join(TETRIS)) else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let root = b.path().to_path_buf();
    let called = std::thread::spawn(move || {
        session::answer(listener.accept().unwrap().0, &root, &cb, false)
    });
    let mut hand = Hand::calling(to, &group);
    hand.say("LIST");
    assert_eq!(hand.line(), "END");
    drop(held);
    hand.say("BASE");
    assert_eq!(hand.line(), "OK");
    hand.say("BYE");
    called.join().unwrap().unwrap();
    assert!(!files::read_base(b.path(), "aaaa0001").contains_key(TETRIS));
}

/// Not read when the caller asked what is here, and read again when it pushes its own.
#[test]
fn a_save_not_read_where_it_is_pushed_is_not_replaced() {
    let group = proto::random::<32>();
    let (b, cb) = card(group, "bbbb0002");
    write(b.path(), TETRIS, b"mine", now() - AGO);
    let Some(held) = unreadable(&b.path().join(TETRIS)) else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let root = b.path().to_path_buf();
    let called = std::thread::spawn(move || {
        session::answer(listener.accept().unwrap().0, &root, &cb, false)
    });
    let mut hand = Hand::calling(to, &group);
    hand.say("LIST");
    assert_eq!(hand.line(), "END", "said to another console");
    drop(held);
    hand.say(&format!("PUT 1 5 {TETRIS}\nolder"));
    assert_eq!(hand.line(), "NO");
    hand.say("BYE");
    called.join().unwrap().unwrap();
    assert_eq!(read(b.path(), TETRIS).unwrap(), b"mine");
}

/// `bbbb0002` waits for one call.
fn waiting(
    root: &Path,
    conf: SyncConf,
) -> (
    TcpStream,
    std::thread::JoinHandle<Result<session::Outcome, Failure>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let root = root.to_path_buf();
    let called = std::thread::spawn(move || {
        session::answer(listener.accept().unwrap().0, &root, &conf, false)
    });
    (to, called)
}

/// The caller stops at a save it cannot read: the console it called does not take it for done.
#[test]
fn a_sync_given_up_by_the_caller_is_not_done_where_it_is_called() {
    let group = proto::random::<32>();
    let (a, ca) = card(group, "aaaa0001");
    let (b, cb) = card(group, "bbbb0002");
    write(a.path(), TETRIS, b"mine", now() - AGO);
    write(b.path(), TETRIS, b"theirs", now());
    let Some(held) = unreadable(&a.path().join(TETRIS)) else {
        return;
    };
    let (to, called) = waiting(b.path(), cb);
    let out = session::call(to, a.path(), &ca, "bbbb0002");
    drop(held);
    assert!(matches!(out, Err(Failure::Unread)), "{out:?}");
    let answered = called.join().unwrap();
    assert!(answered.is_err(), "{answered:?}");
}

/// Only BYE ends a sync that is done: not the end of the link, a line cut short or no text.
#[test]
fn a_sync_that_ends_without_bye_is_not_done() {
    let group = proto::random::<32>();
    for last in [&b""[..], b"BYE", b"BY\xe9\n"] {
        let (b, cb) = card(group, "bbbb0002");
        let (to, called) = waiting(b.path(), cb);
        let mut hand = Hand::calling(to, &group);
        hand.say("LIST");
        assert_eq!(hand.line(), "END");
        hand.w.write_all(last).unwrap();
        drop(hand);
        let answered = called.join().unwrap();
        assert!(answered.is_err(), "{last:?}: {answered:?}");
    }
}

// ------------------------------------------------------------------- an image that is not read

const BADGES: &str = "Saves/RetroAchievements/0123abcd/badges";

/// `a` cannot read `locked`, an achievement image or the folder of them: the image stays as it is
/// on both, and all the rest passes. Once it reads, the newer one is on both, whoever calls.
fn the_rest_passes(locked: &str, a_calls: bool) {
    for a_calls_next in [true, false] {
        let group = proto::random::<32>();
        let (a, ca) = card(group, "aaaa0001");
        let (b, cb) = card(group, "bbbb0002");
        let both = |a_calls| match a_calls {
            true => sync(a.path(), &ca, b.path(), &cb, false),
            false => sync(b.path(), &cb, a.path(), &ca, false),
        };
        let t = now() - AGO;
        let badge = format!("{BADGES}/12345.png");
        write(a.path(), &badge, b"here", t);
        write(b.path(), &badge, b"there", t + 60);
        // One is sorted before the image, the other after.
        write(a.path(), TETRIS, b"tetris", t);
        write(b.path(), "Saves/SNES/Zelda.sav", b"zelda", t);

        let Some(held) = unreadable(&a.path().join(locked)) else {
            return;
        };
        let out = both(a_calls);
        drop(held);
        assert!(out.is_ok(), "{out:?}");
        assert_eq!(read(a.path(), &badge).unwrap(), b"here");
        assert_eq!(read(b.path(), &badge).unwrap(), b"there");
        assert_eq!(read(a.path(), "Saves/SNES/Zelda.sav").unwrap(), b"zelda");
        assert_eq!(read(b.path(), TETRIS).unwrap(), b"tetris");

        both(a_calls_next).unwrap();
        for root in [a.path(), b.path()] {
            let got = read(root, &badge).unwrap();
            assert_eq!(got, b"there", "then a calls: {a_calls_next}");
        }
    }
}

#[test]
fn an_image_not_read_where_it_calls_stops_nothing() {
    the_rest_passes(&format!("{BADGES}/12345.png"), true);
}

#[test]
fn an_image_not_read_where_it_is_called_stops_nothing() {
    the_rest_passes(&format!("{BADGES}/12345.png"), false);
}

#[cfg(unix)]
#[test]
fn a_folder_of_images_not_read_where_it_calls_stops_nothing() {
    the_rest_passes(BADGES, true);
}

#[cfg(unix)]
#[test]
fn a_folder_of_images_not_read_where_it_is_called_stops_nothing() {
    the_rest_passes(BADGES, false);
}

#[test]
fn only_the_images_are_a_cache() {
    for yes in ["", "/12345.png", "/slotgame_067895.png"] {
        assert!(files::cache(&format!("{BADGES}{yes}")), "{yes}");
    }
    for no in [
        "Saves/RetroAchievements/0123abcd",
        "Saves/RetroAchievements/0123abcd/unlocks.json",
        "Saves/RetroAchievements/0123abcd/library.json",
        "Saves/PSP/SAVEDATA/badges/DATA.BIN",
        TETRIS,
    ] {
        assert!(!files::cache(no), "{no}");
    }
}
