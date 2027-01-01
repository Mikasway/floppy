//! gpSP played with a RetroArch host on the same network. slot is the client: it finds the host,
//! shakes hands, then carries gpSP's packets as [`crate::link_net::TcpLink`] does between two slots.
//!
//! Written from what RetroArch does on the wire, and never tried against a real one yet.
//! Everything read here is a stranger's: sizes are checked before any room is made, every wait ends.

mod host;
pub use host::host;

use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot_retro::LinkChannel;

use crate::friend_address;
use crate::link_net::Cancel;
use crate::link_packet::MAX_REFUSED;

/// RetroArch's port, for the game over TCP and for the look around over UDP.
pub const PORT: u16 = 55435;

/// The core RetroArch must run, and the link version that core gives in place of its own.
pub const CORE: &str = "gpSP";
pub const CORE_LINK: &str = "gpSP v1.0";

const MAGIC: u32 = u32::from_be_bytes(*b"RANP");
const FULL: u32 = u32::from_be_bytes(*b"FULL");
const BANNED: u32 = u32::from_be_bytes(*b"DENY");
const QUERY: u32 = u32::from_be_bytes(*b"RANQ");
const ANSWER: u32 = u32::from_be_bytes(*b"RANS");

/// The first protocol with pings, which tell a silent host from a gone one, and the last known.
const PROTOCOLS: std::ops::RangeInclusive<u32> = 6..=8;
/// Little endian, a `size_t` and a `long` of eight bytes.
const PLATFORM: u32 = 8 << 15 | 8;

const NAK: u32 = 0x0001;
const DISCONNECT: u32 = 0x0002;
const NICK: u32 = 0x0020;
const INFO: u32 = 0x0022;
const SYNC: u32 = 0x0023;
const PLAY: u32 = 0x0025;
const MODE: u32 = 0x0026;
const MODE_REFUSED: u32 = 0x0027;
const NETPACKET: u32 = 0x0048;
// The client sends up to 95 text bytes, without a nickname or terminator. The host puts one first.
const CHAT: u32 = 0x1000;
const CHAT_MAX: usize = 95;
const PING: u32 = 0x1100;
const PONG: u32 = 0x1101;
const PAUSES: u32 = 0x2000;
const LATENCY: u32 = 0x2001;

const NAME: usize = 32;
const INFO_LEN: usize = 4 + NAME * 2;
/// Frame, client number, 16 devices, 16 share modes, 16 device owners, a nickname. A host whose
/// core has no packets of its own adds its save after them.
const SYNC_LEN: usize = 4 + 4 + 16 * 4 + 16 + 16 * 4 + NAME;
/// Frame, mode, devices, 16 share modes, a nickname.
const MODE_LEN: usize = 4 * 3 + 16 + NAME;
const MODE_YOU: u32 = 1 << 31;
const MODE_PLAYING: u32 = 1 << 30;
const PAUSED: u32 = 1 << 31;

const ANSWER_LEN: usize = 4 * 4 + NAME * 5 + 256 * 2;

/// The largest packet taken off the network. Above gpSP's own, which `link_packet` holds to: one
/// in between is left out, one past this ends the link. With [`INBOX`] and [`OUTBOX`] it bounds
/// what waits, 256 KB in and 4 MB out.
pub const MAX_PACKET: usize = 4096;
const _: () = assert!(crate::link_packet::LONGEST <= MAX_PACKET);
/// The most read and thrown away for a command of no use here.
const MAX_ASIDE: usize = 64 * 1024;
/// Bytes read in a second, several times what a game sends. The rest waits on the network, and
/// the host with it.
const RATE: usize = 512 * 1024;
/// Packets waiting for the game. Past them the network is not read, and the host waits.
const INBOX: usize = 64;
/// Packets waiting for the network, seconds of them. A host that lets them pile up is gone.
const OUTBOX: usize = 1024;

