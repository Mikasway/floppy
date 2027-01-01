//! Bluetooth headphones: found, paired, and played to while they are connected. Everything that
//! waits on the radio is on a thread of its own; the app reads a `View` of it. On the console it
//! goes through `System/headset.sh`, and the tools BaseOS ships.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::audio::headset::{Route, ROUTE};
use crate::networks::Line;

/// The invites between consoles raise the same radio from their own thread: one at a time.
pub static RADIO: Mutex<()> = Mutex::new(());

/// How often the links are counted, which costs one look in /sys.
const POLL: Duration = Duration::from_secs(1);
/// How often bluetoothd is asked all the same, should the kernel not show its links there.
const SLOW: Duration = Duration::from_secs(15);
/// How long headphones that took no more sound are left before they are tried again.
const RETRY: Duration = Duration::from_secs(5);
/// How long headphones that came by themselves have to bring their sound, before they are asked.
const SOUND_BY: Duration = Duration::from_secs(3);
const SEARCH_S: u32 = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub linked: bool,
    /// bluealsa can play to them.
    pub sound: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Busy {
    #[default]
    No,
    Starting,
    Searching,
    /// The headphones at this address are being paired or connected.
    Joining(String),
}

/// What went wrong last, or what to do: a line under the list.
pub const OFF: &str = "Turn on Bluetooth to use a headset";
pub const PAIRING_MODE: &str = "Put your headset in pairing mode";
pub const NONE_FOUND: &str = "No headset found";
pub const NOT_CONNECTED: &str = "The headset did not connect";
pub const NOT_STARTED: &str = "Bluetooth did not start";
pub const MESSAGES: [&str; 5] = [OFF, PAIRING_MODE, NONE_FOUND, NOT_CONNECTED, NOT_STARTED];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub up: bool,
    pub busy: Busy,
    pub devices: Vec<Device>,
    pub wrong: Option<&'static str>,
}

impl View {
    fn device(&self, mac: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.mac == mac)
    }
}

pub trait Radio: Send {
    fn start(&mut self) -> bool;
    fn stop(&mut self);
    fn devices(&mut self) -> Vec<Device>;
    fn search(&mut self, secs: u32);
    /// Whether they can be played to once it is over.
    fn pair(&mut self, mac: &str) -> bool;
    fn connect(&mut self, mac: &str) -> bool;
    fn disconnect(&mut self, mac: &str);
    fn forget(&mut self, mac: &str);
    /// How many devices are connected, as cheaply as it can be told.
    fn links(&mut self) -> usize;
}

#[derive(Debug, PartialEq, Eq)]
enum Job {
    On,
    Off,
    Search,
    Join(String),
    Leave(String),
    Forget(String),
}

pub struct Headset {
    jobs: Sender<Job>,
    view: Arc<Mutex<View>>,
    watched: Arc<AtomicBool>,
    route: &'static Route,
    on: Option<bool>,
}

impl Headset {
    pub fn for_card(root: &Path) -> Headset {
        Headset::spawn(Box::new(CardRadio::new(root, &crate::app::run_dir())), &ROUTE)
    }

    pub fn spawn(radio: Box<dyn Radio>, route: &'static Route) -> Headset {
        let (jobs, asked) = channel();
        let view = Arc::new(Mutex::new(View::default()));
        let watched = Arc::new(AtomicBool::new(false));
        let mut worker = Worker {
            radio,
            route,
            view: view.clone(),
            links: 0,
            asked_at: Instant::now(),
            silent: None,
        };
        let eyes = watched.clone();
        let spawned = std::thread::Builder::new()
            .name("slot-headset".into())
            .spawn(move || worker.run(asked, &eyes));
        if let Err(e) = spawned {
            eprintln!("slot: headset: {e}");
        }
        Headset { jobs, view, watched, route, on: None }
    }

    pub fn view(&self) -> View {
        lock(&self.view).clone()
    }

