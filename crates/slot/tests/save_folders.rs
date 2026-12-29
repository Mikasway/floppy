//! The saves made of several files, PSP, ports and Neo Geo: kept whole before anything changes
//! them, listed only so, and put back all together or not at all.

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::save_backup::whole::{self, begin, copies, end, played, KEPT, MOST};
use slot::save_choice::settle::{settle, Pick};
use slot::save_choice::{store, Aside, Choice};
use slot::save_restore::folders::Why;
use slot::save_restore::list::{give_back, list};
use slot::save_restore::Origin;
use slot::server::Server;
use slot::sync::conf::SyncConf;
use slot::sync::files::sha;
use slot::sync::{proto, session};
use slot_input::{Action, Btn};
use slot_store::{scan, write_slot_state, Cart, SlotState};
use slot_ui::{QuickRow, Toast};
use tempfile::TempDir;

const ROM: &str = "Games/PSP/Lumines.pbp";
const GAME: &str = "Saves/PSP/SAVEDATA/ULES00001";
const A: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN";
const B: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/B.BIN";
const C: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/C.BIN";
const SLOT2: &str = "Saves/PSP/SAVEDATA/ULES00001SLOT2/A.BIN";
const OTHER: &str = "Saves/PSP/SAVEDATA/ULES00002DATA/A.BIN";
const PEER: &str = "bbbb0002";

type Files = BTreeMap<String, Vec<u8>>;

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn read(root: &Path, path: &str) -> Vec<u8> {
    std::fs::read(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Every file under `dir`, by its path from there.
fn all(dir: &Path) -> Files {
    let mut out = Files::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for entry in std::fs::read_dir(at).into_iter().flatten() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => dirs.push(path),
                false => {
                    let name = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                    out.insert(name, std::fs::read(&path).unwrap());
                }
            }
        }
    }
    out
}

/// A PSP image that says it is `id`, and no more.
fn pbp(id: &str) -> Vec<u8> {
    let mut sfo = b"\0PSF\x01\x01\0\0".to_vec();
    for n in [36u32, 45, 1] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend([0, 0, 4, 2]);
    for n in [10u32, 10, 0] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend(format!("DISC_ID\0\0{id}\0").bytes());
    let mut out = b"\0PBP\0\0\x01\0".to_vec();
    for at in [40, 40 + sfo.len() as u32, 0, 0, 0, 0, 0, 0] {
        out.extend(at.to_le_bytes());
    }
    [out, sfo].concat()
}

/// Lumines on the card, its save of two files as played on `word`.
fn lumines(word: &str) -> TempDir {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), ROM, &pbp("ULES00001"));
    play(d.path(), word);
    d
}

fn play(root: &Path, word: &str) {
    for path in [A, B] {
        put(root, path, word.as_bytes());
    }
}

fn in_place(root: &Path) -> Vec<String> {
    [A, B].iter().map(|p| String::from_utf8(read(root, p)).unwrap()).collect()
}

fn cart_of(root: &Path) -> Cart {
    scan(root).unwrap().remove(0)
}

/// A change of all the save, as a sync that ends well makes it.
fn replaced(root: &Path, by: &str) {
    begin(root, whole::SYNC, PEER, GAME).unwrap();
    play(root, by);
    end(root, PEER);
}

/// What each copy of the list would put back, by the words in its files.
fn listed(root: &Path) -> Vec<(Origin, Vec<String>)> {
    let listed = list(root, &cart_of(root));
    listed.copies.iter().map(|copy| (copy.origin, words(root, &copy.id))).collect()
}

fn words(root: &Path, id: &str) -> Vec<String> {
    all(&root.join(id).join("Saves")).into_values().map(|b| String::from_utf8(b).unwrap()).collect()
}

fn two(word: &str) -> Vec<String> {
    vec![word.to_owned(); 2]
}

// ---------------------------------------------------------------------------- the screen

fn boot(root: &Path) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
    app_booting_at(root, CLOCK_IS_SET).0
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settled(a: &mut App) {
    let end = Instant::now() + Duration::from_secs(20);
    while a.copies_screen().is_some_and(|c| c.working()) {
        assert!(Instant::now() < end, "it never ends");
        std::thread::sleep(Duration::from_millis(2));
        a.update(1.0 / 60.0);
    }
}

fn open(a: &mut App) {
    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::System) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..QuickRow::KeptCopies.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    settled(a);
}

fn put_first_back(a: &mut App) {
    press(a, Btn::Down);
    press(a, Btn::A);
    settled(a);
}