const CONNECT: Duration = Duration::from_secs(3);
const HANDSHAKE: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(1500);
const TICK: Duration = Duration::from_millis(100);
const WRITE: Duration = Duration::from_secs(5);
const PING_EVERY: Duration = Duration::from_secs(3);
const SILENCE: Duration = Duration::from_secs(20);
const BYE: Duration = Duration::from_millis(100);
const MAX_HOSTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaFail {
    /// The console is not on a Wi-Fi network.
    NoWifi,
    /// Nothing answers there, or not a RetroArch host.
    Absent,
    Password,
    /// RetroArch runs another core than gpSP.
    Core,
    /// A gpSP or a RetroArch whose link does not speak as this one.
    Version,
    /// Another game, or none.
    Game,
    /// The game played here could not be read off the card.
    Unread,
    /// Full, banned, or hung up on.
    Refused,
    Cancelled,
}

impl RaFail {
    pub const SHOWN: [RaFail; 8] = [
        RaFail::NoWifi,
        RaFail::Absent,
        RaFail::Password,
        RaFail::Core,
        RaFail::Version,
        RaFail::Game,
        RaFail::Unread,
        RaFail::Refused,
    ];

    pub fn line(self) -> &'static str {
        match self {
            RaFail::NoWifi => "Connect to your Wi-Fi first",
            RaFail::Absent => "No RetroArch at this address",
            RaFail::Password => "RetroArch asks for a password",
            RaFail::Core => "RetroArch is not on gpSP",
            RaFail::Version => "The versions do not match",
            RaFail::Game => "RetroArch has another game",
            RaFail::Unread => "Can't read this file",
            RaFail::Refused => "RetroArch refused the link",
            RaFail::Cancelled => "Cancelled",
        }
    }

    pub fn hint(self) -> Option<&'static str> {
        match self {
            RaFail::Absent => Some("Start a netplay host there"),
            RaFail::Password => Some("Remove it on the computer"),
            RaFail::Core => Some("Install its gpSP core"),
            RaFail::Version => Some("Update RetroArch and gpSP"),
            RaFail::Game => Some("Use the same game file"),
            RaFail::Refused => Some("Only one player can join"),
            RaFail::NoWifi | RaFail::Unread | RaFail::Cancelled => None,
        }
    }
}

/// What this side plays, and who it says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub crc: u32,
    pub nick: String,
}

/// An address of the home network, never one out on the internet.
pub fn is_local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

/// `192.168.1.20`, or `192.168.1.20:55435`. Only an address of the home network.
pub fn parse_address(text: &str) -> Option<SocketAddrV4> {
    let text = text.trim();
    let at = text
        .parse::<SocketAddrV4>()
        .ok()
        .or_else(|| Some(SocketAddrV4::new(text.parse().ok()?, PORT)))?;
    (is_local(*at.ip()) && at.port() != 0).then_some(at)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_be_bytes()).collect()
}

/// A name in its field, cut on a letter, a zero always left at its end.
fn field(name: &str) -> [u8; NAME] {
    let mut end = name.len().min(NAME - 1);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = [0; NAME];
    out[..end].copy_from_slice(&name.as_bytes()[..end]);
    out
}

fn says(field: &[u8], name: &str) -> bool {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    field[..end].eq_ignore_ascii_case(name.as_bytes())
}

/// A host that answered the look around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Host {
    pub at: SocketAddrV4,
    pub crc: u32,
    pub gpsp: bool,
}

/// What a host says of itself, `None` for anything else.
pub fn read_answer(from: Ipv4Addr, bytes: &[u8]) -> Option<Host> {
    if bytes.len() != ANSWER_LEN || word(bytes, 0) != ANSWER {
        return None;
    }
    let port = u16::try_from(word(bytes, 8)).ok().filter(|p| *p != 0)?;
    let core = 16 + NAME * 2;
    Some(Host {
        at: SocketAddrV4::new(from, port),
        crc: word(bytes, 4),
        gpsp: says(&bytes[core..core + NAME], CORE),
    })
}

