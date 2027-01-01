use super::*;

const A: &str = "AA:BB:CC:DD:EE:01";
const B: &str = "AA:BB:CC:DD:EE:02";

fn device(mac: &str, name: &str, paired: bool, sound: bool) -> Device {
    Device { mac: mac.into(), name: name.into(), paired, linked: sound, sound }
}

/// A radio and what is around it, which the test changes as the thread would see it change.
#[derive(Default)]
struct Air {
    known: Vec<Device>,
    near: Vec<Device>,
    links: usize,
    refuses: bool,
    no_start: bool,
    asked: Vec<String>,
}

struct FakeRadio(Arc<Mutex<Air>>);

impl FakeRadio {
    fn note(&self, what: String) -> MutexGuard<'_, Air> {
        let mut air = self.0.lock().unwrap();
        air.asked.push(what);
        air
    }

    fn bring(&self, what: &str, mac: &str) -> bool {
        let mut air = self.note(format!("{what} {mac}"));
        if air.refuses {
            return false;
        }
        for d in air.known.iter_mut().filter(|d| d.mac == mac) {
            (d.paired, d.linked, d.sound) = (true, true, true);
        }
        true
    }
}

impl Radio for FakeRadio {
    fn start(&mut self) -> bool {
        !self.note("start".into()).no_start
    }
    fn stop(&mut self) {
        drop(self.note("stop".into()));
    }
    fn devices(&mut self) -> Vec<Device> {
        self.0.lock().unwrap().known.clone()
    }
    fn search(&mut self, _: u32) {
        let mut air = self.note("search".into());
        let found = std::mem::take(&mut air.near);
        air.known.extend(found);
    }
    fn pair(&mut self, mac: &str) -> bool {
        self.bring("pair", mac)
    }
    fn connect(&mut self, mac: &str) -> bool {
        self.bring("connect", mac)
    }
    fn disconnect(&mut self, mac: &str) {
        let mut air = self.note(format!("disconnect {mac}"));
        for d in air.known.iter_mut().filter(|d| d.mac == mac) {
            (d.linked, d.sound) = (false, false);
        }
    }
    fn forget(&mut self, mac: &str) {
        self.note(format!("forget {mac}")).known.retain(|d| d.mac != mac);
    }
    fn links(&mut self) -> usize {
        self.0.lock().unwrap().links
    }
}

fn worker(air: Air) -> (Worker, Arc<Mutex<Air>>) {
    let air = Arc::new(Mutex::new(air));
    let worker = Worker {
        radio: Box::new(FakeRadio(air.clone())),
        route: Box::leak(Box::new(Route::new())),
        view: Arc::default(),
        links: 0,
        asked_at: Instant::now(),
        silent: None,
    };
    (worker, air)
}

fn asked(air: &Mutex<Air>) -> Vec<String> {
    std::mem::take(&mut air.lock().unwrap().asked)
}

#[test]
fn a_first_headset_is_looked_for_then_paired_and_heard() {
    let (mut w, air) = worker(Air { near: vec![device(A, "Buds", false, false)], ..Air::default() });
    w.work(Job::On);
    assert_eq!(asked(&air), ["start", "search"]);
    assert_eq!(w.route.now(), None, "found is not paired");
    assert_eq!(lock(&w.view).wrong, None);
    w.work(Job::Join(A.into()));
    assert_eq!(asked(&air), [format!("pair {A}")]);
    assert_eq!(w.route.now().as_deref(), Some(A));
    assert_eq!(lock(&w.view).busy, Busy::No);
}

#[test]
fn paired_headphones_are_asked_back_as_bluetooth_comes_up() {
    let known = vec![device(A, "Buds", true, false)];
    let (mut w, air) = worker(Air { known, ..Air::default() });
    w.work(Job::On);
    assert_eq!(asked(&air), ["start".to_string(), format!("connect {A}")]);
    assert_eq!(w.route.now().as_deref(), Some(A));
}

#[test]
fn headphones_that_leave_give_the_sound_back_and_take_it_again() {
    let known = vec![device(A, "Buds", true, false)];
    let (mut w, air) = worker(Air { known, ..Air::default() });
    w.work(Job::On);
    {
        let mut air = air.lock().unwrap();
        air.links = 1;
    }
    w.look(false);
    assert_eq!(w.route.now().as_deref(), Some(A));
    // Switched off: the kernel drops the link.
    {
        let mut air = air.lock().unwrap();
        air.links = 0;
        (air.known[0].linked, air.known[0].sound) = (false, false);
    }
    w.look(false);
    assert_eq!(w.route.now(), None);
    // Switched on again, they come by themselves.
    {
        let mut air = air.lock().unwrap();
        air.links = 1;
        (air.known[0].linked, air.known[0].sound) = (true, true);
    }
    w.look(false);
    assert_eq!(w.route.now().as_deref(), Some(A));
}

