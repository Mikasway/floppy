use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slot_gfx::{Compositor, TexId};
use slot_store::Cart;
use slot_ui::CartFace;

use crate::app::{App, FaceWant};
use crate::cart_build::build;

const WORKERS: usize = 2;

/// Reserve the blocking warm-up for boot, before the first frame and input.
const BOOT_WAIT: Duration = Duration::from_secs(1);
/// Preparing cart textures can also be expensive on the render thread.
const BUILT_PER_FRAME: usize = 2;

pub(crate) type Key = (usize, usize);

/// A cart's face and, for a clear GBA cart, the game-coloured inside it is drawn over; for the CD
/// case in front, what it holds.
pub(crate) type Built = (Key, CartFace, Option<CartFace>);

#[derive(Default)]
struct Queue {
    /// With whether the game's case is about to open.
    jobs: VecDeque<(Key, Cart, bool)>,
    /// A worker draws what a case holds.
    opening: bool,
    closed: bool,
}

impl Queue {
    /// The next job. What a case holds takes a while: one worker at a time draws it, so that
    /// another is there for the pictures.
    fn next(&mut self) -> Option<(Key, Cart, bool)> {
        let at = self.jobs.iter().position(|(.., opens)| !opens || !self.opening)?;
        let job = self.jobs.remove(at)?;
        self.opening |= job.2;
        Some(job)
    }
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

#[derive(Default)]
struct Building {
    carts: HashMap<Key, Cart>,
    outdated: HashSet<Key>,
}

impl Building {
    fn start(&mut self, key: Key, cart: &Cart) -> bool {
        match self.carts.get(&key) {
            None => {
                self.carts.insert(key, cart.clone());
                true
            }
            Some(building) => {
                if building != cart {
                    self.outdated.insert(key);
                }
                false
            }
        }
    }

    fn unqueue(&mut self, key: Key) {
        self.carts.remove(&key);
        self.outdated.remove(&key);
    }

    fn finish(&mut self, key: Key, seated: Option<&Cart>) -> bool {
        let built = self.carts.remove(&key);
        !self.outdated.remove(&key) && built.as_ref() == seated
    }
}

pub struct CartFaces {
    queue: Shared,
    built: Receiver<Built>,
    building: Building,
    asked: Vec<FaceWant>,
    free: Vec<TexId>,
}

impl CartFaces {
    pub fn spawn(root: PathBuf) -> Self {
        let queue: Shared = Arc::default();
        let (outbox, built) = mpsc::channel();
        for n in 0..WORKERS {
            let (queue, outbox, root) = (queue.clone(), outbox.clone(), root.clone());
            let spawned = thread::Builder::new()
                .name(format!("slot-carts-{n}"))
                .spawn(move || work(&queue, &outbox, &root));
            if let Err(e) = spawned {
                eprintln!("slot: cart faces: worker thread failed to start: {e}");
            }
        }
        CartFaces {
            queue,
            built,
            building: Building::default(),
            asked: Vec::new(),
            free: Vec::new(),
        }
    }

    /// No worker behind them: a face lands when the test sends it.
    #[cfg(test)]
    pub(crate) fn by_hand() -> (Self, Sender<Built>) {
        let (outbox, built) = mpsc::channel();
        let faces = CartFaces {
            queue: Arc::default(),
            built,
            building: Building::default(),
            asked: Vec::new(),
            free: Vec::new(),
        };
        (faces, outbox)
    }

    pub fn prime(&mut self, app: &mut App, compositor: &mut Compositor) {
        self.ask(app);
        let deadline = Instant::now() + BOOT_WAIT;
        while self.asked.iter().any(|want| want.on_screen) {
            let Some(built) = next_on_screen(&self.built, deadline) else {
                break;
            };
            self.place(app, compositor, built);
            self.ask(app);
        }
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        self.free.extend(app.shed_faces());
        self.ask(app);
        // Keep the shelf moving with its existing placeholder faces. Neither decoding nor a
        // burst of completed textures should hold up input or the next frame.
        for _ in 0..BUILT_PER_FRAME {
            let Ok(built) = self.built.try_recv() else {
                break;
            };
            self.place(app, compositor, built);
        }
    }

    fn ask(&mut self, app: &App) {
        let wants = app.face_wants();
        if wants != self.asked {
            self.requeue(app, &wants);
            self.asked = wants;
        }
    }

