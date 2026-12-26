use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot_store::{scan, Cart, Platform};

use super::already;
use super::api::{version_ok, Api, ApiError, Cancel, Install, Outcome, Pending, Poll};
use super::conf::RommConf;
use super::install::{free_space, install, kept_len, sweep_but, Finished, Stopped};
use super::links::{self, server_key, Link as GameLink};
use super::save_api::{http_save_api, SaveApi};
use super::save_send::{Pass, Sender as SaveSender};
use super::state_api::{http_state_api, StateApi};
use super::state_pass::{name_of, States};
use super::socket::{dial, Push, Source};
use crate::art::jobs::{fetch_one, load_art_index};
use crate::update;

const SLOW_DOWN_STEP: u64 = 5;
const POLL_FAILURES: u32 = 3;
const MAX_PENDING: u64 = 600;
/// Failed tries in a row that brought nothing new.
const MAX_TRIES: u8 = 3;
/// What a try must add to the game for the failures before it to be forgotten.
const PROGRESS: u64 = 1_000_000;
/// Tries the server answered, for one game: past that, one that always moves on ends too.
const MAX_ANSWERED: u8 = 50;
/// Pushes read from the socket and not yet looked at; the rest waits in the socket.
const MAX_FEEDS: usize = 16;
const FEED_WAIT: Duration = Duration::from_millis(20);
const TRIES_SPENT: &str = "Download kept failing";
const ROM_GONE: &str = "Game is gone from the server";
const INSTALLS_OFF: &str = "Installs off on server";
const NO_PERMISSIONS: &str = "Pairing lacks permissions";

