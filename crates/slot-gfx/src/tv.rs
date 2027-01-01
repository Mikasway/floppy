//! The picture on a TV, through the HDMI port of the H700 consoles and the sunxi disp2 driver of
//! BaseOS's 4.9 kernel.
//!
//! The framebuffer keeps the panel's size: slot, and its game, go on drawing the very picture the
//! panel gets, and the display engine alone makes it larger, by a whole number, in the middle of a
//! 1080p picture. What is left around it is the margin a TV may cut. So nothing is opened again,
//! and a game goes on through the move.
//!
//! The switch itself, its parameters and the layout of the driver's structures come from unslot
//! (cloudwithax/unslot, GPL-3), which has them from slotPlus (nelynes/slotPlus), after the H700
//! port of NextUI (pvaibhav/NextUI).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::fbdev::panel_mode;

const SIGNAL: (u32, u32) = (1920, 1080);

/// The most of the signal the picture takes, in percent: a TV may cut up to 5 % on each side.
const SAFE: u32 = 90;

/// dispdbg's "switch": output 4 is HDMI and mode 10 is 1080p60, then the colours.
const TO_TV: &str = "4 10 0 0 0x4 0x101 0 0 0 8";
const TO_PANEL: &str = "1 0";

const ATTACH: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(50);
const BACK_TRIES: u32 = 3;

/// Where the picture is shown on the output, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// `panel` in the middle of the TV. By a whole number from 2 up, so that pixels stay square.
pub fn tv_window((w, h): (u32, u32)) -> Window {
    let (room_w, room_h) = (SIGNAL.0 * SAFE / 100, SIGNAL.1 * SAFE / 100);
    let whole = (room_w / w.max(1)).min(room_h / h.max(1));
    let (w, h) = match whole {
        // Even, as the display engine takes them.
        0 | 1 if room_w * h > room_h * w => (room_h * w / h / 2 * 2, room_h),
        0 | 1 => (room_w, room_w * h / w / 2 * 2),
        k => (w * k, h * k),
    };
    Window {
        x: (SIGNAL.0 - w) as i32 / 2,
        y: (SIGNAL.1 - h) as i32 / 2,
        w,
        h,
    }
}

/// What moves the picture, step by step. The console's is [`Disp`].
pub trait Output {
    /// Whether a TV is at the other end of the cable.
    fn plugged(&self) -> bool;
    /// Whether the picture goes to the TV now.
    fn on_tv(&self) -> bool;
    /// The picture goes dark and its output starts to change.
    fn route(&mut self, tv: bool);
    /// Shows the framebuffer at `at`. False when the driver did not take it.
    fn place(&mut self, panel: (u32, u32), at: Window) -> bool;
    fn light(&mut self);
    fn wait(&mut self, long: Duration) {
        std::thread::sleep(long);
    }
}

/// The picture to the TV. One that does not take it leaves the picture on the panel, and false
/// comes back.
pub fn to_tv(out: &mut impl Output, panel: (u32, u32)) -> bool {
    if go(out, true, panel, tv_window(panel)) {
        return true;
    }
    eprintln!("slot: tv: it did not take the picture, back to the panel");
    to_panel(out, panel);
    false
}

/// The picture back on the panel, tried until the driver says so.
pub fn to_panel(out: &mut impl Output, panel: (u32, u32)) -> bool {
    let (w, h) = panel;
    let back = (0..BACK_TRIES).any(|_| go(out, false, panel, Window { x: 0, y: 0, w, h }));
    if !back {
        eprintln!("slot: tv: the driver does not say the picture is back on the panel");
    }
    back
}

fn go(out: &mut impl Output, tv: bool, panel: (u32, u32), at: Window) -> bool {
    out.route(tv);
    let mut left = ATTACH;
    while out.on_tv() != tv && !left.is_zero() {
        out.wait(STEP);
        left -= STEP;
    }
    let attached = out.on_tv() == tv;
    // The driver puts an older layer back for a moment after a switch, and as it lights up.
    out.wait(STEP * 3);
    out.place(panel, at);
    out.wait(STEP * 5);
    out.light();
    let placed = out.place(panel, at);
    attached && placed
}

/// Where the kernel's files are: a test makes its own.
#[derive(Clone, Debug)]
pub struct Disp {
    pub sys: PathBuf,
    pub dev: PathBuf,
}

impl Default for Disp {
    fn default() -> Self {
        Disp {
            sys: "/sys".into(),
            dev: "/dev".into(),
        }
    }
}

