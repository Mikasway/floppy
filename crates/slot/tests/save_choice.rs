//! A save replaced by another console's after both played is noted, with where it went, for the
//! player to choose at the next launch of that game.

use slot::save_backup;
use slot::save_choice::settle::{settle, Pick};
use slot::save_choice::{forget_path, pending, store, Choice};
use slot::sync::conf::SyncConf;
use slot::sync::session::{self, Failure};
use slot::sync::{files, proto};
use slot_store::{Cart, Core, Platform, StateRing};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EMERALD: &str = "Saves/GBA/Emerald.sav";
const DATA: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/DATA.BIN";
const PARAM: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/PARAM.SFO";

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap().as_secs()
}

/// A console and its card.
struct Console {
    card: tempfile::TempDir,
    conf: SyncConf,
}

impl Console {
    fn root(&self) -> &Path {
        self.card.path()
    }

    fn write(&self, path: &str, bytes: &[u8], mtime: u64) {
        let p = self.root().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime))
            .unwrap();
    }

    fn read(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.root().join(path)).unwrap()
    }

    fn notes(&self) -> Vec<Choice> {
        store::load(self.root())
    }

    /// The files of a note as they were here: path and bytes.
    fn kept(&self, choice: &Choice) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = choice
            .files
            .iter()
            .map(|a| (a.path.clone(), self.read(&a.copy)))
            .collect();
        all.sort();
        all
    }
}

/// Salon (`aaaa0001`) and Chambre (`bbbb0002`), that know each other.
fn two() -> (Console, Console) {
    let group = proto::random::<32>();
    let console = |id: &str, other: &str, name: &str| {
        let mut conf = SyncConf {
            id: id.to_string(),
            group: Some(group),
            peers: Vec::new(),
        };
        conf.meet(other, name);
        let card = tempfile::tempdir().unwrap();
        Console { card, conf }
    };
    (
        console("aaaa0001", "bbbb0002", "Chambre"),
        console("bbbb0002", "aaaa0001", "Salon"),
    )
}

/// One sync: `a` calls `b`.
fn sync(a: &Console, b: &Console) -> Result<session::Outcome, Failure> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (root, conf) = (b.root().to_path_buf(), b.conf.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &root, &conf, false)
    });
    let to = TcpStream::connect(addr).unwrap();
    let out = session::call(to, a.root(), &a.conf, &b.conf.id);
    let _ = server.join().unwrap();
    out
}

