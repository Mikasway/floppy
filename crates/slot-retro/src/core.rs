use std::fmt;
use std::path::Path;

use crate::gpu_frames::{GpuFrame, GpuFrames};
use crate::link::Link;
use crate::rumble::Rumble;

pub const GBA_W: u32 = 240;
pub const GBA_H: u32 = 160;

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct ButtonMask(pub u16);

impl ButtonMask {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
    /// The PlayStation's second shoulder buttons. Their bits are libretro's own ids.
    pub const L2: u16 = 1 << 12;
    pub const R2: u16 = 1 << 13;

    pub fn without_turbo(self) -> ButtonMask {
        ButtonMask(self.0 & !(Self::X | Self::Y))
    }

    pub fn turbo(self, frame: u32) -> ButtonMask {
        let mut mask = self.0 & !(Self::X | Self::Y);
        if (frame / 3).is_multiple_of(2) {
            if self.0 & Self::X != 0 {
                mask |= Self::A;
            }
            if self.0 & Self::Y != 0 {
                mask |= Self::B;
            }
        }
        ButtonMask(mask)
    }
}

pub fn mask_for(core_takes_xy: bool, mask: ButtonMask, frame: u32) -> ButtonMask {
    match core_takes_xy {
        true => mask,
        false => mask.turbo(frame),
    }
}

#[derive(Copy, Clone, Debug)]
pub struct AvInfo {
    pub fps: f64,
    pub sample_rate: f64,
}