    fn requeue(&mut self, app: &App, wants: &[FaceWant]) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        for (key, ..) in queue.jobs.drain(..) {
            self.building.unqueue(key);
        }
        for w in wants {
            let key = (w.shelf, w.index);
            if let Some(cart) = app.face_cart(w.shelf, w.index) {
                if self.building.start(key, cart) {
                    queue.jobs.push_back((key, cart.clone(), w.opens));
                }
            }
        }
        wake.notify_all();
    }

    fn texture(&mut self, compositor: &mut Compositor, face: &CartFace) -> TexId {
        match self.free.pop() {
            Some(tex) => {
                compositor.update_texture(tex, face.w, face.h, &face.rgba);
                tex
            }
            None => compositor.create_texture(face.w, face.h, &face.rgba),
        }
    }

    fn place(&mut self, app: &mut App, compositor: &mut Compositor, (key, face, interior): Built) {
        let asked = self.asked.len();
        self.asked.retain(|w| (w.shelf, w.index) != key);
        let fresh = self.building.finish(key, app.face_cart(key.0, key.1));
        if !fresh || self.asked.len() == asked {
            return;
        }
        let tex = self.texture(compositor, &face);
        self.free.extend(app.set_cart_face(key.0, key.1, tex));
        // The inside goes with its face: that of the last shell does not outlive it.
        self.free.extend(app.take_cart_interior(key.0, key.1));
        if let Some(interior) = interior {
            let tex = self.texture(compositor, &interior);
            app.set_cart_interior(key.0, key.1, tex);
        }
    }
}

impl Drop for CartFaces {
    fn drop(&mut self) {
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        wake.notify_all();
    }
}

/// Waits only during startup. The first regular frame takes any late faces as they arrive.
fn next_on_screen(built: &Receiver<Built>, by: Instant) -> Option<Built> {
    #[cfg(test)]
    tests::WAITS.set(tests::WAITS.get() + 1);
    built
        .recv_timeout(by.saturating_duration_since(Instant::now()))
        .ok()
}