/// The same screen and the same words as a cartridge, there and back again.
#[test]
fn a_save_of_several_files_goes_back_whole_and_the_one_replaced_heads_the_list() {
    let port = b"blobbyvolley2\n".to_vec();
    let psp = pbp("ULES00001");
    for (rom, body, files) in [
        (ROM, &psp, vec![A, B, SLOT2]),
        (
            "Games/PORTS/Blobby Volley 2.port",
            &port,
            vec!["Saves/PORTS/blobbyvolley2/.config/a.xml", "Saves/PORTS/blobbyvolley2/replays/one"],
        ),
        (
            "Games/NEOGEO/mslug.neo",
            &vec![0; 0x8000],
            vec!["Saves/NEOGEO/mslug.brm", "Saves/NEOGEO/mslug.mcr", "Saves/NEOGEO/mslug.nv", "Saves/NEOGEO/mslug.srm"],
        ),
    ] {
        let d = tmp_root_with_carts(&[]);
        let root = d.path();
        put(root, rom, body);
        put(root, "Saves/NEOGEO/mslug2.nv", b"another game");
        put(root, OTHER, b"another game");
        let word = |word: &str| files.iter().for_each(|f| put(root, f, format!("{word} {f}").as_bytes()));
        let is = |word: &str| files.iter().all(|f| read(root, f) == format!("{word} {f}").as_bytes());
        word("before");
        let game = whole::game_in(files[0]).unwrap();
        begin(root, whole::SYNC, PEER, &game).unwrap();
        word("now");
        end(root, PEER);
        for (goes_back, origin) in [("before", "Before a sync"), ("now", "Before put back")] {
            let mut a = boot(root);
            open(&mut a);
            let shown = a.copies_screen().and_then(|c| c.shown()).unwrap_or_else(|| panic!("{rom}: no list"));
            let names: Vec<&str> = shown.rows.iter().map(|r| r.name).collect();
            assert_eq!(names, ["In place", origin], "{rom}");
            assert!(shown.rows.iter().all(|r| r.date.is_some()), "{rom}");
            put_first_back(&mut a);
            assert_eq!(a.toast(), Some(Toast::SavePutBack), "{rom}");
            assert!(matches!(a.phase(), Phase::Shelf), "{rom}: the game is not started");
            assert!(is(goes_back), "{rom}");
            assert!(store::load(root).is_empty(), "{rom}: still under way");
        }
        assert_eq!(read(root, "Saves/NEOGEO/mslug2.nv"), b"another game");
        assert_eq!(read(root, OTHER), b"another game");
    }
}

/// What the player reads when there is nothing to list.
#[test]
fn a_game_with_nothing_to_list_says_why() {
    let big = |root: &Path| {
        put(root, A, b"x");
        std::fs::File::create(root.join(B)).unwrap().set_len(MOST).unwrap();
    };
    type Lay = fn(&Path);
    let nothing: Lay = |_| {};
    for (rom, body, lay, said) in [
        (ROM, pbp("ULES00001"), nothing, Toast::NoCopies),
        (ROM, pbp("ULES00001"), big, Toast::SaveTooBig),
        ("Games/PSP/Lumines.chd", b"MComprHD, and what follows it".to_vec(), nothing, Toast::SaveOfChd),
        ("Games/PSP/Lumines.iso", vec![0; 100], nothing, Toast::SaveNotKnown),
    ] {
        let d = tmp_root_with_carts(&[]);
        put(d.path(), rom, &body);
        lay(d.path());
        // Of a PSP game all the same.
        put(d.path(), OTHER, b"now");
        begin(d.path(), whole::SYNC, PEER, "Saves/PSP/SAVEDATA/ULES00002").unwrap();
        put(d.path(), OTHER, b"later");
        end(d.path(), PEER);
        let mut a = boot(d.path());
        open(&mut a);
        assert!(a.copies_screen().is_none(), "{rom}");
        assert_eq!(a.toast(), Some(said), "{rom}");
    }
}

