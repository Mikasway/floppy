//! Sync between the consoles of one player: saves, Favorites, Finished marks, notes,
//! statuses, hidden games, play time, and word of a newer Floppy.
//!
//! Consoles are linked once with a 4-digit code (one shows it, the other types it); they then
//! share a secret, find each other on the same Wi-Fi and sync by themselves: every few minutes,
//! after a game is left, or when asked. Nothing is synced while a game runs, and a save is
//! never deleted by a sync: one replaced is kept in Backups/sync.
//!
//! Everything runs on one thread of its own ([`Syncer::spawn`]); the shelf sends [`SyncCmd`]s and
//! reads [`SyncEvent`]s each frame.

mod choice_merge;
mod choices;
pub mod clash;
pub mod conf;
pub mod files;
pub mod proto;
pub mod session;
pub mod whole;

pub use choices::forget_hidden;
use conf::{Peer, SyncConf};
use proto::{MAGIC, PORT};
use session::{Failure, Outcome};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// How long a code stays good.
pub const LINK_WINDOW: Duration = Duration::from_secs(180);
/// Wrong codes before the window closes (a code is only 4 digits).
const LINK_TRIES: u32 = 5;
/// How long a console typing a code waits for the one showing it.
const JOIN_WAIT: Duration = Duration::from_secs(6);
const HELLO_EVERY: Duration = Duration::from_secs(15);
/// A console not heard for this long is no longer around.
const GONE_AFTER: Duration = Duration::from_secs(60);
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(2 * 60);
/// After a game, or a console saying something changed: soon, not at once.
const SOON: Duration = Duration::from_secs(4);
const TICK: Duration = Duration::from_millis(200);

