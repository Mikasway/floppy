//! A libretro core of a home console with two pads: what they press ends up in its save, and it
//! writes one by itself as it closes, as Geolith does. Its state holds an address, as Snes9x
//! 2005's do. Built by `two_players.rs`.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
use std::sync::Mutex;

type Env = unsafe extern "C" fn(u32, *mut c_void) -> bool;
type Pad = unsafe extern "C" fn(u32, u32, u32, u32) -> i16;

const RAM: usize = 2048;
const SAVE: usize = 64;

struct Machine {
    env: Option<Env>,
    pad: Option<Pad>,
    second: bool,
    ram: [u8; RAM],
    save: [u8; SAVE],
}

static M: Mutex<Machine> = Mutex::new(Machine {
    env: None,
    pad: None,
    second: false,
    ram: [0; RAM],
    save: [0; SAVE],
});

#[no_mangle]
pub unsafe extern "C" fn retro_set_environment(env: Env) {
    M.lock().unwrap().env = Some(env);
}

#[no_mangle]
pub unsafe extern "C" fn retro_set_input_state(pad: Pad) {
    M.lock().unwrap().pad = Some(pad);
}

#[no_mangle]
pub unsafe extern "C" fn retro_set_controller_port_device(port: u32, device: u32) {
    if port == 1 {
        M.lock().unwrap().second = device == 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn retro_run() {
    let mut m = M.lock().unwrap();
    let pad = m.pad.unwrap();
    let held = |port| (0..16).fold(0u16, |all, id| all | ((pad(port, 1, 0, id) as u16 & 1) << id));
    let pads = [held(0), if m.second { held(1) } else { 0 }];
    for (at, pad) in pads.into_iter().enumerate() {
        m.save[at] |= pad as u8;
        for byte in pad.to_le_bytes() {
            let print = u32::from_le_bytes(m.ram[..4].try_into().unwrap());
            let print = print.wrapping_mul(31).wrapping_add(u32::from(byte) + 1 + at as u32);
            m.ram[..4].copy_from_slice(&print.to_le_bytes());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn retro_unload_game() {
    let m = M.lock().unwrap();
    let mut dir: *const c_char = null();
    // RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY
    m.env.unwrap()(31, &mut dir as *mut _ as *mut c_void);
    let dir = CStr::from_ptr(dir).to_str().unwrap();
    // As long as Geolith's.
    let mut nv = m.save.to_vec();
    nv.resize(0x10000, 0);
    std::fs::write(format!("{dir}/Slug.nv"), nv).unwrap();
}

#[no_mangle]
pub unsafe extern "C" fn retro_serialize(out: *mut c_void, size: usize) -> bool {
    let m = M.lock().unwrap();
    let mut state = m.ram.to_vec();
    state.extend(m.save);
    state.extend((&raw const M as usize as u64).to_le_bytes());
    // Where a GBA's state says its BIOS: not the same on two consoles.
    state.splice(4..8, (&raw const M as usize as u32).to_le_bytes());
    assert_eq!(size, state.len());
    std::ptr::copy_nonoverlapping(state.as_ptr(), out as *mut u8, size);
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_unserialize(from: *const c_void, size: usize) -> bool {
    if size != RAM + SAVE + 8 {
        return false;
    }
    let state = std::slice::from_raw_parts(from as *const u8, size);
    let mut m = M.lock().unwrap();
    m.ram.copy_from_slice(&state[..RAM]);
    m.ram[4..8].fill(0);
    m.save.copy_from_slice(&state[RAM..RAM + SAVE]);
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_memory_data(id: u32) -> *mut c_void {
    let mut m = M.lock().unwrap();
    match id {
        0 => m.save.as_mut_ptr().cast(),
        2 => m.ram.as_mut_ptr().cast(),
        _ => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_memory_size(id: u32) -> usize {
    match id {
        0 => SAVE,
        2 => RAM,
        _ => 0,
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
#[no_mangle]
pub unsafe extern "C" fn retro_api_version() -> u32 {
    1
}
#[no_mangle]
pub unsafe extern "C" fn retro_load_game(_: *const c_void) -> bool {
    true
}
#[no_mangle]
pub unsafe extern "C" fn retro_serialize_size() -> usize {
    RAM + SAVE + 8
}
nothing! {
    retro_init();
    retro_deinit();
    retro_reset();
    retro_set_video_refresh(*const c_void);
    retro_set_audio_sample(*const c_void);
    retro_set_audio_sample_batch(*const c_void);
    retro_set_input_poll(*const c_void);
}