/// `Backups` has them file by file: nothing says they are of one save.
#[test]
fn copies_made_file_by_file_are_never_listed() {
    let d = lumines("now");
    for under in ["sync", "web", "restore", "saves"] {
        for path in [A, B] {
            put(d.path(), &format!("Backups/{under}/2026-12-24/{path}"), b"before");
        }
    }
    assert!(listed(d.path()).is_empty());
    give_back(d.path(), &cart_of(d.path()), &format!("sync/2026-12-24/{A}")).unwrap_err();
    // But the ones a sync noted, all of them.
    let aside = |path: &str| Aside { path: path.into(), copy: format!("Backups/sync/2026-12-24/{path}") };
    let note = Choice {
        game: GAME.into(),
        from: PEER.into(),
        from_name: "Salon".into(),
        files: vec![aside(A), aside(B)],
        ..Choice::default()
    };
    store::save(d.path(), &[note]).unwrap();
    let copies = list(d.path(), &cart_of(d.path())).copies;
    assert_eq!(copies.len(), 1);
    give_back(d.path(), &cart_of(d.path()), &copies[0].id).unwrap();
    assert_eq!(in_place(d.path()), two("before"));
    assert!(store::load(d.path()).is_empty(), "it would still be asked");
    assert_eq!(listed(d.path()), [(Origin::Restore, two("now"))]);
    // One of its files gone, it is not whole.
    std::fs::remove_file(d.path().join(format!("Backups/sync/2026-12-24/{A}"))).unwrap();
    assert_eq!(listed(d.path()).len(), 1);
}

// ------------------------------------------------------------------------------ the sync

/// Whether one of the copies of `game` says it is still being replaced.
fn under_way(root: &Path, game: &str) -> bool {
    copies(root, game).unwrap().iter().any(|copy| root.join(&copy.dir).join("open.txt").exists())
}

/// One sync of `root` with a console that has `theirs`, all newer, and goes away once it has
/// given `gives` files.
fn sync(root: &Path, theirs: &[(&str, &str)], gives: usize) -> Result<session::Outcome, session::Failure> {
    let group = proto::random::<32>();
    let conf = SyncConf { id: "aaaa0001".into(), group: Some(group), peers: Vec::new() };
    let later = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 1000;
    let files: BTreeMap<String, Vec<u8>> =
        theirs.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect();
    let line = |(p, b): (&String, &Vec<u8>)| format!("{} {later} {} {p}\n", sha(b), b.len());
    let list: String = files.iter().map(line).collect();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    std::thread::scope(|s| {
        s.spawn(move || {
            let mut w = listener.accept().unwrap().0;
            let mut r = BufReader::new(w.try_clone().unwrap());
            let mut line = |body: &mut Vec<u8>| {
                let mut l = String::new();
                let _ = r.read_line(&mut l);
                if let Some(size) = l.strip_prefix("PUT ").and_then(|l| l.split(' ').nth(1)?.parse().ok()) {
                    body.resize(size, 0);
                    r.read_exact(body).unwrap();
                }
                l.trim_end().to_string()
            };
            let mut body = Vec::new();
            let hello = line(&mut body);
            let nonce = proto::unhex(hello.split(' ').nth(3).unwrap()).unwrap();
            let mine = proto::random::<16>();
            let proof = proto::proof(&group, "s", &nonce.try_into().unwrap(), &mine);
            writeln!(w, "OK {PEER} {} {}", proto::hex(&mine), proto::hex(&proof)).unwrap();
            line(&mut body);
            writeln!(w, "GO").unwrap();
            let mut left = gives;
            loop {
                let said = line(&mut body);
                let (word, path) = said.split_once(' ').unwrap_or((&said, ""));
                match word {
                    "LIST" => w.write_all(format!("{list}END\n").as_bytes()).unwrap(),
                    "GET" if left == 0 => return,
                    "GET" => {
                        left -= 1;
                        let bytes = &files[path];
                        w.write_all(format!("DATA {}\n", bytes.len()).as_bytes()).unwrap();
                        w.write_all(bytes).unwrap();
                    }
                    "PUT" | "BASE" | "DEL" | "FORGET" => writeln!(w, "OK").unwrap(),
                    "CHOICES" => writeln!(w, "NO").unwrap(),
                    _ => return,
                }
            }
        });
        session::call(to, root, &conf, PEER)
    })
}

#[test]
fn a_sync_keeps_the_whole_save_first() {
    let d = lumines("mine");
    put(d.path(), OTHER, b"now");
    sync(d.path(), &[(A, "theirs"), (B, "theirs")], 9).unwrap();
    assert_eq!(in_place(d.path()), two("theirs"));
    assert_eq!(listed(d.path()), [(Origin::Sync, two("mine"))]);
    // The very same save again is no other copy, and one that did not change makes none.
    sync(d.path(), &[(A, "theirs"), (B, "theirs")], 9).unwrap();
    assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
    assert!(copies(d.path(), "Saves/PSP/SAVEDATA/ULES00002").unwrap().is_empty());
}

