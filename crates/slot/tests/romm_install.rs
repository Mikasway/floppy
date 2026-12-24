use std::io::Write;
use std::path::Path;

use slot::romm::install::{free_space, install, sweep, Stopped, TEMP_DIR};
use slot::romm::platforms::target;
use slot::romm::{
    Api, ApiError, Cancel, Install, Outcome, Pending, Poll, RomFile, RomInfo, RommConf,
};
use tempfile::tempdir;

struct Fake {
    files: Vec<RomFile>,
    asked: std::sync::Mutex<Vec<String>>,
    slug: &'static str,
    name: String,
    bytes: Vec<u8>,
    fail: Option<ApiError>,
    /// The size the server announces, when it is not that of `bytes`.
    announced: Option<u64>,
}

impl Fake {
    fn new(slug: &'static str, name: &str, bytes: Vec<u8>) -> Self {
        Fake {
            slug,
            files: Vec::new(),
            asked: std::sync::Mutex::default(),
            name: name.to_string(),
            bytes,
            fail: None,
            announced: None,
        }
    }
}

impl Api for Fake {
    fn version(&self) -> Result<String, ApiError> {
        Ok("5.4.0".into())
    }
    fn pair_start(&self, _: &RommConf) -> Result<Pending, ApiError> {
        Err(ApiError::Offline)
    }
    fn pair_poll(&self, _: &str) -> Result<Poll, ApiError> {
        Err(ApiError::Offline)
    }
    fn enable_install(&self, _: &str, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    fn claim(&self) -> Result<Vec<Install>, ApiError> {
        Ok(Vec::new())
    }
    fn device_exists(&self) -> Result<bool, ApiError> {
        Ok(true)
    }
    fn rom(&self, _: u64) -> Result<RomInfo, ApiError> {
        Ok(RomInfo {
            platform_slug: self.slug.into(),
            fs_name: self.name.clone(),
            files: self.files.clone(),
        })
    }
    fn download(
        &self,
        _: u64,
        name: &str,
        _: &[u64],
        to: &Path,
        room: &slot::romm::Room,
        cancel: &Cancel,
    ) -> Result<(), ApiError> {
        self.asked.lock().unwrap().push(name.to_string());
        let len = self.announced.unwrap_or(self.bytes.len() as u64);
        room.check(len, len)?;
        std::fs::write(to, &self.bytes).unwrap();
        if let Some(e) = &self.fail {
            if *e == ApiError::Cancelled {
                cancel.set();
            }
            return Err(e.clone());
        }
        Ok(())
    }
    fn report(&self, _: &str, _: &Outcome) -> Result<(), ApiError> {
        Ok(())
    }
    fn delete_device(&self) -> Result<(), ApiError> {
        Ok(())
    }
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }
    out
}

fn req() -> Install {
    Install {
        id: "r1".into(),
        rom_id: 7,
        file_ids: vec![1],
    }
}

fn roomy(_: &Path) -> u64 {
    u64::MAX
}

fn run(root: &Path, api: &Fake) -> Result<slot::romm::install::Finished, Stopped> {
    slot::root::ensure(root);
    install(root, api, &req(), &Cancel::default(), roomy)
}

fn failed_with(r: Result<slot::romm::install::Finished, Stopped>) -> String {
    match r.unwrap().outcome {
        Outcome::Failed(reason) => reason,
        other => panic!("{other:?}"),
    }
}

fn temps_empty(root: &Path) -> bool {
    std::fs::read_dir(root.join(TEMP_DIR))
        .unwrap()
        .next()
        .is_none()
}

