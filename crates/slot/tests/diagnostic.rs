use slot::diagnostic::{failed_launch, report, size, Facts, Logs};
use slot::diagnostic_mask::{Mask, MASKED};
use std::path::Path;

const SLOT_LOG: &str = "\
slot: backlight backlight (0 to 255), battery axp2202-battery, rtc0, motor vibrator
slot: fb0 hint 640x480
slot: wifi: joining Livebox-A1B2C
slot: wifi: got 192.168.1.42 from 192.168.1.1, mac a4:91:b1:0c:5e:7f
slot: emu: loading /mnt/sdcard/Roms/GBA/Metroid Fusion (Europe).gba at 5123.4 ms
slot: emu: ready at 5301.0 ms
slot: romm: https://romm.chezmoi.example:8443/api/roms: connection refused
slot: romm: token rmm_Zx81QpLw93HhT refused
slot: achievements: login as MikaRetro failed
slot: server: http://192.168.1.42/?pin=7391
slot: emu: loading /mnt/sdcard/Roms/PS1/Wipeout 3 (Europe).chd at 81234.9 ms
slot: could not load /mnt/sdcard/Roms/PS1/Wipeout 3 (Europe).chd: the core refused the disc
slot: invite: ble nickname \"Zorglub\" from a4:91:b1:0c:5e:7f at 81300 ms, 4 ms after its first advert
slot: update: could not reach the release: timed out
";

const PREVIOUS_LOG: &str = "\
slot: emu: loading /mnt/sdcard/Roms/SNES/Super Metroid (Europe).sfc at 4100.2 ms
slot: emu: ready at 4190.7 ms
slot: save: /home/camille/backup/Super Metroid.srm: Permission denied
slot: update trial: this version runs, kept
";

const SESSION_LOG: &str = "\
2026-12-19 20:02:11 update: 1.4.1 to 1.4.2
2026-12-19 20:02:40 update: installed, restarting
2026-12-20 21:14:03 external psp: /mnt/sdcard/Roms/PSP/Lumines (Europe).iso
2026-12-20 21:14:09 external psp: back (139)
";

const UPDATE_LOG: &str = "\
slot: update: /mnt/sdcard/System/update/slot.new
slot: update: sync.conf peer Console de Camille unreadable
";

const EXTERNAL_LOG: &str = "\
PPSSPP 1.17 starting
Loading /mnt/sdcard/Roms/PSP/Lumines (Europe).iso
E: could not create the GL context for user camille@console
Segmentation fault
";

const CARD_LOG: &str = "\
2026-12-18_09-10-11 alarm on read-only true build 3F2A91C
  write failed: Saves/GBA/Metroid Fusion (Europe).sav: Read-only file system
  kernel: FAT-fs (mmcblk1p1): error, invalid access to FAT
";

const CRASH_LOG: &str =
    "2026-12-17 22:01:45 pid=812 signal=11 thread=slot-emu exe=/mnt/sdcard/System/slot\n";

const SLEEP_LOG: &str = "\
2026-12-20_21-14-03 capot fermé : sauvegarde rangée en 84 ms, écran éteint en 16 ms, son coupé en 32 ms
2026-12-20_21-18-15 réveil après 4 min 12 s : écran rallumé en 266 ms à l'essai 2, son prêt en 16 ms, Wi-Fi revenu en 6,2 s
";

const POWER_OFF_LOG: &str = "1766265600 poweroff: sync returned, about to signal init\n";

/// Every secret of the fixtures: none may be read in a report.
const SECRETS: [&str; 23] = [
    "Zorglub",
    "Livebox",
    "A1B2C",
    "tartiflette",
    "192.168",
    "a4:91:b1",
    "0c:5e:7f",
    "chezmoi",
    "8443",
    "rmm_Zx81QpLw93HhT",
    "Zx81",
    "MikaRetro",
    "mikaretro",
    "aB3dE5fG7hJ9",
    "7391",
    "camille",
    "Camille",
    "3fa2c19b7d0e4a61",
    "9b8a7c6d5e4f3a2b",
    "00112233445566778899",
    "7c9e6679",
    "0f1e2d3c4b5a6978",
    "hunter2",
];