/// Two games in one sync: each has its copy.
#[test]
fn a_sync_keeps_the_save_of_every_game_it_changes() {
    let d = lumines("mine");
    put(d.path(), OTHER, b"mine");
    sync(d.path(), &[(A, "theirs"), (B, "theirs"), (OTHER, "theirs")], 9).unwrap();
    assert_eq!(read(d.path(), OTHER), b"theirs");
    assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
    assert_eq!(copies(d.path(), "Saves/PSP/SAVEDATA/ULES00002").unwrap().len(), 1);
}

/// The first file of the sync is a new one: it is in no copy of the save from before.
#[test]
fn a_file_that_comes_first_is_not_in_the_copy() {
    let d = lumines("mine");
    let first = "Saves/PSP/SAVEDATA/ULES00001DATA/0.BIN";
    sync(d.path(), &[(first, "theirs"), (A, "theirs"), (B, "theirs")], 9).unwrap();
    assert_eq!(read(d.path(), first), b"theirs");
    assert_eq!(listed(d.path()), [(Origin::Sync, two("mine"))]);
}

/// The link drops in the middle: what is there is of two games. No list ever shows it.
#[test]
fn a_sync_cut_in_the_middle_never_has_its_mix_listed() {
    let theirs = [(A, "theirs"), (B, "theirs")];
    let cut = || {
        let d = lumines("mine");
        sync(d.path(), &theirs, 1).unwrap_err();
        let mut mix = in_place(d.path());
        mix.sort();
        assert_eq!(mix, ["mine", "theirs"]);
        assert_eq!(listed(d.path()), [(Origin::Sync, two("mine"))], "the one from before is there");
        d
    };
    // The next one ends it.
    let d = cut();
    sync(d.path(), &theirs, 9).unwrap();
    assert_eq!(in_place(d.path()), two("theirs"));
    assert_eq!(listed(d.path()), [(Origin::Sync, two("mine"))]);
    sync(d.path(), &[(A, "last"), (B, "last")], 9).unwrap();
    assert_eq!(listed(d.path()), [(Origin::Sync, two("theirs")), (Origin::Sync, two("mine"))]);

    // The player puts the one from before back instead.
    let d = cut();
    let id = list(d.path(), &cart_of(d.path())).copies[0].id.clone();
    give_back(d.path(), &cart_of(d.path()), &id).unwrap();
    assert_eq!(in_place(d.path()), two("mine"));
    assert!(listed(d.path()).is_empty(), "{:?}", listed(d.path()));
    assert!(!under_way(d.path(), GAME), "it is whole again");

    // The console goes off, and the player goes on with what is there: that is their save now.
    let d = cut();
    slot::root::ensure(d.path());
    assert_eq!(listed(d.path()), [(Origin::Sync, two("mine"))]);
    played(d.path(), &cart_of(d.path()));
    play(d.path(), "played on");
    sync(d.path(), &theirs, 9).unwrap();
    assert_eq!(listed(d.path()), [(Origin::Sync, two("played on")), (Origin::Sync, two("mine"))]);
}

/// The cut left half of a folder that the save put back has nothing of: it stays half.
#[test]
fn a_save_put_back_beside_half_a_folder_does_not_make_it_whole() {
    let slot2 = SLOT2.replace("A.BIN", "B.BIN");
    let theirs = [(A, "theirs"), (B, "theirs"), (SLOT2, "theirs"), (slot2.as_str(), "theirs")];
    let d = lumines("mine");
    sync(d.path(), &theirs, 3).unwrap_err();
    assert_ne!(d.path().join(SLOT2).exists(), d.path().join(&slot2).exists());
    let id = list(d.path(), &cart_of(d.path())).copies[0].id.clone();
    give_back(d.path(), &cart_of(d.path()), &id).unwrap();
    assert_eq!(in_place(d.path()), two("mine"));
    sync(d.path(), &theirs, 9).unwrap();
    // The note of the sync has the same two files: one of the two is listed.
    assert_eq!(listed(d.path()).len(), 1);
    let kept = copies(d.path(), GAME).unwrap();
    let sound: Vec<_> = kept.iter().filter(|copy| copy.is_sound()).map(|copy| words(d.path(), &copy.dir)).collect();
    assert_eq!(sound, [two("mine")]);
}