/// Every platform RomM names that has a shelf here, with a file it is played from.
const PLAYED: [(&str, &str, &str); 17] = [
    ("gb", "Games/GB", "Game.gb"),
    ("gbc", "Games/GBC", "Game.gbc"),
    ("GBA", "Games/GBA", "Game.gba"),
    ("nes", "Games/NES", "Game.nes"),
    ("famicom", "Games/NES", "Game.nes"),
    ("fds", "Games/NES", "Game.fds"),
    ("snes", "Games/SNES", "Game.sfc"),
    ("sfam", "Games/SNES", "Game.smc"),
    ("genesis", "Games/MD", "Game.md"),
    ("sms", "Games/SMS", "Game.sms"),
    ("gamegear", "Games/GG", "Game.gg"),
    ("psx", "Games/PS1", "Game.chd"),
    ("psx", "Games/PS1", "Game.pbp"),
    ("psp", "Games/PSP", "Game.iso"),
    ("psp", "Games/PSP", "Game.cso"),
    ("neogeoaes", "Games/NEOGEO", "Game.neo"),
    ("neogeomvs", "Games/NEOGEO", "mslug.neo"),
];

#[test]
fn a_game_of_each_platform_lands_in_its_folder() {
    for (slug, dir, name) in PLAYED {
        let d = tempdir().unwrap();
        let done = run(d.path(), &Fake::new(slug, name, b"rom".to_vec())).unwrap();
        assert_eq!(done.outcome, Outcome::Done, "{slug} {name}");
        let landed = std::fs::read(d.path().join(dir).join(name));
        assert_eq!(landed.unwrap(), b"rom", "{slug} {name}");
        assert!(temps_empty(d.path()), "{slug} {name}");
    }
}

#[test]
fn a_ds_game_installs_where_the_console_plays_them() {
    let d = tempdir().unwrap();
    let api = Fake::new("nds", "Game.nds", b"rom".to_vec());
    let out = run(d.path(), &api).unwrap().outcome;
    let landed = d.path().join("Games/NDS/Game.nds").exists();
    assert_eq!(landed, cfg!(feature = "nds"));
    assert_eq!(out == Outcome::Done, cfg!(feature = "nds"));
}

#[test]
fn plain_rom_lands_in_its_folder() {
    let d = tempdir().unwrap();
    let api = Fake::new("gb", "Tetris.gb", b"rom".to_vec());
    let done = run(d.path(), &api).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(done.stem.as_deref(), Some("Tetris"));
    assert_eq!(
        std::fs::read(d.path().join("Games/GB/Tetris.gb")).unwrap(),
        b"rom"
    );
    assert!(temps_empty(d.path()));
}

#[test]
fn zip_with_one_rom_installs_under_the_inner_name() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("readme.txt", b"hi"), ("Game.gba", b"gba-bytes")]);
    let api = Fake::new("gba", "Pack.zip", z);
    let done = run(d.path(), &api).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(done.stem.as_deref(), Some("Game"));
    assert_eq!(
        std::fs::read(d.path().join("Games/GBA/Game.gba")).unwrap(),
        b"gba-bytes"
    );
    assert!(temps_empty(d.path()));
}

#[test]
fn zip_with_two_roms_fails() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("A.gba", b"a"), ("B.gba", b"b")]);
    let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.zip", z)));
    assert_eq!(reason, "Zip holds more than one ROM");
    assert!(temps_empty(d.path()));
}

#[test]
fn zip_with_no_rom_fails() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("readme.txt", b"a")]);
    let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.zip", z)));
    assert_eq!(reason, "Zip holds no playable ROM");
}

#[test]
fn a_neo_geo_zip_is_the_game_and_is_kept_as_it_is() {
    let z = zip_of(&[("201-p1.p1", b"program"), ("201-c1.c1", b"sprites")]);
    for (slug, bytes) in [("neogeomvs", z), ("neogeoaes", b"never opened".to_vec())] {
        let d = tempdir().unwrap();
        let done = run(d.path(), &Fake::new(slug, "mslug.zip", bytes.clone())).unwrap();
        assert_eq!(done.outcome, Outcome::Done);
        assert_eq!(done.stem.as_deref(), Some("mslug"));
        let landed = std::fs::read(d.path().join("Games/NEOGEO/mslug.zip"));
        assert_eq!(landed.unwrap(), bytes);
    }
}