fn mask() -> Mask {
    let mut mask = Mask::new();
    mask.root(Path::new("/mnt/sdcard"));
    mask.code("7391");
    for conf in [
        "network={\n\tssid=4c697665626f782d4131423243\n\tpsk=\"tartiflette du 74\"\n}\n",
        "protocol=https\nserver=romm.chezmoi.example\nport=8443\nclient_id=0f1e2d3c4b5a69788796a5b4c3d2e1f0\ndevice_id=7c9e6679-7425-40de-944b-e07fc1f90ae7\ntoken=rmm_Zx81QpLw93HhT\n",
        "id=3fa2c19b7d0e4a61\ngroup=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\npeer=9b8a7c6d5e4f3a2b|1766400000|Console de Camille\n",
        "enabled = true\nusername = \"MikaRetro\"\ntoken = \"aB3dE5fG7hJ9\"\n",
        "ssh_password=hunter2-ssh\n",
    ] {
        mask.config(conf);
    }
    mask
}

fn facts() -> Facts {
    Facts {
        version: "1.4.2".into(),
        build: "3F2A91C".into(),
        date: "2026-12-18".into(),
        device: Some("Anbernic RG34XXSP".into()),
        screen: Some("U:720x480p-60".into()),
        cores: vec![
            ("Game Boy Advance".into(), "mGBA".into()),
            ("Super Nintendo".into(), "Snes9x 2005".into()),
            ("PlayStation".into(), "PCSX".into()),
            ("PlayStation Portable".into(), "PPSSPP".into()),
        ],
        cores_chosen_by_hand: 3,
        psp_engine_broken: true,
        space: Some((13_207_024_435, 63_780_683_776)),
        wifi_connected: true,
        wifi_saved: 2,
        services: vec![
            ("RomM".into(), true),
            ("RetroAchievements".into(), true),
            ("Synchronisation entre consoles".into(), false),
        ],
        logs: Logs {
            current: Some(SLOT_LOG.into()),
            previous: Some(PREVIOUS_LOG.into()),
            session: Some(SESSION_LOG.into()),
            update: Some(UPDATE_LOG.into()),
            external: Some(EXTERNAL_LOG.into()),
            card: Some(CARD_LOG.into()),
            crashes: Some(CRASH_LOG.into()),
            sleep: Some(SLEEP_LOG.into()),
            power_off: Some(POWER_OFF_LOG.into()),
        },
    }
}

#[test]
fn no_secret_of_the_card_is_in_the_report() {
    let text = report(&facts(), &mask());
    for secret in SECRETS {
        assert!(
            !text.contains(secret),
            "{secret:?} is in the report:\n{text}"
        );
    }
    assert!(text.contains(MASKED));
    // The example kept beside the art work, read line by line before it is shown.
    if let Some(path) = std::env::var_os("DIAGNOSTIC_EXAMPLE") {
        std::fs::write(path, &text).unwrap();
    }
}

#[test]
fn the_report_says_what_runs_and_what_went_wrong() {
    let text = report(&facts(), &mask());
    for said in [
        "RAPPORT DE DIAGNOSTIC FLOPPY",
        "  Floppy 1.4.2 (3F2A91C, 2026-12-18)",
        "  modèle : Anbernic RG34XXSP",
        "  écran : U:720x480p-60",
        "  Super Nintendo : Snes9x 2005",
        "  jeux avec un moteur choisi à la main : 3",
        "  PPSSPP autonome : en panne ici",
        "  libre : 12,3 Go sur 59,4 Go",
        "  état : connecté",
        "  réseaux enregistrés : 2",
        "  RomM : configuré",
        "  Synchronisation entre consoles : non configuré",
        "Wipeout 3 (Europe).chd: the core refused the disc",
        "external psp: back (139)",
        "Segmentation fault",
        "update: 1.4.1 to 1.4.2",
        "could not reach the release: timed out",
        "Read-only file system",
        "signal=11 thread=slot-emu",
        "réveil après 4 min 12 s : écran rallumé en 266 ms à l'essai 2, son prêt en 16 ms, Wi-Fi revenu en 6,2 s",
        "poweroff: sync returned, about to signal init",
        "  2 lignes lues dans slot-sleep.log",
        "  14 lignes lues dans slot.log",
        "  4 lignes lues dans slot-session.log",
    ] {
        assert!(
            text.contains(said),
            "{said:?} is not in the report:\n{text}"
        );
    }
}

