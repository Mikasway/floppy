//! A fake RetroArch client follows netplay_frontend.c's client-side handshake and
//! core packet framing. It does not call Floppy's RetroArch client implementation.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use slot::link_net::Cancel;
use slot::ra_link::{host, Player, RaFail, RaLink, MAX_PACKET};
use slot_retro::LinkChannel;

const CRC: u32 = 0x12345678;
const RANP: u32 = u32::from_be_bytes(*b"RANP");

fn parts(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_be_bytes()).collect()
}

fn tag(text: &str) -> [u8; 32] {
    let mut tag = [0; 32];
    tag[..text.len()].copy_from_slice(text.as_bytes());
    tag
}

fn read(s: &mut TcpStream, n: usize) -> Vec<u8> {
    let mut data = vec![0; n];
    s.read_exact(&mut data).unwrap();
    data
}

fn send(s: &mut TcpStream, words: &[u32], body: &[u8]) {
    s.write_all(&parts(words)).unwrap();
    s.write_all(body).unwrap();
}

fn prepare() -> (
    SocketAddr,
    Cancel,
    thread::JoinHandle<Result<RaLink, RaFail>>,
) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = listener.local_addr().unwrap();
    let cancel = Cancel::new();
    let flag = cancel.clone();
    let task = thread::spawn(move || {
        host(
            listener,
            &Player {
                crc: CRC,
                nick: "Floppy".into(),
            },
            &flag,
        )
    });
    (at, cancel, task)
}