/// The same cut where there was no save before.
#[test]
fn half_a_save_that_came_first_is_not_listed_either() {
    let d = lumines("x");
    std::fs::remove_dir_all(d.path().join("Saves/PSP/SAVEDATA")).unwrap();
    let theirs = [(A, "theirs"), (B, "theirs")];
    sync(d.path(), &theirs, 1).unwrap_err();
    assert!(listed(d.path()).is_empty());
    sync(d.path(), &theirs, 9).unwrap();
    assert!(listed(d.path()).is_empty());
    assert!(!d.path().join(whole::WHOLE).exists(), "an empty copy stays on the card");
}

#[test]
fn without_its_copy_the_folder_is_not_replaced() {
    let d = lumines("mine");
    put(d.path(), whole::WHOLE, b"in the way");
    assert!(sync(d.path(), &[(A, "theirs"), (B, "theirs")], 9).is_err());
    assert_eq!(in_place(d.path()), two("mine"));
}

/// A file the page sends, to the end.
fn upload(server: &Server, path: &str, bytes: &[u8]) {
    let (dir, name) = path.rsplit_once('/').unwrap();
    let body = [
        format!("--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\n").as_bytes(),
        bytes,
        b"\r\n--x--\r\n",
    ]
    .concat();
    let mut s = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    write!(
        s,
        "POST /api/fs/card/{dir} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic c2xvdDoxMjM0\r\n\
         Content-Type: multipart/form-data; boundary=x\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    s.write_all(&body).unwrap();
    let mut said = String::new();
    s.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 200"), "{path}: {said}");
}

/// The page sends the folder file by file, a new one first or not.
#[test]
fn the_page_keeps_the_whole_save_first() {
    let first = "Saves/PSP/SAVEDATA/ULES00001DATA/0.BIN";
    for sent in [[first, A, B], [A, first, B]] {
        let d = lumines("mine");
        let server = Server::start(d.path().to_path_buf(), 0, "1234".into()).unwrap();
        sent.iter().for_each(|path| upload(&server, path, b"sent"));
        server.stop();
        assert_eq!(in_place(d.path()), two("sent"));
        assert_eq!(listed(d.path()), [(Origin::Web, two("mine"))], "{sent:?}");
    }
}

/// Over the bound: as before there were whole copies, and nothing of it is listed.
#[test]
fn a_save_too_big_is_replaced_with_copies_of_its_files_only() {
    let d = lumines("mine");
    std::fs::File::create(d.path().join(C)).unwrap().set_len(MOST + 1).unwrap();
    sync(d.path(), &[(A, "theirs"), (B, "theirs")], 9).unwrap();
    assert_eq!(in_place(d.path()), two("theirs"));
    assert!(!d.path().join(whole::WHOLE).exists());
    let kept = all(&d.path().join("Backups/sync"));
    assert_eq!(kept.values().filter(|b| *b == b"mine").count(), 2);
    let listed = list(d.path(), &cart_of(d.path()));
    // The note of the sync has all but the file it never carries.
    assert!(listed.copies.iter().all(|c| c.id.starts_with("note:")));
}

// ------------------------------------------------------------------------- the way back

/// A file the copy did not have goes, copied; another folder of the game is another save.
#[test]
fn what_the_copy_did_not_have_goes_from_its_folders_only() {
    let d = lumines("before");
    replaced(d.path(), "now");
    put(d.path(), C, b"new");
    put(d.path(), SLOT2, b"another save");
    let id = list(d.path(), &cart_of(d.path())).copies[0].id.clone();
    give_back(d.path(), &cart_of(d.path()), &id).unwrap();
    assert_eq!(in_place(d.path()), two("before"));
    assert!(!d.path().join(C).exists());
    assert_eq!(read(d.path(), SLOT2), b"another save");
    let back = list(d.path(), &cart_of(d.path())).copies[0].id.clone();
    give_back(d.path(), &cart_of(d.path()), &back).unwrap();
    assert_eq!((in_place(d.path()), read(d.path(), C)), (two("now"), b"new".to_vec()));
}

/// A note of a sync knows nothing of what no sync carries, nor of the other files of a Neo Geo
/// game: they stay when the save of this console comes back.
#[test]
fn the_save_of_here_coming_back_leaves_what_no_sync_carries() {
    let hidden = "Saves/PSP/SAVEDATA/ULES00001DATA/.local";
    let nv = "Saves/NEOGEO/mslug.nv";
    let srm = "Saves/NEOGEO/mslug.srm";
    for (game, noted, stays) in [(GAME, vec![A, B], hidden), (srm, vec![srm], nv)] {
        let d = tmp_root_with_carts(&[]);
        let aside = |path: &&str| Aside { path: path.to_string(), copy: format!("Backups/sync/2026-12-24/{path}") };
        let files: Vec<Aside> = noted.iter().map(aside).collect();
        for file in &files {
            put(d.path(), &file.path, b"theirs");
            put(d.path(), &file.copy, b"mine");
        }
        put(d.path(), stays, b"of here");
        put(d.path(), C, b"theirs only");
        let note = Choice { game: game.into(), from: PEER.into(), files, ..Choice::default() };
        store::save(d.path(), &[note]).unwrap();
        settle(d.path(), game, Pick::Mine).unwrap();
        assert!(noted.iter().all(|path| read(d.path(), path) == b"mine"), "{game}");
        assert_eq!(read(d.path(), stays), b"of here", "{game}");
        assert_eq!(d.path().join(C).exists(), game != GAME, "{game}: a file of the other save");
    }
}

/// A sync asks about a Neo Geo save by its file: all of the game put back answers it.
#[test]
fn a_question_about_one_of_its_files_is_answered() {
    let srm = "Saves/NEOGEO/mslug.srm";
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/NEOGEO/mslug.neo", &[0; 0x8000]);
    put(d.path(), srm, b"before");
    begin(d.path(), whole::SYNC, PEER, "Saves/NEOGEO/mslug").unwrap();
    put(d.path(), srm, b"theirs");
    end(d.path(), PEER);
    let aside = Aside { path: srm.into(), copy: format!("Backups/sync/2026-12-24/{srm}") };
    put(d.path(), &aside.copy, b"before");
    let note = Choice { game: srm.into(), from: PEER.into(), files: vec![aside], ..Choice::default() };
    store::save(d.path(), &[note]).unwrap();
    let cart = cart_of(d.path());
    give_back(d.path(), &cart, &list(d.path(), &cart).copies[0].id).unwrap();
    assert_eq!(read(d.path(), srm), b"before");
    assert!(store::load(d.path()).is_empty(), "it would still be asked");
}

/// What is in place is too big to be copied whole: nothing replaces it.
#[test]
fn a_save_too_big_to_come_back_is_not_replaced() {
    let d = lumines("before");
    replaced(d.path(), "now");
    std::fs::File::create(d.path().join(C)).unwrap().set_len(MOST + 1).unwrap();
    let copy = copies(d.path(), GAME).unwrap().remove(0);
    let e = give_back(d.path(), &cart_of(d.path()), &copy.dir).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::FileTooLarge);
    assert_eq!(in_place(d.path()), two("now"));
    assert!(d.path().join(C).exists());
}

