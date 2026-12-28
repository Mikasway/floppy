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

    fn place(&mut self, app: &mut App, compositor: &mut Compositor, (key, face, interior): Built) {
        let asked = self.asked.len();
        self.asked.retain(|w| (w.shelf, w.index) != key);
        let fresh = self.building.finish(key, app.face_cart(key.0, key.1));
        if !fresh || self.asked.len() == asked {
            return;
        }
        let tex = self.texture(compositor, &face);
        self.free.extend(app.set_cart_face(key.0, key.1, tex));
        if let Some(interior) = interior {
            let tex = self.texture(compositor, &interior);
            self.free.extend(app.set_cart_interior(key.0, key.1, tex));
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
        let (face, interior) = build(root, &cart);
        if outbox.send((key, face, interior)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::Platform;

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
                    free: Vec::new(),
                },
                outbox,
                compositor: Compositor::new(&NoScreen).unwrap(),
            }
        }

        fn frame(&mut self, app: &mut App) {
            self.faces.sync(app, &mut self.compositor);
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
        let start = Instant::now();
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
        assert!(
            start.elapsed() < BOOT_WAIT / 2,
            "live frames waited for a worker"
        );
    }

    #[test]
    fn uploads_are_bounded_and_the_remaining_faces_land_in_the_following_frames() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Ps1, 25));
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

    #[test]
    fn a_boot_face_can_land_before_the_first_frame() {
        let (mut bench, mut app) = (Bench::new(), library(Platform::Gba, 1));
        let key = missing(&app)[0];
        bench.land(key);
        bench.faces.prime(&mut app, &mut bench.compositor);
        assert!(missing(&app).is_empty());
    }
}
