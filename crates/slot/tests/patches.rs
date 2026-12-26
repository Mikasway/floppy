//! A patch on the card is a second cartridge beside its original, which is never touched.

mod common;
#[path = "common/patches.rs"]
mod patches;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use patches::{bps, patch_gba, put};
use slot::app::{App, Phase};
use slot::patch::shelf::{hidden, is_patched, own_rom, with_patches};
use slot::session::Session;
use slot_input::{Action, Btn, Millis, RawEvent};
use slot_store::{
    read_slot_state, scan, write_slot_state, Cart, Core, Platform, Recent, ShelfMode, SlotState,
    StateRing, Visibility,
};

fn stems(carts: &[Cart]) -> Vec<&str> {
    carts.iter().map(|c| c.stem.as_str()).collect()
}

fn shelf(root: &Path) -> Vec<Cart> {
    with_patches(root, scan(root).unwrap())
}

fn gba(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

type Files = BTreeMap<String, (Vec<u8>, SystemTime)>;

/// Every file under `dirs`: its bytes and its date.
fn files(root: &Path, dirs: &[&str]) -> Files {
    let mut out = BTreeMap::new();
    let mut left: Vec<PathBuf> = dirs.iter().map(|d| root.join(d)).collect();
    while let Some(dir) = left.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                left.push(path);
                continue;
            }
            let date = e.metadata().unwrap().modified().unwrap();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(name, (std::fs::read(&path).unwrap(), date));
        }
    }
    out
}

fn run(a: &mut App, frames: usize) {
    (0..frames).for_each(|_| a.update(1.0 / 60.0));
}

/// The shelf brought to `stem`.
fn at(a: &mut App, stem: &str) {
    for _ in 0..16 {
        if a.selected_stem() == Some(stem) {
            return;
        }
        common::through(a, Btn::Right);
        run(a, 60);
    }
    panic!("{stem} is not on the shelf: {:?}", a.shelf_stems());
}

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 60, 30);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(&[90; 60 * 30 * 3]).unwrap();
    writer.finish().unwrap();
    out
}

// ------------------------------------------------------------------------------- the shelf

#[test]
fn a_patch_puts_a_second_cartridge_right_after_its_original() {
    let d = common::tmp_root_with_carts(&["Jeu (Japan)", "Kirby", "Pok\u{e9}mon"]);
    let label = put(d.path(), "Labels/GBA/Jeu (Japan).png", b"png");
    put(d.path(), "Patches/GBA/Jeu (Japan)/FR v1.0.BPS", b"any bytes: read at launch");
    // The case and the accents another computer wrote.
    put(d.path(), "Patches/GBA/POKE\u{301}MON/EN.bps", b"");
    put(d.path(), "Patches/GBA/Nobody/FR.bps", b"");
    // Not cartridges: hidden, of another kind, or a folder.
    put(d.path(), "Patches/GBA/Kirby/.FR.bps", b"");
    put(d.path(), "Patches/GBA/Kirby/FR.txt", b"");
    std::fs::create_dir_all(d.path().join("Patches/GBA/Kirby/dir.bps")).unwrap();

    let carts = shelf(d.path());
    let want = ["Jeu (Japan)", "Jeu (Japan) [FR v1.0]", "Kirby", "Pok\u{e9}mon", "Pok\u{e9}mon [EN]"];
    assert_eq!(stems(&carts), want);
    let (original, patched) = (&carts[0], &carts[1]);
    assert!(original.tags.is_empty(), "{:?}", original.tags);
    assert_eq!(patched.tags, ["FR v1.0"]);
    assert_eq!(slot_store::clean_label(&patched.stem), "Jeu");
    assert_eq!((&patched.rom, &patched.label), (&original.rom, &Some(label)));
    assert!(is_patched(patched) && !is_patched(original));
    assert_eq!((own_rom(patched), own_rom(original)), (None, Some(&*original.rom)));

    // Its own label and shell, once it has some.
    let own = put(d.path(), "Labels/GBA/Jeu (Japan) [FR v1.0].png", b"png");
    put(d.path(), "Labels/cart_shell.txt", b"Jeu (Japan) [FR v1.0] = auto 112233 solid\n");
    let carts = shelf(d.path());
    assert_eq!(carts[1].label, Some(own));
    assert_eq!(carts[1].shell.map(|s| s.colour), Some([0x11, 0x22, 0x33]));
    assert_eq!(carts[0].shell, None);

    std::fs::remove_file(d.path().join("Games/GBA/Jeu (Japan).gba")).unwrap();
    assert_eq!(stems(&shelf(d.path())), want[2..]);
}