fn work(queue: &Shared, outbox: &Sender<Built>, root: &Path) {
    let (lock, wake) = &**queue;
    loop {
        let (key, cart, opens) = {
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if q.closed {
                    return;
                }
                if let Some(job) = q.next() {
                    break job;
                }
                q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let (face, interior) = build(root, &cart, opens);
        if opens {
            lock.lock().unwrap_or_else(|e| e.into_inner()).opening = false;
            wake.notify_one();
        }
        if outbox.send((key, face, interior)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::Platform;

    thread_local! {
        /// How many times this thread waited for a worker, in `next_on_screen`, the one place that
        /// may: a frame never does. Any other wait would hang the frames of these tests.
        pub(super) static WAITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn cart(stem: &str) -> Cart {
        Cart {
            platform: Platform::Gba,
            stem: stem.into(),
            rom: "a.gba".into(),
            label: None,
            title: stem.into(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        }
    }

    fn face() -> CartFace {
        CartFace {
            w: 1,
            h: 1,
            rgba: vec![0; 4],
        }
    }

    #[test]
    fn a_frame_waits_for_an_on_screen_face_only_so_long() {
        let (outbox, built) = mpsc::channel::<Built>();
        let (done, waited) = mpsc::channel();
        thread::spawn(move || {
            let by = Instant::now() + Duration::from_millis(50);
            done.send(next_on_screen(&built, by).is_none()).unwrap();
        });
        assert_eq!(
            waited.recv_timeout(Duration::from_secs(5)),
            Ok(true),
            "the frame was still waiting for a face nobody built"
        );
        drop(outbox);
    }

    #[test]
    fn an_on_screen_face_built_in_time_is_handed_over() {
        let (outbox, built) = mpsc::channel::<Built>();
        let late = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            outbox.send(((0, 3), face(), None)).unwrap();
            outbox
        });
        let by = Instant::now() + Duration::from_secs(5);
        let landed = next_on_screen(&built, by).map(|(key, _, _)| key);
        assert_eq!(landed, Some((0, 3)));
        drop(late.join());
    }

    #[test]
    fn a_frame_stops_waiting_once_the_workers_are_gone() {
        let (outbox, built) = mpsc::channel::<Built>();
        drop(outbox);
        assert!(next_on_screen(&built, Instant::now() + Duration::from_secs(5)).is_none());
    }

    #[test]
    fn a_face_built_from_an_old_cart_is_thrown_away() {
        let mut b = Building::default();
        let old = cart("A");
        let mut new = old.clone();
        new.label = Some("new.png".into());
        assert!(b.start((0, 0), &old));
        assert!(!b.start((0, 0), &new));
        assert!(!b.finish((0, 0), Some(&new)));
        assert!(b.start((0, 0), &new));
        assert!(b.finish((0, 0), Some(&new)));
    }

    #[test]
    fn the_same_cart_asked_twice_builds_once_and_lands() {
        let mut b = Building::default();
        assert!(b.start((0, 0), &cart("A")));
        assert!(!b.start((0, 0), &cart("A")));
        assert!(b.finish((0, 0), Some(&cart("A"))));
    }

    #[test]
    fn a_face_whose_seat_now_holds_another_cart_is_thrown_away() {
        let mut b = Building::default();
        assert!(b.start((3, 0), &cart("A")));
        assert!(!b.finish((3, 0), Some(&cart("B"))));
        assert!(b.start((3, 1), &cart("A")));
        assert!(!b.finish((3, 1), None));
    }

    /// A graphics driver that draws nothing and says yes to everything.
    struct NoScreen;

    extern "system" fn nothing() -> usize {
        0
    }

    extern "system" fn yes(_: u32, _: u32, out: *mut i32) {
        unsafe { *out = 1 };
    }

    extern "system" fn complete() -> u32 {
        0x8CD5
    }

    impl slot_gfx::Surface for NoScreen {
        fn make_current(&mut self) -> Result<(), slot_gfx::GfxError> {
            Ok(())
        }
        fn window_size(&self) -> (u32, u32) {
            (slot_gfx::OUT_W, slot_gfx::OUT_H)
        }
        fn swap(&mut self) -> Result<(), slot_gfx::GfxError> {
            Ok(())
        }
        fn proc_address(&self, name: &str) -> *const std::ffi::c_void {
            match name {
                "glGetShaderiv" | "glGetProgramiv" => yes as *const std::ffi::c_void,
                "glCheckFramebufferStatus" => complete as *const std::ffi::c_void,
                _ => nothing as *const std::ffi::c_void,
            }
        }
    }

    /// The shelf's faces with no worker behind them: a face lands when the test sends it.
    struct Bench {
        faces: CartFaces,
        outbox: Sender<Built>,
        compositor: Compositor,
    }

    impl Bench {
        fn new() -> Self {
            let (faces, outbox) = CartFaces::by_hand();
            Bench { faces, outbox, compositor: Compositor::new(&NoScreen).unwrap() }
        }

        fn frame(&mut self, app: &mut App) {
            let before = WAITS.get();
            self.faces.sync(app, &mut self.compositor);
            assert_eq!(WAITS.get(), before, "a frame waited for a worker");
        }

        /// Frames until nothing more lands.
        fn frames(&mut self, app: &mut App) {
            (0..40).for_each(|_| self.frame(app));
        }

        /// A worker takes the next cart asked for, and has not drawn it yet.
        fn take_job(&self) -> Option<Key> {
            self.faces.queue.0.lock().unwrap().jobs.pop_front().map(|(key, ..)| key)
        }

        /// The workers draw all that is asked for.
        fn build_all(&mut self, app: &mut App) {
            self.frame(app);
            while let Some(key) = self.take_job() {
                self.land(key);
            }
            self.frames(app);
        }

        fn land(&self, key: Key) {
            self.outbox.send((key, face(), None)).unwrap();
        }
    }

    fn library(platform: Platform, count: usize) -> App {
        App::new(
            (0..count)
                .map(|n| Cart {
                    platform,
                    ..cart(&format!("G{n:04}"))
                })
                .collect(),
        )
    }

    fn missing(app: &App) -> Vec<Key> {
        app.face_wants()
            .iter()
            .filter(|w| w.on_screen)
            .map(|w| (w.shelf, w.index))
            .collect()
    }

    #[test]
    fn pending_faces_do_not_hold_live_frames_on_cartridge_or_disc_shelves() {
        use slot_input::{Action, Btn};
        for platform in [Platform::Gba, Platform::Ps1, Platform::Psp] {
            let (mut bench, mut app) = (Bench::new(), library(platform, 60));
            for (step, key) in [
                (Action::ShelfLeft, Btn::Left),
                (Action::ShelfRight, Btn::Right),
            ] {
                for _ in 0..20 {
                    app.apply(step);
                    app.apply(Action::GbaUp(key));
                    bench.frame(&mut app);
                }
            }
            assert!(
                !missing(&app).is_empty(),
                "the test never lets a worker finish"
            );
        }
    }

    #[test]
    fn uploads_are_bounded_and_the_remaining_faces_land_in_the_following_frames() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Psp, 25));
        bench.frame(&mut app);
        let visible = missing(&app);
        assert!(visible.len() > BUILT_PER_FRAME);
        for &key in &visible {
            bench.land(key);
        }
        bench.frame(&mut app);
        assert_eq!(missing(&app), visible[BUILT_PER_FRAME..]);
        for _ in 0..visible.len().div_ceil(BUILT_PER_FRAME) {
            bench.frame(&mut app);
        }
        assert!(missing(&app).is_empty());
    }

    #[test]
    fn a_worker_finishing_after_a_label_change_cannot_show_the_old_face() {
        let (mut bench, mut old) = (Bench::new(), library(Platform::Gba, 1));
        let key = missing(&old)[0];
        bench.frame(&mut old);
        // The worker has the old request. Leave the new one unbuilt.
        assert_eq!(
            bench
                .faces
                .queue
                .0
                .lock()
                .unwrap()
                .jobs
                .pop_front()
                .unwrap()
                .0,
            key
        );
        let mut replacement = cart("G0000");
        replacement.label = Some("new.png".into());
        let mut app = App::new(vec![replacement]);
        bench.land(key);
        bench.frame(&mut app);
        assert_eq!(missing(&app), [key]);
        bench.frame(&mut app);
        bench.land(key);
        bench.frame(&mut app);
        assert!(missing(&app).is_empty());
    }

    /// A game started at once, before the pictures around it: its case has to open.
    #[test]
    fn a_case_on_its_way_to_the_slot_is_drawn_before_the_pictures() {
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("Games/PS1");
        std::fs::create_dir_all(&games).unwrap();
        (0..9).for_each(|n| std::fs::write(games.join(format!("G{n}.iso")), [0; 0x9000]).unwrap());
        ["System", "Config"].iter().for_each(|dir| std::fs::create_dir_all(d.path().join(dir)).unwrap());
        slot_store::write_slot_state(d.path(), &slot_store::SlotState { clock_set: true, ..Default::default() }).unwrap();
        let mut app = App::boot(d.path());
        assert!(app.face_wants().iter().all(|w| !w.opens));
        app.apply(slot_input::Action::Insert);
        let first = app.face_wants()[0];
        assert_eq!((first.index, first.opens, first.on_screen), (app.shelf().index, true, true));
    }

    #[test]
    fn a_worker_is_always_left_for_the_pictures() {
        let mut queue = Queue::default();
        queue.jobs.extend([((0, 0), cart("A"), true), ((0, 1), cart("B"), true), ((0, 2), cart("C"), false)]);
        let mut next = || queue.next().map(|(key, ..)| key);
        assert_eq!((next(), next(), next()), (Some((0, 0)), Some((0, 2)), None));
        queue.opening = false;
        assert_eq!(queue.next().map(|(key, ..)| key), Some((0, 1)));
    }

    /// What a case holds is big: one game has it at a time, the one that can go in the slot.
    #[test]
    fn only_the_game_in_front_has_what_its_case_holds() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Ps1, 20));
        let settle = |bench: &mut Bench, app: &mut App| {
            for _ in 0..60 {
                app.update(1.0 / 60.0);
            }
            bench.frame(app);
            loop {
                let job = bench.faces.queue.0.lock().unwrap().jobs.pop_front();
                let Some((key, _, opens)) = job else { break };
                bench.outbox.send((key, face(), opens.then(face))).unwrap();
                bench.frames(app);
            }
            assert!(app.face_wants().is_empty(), "asked for again");
            let holds = |i: &usize| app.shelf().holds_inside(*i);
            (0..20).filter(holds).collect::<Vec<_>>()
        };
        assert_eq!(settle(&mut bench, &mut app), [app.shelf().index]);
        walk(&mut app, &mut bench, 3);
        assert_eq!(settle(&mut bench, &mut app), [app.shelf().index]);
    }

    fn walk(app: &mut App, bench: &mut Bench, by: i32) {
        use slot_input::{Action, Btn};
        for _ in 0..by.abs() {
            let (step, key) = match by > 0 {
                true => (Action::ShelfRight, Btn::Right),
                false => (Action::ShelfLeft, Btn::Left),
            };
            app.apply(step);
            app.apply(Action::GbaUp(key));
            bench.frame(app);
        }
    }

    #[test]
    fn one_face_that_never_lands_keeps_none_of_the_others_back() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Gba, 40));
        bench.frame(&mut app);
        let stuck = bench.take_job().unwrap();
        bench.build_all(&mut app);
        assert_eq!(missing(&app), [stuck]);
        walk(&mut app, &mut bench, 20);
        bench.build_all(&mut app);
        assert!(missing(&app).is_empty(), "the row further on");
        walk(&mut app, &mut bench, -20);
        bench.build_all(&mut app);
        assert_eq!(missing(&app), [stuck]);
        bench.land(stuck);
        bench.frame(&mut app);
        assert!(missing(&app).is_empty(), "it shows once it lands");
    }

    #[test]
    fn a_row_left_far_behind_gives_its_faces_back_and_gets_them_again() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Gba, 60));
        bench.build_all(&mut app);
        assert!(missing(&app).is_empty());
        walk(&mut app, &mut bench, 30);
        assert!(!bench.faces.free.is_empty(), "the faces left behind are kept for ever");
        walk(&mut app, &mut bench, -30);
        assert!(!missing(&app).is_empty(), "the faces were not given back");
        bench.build_all(&mut app);
        assert!(missing(&app).is_empty());
    }

    #[test]
    fn the_old_labels_face_landing_off_the_screen_is_not_shown_when_the_cart_comes_back() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Gba, 40));
        bench.frame(&mut app);
        let key = bench.take_job().unwrap();
        let mut carts: Vec<Cart> = app.carts().cloned().collect();
        carts[key.1].label = Some("new.png".into());
        let mut app = App::new(carts);
        walk(&mut app, &mut bench, 20);
        bench.land(key);
        bench.frames(&mut app);
        walk(&mut app, &mut bench, -20);
        assert!(missing(&app).contains(&key), "the old label's face is shown");
        bench.build_all(&mut app);
        assert!(missing(&app).is_empty());
    }

    #[test]
    fn a_reloaded_shelf_gets_its_faces_again() {
        let mut bench = Bench::new();
        for _ in 0..2 {
            let mut app = library(Platform::Gba, 10);
            bench.build_all(&mut app);
            assert!(missing(&app).is_empty());
        }
    }

    fn shell(finish: slot_store::ShellFinish) -> Option<slot_store::ShellChoice> {
        Some(slot_store::ShellChoice { outline: slot_store::Outline::Auto, colour: [200, 40, 40], finish })
    }

    /// A clear cart made solid: its face stays up with its inside, then both are given back.
    #[test]
    fn a_new_shell_gives_back_the_old_face_and_its_inside_once_it_lands() {
        use slot_store::ShellFinish::{Clear, Solid};
        let mut start = cart("G");
        start.shell = shell(Clear);
        let (mut bench, mut app) = (Bench::new(), App::new(vec![start]));
        bench.frame(&mut app);
        let key = bench.take_job().unwrap();
        bench.outbox.send((key, face(), Some(face()))).unwrap();
        bench.frame(&mut app);
        assert!(missing(&app).is_empty());
        let inside = |app: &App| app.shelf().behind("G")[0].is_some();
        assert!(inside(&app));

        app.set_cart_shell(Platform::Gba, "G", shell(Solid));
        bench.frame(&mut app);
        assert!(app.shelf().face(key.1).is_some() && inside(&app), "nothing until the new one is there");
        assert!(bench.faces.free.is_empty());
        assert_eq!(bench.take_job(), Some(key));
        bench.land(key);
        bench.frame(&mut app);
        assert!(missing(&app).is_empty() && !inside(&app));
        assert_eq!(bench.faces.free.len(), 2, "the old face and its inside");
        bench.frames(&mut app);
        assert_eq!(bench.take_job(), None, "drawn again for nothing");
    }

    #[test]
    fn a_boot_face_can_land_before_the_first_frame() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Gba, 1));
        let key = missing(&app)[0];
        bench.land(key);
        bench.faces.prime(&mut app, &mut bench.compositor);
        assert!(missing(&app).is_empty());
    }
}
