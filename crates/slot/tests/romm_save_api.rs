use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

use slot::romm::api::pair_body;
use slot::romm::save_api::{form, http_save_api, Version};
use slot::romm::save_place::Kind;
use slot::romm::{ApiError, Protocol, RommConf};

const TOKEN: &str = "secret-token";

/// Answers each of `replies` in turn, a status and a body; gives back the requests, whole.
fn serve(replies: &'static [(u16, &'static str)]) -> (RommConf, Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for (status, body) in replies {
            let (mut sock, _) = listener.accept().unwrap();
            let (mut seen, mut buf) = (Vec::new(), [0u8; 1024]);
            loop {
                let n = sock.read(&mut buf).unwrap();
                seen.extend_from_slice(&buf[..n]);
                let head = seen.windows(4).position(|w| w == b"\r\n\r\n");
                let whole = head.is_some_and(|at| {
                    let head = String::from_utf8_lossy(&seen[..at]).to_ascii_lowercase();
                    let len = head.split("content-length: ").nth(1);
                    let len = len.and_then(|l| l.lines().next()?.parse().ok());
                    seen.len() >= at + 4 + len.unwrap_or(0usize)
                });
                if whole || n == 0 {
                    break;
                }
            }
            let _ = tx.send(seen);
            let len = body.len();
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
            );
            sock.write_all(format!("{head}{body}").as_bytes()).unwrap();
        }
    });
    let conf = RommConf {
        protocol: Protocol::Http,
        server: "127.0.0.1".into(),
        port: Some(port),
        device_id: Some("d".into()),
        token: Some(TOKEN.into()),
        ..RommConf::default()
    };
    (conf, rx)
}

fn holds(all: &[u8], part: &[u8]) -> bool {
    all.windows(part.len()).any(|w| w == part)
}

#[test]
fn pairing_asks_for_the_right_to_send_saves() {
    let body: serde_json::Value = serde_json::from_str(&pair_body(&RommConf::default())).unwrap();
    assert_eq!(
        body["requested_scopes"],
        serde_json::json!([
            "devices.read",
            "devices.write",
            "roms.read",
            "assets.read",
            "assets.write"
        ])
    );
}

