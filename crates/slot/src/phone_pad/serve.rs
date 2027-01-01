//! The connections of the phone's page: the page, its font, and the buttons. No file of the card
//! is within reach of it. All of it runs beside the game, which never waits for it.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::door::{Door, Knock, Refusal};
use super::seat::GONE_MS;
use super::wire::{self, Head, FRAME, START};

const PAGE: &str = include_str!("page.html");
const MAX_CONNECTIONS: usize = 8;
/// How often a wait looks at whether the option is still on.
const POLL: Duration = Duration::from_millis(100);
const ACCEPT_POLL: Duration = Duration::from_millis(40);
const HEAD_TIME: Duration = Duration::from_secs(2);
/// The page sends twenty times a second, and at each change of ten fingers.
const MAX_PER_SECOND: u32 = 400;

pub(super) struct Shared {
    pub door: Door,
    pub stop: AtomicBool,
    pub locked: AtomicBool,
    pub since: Instant,
    /// The buttons to draw.
    pub layout: &'static str,
    open: AtomicUsize,
    phones: AtomicUsize,
}

impl Shared {
    pub(super) fn new(door: Door, layout: &'static str) -> Shared {
        Shared {
            door,
            stop: AtomicBool::new(false),
            locked: AtomicBool::new(false),
            since: Instant::now(),
            layout,
            open: AtomicUsize::new(0),
            phones: AtomicUsize::new(0),
        }
    }

    pub(super) fn now(&self) -> u32 {
        self.since.elapsed().as_millis() as u32
    }

    fn over(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

pub(super) fn accept(listener: TcpListener, shared: Arc<Shared>) {
    while !shared.over() {
        let Ok((stream, from)) = listener.accept() else {
            std::thread::sleep(ACCEPT_POLL);
            continue;
        };
        if shared.open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.open.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let one = shared.clone();
        let serve = move || {
            let _ = serve(stream, from.ip(), &one);
            one.open.fetch_sub(1, Ordering::SeqCst);
        };
        let started = std::thread::Builder::new().name("slot-phone".into()).stack_size(128 * 1024).spawn(serve);
        if started.is_err() {
            shared.open.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn serve(mut stream: TcpStream, from: IpAddr, shared: &Shared) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(POLL))?;
    stream.set_write_timeout(Some(HEAD_TIME))?;
    let Ok(head) = wire::head(&mut stream, Instant::now() + HEAD_TIME) else {
        return reply(&mut stream, "400 Bad Request", "text/plain", "", b"");
    };
    if !shared.door.page(from, head.host.as_deref()) {
        return reply(&mut stream, "403 Forbidden", "text/plain", "", b"");
    }
    match (head.method.as_str(), head.path.as_str()) {
        ("GET", "/") => {
            let host = head.host.as_deref().unwrap_or_default();
            let only = format!(
                "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; \
                 script-src 'unsafe-inline'; font-src 'self'; img-src data:; connect-src ws://{host}; \
                 base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
                 X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n"
            );
            reply(&mut stream, "200 OK", "text/html; charset=utf-8", &only, PAGE.as_bytes())
        }
        ("GET", "/pixel.ttf") => reply(&mut stream, "200 OK", "font/ttf", "", slot_ui::text::pixel_ttf()),
        ("GET", "/pad") => pad(stream, from, &head, shared),
        _ => reply(&mut stream, "404 Not Found", "text/plain", "", b""),
    }
}

fn reply(stream: &mut TcpStream, status: &str, kind: &str, extra: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{extra}\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.shutdown(Shutdown::Write)
}

fn say(stream: &mut TcpStream, word: &str) -> io::Result<()> {
    let mut frame = vec![0x81, word.len() as u8];
    frame.extend_from_slice(word.as_bytes());
    stream.write_all(&frame)
}

fn pad(mut stream: TcpStream, from: IpAddr, head: &Head, shared: &Shared) -> io::Result<()> {
    let Some(key) = &head.key else {
        return reply(&mut stream, "400 Bad Request", "text/plain", "", b"");
    };
    let knock = Knock {
        from,
        host: head.host.as_deref(),
        origin: head.origin.as_deref(),
        code: head.code.as_deref(),
    };
    // Never 0, which is nobody.
    let who = (shared.phones.fetch_add(1, Ordering::SeqCst) % usize::from(u16::MAX)) as u16 + 1;
    let entered = shared.door.enter(&knock, who, shared.now());
    if entered == Err(Refusal::Foreign) {
        return reply(&mut stream, "403 Forbidden", "text/plain", "", b"");
    }
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    let word = match entered {
        Ok(()) => shared.layout,
        Err(Refusal::Busy) => "busy",
        Err(Refusal::Locked) => {
            shared.locked.store(true, Ordering::SeqCst);
            "locked"
        }
        Err(_) => "wrong",
    };
    let opened = write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    )
    .and_then(|()| say(&mut stream, word));
    if entered.is_ok() {
        if opened.is_ok() {
            play(&mut stream, who, shared);
        }
        shared.door.seat.leave(who);
    }
    let _ = stream.write_all(&[0x88, 0]);
    stream.shutdown(Shutdown::Write)
}

/// Until the phone leaves, says nothing for too long, or says anything but buttons.
fn play(stream: &mut TcpStream, who: u16, shared: &Shared) {
    let mut frame = [0u8; FRAME];
    let mut got = 0;
    let mut heard = Instant::now();
    let (mut second, mut count) = (Instant::now(), 0);
    while !shared.over() && heard.elapsed().as_millis() < u128::from(GONE_MS) {
        match stream.read(&mut frame[got..]) {
            Ok(0) => return,
            Ok(n) => got += n,
            Err(e) if wire::waiting(&e) => continue,
            Err(_) => return,
        }
        let start = got.min(START.len());
        if frame[..start] != START[..start] {
            return;
        }
        if got < FRAME {
            continue;
        }
        got = 0;
        heard = Instant::now();
        if second.elapsed() >= Duration::from_secs(1) {
            (second, count) = (heard, 0);
        }
        count += 1;
        if count > MAX_PER_SECOND || !shared.door.seat.press(who, wire::buttons(&frame), shared.now()) {
            return;
        }
    }
}