fn cart(platform: Platform, stem: &str, rom: &str) -> Cart {
    Cart {
        platform,
        stem: stem.to_string(),
        rom: rom.into(),
        label: None,
        title: stem.to_string(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn emerald() -> Cart {
    cart(Platform::Gba, "Emerald", "Games/GBA/Emerald.gba")
}

/// Both had `start`, then `loser` played, and `winner` after it.
fn both_played(loser: &Console, winner: &Console) {
    let t = now() - 1000;
    loser.write(EMERALD, b"start", t);
    sync(loser, winner).unwrap();
    loser.write(EMERALD, b"loser", t + 10);
    winner.write(EMERALD, b"winner", t + 20);
}

fn one_note(c: &Console) -> Choice {
    let mut notes = c.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    notes.remove(0)
}

fn the_replaced_console_notes_it(caller_loses: bool) {
    let (a, b) = two();
    let (loser, winner) = if caller_loses { (&a, &b) } else { (&b, &a) };
    both_played(loser, winner);
    sync(&a, &b).unwrap();
    assert_eq!(loser.read(EMERALD), b"winner");
    let choice = one_note(loser);
    assert_eq!(choice.game, EMERALD);
    assert_eq!(choice.from, winner.conf.id);
    assert_eq!(choice.from_name, loser.conf.peers[0].name);
    assert!((now() - 1000..now() - 900).contains(&choice.mine_time));
    assert_eq!(
        loser.kept(&choice),
        [(EMERALD.to_string(), b"loser".to_vec())]
    );
    assert_eq!(pending(loser.root(), &emerald()), Some(choice));
    let ruby = cart(Platform::Gba, "Ruby", "Games/GBA/Ruby.gba");
    assert_eq!(pending(loser.root(), &ruby), None);
    assert!(winner.notes().is_empty(), "nothing was replaced there");
}

#[test]
fn a_save_replaced_where_it_calls_is_noted() {
    the_replaced_console_notes_it(true);
}

#[test]
fn a_save_replaced_where_it_is_called_is_noted() {
    the_replaced_console_notes_it(false);
}

#[test]
fn a_first_sync_notes_what_it_replaces() {
    for a_loses in [true, false] {
        let (a, b) = two();
        let t = now() - 1000;
        a.write(EMERALD, b"on a", if a_loses { t } else { t + 50 });
        b.write(EMERALD, b"on b", t + 20);
        sync(&a, &b).unwrap();
        let (loser, winner) = if a_loses { (&a, &b) } else { (&b, &a) };
        one_note(loser);
        assert!(winner.notes().is_empty());
    }
}

#[test]
fn a_save_changed_on_one_console_is_not_asked_about() {
    for a_plays in [true, false] {
        let (a, b) = two();
        let t = now() - 1000;
        a.write(EMERALD, b"start", t);
        a.write(DATA, b"start", t);
        a.write(PARAM, b"start", t);
        sync(&a, &b).unwrap();
        let played = if a_plays { &a } else { &b };
        played.write(EMERALD, b"played", t + 10);
        played.write(DATA, b"played", t + 10);
        sync(&a, &b).unwrap();
        assert_eq!(a.read(EMERALD), b"played");
        assert_eq!(b.read(EMERALD), b"played");
        assert!(a.notes().is_empty() && b.notes().is_empty());
    }
}

/// The link dropped in the middle of a folder: what had come is not a save played here.
#[test]
fn a_folder_that_comes_in_two_syncs_is_not_asked_about() {
    for a_plays in [true, false] {
        let (a, b) = two();
        let (played, other) = if a_plays { (&a, &b) } else { (&b, &a) };
        let t = now() - 1000;
        played.write(DATA, b"start", t);
        played.write(PARAM, b"start", t);
        sync(&a, &b).unwrap();
        played.write(DATA, b"played", t + 10);
        played.write(PARAM, b"played", t + 10);
        files::put(other.root(), DATA, b"played", t + 10).unwrap();
        sync(&a, &b).unwrap();
        assert_eq!(other.read(PARAM), b"played");
        assert!(a.notes().is_empty() && b.notes().is_empty());
    }
}

#[test]
fn the_copy_waits_for_the_player_whatever_syncs_after() {
    let (a, b) = two();
    both_played(&a, &b);
    a.write(EMERALD, b"first of the day", now() - 995);
    sync(&a, &b).unwrap();
    let choice = one_note(&a);
    for n in 0..20u64 {
        b.write(EMERALD, format!("later {n}").as_bytes(), now() - 900 + n);
        sync(&a, &b).unwrap();
    }
    assert_eq!(a.read(EMERALD), b"later 19");
    assert_eq!(a.kept(&choice)[0].1, b"first of the day");
    assert_eq!(pending(a.root(), &emerald()), Some(choice));
}

#[test]
fn a_copy_waiting_is_spared_and_the_others_still_go() {
    let (a, b) = two();
    let t = now() - 1000;
    a.write(EMERALD, b"start", t);
    // Older than the one that is noted, so that it is not the first of its day.
    save_backup::keep(a.root(), files::BACKUPS, EMERALD).unwrap();
    a.write(EMERALD, b"mine", t + 10);
    b.write(EMERALD, b"theirs", t + 20);
    sync(&a, &b).unwrap();
    let choice = one_note(&a);
    for v in 0..30u8 {
        files::put(a.root(), EMERALD, &[v; 64], 0).unwrap();
    }
    assert_eq!(a.kept(&choice)[0].1, b"mine");
    let day = a.root().join(&choice.files[0].copy);
    let held = std::fs::read_dir(day.parent().unwrap()).unwrap().count();
    assert_eq!(held, slot::backup_purge::KEPT + 2);
}

#[test]
fn a_second_conflict_keeps_the_first_save_of_here() {
    let (a, b) = two();
    both_played(&a, &b);
    sync(&a, &b).unwrap();
    let first = one_note(&a);
    a.write(EMERALD, b"played on from theirs", now() - 500);
    b.write(EMERALD, b"theirs again", now() - 400);
    let mut b = b;
    b.conf.id = "cccc0003".to_string();
    let mut a = a;
    a.conf.meet("cccc0003", "Bureau");
    sync(&a, &b).unwrap();
    let choice = one_note(&a);
    assert_eq!(choice.files, first.files);
    assert_eq!(choice.mine_time, first.mine_time);
    assert_eq!(choice.from_name, "Bureau");
}

#[test]
fn the_resume_state_is_copied_before_it_is_set_aside() {
    for a_loses in [true, false] {
        let (a, b) = two();
        let (loser, winner) = if a_loses { (&a, &b) } else { (&b, &a) };
        both_played(loser, winner);
        let ring = |core| StateRing::new(loser.root(), Platform::Gba, core, "Emerald");
        ring(Core::Mgba).write_resume(b"in mgba").unwrap();
        ring(Core::Gpsp).write_resume(b"in gpsp").unwrap();
        sync(&a, &b).unwrap();
        assert!(!ring(Core::Mgba).has_resume());
        let choice = one_note(loser);
        let mut resumes: Vec<Vec<u8>> =
            choice.resumes.iter().map(|r| loser.read(&r.copy)).collect();
        resumes.sort();
        assert_eq!(resumes, [b"in gpsp", b"in mgba"]);
    }
}

#[test]
fn a_resume_state_that_cannot_be_copied_leaves_the_save() {
    let (a, b) = two();
    both_played(&a, &b);
    let ring = StateRing::new(a.root(), Platform::Gba, Core::Mgba, "Emerald");
    ring.write_resume(b"mine").unwrap();
    // A file where the folder of the copies of states goes.
    let day = a
        .root()
        .join(files::BACKUPS)
        .join(files::day(now()))
        .join("States");
    std::fs::create_dir_all(day.parent().unwrap()).unwrap();
    std::fs::write(&day, b"").unwrap();
    assert!(sync(&a, &b).is_err());
    assert_eq!(a.read(EMERALD), b"loser");
    assert!(ring.has_resume());
    assert_eq!(pending(a.root(), &emerald()), None);
}

#[test]
fn a_psp_game_of_three_folders_is_asked_about_once() {
    for a_loses in [true, false] {
        let (a, b) = two();
        let (loser, winner) = if a_loses { (&a, &b) } else { (&b, &a) };
        let t = now() - 1000;
        let folders = ["DATA", "OPTIONS", "SLOT2"];
        let file = |f: &str| format!("Saves/PSP/SAVEDATA/ULES00001{f}/DATA.BIN");
        for (n, f) in folders.iter().enumerate() {
            loser.write(&file(f), b"loser", t + n as u64);
            winner.write(&file(f), b"winner", t + 100);
        }
        sync(&a, &b).unwrap();
        let choice = one_note(loser);
        assert_eq!(choice.game, "Saves/PSP/SAVEDATA/ULES00001");
        assert_eq!(choice.mine_time, t + 2);
        let kept = loser.kept(&choice);
        let want: Vec<_> = folders
            .iter()
            .map(|f| (file(f), b"loser".to_vec()))
            .collect();
        assert_eq!(kept, want);
        let any = cart(Platform::Psp, "Any", "Games/PSP/Any.iso");
        assert_eq!(pending(loser.root(), &any), Some(choice));
    }
}

/// The note holds what was not replaced too: it may change before the player chooses. And what
/// was replaced first, before the file that tells both had played.
#[test]
fn a_folder_is_noted_whole() {
    const ICON: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/ICON0.PNG";
    for a_loses in [true, false] {
        let (a, b) = two();
        let (loser, winner) = if a_loses { (&a, &b) } else { (&b, &a) };
        let t = now() - 1000;
        for path in [DATA, PARAM, ICON] {
            loser.write(path, b"start", t);
        }
        sync(&a, &b).unwrap();
        // DATA.BIN passes first, and did not change on the losing side.
        loser.write(PARAM, b"loser", t + 10);
        winner.write(DATA, b"winner", t + 20);
        sync(&a, &b).unwrap();
        assert_eq!(loser.read(DATA), b"winner");
        assert_eq!(loser.read(PARAM), b"start");
        let want = [(DATA, "start"), (ICON, "start"), (PARAM, "loser")];
        let want = want.map(|(p, b)| (p.to_string(), b.as_bytes().to_vec()));
        assert_eq!(loser.kept(&one_note(loser)), want);
    }
}

#[test]
fn a_port_is_asked_about_at_its_own_launch() {
    const CONFIG: &str = "Saves/PORTS/blobbyvolley2/config.xml";
    let (a, b) = two();
    a.write(CONFIG, b"on a", now() - 1000);
    b.write(CONFIG, b"on b", now() - 900);
    sync(&a, &b).unwrap();
    let rom = "Games/PORTS/Blobby Volley 2.port";
    a.write(rom, b"blobbyvolley2\n", now());
    let blobby = |root: &Path| {
        cart(
            Platform::Port,
            "Blobby Volley 2",
            root.join(rom).to_str().unwrap(),
        )
    };
    let choice = one_note(&a);
    assert_eq!(choice.game, "Saves/PORTS/blobbyvolley2");
    assert_eq!(pending(a.root(), &blobby(a.root())), Some(choice));
    a.write(rom, b"another\n", now());
    assert_eq!(pending(a.root(), &blobby(a.root())), None);
}

#[test]
fn achievements_and_a_save_the_game_does_not_read_are_not_asked_about() {
    let (a, b) = two();
    let t = now() - 1000;
    let unlocks = "Saves/RetroAchievements/0123abcd/unlocks.json";
    a.write(unlocks, b"on a", t);
    b.write(unlocks, b"on b", t + 10);
    a.write(EMERALD, b"same", t);
    b.write(EMERALD, b"same", t);
    a.write("Saves/GBA/Emerald.srm", b"on a", t);
    b.write("Saves/GBA/Emerald.srm", b"on b", t + 10);
    sync(&a, &b).unwrap();
    assert_eq!(a.read(unlocks), b"on b");
    assert!(a.notes().is_empty());
}

#[test]
fn a_note_that_does_not_read_asks_nothing_and_loses_nothing() {
    let (a, b) = two();
    both_played(&a, &b);
    a.write(store::FILE, b"{ not a note", now());
    assert_eq!(pending(a.root(), &emerald()), None);
    sync(&a, &b).unwrap();
    assert_eq!(a.read(EMERALD), b"winner");
    assert_eq!(a.kept(&one_note(&a))[0].1, b"loser");
}

#[test]
fn a_note_of_a_newer_version_stops_no_sync() {
    let (a, b) = two();
    both_played(&a, &b);
    let newer = br#"{"version":2,"choices":[]}"#;
    a.write(store::FILE, newer, now());
    sync(&a, &b).unwrap();
    assert_eq!(a.read(EMERALD), b"winner");
    assert_eq!(a.read(store::FILE), newer);
    let kept = Path::new(files::BACKUPS)
        .join(files::day(now()))
        .join(EMERALD);
    assert_eq!(a.read(kept.to_str().unwrap()), b"loser");
}

#[test]
fn a_note_with_nothing_left_to_choose_goes() {
    // The same save again, then a copy taken away by hand.
    for same in [true, false] {
        let (a, b) = two();
        both_played(&a, &b);
        sync(&a, &b).unwrap();
        let choice = one_note(&a);
        match same {
            true => a.write(EMERALD, b"loser", now()),
            false => std::fs::remove_file(a.root().join(&choice.files[0].copy)).unwrap(),
        }
        assert_eq!(pending(a.root(), &emerald()), None);
        assert!(a.notes().is_empty());
    }
}

/// An older console calls: it sends `PUT` as it always did, and says nothing of a conflict.
#[test]
fn an_older_console_that_calls_changes_nothing_to_it() {
    let (a, b) = two();
    both_played(&b, &a);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (root, conf) = (b.root().to_path_buf(), b.conf.clone());
    let server = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &root, &conf, false)
    });
    let mut w = TcpStream::connect(addr).unwrap();
    let mut r = BufReader::new(w.try_clone().unwrap());
    let mut line = || {
        let mut l = String::new();
        r.read_line(&mut l).unwrap();
        l.trim_end().to_string()
    };
    let mine = proto::random::<16>();
    writeln!(w, "{} SYNC aaaa0001 {}", proto::MAGIC, proto::hex(&mine)).unwrap();
    let theirs = proto::unhex(line().split(' ').nth(2).unwrap()).unwrap();
    let proof = proto::proof(
        &a.conf.group.unwrap(),
        "c",
        &mine,
        &theirs.try_into().unwrap(),
    );
    writeln!(w, "{}", proto::hex(&proof)).unwrap();
    assert_eq!(line(), "GO");
    writeln!(w, "LIST").unwrap();
    while line() != "END" {}
    writeln!(w, "PUT {} 6 {EMERALD}", now()).unwrap();
    w.write_all(b"winner").unwrap();
    assert_eq!(line(), "OK");
    writeln!(w, "BASE\nBYE").unwrap();
    assert_eq!(line(), "OK");
    server.join().unwrap().unwrap();
    assert_eq!(b.kept(&one_note(&b))[0].1, b"loser");
}

