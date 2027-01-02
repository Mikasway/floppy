//! A PSP game, prepared on the shelf and played by PPSSPP.
use super::made_disc::record;
use super::*;
use std::io::Write;

/// Its hash as rcheevos itself gives it for the .iso (`cores/ppsspp/test-achievements.sh`).
const HASH: &str = "c14070a5334f7439bfaf69d5d8654187";

/// A PSP disc made here, 2048 bytes a sector: no game's data.
pub(super) fn umd() -> Vec<u8> {
    let mut disc = vec![0u8; 30 * 2048];
    let mut put = |sector: usize, at: usize, bytes: &[u8]| {
        disc[sector * 2048 + at..][..bytes.len()].copy_from_slice(bytes);
    };
    let folder = |name: &[u8], sector| record(name, sector, 2048);
    put(16, 0, b"\x01CD001\x01");
    put(16, 128, &2048u16.to_le_bytes());
    put(16, 156, &folder(b"\0", 18));
    put(18, 0, &[folder(b"\0", 18), folder(b"\x01", 18), folder(b"PSP_GAME", 19)].concat());
    put(19, 0, &[folder(b"\0", 19), folder(b"\x01", 18), record(b"PARAM.SFO", 21, 300), folder(b"SYSDIR", 20)].concat());
    put(20, 0, &[folder(b"\0", 20), folder(b"\x01", 19), record(b"EBOOT.BIN", 22, 5000)].concat());
    put(21, 0, &(0..300).map(|i| (i % 7) as u8).collect::<Vec<_>>());
    put(22, 0, &(0..5000).map(|i| (i / 3 % 251) as u8).collect::<Vec<_>>());
    disc
}

/// `iso` as PSP tools pack it: a block Deflate does not shrink is kept as it is.
fn cso(iso: &[u8], block: usize) -> Vec<u8> {
    let blocks: Vec<(bool, Vec<u8>)> = iso
        .chunks(block)
        .enumerate()
        .map(|(i, data)| {
            let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            out.write_all(data).unwrap();
            if i % 5 == 1 { (true, data.to_vec()) } else { (false, out.finish().unwrap()) }
        })
        .collect();
    let mut file = b"CISO".to_vec();
    file.extend(24u32.to_le_bytes());
    file.extend((iso.len() as u64).to_le_bytes());
    file.extend((block as u32).to_le_bytes());
    file.extend([1, 0, 0, 0]);
    let mut at = (24 + 4 * (blocks.len() + 1)) as u32;
    for (plain, data) in &blocks {
        file.extend((at | u32::from(*plain) << 31).to_le_bytes());
        at += data.len() as u32;
    }
    file.extend(at.to_le_bytes());
    file.extend(blocks.into_iter().flat_map(|(_, data)| data));
    file
}

#[test]
fn a_psp_game_has_one_hash_whatever_it_is_packed_in() {
    let d = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("made.iso", umd()),
        ("made.cso", cso(&umd(), 2048)),
        ("large.CSO", cso(&umd(), 16384)),
    ] {
        let path = d.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(library::content_hash(&path, 41).as_deref(), Ok(HASH), "{name}");
    }
    let pbp = d.path().join("Homebrew.PBP");
    std::fs::write(&pbp, b"\0PBP and the rest").unwrap();
    assert_eq!(library::content_hash(&pbp, 41), Ok(md5_hex(b"\0PBP and the rest")));
}

/// As `an_uncompressed_chd_is_read_too`, in sectors of 2048 bytes: what chdman makes of a UMD.
fn chd(iso: &[u8]) -> Vec<u8> {
    let mut chd = b"MComprHD".to_vec();
    chd.extend([124u32, 5, 0, 0, 0, 0].map(u32::to_be_bytes).concat());
    chd.extend([iso.len() as u64, 124, 0].map(u64::to_be_bytes).concat());
    chd.extend([4096u32, 2048].map(u32::to_be_bytes).concat());
    chd.resize(124, 0);
    chd.extend((1..=iso.len().div_ceil(4096) as u32).flat_map(u32::to_be_bytes));
    chd.resize(4096, 0);
    chd.extend(iso);
    chd
}

