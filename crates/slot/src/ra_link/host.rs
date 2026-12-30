//! One gpSP guest, using RetroArch's public netplay handshake and core-packet mode.
use std::collections::HashMap;
use std::net::TcpListener;

use super::*;

const INVITATION: Duration = Duration::from_secs(180);
const FIRST_HEADER: Duration = Duration::from_millis(1500);
const GUEST_HANDSHAKE: Duration = Duration::from_secs(5);
const MAX_FAILURES: u8 = 3;
const MAX_FAILED_PEERS: usize = 1024;

#[derive(Default)]
struct FailedPeers(HashMap<Ipv4Addr, u8>);

impl FailedPeers {
    fn accepts(&self, ip: Ipv4Addr) -> bool {
        self.0.get(&ip).map_or_else(
            || self.0.len() < MAX_FAILED_PEERS,
            |&count| count < MAX_FAILURES,
        )
    }

    /// Only call after admitting this address and trying its handshake.
    fn note_failure(&mut self, ip: Ipv4Addr) {
        *self.0.entry(ip).or_default() += 1;
    }
}

fn refuse(mut stream: &TcpStream, why: RaFail) -> RaFail {
    let _ = stream.write_all(&words(&[NAK, 0]));
    why
}

fn on_network(local: Ipv4Addr, peer: Ipv4Addr) -> bool {
    if local.is_loopback() {
        return peer.is_loopback();
    }
    is_local(local) && is_local(peer) && same_subnet(local, peer)
}

#[cfg(unix)]
fn same_subnet(local: Ipv4Addr, peer: Ipv4Addr) -> bool {
    let mut list = std::ptr::null_mut();
    // Query the mask of the address we actually bound, not a guessed /24.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return false;
    }
    let mut current = list;
    let mut found = false;
    while !current.is_null() {
        let interface = unsafe { &*current };
        current = interface.ifa_next;
        let ipv4 = |addr: *const libc::sockaddr| {
            if addr.is_null() || unsafe { (*addr).sa_family } as i32 != libc::AF_INET {
                return None;
            }
            let addr = unsafe { &*addr.cast::<libc::sockaddr_in>() };
            Some(u32::from_be(addr.sin_addr.s_addr))
        };
        if interface.ifa_flags & libc::IFF_UP as u32 == 0
            || ipv4(interface.ifa_addr) != Some(u32::from(local))
        {
            continue;
        }
        found = ipv4(interface.ifa_netmask)
            .is_some_and(|mask| mask != 0 && u32::from(local) & mask == u32::from(peer) & mask);
        if found {
            break;
        }
    }
    unsafe { libc::freeifaddrs(list) };
    found
}

// The device is Unix. Desktop protocol fixtures may still use loopback.
#[cfg(not(unix))]
fn same_subnet(_: Ipv4Addr, _: Ipv4Addr) -> bool {
    false
}

/// Wait for a guest on the Wi-Fi address the player selected. The socket goes away
/// at the end of the handshake; an active game keeps only its connected stream.
pub fn host(listener: TcpListener, me: &Player, cancel: &Cancel) -> Result<RaLink, RaFail> {
    let SocketAddr::V4(local) = listener.local_addr().map_err(|_| RaFail::Absent)? else {
        return Err(RaFail::NoWifi);
    };
    if !may_reach(*local.ip()) {
        return Err(RaFail::NoWifi);
    }
    listener
        .set_nonblocking(true)
        .map_err(|_| RaFail::Refused)?;
    let end = Instant::now() + INVITATION;
    let mut failed = FailedPeers::default();
    loop {
        if cancel.is_cancelled() {
            return Err(RaFail::Cancelled);
        }
        if Instant::now() >= end {
            return Err(RaFail::Absent);
        }
        let (stream, peer) = match listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(TICK);
                continue;
            }
            Err(_) => return Err(RaFail::Refused),
        };
        let SocketAddr::V4(peer) = peer else {
            continue;
        };
        let ip = *peer.ip();
        if !failed.accepts(ip)
            || !on_network(*local.ip(), ip)
            || stream.set_nonblocking(false).is_err()
            || tune(&stream).is_err()
        {
            continue;
        }
        match shake_guest(&stream, me, cancel, end) {
            Ok(()) => {
                drop(listener);
                return RaLink::carry(stream, true).map_err(|_| RaFail::Refused);
            }
            Err(why @ (RaFail::Game | RaFail::Core | RaFail::Version | RaFail::Cancelled)) => {
                return Err(why);
            }
            Err(_) => failed.note_failure(ip),
        }
    }
}