#[test]
fn a_patch_for_a_game_in_a_zip_and_none_for_a_disc_or_a_romset() {
    let d = common::tmp_root_with_carts(&[]);
    for (rom, game) in [
        ("SNES/Saga.zip", "SNES/Saga"),
        ("PS1/Disc.chd", "PS1/Disc"),
        ("NEOGEO/mslug.zip", "NEOGEO/mslug"),
    ] {
        put(d.path(), &format!("Games/{rom}"), b"");
        put(d.path(), &format!("Patches/{game}/FR.bps"), b"");
    }
    let carts = shelf(d.path());
    let patched: Vec<&Cart> = carts.iter().filter(|c| is_patched(c)).collect();
    assert_eq!(patched.len(), 1);
    assert_eq!(patched[0].stem, "Saga [FR]");
}

/// Two games under one name would write to the same save.
#[test]
fn a_name_already_taken_is_left_to_the_game_that_has_it() {
    let d = common::tmp_root_with_carts(&["Jeu", "JEU [fr]"]);
    put(d.path(), "Patches/GBA/Jeu/FR.bps", b"");
    let carts = shelf(d.path());
    assert_eq!(stems(&carts), ["Jeu", "JEU [fr]"]);
    assert!(carts.iter().all(|c| !is_patched(c)));
}

#[test]
fn what_a_folder_adds_is_bounded() {
    let d = common::tmp_root_with_carts(&["Jeu"]);
    for n in 10..40 {
        put(d.path(), &format!("Patches/GBA/Jeu/{n}.bps"), b"");
    }
    assert_eq!(shelf(d.path()).len(), 1 + 16);

    // 200 bytes at most, "Jeu [" and "]" with them.
    let d = tempfile::Builder::new().prefix("p").tempdir().unwrap();
    put(d.path(), "Games/NES/Jeu.nes", b"");
    for (letter, len) in [("a", 194), ("b", 195)] {
        // Past what Windows takes in one path, only the console can hold it.
        let path = d.path().join(format!("Patches/NES/Jeu/{}.bps", letter.repeat(len)));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if std::fs::write(path, b"").is_err() {
            return;
        }
    }
    let carts = shelf(d.path());
    assert_eq!(carts.iter().map(|c| c.stem.len()).collect::<Vec<_>>(), [3, 200]);
}

#[test]
fn hiding_the_original_hides_its_patched_versions_and_not_the_other_way() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let stem = patch_gba(d.path(), "Emerald");
    for (put_away, left) in [("Emerald", &["Fusion"][..]), (&stem, &["Emerald", "Fusion"])] {
        let mut v = Visibility::default();
        v.set_game(&gba(put_away), true);
        v.save(d.path()).unwrap();
        let mut a = common::boot(d.path());
        assert_eq!(a.shelf_stems(), left);
        a.queue_rescan(scan(d.path()).unwrap());
        run(&mut a, 10);
        assert_eq!(a.shelf_stems(), left, "back after a rescan");
        let shown = shelf(d.path()).iter().filter(|c| !hidden(&v, c)).count();
        assert_eq!(shown, left.len());
    }
}

/// A rescan hands the shelf the card's games alone: their patched versions come back with them,
/// one the player just added included.
#[test]
fn a_rescan_brings_the_patched_cartridges_too() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    patch_gba(d.path(), "Emerald");
    let mut a = common::boot(d.path());
    assert_eq!(a.shelf_stems(), ["Emerald", "Emerald [FR v1]", "Fusion"]);
    patch_gba(d.path(), "Fusion");
    a.queue_rescan(scan(d.path()).unwrap());
    run(&mut a, 10);
    let all = ["Emerald", "Emerald [FR v1]", "Fusion", "Fusion [FR v1]"];
    assert_eq!(a.shelf_stems(), all);
}

// ------------------------------------------------------------------------------ the launch