#[test]
fn bluetoothd_is_left_alone_while_nothing_moves() {
    let (mut w, air) = worker(Air { known: vec![device(A, "Buds", true, false)], ..Air::default() });
    w.work(Job::On);
    let at = w.asked_at;
    w.look(false);
    assert_eq!(w.asked_at, at);
    w.look(true);
    assert_ne!(w.asked_at, at, "the page on the screen stays fresh");
    asked(&air);
}

#[test]
fn headphones_connected_without_sound_are_asked_once() {
    let (mut w, air) = worker(Air { known: vec![device(A, "Buds", true, true)], ..Air::default() });
    w.work(Job::On);
    asked(&air);
    {
        let mut air = air.lock().unwrap();
        air.known[0].sound = false;
        air.refuses = true;
        air.links = 2;
    }
    w.look(false);
    assert_eq!(asked(&air), [""; 0], "they are given a moment");
    w.silent.as_mut().unwrap().1 -= SOUND_BY;
    w.look(false);
    assert_eq!(asked(&air), [format!("connect {A}")]);
    w.silent.as_mut().unwrap().1 -= SOUND_BY;
    w.look(false);
    assert_eq!(asked(&air), [""; 0]);
}

#[test]
fn headphones_that_took_no_more_sound_are_tried_again_later() {
    let (mut w, _air) = worker(Air { known: vec![device(A, "Buds", true, true)], ..Air::default() });
    w.work(Job::On);
    w.route.lose();
    w.look(false);
    assert_eq!(w.route.now(), None, "not at once");
    w.asked_at -= RETRY;
    w.look(false);
    assert_eq!(w.route.now().as_deref(), Some(A));
}

#[test]
fn a_second_pair_does_not_take_the_sound_from_the_first() {
    let known = vec![device(B, "Zeta", true, true)];
    let (mut w, air) = worker(Air { known, ..Air::default() });
    w.work(Job::On);
    air.lock().unwrap().known.push(device(A, "Alpha", true, true));
    w.look(true);
    assert_eq!(w.route.now().as_deref(), Some(B));
}

#[test]
fn bluetooth_off_gives_the_sound_back_and_lists_nothing() {
    let (mut w, air) = worker(Air { known: vec![device(A, "Buds", true, true)], ..Air::default() });
    w.work(Job::On);
    asked(&air);
    w.work(Job::Off);
    assert_eq!(asked(&air), ["stop"]);
    assert_eq!((w.route.now(), lock(&w.view).clone()), (None, View::default()));
    w.work(Job::Search);
    w.look(true);
    assert_eq!(asked(&air), [""; 0], "nothing is asked of a radio that is down");
}

#[test]
fn what_went_wrong_is_said() {
    let (mut w, air) = worker(Air { no_start: true, ..Air::default() });
    w.work(Job::On);
    assert_eq!(asked(&air), ["start", "stop"], "a half-started radio is taken down");
    assert_eq!(message(true, &lock(&w.view)), Some(NOT_STARTED));
    air.lock().unwrap().no_start = false;
    w.work(Job::On);
    assert_eq!(message(true, &lock(&w.view)), Some(NONE_FOUND));
    air.lock().unwrap().known = vec![device(A, "Buds", false, false)];
    air.lock().unwrap().refuses = true;
    w.work(Job::Join(A.into()));
    assert_eq!(message(true, &lock(&w.view)), Some(NOT_CONNECTED));
    assert_eq!(message(false, &lock(&w.view)), Some(OFF));
}

#[test]
fn the_scripts_lines_are_read() {
    let text = "DEV AA:BB:CC:DD:EE:01|yes|yes|no|My | Buds\nnoise\nDEV x|yes\nDEV AA:BB:CC:DD:EE:02|no|no|no|\n";
    let first = Device { linked: true, ..device(A, "My | Buds", true, false) };
    assert_eq!(parse(text), [first, device(B, B, false, false)]);
}

#[test]
fn the_list_has_the_paired_ones_then_the_search_and_its_finds() {
    let devices = vec![device(A, "Buds", true, true), device(B, "Studio", false, false)];
    let view = View { up: true, devices, ..View::default() };
    let all = [Row::Power, Row::Device(A.into()), Row::Search, Row::Device(B.into())];
    assert_eq!(rows(true, &view), all);
    assert_eq!(rows(false, &view), [Row::Power]);
    let said: Vec<_> = all.iter().map(|r| line(r, true, &view)).map(|l| (l.label, l.value)).collect();
    let said: Vec<_> = said.iter().map(|(l, v)| (l.as_str(), v.as_deref())).collect();
    assert_eq!(
        said,
        [("Bluetooth", Some("On")), ("Buds", Some("Connected")), ("Search for a Headset", None), ("Studio", None)]
    );
    assert_eq!(page_rows(&view, A), [PageRow::Status, PageRow::Leave, PageRow::Forget]);
    assert_eq!(page_rows(&view, B), [PageRow::Status, PageRow::Join, PageRow::Forget]);
}

#[test]
fn only_a_console_that_says_so_has_the_radio() {
    assert!(present(Some("1")));
    assert!(!present(Some("0")) && !present(None));
}