fn shake_guest(
    stream: &TcpStream,
    me: &Player,
    cancel: &Cancel,
    end: Instant,
) -> Result<(), RaFail> {
    let stop = || cancel.is_cancelled();
    let mut wire = Wire {
        stream,
        end: end.min(Instant::now() + FIRST_HEADER),
        stop: &stop,
    };
    let mut out = stream;
    let mut say = |data: &[u8]| out.write_all(data).map_err(|_| RaFail::Refused);

    // In a client header, word three gives its highest protocol. Zero means
    // the minimum in word four is the only one it speaks.
    let header = wire.take::<24>()?;
    if word(&header, 0) != MAGIC {
        return Err(RaFail::Refused);
    }
    let low = word(&header, 16);
    let hi = match word(&header, 12) {
        0 => low,
        n => n,
    };
    let version = hi.min(*PROTOCOLS.end());
    if low > version || !PROTOCOLS.contains(&version) {
        say(&words(&[MAGIC, PLATFORM, 0, 0, 0, 0]))?;
        return Err(RaFail::Version);
    }
    wire.end = end.min(Instant::now() + GUEST_HANDSHAKE);
    say(&words(&[MAGIC, PLATFORM, 0, 0, version, 0]))?;
    if wire.command()? != (NICK, NAME) {
        return Err(RaFail::Refused);
    }
    let nick = wire.take::<NAME>()?;
    say(&words(&[NICK, NAME as u32]))?;
    say(&field(&me.nick))?;
    say(&words(&[INFO, INFO_LEN as u32, me.crc]))?;
    say(&field(CORE))?;
    say(&field(CORE_LINK))?;
    match wire.command() {
        Ok((INFO, INFO_LEN)) => {}
        // RetroArch can reject the core as soon as it has read our info.
        Err(Cut::Left) => return Err(RaFail::Core),
        Err(cut) => return Err(cut.into()),
        Ok(_) => return Err(RaFail::Refused),
    }
    let info = wire.take::<INFO_LEN>()?;
    if !says(&info[4..4 + NAME], CORE) {
        return Err(refuse(stream, RaFail::Core));
    }
    if !says(&info[4 + NAME..], CORE_LINK) {
        return Err(refuse(stream, RaFail::Version));
    }
    if word(&info, 0) != me.crc {
        return Err(refuse(stream, RaFail::Game));
    }

    // Frame zero, guest number one, no input devices, and no SRAM or state.
    let mut sync = [0; SYNC_LEN];
    sync[7] = 1;
    let nick = match nick.iter().position(|&b| b == 0) {
        Some(end) => field(&String::from_utf8_lossy(&nick[..end])),
        None => field(""),
    };
    sync[SYNC_LEN - NAME..].copy_from_slice(&nick);
    say(&words(&[SYNC, SYNC_LEN as u32]))?;
    say(&sync)?;
    loop {
        match wire.command()? {
            (PLAY, 4) => {
                let _ = wire.take::<4>()?;
                let mut mode = [0; MODE_LEN];
                mode[..8].copy_from_slice(&words(&[1, MODE_YOU | MODE_PLAYING | 1]));
                mode[MODE_LEN - NAME..].copy_from_slice(&nick);
                say(&words(&[MODE, MODE_LEN as u32]))?;
                return say(&mode);
            }
            (PING, 0) => say(&words(&[PONG, 0]))?,
            (PONG, 0) => {}
            // A real gpSP may send from its start callback while it is still a spectator.
            (NETPACKET, len) => {
                let _ = guest_packet(&mut wire, len)?;
            }
            _ => return Err(RaFail::Refused),
        }
    }
}

pub(super) fn guest_packet(wire: &mut Wire<'_>, len: usize) -> Result<Vec<u8>, Cut> {
    if len == 0 || len > MAX_PACKET {
        return Err(Cut::Gone);
    }
    if !matches!(word(&wire.take::<4>()?, 0), 0 | 65535) {
        return Err(Cut::Gone);
    }
    let mut data = vec![0; len];
    wire.fill(&mut data)?;
    if !crate::link_packet::sound(&data) {
        return Err(Cut::Gone);
    }
    Ok(data)
}

#[cfg(all(test, unix))]
#[test]
fn same_subnet_uses_the_bound_interfaces_mask() {
    assert!(same_subnet(
        Ipv4Addr::LOCALHOST,
        Ipv4Addr::new(127, 0, 0, 2)
    ));
    assert!(!same_subnet(
        Ipv4Addr::LOCALHOST,
        Ipv4Addr::new(192, 0, 2, 1)
    ));
}

#[cfg(test)]
#[test]
fn handshake_failures_are_counted_per_peer_and_per_invitation() {
    let repeated = Ipv4Addr::new(192, 168, 1, 21);
    let another = Ipv4Addr::new(192, 168, 1, 22);
    let mut failed = FailedPeers::default();
    for _ in 0..3 {
        assert!(failed.accepts(repeated));
        failed.note_failure(repeated);
    }
    assert!(!failed.accepts(repeated));
    assert!(failed.accepts(another));
    assert!(FailedPeers::default().accepts(repeated));
}

#[cfg(test)]
#[test]
fn the_failed_peer_table_has_a_fixed_limit() {
    let mut failed = FailedPeers::default();
    for i in 0..MAX_FAILED_PEERS as u32 {
        let ip = Ipv4Addr::from(0x0a00_0000 + i);
        assert!(failed.accepts(ip));
        failed.note_failure(ip);
    }
    assert!(!failed.accepts(Ipv4Addr::new(10, 0, 5, 0)));
    assert!(failed.accepts(Ipv4Addr::new(10, 0, 0, 1)));
}