// ------------------------------------------------------------------- what the player chose

const SLOT2: &str = "Saves/PSP/SAVEDATA/ULES00001SLOT2/DATA.BIN";

#[test]
fn the_save_of_here_comes_back_and_goes_to_the_other_console() {
    for a_loses in [true, false] {
        let (a, b) = two();
        let (loser, winner) = if a_loses { (&a, &b) } else { (&b, &a) };
        both_played(loser, winner);
        sync(&a, &b).unwrap();
        settle(loser.root(), EMERALD, Pick::Mine).unwrap();
        assert_eq!(loser.read(EMERALD), b"loser");
        assert!(loser.notes().is_empty());
        let restored = save_backup::RESTORE;
        assert_eq!(copy_of_today(loser, restored, EMERALD), b"winner");
        let out = sync(&a, &b).unwrap();
        assert_eq!(out.conflicts, 0);
        for c in [&a, &b] {
            assert_eq!(c.read(EMERALD), b"loser");
            assert!(c.notes().is_empty(), "chosen once, asked nowhere");
        }
        assert_eq!(copy_of_today(winner, files::BACKUPS, EMERALD), b"winner");
    }
}

fn copy_of_today(c: &Console, under: &str, path: &str) -> Vec<u8> {
    let copy = Path::new(under).join(files::day(now())).join(path);
    c.read(copy.to_str().unwrap())
}