#[test]
fn the_sfo_of_a_psp_game_is_the_same_out_of_a_chd() {
    let d = tempfile::tempdir().unwrap();
    let want: Vec<u8> = (0..300).map(|i| (i % 7) as u8).collect();
    for (name, bytes) in [("made.iso", umd()), ("made.chd", chd(&umd()))] {
        let path = d.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(crate::psp_sfo(&path).as_ref(), Ok(&want), "{name}");
    }
    let cut = d.path().join("cut.iso");
    std::fs::write(&cut, &umd()[..21 * 2048]).unwrap();
    assert!(crate::psp_sfo(&cut).is_err());
}

#[test]
fn a_damaged_psp_game_is_an_error_never_another_hash() {
    let d = tempfile::tempdir().unwrap();
    let refused = |name: &str, bytes: &[u8]| {
        let path = d.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(library::content_hash(&path, 41).is_err(), "{name}");
    };
    let whole = cso(&umd(), 2048);
    refused("cut.iso", &umd()[..23 * 2048]);
    refused("cut.cso", &whole[..whole.len() / 2]);
    refused("index.cso", &whole[..60]);
    refused("empty.cso", b"");
    for (name, at, value) in [("zso", 0, b'Z'), ("version", 20, 2), ("block", 16, 1), ("align", 21, 64)] {
        let mut bad = whole.clone();
        bad[at] = value;
        refused(&format!("{name}.cso"), &bad);
    }
    // A block said to start past the next one.
    let mut backward = whole.clone();
    backward[24 + 22 * 4 + 2] = 0x40;
    refused("backward.cso", &backward);
    let mut other = umd();
    other[18 * 2048 + 68 + 33..][..8].copy_from_slice(b"PS3_GAME");
    refused("other.iso", &other);
}

/// The PSP game on the card, prepared: its path and its cache folder.
fn prepared(root: &Path) -> (PathBuf, PathBuf) {
    let rom = root.join("Games/PSP/Made.iso");
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(&rom, umd()).unwrap();
    let store = Store::open(root, "Player").unwrap();
    library::hash(&store.dir, &rom, 41).unwrap();
    let extra = |id, flags| Achievement { id, flags, title: "Deux\nlignes \"é\"".into(), ..achievement("0xH000001=1") };
    let game = Game {
        console: 41,
        image_icon: "/Images/000042.png".into(),
        achievements: vec![achievement("0xH000000=1"), extra(8, 3), extra(9, 5)],
        ..game()
    };
    storage::write(&store.dir.join(format!("{HASH}.json")), &(game, BTreeSet::from([8u32]))).unwrap();
    (rom, store.dir)
}

#[test]
fn ppsspp_is_given_the_game_and_nothing_of_the_account() {
    let root = configured();
    let (rom, dir) = prepared(root.path());
    storage::write(&dir.join("auth.json"), &Auth { username: "Player".into(), token: "fixture-token".into() }).unwrap();
    let text = outside::handoff(&dir, &rom).unwrap();
    for secret in ["Player", "fixture-token"] {
        assert!(!text.contains(secret), "{secret} is in {text}");
    }
    // The very file PPSSPP's side is tested with (`cores/ppsspp/test-achievements.sh`).
    let fixture: Vec<&str> = include_str!("../../../../cores/ppsspp/test-achievements.txt").lines().collect();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert_eq!(lines[..2], ["floppy-achievements 1", HASH]);
    assert!(Path::new(lines[2]).is_absolute());
    let card = std::path::absolute(&dir).unwrap().display().to_string();
    let on_card = |path: &str| path.replace(&card, "CARD").replace('\\', "/");
    assert_eq!([lines[0], lines[1], &on_card(lines[2]), lines[3]], fixture[..4]);
    let mut set: Value = serde_json::from_str(lines[4]).unwrap();
    for at in ["/ImageIconUrl", "/Sets/0/ImageIconUrl", "/Sets/0/Achievements/0/BadgeURL",
        "/Sets/0/Achievements/0/BadgeLockedURL", "/Sets/0/Achievements/1/BadgeURL", "/Sets/0/Achievements/1/BadgeLockedURL"] {
        let path = set.pointer_mut(at).unwrap();
        *path = on_card(path.as_str().unwrap()).into();
    }
    assert_eq!(set, serde_json::from_str::<Value>(fixture[4]).unwrap(), "{set}");
    let all = set["Sets"][0]["Achievements"].as_array().unwrap();
    let ids: Vec<_> = all.iter().map(|a| a["ID"].as_u64().unwrap()).collect();
    assert_eq!(ids, [7, 8], "an unofficial achievement is not earned");
    assert!(!text.contains("http"), "nothing to download: {text}");
    assert!(all[0]["BadgeURL"].as_str().unwrap().ends_with("12345.png"));

    // A game not prepared, or without achievements, has nothing to give.
    let other = rom.with_file_name("Other.iso");
    std::fs::write(&other, umd()).unwrap();
    assert_eq!(outside::handoff(&dir, &other), None);
    let none = Game { achievements: Vec::new(), ..game() };
    storage::write(&dir.join(format!("{HASH}.json")), &(none, BTreeSet::<u32>::new())).unwrap();
    assert_eq!(outside::handoff(&dir, &rom), None);
}