    /// Whether the sound goes to headphones.
    pub fn heard(&self) -> bool {
        self.route.now().is_some()
    }

    /// The radio up or down; said at every frame, it is asked once. The first time a slot that
    /// stopped without a word may have left it up.
    pub fn set_on(&mut self, on: bool) {
        if self.on != Some(on) {
            self.on = Some(on);
            self.ask(if on { Job::On } else { Job::Off });
        }
    }

    /// The list is on the screen: kept fresh.
    pub fn watch(&self, on: bool) {
        self.watched.store(on, Ordering::Relaxed);
    }

    pub fn search(&self) {
        self.ask(Job::Search);
    }

    /// Pairs the headphones, or connects those that are.
    pub fn join(&self, mac: &str) {
        self.ask(Job::Join(mac.into()));
    }

    pub fn leave(&self, mac: &str) {
        self.ask(Job::Leave(mac.into()));
    }

    pub fn forget(&self, mac: &str) {
        self.ask(Job::Forget(mac.into()));
    }

    fn ask(&self, job: Job) {
        let _ = self.jobs.send(job);
    }
}

fn lock(view: &Mutex<View>) -> MutexGuard<'_, View> {
    view.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Worker {
    radio: Box<dyn Radio>,
    route: &'static Route,
    view: Arc<Mutex<View>>,
    links: usize,
    asked_at: Instant,
    /// Paired headphones connected without their sound, since when, and whether they were asked.
    silent: Option<(String, Instant, bool)>,
}