impl Disp {
    fn dispdbg(&self) -> PathBuf {
        self.sys.join("kernel/debug/dispdbg")
    }

    fn fb0(&self) -> PathBuf {
        self.sys.join("class/graphics/fb0")
    }

    /// Whether this kernel has the one driver known here, and an HDMI port.
    pub fn switchable(&self) -> bool {
        self.dispdbg().join("command").exists()
            && self.dev.join("disp").exists()
            && self.cable().exists()
    }

    fn cable(&self) -> PathBuf {
        self.sys.join("class/extcon/hdmi/state")
    }

    /// The framebuffer's size, which is the panel's whatever the output.
    pub fn panel(&self) -> Option<(u32, u32)> {
        panel_mode(&std::fs::read_to_string(self.fb0().join("modes")).ok()?)
    }
}

impl Output for Disp {
    fn plugged(&self) -> bool {
        std::fs::read_to_string(self.cable()).is_ok_and(|s| s.trim() == "HDMI=1")
    }

    fn on_tv(&self) -> bool {
        std::fs::read_to_string(self.sys.join("class/disp/disp/attr/sys"))
            .is_ok_and(|s| s.contains("hdmi output"))
    }

    fn route(&mut self, tv: bool) {
        put(&self.fb0().join("blank"), "4");
        let dbg = self.dispdbg();
        put(&dbg.join("name"), "disp0");
        put(&dbg.join("command"), "switch");
        put(&dbg.join("param"), if tv { TO_TV } else { TO_PANEL });
        put(&dbg.join("start"), "1");
    }

    fn place(&mut self, panel: (u32, u32), at: Window) -> bool {
        layer::place(&self.dev.join("disp"), panel, at)
    }

    fn light(&mut self) {
        put(&self.fb0().join("blank"), "0");
    }
}

fn put(path: &Path, value: &str) {
    if let Err(e) = std::fs::write(path, value) {
        eprintln!("slot: tv: {}: {e}", path.display());
    }
}

/// The layer the framebuffer is shown by, as `include/video/sunxi_display2.h` of the 4.9 sun50iw9
/// kernel lays it out. The bytes that are only passed on have no name.
#[cfg_attr(not(unix), allow(dead_code))]
mod layer {
    use super::Window;
    use std::path::Path;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Info {
        pub mode: i32,
        pub order_and_alpha: [u8; 4],
        pub window: [u32; 4],
        pub three_d: [u32; 2],
        pub addr: [u64; 3],
        pub size: [[u32; 2]; 3],
        pub rest: [u32; 8],
        pub multiplied: u32,
        /// x, y, w and h, with 32 bits of fraction.
        pub crop: [i64; 4],
        pub flags: [u32; 2],
        pub id: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Config {
        pub info: Info,
        pub enable: u8,
        pub channel: u32,
        pub layer: u32,
    }

    #[cfg(not(unix))]
    pub fn place(_: &Path, _: (u32, u32), _: Window) -> bool {
        false
    }

    /// Only where the layer is shown changes: its memory and the page on show are the EGL
    /// driver's business. Read back and tried again until it holds.
    #[cfg(unix)]
    pub fn place(disp: &Path, panel: (u32, u32), at: Window) -> bool {
        use std::ffi::c_ulong;
        use std::os::unix::io::AsRawFd;

        extern "C" {
            fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
        }
        const SET: c_ulong = 0x47;
        const GET: c_ulong = 0x48;
        const TRIES: u32 = 10;
        const HOLDS: std::time::Duration = std::time::Duration::from_millis(100);

        let file = match std::fs::OpenOptions::new().read(true).write(true).open(disp) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("slot: tv: {}: {e}", disp.display());
                return false;
            }
        };
        let call = |request, config: &mut Config| {
            let args: [c_ulong; 4] = [0, config as *mut Config as c_ulong, 1, 0];
            unsafe { ioctl(file.as_raw_fd(), request, args.as_ptr()) >= 0 }
        };
        let read = || {
            let mut config = Config { channel: 1, ..Config::default() };
            call(GET, &mut config).then_some(config)
        };
        let window = [at.x as u32, at.y as u32, at.w, at.h];
        for _ in 0..TRIES {
            let Some(mut config) = read() else {
                eprintln!("slot: tv: the driver does not say its layer");
                return false;
            };
            if config.info.size[0][0] != panel.0 || config.info.addr[0] == 0 {
                eprintln!("slot: tv: the layer is not the framebuffer's: {:?}", config.info);
                return false;
            }
            config.enable = 1;
            config.info.window = window;
            if !call(SET, &mut config) {
                eprintln!("slot: tv: the driver refuses the layer");
                return false;
            }
            std::thread::sleep(HOLDS);
            if read().is_some_and(|c| c.info.window == window && c.enable != 0) {
                return true;
            }
        }
        eprintln!("slot: tv: the layer does not hold at {window:?}");
        false
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::mem::{offset_of, size_of};