#[test]
fn the_neo_geo_system_files_are_not_games() {
    for name in ["neogeo.zip", "AES.zip"] {
        let d = tempdir().unwrap();
        let api = Fake::new("neogeomvs", name, b"x".to_vec());
        assert_eq!(failed_with(run(d.path(), &api)), "Unsupported file type");
        assert!(api.asked.lock().unwrap().is_empty(), "{name}");
    }
}

#[test]
fn a_zip_inside_a_zip_is_not_a_game() {
    let inner = zip_of(&[("Game.gba", b"rom")]);
    let d = tempdir().unwrap();
    let z = zip_of(&[("Game.zip", &inner)]);
    let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.zip", z)));
    assert_eq!(reason, "Zip holds no playable ROM");

    let z = zip_of(&[("Extra.zip", &inner), ("Game.gba", b"rom")]);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.stem.as_deref(), Some("Game"));
}

#[test]
fn a_zipped_disc_installs_unpacked() {
    for (slug, dir, name) in [
        ("psx", "Games/PS1", "Game.chd"),
        ("psp", "Games/PSP", "Game.iso"),
    ] {
        let d = tempdir().unwrap();
        let z = zip_of(&[("readme.txt", b"hi"), (name, b"disc")]);
        let done = run(d.path(), &Fake::new(slug, "Pack.zip", z)).unwrap();
        assert_eq!(done.outcome, Outcome::Done, "{slug}");
        let landed = std::fs::read(d.path().join(dir).join(name));
        assert_eq!(landed.unwrap(), b"disc", "{slug}");
    }
}

const MULTI_FILE: &str = "Multi-file ROMs are not supported";

#[test]
fn a_cue_alone_is_refused() {
    let d = tempdir().unwrap();
    let api = Fake::new("psx", "Game.cue", b"x".to_vec());
    assert_eq!(failed_with(run(d.path(), &api)), MULTI_FILE);
    assert!(api.asked.lock().unwrap().is_empty());
}

#[test]
fn an_m3u_alone_is_refused() {
    let d = tempdir().unwrap();
    let api = Fake::new("psx", "Game.M3U", b"x".to_vec());
    assert_eq!(failed_with(run(d.path(), &api)), MULTI_FILE);
    assert!(api.asked.lock().unwrap().is_empty());
}

#[test]
fn a_zip_of_a_cue_and_its_track_is_refused() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("Game.cue", b"sheet"), ("Game.bin", b"track")]);
    let reason = failed_with(run(d.path(), &Fake::new("psx", "Pack.zip", z)));
    assert_eq!(reason, MULTI_FILE);
    assert!(!d.path().join("Games/PS1/Game.cue").exists());
    assert!(temps_empty(d.path()));
}

/// A zip of `count` empty files, then the game.
fn crowded(count: usize) -> Vec<u8> {
    let names: Vec<String> = (0..count).map(|n| format!("{n}.txt")).collect();
    let mut entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    entries.push(("Game.gba", b"rom"));
    zip_of(&entries)
}

#[test]
fn a_zip_holds_4096_files_at_most() {
    let d = tempdir().unwrap();
    let reason = failed_with(run(d.path(), &Fake::new("gba", "P.zip", crowded(4096))));
    assert_eq!(reason, "Zip holds too many files");
    assert!(temps_empty(d.path()));
    let done = run(d.path(), &Fake::new("gba", "P.zip", crowded(4095))).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
}

#[test]
fn a_zip_with_a_comment_installs() {
    let d = tempdir().unwrap();
    let mut z = zip_of(&[("Game.gba", b"rom")]);
    let comment = b"TORRENTZIPPED-0A1B2C3D";
    let at = z.len() - 2;
    z[at..].copy_from_slice(&(comment.len() as u16).to_le_bytes());
    z.extend_from_slice(comment);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
}

