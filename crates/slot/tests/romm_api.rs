use slot::romm::api::{
    content_path, device_name, parse_installs, parse_pending, parse_poll, parse_rom, parse_version,
    report_body, status_error,
};
use slot::romm::{http_api, version_ok, ApiError, Outcome, Poll, RomFile, RommConf};

#[test]
fn version_table() {
    for (v, want) in [
        ("5.4.0", true),
        ("5.10.0", true),
        ("6.0.0", true),
        ("5.3.1", false),
        ("5.4.0-beta.1", true),
        ("development", true),
        ("garbage", true),
        ("5.x.0", false),
    ] {
        assert_eq!(version_ok(v), want, "{v}");
    }
}

#[test]
fn pairing_names_the_device_by_model() {
    assert_eq!(device_name(Some("rg35xxsp")), "Floppy on rg35xxsp");
    assert_eq!(device_name(None), "Floppy");
}

#[test]
fn rom_files_are_parsed() {
    let rom = parse_rom(
        r#"{"platform_slug":"gba","fs_name":"Folder","fs_size_bytes":9,
            "files":[{"id":7,"file_name":"Game.gba","file_size_bytes":5}]}"#,
    )
    .unwrap();
    assert_eq!(rom.size, Some(9));
    assert_eq!(
        rom.files,
        vec![RomFile {
            id: 7,
            file_name: "Game.gba".into(),
            size: Some(5),
        }]
    );
}