#[test]
fn the_save_in_place_stays_when_it_is_chosen() {
    let (a, b) = two();
    both_played(&a, &b);
    sync(&a, &b).unwrap();
    let choice = one_note(&a);
    settle(a.root(), EMERALD, Pick::InPlace).unwrap();
    assert_eq!(a.read(EMERALD), b"winner");
    assert!(a.notes().is_empty());
    assert_eq!(a.kept(&choice)[0].1, b"loser");
}

#[test]
fn the_resume_state_comes_back_with_its_save() {
    let (a, b) = two();
    both_played(&a, &b);
    let ring = |core| StateRing::new(a.root(), Platform::Gba, core, "Emerald");
    ring(Core::Mgba).write_resume(b"mine").unwrap();
    sync(&a, &b).unwrap();
    // Played since, from the other save, on another core too.
    ring(Core::Mgba).write_resume(b"theirs").unwrap();
    ring(Core::Gpsp).write_resume(b"theirs").unwrap();
    settle(a.root(), EMERALD, Pick::Mine).unwrap();
    let resume = |core| ring(core).read_resume().unwrap();
    assert_eq!(resume(Core::Mgba).as_deref(), Some(&b"mine"[..]));
    assert_eq!(resume(Core::Gpsp), None, "it would undo the save");
    let theirs = "States/GBA/mgba/Emerald/resume.state";
    assert_eq!(copy_of_today(&a, save_backup::RESTORE, theirs), b"theirs");
}

