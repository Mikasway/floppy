//! A libretro core that keeps a disk as Nestopia does: what changed on it is read from
//! `<game>.sav` as the game goes in and written there as it closes, only if it changed again.
//! A cartridge has its save in memory. Built by `disk_saves.rs`.
//! One byte stands for the disk, that the game adds one to when it starts. The first byte of the
//! ROM says how the rest goes: 2 for a write cut short; 3 for a folder with no room left once it
//! is written; 4 for a game that saves nothing.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;

type Env = unsafe extern "C" fn(u32, *mut c_void) -> bool;
static ENV: Mutex<Option<Env>> = Mutex::new(None);
static GAME: Mutex<Option<Game>> = Mutex::new(None);
static mut SRAM: [u8; 32] = [0; 32];

struct Game {
    path: PathBuf,
    is_disk: bool,
    how: u8,
    /// What the file held as the game went in.
    loaded: u8,
    now: u8,
    played: bool,
}

#[repr(C)]
pub struct GameInfo {
    path: *const c_char,
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, b| {
        (0..8).fold(sum ^ u32::from(*b), |s, _| (s >> 1) ^ (0xedb8_8320 & (s & 1).wrapping_neg()))
    })
}

/// A patch of a disk of 8 bytes, whose first one is `n` apart.
fn patch(n: u8) -> Vec<u8> {
    let mut out = b"UPS1\x88\x88".to_vec();
    if n != 0 {
        out.extend([0x80, n, 0]);
    }
    out.extend([0; 8]);
    out.extend(crc32(&out).to_le_bytes());
    out
}

#[no_mangle]
pub unsafe extern "C" fn retro_set_environment(env: Env) {
    *ENV.lock().unwrap() = Some(env);
}

#[no_mangle]
pub unsafe extern "C" fn retro_load_game(info: *const GameInfo) -> bool {
    let env = ENV.lock().unwrap().unwrap();
    let mut dir: *const c_char = null();
    // RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY
    env(31, &mut dir as *mut _ as *mut c_void);
    let dir = CStr::from_ptr(dir).to_str().unwrap();
    let rom = Path::new(CStr::from_ptr((*info).path).to_str().unwrap());
    let path = Path::new(dir).join(format!("{}.sav", rom.file_stem().unwrap().to_str().unwrap()));
    // One that is cut is ignored: the game starts from the bare disk.
    let old = std::fs::read(&path).unwrap_or_default();
    let loaded = (1..=u8::MAX).find(|n| patch(*n) == old).unwrap_or(0);
    let is_disk = rom.extension().is_some_and(|e| e == "fds");
    let how = std::fs::read(rom).unwrap()[0];
    *GAME.lock().unwrap() = Some(Game { path, is_disk, how, loaded, now: loaded, played: false });
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_run() {
    let mut game = GAME.lock().unwrap();
    let game = game.as_mut().unwrap();
    if !game.played && game.how != 4 {
        game.now += 1;
        SRAM[0] += 1;
    }
    game.played = true;
}

#[no_mangle]
pub unsafe extern "C" fn retro_unload_game() {
    let game = GAME.lock().unwrap().take().unwrap();
    SRAM = [0; 32];
    if !game.is_disk || game.now == game.loaded {
        return;
    }
    let sav = patch(game.now);
    // As the real one: with no folder there, nothing is written and nothing is said.
    let _ = match game.how {
        2 => std::fs::write(&game.path, &sav[..sav.len() / 2]),
        3 => std::fs::create_dir(game.path.with_file_name("room"))
            .and_then(|()| std::fs::write(&game.path, &sav)),
        _ => std::fs::write(&game.path, &sav),
    };
}

/// The whole disk is in it.
#[no_mangle]
pub unsafe extern "C" fn retro_serialize(to: *mut u8, _: usize) -> bool {
    let game = GAME.lock().unwrap();
    let game = game.as_ref().unwrap();
    to.write(game.now);
    to.add(1).write(u8::from(game.played));
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_unserialize(from: *const u8, _: usize) -> bool {
    let mut game = GAME.lock().unwrap();
    let game = game.as_mut().unwrap();
    game.now = from.read();
    game.played = from.add(1).read() != 0;
    true
}

fn has_sram(id: u32) -> bool {
    id == 0 && GAME.lock().unwrap().as_ref().is_some_and(|game| !game.is_disk)
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_memory_data(id: u32) -> *mut c_void {
    match has_sram(id) {
        true => &raw mut SRAM as *mut c_void,
        false => null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_memory_size(id: u32) -> usize {
    if has_sram(id) { 32 } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_system_av_info(av: *mut u8) {
    // The picture's sizes and shape, then frames and samples a second.
    for (at, n) in [256u32, 240, 256, 240].into_iter().enumerate() {
        (av as *mut u32).add(at).write_unaligned(n);
    }
    (av.add(16) as *mut f32).write_unaligned(4.0 / 3.0);
    (av.add(24) as *mut f64).write_unaligned(60.0);
    (av.add(32) as *mut f64).write_unaligned(44100.0);
}

#[no_mangle]
pub unsafe extern "C" fn retro_api_version() -> u32 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn retro_serialize_size() -> usize {
    2
}

macro_rules! nothing {
    ($($name:ident($($arg:ty),*);)*) => {
        $(#[no_mangle] pub unsafe extern "C" fn $name($(_: $arg),*) {})*
    };
}
nothing! {
    retro_init();
    retro_deinit();
    retro_reset();
    retro_set_video_refresh(*const c_void);
    retro_set_audio_sample(*const c_void);
    retro_set_audio_sample_batch(*const c_void);
    retro_set_input_poll(*const c_void);
    retro_set_input_state(*const c_void);
    retro_set_controller_port_device(u32, u32);
}