#[test]
fn poll_maps_every_pending_detail() {
    for (detail, want) in [
        ("authorization_pending", Poll::Waiting),
        ("slow_down", Poll::SlowDown),
        ("access_denied", Poll::Denied),
        ("expired_token", Poll::Expired),
    ] {
        let body = format!(r#"{{"detail":"{detail}"}}"#);
        assert_eq!(parse_poll(400, &body), Ok(want), "{detail}");
    }
}

#[test]
fn poll_success_carries_token_and_device() {
    let body = r#"{"access_token":"rmm_x","device_id":"d1","scopes":[],"expires_at":null}"#;
    assert_eq!(
        parse_poll(200, body),
        Ok(Poll::Paired {
            token: "rmm_x".into(),
            device_id: "d1".into()
        })
    );
}

#[test]
fn status_mapping() {
    assert_eq!(status_error(401), ApiError::Unauthorized);
    assert_eq!(status_error(404), ApiError::NotFound);
    assert_eq!(status_error(409), ApiError::Client(409));
    assert_eq!(status_error(408), ApiError::Server(408));
    assert_eq!(status_error(429), ApiError::Server(429));
    assert_eq!(status_error(503), ApiError::Server(503));
}

#[test]
fn connection_failure_is_offline() {
    let conf = RommConf {
        protocol: slot::romm::Protocol::Http,
        server: "127.0.0.1".into(),
        port: Some(1),
        device_id: Some("d".into()),
        token: Some("t".into()),
        ..RommConf::default()
    };
    assert_eq!(http_api(&conf).version(), Err(ApiError::Offline));
}

#[test]
fn parses_the_response_fixtures() {
    assert_eq!(
        parse_version(r#"{"SYSTEM":{"VERSION":"5.4.0"}}"#),
        Ok("5.4.0".into())
    );
    let pending = parse_pending(
        r#"{"device_code":"dc","user_code":"ABCD-EFGH","verification_path":"/pair/device","verification_path_complete":"/pair/device?user_code=ABCD-EFGH","expires_in":600,"interval":5}"#,
    )
    .unwrap();
    assert_eq!(pending.path, "/pair/device?user_code=ABCD-EFGH");
    assert_eq!(pending.interval, 5);
    let installs = parse_installs(
        r#"[{"id":"i1","user_id":1,"device_id":"d","rom_id":7,"file_ids":[3,4],"status":"taken"}]"#,
    )
    .unwrap();
    assert_eq!(installs[0].rom_id, 7);
    assert_eq!(installs[0].file_ids, vec![3, 4]);
    let rom = parse_rom(r#"{"platform_slug":"gba","fs_name":"Game (USA).zip"}"#).unwrap();
    assert_eq!(rom.platform_slug, "gba");
    assert_eq!(rom.size, None);
}

#[test]
fn an_install_id_has_128_characters_at_most() {
    let listed = |id: String| parse_installs(&format!(r#"[{{"id":"{id}","rom_id":7}}]"#));
    assert_eq!(listed("a".repeat(129)), Err(ApiError::Server(200)));
    assert_eq!(listed("a".repeat(128)).unwrap().len(), 1);
}

#[test]
fn builds_requests() {
    assert_eq!(
        content_path(7, "Game (USA).zip", &[1, 2]),
        "/api/roms/7/content/Game%20%28USA%29.zip?file_ids=1,2"
    );
    assert_eq!(report_body(&Outcome::Done), r#"{"status":"done"}"#);
    assert_eq!(
        report_body(&Outcome::Failed("no".into())),
        r#"{"reason":"no","status":"failed"}"#
    );
}

fn pending(field: &str, value: serde_json::Value) -> Result<slot::romm::Pending, ApiError> {
    let mut v = serde_json::json!({
        "device_code": "dc",
        "user_code": "ABCD-EFGH",
        "verification_path_complete": "/pair",
        "interval": 5,
    });
    v[field] = value;
    parse_pending(&v.to_string())
}

#[test]
fn a_pairing_interval_is_one_second_to_a_minute() {
    for bad in [0, 61, 1_000_000_000, u64::MAX] {
        assert_eq!(
            pending("interval", bad.into()),
            Err(ApiError::Server(200)),
            "{bad}"
        );
    }
    assert!(pending("interval", "5".into()).is_err());
    for good in [1, 60] {
        assert_eq!(pending("interval", good.into()).unwrap().interval, good);
    }
    assert_eq!(pending("interval", ().into()).unwrap().interval, 5);
}

#[test]
fn a_pairing_code_has_32_characters_at_most() {
    let long = "A".repeat(33);
    assert_eq!(
        pending("user_code", long.into()),
        Err(ApiError::Server(200))
    );
    assert_eq!(pending("user_code", "".into()), Err(ApiError::Server(200)));
    assert!(pending("user_code", "A".repeat(32).into()).is_ok());
}

#[test]
fn a_pairing_path_is_a_short_path_on_the_same_server() {
    let long = format!("/{}", "a".repeat(512));
    for bad in ["", "@other/x", ".other/x", ":81/x", long.as_str()] {
        assert_eq!(
            pending("verification_path_complete", bad.into()),
            Err(ApiError::Server(200)),
            "{bad:.20}"
        );
    }
    assert!(pending("verification_path_complete", long[..512].into()).is_ok());
}

mod loopback {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    use slot::romm::api::{http_api_within, Install, Outcome};
    use slot::romm::install::{install, Stopped, TEMP_DIR};
    use slot::romm::{http_api, ApiError, Cancel, Protocol, RommConf, Room};
    use slot::server::RESERVE;
    use std::time::Duration;

    const MAX_GAME: u64 = 8 * 1024 * 1024;
    const ROOM: Room = Room {
        max: MAX_GAME,
        free: &|| u64::MAX,
    };

    fn serve(response: &'static [u8], hold: bool) -> (RommConf, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = sock.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&buf[..n]);
            }
            // Closing on a body left unread can take the answer away with it.
            let head = String::from_utf8_lossy(&seen).to_ascii_lowercase();
            let (head, body) = head.split_once("\r\n\r\n").unwrap_or((&head, ""));
            let length = head.split("content-length: ").nth(1);
            let length = length.and_then(|l| l.lines().next()?.parse().ok());
            let mut left = length.unwrap_or(0usize).saturating_sub(body.len());
            while left > 0 {
                match sock.read(&mut buf).unwrap() {
                    0 => break,
                    n => left = left.saturating_sub(n),
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&seen).to_string());
            sock.write_all(response).unwrap();
            if hold {
                thread::sleep(std::time::Duration::from_millis(300));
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

    #[test]
    fn pairing_requests_send_no_authorization() {
        let body = r#"{"device_code":"dc","user_code":"U","verification_path_complete":"/p","expires_in":1,"interval":1}"#;
        let response: &'static [u8] = Box::leak(
            format!(
                "HTTP/1.1 201 Created\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_boxed_str()
            .into_boxed_bytes(),
        );
        let (conf, rx) = serve(response, false);
        http_api(&conf).pair_start(&conf).unwrap();
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("/api/auth/device/init"));
        assert!(!request.contains("authorization"));
    }

    #[test]
    fn authed_requests_send_the_bearer() {
        let (conf, rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
            false,
        );
        assert_eq!(http_api(&conf).claim(), Ok(vec![]));
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("authorization: bearer secret-token"));
    }

    #[test]
    fn short_body_is_truncated() {
        let (conf, _rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nabc",
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let result = http_api(&conf).download(
            1,
            "a.gba",
            &[],
            &dir.path().join("a.gba"),
            &ROOM,
            &Cancel::default(),
        );
        assert_eq!(result, Err(ApiError::Truncated));
    }

    /// The server answered, then the line broke: not the same as no answer.
    #[test]
    fn a_body_that_breaks_off_is_a_line_dropped() {
        let (conf, _rx) = serve(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\nzz\r\n",
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        assert_eq!(fetch(&conf, &to), Err(ApiError::Dropped));
        let (conf, _rx) = serve(b"", false);
        assert_eq!(fetch(&conf, &to), Err(ApiError::Offline));
    }

    /// Something came each time: these tries are counted, and end.
    #[test]
    fn an_answer_that_cannot_be_read_is_not_a_silent_server() {
        let game = |answers: Vec<Answer>| {
            let (conf, _rx) = talking(answers);
            let dir = tempfile::tempdir().unwrap();
            fetch(&conf, &dir.path().join("a.gba"))
        };
        let away =
            || say("302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let around = (0..11).map(|_| away()).collect();
        assert_eq!(game(around), Err(ApiError::Dropped), "redirects");
        let broken = say("200 OK\r\nno colon here\r\n\r\n");
        assert_eq!(game(vec![broken]), Err(ApiError::Dropped), "headers");
        let long = say(format!("200 OK\r\nX: {}\r\n\r\n", "a".repeat(70_000)));
        assert_eq!(game(vec![long]), Err(ApiError::Dropped), "long headers");

        let (conf, _rx) = talking(vec![say("200 OK\r\nContent-Length: 5000\r\n\r\n{")]);
        assert_eq!(http_api(&conf).rom(1), Err(ApiError::Dropped), "json");
    }

    #[test]
    fn a_server_that_says_nothing_is_offline() {
        let conf = answering(|_| {
            thread::sleep(Duration::from_millis(900));
            Ok(())
        });
        let api = http_api_within(&conf, Duration::from_millis(300));
        assert_eq!(api.rom(1), Err(ApiError::Offline));
    }

    #[test]
    fn cancel_before_the_request_never_connects() {
        let (conf, _rx) = serve(b"", false);
        let dir = tempfile::tempdir().unwrap();
        let cancel = Cancel::default();
        cancel.set();
        let result =
            http_api(&conf).download(1, "a.gba", &[], &dir.path().join("a.gba"), &ROOM, &cancel);
        assert_eq!(result, Err(ApiError::Cancelled));
        assert!(!dir.path().join("a.gba").exists());
    }

    #[test]
    fn unwritable_target_is_a_write_error() {
        let (conf, _rx) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let result = http_api(&conf).download(
            1,
            "a.gba",
            &[],
            &dir.path().join("missing").join("a.gba"),
            &ROOM,
            &Cancel::default(),
        );
        assert!(matches!(result, Err(ApiError::Write(_))));
    }

    /// Answers one request with whatever `answer` writes; a client that hangs up ends it.
    fn answering(
        answer: impl FnOnce(&mut std::net::TcpStream) -> std::io::Result<()> + Send + 'static,
    ) -> RommConf {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && sock.read(&mut byte).unwrap_or(0) == 1 {
                seen.push(byte[0]);
            }
            let _ = answer(&mut sock);
        });
        RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(port),
            device_id: Some("d".into()),
            token: Some("t".into()),
            ..RommConf::default()
        }
    }

    fn fetch(conf: &RommConf, to: &std::path::Path) -> Result<(), ApiError> {
        http_api(conf).download(1, "a.gba", &[], to, &ROOM, &Cancel::default())
    }

    #[test]
    fn a_download_with_no_announced_size_stops_at_the_limit() {
        let conf = answering(|sock| {
            sock.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")?;
            let mut chunk = b"100000\r\n".to_vec();
            chunk.resize(chunk.len() + 0x10_0000, 7);
            chunk.extend_from_slice(b"\r\n");
            for _ in 0..MAX_GAME / 0x10_0000 + 8 {
                sock.write_all(&chunk)?;
            }
            sock.write_all(b"0\r\n\r\n")
        });
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        assert_eq!(fetch(&conf, &to), Err(ApiError::TooBig));
        assert!(std::fs::metadata(&to).unwrap().len() <= MAX_GAME);
    }

    #[test]
    fn a_download_announced_too_big_writes_nothing() {
        let conf = answering(|sock| {
            let len = MAX_GAME + 1;
            sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n").as_bytes())
        });
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        assert_eq!(fetch(&conf, &to), Err(ApiError::TooBig));
        assert!(!to.exists());
    }

    fn fetch_with(conf: &RommConf, to: &std::path::Path, free: u64) -> Result<(), ApiError> {
        let room = Room {
            max: MAX_GAME,
            free: &|| free,
        };
        http_api(conf).download(1, "a.gba", &[], to, &room, &Cancel::default())
    }

    #[test]
    fn a_download_that_would_not_leave_the_reserve_writes_nothing() {
        let announced =
            || answering(|sock| sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc"));
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        let short = fetch_with(&announced(), &to, RESERVE + 2);
        assert!(matches!(short, Err(ApiError::Write(_))), "{short:?}");
        assert!(!to.exists());
        assert_eq!(fetch_with(&announced(), &to, RESERVE + 3), Ok(()));
    }

    #[test]
    fn a_download_with_no_announced_size_stops_at_the_reserve() {
        let conf = answering(|sock| {
            sock.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")?;
            for _ in 0..64 {
                sock.write_all(b"400\r\n")?;
                sock.write_all(&[7; 0x400])?;
                sock.write_all(b"\r\n")?;
            }
            sock.write_all(b"0\r\n\r\n")
        });
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        const SPARE: u64 = 0x2000;
        let used = || std::fs::metadata(&to).map_or(0, |m| m.len());
        let room = Room {
            max: MAX_GAME,
            free: &|| RESERVE + SPARE - used(),
        };
        let got = http_api(&conf).download(1, "a.gba", &[], &to, &room, &Cancel::default());
        assert!(matches!(got, Err(ApiError::Write(_))), "{got:?}");
        assert!(used() <= SPARE);
    }

    #[test]
    fn a_download_longer_than_announced_stops_there() {
        let conf = answering(|sock| {
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n")?;
            sock.write_all(b"Transfer-Encoding: chunked\r\n\r\n")?;
            sock.write_all(b"3\r\nabc\r\n0\r\n\r\n")
        });
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        let got = fetch_with(&conf, &to, RESERVE + 1);
        assert_eq!(got, Err(ApiError::Truncated));
        assert!(std::fs::metadata(&to).map_or(0, |m| m.len()) <= 1);
    }

    /// `body`, one byte every 50 ms.
    fn dripping(body: &'static [u8]) -> RommConf {
        answering(move |sock| {
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            sock.write_all(head.as_bytes())?;
            for byte in body {
                sock.write_all(&[*byte])?;
                thread::sleep(Duration::from_millis(50));
            }
            Ok(())
        })
    }

    #[test]
    fn an_answer_that_drips_in_is_given_up() {
        let conf = dripping(b"[                                       ]");
        let began = std::time::Instant::now();
        let api = http_api_within(&conf, Duration::from_millis(400));
        assert_eq!(api.claim(), Err(ApiError::Dropped));
        assert!(began.elapsed() < Duration::from_millis(1500));
    }

    #[test]
    fn a_slow_download_outlives_the_limit_of_an_answer() {
        let conf = dripping(b"0123456789abcdefghij");
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.gba");
        let api = http_api_within(&conf, Duration::from_millis(400));
        let got = api.download(1, "a.gba", &[], &to, &ROOM, &Cancel::default());
        assert_eq!(got, Ok(()));
        assert_eq!(std::fs::metadata(&to).unwrap().len(), 20);
    }

    type Answer = Box<dyn FnOnce(&str, &mut std::net::TcpStream) -> std::io::Result<()> + Send>;

    /// One answer per connection, each given the head of the request, which is sent back too.
    fn talking(answers: Vec<Answer>) -> (RommConf, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for answer in answers {
                let (mut sock, _) = listener.accept().unwrap();
                let mut seen = Vec::new();
                let mut buf = [0u8; 1024];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut buf).unwrap() {
                        0 => break,
                        n => seen.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&seen).to_ascii_lowercase();
                let _ = tx.send(head.clone());
                let _ = answer(&head, &mut sock);
            }
        });
        let conf = RommConf {
            protocol: Protocol::Http,
            server: "127.0.0.1".into(),
            port: Some(port),
            device_id: Some("d".into()),
            token: Some("t".into()),
            ..RommConf::default()
        };
        (conf, rx)
    }

    fn say(text: impl Into<String>) -> Answer {
        let text = text.into();
        Box::new(move |_, sock| {
            sock.write_all(format!("HTTP/1.1 {text}").as_bytes())?;
            sock.flush()
        })
    }

    const WHOLE: &str = "0123456789";
    const TAG: &str = "ETag: \"v1\"\r\n";

    /// `WHOLE` announced, its first four bytes sent, and the line cut.
    fn cut(headers: &str) -> Answer {
        say(format!(
            "200 OK\r\nContent-Length: 10\r\n{headers}\r\n{}",
            &WHOLE[..4]
        ))
    }

    fn part(headers: &str, body: &str) -> Answer {
        let len = body.len();
        say(format!(
            "206 Partial Content\r\nContent-Length: {len}\r\n{headers}\r\n{body}"
        ))
    }

    fn names_in(dir: &std::path::Path) -> Vec<String> {
        let names = std::fs::read_dir(dir).unwrap();
        names
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    #[test]
    fn a_download_cut_short_goes_on_where_it_stopped() {
        for (headers, validator) in [
            (TAG, "\"v1\""),
            (
                "ETag: W/\"v1\"\r\nLast-Modified: Thu, 25 Dec 2025 03:00:00 GMT\r\n",
                "thu, 25 dec 2025 03:00:00 gmt",
            ),
        ] {
            let rest = format!("{headers}Content-Range: bytes 4-9/10\r\n");
            let (conf, rx) = talking(vec![cut(headers), part(&rest, &WHOLE[4..])]);
            let dir = tempfile::tempdir().unwrap();
            let to = dir.path().join("r1.part");
            assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
            assert_eq!(fetch(&conf, &to), Ok(()));
            assert_eq!(std::fs::read_to_string(&to).unwrap(), WHOLE);
            assert!(!rx.recv().unwrap().contains("range:"));
            let second = rx.recv().unwrap();
            assert!(second.contains("\r\nrange: bytes=4-\r\n"), "{second}");
            let if_range = format!("\r\nif-range: {validator}\r\n");
            assert!(second.contains(&if_range), "{second}");
        }
    }

    #[test]
    fn a_game_changed_on_the_server_is_fetched_whole() {
        let changed = "200 OK\r\nContent-Length: 6\r\nETag: \"v2\"\r\n\r\nabcdef";
        let (conf, _rx) = talking(vec![cut(TAG), say(changed)]);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("r1.part");
        assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
        assert_eq!(fetch(&conf, &to), Ok(()));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "abcdef");
    }

    /// What was kept is of no use then, and its place on the card is free again.
    #[test]
    fn a_game_sent_whole_again_has_the_room_its_first_part_took() {
        let rest = format!(
            "206 Partial Content\r\nContent-Length: 6\r\n{TAG}Content-Range: bytes 4-9/10\r\n\r\n45"
        );
        let whole = "200 OK\r\nContent-Length: 10\r\nETag: \"v2\"\r\n\r\nabcdefghij";
        let (conf, _rx) = talking(vec![cut(TAG), say(rest), say(whole)]);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("r1.part");
        let room = Room {
            max: MAX_GAME,
            free: &|| RESERVE + 10 - std::fs::metadata(&to).map_or(0, |m| m.len()),
        };
        let fetch = || http_api(&conf).download(1, "a.gba", &[], &to, &room, &Cancel::default());
        assert_eq!(fetch(), Err(ApiError::Truncated));
        assert_eq!(fetch(), Err(ApiError::Truncated));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), WHOLE[..6]);
        assert_eq!(fetch(), Ok(()));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "abcdefghij");
    }

    /// Nothing of the first try is left, and the next one starts over.
    #[test]
    fn an_answer_that_is_not_the_rest_of_the_game_is_dropped() {
        let refused = "416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n";
        let ranged =
            |range: &str, body: &str| part(&format!("{TAG}Content-Range: {range}\r\n"), body);
        for (what, answer) in [
            ("416", say(refused)),
            ("no range", part(TAG, "456789")),
            // Named at first, and no more: nothing tells it is still the same game.
            ("no tag", part("Content-Range: bytes 4-9/10\r\n", "456789")),
            ("another start", ranged("bytes 5-9/10", "56789")),
            ("another size", ranged("bytes 4-9/11", "456789")),
            ("not to the end", ranged("bytes 4-8/10", "45678")),
            ("another length", ranged("bytes 4-9/10", "45678")),
            (
                "another game",
                part("ETag: \"v2\"\r\nContent-Range: bytes 4-9/10\r\n", "456789"),
            ),
        ] {
            let whole = format!("200 OK\r\nContent-Length: 10\r\n{TAG}\r\n{WHOLE}");
            let (conf, rx) = talking(vec![cut(TAG), answer, say(whole)]);
            let dir = tempfile::tempdir().unwrap();
            let to = dir.path().join("r1.part");
            assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
            assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated), "{what}");
            assert!(names_in(dir.path()).is_empty(), "{what}");
            assert_eq!(fetch(&conf, &to), Ok(()), "{what}");
            assert_eq!(std::fs::read_to_string(&to).unwrap(), WHOLE, "{what}");
            let heads: Vec<String> = rx.iter().take(3).collect();
            assert!(heads[1].contains("range: bytes=4-"), "{what}");
            assert!(!heads[2].contains("range:"), "{what}");
        }
    }

    /// What two tries over one game get, when they are answered under these headers.
    fn went_on(first: &str, then: &str) -> bool {
        let rest = format!("{then}Content-Range: bytes 4-9/10\r\n");
        let (conf, rx) = talking(vec![cut(first), part(&rest, "efghij")]);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("r1.part");
        assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
        let second = fetch(&conf, &to);
        assert!(rx.iter().nth(1).unwrap().contains("range: bytes=4-"));
        if second == Ok(()) {
            assert_eq!(std::fs::read_to_string(&to).unwrap(), "0123efghij");
            return true;
        }
        assert_eq!(second, Err(ApiError::Truncated));
        assert!(names_in(dir.path()).is_empty());
        false
    }

    const WEAK: &str = "ETag: W/\"v1\"\r\n";
    const WEAK_2: &str = "ETag: W/\"v2\"\r\n";
    const DATE: &str = "Last-Modified: Thu, 25 Dec 2025 03:00:00 GMT\r\n";
    const DATE_2: &str = "Last-Modified: Thu, 25 Dec 2025 04:00:00 GMT\r\n";

    /// The server may not look at `If-Range`: what it names the rest by is checked here.
    #[test]
    fn the_rest_of_another_game_is_never_added() {
        let refused = [
            ("another weak tag", [WEAK, DATE], ["", WEAK_2]),
            ("another weak tag, same date", [WEAK, DATE], [WEAK_2, DATE]),
            ("weak tag gone, no date", [WEAK, DATE], ["", ""]),
            ("weak tag gone, same date", [WEAK, DATE], ["", DATE]),
            ("same weak tag, another date", [WEAK, DATE], [WEAK, DATE_2]),
            ("same tag, another date", [TAG, DATE], [TAG, DATE_2]),
            ("tag gone, same date", [TAG, DATE], ["", DATE]),
            ("another date", ["", DATE], ["", DATE_2]),
            ("a tag there was not", ["", DATE], [WEAK, DATE]),
            (
                "a tag no text can hold",
                ["", DATE],
                ["ETag: \"\u{e9}\"\r\n", DATE],
            ),
        ];
        let added: Vec<&str> = refused
            .iter()
            .filter(|(_, first, then)| went_on(&first.concat(), &then.concat()))
            .map(|(what, ..)| *what)
            .collect();
        assert!(added.is_empty(), "{added:?}");
    }

    /// A partial answer need not say the date again when the request gave it.
    #[test]
    fn the_rest_may_leave_the_date_out() {
        assert!(went_on(DATE, ""));
        assert!(went_on(&[WEAK, DATE].concat(), WEAK));
        assert!(went_on(&[TAG, DATE].concat(), TAG));
        assert!(went_on(TAG, &[TAG, DATE].concat()));
    }

    #[test]
    fn a_game_nothing_tells_apart_starts_over() {
        for headers in ["", "ETag: W/\"v1\"\r\n"] {
            let whole = format!("200 OK\r\nContent-Length: 10\r\n\r\n{WHOLE}");
            let (conf, rx) = talking(vec![cut(headers), say(whole)]);
            let dir = tempfile::tempdir().unwrap();
            let to = dir.path().join("r1.part");
            assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
            assert_eq!(fetch(&conf, &to), Ok(()));
            assert_eq!(std::fs::read_to_string(&to).unwrap(), WHOLE);
            assert!(rx.iter().take(2).all(|head| !head.contains("range:")));
        }
    }

    /// The game `WHOLE`, or the rest of it that is asked for.
    fn rest_of_it() -> Answer {
        Box::new(|head, sock| {
            let from = head.split("range: bytes=").nth(1).expect("no range asked");
            let from: usize = from.split('-').next().unwrap().parse().unwrap();
            let body = &WHOLE[from..];
            let range = format!("Content-Range: bytes {from}-9/10\r\n");
            part(&format!("{TAG}{range}"), body)(head, sock)
        })
    }

    fn game() -> Answer {
        let body = r#"{"platform_slug":"gba","fs_name":"a.gba"}"#;
        say(format!(
            "200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ))
    }

    fn installed(
        root: &std::path::Path,
        conf: &RommConf,
        cancel: &Cancel,
    ) -> Result<Outcome, Stopped> {
        let req = Install {
            id: "r1".into(),
            rom_id: 1,
            file_ids: Vec::new(),
        };
        let api = http_api(conf);
        install(root, api.as_ref(), &req, cancel, |_| u64::MAX).map(|done| done.outcome)
    }

    #[test]
    fn a_stopped_install_goes_on_where_it_stopped() {
        let cancel = Cancel::default();
        let stop = cancel.clone();
        let stopped: Answer = Box::new(move |head, sock| {
            cut(TAG)(head, sock)?;
            thread::sleep(Duration::from_millis(200));
            stop.set();
            sock.write_all(&WHOLE.as_bytes()[4..5])?;
            thread::sleep(Duration::from_millis(200));
            Ok(())
        });
        let (conf, _rx) = talking(vec![game(), stopped, game(), rest_of_it()]);
        let d = tempfile::tempdir().unwrap();
        assert_eq!(installed(d.path(), &conf, &cancel), Err(Stopped::Cancelled));
        let part = d.path().join(TEMP_DIR).join("r1.part");
        assert_eq!(std::fs::read_to_string(&part).unwrap(), WHOLE[..5]);
        let done = installed(d.path(), &conf, &Cancel::default());
        assert_eq!(done, Ok(Outcome::Done));
        let game = d.path().join("Games/GBA/a.gba");
        assert_eq!(std::fs::read_to_string(game).unwrap(), WHOLE);
        assert!(names_in(&d.path().join(TEMP_DIR)).is_empty());
    }

    /// All of it came before the stop: a server refuses to send from past the end.
    #[test]
    fn a_whole_game_not_put_away_yet_is_not_fetched_again() {
        let (conf, rx) = talking(vec![cut(TAG), rest_of_it()]);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("r1.part");
        assert_eq!(fetch(&conf, &to), Err(ApiError::Truncated));
        std::fs::write(&to, WHOLE).unwrap();
        assert_eq!(fetch(&conf, &to), Ok(()));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), WHOLE);
        assert!(rx.iter().nth(1).unwrap().contains("range: bytes=9-"));
    }

    #[test]
    fn a_busy_server_costs_nothing_of_the_game_and_a_refusal_drops_it() {
        for (status, kept) in [
            ("503 Busy", 2),
            ("429 Slow Down", 2),
            ("403 No", 0),
            ("404 Gone", 0),
        ] {
            let answer = say(format!("{status}\r\nContent-Length: 0\r\n\r\n"));
            let (conf, _rx) = talking(vec![game(), cut(TAG), game(), answer]);
            let d = tempfile::tempdir().unwrap();
            let cancel = Cancel::default();
            let first = installed(d.path(), &conf, &cancel);
            assert_eq!(first, Err(Stopped::Transient));
            let _ = installed(d.path(), &conf, &cancel);
            let left = names_in(&d.path().join(TEMP_DIR));
            assert_eq!(left.len(), kept, "{status} {left:?}");
        }
    }
}