/// A PSP game of two folders, both lost by the first console.
fn psp_lost() -> (Console, Console) {
    let (a, b) = two();
    let t = now() - 1000;
    for path in [DATA, PARAM, SLOT2] {
        a.write(path, b"loser", t);
        b.write(path, b"winner", t + 10);
    }
    sync(&a, &b).unwrap();
    (a, b)
}

#[test]
fn a_folder_that_does_not_all_come_back_is_left_as_it_was() {
    let (a, _b) = psp_lost();
    let choice = one_note(&a);
    // The last file has nowhere to go: a file is where its folder was.
    let dir = a.root().join(SLOT2).parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    assert!(settle(a.root(), &choice.game, Pick::Mine).is_err());
    assert_eq!(a.read(DATA), b"winner");
    assert_eq!(a.read(PARAM), b"winner");
    assert_eq!(one_note(&a), choice);
    std::fs::remove_file(&dir).unwrap();
    settle(a.root(), &choice.game, Pick::Mine).unwrap();
    for path in [DATA, PARAM, SLOT2] {
        assert_eq!(a.read(path), b"loser");
    }
}

#[test]
fn a_save_coming_back_when_the_console_went_off_is_ended_at_the_start() {
    let (a, _b) = psp_lost();
    let mut choice = one_note(&a);
    choice.back = true;
    store::save(a.root(), &[choice]).unwrap();
    a.write(DATA, b"loser", now());
    slot::root::ensure(a.root());
    for path in [DATA, PARAM, SLOT2] {
        assert_eq!(a.read(path), b"loser");
    }
    assert!(a.notes().is_empty());
    // Once: what is played after is not touched.
    a.write(DATA, b"played on", now());
    slot::root::ensure(a.root());
    assert_eq!(a.read(DATA), b"played on");
}

