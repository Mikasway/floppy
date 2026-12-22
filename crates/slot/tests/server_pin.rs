use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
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

fn start(root: &Path, pin: &str) -> Server {
    Server::start(root.to_path_buf(), 0, pin.to_string()).unwrap()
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
        let sent = write!(s, "{target} HTTP/1.1\r\nHost: x\r\n{auth}\r\n");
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

const TAGS: &str = "GET /api/tags";

#[test]
fn trying_the_10_000_codes_never_opens_the_card() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("Saves/GBA/Alpha.sav");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    std::fs::write(&save, b"save").unwrap();
    let server = start(dir.path(), "7391");
    let port = server.port();
    let next = AtomicUsize::new(0);
    let opened = AtomicUsize::new(0);
    let wrong = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..16 {
            s.spawn(|| loop {
                let code = next.fetch_add(1, Ordering::SeqCst);
                if code >= 10_000 {
                    return;
                }
                let target = "DELETE /api/saves/GBA/Alpha.sav";
                match ask(port, target, Some(&format!("{code:04}"))).0 {
                    401 => wrong.fetch_add(1, Ordering::SeqCst),
                    429 => 0,
                    _ => opened.fetch_add(1, Ordering::SeqCst),
                };
            });
        }
    });
    assert_eq!(opened.load(Ordering::SeqCst), 0, "a guess got in");
    let wrong = wrong.load(Ordering::SeqCst);
    assert!(wrong <= 5, "{wrong} guesses answered");
    assert_eq!(std::fs::read(&save).unwrap(), b"save");
    server.stop();
}

#[test]
fn a_page_left_open_with_an_old_pin_does_not_lock_the_owner_out() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(dir.path(), "7391");
    for _ in 0..50 {
        assert_eq!(ask(server.port(), TAGS, Some("1111")).0, 401);
        assert_eq!(ask(server.port(), TAGS, None).0, 401);
    }
    assert_eq!(ask(server.port(), TAGS, Some("7391")).0, 200);
    server.stop();
}

#[test]
fn opening_gamebit_again_lifts_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(dir.path(), "7391");
    for code in 0..10 {
        ask(server.port(), TAGS, Some(&format!("{code:04}")));
    }
    let (status, reply) = ask(server.port(), TAGS, Some("7391"));
    assert_eq!(status, 429, "{reply}");
    assert!(
        reply.starts_with("HTTP/1.1 429 Too Many Requests"),
        "{reply}"
    );
    assert!(reply.contains("too many wrong PINs"), "{reply}");
    // The page itself still opens, to say so.
    assert_eq!(ask(server.port(), "GET /api/auth", None).0, 200);
    server.stop();
    let server = start(dir.path(), "2846");
    assert_eq!(ask(server.port(), TAGS, Some("2846")).0, 200);
    server.stop();
}
