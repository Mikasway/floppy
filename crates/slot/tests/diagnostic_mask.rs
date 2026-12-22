use slot::diagnostic_mask::{Mask, CARD, MASKED};
use std::path::Path;

const WIFI_CONF: &str = "network={\n\tssid=4c697665626f782d4131423243\n\tpsk=\"tartiflette du 74\"\n\tid_str=\"auto\"\n}\n";
const ROMM_CONF: &str = "protocol=https\nserver=romm.chezmoi.example\nport=8443\nself_signed=false\nclient_id=0f1e2d3c4b5a69788796a5b4c3d2e1f0\ndevice_id=7c9e6679-7425-40de-944b-e07fc1f90ae7\ntoken=rmm_Zx81QpLw93HhT\n";
const SYNC_CONF: &str = "id=3fa2c19b7d0e4a61\ngroup=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\npeer=9b8a7c6d5e4f3a2b|1766400000|Console de Camille\n";
const RA_TOML: &str =
    "enabled = true\nusername = \"MikaRetro\"\ntoken = \"aB3dE5fG7hJ9\"\npassword = \"\"\n";
const RA_AUTH: &str = r#"{"username":"MikaRetro","token":"aB3dE5fG7hJ9"}"#;
const BASEOS_CONF: &str = "ssh_password=hunter2-ssh\nmdns=true\n";

fn card() -> Mask {
    let mut mask = Mask::new();
    mask.root(Path::new("C:\\Users\\camille\\Floppy\\carte"));
    for conf in [
        WIFI_CONF,
        ROMM_CONF,
        SYNC_CONF,
        RA_TOML,
        RA_AUTH,
        BASEOS_CONF,
    ] {
        mask.config(conf);
    }
    mask
}

/// A line a log could hold, and what must not be read in the report.
const LEAKS: &[(&str, &[&str])] = &[
    // What the card's config files hold, as a log would print it.
    ("slot: wifi: joining Livebox-A1B2C", &["Livebox-A1B2C"]),
    ("slot: wifi: joining livebox-a1b2c", &["livebox-a1b2c"]),
    (
        "wpa_cli set_network 0 ssid 4c697665626f782d4131423243",
        &["4c697665626f782d4131423243"],
    ),
    (
        "wpa_cli set_network 0 psk \"tartiflette du 74\"",
        &["tartiflette"],
    ),
    (
        "slot: romm: romm.chezmoi.example: connection refused",
        &["chezmoi"],
    ),
    (
        "slot: romm: https://romm.chezmoi.example:8443/api/roms: 401",
        &["chezmoi", "8443"],
    ),
    (
        "slot: romm: token rmm_Zx81QpLw93HhT refused",
        &["rmm_Zx81QpLw93HhT"],
    ),
    (
        "slot: romm: device 7c9e6679-7425-40de-944b-e07fc1f90ae7",
        &["7c9e6679", "e07fc1f90ae7"],
    ),
    (
        "slot: romm: client 0f1e2d3c4b5a69788796a5b4c3d2e1f0",
        &["0f1e2d3c4b5a6978"],
    ),
    ("slot: sync: met Console de Camille", &["Camille"]),
    (
        "slot: sync: peer 9b8a7c6d5e4f3a2b is gone",
        &["9b8a7c6d5e4f3a2b"],
    ),
    (
        "slot: sync: group 00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        &["00112233445566778899aabbccddeeff"],
    ),
    ("slot: achievements: MikaRetro signed in", &["MikaRetro"]),
    (
        "slot: achievements: login as mikaretro failed",
        &["mikaretro"],
    ),
    ("slot: achievements: t=aB3dE5fG7hJ9", &["aB3dE5fG7hJ9"]),
    ("dropbear: password hunter2-ssh", &["hunter2"]),
    (
        "GET /login?u=MikaRetro&p=tartiflette%20du%2074",
        &["MikaRetro", "tartiflette"],
    ),
    // What no config file told: the shape is enough.
    (
        "slot: server: http://192.168.1.42/?pin=7391",
        &["192.168.1.42", "7391"],
    ),
    ("slot: server: pin 7391 wrong, PIN: 7391", &["PIN: 7391"]),
    ("slot: gamebit at 10.0.0.7:2003", &["10.0.0.7"]),
    (
        "wlan0: associated with a4:91:b1:0c:5e:7f",
        &["a4:91:b1", "0c:5e:7f"],
    ),
    (
        "wlan0 hwaddr A4-91-B1-0C-5E-7F up",
        &["A4-91-B1", "0C-5E-7F"],
    ),
    (
        "inet6 fe80::a691:b1ff:fe0c:5e7f/64 scope link",
        &["fe80", "a691", "5e7f"],
    ),
    (
        "inet6 2a01:cb19:8c4:1200:a691:b1ff:fe0c:5e7f",
        &["2a01", "cb19", "5e7f"],
    ),
    ("ssid=FreeboxDuVoisin flags=[WPA2]", &["FreeboxDuVoisin"]),
    (
        "wifi_password = \"un autre secret\"",
        &["un autre", "secret\""],
    ),
    (
        "\"password\":\"p4ss w0rd\",\"state\":\"ok\"",
        &["p4ss", "w0rd"],
    ),
    (
        "psk: correct horse battery staple",
        &["correct", "horse", "staple"],
    ),
    ("devpassword=Abc123 ssid=moi", &["Abc123", "moi"]),
    ("Authorization: Basic c2xvdDo3Mzkx", &["c2xvdDo3Mzkx"]),
    (
        "sent header Bearer abc.def.ghi to the server",
        &["abc.def.ghi"],
    ),
    ("api_key=0123456789abcdef&x=1", &["0123456789abcdef"]),
    (
        "screenscraper: ssid=jean sspassword=dupont devid=floppy",
        &["jean", "dupont"],
    ),
    ("user: jean.dupont", &["jean.dupont"]),
    (
        "mail sent to jean.dupont@example.org today",
        &["jean", "example.org"],
    ),
    (
        "fetch https://jean:motdepasse@nas.local/roms failed",
        &["jean", "motdepasse", "nas.local"],
    ),
    ("host=nas.local port=8080", &["nas.local"]),
    ("could not read /home/camille/roms/a.gba", &["camille"]),
    ("could not read /Users/Camille/Roms/a.gba", &["Camille"]),
    (
        "could not read C:\\Users\\camille\\Desktop\\a.gba",
        &["camille"],
    ),
    (
        "could not read C:\\Users\\camille\\Floppy\\carte\\Roms\\a.gba",
        &["camille", "Floppy\\carte"],
    ),
    (
        "could not read c:/users/camille/floppy/carte/Roms/a.gba",
        &["camille"],
    ),
    ("mounted /media/camille/FLOPPY", &["camille"]),
    (
        "key sk-live-9f8e7d6c5b4a39281706f5e4d3c2b1a0 rejected",
        &["9f8e7d6c5b4a3928"],
    ),
    (
        "session eyJhbGciOiJIUzI1NiJ9abcdefghij0123456789",
        &["eyJhbGciOiJIUzI1NiJ9"],
    ),
];