#[test]
fn a_card_without_logs_still_gets_a_report() {
    let facts = Facts {
        version: "1.4.2".into(),
        ..Facts::default()
    };
    let text = report(&facts, &Mask::new());
    for said in [
        "  modèle : inconnu",
        "  place libre : inconnue",
        "  état : non connecté",
        "  aucun dans les journaux",
        "  aucune trace dans les journaux",
        "  aucune veille notée",
        "  absent, slot.log",
    ] {
        assert!(
            text.contains(said),
            "{said:?} is not in the report:\n{text}"
        );
    }
}

#[test]
fn the_failed_launch_is_the_last_game_that_never_got_ready() {
    assert_eq!(failed_launch(""), None);
    assert_eq!(
        failed_launch("slot: emu: loading a.gba\nslot: emu: ready at 1 ms\n"),
        None
    );
    let log = "slot: emu: loading a.gba\nslot: bad rom\nslot: emu: loading b.gba\nslot: emu: ready\nlater\n";
    assert_eq!(
        failed_launch(log),
        Some(vec!["slot: emu: loading a.gba", "slot: bad rom"])
    );
    let log = "slot: emu: loading a.gba\nslot: bad rom\nslot: emu: loading c.gba\nslot: worse\n";
    assert_eq!(
        failed_launch(log),
        Some(vec!["slot: emu: loading c.gba", "slot: worse"])
    );
}

#[test]
fn a_secret_cut_by_a_long_line_is_still_masked() {
    let mut facts = facts();
    let long = format!(
        "slot: romm: {} token rmm_Zx81QpLw93HhT refused",
        "x ".repeat(110)
    );
    facts.logs.current = Some(long);
    let text = report(&facts, &mask());
    assert!(!text.contains("rmm_"), "{text}");
    assert!(text.lines().all(|l| l.chars().count() <= 241), "{text}");
}

#[test]
fn sizes_read_like_the_console_says_them() {
    assert_eq!(size(0), "0 Mo");
    assert_eq!(size(512 * 1024 * 1024), "512 Mo");
    assert_eq!(size(1024 * 1024 * 1024), "1,0 Go");
    assert_eq!(size(63_780_683_776), "59,4 Go");
}

/// The report's own words are not given to the mask: a hole in a sentence everybody knows would
/// name the value it hides.
#[test]
fn a_secret_that_is_a_word_of_the_report_leaves_no_hole_in_it() {
    let mut mask = mask();
    for word in [
        "configuré",
        "RAPPORT",
        "Game Boy Advance",
        "lignes lues",
        "mGBA",
        "1.4.2",
    ] {
        mask.secret(word);
    }
    let text = report(&facts(), &mask);
    for said in [
        "RAPPORT DE DIAGNOSTIC FLOPPY",
        "  Floppy 1.4.2 (3F2A91C, 2026-12-18)",
        "  Game Boy Advance : mGBA",
        "  RomM : configuré",
        "  14 lignes lues dans slot.log",
    ] {
        assert!(
            text.contains(said),
            "{said:?} is not in the report:\n{text}"
        );
    }
}

#[test]
fn a_line_too_long_to_mask_whole_is_not_shown_by_its_end() {
    let mut facts = facts();
    // The mask hides the long run and would leave the half of the token it was given.
    let long = format!("{} rmm_Zx81QpLw93HhT refused", "a1".repeat(2045));
    facts.logs.current = Some(long);
    let text = report(&facts, &mask());
    assert!(!text.contains("rmm_"), "{text}");
    assert!(!text.contains("Zx8"), "{text}");
    // Long enough after the mask for its end to be shown, with half a password there.
    let words = "mot ".repeat(55);
    let long = format!("{} {words}tartiflette du 74", "a1".repeat(1920));
    facts.logs.current = Some(format!("{long} failed"));
    let text = report(&facts, &mask());
    assert!(!text.contains("tartif"), "{text}");
}

#[test]
fn a_report_that_shows_no_log_says_why() {
    let mut mask = mask();
    mask.distrust();
    let text = report(&facts(), &mask);
    assert!(text.contains("Journaux masqués en entier"), "{text}");
    assert!(!text.contains("Wipeout"), "{text}");
    assert!(text.contains("  RomM : configuré"), "{text}");
}