#[test]
fn the_journal_of_a_psp_game_is_taken_in_whole_lines_then_goes() {
    let root = configured();
    let (_, dir) = prepared(root.path());
    let journal = dir.join("psp-unlocks.txt");
    let lines = format!("\n7 {HASH} 1000 ok\n\n7 {HASH} 2000 ok\n55 {HASH} 1000 ok\nnoise\n9 ../../x 1 ok\n8 {HASH} 10");
    std::fs::write(&journal, lines).unwrap();
    let mut store = Store::open(root.path(), "Player").unwrap();
    assert_eq!(outside::import(&mut store), Ok(1));
    assert!(!journal.exists());
    let kept = Store::open(root.path(), "Player").unwrap().unlocks;
    assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [7]);
    assert_eq!((kept[&7].earned_at, kept[&7].synced), (1000, false));
    assert_eq!(outside::import(&mut store), Ok(0), "no journal");
}

#[test]
fn a_journal_that_cannot_be_saved_waits_for_the_next_start() {
    let root = configured();
    let (_, dir) = prepared(root.path());
    let journal = dir.join("psp-unlocks.txt");
    std::fs::write(&journal, format!("7 {HASH} 1000 ok\n")).unwrap();
    let mut store = Store::open(root.path(), "Player").unwrap();
    // A folder in the ledger's place: its write fails.
    std::fs::create_dir_all(dir.join("unlocks.json/full")).unwrap();
    assert!(outside::import(&mut store).is_err());
    assert!(store.unlocks.is_empty() && journal.exists());
    std::fs::remove_dir_all(dir.join("unlocks.json")).unwrap();
    assert_eq!(outside::import(&mut store), Ok(1));
}

/// The whole way: the shelf prepares the game and gives it away, PPSSPP writes its journal, and
/// slot started again, offline at first, sends it.
#[test]
fn a_psp_unlock_is_counted_offline_and_sent_once_online() {
    let root = configured();
    let (rom, dir) = prepared(root.path());
    let service = Service::start_with(root.path().into(), Offline);
    wait_for(|| service.outside(&rom).is_some());
    let text = service.outside(&rom).unwrap();
    wait_for(|| service.flush_ready() && service.shutdown_ready());
    drop(service);

    std::fs::write(text.lines().nth(2).unwrap(), format!("7 {HASH} 1000 ok\n")).unwrap();
    let (calls, requests) = mpsc::channel();
    let service = Service::start_with(root.path().into(), Server { calls });
    wait_for(|| service.progress(&rom) == Some(Progress { unlocked: 2, total: 2 }));
    assert!(requests.try_iter().next().is_none(), "offline, nothing is sent");
    assert!(service.outside(&rom).unwrap().contains("\n7,8\n"), "earned again at the next start");
    service.set_online(true);
    wait_for(|| Store::open(root.path(), "Player").is_ok_and(|s| s.unlocks[&7].synced));
    let sent = requests.try_iter().filter(|r| r == "awardachievement").count();
    assert_eq!(sent, 1);
    assert!(!dir.join("psp-unlocks.txt").exists());
}
