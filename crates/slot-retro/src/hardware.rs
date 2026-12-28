use std::ffi::{c_char, c_int, c_uint, CStr};

use crate::core::CoreError;
pub(crate) const SET_HW_RENDER: c_uint = 14;
pub(crate) const SET_SYSTEM_AV_INFO: c_uint = 32;
const HW_CONTEXT_OPENGLES3: c_int = 4;

type HwContextFn = unsafe extern "C" fn();
type HwProc = unsafe extern "C" fn();

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HwRenderCallback {
    pub(crate) context_type: c_int,
    pub(crate) context_reset: Option<HwContextFn>,
    pub(crate) get_current_framebuffer: Option<unsafe extern "C" fn() -> usize>,
    pub(crate) get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> Option<HwProc>>,
    pub(crate) depth: bool,
    pub(crate) stencil: bool,
    pub(crate) bottom_left_origin: bool,
    pub(crate) version_major: c_uint,
    pub(crate) version_minor: c_uint,
    pub(crate) cache_context: bool,
    pub(crate) context_destroy: Option<HwContextFn>,
    pub(crate) debug_context: bool,
}

/// An opt-in GLES 3 render target. It is first used on the emulation thread.
/// A current context must be released before the target can move to another thread.
pub trait HardwareTarget: Send {
    fn start(&mut self, size: (u32, u32), depth: bool, stencil: bool) -> Result<(), CoreError>;
    fn make_current(&mut self) -> Result<(), CoreError>;
    fn release_current(&mut self);
    fn resize(&mut self, size: (u32, u32)) -> Result<(), CoreError>;
    fn framebuffer(&self) -> u32;
    fn proc_address(&self, name: &CStr) -> Option<HwProc>;
    /// Reads the target as tightly packed RGBA, beginning with GL's lowest row.
    fn read_rgba(&mut self, width: u32, height: u32, out: &mut [u8]) -> bool;
    fn stop(&mut self);
}

pub(crate) struct HardwareVideo {
    pub(crate) callback: Option<HwRenderCallback>,
    pub(crate) target: Box<dyn HardwareTarget>,
    pub(crate) ready: bool,
    pub(crate) size: (u32, u32),
    pub(crate) timing: (f64, f64),
    pub(crate) pixels: Vec<u8>,
}

impl HardwareVideo {
    pub(crate) fn new(target: Box<dyn HardwareTarget>) -> Self {
        Self {
            callback: None,
            target,
            ready: false,
            size: (0, 0),
            timing: (0.0, 0.0),
            pixels: Vec::new(),
        }
    }

    pub(crate) fn accept(&mut self, request: HwRenderCallback) -> bool {
        if self.ready
            || request.context_type != HW_CONTEXT_OPENGLES3
            || request.debug_context
            || request.context_reset.is_none()
        {
            return false;
        }
        self.callback = Some(request);
        true
    }

    pub(crate) fn fits(size: (u32, u32)) -> bool {
        (1..=1024).contains(&size.0) && (1..=1024).contains(&size.1)
    }

    pub(crate) fn stop(&mut self) {
        self.ready = false;
        self.callback = None;
        self.pixels.clear();
        self.target.stop();
    }
}