        /// What gcc gives for the kernel's header on aarch64, as unslot's tests have it.
        #[test]
        fn the_layer_is_laid_out_as_the_kernels() {
            assert_eq!((size_of::<Config>(), size_of::<Info>()), (184, 168));
            assert_eq!(offset_of!(Info, window), 8);
            assert_eq!(offset_of!(Info, three_d), 24);
            assert_eq!(offset_of!(Info, addr), 32);
            assert_eq!(offset_of!(Info, size), 32 + 24);
            assert_eq!(offset_of!(Info, rest), 32 + 48);
            assert_eq!(offset_of!(Info, multiplied), 32 + 80);
            assert_eq!(offset_of!(Info, crop), 32 + 88);
            assert_eq!(offset_of!(Info, flags), 32 + 120);
            assert_eq!(offset_of!(Info, id), 160);
            assert_eq!(offset_of!(Config, enable), 168);
            assert_eq!(offset_of!(Config, channel), 172);
            assert_eq!(offset_of!(Config, layer), 176);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: (u32, u32) = (720, 480);

    #[test]
    fn the_picture_is_larger_by_a_whole_number_with_a_margin_all_around() {
        assert_eq!(tv_window(SP), Window { x: 240, y: 60, w: 1440, h: 960 });
        assert_eq!(tv_window((640, 480)), Window { x: 320, y: 60, w: 1280, h: 960 });
        assert_eq!(tv_window((720, 720)), Window { x: 474, y: 54, w: 972, h: 972 });
        for panel in [SP, (640, 480), (720, 720), (1024, 768), (1280, 720)] {
            let at = tv_window(panel);
            assert!(at.x >= 96 && at.y >= 54, "{panel:?} has no margin: {at:?}");
            let (wide, tall) = (at.w as f32 / panel.0 as f32, at.h as f32 / panel.1 as f32);
            assert!((wide - tall).abs() < 0.01, "{panel:?} is squashed: {at:?}");
        }
    }

    /// A driver that can refuse the TV, its window, or the way back a few times.
    #[derive(Default)]
    struct Fake {
        tv: bool,
        deaf_to_tv: bool,
        refuses_window: bool,
        slow_back: u32,
        lit: bool,
        at: Option<Window>,
        waited: Duration,
    }

    impl Output for Fake {
        fn plugged(&self) -> bool {
            true
        }
        fn on_tv(&self) -> bool {
            self.tv
        }
        fn route(&mut self, tv: bool) {
            self.lit = false;
            match tv {
                true => self.tv = !self.deaf_to_tv,
                false if self.slow_back > 0 => self.slow_back -= 1,
                false => self.tv = false,
            }
        }
        fn place(&mut self, _: (u32, u32), at: Window) -> bool {
            if self.tv && self.refuses_window {
                return false;
            }
            self.at = Some(at);
            true
        }
        fn light(&mut self) {
            self.lit = true;
        }
        fn wait(&mut self, long: Duration) {
            self.waited += long;
        }
    }

    const ON_PANEL: Option<Window> = Some(Window { x: 0, y: 0, w: 720, h: 480 });

    #[test]
    fn a_tv_that_takes_the_picture_gets_it_and_gives_it_back() {
        let mut out = Fake::default();
        assert!(to_tv(&mut out, SP));
        assert!(out.tv && out.lit && out.at == Some(tv_window(SP)));
        assert!(to_panel(&mut out, SP));
        assert!(!out.tv && out.lit && out.at == ON_PANEL);
    }

    #[test]
    fn a_tv_that_refuses_leaves_the_picture_on_a_lit_panel() {
        for mut out in [
            Fake { deaf_to_tv: true, ..Fake::default() },
            Fake { refuses_window: true, ..Fake::default() },
            Fake { refuses_window: true, slow_back: 2, ..Fake::default() },
        ] {
            assert!(!to_tv(&mut out, SP));
            assert!(!out.tv && out.lit && out.at == ON_PANEL);
            assert!(out.waited < Duration::from_secs(15), "dark for {:?}", out.waited);
        }
    }
}