/// Asks `to` who hosts, and listens for `wait`: at once for the game played here, or else the
/// best of the others. `refused` has said no already, and would hide another with the same game.
pub fn look_around(
    to: SocketAddrV4,
    crc: u32,
    refused: Option<SocketAddrV4>,
    wait: Duration,
    cancel: &Cancel,
) -> Option<Host> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.set_broadcast(true).ok()?;
    socket.set_read_timeout(Some(TICK)).ok()?;
    socket.send_to(&QUERY.to_be_bytes(), to).ok()?;
    let end = Instant::now() + wait;
    let mut best: Option<Host> = None;
    let mut heard: Vec<Ipv4Addr> = Vec::new();
    // One byte more than an answer: a longer one is not cut into a good one.
    let mut bytes = [0; ANSWER_LEN + 1];
    while Instant::now() < end && heard.len() < MAX_HOSTS && !cancel.is_cancelled() {
        let Ok((len, SocketAddr::V4(from))) = socket.recv_from(&mut bytes) else {
            continue;
        };
        if !may_reach(*from.ip()) {
            continue;
        }
        let Some(host) = read_answer(*from.ip(), &bytes[..len]) else {
            continue;
        };
        if !heard.contains(from.ip()) {
            heard.push(*from.ip());
        }
        if Some(host.at) == refused {
            continue;
        }
        if host.gpsp && host.crc == crc {
            return Some(host);
        }
        if best.is_none_or(|b| host.gpsp && !b.gpsp) {
            best = Some(host);
        }
    }
    best
}

/// The home network, or this very machine.
fn may_reach(ip: Ipv4Addr) -> bool {
    is_local(ip) || ip.is_loopback()
}

/// The host at `typed` when the player gave an address. If not, the one at `kept`, then one that
/// answers on the network.
pub fn find(
    typed: Option<SocketAddrV4>,
    kept: Option<SocketAddrV4>,
    me: &Player,
    cancel: &Cancel,
) -> Result<RaLink, RaFail> {
    let everyone = SocketAddrV4::new(Ipv4Addr::BROADCAST, PORT);
    find_by(typed, kept, || look_around(everyone, me.crc, kept, LOOK, cancel), me, cancel)
}

/// [`find`], with `look` for the look around. The computer the player gave comes before whoever
/// answers: anyone on the network can. One that refused only gives way to the same game elsewhere.
pub fn find_by(
    typed: Option<SocketAddrV4>,
    kept: Option<SocketAddrV4>,
    look: impl FnOnce() -> Option<Host>,
    me: &Player,
    cancel: &Cancel,
) -> Result<RaLink, RaFail> {
    if let Some(at) = typed {
        return join(at, me, cancel);
    }
    let refused = match kept.map(|at| join(at, me, cancel)) {
        Some(Ok(link)) => return Ok(link),
        Some(Err(RaFail::Cancelled)) => return Err(RaFail::Cancelled),
        Some(Err(why)) => why,
        None => RaFail::Absent,
    };
    match look() {
        Some(host) if Some(host.at) != kept && (refused == RaFail::Absent || (host.gpsp && host.crc == me.crc)) => {
            join(host.at, me, cancel)
        }
        _ => Err(refused),
    }
}

/// The stream read whole pieces at a time, up to a moment.
struct Wire<'a> {
    stream: &'a TcpStream,
    end: Instant,
    stop: &'a dyn Fn() -> bool,
}

enum Cut {
    /// Hung up with nothing left half said.
    Left,
    Gone,
    Late,
    Stopped,
    /// Not what may be said here.
    Refused,
}

impl Wire<'_> {
    fn fill(&mut self, buf: &mut [u8]) -> Result<(), Cut> {
        let mut got = 0;
        while got < buf.len() {
            if (self.stop)() {
                return Err(Cut::Stopped);
            }
            if Instant::now() >= self.end {
                return Err(Cut::Late);
            }
            match self.stream.read(&mut buf[got..]) {
                Ok(0) if got == 0 => return Err(Cut::Left),
                Ok(0) => return Err(Cut::Gone),
                Err(e) if got == 0 && e.kind() == ErrorKind::ConnectionReset => return Err(Cut::Left),
                Ok(n) => got += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(_) => return Err(Cut::Gone),
            }
        }
        Ok(())
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], Cut> {
        let mut buf = [0; N];
        self.fill(&mut buf)?;
        Ok(buf)
    }

    /// A command and the size it gives, which nothing has checked yet.
    fn command(&mut self) -> Result<(u32, usize), Cut> {
        let head: [u8; 8] = self.take()?;
        Ok((word(&head, 0), word(&head, 4) as usize))
    }

    fn skip(&mut self, mut len: usize) -> Result<(), Cut> {
        if len > MAX_ASIDE {
            return Err(Cut::Refused);
        }
        let mut bin = [0; 4096];
        while len > 0 {
            let part = len.min(bin.len());
            self.fill(&mut bin[..part])?;
            len -= part;
        }
        Ok(())
    }

    /// Reads past a command of no use here. `refused` counts those with no place in a game.
    fn pass_over(&mut self, command: u32, len: usize, refused: &mut u32) -> Result<(), Cut> {
        *refused += u32::from(!aside(command, len));
        if *refused >= MAX_REFUSED {
            return Err(Cut::Refused);
        }
        self.skip(len)
    }
}