fn read_host_info(at: SocketAddr) -> TcpStream {
    let mut stream = TcpStream::connect_timeout(&at, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    send(&mut stream, &[RANP, 262152, 1, 8, 8, 0], &[]);
    assert_eq!(read(&mut stream, 24), parts(&[RANP, 262152, 0, 0, 8, 0]));
    send(&mut stream, &[0x20, 32], &tag("Computer"));
    assert_eq!(read(&mut stream, 8), parts(&[0x20, 32]));
    assert_eq!(read(&mut stream, 32), tag("Floppy"));
    assert_eq!(read(&mut stream, 12), parts(&[0x22, 68, CRC]));
    assert_eq!(read(&mut stream, 32), tag("gpSP"));
    assert_eq!(read(&mut stream, 32), tag("gpSP v1.0"));
    stream
}

fn client(at: SocketAddr, crc: u32) -> TcpStream {
    let mut stream = read_host_info(at);
    send(
        &mut stream,
        &[0x22, 68, crc],
        &[tag("gpSP"), tag("gpSP v1.0")].concat(),
    );
    stream
}

fn play(at: SocketAddr) -> TcpStream {
    let mut stream = client(at, CRC);
    assert_eq!(read(&mut stream, 16), parts(&[0x23, 184, 0, 1]));
    assert_eq!(read(&mut stream, 144), vec![0; 144]);
    assert_eq!(read(&mut stream, 32), tag("Computer"));
    send(&mut stream, &[0x48, 4, 65535], b"wait");
    send(&mut stream, &[0x1100, 0], &[]);
    assert_eq!(read(&mut stream, 8), parts(&[0x1101, 0]));
    send(&mut stream, &[0x25, 4, 0], &[]);
    assert_eq!(read(&mut stream, 20), parts(&[0x26, 60, 1, 0xc0000001, 0]));
    assert_eq!(read(&mut stream, 16), vec![0; 16]);
    assert_eq!(read(&mut stream, 32), tag("Computer"));
    stream
}

fn until<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        if let Some(value) = check() {
            return value;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("waited too long");
}

#[test]
fn the_guest_joins_without_a_save_and_exchanges_packets() {
    let (at, _, task) = prepare();
    let mut stream = play(at);
    let mut link = task.join().unwrap().unwrap();
    assert!(TcpStream::connect_timeout(&at, Duration::from_millis(200)).is_err());
    send(&mut stream, &[0x48, 5, 65535], b"guest");
    assert_eq!(until(|| link.try_recv()), b"guest");
    link.send(0, b"host");
    assert_eq!(read(&mut stream, 12), parts(&[0x48, 4, 0]));
    assert_eq!(read(&mut stream, 4), b"host");
    send(&mut stream, &[2, 0], &[]);
    until(|| link.is_closed().then_some(()));
    assert!(link.peer_ended());
}

#[test]
fn a_different_game_does_not_get_sync() {
    let (at, _, task) = prepare();
    let mut stream = client(at, CRC ^ 1);
    assert_eq!(read(&mut stream, 8), parts(&[1, 0]));
    assert_eq!(task.join().unwrap().err(), Some(RaFail::Game));
}

#[test]
fn a_guest_with_invalid_packets_is_closed_without_delivering_them() {
    for (head, data) in [
        (vec![0x48, MAX_PACKET as u32 + 1, 0], vec![]),
        (vec![0x48, 1, 2], vec![0]),
        (vec![0x23, 4], vec![0; 4]),
        (vec![0x42, 4], vec![0; 4]),
        (vec![0x0077, 0], vec![]),
        (vec![0x1000, 96], vec![]),
    ] {
        let (at, _, task) = prepare();
        let mut stream = play(at);
        let mut link = task.join().unwrap().unwrap();
        send(&mut stream, &head, &data);
        until(|| link.is_closed().then_some(()));
        assert_eq!(link.try_recv(), None);
        assert!(!link.peer_ended() && link.gave_up());
        let mut byte = [0];
        match stream.read(&mut byte) {
            Ok(0) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            result => panic!("invalid guest did not disconnect: {result:?}"),
        }
    }
}

#[test]
fn a_cut_does_not_deliver_an_incomplete_packet() {
    let (at, _, task) = prepare();
    let mut stream = play(at);
    let mut link = task.join().unwrap().unwrap();
    send(&mut stream, &[0x48, 8, 0], b"half");
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    until(|| link.is_closed().then_some(()));
    assert_eq!(link.try_recv(), None);
    assert!(!link.peer_ended());
}

#[test]
fn cancellation_closes_waiting_and_half_open_connections() {
    for connecting in [false, true] {
        let (at, cancel, task) = prepare();
        let _stream = connecting.then(|| {
            let mut stream = TcpStream::connect(at).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            send(&mut stream, &[RANP, 262152, 1, 8, 8, 0], &[]);
            assert_eq!(read(&mut stream, 24), parts(&[RANP, 262152, 0, 0, 8, 0]));
            stream
        });
        cancel.cancel();
        assert_eq!(task.join().unwrap().err(), Some(RaFail::Cancelled));
        assert!(TcpStream::connect_timeout(&at, Duration::from_millis(200)).is_err());
    }
}

#[test]
fn the_host_refuses_a_socket_listening_on_all_interfaces() {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let player = Player {
        crc: CRC,
        nick: "Floppy".into(),
    };
    assert_eq!(
        host(listener, &player, &Cancel::new()).err(),
        Some(RaFail::NoWifi)
    );
}

#[test]
fn a_burst_waits_for_the_game_to_drain_the_queue() {
    let (at, _, task) = prepare();
    let mut stream = play(at);
    let mut link = task.join().unwrap().unwrap();
    let bytes: Vec<_> = (0u8..200)
        .flat_map(|i| [parts(&[0x48, 1, 0]), vec![i]].concat())
        .collect();
    stream.write_all(&bytes).unwrap();
    // Give the network time to fill all 64 entries before the first game frame.
    thread::sleep(Duration::from_millis(100));
    for wanted in 0u8..200 {
        thread::sleep(Duration::from_millis(16));
        assert_eq!(until(|| link.try_recv()), [wanted]);
    }
    assert!(!link.is_closed());
}

#[test]
fn chat_is_discarded_without_interrupting_the_game() {
    let (at, _, task) = prepare();
    let mut stream = play(at);
    let mut link = task.join().unwrap().unwrap();
    send(&mut stream, &[0x1000, 5], b"hello");
    send(&mut stream, &[0x48, 4, 0], b"game");
    assert_eq!(until(|| link.try_recv()), b"game");
    assert!(!link.is_closed());
}

#[test]
fn a_silent_connection_times_out_and_the_next_guest_joins() {
    let (at, _, task) = prepare();
    let mut silent = TcpStream::connect(at).unwrap();
    silent
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    assert_eq!(silent.read(&mut [0]).unwrap(), 0);
    let _stream = play(at);
    assert!(task.join().unwrap().is_ok());
}

#[test]
fn a_non_retroarch_connection_does_not_close_the_invitation() {
    let (at, _, task) = prepare();
    let mut stranger = TcpStream::connect(at).unwrap();
    stranger
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stranger.write_all(&[0; 24]).unwrap();
    assert_eq!(stranger.read(&mut [0]).unwrap(), 0);
    let _stream = play(at);
    assert!(task.join().unwrap().is_ok());
}

#[test]
fn an_incompatible_retroarch_client_ends_the_invitation() {
    let (at, _, task) = prepare();
    let mut stream = TcpStream::connect(at).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    send(&mut stream, &[RANP, 262152, 1, 4, 4, 0], &[]);
    assert_eq!(read(&mut stream, 24), parts(&[RANP, 262152, 0, 0, 0, 0]));
    assert_eq!(task.join().unwrap().err(), Some(RaFail::Version));
}

#[test]
fn a_guest_leaving_after_reading_the_host_info_is_a_core_refusal() {
    let (at, cancel, task) = prepare();
    drop(read_host_info(at));
    let end = Instant::now() + Duration::from_secs(2);
    while !task.is_finished() && Instant::now() < end {
        thread::sleep(Duration::from_millis(5));
    }
    cancel.cancel();
    assert_eq!(task.join().unwrap().err(), Some(RaFail::Core));
}

#[test]
fn the_fourth_failed_address_is_closed_before_the_header_timeout() {
    let (at, cancel, task) = prepare();
    for _ in 0..3 {
        let mut stranger = TcpStream::connect(at).unwrap();
        stranger
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stranger.write_all(&[0; 24]).unwrap();
        assert_eq!(stranger.read(&mut [0]).unwrap(), 0);
    }
    let mut silent = TcpStream::connect(at).unwrap();
    silent
        .set_read_timeout(Some(Duration::from_millis(750)))
        .unwrap();
    let closed = silent.read(&mut [0]);
    cancel.cancel();
    assert_eq!(task.join().unwrap().err(), Some(RaFail::Cancelled));
    assert!(matches!(closed, Ok(0)), "{closed:?}");
}