/// What was written does not read back the same, here for two copies that go to one file: all
/// is as it was, the file that went too.
#[test]
fn a_save_that_does_not_read_back_is_undone() {
    let d = lumines("theirs");
    put(d.path(), C, b"theirs only");
    let before = all(&d.path().join("Saves"));
    let aside = |day: &str| Aside { path: A.into(), copy: format!("Backups/sync/2026-12-{day}/{A}") };
    let files = vec![aside("23"), aside("24")];
    put(d.path(), &files[0].copy, b"one");
    put(d.path(), &files[1].copy, b"two");
    let note = Choice { game: GAME.into(), from: PEER.into(), files, ..Choice::default() };
    store::save(d.path(), std::slice::from_ref(&note)).unwrap();
    settle(d.path(), GAME, Pick::Mine).unwrap_err();
    assert_eq!(all(&d.path().join("Saves")), before);
    assert_eq!(store::load(d.path()), [note]);
}

/// Neither done nor undone, a program holding a file: it stays noted, and the next start ends it.
#[cfg(windows)]
#[test]
fn a_save_neither_back_nor_undone_is_ended_at_the_start() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ: u32 = 1;
    let d = lumines("before");
    replaced(d.path(), "now");
    put(d.path(), C, b"new");
    let copy = copies(d.path(), GAME).unwrap().remove(0);
    let held = std::fs::OpenOptions::new().read(true).share_mode(SHARE_READ).open(d.path().join(C)).unwrap();
    give_back(d.path(), &cart_of(d.path()), &copy.dir).unwrap_err();
    assert!(store::load(d.path()).iter().any(|c| c.back), "nothing says it is to be ended");
    drop(held);
    slot::root::ensure(d.path());
    assert_eq!(in_place(d.path()), two("before"));
    assert!(!d.path().join(C).exists());
    assert!(store::load(d.path()).is_empty());
}