impl From<Cut> for RaFail {
    fn from(cut: Cut) -> RaFail {
        match cut {
            Cut::Left | Cut::Gone | Cut::Refused => RaFail::Refused,
            Cut::Late => RaFail::Absent,
            Cut::Stopped => RaFail::Cancelled,
        }
    }
}

/// Reaches the host at `at` and shakes hands with it, up to where the game's packets go through.
pub fn join(at: SocketAddrV4, me: &Player, cancel: &Cancel) -> Result<RaLink, RaFail> {
    if !at.ip().is_loopback() && friend_address::allowed(*at.ip()).is_err() {
        return Err(RaFail::Absent);
    }
    if cancel.is_cancelled() {
        return Err(RaFail::Cancelled);
    }
    let stream = TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(*at.ip()), at.port()), CONNECT)
        .map_err(|_| RaFail::Absent)?;
    tune(&stream)?;
    shake(&stream, me, cancel)?;
    RaLink::carry(stream, false).map_err(|_| RaFail::Refused)
}

fn tune(stream: &TcpStream) -> Result<(), RaFail> {
    stream.set_nodelay(true)
        .and_then(|()| stream.set_read_timeout(Some(TICK)))
        .and_then(|()| stream.set_write_timeout(Some(WRITE)))
        .map_err(|_| RaFail::Refused)
}

fn shake(stream: &TcpStream, me: &Player, cancel: &Cancel) -> Result<(), RaFail> {
    let mut out = stream;
    let mut say = |bytes: &[u8]| out.write_all(bytes).map_err(|_| RaFail::Refused);
    let stop = || cancel.is_cancelled();
    let mut wire = Wire {
        stream,
        end: Instant::now() + HANDSHAKE,
        stop: &stop,
    };

    // The highest protocol goes where a host puts its password's salt, the lowest in its own place.
    // No compression, and no RetroArch version to compare: a host only warns about another one.
    say(&words(&[MAGIC, PLATFORM, 0, *PROTOCOLS.end(), *PROTOCOLS.start(), 0]))?;
    let magic: [u8; 4] = wire.take().map_err(|cut| match cut {
        Cut::Left | Cut::Gone => RaFail::Absent,
        cut => cut.into(),
    })?;
    match word(&magic, 0) {
        MAGIC => {}
        FULL | BANNED => return Err(RaFail::Refused),
        _ => return Err(RaFail::Absent),
    }
    let header: [u8; 20] = wire.take()?;
    if !PROTOCOLS.contains(&word(&header, 12)) {
        return Err(RaFail::Version);
    }
    if word(&header, 8) != 0 {
        return Err(RaFail::Password);
    }

    say(&words(&[NICK, NAME as u32]))?;
    say(&field(&me.nick))?;
    if wire.command()? != (NICK, NAME) {
        return Err(RaFail::Refused);
    }
    wire.skip(NAME)?;

    match wire.command()? {
        (INFO, INFO_LEN) => {}
        // A host with nothing running.
        (INFO, 0) => return Err(RaFail::Game),
        _ => return Err(RaFail::Refused),
    }
    let info: [u8; INFO_LEN] = wire.take()?;
    if !says(&info[4..4 + NAME], CORE) {
        return Err(RaFail::Core);
    }
    if !says(&info[4 + NAME..], CORE_LINK) {
        return Err(RaFail::Version);
    }
    // Zero is a host that could not read its own game: RetroArch lets that through too.
    let theirs = word(&info, 0);
    if theirs != 0 && theirs != me.crc {
        return Err(RaFail::Game);
    }
    say(&words(&[INFO, INFO_LEN as u32, me.crc]))?;
    say(&field(CORE))?;
    say(&field(CORE_LINK))?;

    match wire.command()? {
        (SYNC, SYNC_LEN) => {}
        // A save after it: this RetroArch would play by sharing buttons, not packets.
        (SYNC, len) if len > SYNC_LEN => return Err(RaFail::Version),
        _ => return Err(RaFail::Refused),
    }
    let sync: [u8; SYNC_LEN] = wire.take()?;
    // gpSP is told of one other player, the host: this side can only be the first to join.
    if word(&sync, 4) & !PAUSED != 1 {
        return Err(RaFail::Refused);
    }

    say(&words(&[PLAY, 4, 0]))?;
    let mut refused = 0;
    loop {
        match wire.command()? {
            (MODE, MODE_LEN) => {
                let mode: [u8; MODE_LEN] = wire.take()?;
                if word(&mode, 4) & (MODE_YOU | MODE_PLAYING) == MODE_YOU | MODE_PLAYING {
                    return Ok(());
                }
            }
            (NAK | DISCONNECT | MODE_REFUSED, _) => return Err(RaFail::Refused),
            (PING, 0) => say(&words(&[PONG, 0]))?,
            // It comes before the mode only from a host that does not keep to its own order.
            (NETPACKET, len) if len <= MAX_PACKET => wire.skip(len + 4)?,
            (NETPACKET, _) => return Err(RaFail::Refused),
            (command, len) => wire.pass_over(command, len, &mut refused)?,
        }
    }
}

