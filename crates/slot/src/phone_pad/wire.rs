//! What a browser sends, read within bounds: the head of a request, then frames of one size.
//! Anything else ends the connection.

use std::io::{self, ErrorKind, Read};
use std::net::TcpStream;
use std::time::Instant;

const MAX_HEAD: usize = 8 * 1024;

/// A masked binary WebSocket frame that carries two bytes: the only one the page sends.
pub(super) const FRAME: usize = 8;
pub(super) const START: [u8; 2] = [0x82, 0x82];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Head {
    pub method: String,
    pub path: String,
    pub code: Option<String>,
    pub host: Option<String>,
    pub origin: Option<String>,
    /// The key of a WebSocket that asks to open.
    pub key: Option<String>,
}

/// The two bytes in the clear.
pub(super) fn buttons(frame: &[u8; FRAME]) -> u16 {
    u16::from_le_bytes([frame[6] ^ frame[2], frame[7] ^ frame[3]])
}

pub(super) fn parse(text: &str) -> Option<Head> {
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if version != "HTTP/1.1" || first.next().is_some() {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let code = query.split('&').find_map(|pair| pair.strip_prefix("code="));
    let mut head = Head {
        method: method.into(),
        path: path.into(),
        code: code.map(Into::into),
        ..Head::default()
    };
    let (mut upgrade, mut key, mut version) = (false, None, false);
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => head.host = Some(value.into()),
            "origin" => head.origin = Some(value.into()),
            "upgrade" => upgrade = value.eq_ignore_ascii_case("websocket"),
            "sec-websocket-key" => key = Some(value.to_string()),
            "sec-websocket-version" => version = value == "13",
            _ => {}
        }
    }
    head.key = key.filter(|_| upgrade && version);
    Some(head)
}

/// Reads a head, whole before `until`. `stream` wakes up by itself now and then.
pub(super) fn head(stream: &mut TcpStream, until: Instant) -> io::Result<Head> {
    let mut got = Vec::new();
    let mut part = [0u8; 1024];
    while !got.ends_with(b"\r\n\r\n") {
        if got.len() > MAX_HEAD || Instant::now() >= until {
            return Err(ErrorKind::InvalidData.into());
        }
        match stream.read(&mut part) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => got.extend_from_slice(&part[..n]),
            Err(e) if waiting(&e) => {}
            Err(e) => return Err(e),
        }
    }
    std::str::from_utf8(&got).ok().and_then(parse).ok_or_else(|| ErrorKind::InvalidData.into())
}

pub(super) fn waiting(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_understood_and_a_broken_head_is_not() {
        let asked = "GET /pad?code=4821 HTTP/1.1\r\nHost: 10.0.0.2\r\nUpgrade: websocket\r\n\
                     Origin: http://10.0.0.2\r\nSec-WebSocket-Key: abc\r\nSec-WebSocket-Version: 13\r\n\r\n";
        let head = parse(asked).unwrap();
        assert_eq!((head.path.as_str(), head.code.as_deref()), ("/pad", Some("4821")));
        assert_eq!((head.host.as_deref(), head.key.as_deref()), (Some("10.0.0.2"), Some("abc")));
        assert_eq!(parse(&asked.replace("13", "8")).unwrap().key, None);
        assert_eq!(parse(&asked.replace("Upgrade", "X")).unwrap().key, None);
        for broken in ["", "GET", "GET / HTTP/1.0\r\n\r\n", "GET / HTTP/1.1 x\r\n\r\n", "GET / HTTP/1.1\r\nno colon\r\n\r\n"] {
            assert_eq!(parse(broken), None, "{broken:?}");
        }
    }

    #[test]
    fn a_frame_is_unmasked() {
        assert_eq!(buttons(&[0x82, 0x82, 1, 2, 3, 4, 1 ^ 0x34, 2 ^ 0x12]), 0x1234);
    }
}