/// The last file cannot be written: the ones before it are as they were, the one that went is
/// back.
#[test]
fn a_save_that_does_not_all_come_back_is_left_as_it_was() {
    let d = lumines("before");
    put(d.path(), SLOT2, b"before");
    replaced(d.path(), "now");
    put(d.path(), C, b"new");
    // A file is where a folder was.
    let dir = d.path().join(SLOT2).parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    let note = Choice {
        game: GAME.into(),
        from: PEER.into(),
        from_name: "Salon".into(),
        files: vec![Aside { path: A.into(), copy: format!("Backups/sync/2026-12-24/{A}") }],
        ..Choice::default()
    };
    store::save(d.path(), std::slice::from_ref(&note)).unwrap();
    let before = all(&d.path().join("Saves"));
    let resume = "States/PSP/ppsspp/Lumines/resume.state";
    let has_core = slot_store::Core::ALL.iter().any(|c| c.as_str() == "ppsspp");
    put(d.path(), resume, b"moment");
    let copy = copies(d.path(), GAME).unwrap().remove(0);
    give_back(d.path(), &cart_of(d.path()), &copy.dir).unwrap_err();
    assert_eq!(all(&d.path().join("Saves")), before);
    assert_eq!(store::load(d.path()), [note], "the question is not answered");
    assert_eq!(read(d.path(), resume), b"moment");
    std::fs::remove_file(&dir).unwrap();
    give_back(d.path(), &cart_of(d.path()), &copy.dir).unwrap();
    assert_eq!((in_place(d.path()), read(d.path(), SLOT2)), (two("before"), b"before".to_vec()));
    assert_eq!(d.path().join(resume).exists(), !has_core, "it would bring the old game back");
    let kept = all(&d.path().join("Backups"));
    assert_eq!(kept.values().any(|b| b == b"moment"), has_core, "the moment has its copy");
}

/// The console goes off in the middle: the next start ends it, whatever was written.
#[test]
fn a_save_half_back_is_ended_at_the_start() {
    let port = "Saves/PORTS/blobbyvolley2";
    for (game, files) in [
        (GAME, [A, B, C]),
        (port, ["Saves/PORTS/blobbyvolley2/.a", "Saves/PORTS/blobbyvolley2/b", "Saves/PORTS/blobbyvolley2/c"]),
        ("Saves/NEOGEO/mslug", ["Saves/NEOGEO/mslug.brm", "Saves/NEOGEO/mslug.nv", "Saves/NEOGEO/mslug.srm"]),
    ] {
        let d = tmp_root_with_carts(&[]);
        let [one, two, extra] = files;
        put(d.path(), one, b"before");
        put(d.path(), two, b"before");
        begin(d.path(), whole::SYNC, PEER, game).unwrap();
        end(d.path(), PEER);
        let copy = copies(d.path(), game).unwrap().remove(0);
        // As it is noted when the power goes, one file written out of two.
        let aside = |path: &str| Aside { path: path.into(), copy: format!("{}/{path}", copy.dir) };
        let choice = Choice {
            game: game.into(),
            from: "0000".into(),
            files: vec![aside(one), aside(two)],
            back: true,
            ..Choice::default()
        };
        store::save(d.path(), &[choice]).unwrap();
        put(d.path(), two, b"now");
        put(d.path(), extra, b"new");
        slot::root::ensure(d.path());
        assert_eq!((read(d.path(), one), read(d.path(), two)), (b"before".to_vec(), b"before".to_vec()), "{game}");
        assert!(!d.path().join(extra).exists(), "{game}");
        assert!(store::load(d.path()).is_empty(), "{game}");
        assert_eq!(copies(d.path(), game).unwrap().len(), 1, "{game}: the mix was copied as a save");
    }
}

/// Half a copy is out of sight, and goes at the next start.
#[test]
fn a_copy_cut_in_the_middle_is_never_seen() {
    let d = lumines("now");
    put(d.path(), &format!("{}/2026-12-24/.1798070400-sync/{A}", whole::WHOLE), b"half");
    assert!(listed(d.path()).is_empty());
    slot::root::ensure(d.path());
    assert!(!d.path().join(whole::WHOLE).exists());
}

// ------------------------------------------------------------------------------ the room

