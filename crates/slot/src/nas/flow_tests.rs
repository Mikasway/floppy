//! Whole copies against a stand-in NAS on this computer.
use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::AtomicUsize;

#[derive(Clone, Copy)]
enum Act {
    Take,
    /// Takes the whole body, then answers this late.
    Late(Duration),
    /// Takes the body, then answers this.
    Say(&'static str),
    /// Never answers.
    Mute,
}

struct Nas {
    root: tempfile::TempDir,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Nas {
    fn new(act: impl Fn(&str) -> Act + Send + Sync + 'static) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://10.9.8.{}/dav", NEXT.fetch_add(1, Ordering::Relaxed));
        lock(&dav::STAND_IN).insert(
            address.clone(),
            format!("http://{}/dav", listener.local_addr().unwrap()),
        );
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (seen, act) = (asked.clone(), Arc::new(act));
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let (seen, act) = (seen.clone(), act.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(socket.unwrap());
                    let (mut head, mut length) = (String::new(), 0);
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        if line == "\r\n" {
                            break;
                        }
                        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = n.trim().parse().unwrap();
                        }
                        head.push_str(&line);
                    }
                    let first = head.lines().next().unwrap_or_default().to_owned();
                    lock(&seen).push(head);
                    let act = act(&first);
                    if io::copy(&mut (&mut reader).take(length), &mut io::sink()).ok() != Some(length) {
                        return;
                    }
                    let mut reply = "201 Created";
                    match act {
                        Act::Take => {}
                        Act::Say(words) => reply = words,
                        Act::Late(wait) => std::thread::sleep(wait),
                        Act::Mute => return std::thread::sleep(Duration::from_secs(60)),
                    }
                    let _ = write!(
                        reader.get_mut(),
                        "HTTP/1.1 {reply}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                });
            }
        });
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("Config")).unwrap();
        fs::create_dir_all(root.path().join("Saves/GB")).unwrap();
        let settings = Settings {
            address,
            username: String::new(),
            password: String::new(),
        };
        save_settings(&root.path().join("Config"), &settings).unwrap();
        Self { root, asked }
    }

    fn save(&self, name: &str, bytes: &[u8]) {
        fs::write(self.root.path().join("Saves/GB").join(name), bytes).unwrap();
    }

    fn run(&self) {
        run(self.root.path(), false, &AtomicBool::new(false));
    }

    /// One automatic copy, stopped once the NAS has been sent `words`. How long it took to stop.
    fn run_stopped_at(&self, words: &str) -> Duration {
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let copy = scope.spawn(|| run(self.root.path(), false, &stop));
            let began = Instant::now();
            while self.sent(words) == 0 {
                assert!(began.elapsed() < Duration::from_secs(10), "never sent {words}");
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.store(true, Ordering::Relaxed);
            let stopped = Instant::now();
            copy.join().unwrap();
            stopped.elapsed()
        })
    }

    /// How many requests hold `words`.
    fn sent(&self, words: &str) -> usize {
        lock(&self.asked).iter().filter(|head| head.contains(words)).count()
    }

    /// The book as it is once the wait before the next try is over.
    fn wait_out(&self) {
        let dir = self.root.path().join("Config");
        let mut left = load(&dir, BOOK, MAX_BOOK).unwrap();
        if left["retry"].is_u64() {
            left["retry"] = 1.into();
            write(&dir, BOOK, &left).unwrap();
        }
    }

    fn said(&self) -> Value {
        status(self.root.path()).json()
    }
}

fn today() -> String {
    day(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs())
}

#[test]
fn a_copy_stopped_by_a_game_goes_on_the_same_day_without_sending_twice() {
    let hold = Arc::new(AtomicBool::new(true));
    let held = hold.clone();
    let puts = AtomicUsize::new(0);
    // The second file never gets its answer the first time.
    let nas = Nas::new(move |line| {
        let second = line.starts_with("PUT") && puts.fetch_add(1, Ordering::Relaxed) == 1;
        if second && held.load(Ordering::Relaxed) { Act::Mute } else { Act::Take }
    });
    nas.save("a.sav", b"first");
    nas.save("b.sav", b"second");
    let second = format!("/.{}.part", sha(b"Saves/GB/b.sav"));
    let took = nas.run_stopped_at(&second);
    assert!(took < Duration::from_millis(700), "{took:?} to stop");
    let said = nas.said();
    assert_eq!(said["error"], Value::Null, "a pause is not a fault");
    assert_eq!(said["paused"], true);
    assert_eq!(said["lastGood"], "");
    hold.store(false, Ordering::Relaxed);
    nas.run();
    let said = nas.said();
    assert_eq!((&said["error"], &said["paused"]), (&Value::Null, &false.into()));
    assert_eq!(said["lastGood"], today());
    let first = format!("PUT /dav/Floppy/{}/", today());
    assert_eq!(nas.sent(&first), 3, "a once, b twice");
    assert_eq!(nas.sent("GB/a.sav"), 1, "a is not sent again");
}

