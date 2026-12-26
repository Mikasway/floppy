use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

use slot::romm::state_api::{http_state_api, There};
use slot::romm::{ApiError, Protocol, RommConf};

const LABEL: &str = "floppy-mgba-0123456789ab";

/// Answers each of `replies` in turn; gives back the requests, whole.
fn serve(replies: Vec<(u16, String)>) -> (RommConf, Receiver<Vec<u8>>) {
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
                let text = String::from_utf8_lossy(&seen).to_ascii_lowercase();
                let whole = text.find("\r\n\r\n").is_some_and(|at| {
                    let length = text.split("content-length: ").nth(1);
                    let length = length.map_or(0, |l| l.lines().next().unwrap().parse().unwrap());
                    seen.len() >= at + 4 + length
                });
                if n == 0 || whole {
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
        token: Some("secret-token".into()),
        ..RommConf::default()
    };
    (conf, rx)
}

fn there(size: u64) -> There {
    There {
        id: 31,
        name: "floppy-1.state".into(),
        size,
        at: 1_767_225_610,
    }
}

#[test]
fn a_state_goes_whole_under_its_label() {
    let (conf, rx) = serve(vec![(200, r#"{"id":31}"#.into())]);
    let api = http_state_api(&conf);
    assert_eq!(api.send(7, LABEL, "floppy-1.state", b"a state"), Ok(()));
    let request = String::from_utf8(rx.recv().unwrap()).unwrap();
    let first = format!("POST /api/states?rom_id=7&emulator={LABEL} HTTP/1.1\r\n");
    assert!(request.starts_with(&first), "{request}");
    assert!(request
        .to_ascii_lowercase()
        .contains("authorization: bearer secret-token"));
    assert!(request.contains("name=\"stateFile\"; filename=\"floppy-1.state\""));
    assert!(request.contains("\r\n\r\na state\r\n--floppy-"));
}

#[test]
fn only_the_states_of_the_label_are_listed() {
    let one = |change: &str| {
        let mut v = serde_json::json!({
            "id": 31, "rom_id": 7, "emulator": LABEL, "file_size_bytes": 3,
            "missing_from_fs": false, "updated_at": "2026-01-01T00:00:10Z",
            "file_name": "floppy-1.state",
        });
        let change: serde_json::Value = serde_json::from_str(change).unwrap();
        v.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        v.to_string()
    };
    let all = [
        r#"{"emulator":"mgba"}"#,
        r#"{"emulator":"floppy-mgba-0123456789ac"}"#,
        r#"{"rom_id":8}"#,
        r#"{"missing_from_fs":true}"#,
        r#"{"file_size_bytes":null}"#,
        r#"{"file_size_bytes":-1}"#,
        r#"{"updated_at":"yesterday"}"#,
        r#"{"file_name":null}"#,
        "{}",
    ]
    .map(one);
    let (conf, rx) = serve(vec![
        (200, format!("[{}]", all.join(","))),
        (200, "{}".into()),
    ]);
    let api = http_state_api(&conf);
    assert_eq!(api.list(7, LABEL), Ok(vec![there(3)]));
    assert!(rx
        .recv()
        .unwrap()
        .starts_with(b"GET /api/states?rom_id=7 HTTP/1.1\r\n"));
    assert_eq!(api.list(7, LABEL), Err(ApiError::Server(200)));
}

#[test]
fn a_content_is_taken_whole_or_not_at_all() {
    let (conf, rx) = serve(["abc", "ab", "abcd"].map(|b| (200, b.into())).to_vec());
    let api = http_state_api(&conf);
    assert_eq!(api.content(&there(3)), Ok(b"abc".to_vec()));
    assert!(rx
        .recv()
        .unwrap()
        .starts_with(b"GET /api/states/31/content HTTP/1.1\r\n"));
    for wrong in ["cut", "longer"] {
        assert_eq!(api.content(&there(3)), Err(ApiError::Truncated), "{wrong}");
    }
}

/// What goes to the log is the error, as `{:?}`.
#[test]
fn no_error_says_the_token_or_the_address() {
    let leak = || r#"{"detail":"secret-token 127.0.0.1"}"#.to_string();
    let (conf, _rx) = serve(vec![(400, leak()), (200, leak()), (500, leak())]);
    let api = http_state_api(&conf);
    let gone = http_state_api(&RommConf {
        port: Some(1),
        ..conf.clone()
    });
    let said = [
        format!("{:?}", api.send(7, LABEL, "a", b"x").unwrap_err()),
        format!("{:?}", api.list(7, LABEL).unwrap_err()),
        format!("{:?}", api.content(&there(3)).unwrap_err()),
        format!("{:?}", gone.list(7, LABEL).unwrap_err()),
    ];
    assert_eq!(
        said,
        ["Client(400)", "Server(200)", "Server(500)", "Offline"]
    );
}