#[test]
fn five_copies_of_a_game_stay_and_the_others_are_not_touched() {
    let d = lumines("0");
    put(d.path(), OTHER, b"now");
    begin(d.path(), whole::SYNC, PEER, "Saves/PSP/SAVEDATA/ULES00002").unwrap();
    end(d.path(), PEER);
    for n in 1..9 {
        replaced(d.path(), &n.to_string());
    }
    let words: Vec<String> = listed(d.path()).into_iter().map(|(_, w)| w[0].clone()).collect();
    assert_eq!(words, ["7", "6", "5", "4", "3"]);
    assert_eq!(words.len(), KEPT);
    // The one replaced is one more.
    let oldest = copies(d.path(), GAME).unwrap().pop().unwrap().dir;
    give_back(d.path(), &cart_of(d.path()), &oldest).unwrap();
    assert_eq!(in_place(d.path()), two("3"));
    assert_eq!(copies(d.path(), GAME).unwrap().len(), KEPT);
    assert_eq!(copies(d.path(), "Saves/PSP/SAVEDATA/ULES00002").unwrap().len(), 1);
}

#[test]
fn big_copies_are_fewer_and_the_newest_always_stays() {
    let d = lumines("0");
    let file = std::fs::File::create(d.path().join(C)).unwrap();
    file.set_len(MOST * 2 / 5).unwrap();
    for n in 1..5 {
        replaced(d.path(), &n.to_string());
    }
    let kept = copies(d.path(), GAME).unwrap();
    assert_eq!(kept.len(), 2);
    assert_eq!(read(d.path(), &format!("{}/{A}", kept[0].dir)), b"3");
    file.set_len(MOST - 100).unwrap();
    replaced(d.path(), "last");
    assert_eq!(copies(d.path(), GAME).unwrap().len(), 1);
}

/// The same two saves put back and forth do not push the others out.
#[test]
fn back_and_forth_makes_no_new_copy() {
    let d = lumines("old");
    replaced(d.path(), "a");
    replaced(d.path(), "b");
    for _ in 0..4 {
        let cart = cart_of(d.path());
        let id = list(d.path(), &cart).copies[0].id.clone();
        give_back(d.path(), &cart, &id).unwrap();
    }
    assert_eq!(in_place(d.path()), two("b"));
    assert_eq!(copies(d.path(), GAME).unwrap().len(), 3);
}

/// Played, by PPSSPP or by slot itself, half a sync is the player's save: the next one keeps it.
#[test]
fn a_game_that_starts_makes_what_is_there_its_save() {
    let psp = pbp("ULES00001");
    for (rom, body, save) in [(ROM, &psp, A), ("Games/NEOGEO/mslug.neo", &vec![0; 0x8000], "Saves/NEOGEO/mslug.nv")] {
        let d = tmp_root_with_carts(&[]);
        for (path, bytes) in [
            (rom, &body[..]),
            (save, b"mine"),
            ("BIOS/neogeo.zip", b"zip"),
            ("System/PPSSPP/PPSSPPSDL", b"elf"),
            ("System/external/psp.sh", b"#"),
        ] {
            put(d.path(), path, bytes);
        }
        let game = whole::game_in(save).unwrap();
        begin(d.path(), whole::SYNC, PEER, &game).unwrap();
        // PPSSPP is left a note there.
        let run = tempfile::tempdir().unwrap();
        std::env::set_var("SLOT_RUN", run.path());
        let mut a = boot(d.path());
        assert!(under_way(d.path(), &game), "{rom}: not played yet");
        press(&mut a, Btn::A);
        if rom != ROM {
            // No core for the one PPSSPP takes.
            a.set_snapshot(common::StubSnapshot::boxed());
            a.on_core_ready();
        }
        for _ in 0..240 {
            a.update(1.0 / 60.0);
        }
        std::env::remove_var("SLOT_RUN");
        assert_eq!(run.path().join("slot-external").exists(), rom == ROM);
        assert!(!under_way(d.path(), &game), "{rom}: {:?}", a.phase());
    }
}

/// A game that does not say which it is may be any: its save is copied again at the next sync.
#[test]
fn playing_a_chd_ends_what_was_under_way_for_all() {
    let d = lumines("mine");
    std::fs::remove_file(d.path().join(ROM)).unwrap();
    put(d.path(), "Games/PSP/Lumines.chd", b"MComprHD, and what follows it");
    begin(d.path(), whole::SYNC, PEER, GAME).unwrap();
    played(d.path(), &cart_of(d.path()));
    assert_eq!(list(d.path(), &cart_of(d.path())).why, Some(Why::NotKnown));
    play(d.path(), "played on");
    replaced(d.path(), "theirs");
    assert_eq!(copies(d.path(), GAME).unwrap().len(), 2);
}
