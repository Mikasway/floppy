use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

fn b64(input: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.as_bytes().chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// One request, sent again while the console is busy.
fn ask(port: u16, target: &str, pin: Option<&str>) -> (u16, String) {
    let auth = pin.map_or(String::new(), |pin| {
        format!("Authorization: Basic {}\r\n", b64(&format!("slot:{pin}")))
    });
    loop {
        let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else {
            continue;
        };
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let sent = write!(
            s,
            "{target} HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n{auth}\r\n"
        );
        let mut out = String::new();
        let read = s.read_to_string(&mut out);
        let status = out.split(' ').nth(1).and_then(|c| c.parse().ok());
        match status {
            Some(503) | None => std::thread::sleep(Duration::from_millis(1)),
            Some(status) => {
                sent.unwrap();
                read.unwrap();
                return (status, out);
            }
        }
    }
}

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const PIN: &str = "7391";
const REPORT: &str = "GET /api/diagnostic";

/// A card that holds every kind of secret, and logs that repeat them.
fn card(root: &Path) {
    put(
        root,
        "Config/wifi.conf",
        "network={\n\tssid=4c697665626f782d4131423243\n\tpsk=\"tartiflette du 74\"\n\tid_str=\"auto\"\n}\n",
    );
    put(
        root,
        "Config/romm.conf",
        "protocol=https\nserver=romm.chezmoi.example\nport=8443\nself_signed=false\nclient_id=0f1e2d3c4b5a69788796a5b4c3d2e1f0\ntoken=rmm_Zx81QpLw93HhT\n",
    );
    put(
        root,
        "Config/sync.conf",
        "id=3fa2c19b7d0e4a61\ngroup=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\npeer=9b8a7c6d5e4f3a2b|1766400000|Console de Camille\n",
    );
    put(
        root,
        "Config/retroachievements.toml",
        "enabled = true\nusername = \"MikaRetro\"\ntoken = \"aB3dE5fG7hJ9\"\npassword = \"\"\n",
    );
    put(
        root,
        "Saves/RetroAchievements/0123456789abcdef0123456789abcdef/auth.json",
        r#"{"username":"MikaRetro","token":"zZ9yY8xX7wW6"}"#,
    );
    put(
        root,
        "Saves/PSP/SYSTEM/ppsspp.ini",
        "[SystemParam]\nNickName = Zorglub\niLanguage = french\n",
    );
    let here = root.display();
    put(
        root,
        "Logs/slot.log",
        &format!(
            "slot: wifi: joining Livebox-A1B2C with tartiflette du 74\n\
             slot: wifi: got 192.168.1.42, mac a4:91:b1:0c:5e:7f\n\
             slot: romm: https://romm.chezmoi.example:8443/api: token rmm_Zx81QpLw93HhT refused\n\
             slot: achievements: login as MikaRetro failed (zZ9yY8xX7wW6, aB3dE5fG7hJ9)\n\
             slot: sync: could not reach Console de Camille (9b8a7c6d5e4f3a2b)\n\
             slot: server: http://192.168.1.42/?pin={PIN} failed\n\
             slot: emu: loading {here}/Roms/GBA/Metroid Fusion (Europe).gba at 512.0 ms\n\
             slot: could not load the game: bad header\n\
             slot: invite: ble nickname \"Petit Spirou\" from a4:91:b1:0c:5e:7f at 600 ms\n\
             slot: gamebit could not print the code {PIN} on paper\n\
             PPSSPP: adhoc as Zorglub failed\n"
        ),
    );
    put(
        root,
        "Logs/slot-session.log",
        "2026-12-19 20:02:11 update: 1.4.1 to 1.4.2\n",
    );
    put(root, "Logs/slot-sleep.log", "2026-12-20_21-18-15 réveil après 4 min 12 s\n");
    put(root, "Logs/ags-shutdown-trace.log", "1766265600 poweroff: reached slot\n");
}

const SECRETS: [&str; 18] = [
    "Zorglub",
    "Spirou",
    "Livebox",
    "tartiflette",
    "4c697665626f78",
    "192.168",
    "a4:91:b1",
    "chezmoi",
    "rmm_Zx81QpLw93HhT",
    "MikaRetro",
    "aB3dE5fG7hJ9",
    "zZ9yY8xX7wW6",
    "Camille",
    "3fa2c19b7d0e4a61",
    "9b8a7c6d5e4f3a2b",
    "00112233445566778899",
    "0f1e2d3c4b5a6978",
    PIN,
];

#[test]
fn the_report_is_refused_without_the_pin() {
    let dir = tempfile::tempdir().unwrap();
    card(dir.path());
    let server = Server::start(dir.path().to_path_buf(), 0, PIN.to_string()).unwrap();
    for pin in [None, Some("0000")] {
        let (status, out) = ask(server.port(), REPORT, pin);
        assert_eq!(status, 401, "{out}");
        assert!(!out.contains("DIAGNOSTIC"), "{out}");
        assert!(!out.contains("Metroid"), "{out}");
    }
    server.stop();
}

#[test]
fn the_report_comes_as_a_text_file_with_nothing_private_in_it() {
    let dir = tempfile::tempdir().unwrap();
    card(dir.path());
    let server = Server::start(dir.path().to_path_buf(), 0, PIN.to_string()).unwrap();
    let (status, out) = ask(server.port(), REPORT, Some(PIN));
    server.stop();
    assert_eq!(status, 200, "{out}");
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    for header in [
        "Content-Type: text/plain; charset=utf-8",
        "Content-Disposition: attachment; filename=\"floppy-diagnostic.txt\"",
        "Cache-Control: no-store",
    ] {
        assert!(head.contains(header), "{header} is not in:\n{head}");
    }
    for said in [
        "réveil après 4 min 12 s",
        "poweroff: reached slot",
        "RAPPORT DE DIAGNOSTIC FLOPPY",
        "  réseaux enregistrés : 1",
        "  RomM : configuré",
        "  RetroAchievements : configuré",
        "  Synchronisation entre consoles : configuré",
        "  Game Boy Advance : mGBA",
        "<carte>/Roms/GBA/Metroid Fusion (Europe).gba",
        "slot: could not load the game: bad header",
        "update: 1.4.1 to 1.4.2",
        "  absent, slot.log.1",
    ] {
        assert!(
            body.contains(said),
            "{said:?} is not in the report:\n{body}"
        );
    }
    for secret in SECRETS {
        assert!(
            !body.contains(secret),
            "{secret:?} is in the report:\n{body}"
        );
    }
    let folder = dir.path().file_name().unwrap().to_str().unwrap();
    assert!(
        !body.contains(folder),
        "the card's folder is in the report:\n{body}"
    );
}

#[test]
fn the_report_answers_get_and_head_only() {
    let dir = tempfile::tempdir().unwrap();
    card(dir.path());
    let server = Server::start(dir.path().to_path_buf(), 0, PIN.to_string()).unwrap();
    for target in ["POST /api/diagnostic", "DELETE /api/diagnostic"] {
        let (status, out) = ask(server.port(), target, Some(PIN));
        assert_eq!(status, 405, "{out}");
    }
    let (status, out) = ask(server.port(), "GET /api/diagnostic/slot.log", Some(PIN));
    assert_eq!(status, 404, "{out}");
    let (status, out) = ask(server.port(), "HEAD /api/diagnostic", Some(PIN));
    assert_eq!(status, 200, "{out}");
    assert!(!out.contains("RAPPORT"), "{out}");
    server.stop();
}

fn report_of(root: &Path) -> String {
    let server = Server::start(root.to_path_buf(), 0, PIN.to_string()).unwrap();
    let (status, out) = ask(server.port(), REPORT, Some(PIN));
    server.stop();
    assert_eq!(status, 200, "{out}");
    out
}

#[test]
fn no_core_is_named_for_the_ports() {
    let d = tempfile::tempdir().unwrap();
    card(d.path());
    let out = report_of(d.path());
    assert!(out.contains("Neo Geo") && !out.contains("PortMaster"), "{out}");
}

const NOTHING_SHOWN: &str = "Journaux masqués en entier";

/// A folder where a file is expected cannot be read as one, on any system: what a damaged card
/// gives for a config file.
fn unreadable(root: &Path, file: &str) {
    let path = root.join(file);
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir_all(path).unwrap();
}

#[test]
fn a_card_whose_secrets_can_be_read_shows_its_logs() {
    let dir = tempfile::tempdir().unwrap();
    card(dir.path());
    let out = report_of(dir.path());
    assert!(!out.contains(NOTHING_SHOWN), "{out}");
    assert!(out.contains("bad header"), "{out}");
}

/// The values to hide could not be read: the logs are not shown masked by their shape alone.
#[test]
fn a_config_that_cannot_be_read_and_no_line_of_a_log_is_shown() {
    for file in [
        "Config/wifi.conf",
        "Config/romm.toml",
        "Config/slot.state",
        "Saves/PSP/SYSTEM/ppsspp.ini",
        "Saves/RetroAchievements/0123456789abcdef0123456789abcdef/auth.json",
    ] {
        let dir = tempfile::tempdir().unwrap();
        card(dir.path());
        unreadable(dir.path(), file);
        let out = report_of(dir.path());
        assert!(out.contains(NOTHING_SHOWN), "{file}:\n{out}");
        assert!(!out.contains("bad header"), "{file}:\n{out}");
    }
}

#[test]
fn a_config_folder_that_cannot_be_listed_and_no_line_of_a_log_is_shown() {
    for folder in ["Config", "Saves/RetroAchievements"] {
        let dir = tempfile::tempdir().unwrap();
        card(dir.path());
        std::fs::remove_dir_all(dir.path().join(folder)).unwrap();
        std::fs::write(dir.path().join(folder), b"not a folder").unwrap();
        let out = report_of(dir.path());
        assert!(out.contains(NOTHING_SHOWN), "{folder}:\n{out}");
        assert!(!out.contains("bad header"), "{folder}:\n{out}");
    }
}

/// A card that never had these files is an ordinary card.
#[test]
fn a_card_without_config_shows_its_logs() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "Logs/slot.log",
        "slot: could not load the game: bad header\n",
    );
    let out = report_of(dir.path());
    assert!(!out.contains(NOTHING_SHOWN), "{out}");
    assert!(out.contains("bad header"), "{out}");
}