pub enum SyncCmd {
    /// Show a code for another console to type.
    Link,
    /// Join the console showing this code.
    Join(String),
    /// Sync with every console of the group around, now.
    Now,
    /// Leave the group.
    Unlink,
    /// A game started (true) or ended (false): sync after it ends.
    Playing(bool),
    Name(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncEvent {
    /// The code to show, or None when the window closed.
    Code(Option<String>),
    /// Linked with another console.
    Linked,
    /// The code was refused.
    BadCode,
    /// Nobody answered: no console showing a code, or none of the group around.
    NotFound,
    Running,
    Done {
        outcome: Outcome,
        asked: bool,
    },
    Failed {
        asked: bool,
    },
    /// Favorites, Finished or statuses changed here in a sync that did not go to its end,
    /// whichever console called: the shelf rereads them.
    Lists,
    /// The consoles of the group, as now known.
    Peers(Vec<Peer>),
    /// A console of the group runs this newer Floppy.
    Newer(String),
}

pub struct Syncer {
    cmds: Sender<SyncCmd>,
    events: Receiver<SyncEvent>,
}

impl Syncer {
    pub fn spawn(root: PathBuf, name: String, version: String) -> Option<Syncer> {
        let (cmds, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("slot-sync".into())
            .spawn(move || Service::new(root, name, version, inbox, outbox).run());
        match spawned {
            Ok(_) => Some(Syncer { cmds, events }),
            Err(e) => {
                eprintln!("slot: sync: thread failed to start: {e}");
                None
            }
        }
    }

    pub fn ask(&self, cmd: SyncCmd) {
        let _ = self.cmds.send(cmd);
    }

    pub fn take(&self) -> Option<SyncEvent> {
        self.events.try_recv().ok()
    }
}

struct Seen {
    addr: SocketAddr,
    at: Instant,
    gen: u64,
}

struct Linking {
    code: String,
    until: Instant,
    misses: u32,
    /// The group was made for this link: dropped again if nobody joins.
    fresh: bool,
}

struct Joining {
    code: String,
    nonce: [u8; 16],
    until: Instant,
    next_ask: Instant,
}

struct Service {
    root: PathBuf,
    name: String,
    version: String,
    inbox: Receiver<SyncCmd>,
    out: Sender<SyncEvent>,
    conf: SyncConf,
    udp: Option<UdpSocket>,
    tcp: Option<TcpListener>,
    bind_at: Instant,
    linking: Option<Linking>,
    joining: Option<Joining>,
    playing: bool,
    seen: HashMap<String, Seen>,
    due: HashMap<String, Instant>,
    gen: u64,
    hello_at: Instant,
    told_newer: Option<String>,
    /// A sync the player asked for: the first one done or failed says so.
    asked: Option<Instant>,
}

impl Service {
    fn new(
        root: PathBuf,
        name: String,
        version: String,
        inbox: Receiver<SyncCmd>,
        out: Sender<SyncEvent>,
    ) -> Service {
        let conf = SyncConf::load(&root);
        let now = Instant::now();
        Service {
            root,
            name,
            version,
            inbox,
            out,
            conf,
            udp: None,
            tcp: None,
            bind_at: now,
            linking: None,
            joining: None,
            playing: false,
            seen: HashMap::new(),
            due: HashMap::new(),
            gen: 0,
            hello_at: now,
            told_newer: None,
            asked: None,
        }
    }

    fn tell(&self, e: SyncEvent) {
        let _ = self.out.send(e);
    }

    fn save(&self) {
        if let Err(e) = self.conf.save(&self.root) {
            eprintln!("slot: sync: {e}");
        }
        self.tell(SyncEvent::Peers(self.conf.peers.clone()));
    }

    fn run(mut self) {
        self.tell(SyncEvent::Peers(self.conf.peers.clone()));
        loop {
            loop {
                match self.inbox.try_recv() {
                    Ok(cmd) => self.command(cmd),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            self.bind();
            self.listen();
            self.accept();
            self.tick();
            std::thread::sleep(TICK);
        }
    }

    fn command(&mut self, cmd: SyncCmd) {
        let now = Instant::now();
        match cmd {
            SyncCmd::Link => {
                let fresh = self.conf.group.is_none();
                if fresh {
                    self.conf.group = Some(proto::random::<32>());
                }
                let code = proto::new_code();
                self.tell(SyncEvent::Code(Some(code.clone())));
                self.linking = Some(Linking {
                    code,
                    until: now + LINK_WINDOW,
                    misses: 0,
                    fresh,
                });
            }
            SyncCmd::Join(code) => {
                self.joining = Some(Joining {
                    code,
                    nonce: proto::random::<16>(),
                    until: now + JOIN_WAIT,
                    next_ask: now,
                });
            }
            SyncCmd::Now => {
                self.asked = Some(now);
                self.hello_at = now;
                for at in self.due.values_mut() {
                    *at = now;
                }
            }
            SyncCmd::Unlink => {
                self.close_link();
                self.conf.leave(&self.root);
                self.seen.clear();
                self.due.clear();
                self.save();
            }
            SyncCmd::Playing(on) => {
                self.playing = on;
                if !on {
                    // A game may have saved: everyone around hears so, and syncs soon.
                    self.gen += 1;
                    self.hello_at = now;
                    for at in self.due.values_mut() {
                        *at = (*at).min(now + SOON);
                    }
                }
            }
            SyncCmd::Name(name) => self.name = name,
        }
    }

    fn close_link(&mut self) {
        if let Some(l) = self.linking.take() {
            if l.fresh && self.conf.peers.is_empty() {
                self.conf.group = None;
            }
            self.tell(SyncEvent::Code(None));
        }
    }

    fn bind(&mut self) {
        let now = Instant::now();
        if (self.udp.is_some() && self.tcp.is_some()) || now < self.bind_at {
            return;
        }
        self.bind_at = now + Duration::from_secs(10);
        if self.udp.is_none() {
            self.udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))
                .and_then(|s| {
                    s.set_broadcast(true)?;
                    s.set_nonblocking(true)?;
                    Ok(s)
                })
                .map_err(|e| eprintln!("slot: sync: udp {PORT}: {e}"))
                .ok();
        }
        if self.tcp.is_none() {
            self.tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
                .and_then(|s| {
                    s.set_nonblocking(true)?;
                    Ok(s)
                })
                .map_err(|e| eprintln!("slot: sync: tcp {PORT}: {e}"))
                .ok();
        }
    }

    fn broadcast(&self, line: &str) {
        if let Some(udp) = &self.udp {
            let _ = udp.send_to(line.as_bytes(), (Ipv4Addr::BROADCAST, PORT));
        }
    }

    fn reply(&self, to: SocketAddr, line: &str) {
        if let Some(udp) = &self.udp {
            let _ = udp.send_to(line.as_bytes(), to);
        }
    }

    fn listen(&mut self) {
        let mut buf = [0u8; 1024];
        loop {
            let Some(udp) = &self.udp else { return };
            let (n, from) = match udp.recv_from(&mut buf) {
                Ok(got) => got,
                Err(_) => return,
            };
            let Ok(line) = std::str::from_utf8(&buf[..n]) else {
                continue;
            };
            let line = line.to_string();
            self.heard(&line, from);
        }
    }

    fn heard(&mut self, line: &str, from: SocketAddr) {
        let now = Instant::now();
        if let Some(h) = proto::parse_hello(line) {
            let Some(group) = self.conf.group else { return };
            if h.id == self.conf.id || h.tag != proto::tag(&group) {
                return;
            }
            let known = self
                .conf
                .peers
                .iter()
                .find(|p| p.id == h.id)
                .map(|p| p.name.clone());
            if known.as_deref() != Some(h.name.as_str()) {
                self.conf.meet(&h.id, &h.name);
                self.save();
            }
            let fresh = !self.seen.contains_key(&h.id);
            let moved = self.seen.get(&h.id).is_some_and(|s| s.gen != h.gen);
            self.seen.insert(
                h.id.clone(),
                Seen {
                    addr: SocketAddr::new(from.ip(), PORT),
                    at: now,
                    gen: h.gen,
                },
            );
            let due = self.due.entry(h.id.clone()).or_insert(now + SOON);
            if moved || (fresh && self.asked.is_some()) {
                *due = (*due).min(now + SOON);
            }
            if crate::update::newer(&h.version, &self.version)
                && self.told_newer.as_deref() != Some(h.version.as_str())
            {
                self.told_newer = Some(h.version.clone());
                self.tell(SyncEvent::Newer(h.version));
            }
            return;
        }
        if let Some(ask) = proto::parse_pair(line) {
            let Some(l) = &mut self.linking else { return };
            let Some(group) = self.conf.group else { return };
            if !proto::pair_ok(&l.code, &ask) {
                l.misses += 1;
                let out = l.misses >= LINK_TRIES;
                self.reply(from, &proto::nope(&self.conf.id));
                if out {
                    self.close_link();
                }
                return;
            }
            let code = l.code.clone();
            let nonce = proto::random::<16>();
            let welcome = proto::welcome(&code, &ask, &self.conf.id, &nonce, &group, &self.name);
            // Said twice: one lost datagram should not cost the link.
            self.reply(from, &welcome);
            self.reply(from, &welcome);
            // Its name comes with its first hello.
            self.conf.meet(&ask.id, "");
            self.save();
            self.linking = None;
            self.tell(SyncEvent::Code(None));
            self.tell(SyncEvent::Linked);
            self.due.insert(ask.id, now + SOON);
            self.gen += 1;
            self.hello_at = now;
            return;
        }
        if line.starts_with(&format!("{MAGIC} WELCOME ")) {
            let Some(j) = &self.joining else { return };
            let Some((id, group, name)) = proto::open_welcome(&j.code, &j.nonce, line) else {
                return;
            };
            self.joining = None;
            if self.conf.group != Some(group) {
                self.conf.leave(&self.root);
                self.conf.group = Some(group);
            }
            self.conf.meet(&id, &name);
            self.save();
            self.tell(SyncEvent::Linked);
            self.seen.insert(
                id.clone(),
                Seen {
                    addr: SocketAddr::new(from.ip(), PORT),
                    at: now,
                    gen: 0,
                },
            );
            self.due.insert(id, now + Duration::from_secs(1));
            self.hello_at = now;
            return;
        }
        if proto::is_nope(line) && self.joining.is_some() {
            self.joining = None;
            self.tell(SyncEvent::BadCode);
        }
    }

    fn accept(&mut self) {
        let Some(tcp) = &self.tcp else { return };
        let Ok((stream, _)) = tcp.accept() else {
            return;
        };
        let _ = stream.set_nonblocking(false);
        let conf = self.conf.clone();
        let mut outcome = Outcome::default();
        match session::answer_into(stream, &self.root, &conf, self.playing, &mut outcome) {
            Ok(()) => self.synced(outcome, false),
            Err(Failure::Busy) => {}
            Err(e) => {
                eprintln!("slot: sync: answering: {e:?}");
                if outcome.lists {
                    self.tell(SyncEvent::Lists);
                }
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.linking.as_ref().is_some_and(|l| now >= l.until) {
            self.close_link();
        }
        if let Some(j) = &mut self.joining {
            if now >= j.until {
                self.joining = None;
                self.tell(SyncEvent::NotFound);
            } else if now >= j.next_ask {
                j.next_ask = now + Duration::from_secs(1);
                let line = proto::pair(&j.code, &self.conf.id, &j.nonce);
                self.broadcast(&line);
            }
        }
        let Some(group) = self.conf.group else {
            return;
        };
        if now >= self.hello_at {
            self.hello_at = now + HELLO_EVERY;
            let line = proto::hello(&group, &self.conf.id, self.gen, &self.version, &self.name);
            self.broadcast(&line);
        }
        self.seen
            .retain(|_, s| now.duration_since(s.at) < GONE_AFTER);
        if self.playing {
            return;
        }
        let asked = self.asked.is_some();
        let ready: Vec<(String, SocketAddr)> = self
            .seen
            .iter()
            .filter(|(id, _)| self.due.get(*id).is_some_and(|at| now >= *at))
            // Two consoles calling each other at once would wait on each other: the smaller
            // id calls, unless the player asked.
            .filter(|(id, _)| asked || self.conf.id < **id)
            .map(|(id, s)| (id.clone(), s.addr))
            .collect();
        for (id, addr) in ready {
            self.tell(SyncEvent::Running);
            let mut outcome = Outcome::default();
            let result = TcpStream::connect_timeout(&addr, Duration::from_secs(4))
                .map_err(Failure::Io)
                .and_then(|s| session::call_into(s, &self.root, &self.conf, &id, &mut outcome));
            match result {
                Ok(()) => {
                    self.due.insert(id, now + SYNC_EVERY);
                    self.synced(outcome, asked);
                }
                Err(e) => {
                    eprintln!("slot: sync: calling {id}: {e:?}");
                    self.due.insert(id, now + RETRY_AFTER);
                    if outcome.lists {
                        self.tell(SyncEvent::Lists);
                    }
                    if self.asked.take().is_some() {
                        self.tell(SyncEvent::Failed { asked: true });
                    }
                }
            }
        }
        if let Some(at) = self.asked {
            // Asked, and nobody of the group around after a few hellos.
            if now.duration_since(at) > Duration::from_secs(5) && self.seen.is_empty() {
                self.asked = None;
                self.tell(SyncEvent::NotFound);
            }
        }
    }

    fn synced(&mut self, outcome: Outcome, asked: bool) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let peer = self.conf.meet(&outcome.peer, "");
        peer.last_sync = secs;
        self.save();
        let asked = asked && self.asked.take().is_some();
        self.tell(SyncEvent::Done { outcome, asked });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAVORITES: &str = "Config/favorites.txt";
    const SAVE: &str = "Saves/GB/Tetris.sav";

    /// `aaaa0001`, with a list and a save, calls this console, that cannot take the save when
    /// `refused`. What the service then holds, and what it told.
    fn called(refused: bool) -> (tempfile::TempDir, Service, Vec<SyncEvent>) {
        let group = Some(proto::random::<32>());
        let conf = move |id: &str| SyncConf {
            id: id.to_string(),
            group,
            peers: Vec::new(),
        };
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        files::put(a.path(), FAVORITES, b"gb/Tetris\n", 1).unwrap();
        files::put(a.path(), SAVE, b"mine", 1).unwrap();
        if refused {
            std::fs::create_dir_all(b.path().join(SAVE)).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        listener.set_nonblocking(true).unwrap();
        let (_cmds, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let root = b.path().to_path_buf();
        let mut service = Service::new(root, String::new(), String::new(), inbox, outbox);
        service.conf = conf("bbbb0002");
        service.conf.meet("aaaa0001", "Salon").last_sync = 42;
        service.tcp = Some(listener);
        let caller =
            std::thread::spawn(move || session::call(to, a.path(), &conf("aaaa0001"), "bbbb0002"));
        while !caller.is_finished() {
            service.accept();
        }
        assert_eq!(caller.join().unwrap().is_err(), refused);
        (b, service, events.try_iter().collect())
    }

    /// This console, with a save, calls `bbbb0002`, that cannot take it when `refused`. The list is
    /// there when `list_there`, here otherwise. What the service then holds, and what it told.
    fn calling(list_there: bool, refused: bool) -> (tempfile::TempDir, Service, Vec<SyncEvent>) {
        let group = Some(proto::random::<32>());
        let conf = move |id: &str| SyncConf {
            id: id.to_string(),
            group,
            peers: Vec::new(),
        };
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let listed = if list_there { b.path() } else { a.path() };
        files::put(listed, FAVORITES, b"gb/Tetris\n", 1).unwrap();
        files::put(a.path(), SAVE, b"mine", 1).unwrap();
        if refused {
            std::fs::create_dir_all(b.path().join(SAVE)).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let other = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            session::answer(stream, b.path(), &conf("bbbb0002"), false)
        });
        let (_cmds, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let root = a.path().to_path_buf();
        let mut service = Service::new(root, String::new(), String::new(), inbox, outbox);
        service.conf = conf("aaaa0001");
        service.conf.meet("bbbb0002", "Salon").last_sync = 42;
        let (at, id) = (Instant::now(), "bbbb0002".to_string());
        service.seen.insert(id.clone(), Seen { addr, at, gen: 0 });
        service.due.insert(id, at);
        service.tick();
        assert_eq!(other.join().unwrap().is_err(), refused);
        (a, service, events.try_iter().collect())
    }

    fn done(told: &[SyncEvent]) -> bool {
        told.iter().any(|e| matches!(e, SyncEvent::Done { .. }))
    }

    #[test]
    fn a_sync_given_up_there_is_not_said_done_here() {
        let (card, service, told) = called(true);
        assert!(card.path().join(FAVORITES).is_file());
        assert_eq!(service.conf.peers[0].last_sync, 42);
        assert!(!done(&told), "{told:?}");
        assert!(told.contains(&SyncEvent::Lists), "the shelf is not told");
    }

    #[test]
    fn a_sync_gone_to_its_end_is_said_done_here() {
        let (_card, service, told) = called(false);
        assert!(service.conf.peers[0].last_sync > 42);
        assert!(done(&told), "{told:?}");
        assert!(!told.contains(&SyncEvent::Lists), "told twice");
    }

    #[test]
    fn a_call_stopped_after_a_list_came_has_the_shelf_reread_it() {
        let (card, service, told) = calling(true, true);
        assert!(card.path().join(FAVORITES).is_file());
        assert_eq!(service.conf.peers[0].last_sync, 42);
        assert!(!done(&told), "{told:?}");
        assert!(told.contains(&SyncEvent::Lists), "the shelf is not told");
    }

    #[test]
    fn a_call_stopped_with_no_list_changed_here_rereads_nothing() {
        let (_card, service, told) = calling(false, true);
        assert_eq!(service.conf.peers[0].last_sync, 42);
        assert!(!done(&told), "{told:?}");
        assert!(!told.contains(&SyncEvent::Lists), "reread for nothing");
    }

    #[test]
    fn a_call_gone_to_its_end_is_said_done_once() {
        let (_card, service, told) = calling(true, false);
        assert!(service.conf.peers[0].last_sync > 42);
        assert!(done(&told), "{told:?}");
        assert!(!told.contains(&SyncEvent::Lists), "told twice");
    }
}