#[test]
fn seven_z_fails() {
    let d = tempdir().unwrap();
    let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.7z", b"x".to_vec())));
    assert_eq!(reason, "Unsupported file type");
}

#[test]
fn a_platform_with_no_shelf_is_refused_before_any_download() {
    for slug in [
        "arcade",
        "neo-geo-cd",
        "psp-minis",
        "gbav",
        "ports",
        "my-own",
        "",
    ] {
        let d = tempdir().unwrap();
        let api = Fake::new(slug, "Game.zip", b"x".to_vec());
        let reason = failed_with(run(d.path(), &api));
        assert_eq!(reason, "This console does not play this platform", "{slug}");
        assert!(api.asked.lock().unwrap().is_empty(), "{slug}");
    }
}

#[test]
fn multi_file_rom_fails() {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    let mut r = req();
    r.file_ids = vec![1, 2];
    let api = Fake::new("gba", "Game.gba", b"x".to_vec());
    let out = install(d.path(), &api, &r, &Cancel::default(), roomy);
    assert_eq!(failed_with(out), "Multi-file ROMs are not supported");
}

#[test]
fn same_name_is_already_installed() {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Game.gba"), b"mine").unwrap();
    let api = Fake::new("gba", "Game.gba", b"theirs".to_vec());
    let done = run(d.path(), &api).unwrap();
    assert_eq!(done.outcome, Outcome::AlreadyInstalled);
    assert_eq!(
        std::fs::read(d.path().join("Games/GBA/Game.gba")).unwrap(),
        b"mine"
    );

    let z = zip_of(&[("Game.gba", b"theirs")]);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.outcome, Outcome::AlreadyInstalled);
    assert_eq!(
        std::fs::read(d.path().join("Games/GBA/Game.gba")).unwrap(),
        b"mine"
    );
    assert!(temps_empty(d.path()));
}

#[test]
fn a_game_already_there_in_other_letters_is_not_replaced() {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    let mine = d.path().join("Games/SNES/GAME.SFC");
    std::fs::write(&mine, b"mine").unwrap();
    let z = zip_of(&[("Game.sfc", b"theirs")]);
    for api in [
        Fake::new("snes", "Game.sfc", b"theirs".to_vec()),
        Fake::new("sfam", "Pack.zip", z),
    ] {
        let done = run(d.path(), &api).unwrap();
        assert_eq!(done.outcome, Outcome::AlreadyInstalled);
        assert_eq!(std::fs::read(&mine).unwrap(), b"mine");
        assert!(temps_empty(d.path()));
    }
}

#[test]
fn zip_entry_with_parent_path_stays_in_the_folder() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("../../evil.gba", b"evil")]);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
    assert!(d.path().join("Games/GBA/evil.gba").is_file());
    assert!(!d.path().join("evil.gba").exists());
}

#[test]
fn zip_entry_with_a_trailing_space_is_trimmed() {
    let d = tempdir().unwrap();
    let z = zip_of(&[("Game.gba ", b"x")]);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
    assert!(d.path().join("Games/GBA/Game.gba").is_file());
}

#[test]
fn name_with_a_slash_stays_in_the_folder() {
    let d = tempdir().unwrap();
    let api = Fake::new("gba", "../../evil.gba", b"x".to_vec());
    let done = run(d.path(), &api).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
    assert!(d.path().join("Games/GBA/evil.gba").is_file());
    assert!(!d.path().join("evil.gba").exists());
}

#[cfg(unix)]
#[test]
fn rename_failure_says_it_could_not_save() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    let games = d.path().join("Games/GBA");
    std::fs::set_permissions(&games, std::fs::Permissions::from_mode(0o555)).unwrap();
    let api = Fake::new("gba", "Game.gba", b"x".to_vec());
    let out = run(d.path(), &api);
    std::fs::set_permissions(&games, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(failed_with(out), "Could not save the game");
    assert!(temps_empty(d.path()));
}

