//! A Neo Geo or Nintendo DS game is patched on the card, not in memory: the same games come out,
//! the original is only read, and what is kept is never another game.

#[path = "common/patches.rs"]
mod patches;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use patches::{bps, ips, put, ups};
use slot::patch::launch::playable;
use slot::patch::shelf::with_patches;
use slot::patch::{bps as bps_format, ups as ups_format};
use slot_store::scan;
use slot_ui::LaunchNotice;

/// Bigger than what is read or kept in memory at once.
const BIG: usize = 1_300_000;

fn rom() -> Vec<u8> {
    let mut rom: Vec<u8> = (0..BIG as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    rom[..4].copy_from_slice(b"NEO\x01");
    rom
}

fn card(rom: &[u8], file: &str, patch: &[u8]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Games/NEOGEO/Saga.neo", rom);
    put(d.path(), &format!("Patches/NEOGEO/Saga/{file}"), patch);
    d
}

fn made_until(root: &Path, stop: &AtomicBool) -> Result<PathBuf, LaunchNotice> {
    let carts = with_patches(root, scan(root).unwrap());
    let cart = carts.into_iter().find(|c| c.stem == "Saga [FR]").unwrap();
    playable(root, &cart, &root.join("temporary"), stop)
}

fn made(root: &Path) -> Result<PathBuf, LaunchNotice> {
    made_until(root, &AtomicBool::new(false))
}

fn number(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while value > 0x7f {
        out.push((value & 0x7f) as u8);
        value = (value >> 7) - 1;
    }
    out.push(value as u8 | 0x80);
    out
}

/// A BPS patch of these copies: (kind, length, place), kind 0 to 3 as the format has them. A
/// written run (1) takes its bytes from `words`. The game is worked out here, a byte at a time.
fn copies(rom: &[u8], words: &[u8], script: &[(usize, usize, usize)]) -> (Vec<u8>, Vec<u8>) {
    let (mut commands, mut game): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    let (mut in_rom, mut in_out) = (0usize, 0usize);
    for &(kind, len, place) in script {
        commands.extend(number(((len - 1) << 2) | kind));
        let far = |from: usize| number(place.abs_diff(from) << 1 | usize::from(place < from));
        match kind {
            0 => game.extend_from_slice(&rom[game.len()..game.len() + len]),
            1 => {
                commands.extend_from_slice(&words[..len]);
                game.extend_from_slice(&words[..len]);
            }
            2 => {
                commands.extend(far(in_rom));
                game.extend_from_slice(&rom[place..place + len]);
                in_rom = place + len;
            }
            _ => {
                commands.extend(far(in_out));
                for i in 0..len {
                    game.push(game[place + i]);
                }
                in_out = place + len;
            }
        }
    }
    let mut out = [&b"BPS1"[..], &number(rom.len()), &number(game.len()), &number(0), &commands].concat();
    out.extend(crc32fast::hash(rom).to_le_bytes());
    out.extend(crc32fast::hash(&game).to_le_bytes());
    let own = crc32fast::hash(&out);
    out.extend(own.to_le_bytes());
    (out, game)
}

/// Copies long, short, back over what is on the card already, across what is still in memory,
/// and over themselves, whatever their period.
#[test]
fn every_copy_of_a_bps_patch_makes_the_same_game_on_the_card() {
    let rom = rom();
    let words = b"traduit en fran\xc3\xa7ais";
    let mut script = vec![
        (1, 19, 0),
        (2, 700_000, 500_000),
        (3, 300, 5),
        (0, 40_000, 0),
        (3, 900_000, 10),
        (1, 7, 0),
    ];
    let mut size: usize = script.iter().map(|s| s.1).sum();
    for period in [1, 2, 3, 7, 4_096, 262_143, 262_145, 600_000] {
        script.push((3, 650_001, size - period));
        size += 650_001;
    }
    for i in 0..400 {
        script.push((2, 1 + i % 9, (i * 7_919_333) % (BIG - 9)));
        script.push((3, 1 + i % 13, (i * 104_729_111) % size));
    }
    let (patch, game) = copies(&rom, words, &script);
    assert!(bps_format::apply(&rom, &patch) == Ok(game.clone()), "in memory");
    let d = card(&rom, "FR.bps", &patch);
    let path = made(d.path()).unwrap();
    assert!(path.ends_with("Cache/patched/Saga [FR].neo"), "{path:?}");
    assert!(std::fs::read(path).unwrap() == game, "on the card");
}

#[test]
fn a_game_longer_shorter_or_rewritten_comes_out_of_every_format() {
    let rom = rom();
    let mut told = rom.clone();
    told[900_000..900_007].copy_from_slice(b"traduit");
    let longer = [&told[..], &[0; 9_000], b"more"].concat();
    let shorter = told[..950_000].to_vec();
    for (file, patch, game) in [
        ("FR.bps", bps(&rom, &longer), &longer),
        ("FR.bps", bps(&rom, &shorter), &shorter),
        ("FR.ups", ups(&rom, &told), &told),
        ("FR.ups", ups(&rom, &longer), &longer),
        ("FR.ups", ups(&rom, &shorter), &shorter),
        ("FR.ips", ips(900_000, b"traduit", None), &told),
        ("FR.ips", ips(900_000, b"traduit", Some(950_000)), &shorter),
        ("FR.ips", ips(900_000, &longer[900_000..], None), &longer),
    ] {
        if file == "FR.ups" {
            assert!(ups_format::apply(&rom, &patch).as_ref() == Ok(game), "in memory");
        }
        let d = card(&rom, file, &patch);
        let original = d.path().join("Games/NEOGEO/Saga.neo");
        let date = original.metadata().unwrap().modified().unwrap();
        let path = made(d.path()).unwrap();
        assert!(std::fs::read(path).unwrap() == *game, "{file}, {} bytes", game.len());
        assert!(std::fs::read(&original).unwrap() == rom, "{file}: the original changed");
        assert_eq!(original.metadata().unwrap().modified().unwrap(), date);
        assert!(!d.path().join("temporary").exists(), "{file}: made in memory");
    }
}

#[test]
fn what_does_not_fit_leaves_nothing_on_the_card_and_says_why() {
    let rom = rom();
    let game = [&rom[..700_000], b"traduit"].concat();
    let mut broken = bps(&rom, &game);
    broken[30] ^= 1;
    let other = "This patch is for another version";
    let damaged = "This patch is damaged";
    for (file, patch, title) in [
        ("FR.bps", bps(&game, &rom), other),
        ("FR.ups", ups(&game, &rom), other),
        ("FR.bps", broken, damaged),
        ("FR.bps", Vec::new(), damaged),
        ("FR.bps", patches::saying(&rom, 513 << 20), "This patch is too big"),
        ("FR.bps", patches::saying(&rom, 1000), damaged),
        ("FR.ips", b"PATCH\0\0\0\0\x07tra".to_vec(), damaged),
        ("FR.ips", ips(9, b"x", Some(0)), damaged),
        // It changes nothing, or writes over the header.
        ("FR.ips", ips(0, &rom[..7], None), other),
        ("FR.ips", ips(0, b"text", None), other),
    ] {
        let d = card(&rom, file, &patch);
        let notice = made(d.path()).unwrap_err();
        assert_eq!((&*notice.title, &*notice.named), (title, file));
        assert!(!d.path().join("Cache/patched").exists(), "{file}: {title}");
        assert!(std::fs::read(d.path().join("Games/NEOGEO/Saga.neo")).unwrap() == rom);
    }
}

/// The game is made once, and again as soon as the original, the patch or itself is not what it
/// was. Only the last one stays.
#[test]
fn the_game_is_kept_until_what_made_it_changes() {
    let rom = rom();
    let game = [b"NEO\x01traduit", &rom[11..]].concat();
    let d = card(&rom, "FR.bps", &bps(&rom, &game));
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let date = |path: &Path, to: SystemTime| {
        std::fs::File::options().write(true).open(path).unwrap().set_modified(to).unwrap();
    };
    let path = made(d.path()).unwrap();
    date(&path, old);
    let again = |what: &str, want: &[u8], anew: bool| {
        let path = made(d.path()).unwrap();
        assert!(std::fs::read(&path).unwrap() == want, "{what}");
        let kept = path.metadata().unwrap().modified().unwrap() == old;
        assert_eq!(kept, !anew, "{what}");
        date(&path, old);
    };
    again("nothing changed", &game, false);

    let better = [b"NEO\x01TRADUIT", &rom[11..]].concat();
    put(d.path(), "Patches/NEOGEO/Saga/FR.bps", &bps(&rom, &better));
    again("another patch", &better, true);
    again("the same one", &better, false);

    // A patch copied badly does not cost the game that is there.
    let sound = bps(&rom, &better);
    put(d.path(), "Patches/NEOGEO/Saga/FR.bps", &sound[..sound.len() - 9]);
    assert_eq!(made(d.path()).unwrap_err().title, "This patch is damaged");
    put(d.path(), "Patches/NEOGEO/Saga/FR.bps", &sound);
    again("copied well", &better, false);

    std::fs::File::options().write(true).open(&path).unwrap().set_len(5000).unwrap();
    again("cut short", &better, true);

    std::fs::remove_file(d.path().join("Cache/patched/made.txt")).unwrap();
    again("never said to be whole", &better, true);

    // Another version of the original, of the same size: what is kept is not its game.
    let mut european = rom.clone();
    european[5] ^= 1;
    let original = d.path().join("Games/NEOGEO/Saga.neo");
    let dated = original.metadata().unwrap().modified().unwrap();
    put(d.path(), "Games/NEOGEO/Saga.neo", &european);
    date(&original, dated);
    let notice = made(d.path()).unwrap_err();
    assert_eq!(notice.title, "This patch is for another version");
    assert!(!path.exists());

    put(d.path(), "Games/NEOGEO/Saga.neo", &rom);
    put(d.path(), "Cache/patched/Autre [EN].neo", b"another game");
    again("back", &better, true);
    let left = std::fs::read_dir(d.path().join("Cache/patched")).unwrap().count();
    assert_eq!(left, 2, "the game and what it is made of");
}

/// A patch past 32 MB is not read; what a console turned off left of a game goes at the next start.
#[test]
fn a_patch_too_heavy_says_so_and_half_a_game_is_swept() {
    let d = card(&rom(), "FR.bps", b"");
    let patch = d.path().join("Patches/NEOGEO/Saga/FR.bps");
    std::fs::File::create(patch).unwrap().set_len((32 << 20) + 1).unwrap();
    assert_eq!(made(d.path()).unwrap_err(), LaunchNotice::patch_too_heavy("FR.bps"));
    let half = put(d.path(), "Cache/patched/game.part", b"half");
    let game = put(d.path(), "Cache/patched/Saga [FR].neo", b"whole");
    slot::root::ensure(d.path());
    assert!(!half.exists() && game.exists());
}

#[test]
fn a_game_given_up_stops_there_and_leaves_nothing() {
    let rom = rom();
    let mut told = rom.clone();
    told[900_000..900_007].copy_from_slice(b"traduit");
    for (file, patch) in [
        ("FR.bps", bps(&rom, &told)),
        ("FR.ups", ups(&rom, &told)),
        ("FR.ips", ips(900_000, b"traduit", None)),
    ] {
        let d = card(&rom, file, &patch);
        assert!(made_until(d.path(), &AtomicBool::new(true)).is_err(), "{file}");
        assert!(!d.path().join("Cache/patched").exists(), "{file}");
    }
}

/// The folder can not be made: a file is in its place, as on a card that takes no write.
#[test]
fn a_card_that_takes_no_write_says_so() {
    let rom = rom();
    let d = card(&rom, "FR.ups", &ups(&rom, &rom[..700_000]));
    put(d.path(), "Cache", b"");
    assert_eq!(made(d.path()).unwrap_err().title, "This game can't be made");
}

#[cfg(feature = "nds")]
#[test]
fn a_nintendo_ds_game_is_made_on_the_card_too() {
    let mut rom = rom();
    rom[0x15c..0x15e].copy_from_slice(&[0x56, 0xcf]);
    let mut told = rom.clone();
    told[900_000..900_007].copy_from_slice(b"traduit");
    for (file, patch, fits) in [
        ("FR.bps", bps(&rom, &told), true),
        ("FR.ups", ups(&rom, &told), true),
        ("FR.ips", ips(900_000, b"traduit", None), true),
        ("FR.ips", ips(0x15c, b"traduit", None), false),
    ] {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Games/NDS/Saga.nds", &rom);
        put(d.path(), &format!("Patches/NDS/Saga/{file}"), &patch);
        match made(d.path()) {
            Ok(path) => {
                assert!(fits && path.ends_with("Cache/patched/Saga [FR].nds"), "{path:?}");
                assert!(std::fs::read(path).unwrap() == told, "{file}");
            }
            Err(notice) => assert!(!fits, "{file}: {notice:?}"),
        }
        assert!(std::fs::read(d.path().join("Games/NDS/Saga.nds")).unwrap() == rom);
    }
}