#[test]
fn a_save_goes_whole_in_a_slot_of_its_own() {
    let (conf, rx) = serve(&[(200, r#"{"id":31}"#)]);
    let sav: Vec<u8> = (0..=255).chain(*b"\r\n--\r\n").collect();
    assert_eq!(http_save_api(&conf).send(7, Kind::Plain, "Pokémon.sav", &sav), Ok(31));
    let request = rx.recv().unwrap();
    let text = String::from_utf8_lossy(&request);
    let first = text.lines().next().unwrap();
    assert_eq!(
        first,
        "POST /api/saves?rom_id=7&slot=floppy&emulator=floppy HTTP/1.1"
    );
    assert!(text
        .to_ascii_lowercase()
        .contains("authorization: bearer secret-token"));
    // Neither asks the server to replace or to clean anything.
    assert!(!first.contains("overwrite") && !first.contains("autocleanup"));
    assert!(holds(
        &request,
        &[b"\r\n\r\n", &sav[..], b"\r\n--floppy-"].concat()
    ));
}

#[test]
fn no_name_breaks_out_of_the_form() {
    let (kind, body) = form("a\"; name=\"x\r\nEvil: 1\r\n\r\nPokémon.sav", b"sav");
    let text = String::from_utf8(body).unwrap();
    let boundary = kind.split("boundary=").nth(1).unwrap();
    assert!(boundary.len() <= 70);
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert_eq!(lines.len(), 7, "{lines:?}");
    assert_eq!(lines[0], format!("--{boundary}"));
    assert!(lines[1].ends_with("filename=\"a%22; name=%22x%0D%0AEvil: 1%0D%0A%0D%0APokémon.sav\""));
    assert_eq!(lines[4], "sav");
    assert_eq!(lines[5], format!("--{boundary}--"));
}

#[test]
fn the_right_to_saves_is_told_apart_from_a_server_in_trouble() {
    let (conf, _rx) = serve(&[(200, "[1,2]"), (403, "{}"), (500, "{}"), (401, "{}")]);
    let api = http_save_api(&conf);
    assert_eq!(api.allowed(), Ok(true));
    assert_eq!(api.allowed(), Ok(false));
    assert_eq!(api.allowed(), Err(ApiError::Server(500)));
    assert_eq!(api.allowed(), Err(ApiError::Unauthorized));
}

/// What goes to the log is the error, as `{:?}`.
#[test]
fn no_error_says_the_token_or_the_address() {
    let (conf, _rx) = serve(&[
        (400, r#"{"detail":"secret-token 127.0.0.1"}"#),
        (200, "secret-token 127.0.0.1"),
        (200, "[]"),
    ]);
    let api = http_save_api(&conf);
    let gone = RommConf {
        port: Some(1),
        ..conf.clone()
    };
    let errors = [
        api.send(1, Kind::Plain, "a.sav", b"x"),
        api.send(1, Kind::Plain, "a.sav", b"x"),
        api.send(1, Kind::Plain, "a.sav", b"x"),
        http_save_api(&gone).send(1, Kind::Plain, "a.sav", b"x"),
    ];
    let said = errors.map(|e| format!("{:?}", e.unwrap_err()));
    assert_eq!(
        said,
        ["Client(400)", "Server(200)", "Server(200)", "Offline"]
    );
}

/// One version, as RomM lists it.
fn listed(change: &str) -> String {
    let mut v = serde_json::json!({
        "id": 31, "rom_id": 7, "slot": "floppy", "emulator": "floppy", "file_size_bytes": 3,
        "content_hash": "900150983cd24fb0d6963f7d28e17f72", "missing_from_fs": false,
        "updated_at": "2026-01-01T00:00:10.250000Z", "file_name": "../../Config/romm.conf",
    });
    if let serde_json::Value::Object(change) = serde_json::from_str(change).unwrap() {
        v.as_object_mut().unwrap().extend(change);
    }
    v.to_string()
}

fn newest(versions: &[String]) -> Result<Option<Version>, ApiError> {
    let body: &'static str = Box::leak(format!("[{}]", versions.join(",")).into());
    let (conf, rx) = serve(Box::leak(Box::new([(200, body)])));
    let listed = http_save_api(&conf).newest(7, Kind::Plain);
    let asked = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    assert!(asked.starts_with(b"GET /api/saves?rom_id=7&slot=floppy HTTP/1.1\r\n"));
    listed.map(|l| l.version)
}

fn abc() -> Version {
    let md5 = "900150983cd24fb0d6963f7d28e17f72".into();
    Version { id: 31, size: 3, md5, at: 1_767_225_610 }
}

#[test]
fn the_newest_version_is_told_by_its_date() {
    assert_eq!(newest(&[]), Ok(None));
    assert_eq!(newest(&[listed("{}")]), Ok(Some(abc())));
    let at = |id: u64, at: &str| listed(&format!(r#"{{"id":{id},"updated_at":"{at}"}}"#));
    let all = [
        at(1, "2026-01-01T00:00:09Z"),
        at(2, "2026-01-02T00:00:00+00:00"),
        at(3, "2026-01-01T23:59:59"),
    ];
    assert_eq!(newest(&all).unwrap().unwrap().id, 2);
}

/// What cannot be checked, or is not Floppy's, is as if it were not there.
#[test]
fn only_a_whole_version_of_floppy_counts() {
    for change in [
        r#"{"emulator":"mgba"}"#,
        r#"{"emulator":null}"#,
        r#"{"slot":"autosave"}"#,
        r#"{"rom_id":8}"#,
        r#"{"missing_from_fs":true}"#,
        r#"{"content_hash":null}"#,
        r#"{"content_hash":"900150983cd24fb0d6963f7d28e17f7"}"#,
        r#"{"content_hash":"../../../../../../../../../../../"}"#,
        r#"{"file_size_bytes":null}"#,
        r#"{"file_size_bytes":-1}"#,
        r#"{"file_size_bytes":67108865}"#,
        r#"{"updated_at":null}"#,
        r#"{"updated_at":"yesterday"}"#,
        r#"{"updated_at":"2026-02-30T00:00:00Z"}"#,
        r#"{"updated_at":"2026-01-01T00:00:00+05:00"}"#,
        r#"{"updated_at":"2026-01-01T99:00:00Z"}"#,
        r#"{"id":"31/../7"}"#,
    ] {
        assert_eq!(newest(&[listed(change)]), Ok(None), "{change}");
    }
    let (conf, _rx) = serve(&[(200, r#"{"detail":"no list"}"#), (403, "[]")]);
    let api = http_save_api(&conf);
    assert_eq!(api.newest(7, Kind::Plain).unwrap_err(), ApiError::Server(200));
    assert_eq!(api.newest(7, Kind::Plain).unwrap_err(), ApiError::Client(403));
}

/// A console that knows only the first label never takes one of the others for a save it reads.
#[test]
fn no_save_is_taken_for_one_of_another_label() {
    for kind in Kind::ALL {
        let all = Kind::ALL.map(|k| {
            let label = k.label();
            listed(&format!(r#"{{"id":{},"emulator":"{label}"}}"#, k as u64 + 1))
        });
        let body: &'static str = Box::leak(format!("[{}]", all.join(",")).into());
        let (conf, _rx) = serve(Box::leak(Box::new([(200, body)])));
        let version = http_save_api(&conf).newest(7, kind).unwrap().version;
        assert_eq!(version.unwrap().id, kind as u64 + 1, "{kind:?}");
    }
}

#[test]
fn a_content_is_taken_whole_or_not_at_all() {
    let (conf, rx) = serve(&[(200, "abc"), (200, "abd"), (200, "ab"), (200, "abcabc"), (404, "")]);
    let api = http_save_api(&conf);
    assert_eq!(api.content(&abc()), Ok(b"abc".to_vec()));
    let asked = String::from_utf8(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap()).unwrap();
    assert!(asked.starts_with("GET /api/saves/31/content HTTP/1.1\r\n"), "{asked}");
    for wrong in ["another", "cut", "longer"] {
        assert_eq!(api.content(&abc()), Err(ApiError::Truncated), "{wrong}");
    }
    assert_eq!(api.content(&abc()), Err(ApiError::NotFound));
}

/// The sum is right, the size told is not.
#[test]
fn a_content_of_another_size_is_not_taken() {
    let (conf, _rx) = serve(&[(200, "abc")]);
    let version = Version { size: 4, ..abc() };
    assert_eq!(http_save_api(&conf).content(&version), Err(ApiError::Truncated));
}

/// Its bytes would not be the save the game reads.
#[test]
fn a_packed_save_is_not_taken() {
    let packed = "#RZIPv\u{1}#rest";
    let (conf, _rx) = serve(Box::leak(Box::new([(200, packed)])));
    let (size, md5) = (packed.len() as u64, slot_achievements::md5_hex(packed.as_bytes()));
    let version = Version { size, md5, ..abc() };
    assert_eq!(http_save_api(&conf).content(&version), Err(ApiError::Truncated));
}

/// A body with no end must not fill the memory: what is read stops at the size announced.
#[test]
fn a_content_with_no_end_is_cut_short() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let endless = std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let _ = sock.read(&mut [0u8; 4096]);
        let _ = sock.write_all(b"HTTP/1.1 200 X\r\nConnection: close\r\n\r\n");
        let mut sent = 0usize;
        while sent < 256 << 20 && sock.write_all(&[7; 1 << 16]).is_ok() {
            sent += 1 << 16;
        }
        sent
    });
    let (conf, _rx) = serve(&[]);
    let conf = RommConf { port: Some(port), ..conf };
    assert_eq!(http_save_api(&conf).content(&abc()), Err(ApiError::Truncated));
    assert!(endless.join().unwrap() < 64 << 20);
}

#[test]
fn the_date_of_the_server_is_told() {
    use slot::romm::save_api::http_date;
    assert_eq!(http_date("Thu, 01 Jan 2026 00:01:02 GMT"), Some(1_767_225_662));
    for bad in ["", "Thu, 01 Foo 2026 00:00:00 GMT", "Thu, 31 Feb 2026 00:00:00 GMT", "2026-01-01"] {
        assert_eq!(http_date(bad), None, "{bad}");
    }
}
