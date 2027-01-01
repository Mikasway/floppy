//! A libretro core that keeps its save as FinalBurn Neo does: read from `fbneo/<set>.fs` once the
//! game is in, written there as it is reset and as it closes. Built by `romset_saves.rs`.
//! The first byte of a save counts the times it was written. The first byte of the ROM says how
//! that goes: 2 for the older format, cut; 3 for a folder with no room left; 4 for nothing written.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;

type Env = unsafe extern "C" fn(u32, *mut c_void) -> bool;
static ENV: Mutex<Option<Env>> = Mutex::new(None);
static FILE: Mutex<Option<(PathBuf, u8)>> = Mutex::new(None);
static NVRAM: Mutex<[u8; 64]> = Mutex::new([0; 64]);

#[repr(C)]
pub struct GameInfo {
    path: *const c_char,
}

#[no_mangle]
pub unsafe extern "C" fn retro_set_environment(env: Env) {
    *ENV.lock().unwrap() = Some(env);
}

fn read(path: &Path) {
    if let Ok(bytes) = std::fs::read(path) {
        let mut nvram = NVRAM.lock().unwrap();
        for (to, from) in nvram.iter_mut().zip(bytes) {
            *to = from;
        }
    }
}

fn write() {
    let (path, how) = FILE.lock().unwrap().clone().unwrap();
    let mut nvram = NVRAM.lock().unwrap();
    nvram[0] += 1;
    // As the real one: with no folder there, nothing is written and nothing is said.
    let _ = match how {
        2 => std::fs::write(&path, b"FB1 FS1 \0\0\0\0half"),
        3 => std::fs::create_dir(path.parent().unwrap().with_file_name("room"))
            .and_then(|()| std::fs::write(&path, &nvram[..32])),
        4 => Ok(()),
        _ => std::fs::write(&path, *nvram),
    };
}

#[no_mangle]
pub unsafe extern "C" fn retro_load_game(info: *const GameInfo) -> bool {
    let env = ENV.lock().unwrap().unwrap();
    let mut dir: *const c_char = null();
    // RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY
    env(31, &mut dir as *mut _ as *mut c_void);
    let dir = CStr::from_ptr(dir).to_str().unwrap();
    let rom = Path::new(CStr::from_ptr((*info).path).to_str().unwrap());
    let stem = rom.file_stem().unwrap().to_str().unwrap();
    let path = Path::new(dir).join("fbneo").join(format!("{stem}.fs"));
    let how = std::fs::read(rom).unwrap()[0];
    *NVRAM.lock().unwrap() = [0; 64];
    read(&path);
    *FILE.lock().unwrap() = Some((path, how));
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_reset() {
    write();
    let path = FILE.lock().unwrap().clone().unwrap().0;
    read(&path);
}

#[no_mangle]
pub unsafe extern "C" fn retro_unload_game() {
    write();
}

#[no_mangle]
pub unsafe extern "C" fn retro_serialize(to: *mut u8, len: usize) -> bool {
    std::ptr::copy_nonoverlapping(NVRAM.lock().unwrap().as_ptr(), to, len.min(64));
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_unserialize(from: *const u8, len: usize) -> bool {
    std::ptr::copy_nonoverlapping(from, NVRAM.lock().unwrap().as_mut_ptr(), len.min(64));
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_system_av_info(av: *mut u8) {
    // The picture's sizes and shape, then frames and samples a second.
    for (at, n) in [320u32, 224, 320, 224].into_iter().enumerate() {
        (av as *mut u32).add(at).write_unaligned(n);
    }
    (av.add(16) as *mut f32).write_unaligned(4.0 / 3.0);
    (av.add(24) as *mut f64).write_unaligned(60.0);
    (av.add(32) as *mut f64).write_unaligned(44100.0);
}

macro_rules! nothing {
    ($($name:ident($($arg:ty),*);)*) => {
        $(#[no_mangle] pub unsafe extern "C" fn $name($(_: $arg),*) {})*
    };
}
macro_rules! says {
    ($($name:ident($($arg:ty),*) -> $out:ty = $value:expr;)*) => {
        $(#[no_mangle] pub unsafe extern "C" fn $name($(_: $arg),*) -> $out { $value })*
    };
}
says! {
    retro_api_version() -> u32 = 1;
    retro_serialize_size() -> usize = 64;
    retro_get_memory_data(u32) -> *mut c_void = null_mut();
    retro_get_memory_size(u32) -> usize = 0;
}
nothing! {
    retro_init();
    retro_deinit();
    retro_run();
    retro_set_video_refresh(*const c_void);
    retro_set_audio_sample(*const c_void);
    retro_set_audio_sample_batch(*const c_void);
    retro_set_input_poll(*const c_void);
    retro_set_input_state(*const c_void);
    retro_set_controller_port_device(u32, u32);
}