#[derive(Debug)]
pub enum CoreError {
    Io(std::io::Error),
    Load(String),
    Unsupported(String),
    State(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Io(e) => write!(f, "io: {e}"),
            CoreError::Load(m) => write!(f, "load: {m}"),
            CoreError::Unsupported(m) => write!(f, "unsupported: {m}"),
            CoreError::State(m) => write!(f, "state: {m}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        CoreError::Io(e)
    }
}

pub trait RetroCore: Send {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError>;
    fn run_frame(&mut self, input: ButtonMask);
    fn reset(&mut self) {}
    fn run_frame_linked(&mut self, p1: ButtonMask, _p2: ButtonMask) {
        self.run_frame(p1);
    }
    /// A second pad on this console, and its buttons for the next `run_frame`. Plugged into the
    /// machine the first time there is one.
    fn set_second_pad(&mut self, _pad: Option<ButtonMask>) {}
    fn set_option(&mut self, _key: &str, _value: &str) {}
    fn set_frame_skip(&mut self, _skip: bool) {}
    fn video_size(&self) -> (u32, u32) {
        (GBA_W, GBA_H)
    }
    fn set_touch(&mut self, _at: Option<(u8, u8)>) {}
    fn set_lid(&mut self, _shut: bool) {}
    fn set_sticks(&mut self, _sticks: [i16; 4]) {}
    /// What a code this core has for the game gives to the sticks, once it is on: 0 with none,
    /// 1 the character to the left one, 2 the aim to the right one too.
    fn stick_code(&self) -> u8 {
        0
    }
    fn set_stick_code(&mut self, _on: bool) {}
    fn drawing_code(&self) -> bool {
        false
    }
    fn set_drawing_code(&mut self, _on: bool) {}
    /// The game closed by itself, from a menu of its own: nothing more comes from it.
    fn closed_itself(&self) -> bool {
        false
    }
    /// The disc in the drive and how many the game has, when it has more than one.
    fn discs(&self) -> Option<(u32, u32)> {
        None
    }
    fn set_disc(&mut self, _at: u32) -> bool {
        false
    }
    /// Turns on these cheat codes, and only these: an empty list turns them all off.
    fn set_cheats(&mut self, _codes: &[String]) {}
    /// The cheats a core offers as its own options (FinalBurn Neo: the set's .ini): key, name
    /// and values, the first value being off. `set_cheats` turns one on as
    /// `option:<key>=<value>`.
    fn option_cheats(&self) -> Vec<(String, String, Vec<String>)> {
        Vec::new()
    }
    fn takes_xy(&self) -> bool {
        false
    }
    fn video_xrgb8888(&self) -> &[u8];
    fn take_audio(&mut self) -> Vec<i16>;
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError>;
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError>;
    fn save_ram(&self) -> Option<Vec<u8>>;
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError>;
    fn av_info(&self) -> AvInfo;
    fn rumble(&self) -> Rumble {
        Rumble::default()
    }
    fn net(&self) -> Link {
        Link::default()
    }
    fn start_link(&mut self, _client_id: u16) {}
    fn pump_link(&mut self) {}
    fn stop_link(&mut self) {}
    /// The machine's work RAM, to compare two machines by. `None` when the core does not show it.
    fn work_ram(&self) -> Option<&[u8]> {
        None
    }
    /// Copies the GBA's IWRAM (0x8000), EWRAM (0x40000) and cartridge SRAM (0x10000) into a
    /// 0x58000-byte snapshot and returns how many bytes of each are real. Missing RAM is never
    /// reported as zeroes. Called on the emulation thread between frames.
    fn achievement_memory(&self, _ram: &mut [u8]) -> [usize; 3] {
        [0; 3]
    }
    /// The memory of a console too big to copy at each frame, where it is: each part's address
    /// for RetroAchievements and its bytes, the main one first, empty when the core gives none.
    fn achievement_regions(&self, _console: u32) -> [(u32, &[u8]); 2] {
        [(0, &[]); 2]
    }
    /// The RetroAchievements address space of `console`. Consoles other than the GBA mark the
    /// bytes a core really mapped in `coverage`, so unmapped addresses never read as zero.
    fn achievement_memory_for_console(
        &self,
        ram: &mut [u8],
        _coverage: &mut [u8],
        _console: u32,
    ) -> [usize; 3] {
        self.achievement_memory(ram)
    }
}

/// The newest frame of a game too big for the 240x160 buffer (a home console's), kept at its own
/// size as BGRA. The 240x160 buffer still gets a fitted copy for thumbnails and stills.
pub struct HiresFrame {
    pub w: u32,
    pub h: u32,
    pub seq: u64,
    pub bgra: Vec<u8>,
    /// A hardware core's picture instead, left in a texture: `bgra` is then empty.
    gpu: GpuFrames,
}

static HIRES: std::sync::Mutex<HiresFrame> = std::sync::Mutex::new(HiresFrame {
    w: 0,
    h: 0,
    seq: 0,
    bgra: Vec::new(),
    gpu: GpuFrames::new(),
});

pub fn hires_publish(w: u32, h: u32, fill: impl FnOnce(&mut [u8])) {
    let Ok(mut f) = HIRES.lock() else {
        return;
    };
    f.gpu.drop_waiting();
    f.bgra.resize((w * h * 4) as usize, 0);
    fill(&mut f.bgra);
    f.w = w;
    f.h = h;
    f.seq += 1;
}

pub fn hires_clear() {
    if let Ok(mut f) = HIRES.lock() {
        f.w = 0;
        f.h = 0;
        f.seq += 1;
        f.bgra = Vec::new();
        f.gpu.renew();
    }
}

/// Starts a set of textures for a hardware core's pictures, and names it.
pub fn gpu_pool() -> u32 {
    HIRES.lock().map_or(0, |mut f| f.gpu.renew())
}

/// Offers the screen a picture kept in a texture, in place of the last one.
pub fn gpu_publish(w: u32, h: u32, frame: GpuFrame) {
    let Ok(mut f) = HIRES.lock() else {
        return;
    };
    f.gpu.publish(frame);
    f.bgra = Vec::new();
    f.w = w;
    f.h = h;
    f.seq += 1;
}

/// The newest picture kept in a texture. The screen owns it until `gpu_give_back`.
pub fn gpu_take(seen: &mut u64) -> Option<(u32, u32, GpuFrame)> {
    let mut f = HIRES.lock().ok()?;
    let frame = f.gpu.take()?;
    *seen = f.seq;
    Some((f.w, f.h, frame))
}

pub fn gpu_give_back(frame: GpuFrame) {
    if let Ok(mut f) = HIRES.lock() {
        f.gpu.give_back(frame);
    }
}

/// A texture the core may draw into again.
pub fn gpu_reclaim() -> Option<GpuFrame> {
    HIRES.lock().ok()?.gpu.reclaim()
}

/// The textures neither side uses any more, for the screen's context to delete.
pub fn gpu_trash() -> Vec<GpuFrame> {
    HIRES.lock().map(|mut f| f.gpu.take_trash()).unwrap_or_default()
}

pub fn hires_active() -> bool {
    HIRES.lock().map(|f| f.w > 0).unwrap_or(false)
}

/// Hands the newest frame to `take` when it is newer than the one `seen` names.
pub fn hires_latest<R>(seen: &mut u64, take: impl FnOnce(u32, u32, &[u8]) -> R) -> Option<R> {
    let f = HIRES.lock().ok()?;
    if f.w == 0 || f.seq == *seen || f.bgra.is_empty() {
        return None;
    }
    *seen = f.seq;
    Some(take(f.w, f.h, &f.bgra))
}

/// Swaps the newest frame into `buf` when it is newer than the one `seen` names, and gives the
/// core `buf`'s old storage to draw the next one into. The lock is held only for the swap, so a
/// slow upload to the GPU never holds up the emulator.
pub fn hires_swap(seen: &mut u64, buf: &mut Vec<u8>) -> Option<(u32, u32)> {
    let mut f = HIRES.lock().ok()?;
    if f.w == 0 || f.seq == *seen || f.bgra.is_empty() {
        return None;
    }
    *seen = f.seq;
    std::mem::swap(&mut f.bgra, buf);
    Some((f.w, f.h))
}

static HIRES_USED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The renderer says whether it is drawing the native-size frame. While it is, the fitted
/// 240x160 copy is only needed for thumbnails and stills, so the core wrapper refreshes it rarely.
pub fn hires_set_used(on: bool) {
    HIRES_USED.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn hires_used() -> bool {
    HIRES_USED.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder(Vec<ButtonMask>);

    impl RetroCore for Recorder {
        fn load(&mut self, _rom: &Path) -> Result<(), CoreError> {
            Ok(())
        }
        fn run_frame(&mut self, input: ButtonMask) {
            self.0.push(input);
        }
        fn video_xrgb8888(&self) -> &[u8] {
            &[]
        }
        fn take_audio(&mut self) -> Vec<i16> {
            Vec::new()
        }
        fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
            Ok(Vec::new())
        }
        fn unserialize(&mut self, _data: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> {
            None
        }
        fn load_save_ram(&mut self, _data: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn av_info(&self) -> AvInfo {
            AvInfo {
                fps: 60.0,
                sample_rate: 48_000.0,
            }
        }
    }

    #[test]
    fn a_core_without_link_mode_runs_player_1_alone() {
        let mut core = Recorder::default();
        core.run_frame_linked(ButtonMask(ButtonMask::A), ButtonMask(ButtonMask::B));
        assert_eq!(core.0, vec![ButtonMask(ButtonMask::A)]);
    }
}