/// The core is handed a file of the one temporary folder: one launch at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    let guard = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_dir_all(handed());
    guard
}

fn handed() -> PathBuf {
    std::env::temp_dir().join("slot-rom")
}

struct Run {
    s: Session,
    now: Millis,
}

impl Run {
    /// The console started with `stem` in the slot.
    fn seated(root: &Path, platform: Platform, stem: &str) -> Run {
        let state = SlotState {
            cart: Some(stem.into()),
            cart_platform: Some(platform),
            clock_set: true,
            ..read_slot_state(root)
        };
        write_slot_state(root, &state).unwrap();
        Run {
            s: Session::boot(root.to_path_buf()),
            now: 0,
        }
    }

    fn step(&mut self, events: &[RawEvent]) {
        self.now += 16;
        self.s.feed(events.iter().copied(), self.now);
        self.s.update(1.0 / 60.0);
    }

    fn until(&mut self, what: &str, done: impl Fn(&Session) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(&self.s) {
            assert!(Instant::now() < end, "{what}: {:?}", self.s.app().phase());
            self.step(&[]);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn play(&mut self) {
        self.until("never seated", |s| matches!(s.app().phase(), Phase::Playing { .. }));
        self.until("no picture", |s| s.frame().is_some());
    }

    /// Back on the shelf without having started.
    fn comes_back_out(&mut self) {
        self.until("never came back out", |s| {
            assert!(!matches!(s.app().phase(), Phase::Playing { .. }), "it started");
            matches!(s.app().phase(), Phase::Shelf)
        });
        assert!(!self.s.has_core());
        assert!(!handed().exists(), "a file was handed to a core");
    }

    /// Saves a state, then ejects.
    fn save_and_eject(&mut self) {
        for ev in [
            RawEvent::Down(Btn::Select),
            RawEvent::Down(Btn::R1),
            RawEvent::Up(Btn::R1),
            RawEvent::Up(Btn::Select),
            RawEvent::Down(Btn::Menu),
        ] {
            self.step(&[ev]);
        }
        self.until("never ejected", |s| !matches!(s.app().phase(), Phase::Playing { .. }));
        self.step(&[RawEvent::Up(Btn::Menu)]);
        self.until("no shelf", |s| matches!(s.app().phase(), Phase::Shelf));
        self.s.app_mut().finish_writes();
    }
}

fn zipped(name: &str, bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn the_core_is_handed_the_patched_game_and_the_card_is_only_read() {
    let _one = alone();
    let rom: Vec<u8> = (0..40_000u32).map(|i| (i * 7) as u8).collect();
    let game = [b"traduit", &rom[..30_000]].concat();
    for (file, bytes) in [("Saga.smc", rom.clone()), ("Saga.zip", zipped("in/saga.smc", &rom))] {
        let d = common::tmp_root_with_carts(&[]);
        put(d.path(), &format!("Games/SNES/{file}"), &bytes);
        put(d.path(), "Patches/SNES/Saga/FR.bps", &bps(&rom, &game));
        let before = files(d.path(), &["Games", "Patches"]);
        let mut run = Run::seated(d.path(), Platform::Snes, "Saga [FR]");
        run.play();
        assert!(std::fs::read(handed().join("Saga [FR].smc")).unwrap() == game, "{file}");
        assert_eq!(run.s.app().launch_notice(), None);
        run.save_and_eject();
        drop(run);
        assert!(files(d.path(), &["Games", "Patches"]) == before, "{file}");
    }
}

#[test]
fn a_patch_that_does_not_fit_starts_nothing_and_says_why() {
    let _one = alone();
    let rom = vec![7u8; 2000];
    let game = b"traduit".to_vec();
    let mut broken = bps(&rom, &game);
    broken[6] ^= 1;
    for (patch, title) in [
        (bps(b"the European version", &game), "This patch is for another version"),
        (broken, "This patch is damaged"),
        (Vec::new(), "This patch is damaged"),
        (patches::saying(&rom, 65 * 1024 * 1024), "This patch is too big"),
    ] {
        let d = common::tmp_root_with_carts(&[]);
        put(d.path(), "Games/SNES/Saga.sfc", &rom);
        put(d.path(), "Patches/SNES/Saga/FR.bps", &patch);
        let before = files(d.path(), &["Games", "Patches"]);
        let mut run = Run::seated(d.path(), Platform::Snes, "Saga [FR]");
        run.comes_back_out();
        let app = run.s.app();
        let notice = app.launch_notice().expect("nothing said");
        assert_eq!((&*notice.title, &*notice.named), (title, "FR.bps"));
        assert!(app.launch_notice_shown(), "gone before the shelf was back");
        assert!(files(d.path(), &["Games", "Patches"]) == before);
        // The original still starts.
        drop(run);
        let mut run = Run::seated(d.path(), Platform::Snes, "Saga");
        run.play();
        assert_eq!(run.s.app().launch_notice(), None);
    }
}

/// The patch taken off the card with its cartridge in hand: the original must not start under
/// the patched game's name, on its saves.
#[test]
fn a_patch_gone_since_the_shelf_was_read_starts_nothing() {
    let _one = alone();
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let stem = patch_gba(d.path(), "Emerald");
    let mut run = Run::seated(d.path(), Platform::Gba, &stem);
    std::fs::remove_dir_all(d.path().join("Patches")).unwrap();
    run.comes_back_out();
    let notice = run.s.app().launch_notice().expect("nothing said");
    assert_eq!(notice.title, "This file can't be read");
}

#[test]
fn each_version_keeps_its_own_saves_and_states() {
    let _one = alone();
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let patched = patch_gba(d.path(), "Emerald");
    let states = |stem: &str| StateRing::new(d.path(), Platform::Gba, Core::Mgba, stem);
    for (played, other) in [("Emerald", &*patched), (&*patched, "Emerald")] {
        put(d.path(), &format!("Saves/GBA/{other}.sav"), other.as_bytes());
        states(other).push(&[9; 64], b"png", "2026-08-09_00-00-00").unwrap();
        states(other).write_resume(&[8; 8]).unwrap();
        // All that is not the played game's.
        let others = || -> Files {
            let mine = |name: &str| {
                name.contains(&format!("/{played}/")) || name.ends_with(&format!("/{played}.sav"))
            };
            let all = files(d.path(), &["Saves", "States"]);
            all.into_iter().filter(|(name, _)| !mine(name)).collect()
        };
        let before = others();
        assert!(before.len() >= 3, "{:?}", before.keys());
        let count = states(played).list().unwrap().len();
        let mut run = Run::seated(d.path(), Platform::Gba, played);
        run.play();
        run.save_and_eject();
        drop(run);
        assert_eq!(states(played).list().unwrap().len(), count + 1, "{played}: no state");
        assert!(states(played).has_resume());
        let after = others();
        assert!(after == before, "{played} touched the other: {:?}", after.keys());
    }
}

// ----------------------------------------------------------- what is done from a cartridge

/// What the shelf does from a cartridge, done on a patched one: the original, its label and
/// the patch keep their bytes and their date, and the choices are the patched game's alone.
#[test]
fn nothing_done_from_a_patched_cartridge_touches_the_original_or_the_patch() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let stem = patch_gba(d.path(), "Emerald");
    put(d.path(), "Labels/GBA/Emerald.png", &png());
    let kept = ["Games", "Patches", "Labels"];
    let before = files(d.path(), &kept);
    let mut a = common::boot(d.path());
    at(&mut a, &stem);
    a.apply(Action::Favorite);
    common::hold(&mut a, Btn::X, 1200);
    // Another core, kept.
    common::through(&mut a, Btn::Start);
    run(&mut a, 120);
    common::through(&mut a, Btn::Right);
    run(&mut a, 120);
    common::through(&mut a, Btn::A);
    run(&mut a, 120);
    let core = |stem: &str| slot_store::core_for_platform(d.path(), stem, Platform::Gba, Core::Mgba);
    assert_eq!((core(&stem), core("Emerald")), (Core::Gpsp, Core::Mgba));
    a.apply(Action::PowerHold);
    drop(a);
    assert!(files(d.path(), &kept) == before);
    let state = read_slot_state(d.path());
    assert_eq!((state.favorites, state.finished), (vec![gba(&stem)], vec![gba(&stem)]));
}

/// The studio writes the label of the cartridge it was opened on. Putting back the label a
/// patched one takes from its original takes its own away, and only its own.
#[test]
fn the_studio_never_writes_the_originals_label() {
    use slot::art::make::{apply_label, keep_existing, kept_label};
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let stem = patch_gba(d.path(), "Emerald");
    let label = put(d.path(), "Labels/GBA/Emerald.png", &png());
    let cart = shelf(d.path()).remove(1);
    // Taking its label away would show the original's again: not offered.
    let offered = |cart: &Cart| {
        let studio = slot::studio::Studio::new(cart.clone(), false);
        studio.sheet.contains(&slot::studio::LabelKind::Hand)
    };
    assert!(!offered(&cart) && offered(&shelf(d.path())[0]));
    let kept_as_is = ["Games", "Patches", "Labels"];
    let before = files(d.path(), &kept_as_is);
    let picked = put(d.path(), "Cache/art/studio/real.png", &png());
    // Another label put on it, as the studio does, then the one it had.
    keep_existing(d.path(), &cart).unwrap();
    apply_label(d.path(), &cart, Some(&picked)).unwrap();
    let own = d.path().join(format!("Labels/GBA/{stem}.png"));
    assert!(own.is_file());
    assert_eq!(shelf(d.path())[1].label.as_ref(), Some(&own));
    let kept = kept_label(d.path(), &cart).expect("the label it had cannot be put back");
    assert_eq!(kept, None);
    apply_label(d.path(), &cart, kept.as_deref()).unwrap();
    assert_eq!(shelf(d.path())[1].label.as_ref(), Some(&label));
    assert!(files(d.path(), &kept_as_is) == before);
}

// -------------------------------------------------------------- the lists kept by name

/// The shelves L1 / R1 go through, and what is on each.
fn wall(a: &mut App) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for _ in 0..16 {
        let stems = a.shelf_stems().iter().map(|s| s.to_string()).collect();
        if out.insert(a.shelf_platform_name().unwrap_or_default().to_string(), stems).is_some() {
            break;
        }
        common::through(a, Btn::R1);
        run(a, 60);
    }
    out
}

#[test]
fn a_patched_game_is_an_ordinary_one_in_every_list() {
    const ARIA: &str = "Castlevania - Aria of Sorrow (Europe)";
    let d = common::tmp_root_with_carts(&[]);
    put(d.path(), &format!("Games/GBA/{ARIA}.gba"), &[0; 0x100]);
    put(d.path(), "Games/GBA/Castlevania (Europe).gba", &[0; 0x100]);
    let stem = patch_gba(d.path(), ARIA);
    put(d.path(), "Config/series.txt", b"Finished Games\nCastlevania\n");
    let state = SlotState {
        clock_set: true,
        favorites: vec![gba(&stem)],
        recents: vec![gba(&stem)],
        finished: vec![gba(&stem)],
        show_recents: true,
        shelf_mode: ShelfMode::Collections,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let wall = wall(&mut App::boot(d.path()));
    for list in ["Recents", "Favorites", "Completed"] {
        assert_eq!(wall.get(list), Some(&vec![stem.clone()]), "{list}: {wall:?}");
    }
    // A series shows each game once, whatever its versions: the original stands for both.
    let series = wall.get("Castlevania").expect("no series shelf");
    assert!(series.len() == 2 && !series.contains(&stem), "{series:?}");
}

/// The patch taken away: the game leaves its lists on the shelf, and is back in them with it.
#[test]
fn a_patch_put_back_finds_its_place_in_the_lists() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let stem = patch_gba(d.path(), "Emerald");
    let state = SlotState {
        clock_set: true,
        favorites: vec![gba(&stem)],
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let away = d.path().join("away");
    std::fs::rename(d.path().join("Patches"), &away).unwrap();
    let mut a = App::boot(d.path());
    assert_eq!(a.shelf_stems(), ["Emerald"]);
    a.apply(Action::PowerHold);
    drop(a);
    std::fs::rename(&away, d.path().join("Patches")).unwrap();
    assert_eq!(read_slot_state(d.path()).favorites, [gba(&stem)]);
    let a = App::boot(d.path());
    assert!(a.is_favorite(Platform::Gba, &stem));
}