#[test]
fn nothing_private_is_left_in_a_line() {
    let mask = card();
    for (line, secrets) in LEAKS {
        let out = mask.apply(line);
        for secret in *secrets {
            assert!(
                !out.contains(secret),
                "{secret:?} left in {out:?} (from {line:?})"
            );
        }
        assert!(
            out.contains(MASKED) || out.contains(CARD),
            "nothing masked in {out:?}"
        );
    }
}

/// What makes a report worth sending stays readable.
#[test]
fn what_is_not_private_is_kept() {
    let mask = card();
    for line in [
        "slot: emu: loading /mnt/sdcard/Roms/GBA/Metroid Fusion (Europe).gba at 5123.4 ms",
        "slot: could not load the core snes9x2005_plus_libretro.so",
        "2026-12-20 21:14:03 update: installed 1.4.2",
        "2026-12-20_21-14-03 alarm on read-only true build 3F2A91C",
        "slot: watchdog: emu stalled for 8s, dumping threads",
        "slot: fb0 hint 640x480",
        "slot: audio: 12 samples dropped, 0 starved, 3 xruns",
        "Floppy 1.4.2 (3F2A91C, 2026-12-18)",
        "libre : 12,3 Go sur 59,4 Go",
        "slot: update: std::io::Error: No such file or directory (os error 2)",
    ] {
        assert_eq!(mask.apply(line), line);
    }
}

#[test]
fn the_card_path_loses_the_folder_it_sits_in() {
    let out = card().apply("could not read C:\\Users\\camille\\Floppy\\carte\\Roms\\GBA\\a.gba");
    assert_eq!(out, format!("could not read {CARD}\\Roms\\GBA\\a.gba"));
}

#[test]
fn a_key_masks_its_value_and_keeps_the_rest_of_the_line() {
    let mask = Mask::new();
    assert_eq!(
        mask.apply("slot: romm: host=nas.local answered 503"),
        format!("slot: romm: host={MASKED} answered 503")
    );
    assert_eq!(
        mask.apply("slot: romm: password=abc answered 503"),
        format!("slot: romm: password={MASKED}")
    );
}

#[test]
fn settings_of_a_config_file_are_not_secrets() {
    let mask = card();
    for line in [
        "mdns true",
        "auto join is on",
        "https only",
        "port 80, 2 tries",
    ] {
        assert_eq!(mask.apply(line), line);
    }
}

#[test]
fn lines_and_their_ends_are_kept() {
    let mask = card();
    assert_eq!(mask.apply("a\nb\n"), "a\nb\n");
    assert_eq!(mask.apply("a\n\nb"), "a\n\nb");
    assert_eq!(mask.apply(""), "");
}

#[test]
fn control_characters_do_not_reach_the_reader() {
    assert_eq!(
        Mask::new().apply("red \u{1b}[31m bell \u{7}\r\n"),
        "red  [31m bell   \n"
    );
}