#[test]
fn a_choice_only_waiting_is_not_made_at_the_start() {
    let (a, _b) = psp_lost();
    let choice = one_note(&a);
    slot::root::ensure(a.root());
    assert_eq!(a.read(DATA), b"winner");
    assert_eq!(one_note(&a), choice);
}

/// The game reads the `.sav` first: a `.srm` put back beside it would not be seen.
#[test]
fn a_save_comes_back_where_the_game_reads_it() {
    let srm = "Saves/GBA/Emerald.srm";
    let (a, b) = two();
    a.write(srm, b"loser", now() - 1000);
    b.write(srm, b"winner", now() - 900);
    sync(&a, &b).unwrap();
    a.write(EMERALD, b"played since", now());
    settle(a.root(), srm, Pick::Mine).unwrap();
    assert_eq!(a.read(EMERALD), b"loser");
}

#[test]
fn a_save_put_there_since_is_the_choice() {
    let (a, b) = two();
    let ruby = "Saves/GBA/Ruby.srm";
    for path in [EMERALD, DATA, ruby] {
        a.write(path, b"loser", now() - 1000);
        b.write(path, b"winner", now() - 900);
    }
    sync(&a, &b).unwrap();
    assert_eq!(a.notes().len(), 3);
    let games = || -> Vec<String> { a.notes().into_iter().map(|c| c.game).collect() };
    forget_path(a.root(), "Saves/GBA/Other.sav");
    forget_path(a.root(), "States/GBA/mgba/Emerald/resume.state");
    assert_eq!(a.notes().len(), 3);
    // The other name of the same save, and any file of the game.
    forget_path(a.root(), "Saves/GBA/Ruby.sav");
    assert!(!games().contains(&ruby.to_string()));
    forget_path(a.root(), PARAM);
    assert_eq!(games(), [EMERALD]);
    forget_path(a.root(), EMERALD);
    assert!(a.notes().is_empty());
}
