//! A libretro core that does nothing but write its save as it closes, as Nestopia does for a
//! disk: half of it, as on a card that filled up. Built by `own_saves.rs`.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};
use std::sync::Mutex;

type Env = unsafe extern "C" fn(u32, *mut c_void) -> bool;
static ENV: Mutex<Option<Env>> = Mutex::new(None);

#[no_mangle]
pub unsafe extern "C" fn retro_set_environment(env: Env) {
    *ENV.lock().unwrap() = Some(env);
}

#[no_mangle]
pub unsafe extern "C" fn retro_unload_game() {
    let env = ENV.lock().unwrap().unwrap();
    let mut dir: *const c_char = null();
    // RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY
    env(31, &mut dir as *mut _ as *mut c_void);
    let dir = CStr::from_ptr(dir).to_str().unwrap();
    std::fs::write(format!("{dir}/Zelda.sav"), b"UPS1 and no more").unwrap();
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
    retro_load_game(*const c_void) -> bool = true;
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