impl Worker {
    fn run(&mut self, jobs: Receiver<Job>, watched: &AtomicBool) {
        loop {
            match jobs.recv_timeout(POLL) {
                Ok(job) => self.work(job),
                Err(RecvTimeoutError::Timeout) => self.look(watched.load(Ordering::Relaxed)),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn up(&self) -> bool {
        lock(&self.view).up
    }

    fn busy(&self, busy: Busy) {
        lock(&self.view).busy = busy;
    }

    fn done(&mut self, wrong: Option<&'static str>) {
        self.refresh();
        let mut view = lock(&self.view);
        view.busy = Busy::No;
        view.wrong = wrong;
    }

    fn work(&mut self, job: Job) {
        lock(&self.view).wrong = None;
        match job {
            Job::On => self.start(),
            Job::Off => {
                // The sound leaves them first: it is not written to what is going down.
                self.route.send_to(None);
                self.silent = None;
                *lock(&self.view) = View::default();
                self.radio.stop();
            }
            _ if !self.up() => {}
            Job::Search => self.search(),
            Job::Join(mac) => {
                let paired = lock(&self.view).device(&mac).is_some_and(|d| d.paired);
                self.busy(Busy::Joining(mac.clone()));
                let joined = match paired {
                    true => self.radio.connect(&mac),
                    false => self.radio.pair(&mac),
                };
                self.done((!joined).then_some(NOT_CONNECTED));
            }
            Job::Leave(mac) => {
                self.radio.disconnect(&mac);
                self.done(None);
            }
            Job::Forget(mac) => {
                self.radio.forget(&mac);
                self.done(None);
            }
        }
    }

    fn start(&mut self) {
        self.busy(Busy::Starting);
        if !self.radio.start() {
            eprintln!("slot: headset: Bluetooth did not start");
            self.radio.stop();
            *lock(&self.view) = View { wrong: Some(NOT_STARTED), ..View::default() };
            return;
        }
        lock(&self.view).up = true;
        self.refresh();
        let paired: Vec<Device> = lock(&self.view).devices.iter().filter(|d| d.paired).cloned().collect();
        if paired.is_empty() {
            return self.search();
        }
        // Most headphones look for the console as they are switched on, not as it is.
        for d in paired {
            if self.route.now().is_some() {
                break;
            }
            self.busy(Busy::Joining(d.mac.clone()));
            self.radio.connect(&d.mac);
            self.refresh();
        }
        self.busy(Busy::No);
    }

    fn search(&mut self) {
        self.busy(Busy::Searching);
        self.radio.search(SEARCH_S);
        self.refresh();
        let none = lock(&self.view).devices.iter().all(|d| d.paired);
        self.done(none.then_some(NONE_FOUND));
    }

    /// Nothing was asked for a while: did headphones come or go by themselves?
    fn look(&mut self, watched: bool) {
        if !self.up() {
            return;
        }
        let links = self.radio.links();
        let since = self.asked_at.elapsed();
        let due = watched
            || links != self.links
            || self.silent.as_ref().is_some_and(|(_, _, asked)| !asked)
            || since >= SLOW
            || (self.route.lost() && since >= RETRY);
        if !due {
            return;
        }
        self.links = links;
        self.refresh();
        let Some((mac, at, asked)) = &mut self.silent else {
            return;
        };
        if !*asked && at.elapsed() >= SOUND_BY {
            *asked = true;
            let mac = mac.clone();
            self.radio.connect(&mac);
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        let mut devices = self.radio.devices();
        // A device that comes or goes moves no other: the paired ones first, each by its name.
        devices.sort_by_cached_key(|d| (!d.paired, d.name.to_lowercase(), d.mac.clone()));
        self.asked_at = Instant::now();
        let playing = self.route.now();
        let heard = |d: &&Device| d.paired && d.sound;
        let to = devices
            .iter()
            .filter(heard)
            .find(|d| Some(&d.mac) == playing.as_ref())
            .or_else(|| devices.iter().find(heard));
        self.route.send_to(to.map(|d| d.mac.as_str()));
        let silent = devices.iter().find(|d| d.paired && d.linked && !d.sound).map(|d| d.mac.clone());
        self.silent = silent.map(|mac| match self.silent.take() {
            Some(was) if was.0 == mac => was,
            _ => (mac, Instant::now(), false),
        });
        lock(&self.view).devices = devices;
    }
}

/// What `headset.sh status` says, a device a line.
pub fn parse(text: &str) -> Vec<Device> {
    let device = |line: &str| {
        let mut f = line.strip_prefix("DEV ")?.splitn(5, '|');
        let mac = f.next()?.to_string();
        let mut yes = || f.next().map(|v| v == "yes");
        let (paired, linked, sound) = (yes()?, yes()?, yes()?);
        let name = match f.next()?.trim() {
            "" => mac.clone(),
            name => name.to_string(),
        };
        Some(Device { mac, name, paired, linked, sound })
    };
    text.lines().filter_map(device).collect()
}

/// Whether BaseOS says the console has a Bluetooth radio.
pub fn present(said: Option<&str>) -> bool {
    said.map(str::trim) == Some("1")
}

struct CardRadio {
    system: PathBuf,
    /// What `slotlink.sh bt up headset` leaves while the radio is up for the headphones.
    mark: PathBuf,
    links: PathBuf,
}

impl CardRadio {
    fn new(root: &Path, run: &Path) -> CardRadio {
        CardRadio {
            system: root.join("System"),
            mark: run.join("slotbt.headset"),
            links: "/sys/class/bluetooth".into(),
        }
    }

    fn script(&self, name: &str, args: &[&str]) -> Command {
        let mut command = Command::new("/bin/sh");
        command
            .arg(self.system.join(name))
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn ran(&self, name: &str, args: &[&str]) -> bool {
        self.script(name, args)
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn radio(&self, verb: &str) -> bool {
        let _one = RADIO.lock().unwrap_or_else(PoisonError::into_inner);
        self.ran("slotlink.sh", &["bt", verb, "headset"])
    }
}

impl Radio for CardRadio {
    fn start(&mut self) -> bool {
        self.radio("up") && self.ran("headset.sh", &["start"])
    }

    fn stop(&mut self) {
        if self.mark.exists() {
            self.ran("headset.sh", &["stop"]);
            self.radio("down");
        }
    }

    fn devices(&mut self) -> Vec<Device> {
        let said = self.script("headset.sh", &["status"]).output();
        said.map(|o| parse(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
    }

    fn search(&mut self, secs: u32) {
        self.ran("headset.sh", &["scan", &secs.to_string()]);
    }

    fn pair(&mut self, mac: &str) -> bool {
        self.ran("headset.sh", &["pair", mac])
    }

    fn connect(&mut self, mac: &str) -> bool {
        self.ran("headset.sh", &["connect", mac])
    }

    fn disconnect(&mut self, mac: &str) {
        self.ran("headset.sh", &["disconnect", mac]);
    }

    fn forget(&mut self, mac: &str) {
        self.ran("headset.sh", &["forget", mac]);
    }

    /// The kernel names a link `hci0:<handle>`.
    fn links(&mut self) -> usize {
        let names = std::fs::read_dir(&self.links).into_iter().flatten().flatten();
        names.filter(|e| e.file_name().to_string_lossy().starts_with("hci0:")).count()
    }
}

/// A line of the page that lists the headphones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Power,
    Device(String),
    Search,
}

/// The paired headphones, then the search and what it found.
pub fn rows(on: bool, view: &View) -> Vec<Row> {
    let mut rows = vec![Row::Power];
    if on && view.up {
        let of = |paired: bool| {
            let those = view.devices.iter().filter(move |d| d.paired == paired);
            those.map(|d| Row::Device(d.mac.clone()))
        };
        rows.extend(of(true));
        rows.push(Row::Search);
        rows.extend(of(false));
    }
    rows
}

fn plain(label: &str, value: Option<&str>) -> Line {
    Line {
        label: label.into(),
        value: value.map(str::to_string),
        lock: false,
        bars: None,
    }
}

/// Connected is said once they can be heard, not before.
pub fn state_of(view: &View, mac: &str) -> Option<&'static str> {
    match view.device(mac) {
        _ if view.busy == Busy::Joining(mac.into()) => Some("Connecting"),
        Some(d) if d.paired && d.sound => Some("Connected"),
        _ => None,
    }
}

pub fn line(row: &Row, on: bool, view: &View) -> Line {
    match row {
        Row::Power => plain(
            "Bluetooth",
            Some(match on {
                true if view.busy == Busy::Starting => "Starting",
                true => "On",
                false => "Off",
            }),
        ),
        Row::Search => plain(
            "Search for a Headset",
            (view.busy == Busy::Searching).then_some("Searching"),
        ),
        Row::Device(mac) => plain(
            view.device(mac).map_or(mac, |d| &d.name),
            state_of(view, mac),
        ),
    }
}

pub fn message(on: bool, view: &View) -> Option<&'static str> {
    match view.busy {
        _ if !on => Some(OFF),
        Busy::Searching => Some(PAIRING_MODE),
        Busy::No => view.wrong,
        _ => None,
    }
}

/// A line of the page of paired headphones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageRow {
    Status,
    Join,
    Leave,
    Forget,
}

pub fn page_rows(view: &View, mac: &str) -> [PageRow; 3] {
    let linked = view.device(mac).is_some_and(|d| d.linked || d.sound);
    [
        PageRow::Status,
        if linked { PageRow::Leave } else { PageRow::Join },
        PageRow::Forget,
    ]
}

pub fn page_line(row: PageRow, view: &View, mac: &str) -> Line {
    match row {
        PageRow::Status => plain("Status", Some(state_of(view, mac).unwrap_or("Not Connected"))),
        PageRow::Join => plain("Connect", None),
        PageRow::Leave => plain("Disconnect", None),
        PageRow::Forget => plain("Forget", None),
    }
}

#[cfg(test)]
#[path = "headset_tests.rs"]
mod tests;
