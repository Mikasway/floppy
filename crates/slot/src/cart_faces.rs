use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slot_gfx::{Compositor, TexId};
use slot_store::{Cart, Platform};
use slot_ui::{case_inside, cart_face_with, cart_interior, shows_interior, CartFace};

use crate::app::{App, FaceWant};
use crate::label_cache::{cd_print, label_art};

const WORKERS: usize = 2;

/// The longest one frame waits for the on-screen faces before it is drawn without the rest. No
/// later frame waits while one of those is on screen: they show when they land.
const ON_SCREEN_WAIT: Duration = Duration::from_secs(1);

type Key = (usize, usize);

/// A cart's face and, for a clear GBA cart, the game-coloured inside it is drawn over; for a PC
/// game's CD case, what it holds.
type Built = (Key, CartFace, Option<CartFace>);

#[derive(Default)]
struct Queue {
    jobs: VecDeque<(Key, Cart)>,
    closed: bool,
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
    /// The carts still being built that a frame was drawn without: no later frame waits for them.
    late: HashMap<Key, Cart>,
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
            late: HashMap::new(),
            free: Vec::new(),
        }
    }

    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        self.free.extend(app.shed_faces());
        while let Ok((key, face, interior)) = self.built.try_recv() {
            self.place(app, compositor, key, face, interior);
        }
        self.ask(app);
        let mut waiting: Vec<Key> = self
            .asked
            .iter()
            .filter(|w| w.on_screen)
            .map(|w| (w.shelf, w.index))
            .collect();
        let late = |k: &Key| self.late.get(k).is_some_and(|c| app.face_cart(k.0, k.1) == Some(c));
        let wait = match waiting.iter().any(late) {
            true => Duration::ZERO,
            false => ON_SCREEN_WAIT,
        };
        let by = Instant::now() + wait;
        while !waiting.is_empty() {
            let Some((key, face, interior)) = next_on_screen(&self.built, by) else {
                let cart = |k: Key| Some((k, app.face_cart(k.0, k.1)?.clone()));
                self.late.extend(waiting.into_iter().filter_map(cart));
                return;
            };
            if self.place(app, compositor, key, face, interior) {
                waiting.retain(|k| *k != key);
            } else {
                self.ask(app);
            }
        }
    }

    fn ask(&mut self, app: &App) {
        let wants = app.face_wants();
        if wants != self.asked {
            self.requeue(app, &wants);
            self.asked = wants;
        }
        self.late.retain(|k, _| self.building.carts.contains_key(k));
    }

    fn requeue(&mut self, app: &App, wants: &[FaceWant]) {
        let (lock, wake) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        for (key, _) in queue.jobs.drain(..) {
            self.building.unqueue(key);
        }
        for w in wants {
            let key = (w.shelf, w.index);
            if let Some(cart) = app.face_cart(w.shelf, w.index) {
                if self.building.start(key, cart) {
                    queue.jobs.push_back((key, cart.clone()));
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

    /// Whether the face was still the one its cart needs.
    fn place(
        &mut self,
        app: &mut App,
        compositor: &mut Compositor,
        key: Key,
        face: CartFace,
        interior: Option<CartFace>,
    ) -> bool {
        let asked = self.asked.len();
        self.asked.retain(|w| (w.shelf, w.index) != key);
        let wanted = self.asked.len() < asked;
        let fresh = self.building.finish(key, app.face_cart(key.0, key.1));
        if fresh || !wanted {
            self.late.remove(&key);
        }
        if !fresh {
            return false;
        }
        let tex = self.texture(compositor, &face);
        self.free.extend(app.set_cart_face(key.0, key.1, tex));
        if let Some(interior) = interior {
            let tex = self.texture(compositor, &interior);
            self.free.extend(app.set_cart_interior(key.0, key.1, tex));
        }
        true
    }
}

impl Drop for CartFaces {
    fn drop(&mut self) {
        let (lock, wake) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        wake.notify_all();
    }
}

/// The next built face, or `None` once `by` has passed or the workers are gone. A face that
/// lands later is taken by a later frame.
fn next_on_screen(built: &Receiver<Built>, by: Instant) -> Option<Built> {
    built
        .recv_timeout(by.saturating_duration_since(Instant::now()))
        .ok()
}

fn work(queue: &Shared, outbox: &Sender<Built>, root: &Path) {
    let (lock, wake) = &**queue;
    loop {
        let (key, cart) = {
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if q.closed {
                    return;
                }
                if let Some(job) = q.jobs.pop_front() {
                    break job;
                }
                q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        slot_store::header_index::verify(&cart.rom);
        let face = cart_face_with(&cart, label_art(root, &cart));
        let interior = match cart.platform {
            Platform::Port => Some(case_inside(&cart, &face, cd_print(root, &cart))),
            _ => shows_interior(&cart).then(|| cart_interior(&cart)),
        };
        if outbox.send((key, face, interior)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let (outbox, built) = mpsc::channel();
            Bench {
                faces: CartFaces {
                    queue: Arc::default(),
                    built,
                    building: Building::default(),
                    asked: Vec::new(),
                    late: HashMap::new(),
                    free: Vec::new(),
                },
                outbox,
                compositor: Compositor::new(&NoScreen).unwrap(),
            }
        }

        /// Draws one frame, and says whether it was held up.
        fn frame(&mut self, app: &mut App) -> bool {
            let start = Instant::now();
            self.faces.sync(app, &mut self.compositor);
            start.elapsed() > ON_SCREEN_WAIT / 2
        }

        /// Draws one frame while a worker builds these faces.
        fn frame_building(&mut self, app: &mut App, keys: &[Key]) -> bool {
            let (keys, outbox) = (keys.to_vec(), self.outbox.clone());
            let worker = thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                for key in keys {
                    outbox.send((key, face(), None)).unwrap();
                }
            });
            let held = self.frame(app);
            worker.join().unwrap();
            held
        }
    }

    fn library(gba: usize, gb: usize) -> App {
        let named = |platform, n: usize| Cart {
            platform,
            ..cart(&format!("G{n:04}"))
        };
        let gba = (0..gba).map(|n| named(Platform::Gba, n));
        App::new(gba.chain((0..gb).map(|n| named(Platform::Gb, n))).collect())
    }

    fn missing(app: &App) -> Vec<Key> {
        let wants = app.face_wants();
        let seen = wants.iter().filter(|w| w.on_screen);
        seen.map(|w| (w.shelf, w.index)).collect()
    }

    fn right(app: &mut App) {
        app.apply(slot_input::Action::ShelfRight);
        app.apply(slot_input::Action::GbaUp(slot_input::Btn::Right));
    }

    fn left(app: &mut App) {
        app.apply(slot_input::Action::ShelfLeft);
        app.apply(slot_input::Action::GbaUp(slot_input::Btn::Left));
    }

    /// Twenty carts along, too far for the row left behind to be still asked for.
    fn jump(app: &mut App, step: fn(&mut App)) {
        (0..20).for_each(|_| step(app));
    }

    /// `library(gba, 0)` once the first cart's label has come.
    fn relabelled(gba: usize) -> App {
        let named = |n: usize| Cart {
            label: (n == 0).then(|| "new.png".into()),
            ..cart(&format!("G{n:04}"))
        };
        App::new((0..gba).map(named).collect())
    }

    #[test]
    fn a_face_that_never_lands_holds_up_one_frame_and_not_each_one() {
        let (mut b, mut app) = (Bench::new(), library(1, 0));
        let held: Vec<bool> = (0..4).map(|_| b.frame(&mut app)).collect();
        assert_eq!(held, [true, false, false, false]);
    }

    #[test]
    fn a_late_face_shows_as_soon_as_it_lands() {
        let (mut b, mut app) = (Bench::new(), library(20, 0));
        let seen = missing(&app);
        assert!(b.frame_building(&mut app, &seen[1..]));
        assert_eq!(missing(&app), seen[..1], "the others show without it");
        b.outbox.send((seen[0], face(), None)).unwrap();
        assert!(!b.frame(&mut app));
        assert!(missing(&app).is_empty());
    }

    #[test]
    fn faces_built_in_time_show_in_the_very_frame_that_asks_for_them() {
        let (mut b, mut app) = (Bench::new(), library(20, 0));
        let seen = missing(&app);
        assert!(!b.frame_building(&mut app, &seen), "held up with every face there");
        assert!(missing(&app).is_empty());
    }

    #[test]
    fn a_row_scrolled_past_faces_that_never_land_is_held_up_once() {
        for step in [right as fn(&mut App), left] {
            for carts in [40, 5] {
                let (mut b, mut app) = (Bench::new(), library(carts, 0));
                let mut held = vec![b.frame(&mut app)];
                for _ in 0..16 {
                    step(&mut app);
                    held.push(b.frame(&mut app));
                }
                let held: Vec<usize> = (0..held.len()).filter(|n| held[*n]).collect();
                assert_eq!(held, [0], "a shelf of {carts}");
            }
        }
    }

    #[test]
    fn a_row_left_unbuilt_is_waited_for_when_it_comes_back() {
        let (mut b, mut app) = (Bench::new(), library(40, 0));
        assert!(b.frame(&mut app));
        jump(&mut app, right);
        b.frame(&mut app);
        jump(&mut app, left);
        let seen = missing(&app);
        assert_eq!(seen.len(), 7);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the row came in without its faces");
    }

    #[test]
    fn a_cart_whose_worker_died_holds_nothing_up_when_it_comes_back() {
        let (mut b, mut app) = (Bench::new(), library(40, 0));
        assert!(b.frame(&mut app));
        let taken = b.faces.queue.0.lock().unwrap().jobs.pop_front();
        assert_eq!(taken.map(|(key, _)| key), Some(missing(&app)[0]));
        jump(&mut app, right);
        b.frame(&mut app);
        jump(&mut app, left);
        assert!(!b.frame(&mut app));
    }

    #[test]
    fn a_late_face_that_landed_and_was_shed_is_waited_for_again() {
        let (mut b, mut app) = (Bench::new(), library(40, 0));
        let seen = missing(&app);
        assert!(b.frame(&mut app));
        b.frame_building(&mut app, &seen);
        b.frame(&mut app);
        assert!(missing(&app).is_empty());
        jump(&mut app, right);
        b.frame(&mut app);
        jump(&mut app, left);
        assert_eq!(missing(&app), seen, "the faces were not shed");
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the row came in without its faces");
    }

    #[test]
    fn a_late_face_that_landed_is_waited_for_again_once_the_shelf_is_reloaded() {
        let (mut b, mut app) = (Bench::new(), library(1, 0));
        let seen = missing(&app);
        assert!(b.frame(&mut app));
        b.outbox.send((seen[0], face(), None)).unwrap();
        b.frame(&mut app);
        assert!(missing(&app).is_empty());
        let mut app = library(1, 0);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the cart came in without its face");
    }

    #[test]
    fn the_face_of_the_old_label_does_not_make_a_late_cart_wait_twice() {
        let (mut b, mut old) = (Bench::new(), library(1, 0));
        let key = missing(&old)[0];
        assert!(b.frame(&mut old));
        let mut new = relabelled(1);
        assert!(b.frame(&mut new), "a new label is waited for");
        b.outbox.send((key, face(), None)).unwrap();
        assert!(!b.frame(&mut new));
        assert_eq!(missing(&new), [key], "the old label's face was shown");
        b.outbox.send((key, face(), None)).unwrap();
        b.frame(&mut new);
        assert!(missing(&new).is_empty());
    }

    /// A late cart whose old label's face is still with a worker, on the shelf with its new label.
    fn late_under_an_old_label(gba: usize, faces_held: bool) -> (Bench, App, Key) {
        let (mut b, mut old, mut new) = (Bench::new(), library(gba, 0), relabelled(gba));
        let key = missing(&old)[0];
        if faces_held {
            for app in [&mut old, &mut new] {
                for n in 1..gba {
                    app.set_cart_face(key.0, n, TexId::from_raw(1));
                }
            }
        }
        assert!(b.frame(&mut old));
        b.faces.queue.0.lock().unwrap().jobs.pop_front();
        assert_eq!(b.frame(&mut new), faces_held, "waited for unless its row is late too");
        (b, new, key)
    }

    #[test]
    fn a_late_cart_whose_old_face_lands_off_the_screen_is_waited_for_when_it_comes_back() {
        let (mut b, mut app, key) = late_under_an_old_label(40, false);
        jump(&mut app, right);
        b.frame(&mut app);
        b.outbox.send((key, face(), None)).unwrap();
        b.frame(&mut app);
        jump(&mut app, left);
        let seen = missing(&app);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the row came in without its faces");
    }

    #[test]
    fn a_late_cart_whose_old_face_lands_as_it_comes_back_is_waited_for() {
        let (mut b, mut app, key) = late_under_an_old_label(40, false);
        jump(&mut app, right);
        b.frame(&mut app);
        b.outbox.send((key, face(), None)).unwrap();
        jump(&mut app, left);
        let seen = missing(&app);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the row came in without its faces");
    }

    #[test]
    fn a_late_cart_whose_old_face_lands_as_it_leaves_is_waited_for_when_it_comes_back() {
        let (mut b, mut app, key) = late_under_an_old_label(22, true);
        b.outbox.send((key, face(), None)).unwrap();
        (0..11).for_each(|_| right(&mut app));
        assert!(app.face_wants().is_empty(), "a face is asked for: {:?}", missing(&app));
        b.frame(&mut app);
        (0..11).for_each(|_| left(&mut app));
        assert_eq!(missing(&app), [key]);
        b.frame_building(&mut app, &[key]);
        assert!(missing(&app).is_empty(), "the cart came in without its face");
    }

    #[test]
    fn a_late_face_landing_while_another_row_is_waited_for_is_waited_for_after_a_reload() {
        let (mut b, mut app) = (Bench::new(), library(40, 0));
        let seen = missing(&app);
        assert!(b.frame_building(&mut app, &seen[1..]));
        (0..4).for_each(|_| right(&mut app));
        let landing = [&seen[..1], &missing(&app)].concat();
        b.frame_building(&mut app, &landing);
        assert!(missing(&app).is_empty(), "the row came in without its faces");
        let mut app = library(40, 0);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the reloaded row came in without its faces");
    }

    #[test]
    fn a_frame_handed_the_face_of_the_old_label_waits_on_for_the_new_one() {
        let (mut b, mut old) = (Bench::new(), library(1, 0));
        let key = missing(&old)[0];
        assert!(b.frame(&mut old));
        let mut new = relabelled(1);
        b.frame_building(&mut new, &[key, key]);
        assert!(missing(&new).is_empty(), "the cart came in without its face");
    }

    #[test]
    fn coming_back_to_a_late_cart_holds_nothing_up() {
        let (mut b, mut app) = (Bench::new(), library(40, 0));
        let late = missing(&app)[0];
        let ahead: Vec<Key> = app.face_wants().iter().map(|w| (w.shelf, w.index)).collect();
        assert!(b.frame_building(&mut app, &ahead[1..]));
        for _ in 0..4 {
            right(&mut app);
        }
        b.frame(&mut app);
        assert!(missing(&app).is_empty(), "the late cart is off the screen");
        for _ in 0..4 {
            left(&mut app);
        }
        assert_eq!(missing(&app), [late]);
        assert!(!b.frame(&mut app));
    }

    #[test]
    fn a_late_cart_does_not_cost_another_console_its_faces() {
        let (mut b, mut app) = (Bench::new(), library(1, 1));
        let late = missing(&app);
        assert!(b.frame(&mut app));
        app.apply(slot_input::Action::NextShelf);
        let seen = missing(&app);
        assert_ne!(seen, late);
        b.frame_building(&mut app, &seen);
        assert!(missing(&app).is_empty(), "the other console's cart came in without its face");
        app.apply(slot_input::Action::PreviousShelf);
        assert_eq!(missing(&app), late);
        assert!(!b.frame(&mut app), "back on the console of the late cart");
    }

    #[test]
    fn a_new_cart_in_a_late_carts_place_is_waited_for() {
        let (mut b, mut old) = (Bench::new(), library(1, 0));
        assert!(b.frame(&mut old));
        assert!(!b.frame(&mut old));
        let mut new = App::new(vec![cart("Another")]);
        assert_eq!(missing(&new), missing(&old));
        assert!(b.frame(&mut new));
    }
}
