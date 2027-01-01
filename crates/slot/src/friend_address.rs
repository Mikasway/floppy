//! Whether the console may reach out to the address a player wrote for a friend who is not at
//! home. Only private addresses: those of a home network, and the range private networks such as
//! Tailscale give out. The address itself is never logged, only why it was refused.

use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4, SocketAddrV6};
use std::path::Path;

use crate::ra_link::{is_local, PORT};

/// One line, `100.64.1.20` or `100.64.1.20:55435`, written by the player and never by slot.
pub const FILE: &str = "Config/retroarch-guest.txt";

/// `255.255.255.255:65535`.
const LONGEST: usize = 21;
/// The most read off the card, to tell a long line from a short one.
const READ: u64 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    TooLong,
    Malformed,
    Port,
    Ipv6,
    /// Out on the internet.
    Public,
    /// This very machine, everyone, a group, or no one.
    Reserved,
}

impl Refused {
    pub const ALL: [Refused; 6] = [
        Refused::TooLong,
        Refused::Malformed,
        Refused::Port,
        Refused::Ipv6,
        Refused::Public,
        Refused::Reserved,
    ];

    pub fn line(self) -> &'static str {
        match self {
            Refused::TooLong => "retroarch-guest.txt: one short line",
            Refused::Malformed => "retroarch-guest.txt: not an address",
            Refused::Port => "retroarch-guest.txt: wrong port",
            Refused::Ipv6 => "retroarch-guest.txt: IPv4 only",
            Refused::Public => "retroarch-guest.txt: not private",
            Refused::Reserved => "retroarch-guest.txt: reserved",
        }
    }
}

/// 100.64.0.0/10.
fn is_shared(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && b & 0xC0 == 64
}

pub fn allowed(ip: Ipv4Addr) -> Result<(), Refused> {
    if is_local(ip) || is_shared(ip) {
        return Ok(());
    }
    let [first, ..] = ip.octets();
    // 0.0.0.0/8, 127.0.0.0/8, then groups and everything above them, 255.255.255.255 included.
    Err(if first == 0 || first == 127 || first >= 224 { Refused::Reserved } else { Refused::Public })
}

pub fn parse(text: &str) -> Result<SocketAddrV4, Refused> {
    let line = text.trim_start_matches('\u{feff}').trim();
    if line.contains(['\n', '\r']) {
        return Err(Refused::TooLong);
    }
    if line.parse::<Ipv6Addr>().is_ok() || line.parse::<SocketAddrV6>().is_ok() {
        return Err(Refused::Ipv6);
    }
    if line.len() > LONGEST {
        return Err(Refused::TooLong);
    }
    let (ip, port) = line.split_once(':').map_or((line, None), |(ip, port)| (ip, Some(port)));
    let ip = ip.parse().map_err(|_| Refused::Malformed)?;
    allowed(ip)?;
    let port = match port {
        None => PORT,
        Some(_) => line.parse::<SocketAddrV4>().ok().map(|at| at.port()).filter(|p| *p != 0).ok_or(Refused::Port)?,
    };
    Ok(SocketAddrV4::new(ip, port))
}

/// What the card says, `None` with no file or an empty one.
pub fn read(root: &Path) -> Option<Result<SocketAddrV4, Refused>> {
    let mut bytes = Vec::new();
    let got = std::fs::File::open(root.join(FILE)).and_then(|f| f.take(READ).read_to_end(&mut bytes));
    match got {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => Some(Err(Refused::Malformed)),
        Ok(n) if n as u64 == READ => Some(Err(Refused::TooLong)),
        Ok(_) => match std::str::from_utf8(&bytes) {
            Ok(text) if text.trim_start_matches('\u{feff}').trim().is_empty() => None,
            Ok(text) => Some(parse(text)),
            Err(_) => Some(Err(Refused::Malformed)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_address_is_taken_with_its_port_or_the_usual_one() {
        for (text, at) in [
            ("100.64.0.1", "100.64.0.1:55435"),
            ("100.127.255.254:6000", "100.127.255.254:6000"),
            ("\u{feff} 100.101.102.103 \r\n", "100.101.102.103:55435"),
            ("192.168.1.20", "192.168.1.20:55435"),
            ("10.0.0.4:65535", "10.0.0.4:65535"),
            ("172.31.3.4", "172.31.3.4:55435"),
            ("169.254.3.4", "169.254.3.4:55435"),
        ] {
            assert_eq!(parse(text).map(|a| a.to_string()).as_deref(), Ok(at), "{text:?}");
        }
    }

    #[test]
    fn every_other_address_is_refused_for_what_it_is() {
        use Refused::*;
        for (text, why) in [
            ("8.8.8.8", Public),
            ("100.63.255.255", Public),
            ("100.128.0.0", Public),
            ("172.32.0.1", Public),
            ("8.8.8.8:0", Public),
            ("127.0.0.1", Reserved),
            ("127.8.0.1:55435", Reserved),
            ("0.0.0.0", Reserved),
            ("255.255.255.255", Reserved),
            ("224.0.0.251", Reserved),
            ("239.1.1.1", Reserved),
            ("240.0.0.1", Reserved),
            ("::1", Ipv6),
            ("fd7a:115c:a1e0::1", Ipv6),
            ("[fd7a:115c:a1e0::1]:55435", Ipv6),
            ("::ffff:100.64.0.1", Ipv6),
            ("100.64.0.1:0", Port),
            ("100.64.0.1:65536", Port),
            ("100.64.0.1:", Port),
            ("100.64.0.1:+80", Port),
            ("100.64.0.1:80:80", Port),
            ("", Malformed),
            ("100.64.1", Malformed),
            ("100.64.0.01", Malformed),
            ("0x64.64.0.1", Malformed),
            ("1680998401", Malformed),
            ("friend.example", Malformed),
            ("100.64.0.1/10", Malformed),
            ("100.64.0.1 55435", Malformed),
            ("a.very.long.name.example", TooLong),
            ("100.64.0.1\n100.64.0.2", TooLong),
            ("100.64.0.1\r100.64.0.2", TooLong),
        ] {
            assert_eq!(parse(text), Err(why), "{text:?}");
        }
    }

    #[test]
    fn the_file_is_read_without_trusting_its_size() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), None);
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        let says = |bytes: &[u8]| {
            std::fs::write(d.path().join(FILE), bytes).unwrap();
            read(d.path())
        };
        assert_eq!(says(b" \r\n"), None);
        assert_eq!(says(b"100.64.0.1\n"), Some(Ok("100.64.0.1:55435".parse().unwrap())));
        assert_eq!(says(b"100.64.0.1\xff"), Some(Err(Refused::Malformed)));
        // Cut where it is read, the start alone would be a good address.
        let long = [b"100.64.0.1".to_vec(), vec![b' '; 500], b"8.8.8.8".to_vec()].concat();
        assert_eq!(says(&long), Some(Err(Refused::TooLong)));
    }
}
