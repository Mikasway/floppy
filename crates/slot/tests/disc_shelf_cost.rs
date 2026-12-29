//! What a shelf of 126 PlayStation games costs: the textures it holds and the time to its pictures.
//! The graphics driver draws nothing: it counts what it is given. On its own: the driver is the
//! process's.

mod common;

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{boot, through, tmp_root_with_carts};
use slot::app::App;
use slot::cart_faces::CartFaces;
use slot_gfx::Compositor;
use slot_input::Btn;

#[derive(Default)]
struct Held {
    named: u32,
    bound: u32,
    bytes: HashMap<u32, usize>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

fn held<T>(with: impl FnOnce(&mut Held) -> T) -> T {
    with(HELD.lock().unwrap().get_or_insert_with(Held::default))
}

extern "system" fn nothing() -> usize {
    0
}
extern "system" fn yes(_: u32, _: u32, out: *mut i32) {
    unsafe { *out = 1 };
}
extern "system" fn complete() -> u32 {
    0x8CD5
}
extern "system" fn name_textures(n: i32, out: *mut u32) {
    for i in 0..n as usize {
        let name = held(|h| {
            h.named += 1;
            h.named
        });
        unsafe { *out.add(i) = name };
    }
}
extern "system" fn bind(_: u32, tex: u32) {
    held(|h| h.bound = tex);
}
#[allow(clippy::too_many_arguments)]
extern "system" fn image(_: u32, _: i32, _: i32, w: i32, h: i32, _: i32, _: u32, _: u32, _: *const c_void) {
    held(|held| held.bytes.insert(held.bound, (w * h * 4) as usize));
}

struct Counting;

impl slot_gfx::Surface for Counting {
    fn make_current(&mut self) -> Result<(), slot_gfx::GfxError> {
        Ok(())
    }
    fn window_size(&self) -> (u32, u32) {
        (slot_gfx::OUT_W, slot_gfx::OUT_H)
    }
    fn swap(&mut self) -> Result<(), slot_gfx::GfxError> {
        Ok(())
    }
    fn proc_address(&self, name: &str) -> *const c_void {
        match name {
            "glGetShaderiv" | "glGetProgramiv" => yes as *const c_void,
            "glCheckFramebufferStatus" => complete as *const c_void,
            "glGenTextures" => name_textures as *const c_void,
            "glBindTexture" => bind as *const c_void,
            "glTexImage2D" => image as *const c_void,
            _ => nothing as *const c_void,
        }
    }
}

fn total() -> usize {
    held(|h| h.bytes.values().sum())
}

fn picture(path: &Path, seed: u32, alpha: bool) {
    let side = 512u32;
    let rgba: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            let (x, y) = (i % side, i / side);
            let c = (x * (seed % 7 + 1) / 3) ^ (y * (seed % 5 + 1) / 2);
            let round = (x as f32 - 255.5).hypot(y as f32 - 255.5) < 255.0;
            [c as u8, (c >> 1) as u8, seed as u8, if round || !alpha { 255 } else { 0 }]
        })
        .collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), side, side);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&rgba).unwrap();
}

/// Frames until every picture asked for is there, and with `inside` what the case in front holds.
fn settle(faces: &mut CartFaces, app: &mut App, gfx: &mut Compositor, inside: bool) {
    let by = Instant::now() + Duration::from_secs(60);
    let mut quiet = 0;
    let mut last = Instant::now();
    while quiet < 3 || (inside && app.shelf().behind(app.selected_stem().unwrap())[0].is_none()) {
        // At its own pace: a player who looks through the shelf rests on no game.
        app.update(last.elapsed().as_secs_f32());
        last = Instant::now();
        faces.sync(app, gfx);
        quiet = if app.face_wants().iter().all(|w| w.opens && !inside) { quiet + 1 } else { 0 };
        assert!(Instant::now() < by, "a picture never lands");
        std::thread::sleep(Duration::from_micros(200));
    }
}

#[test]
fn a_shelf_of_126_discs_costs_no_more_than_it_did() {
    let d = tmp_root_with_carts(&["Zzz"]);
    for n in 0..126 {
        let stem = format!("Game {n:03} (Europe)");
        let rom = d.path().join(format!("Games/PS1/{stem}.iso"));
        std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
        std::fs::write(rom, vec![0; 0x9000]).unwrap();
        picture(&d.path().join(format!("Labels/PS1/{stem}.png")), n, true);
        picture(&d.path().join(format!("Boxes/PS1/{stem}.front.png")), n + 1, false);
    }
    let mut worst = 0;
    for pass in ["cold", "warm"] {
        *HELD.lock().unwrap() = None;
        let mut app = boot(d.path());
        app.set_panel((720, 480));
        for _ in 0..12 {
            if app.shelf_key() != "ps1" {
                through(&mut app, Btn::R1);
            }
        }
        assert_eq!(app.shelf_key(), "ps1");
        let mut gfx = Compositor::new(&Counting).unwrap();
        let base = total();
        let mut faces = CartFaces::spawn(d.path().to_path_buf());
        let from = Instant::now();
        settle(&mut faces, &mut app, &mut gfx, false);
        let first = from.elapsed();
        settle(&mut faces, &mut app, &mut gfx, true);
        let whole = from.elapsed();
        let (opened, mut most) = (total() - base, 0);
        let from = Instant::now();
        // Drawn slowly without optimizations: a part of the shelf says as much of its memory.
        for _ in 0..if cfg!(debug_assertions) { 30 } else { 126 } {
            through(&mut app, Btn::Right);
            settle(&mut faces, &mut app, &mut gfx, false);
            most = most.max(total() - base);
        }
        let walked = from.elapsed();
        settle(&mut faces, &mut app, &mut gfx, true);
        most = most.max(total() - base);
        println!(
            "{pass}: first pictures {} ms, the open case {} ms, whole shelf {} ms, textures {} KB then at most {} KB",
            first.as_millis(),
            whole.as_millis(),
            walked.as_millis(),
            opened / 1024,
            most / 1024
        );
        worst = worst.max(most);
    }
    // What it was when these games were bare discs.
    assert!(worst <= 3984 * 1024, "{worst} bytes of textures");
}