#[test]
fn write_error_fails_at_once_with_no_retry() {
    let d = tempdir().unwrap();
    let mut api = Fake::new("gba", "Game.gba", b"x".to_vec());
    api.fail = Some(ApiError::Write("disk".into()));
    assert_eq!(failed_with(run(d.path(), &api)), "Card is full");
    assert!(temps_empty(d.path()));
}

#[test]
fn errors_map_to_stops() {
    for (err, want) in [
        (ApiError::Offline, Stopped::Offline),
        (ApiError::Server(502), Stopped::Transient),
        (ApiError::Truncated, Stopped::Transient),
        (ApiError::NotFound, Stopped::Lost(ApiError::NotFound)),
        (
            ApiError::Unauthorized,
            Stopped::Lost(ApiError::Unauthorized),
        ),
    ] {
        let d = tempdir().unwrap();
        let mut api = Fake::new("gba", "Game.gba", b"x".to_vec());
        api.fail = Some(err);
        assert_eq!(run(d.path(), &api), Err(want));
        assert!(temps_empty(d.path()));
    }
    let d = tempdir().unwrap();
    let mut api = Fake::new("gba", "Game.gba", b"x".to_vec());
    api.fail = Some(ApiError::Client(403));
    assert!(failed_with(run(d.path(), &api)).contains("403"));
}

#[test]
fn a_folder_rom_with_one_file_installs_under_that_file_name() {
    let d = tempdir().unwrap();
    let mut api = Fake::new("gba", "Folder", b"x".to_vec());
    api.files = vec![
        RomFile {
            id: 1,
            file_name: "Game.gba".into(),
        },
        RomFile {
            id: 2,
            file_name: "Notes.txt".into(),
        },
    ];
    let out = run(d.path(), &api).unwrap();
    assert_eq!(out.outcome, Outcome::Done);
    assert!(d.path().join("Games/GBA/Game.gba").exists());
    assert_eq!(*api.asked.lock().unwrap(), ["Game.gba"]);
}

#[test]
fn cancel_leaves_no_temp_and_no_rom() {
    let d = tempdir().unwrap();
    let mut api = Fake::new("gba", "Game.gba", b"x".to_vec());
    api.fail = Some(ApiError::Cancelled);
    assert_eq!(run(d.path(), &api), Err(Stopped::Cancelled));
    assert!(temps_empty(d.path()));
    assert!(!d.path().join("Games/GBA/Game.gba").exists());
}

#[test]
fn sweep_clears_temps() {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    std::fs::write(d.path().join(TEMP_DIR).join("a.part"), b"x").unwrap();
    sweep(d.path());
    assert!(temps_empty(d.path()));
    std::fs::write(d.path().join(TEMP_DIR).join("b.rom"), b"x").unwrap();
    slot::root::ensure(d.path());
    assert!(temps_empty(d.path()));
}

/// `zip`, saying its one entry unpacks to `size` bytes, in its header and in its directory.
fn announcing(mut zip: Vec<u8>, size: u32) -> Vec<u8> {
    let at = |sig: &[u8]| zip.windows(4).position(|w| w == sig).unwrap();
    let sizes = [at(b"PK\x03\x04") + 22, at(b"PK\x01\x02") + 24];
    for from in sizes {
        zip[from..from + 4].copy_from_slice(&size.to_le_bytes());
    }
    zip
}

#[test]
fn a_zip_that_unpacks_past_its_announced_size_installs_nothing() {
    let rom = vec![7u8; 300_000];
    for said in [0, 10, 299_999] {
        let d = tempdir().unwrap();
        let z = announcing(zip_of(&[("Game.gba", &rom)]), said);
        let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.zip", z)));
        assert_eq!(reason, "Zip could not be read", "{said}");
        assert!(temps_empty(d.path()), "{said}");
        assert!(!d.path().join("Games/GBA/Game.gba").exists(), "{said}");
    }
    let d = tempdir().unwrap();
    let z = announcing(zip_of(&[("Game.gba", &rom)]), 300_000);
    let done = run(d.path(), &Fake::new("gba", "Pack.zip", z)).unwrap();
    assert_eq!(done.outcome, Outcome::Done);
}