/// Apache sends a folder it already has, asked for without its last slash, to the same with it.
#[test]
fn a_second_copy_reaches_a_nas_that_redirects_known_folders() {
    let known = Mutex::new(BTreeSet::new());
    let nas = Nas::new(move |line| {
        let Some(path) = line
            .strip_prefix("MKCOL ")
            .and_then(|l| l.split(' ').next())
        else {
            return Act::Take;
        };
        if lock(&known).insert(path.trim_end_matches('/').to_owned()) {
            Act::Take
        } else if path.ends_with('/') {
            Act::Say("405 Method Not Allowed")
        } else {
            Act::Say("301 Moved Permanently")
        }
    });
    nas.save("a.sav", b"first");
    nas.run();
    assert_eq!(nas.said()["lastGood"], today());
    nas.save("a.sav", b"second");
    run(nas.root.path(), true, &AtomicBool::new(false));
    assert_eq!(nas.said()["error"], Value::Null);
    assert_eq!(nas.sent("PUT "), 2);
}

#[test]
fn the_shelf_goes_on_with_a_copy_a_game_stopped() {
    let hold = Arc::new(AtomicBool::new(true));
    let held = hold.clone();
    let nas = Nas::new(move |line| {
        let wait = line.starts_with("PUT") && held.load(Ordering::Relaxed);
        if wait { Act::Mute } else { Act::Take }
    });
    nas.save("a.sav", b"first");
    let root = Some(nas.root.path());
    let mut copies = Scheduler::default();
    let mut tick_until = |on: bool, done: &dyn Fn(&Status) -> bool| {
        let began = Instant::now();
        loop {
            let ticked = Instant::now();
            copies.tick(root, on);
            assert!(ticked.elapsed() < Duration::from_millis(300), "a frame waited");
            if done(&copies.status) {
                return;
            }
            assert!(began.elapsed() < Duration::from_secs(10), "{}", copies.status.json());
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    tick_until(true, &|_| nas.sent("PUT ") == 1);
    assert_eq!(nas.said()["error"], Value::Null, "under way is not interrupted");
    tick_until(false, &|status| status.paused);
    hold.store(false, Ordering::Relaxed);
    tick_until(true, &|status| status.last_good == today());
    assert_eq!(nas.sent("PUT "), 2);
}

#[test]
fn a_power_cut_still_costs_the_attempt_of_the_day() {
    let nas = Nas::new(|_| Act::Take);
    nas.save("a.sav", b"first");
    let dir = nas.root.path().join("Config");
    let settings = settings(&dir).unwrap();
    let mut left = book(&dir, &settings);
    left.attempted = today();
    left.error = Some(Fault::Interrupted);
    assert!(store_book(nas.root.path(), &dir, &left, &settings));
    nas.run();
    assert_eq!(lock(&nas.asked).len(), 0);
    assert_eq!(nas.said()["error"], "interrupted");
}

#[test]
fn a_file_that_cannot_go_is_counted_and_the_others_leave() {
    let nas = Nas::new(|_| Act::Take);
    nas.save("a.sav", b"first");
    fs::File::create(nas.root.path().join("Saves/GB/big.sav"))
        .unwrap()
        .set_len(MAX_FILE + 1)
        .unwrap();
    let mut deep = nas.root.path().join("Saves/PSP/SAVEDATA");
    fs::create_dir_all(&deep).unwrap();
    // One folder at a time, each short enough for Windows; the card path passes 400 bytes.
    for _ in 0..9 {
        deep.push("é".repeat(24));
        if fs::create_dir(&deep).is_err() {
            break;
        }
    }
    nas.save("z.sav", b"last");
    nas.save("Bare Knuckle ~ Streets of Rage.sav", b"two names");
    let short = nas.root.path().join("Saves/RETROA~1");
    fs::create_dir(&short).unwrap();
    fs::write(short.join("key.sav"), b"stays").unwrap();
    nas.run();
    let said = nas.said();
    assert_eq!(nas.sent("GB/a.sav"), 1);
    assert_eq!(nas.sent("GB/z.sav"), 1);
    assert_eq!(said["error"], Value::Null);
    assert_eq!(said["missing"], 2, "{said}");
    assert_eq!(nas.sent("Streets%20of%20Rage.sav"), 1);
    assert_eq!(nas.sent("RETROA"), 0);
    assert_eq!(said["lastGood"], "", "not a whole copy");
}

#[test]
fn a_large_state_gets_the_time_its_size_needs() {
    // In tests a request without a body has 1 s.
    let nas = Nas::new(|line| match line.starts_with("PUT") {
        true => Act::Late(Duration::from_millis(2500)),
        false => Act::Take,
    });
    nas.save("a.sav", &vec![7; 1 << 20]);
    nas.run();
    let said = nas.said();
    assert_eq!(said["error"], Value::Null);
    assert_eq!(said["lastGood"], today());
}

#[test]
fn the_book_holds_as_many_files_as_a_copy_takes() {
    let nas = Nas::new(|_| Act::Take);
    let dir = nas.root.path().join("Config");
    let settings = settings(&dir).unwrap();
    let mut full = book(&dir, &settings);
    full.attempted = today();
    full.last_good = today();
    full.error = Some(Fault::Interrupted);
    full.missing = usize::MAX;
    for i in 0..MAX_ENTRIES {
        // No name that is copied holds a quote, a backslash or a control character, which JSON
        // would write longer.
        full.hashes.insert(format!("{i:0>MAX_PATH$}"), "f".repeat(64));
    }
    assert!(store_book(nas.root.path(), &dir, &full, &settings));
    let size = fs::metadata(dir.join(BOOK)).unwrap().len();
    assert!(size <= MAX_BOOK, "{size} bytes");
    assert_eq!(book(&dir, &settings).hashes.len(), MAX_ENTRIES);
}

#[test]
fn past_the_bound_the_others_still_leave() {
    let nas = Nas::new(|_| Act::Take);
    let dir = nas.root.path().join("Config");
    let settings = settings(&dir).unwrap();
    let mut known = book(&dir, &settings);
    for i in 0..MAX_ENTRIES + 3 {
        let name = format!("{i:05}.sav");
        nas.save(&name, b"");
        if i > 0 {
            known.hashes.insert(format!("Saves/GB/{name}"), sha(b""));
        }
    }
    assert!(store_book(nas.root.path(), &dir, &known, &settings));
    nas.run();
    assert_eq!(nas.sent("GB/00000.sav"), 1);
    assert_eq!(nas.said()["missing"], 3);
    assert_eq!(nas.said()["lastGood"], "");
}

#[test]
fn a_nas_that_was_down_gets_the_copy_later_the_same_day() {
    let down = Arc::new(AtomicBool::new(true));
    let is_down = down.clone();
    let nas = Nas::new(move |_| match is_down.load(Ordering::Relaxed) {
        true => Act::Mute,
        false => Act::Take,
    });
    nas.save("a.sav", b"first");
    nas.run();
    assert_eq!(nas.said()["error"], "unreachable");
    down.store(false, Ordering::Relaxed);
    let asked = lock(&nas.asked).len();
    nas.run();
    assert_eq!(lock(&nas.asked).len(), asked, "not again at once");
    nas.wait_out();
    nas.run();
    let said = nas.said();
    assert_eq!((&said["error"], &said["lastGood"]), (&Value::Null, &today().into()));
    nas.save("a.sav", b"second");
    nas.run();
    assert_eq!(nas.sent("PUT "), 1, "one good copy a day");
}

#[test]
fn a_nas_that_cannot_be_written_to_says_why() {
    for (method, reply, error, words) in [
        ("MKCOL", "403 Forbidden", "readonly", "No write access on the NAS"),
        ("PUT", "403 Forbidden", "readonly", "No write access on the NAS"),
        ("MOVE", "403 Forbidden", "readonly", "No write access on the NAS"),
        ("MKCOL", "405 Method Not Allowed", "readonly", "No write access on the NAS"),
        ("MKCOL /dav/Floppy/2", "409 Conflict", "readonly", "No write access on the NAS"),
        ("PUT", "405 Method Not Allowed", "store", "File refused by the NAS. Is it full?"),
        ("PUT", "500 Internal Server Error", "store", "File refused by the NAS. Is it full?"),
        ("MKCOL", "507 Insufficient Storage", "full", "NAS is full"),
        ("PUT", "507 Insufficient Storage", "full", "NAS is full"),
        ("PUT", "401 Unauthorized", "credentials", "Check NAS login"),
    ] {
        let nas = Nas::new(move |line| match line.starts_with(method) {
            true => Act::Say(reply),
            false => Act::Take,
        });
        nas.save("a.sav", b"first");
        nas.run();
        assert_eq!(nas.said()["error"], error, "{method} {reply}");
        assert_eq!(status(nas.root.path()).console(), words);
    }
}

#[test]
fn the_shelf_asks_again_only_once_the_wait_is_over() {
    let down = Arc::new(AtomicBool::new(true));
    let is_down = down.clone();
    let nas = Nas::new(move |_| match is_down.load(Ordering::Relaxed) {
        true => Act::Say("503 Service Unavailable"),
        false => Act::Take,
    });
    nas.save("a.sav", b"first");
    let root = Some(nas.root.path());
    let mut copies = Scheduler::default();
    let settle = |copies: &mut Scheduler| {
        copies.tick(root, true);
        let began = Instant::now();
        while copies.task.is_some() {
            assert!(began.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
            copies.tick(root, true);
        }
    };
    settle(&mut copies);
    assert_eq!(copies.status.json()["error"], "refused");
    assert_eq!(nas.sent("MKCOL "), 1);
    down.store(false, Ordering::Relaxed);
    for _ in 0..20 {
        settle(&mut copies);
    }
    assert_eq!(nas.sent("MKCOL "), 1, "the wait is not over");
    nas.wait_out();
    copies.wake = Some(1);
    settle(&mut copies);
    assert_eq!(copies.status.json()["lastGood"], today());
    assert_eq!(copies.wake, None);
}
