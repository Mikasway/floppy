//! What is left of a refused upload is read so that the page gets its answer, but not without end.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use slot::server::Server;

const AUTH: &str = "c2xvdDoxMjM0";
const MIB: usize = 1 << 20;

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("Games/GBA")).unwrap();
    fs::write(dir.path().join("Games/GBA/Alpha.gba"), b"rom").unwrap();
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

/// Says a picture of `length` bytes is coming.
fn picture(server: &Server, length: usize) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    s.set_write_timeout(Some(Duration::from_secs(60))).unwrap();
    write!(
        s,
        "POST /api/games/GBA/0/art?rom=Alpha.gba HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Length: {length}\r\n\r\n"
    )
    .unwrap();
    s
}

#[test]
fn a_picture_a_little_too_heavy_gets_its_answer() {
    let (_d, server) = start();
    let mut s = picture(&server, 9 * MIB);
    // In two goes, as over Wi-Fi: an answer given before the end cuts the second.
    s.write_all(&vec![0; MIB]).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    s.write_all(&vec![0; 8 * MIB]).unwrap();
    let mut said = String::new();
    s.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 413 "), "{said}");
    assert!(said.ends_with(r#"{"error":"image too large"}"#), "{said}");
    server.stop();
}

#[test]
fn a_huge_upload_is_cut() {
    let (_d, server) = start();
    let mut s = picture(&server, 1024 * MIB);
    let piece = vec![0; MIB];
    let sent = (0..256).take_while(|_| s.write_all(&piece).is_ok()).count();
    // What the network holds on the way comes on top.
    assert!((64..128).contains(&sent), "{sent} MiB went through");
    server.stop();
}
