//! A libretro core that keeps its saves as Geolith does: read from `<game>.nv`, `.srm` and `.mcr`
//! once the game is in, when each has its one length, and written there as it closes. Built by
//! `cartridge_saves.rs`.
//! The first byte of a save counts the times it was written. The first byte of the ROM says how
//! that goes: 2 for a `.nv` cut half way, 5 for a cartridge with a memory, that has a `.srm`.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;

type Env = unsafe extern "C" fn(u32, *mut c_void) -> bool;

struct Save {
    path: PathBuf,
    bytes: Vec<u8>,
}

static ENV: Mutex<Option<Env>> = Mutex::new(None);
static GAME: Mutex<(u8, Vec<Save>)> = Mutex::new((0, Vec::new()));

#[repr(C)]
pub struct GameInfo {
    path: *const c_char,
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
    let stem = rom.file_stem().unwrap().to_str().unwrap();
    let how = std::fs::read(rom).unwrap()[0];
    let save = |(end, len): (&str, usize)| {
        let path = Path::new(dir).join(format!("{stem}.{end}"));
        let read = std::fs::read(&path).ok().filter(|bytes| bytes.len() == len);
        Save { path, bytes: read.unwrap_or_else(|| vec![0; len]) }
    };
    let all = [("nv", 0x10000), ("srm", 0x2000), ("mcr", 0x800)];
    let saves = all.into_iter().filter(|(end, _)| *end != "srm" || how == 5).map(save).collect();
    *GAME.lock().unwrap() = (how, saves);
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_unload_game() {
    let mut game = GAME.lock().unwrap();
    let how = game.0;
    for save in &mut game.1 {
        save.bytes[0] += 1;
        let cut = how == 2 && save.path.extension().is_some_and(|e| e == "nv");
        let len = if cut { save.bytes.len() / 2 } else { save.bytes.len() };
        // As the real one: what is not written is not said.
        let _ = std::fs::write(&save.path, &save.bytes[..len]);
    }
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
    retro_serialize_size() -> usize = 0;
    retro_serialize(*mut c_void, usize) -> bool = false;
    retro_unserialize(*const c_void, usize) -> bool = false;
    retro_get_memory_data(u32) -> *mut c_void = null_mut();
    retro_get_memory_size(u32) -> usize = 0;
}
nothing! {
    retro_init();
    retro_deinit();
    retro_reset();
    retro_run();
    retro_set_video_refresh(*const c_void);
    retro_set_audio_sample(*const c_void);
    retro_set_audio_sample_batch(*const c_void);
    retro_set_input_poll(*const c_void);
    retro_set_input_state(*const c_void);
    retro_set_controller_port_device(u32, u32);
}