#[test]
fn a_zip_whose_game_is_too_big_installs_nothing() {
    let d = tempdir().unwrap();
    let rom = vec![0u8; target("gba").unwrap().max as usize + 1];
    let z = zip_of(&[("Game.gba", &rom)]);
    let reason = failed_with(run(d.path(), &Fake::new("gba", "Pack.zip", z)));
    assert_eq!(reason, "Game is too big");
    assert!(temps_empty(d.path()));
    assert!(!d.path().join("Games/GBA/Game.gba").exists());
}

#[test]
fn a_download_that_is_too_big_fails_with_its_reason() {
    let d = tempdir().unwrap();
    let mut api = Fake::new("gba", "Game.gba", vec![7u8; 64]);
    api.fail = Some(ApiError::TooBig);
    assert_eq!(failed_with(run(d.path(), &api)), "Game is too big");
    assert!(temps_empty(d.path()));
}

#[test]
fn each_platform_has_its_own_biggest_game() {
    const MIB: u64 = 1024 * 1024;
    let mut limits = vec![
        ("gba", "Game.gba", 64 * MIB),
        ("snes", "Game.sfc", 64 * MIB),
        ("neogeoaes", "Game.neo", 256 * MIB),
        ("psx", "Game.chd", 4096 * MIB - 1),
        ("psp", "Game.iso", 4096 * MIB - 1),
    ];
    if cfg!(feature = "nds") {
        limits.push(("nds", "Game.nds", 512 * MIB));
    }
    for (slug, name, max) in limits {
        for (len, fits) in [(max, true), (max + 1, false)] {
            let d = tempdir().unwrap();
            let mut api = Fake::new(slug, name, b"rom".to_vec());
            api.announced = Some(len);
            let out = run(d.path(), &api).unwrap();
            assert_eq!(out.outcome == Outcome::Done, fits, "{slug} {len}");
            assert_eq!(out.too_big(), !fits, "{slug} {len}");
        }
    }
}

#[test]
fn full_card_fails() {
    fn tight(_: &Path) -> u64 {
        10
    }
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    let z = zip_of(&[("Game.gba", &[7u8; 4096])]);
    let out = install(
        d.path(),
        &Fake::new("gba", "Pack.zip", z),
        &req(),
        &Cancel::default(),
        tight,
    );
    assert_eq!(failed_with(out), "Card is full");
    assert!(temps_empty(d.path()));
    assert!(!d.path().join("Games/GBA/Game.gba").exists());
}

#[test]
fn a_game_with_no_room_for_its_announced_size_leaves_the_card_alone() {
    const LEN: u64 = 700 * 1024 * 1024;
    fn short(_: &Path) -> u64 {
        LEN + slot::server::RESERVE - 1
    }
    fn just_enough(_: &Path) -> u64 {
        LEN + slot::server::RESERVE
    }
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    let mut api = Fake::new("psx", "Game.chd", b"disc".to_vec());
    api.announced = Some(LEN);
    let out = install(d.path(), &api, &req(), &Cancel::default(), short);
    assert_eq!(failed_with(out), "Card is full");
    assert!(temps_empty(d.path()));
    assert!(!d.path().join("Games/PS1/Game.chd").exists());
    let out = install(d.path(), &api, &req(), &Cancel::default(), just_enough);
    assert_eq!(out.unwrap().outcome, Outcome::Done);
}

#[test]
fn free_space_reads_the_real_card() {
    let d = tempdir().unwrap();
    assert!(free_space(d.path()) > 0);
}
