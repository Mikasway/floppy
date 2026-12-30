//! The shelf's own workers, with something going wrong on the card or in the drawing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot_gfx::{Compositor, GfxError, Surface};
use slot_store::{Cart, Platform};

use crate::app::App;
use crate::art::make::write_replacing;
use crate::cart_faces::CartFaces;

type Event = Arc<dyn Fn() + Send + Sync>;

static EVENTS: Mutex<Option<HashMap<PathBuf, Event>>> = Mutex::new(None);

/// Has `event` happen each time this cart's label is ready and its face not drawn yet.
pub(crate) fn during(cart: &Cart, event: impl Fn() + Send + Sync + 'static) {
    let mut events = EVENTS.lock().unwrap();
    let events = events.get_or_insert_default();
    events.insert(cart.rom.clone(), Arc::new(event));
}

pub(crate) fn meanwhile(cart: &Cart) {
    let events = EVENTS.lock().unwrap();
    let event = events.as_ref().and_then(|e| e.get(&cart.rom)).cloned();
    drop(events);
    if let Some(event) = event {
        event();
    }
}

/// A graphics driver that draws nothing and says yes to everything.
pub(crate) struct NoScreen;

extern "system" fn nothing() -> usize {
    0
}

extern "system" fn yes(_: u32, _: u32, out: *mut i32) {
    unsafe { *out = 1 };
}

extern "system" fn complete() -> u32 {
    0x8CD5
}

impl Surface for NoScreen {
    fn make_current(&mut self) -> Result<(), GfxError> {
        Ok(())
    }
    fn window_size(&self) -> (u32, u32) {
        (slot_gfx::OUT_W, slot_gfx::OUT_H)
    }
    fn swap(&mut self) -> Result<(), GfxError> {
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

pub(crate) fn png_of((w, h): (u32, u32)) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| [(i % w) as u8, (i / w) as u8, 90])
        .collect();
    e.write_header().unwrap().write_image_data(&px).unwrap();
    out
}

pub(crate) fn cart(root: &Path, platform: Platform, n: usize, label: Option<(u32, u32)>) -> Cart {
    let stem = format!("G{n}");
    let label = label.map(|size| {
        let path = root.join("Labels").join(platform.dir_name());
        std::fs::create_dir_all(&path).unwrap();
        let path = path.join(format!("{stem}.png"));
        std::fs::write(&path, png_of(size)).unwrap();
        path
    });
    Cart {
        platform,
        rom: root.join(format!("{stem}.rom")),
        label,
        title: stem.clone(),
        stem,
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// The picture of `cart` is replaced by one of another shape, once.
pub(crate) fn replaced_once(cart: &Cart, size: (u32, u32)) {
    let (label, png) = (cart.label.clone().unwrap(), png_of(size));
    let done = AtomicUsize::new(0);
    during(cart, move || {
        if done.fetch_add(1, Ordering::SeqCst) == 0 {
            write_replacing(&label, &png).unwrap();
        }
    });
}

/// Draws the shelf until every face on screen is there, or for thirty seconds. Gives those missing.
fn missing(root: &Path, carts: Vec<Cart>) -> usize {
    let mut app = App::new(carts);
    let mut compositor = Compositor::new(&NoScreen).unwrap();
    let mut faces = CartFaces::spawn(root.to_path_buf());
    let from = Instant::now();
    loop {
        faces.sync(&mut app, &mut compositor);
        let left = app.face_wants().iter().filter(|w| w.on_screen).count();
        if left == 0 || from.elapsed() > Duration::from_secs(30) {
            return left;
        }
    }
}

/// Five carts, whose first `hit` get a picture of another shape while they are drawn.
fn shelf(platform: Platform, old: (u32, u32), new: (u32, u32), hit: usize) -> usize {
    let d = tempfile::tempdir().unwrap();
    let carts: Vec<Cart> = (0..5)
        .map(|n| cart(d.path(), platform, n, (n < hit).then_some(old)))
        .collect();
    for c in &carts[..hit] {
        replaced_once(c, new);
    }
    missing(d.path(), carts)
}

#[test]
fn a_label_replaced_by_another_shape_costs_no_face() {
    let snes = (Platform::Snes, (600, 257), (600, 209));
    let nes = (Platform::Nes, (365, 600), (600, 288));
    let md = (Platform::Md, (600, 500), (600, 450));
    for (platform, a, b) in [snes, nes, md] {
        assert_eq!(shelf(platform, a, b, 1), 0, "{platform:?} {a:?} to {b:?}");
        assert_eq!(shelf(platform, b, a, 1), 0, "{platform:?} {b:?} to {a:?}");
    }
}

#[test]
fn labels_replaced_under_every_worker_cost_no_face() {
    assert_eq!(shelf(Platform::Snes, (600, 257), (600, 209), 4), 0);
}

#[test]
fn carts_whose_drawing_always_fails_cost_the_others_nothing_and_are_not_tried_for_ever() {
    let d = tempfile::tempdir().unwrap();
    let carts: Vec<Cart> = (0..5).map(|n| cart(d.path(), Platform::Gba, n, None)).collect();
    let tries = Arc::new(AtomicUsize::new(0));
    for c in &carts[..3] {
        let tries = tries.clone();
        during(c, move || {
            tries.fetch_add(1, Ordering::SeqCst);
            panic!("this cart cannot be drawn");
        });
    }
    assert_eq!(missing(d.path(), carts), 0);
    assert_eq!(tries.load(Ordering::SeqCst), 3 * 2, "two tries a cart");
}