#[derive(Clone, Debug, PartialEq)]
pub enum RommJob {
    Pair(RommConf),
    CancelPair,
    Start(RommConf),
    Claim,
    /// Send the server the saves it has not had, and take the ones it got from elsewhere.
    Saves,
    Stop,
    Disconnect(RommConf),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PairFail {
    Offline,
    TooOld,
    Denied,
    Expired,
    NotSaved,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RommEvent {
    PairShow {
        url: String,
        code: String,
    },
    PairFailed(PairFail),
    Paired {
        /// The server that answered.
        origin: String,
        token: String,
        device_id: String,
    },
    Unpaired,
    Installed {
        carts: Vec<Cart>,
        platform: Platform,
        stem: String,
    },
    Note(String),
    NoteCleared,
    Online(bool),
    /// Whether the pairing lets saves go to the server.
    Saves(bool),
    /// Saves, or states, came from the server.
    SavesCame,
}

pub trait RommJobs: Send {
    fn ask(&mut self, job: RommJob);

    fn take(&mut self) -> Option<RommEvent>;
}

struct NoRomm;

impl RommJobs for NoRomm {
    fn ask(&mut self, _job: RommJob) {}

    fn take(&mut self) -> Option<RommEvent> {
        None
    }
}

pub fn no_romm_jobs() -> Box<dyn RommJobs> {
    Box::new(NoRomm)
}

pub type MakeApi = Box<dyn Fn(&RommConf) -> Box<dyn Api> + Send>;

pub type MakeSaveApi = Box<dyn Fn(&RommConf) -> Box<dyn SaveApi> + Send>;

pub type MakeStateApi = Box<dyn Fn(&RommConf) -> Box<dyn StateApi> + Send>;

pub type Label = fn(&Path, &Cart) -> bool;

pub type Dial = Arc<dyn Fn(&RommConf) -> Result<Box<dyn Source>, ApiError> + Send + Sync>;

struct Active {
    id: String,
    cancel: Cancel,
    rom_id: u64,
    /// [`server_key`] of the server that asks for it.
    server: String,
}

struct Link {
    conf: RommConf,
    api: Box<dyn Api>,
    enabled: bool,
}

impl Link {
    fn enable(&mut self) {
        let (Some(device_id), Some(token)) = (&self.conf.device_id, &self.conf.token) else {
            return;
        };
        self.enabled = self.api.enable_install(device_id, token).is_ok();
    }
}

pub struct Task {
    req: Install,
    api: Box<dyn Api>,
    cancel: Cancel,
    root: PathBuf,
    label: Label,
    /// [`server_key`] of the server that asks for it.
    server: String,
}

impl Task {
    pub fn id(&self) -> &str {
        &self.req.id
    }

    pub fn run(self, emit: &mut dyn FnMut(RommEvent)) -> Result<Finished, Stopped> {
        let done = install(
            &self.root,
            self.api.as_ref(),
            &self.req,
            &self.cancel,
            free_space,
        )?;
        if let (Outcome::Done, Some(stem), Some(platform)) =
            (&done.outcome, &done.stem, done.platform)
        {
            self.link(platform, stem);
            self.announce(platform, stem, emit);
        }
        match self.api.report(&self.req.id, &done.outcome) {
            Err(ApiError::Unauthorized) => Err(Stopped::Lost(ApiError::Unauthorized)),
            // Not heard, the outcome is said again while the server lists the request.
            _ => Ok(done),
        }
    }

    /// Notes which game of the server it is, for its saves to go there.
    fn link(&self, platform: Platform, stem: &str) {
        let dir = self.root.join("Games").join(platform.dir_name());
        let is_it = |file: &PathBuf| {
            platform.accepts(file) && file.file_stem().is_some_and(|s| *s == *stem)
        };
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let file = files.map(|f| f.path()).find(is_it);
        let Some(size) = file.and_then(|f| Some(std::fs::metadata(f).ok()?.len())) else {
            return;
        };
        let noted = links::note(
            &self.root,
            GameLink {
                rom_id: self.req.rom_id,
                size,
                server: self.server.clone(),
                platform,
                stem: stem.to_string(),
            },
        );
        if let Err(e) = noted {
            already::not_noted(stem, &e);
        }
    }

    fn announce(&self, platform: Platform, stem: &str, emit: &mut dyn FnMut(RommEvent)) {
        let Ok(mut carts) = scan(&self.root) else {
            return;
        };
        let cart = carts
            .iter()
            .find(|c| c.platform == platform && c.stem == stem);
        let labeled =
            !self.cancel.is_set() && cart.is_some_and(|cart| (self.label)(&self.root, cart));
        if labeled {
            carts = scan(&self.root).unwrap_or(carts);
        }
        emit(RommEvent::Installed {
            carts,
            platform,
            stem: stem.to_string(),
        });
    }
}

#[derive(Default)]
struct Tries {
    failed: u8,
    answered: u8,
    /// How long the game was when the failures were last counted from zero.
    reached: u64,
}

impl Tries {
    /// Counts a try that ended with `len` bytes of the game kept. True when it was the last.
    fn spent(&mut self, stopped: &Stopped, len: u64) -> bool {
        if len >= self.reached + PROGRESS {
            self.failed = 0;
            self.reached = len;
        } else if *stopped == Stopped::Transient {
            self.failed += 1;
        }
        if matches!(stopped, Stopped::Transient | Stopped::Dropped) {
            self.answered += 1;
        }
        self.failed >= MAX_TRIES || self.answered >= MAX_ANSWERED
    }
}

pub struct Runner {
    make: MakeApi,
    root: PathBuf,
    label: Label,
    dial: Dial,
    link: Option<Link>,
    active: Option<Active>,
    tries: HashMap<String, Tries>,
    /// How each request ended. While the server lists one, it is told again and nothing else.
    settled: HashMap<String, Outcome>,
    noted: bool,
    owed: bool,
    online: Option<bool>,
    halt: Arc<AtomicBool>,
    make_saves: Option<MakeSaveApi>,
    /// Whether the pairing lets saves be sent, once the server said so.
    may_send: Option<bool>,
    saves: SaveSender,
    make_states: Option<MakeStateApi>,
    states: States,
}

impl Runner {
    pub fn new(root: PathBuf, make: MakeApi, label: Label) -> Runner {
        Runner {
            make,
            root,
            label,
            dial: Arc::new(|_| Err(ApiError::Offline)),
            link: None,
            active: None,
            tries: HashMap::new(),
            settled: HashMap::new(),
            noted: false,
            owed: false,
            online: None,
            halt: Arc::default(),
            make_saves: None,
            may_send: None,
            saves: SaveSender::default(),
            make_states: None,
            states: States::default(),
        }
    }

    pub fn with_saves(mut self, make: MakeSaveApi) -> Runner {
        self.make_saves = Some(make);
        self
    }

    pub fn with_states(mut self, make: MakeStateApi) -> Runner {
        self.make_states = Some(make);
        self
    }

    pub fn with_dial(mut self, dial: Dial) -> Runner {
        self.dial = dial;
        self
    }

    pub fn pair(
        &mut self,
        conf: &RommConf,
        wait: &mut dyn FnMut(Duration) -> bool,
        emit: &mut dyn FnMut(RommEvent),
    ) {
        let api = (self.make)(conf);
        let pending = match start(api.as_ref(), conf) {
            Ok(pending) => pending,
            Err(fail) => return emit(RommEvent::PairFailed(fail)),
        };
        emit(RommEvent::PairShow {
            url: format!("{}{}", conf.origin(), pending.path),
            code: pending.user_code.clone(),
        });
        let Some((token, device_id)) = poll_until(api.as_ref(), &pending, wait, emit) else {
            return;
        };
        // A cancel that came in during a request is read here, and wins over its answer.
        if wait(Duration::ZERO) {
            return;
        }
        let _ = api.enable_install(&device_id, &token);
        if wait(Duration::ZERO) {
            return;
        }
        emit(RommEvent::Paired {
            origin: conf.origin(),
            token,
            device_id,
        });
    }

    pub fn start(&mut self, conf: &RommConf) {
        if !conf.paired() {
            return;
        }
        let mut link = Link {
            conf: conf.clone(),
            api: (self.make)(conf),
            enabled: false,
        };
        link.enable();
        self.link = Some(link);
        self.online = None;
        self.forget_saves();
    }

    fn forget_saves(&mut self) {
        self.may_send = None;
        self.saves = SaveSender::default();
        self.states = States::default();
    }

    /// Sends the server the saves it has not had, and takes the ones it got from elsewhere, then the
    /// same of the states the games were left at. The
    /// games asked for come whatever it says.
    pub fn send_saves(&mut self, emit: &mut dyn FnMut(RommEvent)) {
        let (Some(link), Some(make)) = (&self.link, &self.make_saves) else {
            return;
        };
        if self.may_send == Some(false) {
            return;
        }
        let api = make(&link.conf);
        let server = server_key(&link.conf.origin());
        if self.may_send.is_none() {
            let Ok(may) = api.allowed() else {
                return;
            };
            self.may_send = Some(may);
            emit(RommEvent::Saves(may));
            if !may {
                return;
            }
        }
        let halt = &self.halt;
        let halted = || halt.load(Ordering::SeqCst);
        let mut pass = self.saves.pass(&self.root, &server, api.as_ref(), &halted);
        let mut took = self.saves.took();
        let console = &link.conf.client_id;
        // A state goes with a save that is settled.
        if let (Pass::Done, Some(make), false) = (pass, &self.make_states, console.is_empty()) {
            let (api, name) = (make(&link.conf), name_of(console));
            pass = self.states.pass(&self.root, &server, &name, api.as_ref(), &halted);
            took += self.states.took();
        }
        if took > 0 {
            emit(RommEvent::SavesCame);
        }
        if pass == Pass::NotAllowed {
            self.may_send = Some(false);
            emit(RommEvent::Saves(false));
        }
    }

    pub fn claim(&mut self, emit: &mut dyn FnMut(RommEvent)) -> Option<Task> {
        let link = self.link.as_mut()?;
        if !link.enabled {
            link.enable();
        }
        let claimed = link.api.claim();
        self.owed = claimed.is_err();
        match claimed {
            Ok(list) => {
                self.reach(true, emit);
                if std::mem::take(&mut self.noted) {
                    emit(RommEvent::NoteCleared);
                }
                self.next(list, emit)
            }
            Err(ApiError::Unauthorized) => {
                self.unpair(emit);
                None
            }
            Err(ApiError::NotFound) => {
                match link.api.device_exists() {
                    Ok(false) => self.unpair(emit),
                    Err(ApiError::Offline | ApiError::Dropped) => self.reach(false, emit),
                    _ => {
                        self.reach(true, emit);
                        self.note(INSTALLS_OFF, emit);
                    }
                }
                None
            }
            Err(ApiError::Client(403)) => {
                self.reach(true, emit);
                self.note(NO_PERMISSIONS, emit);
                None
            }
            Err(_) => {
                self.reach(false, emit);
                None
            }
        }
    }

    fn reach(&mut self, up: bool, emit: &mut dyn FnMut(RommEvent)) {
        if self.online.replace(up) != Some(up) {
            emit(RommEvent::Online(up));
        }
    }

    fn note(&mut self, text: &str, emit: &mut dyn FnMut(RommEvent)) {
        if !std::mem::replace(&mut self.noted, true) {
            emit(RommEvent::Note(text.to_string()));
        }
    }

    fn tick(&mut self, emit: &mut dyn FnMut(RommEvent)) -> Option<Task> {
        if self.owed {
            return self.claim(emit);
        }
        let link = self.link.as_mut()?;
        if !link.enabled {
            link.enable();
        }
        None
    }

    fn cancel(&mut self, id: &str) {
        self.tries.remove(id);
        if let Some(active) = self.active.as_ref().filter(|a| a.id == id) {
            active.cancel.set();
        }
    }

    fn next(&mut self, list: Vec<Install>, emit: &mut dyn FnMut(RommEvent)) -> Option<Task> {
        let held = |id: &str| list.iter().any(|r| r.id == id);
        self.tries.retain(|id, _| held(id));
        self.settled.retain(|id, _| held(id));
        if let Some(active) = &self.active {
            if !held(&active.id) {
                active.cancel.set();
            }
            return None;
        }
        // Still listed: the server missed how it ended.
        for again in &list {
            if !self.settled.contains_key(&again.id) {
                continue;
            }
            if self.halt.load(Ordering::SeqCst) || !self.tell(&again.id, emit) {
                self.owed = self.link.is_some();
                break;
            }
        }
        let req = list.into_iter().find(|r| !self.settled.contains_key(&r.id));
        sweep_but(&self.root, req.as_ref().map(|r| r.id.as_str()));
        let req = req?;
        let conf = &self.link.as_ref()?.conf;
        let (api, server) = ((self.make)(conf), server_key(&conf.origin()));
        let cancel = Cancel::new(self.halt.clone());
        self.active = Some(Active {
            id: req.id.clone(),
            cancel: cancel.clone(),
            rom_id: req.rom_id,
            server: server.clone(),
        });
        Some(Task {
            req,
            api,
            cancel,
            root: self.root.clone(),
            label: self.label,
            server,
        })
    }

    pub fn stop(&mut self) {
        if let Some(active) = &self.active {
            active.cancel.set();
        }
    }

    pub fn disconnect(&mut self, conf: &RommConf, emit: &mut dyn FnMut(RommEvent)) {
        self.stop();
        let _ = (self.make)(conf).delete_device();
        self.unpair(emit);
    }

    fn unpair(&mut self, emit: &mut dyn FnMut(RommEvent)) {
        self.stop();
        self.link = None;
        self.tries.clear();
        self.settled.clear();
        self.noted = false;
        self.owed = false;
        self.online = None;
        self.forget_saves();
        if self.active.is_none() {
            sweep_but(&self.root, None);
        }
        emit(RommEvent::Unpaired);
    }

    pub fn ran(
        &mut self,
        id: &str,
        result: Result<Finished, Stopped>,
        emit: &mut dyn FnMut(RommEvent),
    ) -> bool {
        let active = self.active.take();
        // Here and not in the task: a pass over the saves writes what was agreed on, too.
        if let (Some(active), Ok(Some(same))) = (active, result.as_ref().map(|d| d.same.clone())) {
            already::link(&self.root, same, &active.server, active.rom_id);
        }
        let failed = |done: &Finished| matches!(done.outcome, Outcome::Failed(_));
        let again = match &result {
            Ok(done) => !failed(done),
            Err(stopped) => *stopped == Stopped::Cancelled,
        };
        self.owed |= !again;
        match result {
            Ok(done) => self.settle(id, done.outcome),
            Err(
                stopped @ (Stopped::Cancelled
                | Stopped::Offline
                | Stopped::Dropped
                | Stopped::Transient),
            ) => {
                let len = kept_len(&self.root, id);
                let tries = self.tries.entry(id.to_string()).or_default();
                if tries.spent(&stopped, len) {
                    self.fail(id, TRIES_SPENT, emit);
                }
            }
            Err(Stopped::Lost(ApiError::Unauthorized)) => {
                if self.link.is_some() {
                    self.unpair(emit);
                }
            }
            Err(Stopped::Lost(_)) => self.fail(id, ROM_GONE, emit),
        }
        if self.link.is_none() || self.settled.contains_key(id) {
            sweep_but(&self.root, None);
        }
        again
    }

    fn settle(&mut self, id: &str, outcome: Outcome) {
        self.tries.remove(id);
        // Unpaired while it ran: no server is left to tell.
        if self.link.is_some() {
            self.settled.insert(id.to_string(), outcome);
        }
    }

    fn fail(&mut self, id: &str, reason: &str, emit: &mut dyn FnMut(RommEvent)) {
        self.settle(id, Outcome::Failed(reason.to_string()));
        self.tell(id, emit);
    }

    /// Tells the server how the request `id` ended. False when it did not hear.
    fn tell(&mut self, id: &str, emit: &mut dyn FnMut(RommEvent)) -> bool {
        let (Some(link), Some(outcome)) = (&self.link, self.settled.get(id)) else {
            return false;
        };
        let told = link.api.report(id, outcome);
        if told == Err(ApiError::Unauthorized) {
            self.unpair(emit);
        }
        told.is_ok()
    }
}

fn start(api: &dyn Api, conf: &RommConf) -> Result<Pending, PairFail> {
    let version = api.version().map_err(|_| PairFail::Offline)?;
    if !version_ok(&version) {
        return Err(PairFail::TooOld);
    }
    api.pair_start(conf).map_err(|_| PairFail::Offline)
}

fn poll_until(
    api: &dyn Api,
    pending: &Pending,
    wait: &mut dyn FnMut(Duration) -> bool,
    emit: &mut dyn FnMut(RommEvent),
) -> Option<(String, String)> {
    let mut interval = pending.interval.max(1);
    let expires = pending.expires_in.min(MAX_PENDING);
    let began = Instant::now();
    let mut spent = 0u64;
    let mut failures = 0u32;
    loop {
        if wait(Duration::from_secs(interval)) {
            return None;
        }
        spent += interval;
        let late = |spent: u64| spent >= expires || began.elapsed().as_secs() >= expires;
        let fail = match api.pair_poll(&pending.device_code) {
            Ok(Poll::Paired { token, device_id }) => return Some((token, device_id)),
            Ok(Poll::Denied) => PairFail::Denied,
            Ok(Poll::Expired) => PairFail::Expired,
            Ok(Poll::SlowDown) => {
                interval += SLOW_DOWN_STEP;
                failures = 0;
                if late(spent) {
                    PairFail::Expired
                } else {
                    continue;
                }
            }
            Ok(Poll::Waiting) => {
                failures = 0;
                if late(spent) {
                    PairFail::Expired
                } else {
                    continue;
                }
            }
            Err(ApiError::Cancelled) => return None,
            Err(_) => {
                failures += 1;
                if failures < POLL_FAILURES && !late(spent) {
                    continue;
                }
                PairFail::Offline
            }
        };
        emit(RommEvent::PairFailed(fail));
        return None;
    }
}

enum Work {
    Job(RommJob),
    Ran(String, Result<Finished, Stopped>),
    Feed(u64, Feed),
}

enum Feed {
    Up,
    Push(Push),
}

#[derive(Clone, Copy, PartialEq)]
enum LineState {
    Down,
    Dialing,
    Up,
}

struct Line {
    state: LineState,
    turn: u64,
    stop: Arc<AtomicBool>,
    halt: Arc<AtomicBool>,
    dial: Dial,
    back: Sender<Work>,
    waiting: Arc<AtomicUsize>,
}

impl Line {
    fn new(dial: Dial, halt: Arc<AtomicBool>, back: Sender<Work>) -> Line {
        Line {
            state: LineState::Down,
            turn: 0,
            stop: Arc::new(AtomicBool::new(false)),
            halt,
            dial,
            back,
            waiting: Arc::default(),
        }
    }

    fn open(&mut self, conf: RommConf) {
        self.turn += 1;
        self.state = LineState::Dialing;
        self.stop = Arc::new(AtomicBool::new(false));
        let dial = self.dial.clone();
        let stop = self.stop.clone();
        let halt = self.halt.clone();
        let back = self.back.clone();
        let turn = self.turn;
        let waiting = self.waiting.clone();
        std::thread::spawn(move || feed(dial, conf, turn, [stop, halt], back, waiting));
    }

    fn close(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.turn += 1;
        self.state = LineState::Down;
    }
}

fn feed(
    dial: Dial,
    conf: RommConf,
    turn: u64,
    stops: [Arc<AtomicBool>; 2],
    back: Sender<Work>,
    waiting: Arc<AtomicUsize>,
) {
    let send = |feed: Feed| {
        waiting.fetch_add(1, Ordering::SeqCst);
        let _ = back.send(Work::Feed(turn, feed));
    };
    let mut source = match dial(&conf) {
        Ok(source) => source,
        Err(_) => return send(Feed::Push(Push::Closed)),
    };
    send(Feed::Up);
    while !stops.iter().any(|stop| stop.load(Ordering::SeqCst)) {
        if waiting.load(Ordering::SeqCst) >= MAX_FEEDS {
            std::thread::sleep(FEED_WAIT);
            continue;
        }
        match source.read() {
            Ok(None) => {}
            Ok(Some(Push::Closed)) | Err(_) => return send(Feed::Push(Push::Closed)),
            Ok(Some(push)) => send(Feed::Push(push)),
        }
    }
}

struct Queue {
    /// The [`RommJob::Stop`]s and [`RommJob::Disconnect`]s sent and not yet reached.
    stops: Arc<AtomicUsize>,
    jobs: Sender<Work>,
    events: Receiver<RommEvent>,
    halt: Arc<AtomicBool>,
}

impl RommJobs for Queue {
    fn ask(&mut self, job: RommJob) {
        if matches!(job, RommJob::Stop | RommJob::Disconnect(_)) {
            self.stops.fetch_add(1, Ordering::SeqCst);
            self.halt.store(true, Ordering::SeqCst);
        }
        let _ = self.jobs.send(Work::Job(job));
    }

    fn take(&mut self) -> Option<RommEvent> {
        self.events.try_recv().ok()
    }
}

fn fetch_label(root: &Path, cart: &Cart) -> bool {
    let Ok(index) = load_art_index(root) else {
        return false;
    };
    let agent = update::agent(update::API_TIMEOUT);
    fetch_one(root, cart.clone(), &index, &agent)
}

pub fn romm_jobs(root: PathBuf, api: fn(&RommConf) -> Box<dyn Api>) -> Box<dyn RommJobs> {
    let runner = Runner::new(root, Box::new(move |conf| api(conf)), fetch_label);
    spawn(
        runner
            .with_dial(Arc::new(dial))
            .with_saves(Box::new(http_save_api))
            .with_states(Box::new(http_state_api)),
    )
}

pub fn spawn(mut runner: Runner) -> Box<dyn RommJobs> {
    let (jobs, rx) = channel::<Work>();
    let (tx, events) = channel::<RommEvent>();
    let back = jobs.clone();
    let halt: Arc<AtomicBool> = Arc::default();
    runner.halt = halt.clone();
    let stops: Arc<AtomicUsize> = Arc::default();
    let asked = stops.clone();
    std::thread::spawn(move || work(runner, back, rx, tx, asked));
    Box::new(Queue {
        stops,
        jobs,
        events,
        halt,
    })
}

fn begin(task: Task, back: Sender<Work>, tx: Sender<RommEvent>) {
    std::thread::spawn(move || {
        let id = task.id().to_string();
        let result = task.run(&mut |e| {
            let _ = tx.send(e);
        });
        let _ = back.send(Work::Ran(id, result));
    });
}

fn claim(runner: &mut Runner, back: &Sender<Work>, tx: &Sender<RommEvent>) {
    let task = runner.claim(&mut |e| {
        let _ = tx.send(e);
    });
    if let Some(task) = task {
        begin(task, back.clone(), tx.clone());
    }
}

fn work(
    mut runner: Runner,
    back: Sender<Work>,
    rx: Receiver<Work>,
    tx: Sender<RommEvent>,
    stops: Arc<AtomicUsize>,
) {
    // One is on its way: what comes before it in the queue would only hold it back.
    let stopping = || stops.load(Ordering::SeqCst) > 0;
    let mut later: VecDeque<Work> = VecDeque::new();
    let mut line = Line::new(runner.dial.clone(), runner.halt.clone(), back.clone());
    let mut live = false;
    loop {
        let job = match later.pop_front() {
            Some(job) => job,
            None => match rx.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
        };
        let mut emit = |e: RommEvent| {
            let _ = tx.send(e);
        };
        if matches!(job, Work::Feed(..)) {
            line.waiting.fetch_sub(1, Ordering::SeqCst);
        }
        if matches!(job, Work::Job(RommJob::Stop | RommJob::Disconnect(_))) {
            stops.fetch_sub(1, Ordering::SeqCst);
        }
        match job {
            Work::Job(RommJob::Claim | RommJob::Saves) | Work::Feed(..) if stopping() => {}
            Work::Job(RommJob::Pair(conf)) => {
                let mut wait = |d: Duration| listen(&rx, &mut later, d);
                runner.pair(&conf, &mut wait, &mut emit);
            }
            Work::Job(RommJob::Start(conf)) => {
                line.close();
                runner.start(&conf);
            }
            Work::Job(RommJob::Claim) => {
                live = true;
                match line.state {
                    LineState::Up => {
                        if let Some(task) = runner.tick(&mut emit) {
                            begin(task, back.clone(), tx.clone());
                        }
                    }
                    LineState::Dialing => claim(&mut runner, &back, &tx),
                    LineState::Down => {
                        if let Some(link) = &runner.link {
                            line.open(link.conf.clone());
                        }
                    }
                }
            }
            Work::Job(RommJob::Saves) => runner.send_saves(&mut emit),
            Work::Job(RommJob::Stop) => {
                live = false;
                line.close();
                runner.stop();
                runner.halt.store(false, Ordering::SeqCst);
            }
            Work::Job(RommJob::Disconnect(conf)) => {
                line.close();
                runner.disconnect(&conf, &mut emit);
                runner.halt.store(false, Ordering::SeqCst);
            }
            Work::Job(RommJob::CancelPair) => {}
            Work::Ran(id, result) => {
                if runner.ran(&id, result, &mut emit) && live && !stopping() {
                    claim(&mut runner, &back, &tx);
                }
            }
            Work::Feed(turn, _) if turn != line.turn => {}
            Work::Feed(_, Feed::Up) => {
                line.state = LineState::Up;
                claim(&mut runner, &back, &tx);
            }
            Work::Feed(_, Feed::Push(Push::Closed)) => {
                let dialing = line.state == LineState::Dialing;
                line.state = LineState::Down;
                if dialing {
                    claim(&mut runner, &back, &tx);
                }
            }
            Work::Feed(_, Feed::Push(Push::Queued)) => claim(&mut runner, &back, &tx),
            Work::Feed(_, Feed::Push(Push::Cancelled(id))) => runner.cancel(&id),
        }
        if runner.link.is_none() {
            line.close();
        }
    }
}

fn listen(rx: &Receiver<Work>, later: &mut VecDeque<Work>, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(Work::Job(RommJob::CancelPair)) => return true,
            Ok(job @ Work::Job(RommJob::Pair(_))) => {
                later.push_back(job);
                return true;
            }
            Ok(job) => later.push_back(job),
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => return true,
        }
    }
}
