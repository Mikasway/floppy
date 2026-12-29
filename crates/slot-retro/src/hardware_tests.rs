//! A core that draws with GLES, against a target that only notes what it is asked.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::tests::{console_core, PICTURE};
use super::*;

thread_local! {
    static CURRENT: Cell<bool> = const { Cell::new(false) };
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SIZE: Cell<u32> = const { Cell::new(64) };
}

fn note(what: impl Into<String>) {
    SEEN.with(|s| s.borrow_mut().push(what.into()));
}

fn seen() -> Vec<String> {
    SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// Notes a call into the core, and whether its context was current.
fn called(what: &str) {
    let with = if CURRENT.get() { "" } else { " without its context" };
    note(format!("{what}{with}"));
}

#[derive(Default)]
struct Target {
    lost: Arc<AtomicBool>,
    shares: bool,
}

impl HardwareTarget for Target {
    fn start(&mut self, size: (u32, u32), depth: bool, stencil: bool) -> Result<(), CoreError> {
        note(format!("start {size:?} {depth} {stencil}"));
        Ok(())
    }
    fn make_current(&mut self) -> Result<(), CoreError> {
        if self.lost.load(Ordering::Relaxed) {
            return Err(CoreError::Load("context lost".into()));
        }
        CURRENT.set(true);
        Ok(())
    }
    fn release_current(&mut self) {
        CURRENT.set(false);
    }
    fn resize(&mut self, size: (u32, u32)) -> Result<(), CoreError> {
        note(format!("resize {size:?}"));
        Ok(())
    }
    fn framebuffer(&self) -> u32 {
        7
    }
    fn proc_address(&self, _: &CStr) -> Option<unsafe extern "C" fn()> {
        None
    }
    fn read_rgba(&mut self, _: u32, _: u32, out: &mut [u8]) -> bool {
        note("read back");
        // The lowest row first, as GL has it: red there, blue above.
        let half = out.len() / 2;
        out[..half].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[255, 0, 0, 0]));
        out[half..].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 255, 0]));
        true
    }
    fn present(&mut self, width: u32, height: u32, bottom_left: bool) -> bool {
        if self.shares {
            note(format!("present {width}x{height} {bottom_left}"));
        }
        self.shares
    }
    fn read_small(
        &mut self,
        _: (u32, u32),
        _: bool,
        small: (u32, u32),
    ) -> Option<Vec<u8>> {
        Some(vec![9; (small.0 * small.1 * 4) as usize])
    }
    fn stop(&mut self) {
        note("stop");
    }
}

fn request() -> HwRenderCallback {
    unsafe extern "C" fn reset() {
        called("reset");
    }
    unsafe extern "C" fn destroy() {
        called("destroy");
    }
    HwRenderCallback {
        context_type: 4,
        context_reset: Some(reset),
        get_current_framebuffer: None,
        get_proc_address: None,
        depth: true,
        stencil: true,
        bottom_left_origin: true,
        version_major: 3,
        version_minor: 0,
        cache_context: false,
        context_destroy: Some(destroy),
        debug_context: false,
    }
}

fn info() -> SystemAvInfo {
    let mut av = SystemAvInfo::default();
    let size = SIZE.get();
    av.geometry.base_width = size;
    av.geometry.base_height = size / 2;
    av.geometry.max_width = size;
    av.geometry.max_height = size / 2;
    av.geometry.aspect_ratio = 4.0 / 3.0;
    av.timing.fps = 60.0;
    av.timing.sample_rate = 44_100.0;
    av
}

fn hardware_core(target: Target) -> LibretroCore {
    unsafe extern "C" fn av(out: *mut SystemAvInfo) {
        *out = info();
    }
    unsafe extern "C" fn load(_: *const GameInfo) -> bool {
        let mut wanted = request();
        environment(SET_HW_RENDER, (&raw mut wanted).cast())
            && wanted.get_current_framebuffer.is_some()
            && wanted.get_proc_address.is_some()
    }
    unsafe extern "C" fn unload() {
        called("unload");
    }
    unsafe extern "C" fn run() {
        called("run");
        video_refresh(usize::MAX as *const c_void, SIZE.get(), SIZE.get() / 2, 0);
    }
    unsafe extern "C" fn size() -> usize {
        called("state size");
        8
    }
    unsafe extern "C" fn save(_: *mut c_void, _: usize) -> bool {
        called("save");
        true
    }
    unsafe extern "C" fn restore(_: *const c_void, _: usize) -> bool {
        called("restore");
        true
    }
    unsafe extern "C" fn reset() {
        called("restart");
    }
    unsafe extern "C" fn cheat_reset() {
        called("cheats off");
    }
    let mut core = console_core();
    core.api.get_system_av_info = av;
    core.api.load_game = load;
    core.api.unload_game = unload;
    core.api.run = run;
    core.api.serialize_size = size;
    core.api.serialize = save;
    core.api.unserialize = restore;
    core.api.reset = reset;
    core.api.cheat_reset = Some(cheat_reset);
    core.host.hardware = Some(HardwareVideo::new(Box::new(target)));
    SIZE.set(64);
    CURRENT.set(false);
    seen();
    core
}

