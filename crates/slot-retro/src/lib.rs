macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod card_file;
mod core;
mod dsperate;
mod ffi;
mod gpu_frames;
mod hardware;
mod libretro;
mod link;
mod mock;
pub mod rtc;
mod rumble;

pub use core::{
    gpu_give_back, gpu_pool, gpu_publish, gpu_reclaim, gpu_take, gpu_trash,
    hires_active, hires_clear, hires_latest, hires_publish, hires_set_used, hires_swap, hires_used,
    mask_for,
    AvInfo, ButtonMask, CoreError, RetroCore, GBA_H, GBA_W,
};
pub use dsperate::{ds_buttons, DsperateCore, DS_H, DS_W};
pub use ffi::{
    DEVICE_DUALSHOCK, NETPACKET_BROADCAST, NETPACKET_FLUSH_HINT, NETPACKET_RELIABLE, NETPACKET_UNRELIABLE,
    NETPACKET_UNSEQUENCED,
};
pub use libretro::{core_loaded, LibretroCore};
pub use gpu_frames::GpuFrame;
pub use hardware::HardwareTarget;
pub use link::{Link, LinkChannel, LoopbackLink};
pub use mock::MockCore;
pub use rumble::Rumble;