enum Out {
    Packet(Vec<u8>),
    Pong,
    Bye(Sender<()>),
}

pub struct RaLink {
    outbox: SyncSender<Out>,
    inbox: Receiver<Vec<u8>>,
    stream: TcpStream,
    closed: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    refused: Arc<AtomicBool>,
}

impl RaLink {
    fn carry(stream: TcpStream, hosting: bool) -> std::io::Result<RaLink> {
        let (reader, writer) = (stream.try_clone()?, stream.try_clone()?);
        let (outbox, orders) = sync_channel(OUTBOX);
        let (packets, inbox) = sync_channel(INBOX);
        let closed = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let refused = Arc::new(AtomicBool::new(false));
        let owed = Arc::new(AtomicBool::new(false));

        let (shut, said, owes, pongs) = (closed.clone(), ended.clone(), owed.clone(), outbox.clone());
        let bad = refused.clone();
        std::thread::spawn(move || {
            match listen(&reader, &packets, &pongs, &owes, &shut, hosting) {
                Cut::Left => said.store(true, Ordering::Release),
                Cut::Refused => bad.store(true, Ordering::Release),
                Cut::Gone | Cut::Late | Cut::Stopped => {}
            }
            shut.store(true, Ordering::Release);
            if hosting {
                let _ = reader.shutdown(Shutdown::Both);
            }
        });
        let shut = closed.clone();
        std::thread::spawn(move || {
            let _ = speak(&writer, &orders, &owed, &shut);
            shut.store(true, Ordering::Release);
        });
        Ok(RaLink {
            outbox,
            inbox,
            stream,
            closed,
            ended,
            refused,
        })
    }
}

/// What a host may say during a game that is of no use here: the seats, a pause, a reset, a
/// check, the settings, the chat. Its save, its state and what is unknown are refused, and so is
/// one of these in another size than its own. RetroArch keeps the check, the pause, the stall and
/// the reset out of a packet game: their size is left alone, in case an older one does not.
fn aside(command: u32, len: usize) -> bool {
    match command {
        MODE => len == MODE_LEN,
        MODE_REFUSED | PAUSES => len == 4,
        LATENCY => len == 8,
        CHAT => (NAME + 1..=NAME + CHAT_MAX).contains(&len),
        0x0040 | 0x0043..=0x0046 => true,
        _ => false,
    }
}