#[test]
fn only_a_gles_3_context_with_a_reset_is_accepted_and_never_twice_over_a_running_one() {
    let mut video = HardwareVideo::new(Box::new(Target::default()));
    for refused in [
        HwRenderCallback { context_type: 1, ..request() },
        HwRenderCallback { context_type: 6, ..request() },
        HwRenderCallback { debug_context: true, ..request() },
        HwRenderCallback { context_reset: None, ..request() },
    ] {
        assert!(!video.accept(refused));
        assert!(video.callback.is_none());
    }
    assert!(video.accept(request()));
    video.ready = true;
    assert!(!video.accept(request()));
}

#[test]
fn a_framebuffer_has_a_size_the_screen_can_hold() {
    assert!(HardwareVideo::fits((640, 480)));
    assert!(HardwareVideo::fits((1, 1024)));
    assert!(!HardwareVideo::fits((0, 480)));
    assert!(!HardwareVideo::fits((640, 1025)));
}

#[test]
fn every_call_that_may_draw_has_the_context_and_gives_it_back() {
    let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
    let mut core = hardware_core(Target { shares: true, ..Target::default() });
    core.load(Path::new("Game.chd")).unwrap();
    assert_eq!(seen(), ["start (64, 32) true true", "reset"]);
    core.run_frame(ButtonMask::default());
    assert_eq!(seen(), ["run", "present 64x32 true"]);
    let state = core.serialize().unwrap();
    core.unserialize(&state).unwrap();
    core.reset();
    core.set_cheats(&[]);
    assert_eq!(seen(), ["state size", "save", "restore", "restart", "cheats off"]);
    assert!(!CURRENT.get(), "the context stayed on this thread");

    core.load(Path::new("Next.chd")).unwrap();
    assert_eq!(seen(), ["destroy", "unload", "stop", "start (64, 32) true true", "reset"]);
    drop(core);
    assert_eq!(seen(), ["destroy", "unload", "stop"]);
}

#[test]
fn a_shared_picture_is_not_read_back_and_still_makes_a_thumbnail() {
    let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
    let mut core = hardware_core(Target { shares: true, ..Target::default() });
    core.load(Path::new("Game.chd")).unwrap();
    for _ in 0..6 {
        core.run_frame(ButtonMask::default());
    }
    assert!(!seen().contains(&"read back".to_string()));
    // 4:3 in 240x160: 213 columns, 13 black ones to their left.
    let video = core.video_xrgb8888();
    assert_eq!((video[12 * 4], video[13 * 4], video[225 * 4], video[226 * 4]), (0, 9, 9, 0));

    core.set_frame_skip(true);
    seen();
    core.run_frame(ButtonMask::default());
    assert_eq!(seen(), ["run"], "a frame fast forward runs past was shown");
}

#[test]
fn a_picture_nothing_shares_is_read_back_the_right_way_up() {
    let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
    let mut core = hardware_core(Target::default());
    core.load(Path::new("Game.chd")).unwrap();
    core.run_frame(ButtonMask::default());
    let mut picture = Vec::new();
    assert_eq!(crate::core::hires_swap(&mut 0, &mut picture), Some((64, 32)));
    assert_eq!(picture[..4], [255, 0, 0, 255], "blue on top, as BGRA");
    assert_eq!(picture[picture.len() - 4..], [0, 0, 255, 255], "red at the bottom");
}

#[test]
fn a_lost_context_stops_the_core_and_refuses_states_until_it_is_back() {
    let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
    let lost = Arc::new(AtomicBool::new(false));
    let mut core = hardware_core(Target { lost: lost.clone(), shares: true });
    core.load(Path::new("Game.chd")).unwrap();
    seen();
    lost.store(true, Ordering::Relaxed);
    core.run_frame(ButtonMask::default());
    core.reset();
    assert!(core.serialize().is_err());
    assert!(core.unserialize(&[1]).is_err());
    assert!(seen().is_empty(), "the core was called without its context");
    lost.store(false, Ordering::Relaxed);
    core.run_frame(ButtonMask::default());
    assert_eq!(seen(), ["run", "present 64x32 true"]);
}

#[test]
fn a_picture_may_change_size_but_not_its_timing() {
    let _picture = PICTURE.lock().unwrap_or_else(|e| e.into_inner());
    let mut core = hardware_core(Target { shares: true, ..Target::default() });
    core.load(Path::new("Game.chd")).unwrap();
    seen();
    let mut ask = |size: u32, fps: f64| {
        SIZE.set(size);
        let mut av = info();
        av.timing.fps = fps;
        let _a = Active::bind(&mut core.host);
        unsafe { environment(SET_SYSTEM_AV_INFO, (&raw mut av).cast()) }
    };
    assert!(ask(128, 60.0));
    assert!(ask(128, 60.0));
    assert_eq!(seen(), ["resize (128, 64)"], "the same size again needs nothing");
    assert!(!ask(256, 50.0));
    assert!(!ask(2048, 60.0));
    assert!(seen().is_empty());
    core.run_frame(ButtonMask::default());
    SIZE.set(256);
    core.run_frame(ButtonMask::default());
    assert_eq!(
        seen(),
        ["run", "run"],
        "a picture larger than the framebuffer was shown"
    );
}
