use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

use slot::romm::api::pair_body;
use slot::romm::save_api::{form, http_save_api};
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
    assert_eq!(http_save_api(&conf).send(7, "Pokémon.sav", &sav), Ok(31));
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
        api.send(1, "a.sav", b"x"),
        api.send(1, "a.sav", b"x"),
        api.send(1, "a.sav", b"x"),
        http_save_api(&gone).send(1, "a.sav", b"x"),
    ];
    let said = errors.map(|e| format!("{:?}", e.unwrap_err()));
    assert_eq!(
        said,
        ["Client(400)", "Server(200)", "Server(200)", "Offline"]
    );
}