/// Reads the other side until it leaves, goes quiet, or says too much that has no place here.
fn listen(
    stream: &TcpStream,
    packets: &SyncSender<Vec<u8>>,
    pongs: &SyncSender<Out>,
    owed: &AtomicBool,
    closed: &AtomicBool,
    hosting: bool,
) -> Cut {
    let stop = || closed.load(Ordering::Acquire);
    let mut wire = Wire {
        stream,
        end: Instant::now(),
        stop: &stop,
    };
    let mut refused = 0;
    let (mut second, mut bytes) = (Instant::now(), 0);
    loop {
        if second.elapsed() >= Duration::from_secs(1) {
            (second, bytes) = (Instant::now(), 0);
        } else if bytes >= RATE {
            std::thread::sleep(TICK);
            continue;
        }
        wire.end = Instant::now() + SILENCE;
        let said = wire.command();
        bytes += said.as_ref().map_or(0, |(_, len)| len.saturating_add(8));
        let read = match said {
            // RetroArch leaves without a word: it hangs up between two commands.
            Ok((NAK | DISCONNECT, len)) if !hosting || len == 0 => return Cut::Left,
            Ok((NETPACKET, len)) if hosting => host::guest_packet(&mut wire, len)
                .and_then(|packet| packets.send(packet).map_err(|_| Cut::Stopped)),
            Ok((0x0024, 0)) if hosting => return Cut::Left,
            Ok((CHAT, len @ 1..=CHAT_MAX)) if hosting => wire.skip(len),
            Ok((PONG, 0)) => Ok(()),
            Ok((NETPACKET, len)) if len > MAX_PACKET => Err(Cut::Refused),
            Ok((NETPACKET, len)) => wire.take::<4>().and_then(|from| {
                let mut packet = vec![0; len];
                wire.fill(&mut packet)?;
                // Of the host only: gpSP knows no third player here. Checked where the core is fed.
                if word(&from, 0) == 0 && len > 0 && packets.send(packet).is_err() {
                    return Err(Cut::Stopped);
                }
                Ok(())
            }),
            Ok((PING, 0)) => {
                // One answer waiting at most, however many are asked for.
                if !owed.swap(true, Ordering::AcqRel) {
                    let _ = pongs.try_send(Out::Pong);
                }
                Ok(())
            }
            Ok(_) if hosting => Err(Cut::Refused),
            Ok((command, len)) => wire.pass_over(command, len, &mut refused),
            Err(cut) => Err(cut),
        };
        if let Err(cut) = read {
            return cut;
        }
    }
}

/// Writes what the game sends, and a ping now and then so that a host gone without a word is
/// told from a quiet one.
fn speak(
    mut stream: &TcpStream,
    orders: &Receiver<Out>,
    owed: &AtomicBool,
    closed: &AtomicBool,
) -> std::io::Result<()> {
    let mut pinged = Instant::now();
    while !closed.load(Ordering::Acquire) {
        match orders.recv_timeout(PING_EVERY.saturating_sub(pinged.elapsed())) {
            Ok(Out::Packet(packet)) => {
                // The size leaves out the number after it: whom it is for, the host.
                let mut bytes = words(&[NETPACKET, packet.len() as u32, 0]);
                bytes.extend_from_slice(&packet);
                stream.write_all(&bytes)?;
            }
            Ok(Out::Pong) => {
                owed.store(false, Ordering::Release);
                stream.write_all(&words(&[PONG, 0]))?;
            }
            Ok(Out::Bye(done)) => {
                stream.write_all(&words(&[DISCONNECT, 0]))?;
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        if pinged.elapsed() >= PING_EVERY {
            pinged = Instant::now();
            stream.write_all(&words(&[PING, 0]))?;
        }
    }
    Ok(())
}

impl LinkChannel for RaLink {
    fn send(&mut self, _flags: i32, buf: &[u8]) {
        if buf.is_empty() || buf.len() > MAX_PACKET {
            return;
        }
        if let Err(TrySendError::Full(_)) = self.outbox.try_send(Out::Packet(buf.to_vec())) {
            self.closed.store(true, Ordering::Release);
        }
    }

    fn try_recv(&mut self) -> Option<Vec<u8>> {
        self.inbox.try_recv().ok()
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    fn send_end(&mut self) {
        let (done, wrote) = channel();
        if self.outbox.try_send(Out::Bye(done)).is_ok() {
            let _ = wrote.recv_timeout(BYE);
        }
    }

    fn peer_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    fn gave_up(&self) -> bool {
        self.refused.load(Ordering::Acquire)
    }
}

impl Drop for RaLink {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
