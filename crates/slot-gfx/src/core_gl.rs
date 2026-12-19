//! SPIKE (psp-gpu, throwaway): a GL context for a core that draws with the GPU (PPSSPP).
//!
//! Idea taken from ProtoZero (GPL-3, omega-gfx fbdev.rs/gpu.rs), written anew here: the
//! emulator's thread gets an OpenGL ES 3 context sharing the compositor's objects, on a 1x1
//! pbuffer. The core draws into one framebuffer; each frame is copied (flipped to the
//! top-down layout the video pass samples) into one of three textures that take turns, with a
//! fence the compositor waits on before drawing it.
//!
//! Only on the fbdev surface, only when the spike marker is on the card.

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use libloading::Library;

use crate::fbdev::{open, sym, Egl, Ptr};

/// The card file that turns the spike on (read at start; PPSSPP then plays on the core).
pub const MARKER: &str = "/mnt/sdcard/System/PPSSPP/gpu-spike";

/// Size of the core's framebuffer and of the textures frames are handed over in: the video
/// pass's own texture size, so its sampling maths stays as is.
const SIZE: i32 = 1024;
const RING: usize = 3;

const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;

pub fn wanted() -> bool {
    std::path::Path::new(MARKER).exists()
}

struct Share {
    display: usize,
    context: usize,
}

static SHARE: Mutex<Option<Share>> = Mutex::new(None);

/// The compositor's display and ES 3 context, offered by the fbdev surface.
pub(crate) fn offer(display: Ptr, context: Ptr) {
    *SHARE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Share {
        display: display as usize,
        context: context as usize,
    });
}

/// Whether a context can be lent to a core.
pub fn offered() -> bool {
    SHARE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// A frame the core drew, for the compositor.
pub struct GpuFrame {
    pub tex: u32,
    fence: usize,
    pub w: u32,
    pub h: u32,
}

impl GpuFrame {
    /// Waits on the compositor's context for the copy to be done, and lets the fence go.
    pub fn wait(&mut self) {
        if self.fence != 0 {
            unsafe {
                let sync = self.fence as gl::types::GLsync;
                gl::WaitSync(sync, 0, gl::TIMEOUT_IGNORED);
                gl::DeleteSync(sync);
            }
            self.fence = 0;
        }
    }
}

static FRAME: Mutex<Option<GpuFrame>> = Mutex::new(None);
static LIVE: AtomicBool = AtomicBool::new(false);

/// The latest frame the core drew, once.
pub fn take_frame() -> Option<GpuFrame> {
    FRAME.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Whether a core is drawing with the GPU now.
pub fn live() -> bool {
    LIVE.load(Ordering::Acquire)
}

type CreatePbuffer = unsafe extern "C" fn(Ptr, Ptr, *const i32) -> Ptr;
type Destroy = unsafe extern "C" fn(Ptr, Ptr) -> u32;

struct Target {
    fbo: u32,
    tex: u32,
    depth: u32,
}

impl Target {
    unsafe fn new(depth: bool) -> Option<Target> {
        let (mut fbo, mut tex, mut rb) = (0, 0, 0);
        gl::GenTextures(1, &mut tex);
        gl::BindTexture(gl::TEXTURE_2D, tex);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA8 as i32,
            SIZE,
            SIZE,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            std::ptr::null(),
        );
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::GenFramebuffers(1, &mut fbo);
        gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
        gl::FramebufferTexture2D(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, tex, 0);
        if depth {
            gl::GenRenderbuffers(1, &mut rb);
            gl::BindRenderbuffer(gl::RENDERBUFFER, rb);
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl::DEPTH24_STENCIL8, SIZE, SIZE);
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::DEPTH_STENCIL_ATTACHMENT,
                gl::RENDERBUFFER,
                rb,
            );
        }
        let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
        let t = Target {
            fbo,
            tex,
            depth: rb,
        };
        if status != gl::FRAMEBUFFER_COMPLETE {
            eprintln!("slot: psp-gpu: framebuffer incomplete 0x{status:x}");
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            t.delete();
            return None;
        }
        gl::Viewport(0, 0, SIZE, SIZE);
        gl::ClearColor(0.0, 0.0, 0.0, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT | gl::STENCIL_BUFFER_BIT);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        Some(t)
    }

    unsafe fn delete(&self) {
        gl::DeleteFramebuffers(1, &self.fbo);
        if self.depth != 0 {
            gl::DeleteRenderbuffers(1, &self.depth);
        }
        gl::DeleteTextures(1, &self.tex);
    }
}

struct CoreGl {
    egl: Egl,
    gles: Library,
    destroy_surface: Destroy,
    destroy_context: Destroy,
    display: Ptr,
    surface: Ptr,
    context: Ptr,
    core: Target,
    ring: Vec<Target>,
    next: usize,
}

// SAFETY: only ever used from the emulator's thread that made it (kept in a thread-local).
thread_local! {
    static CORE: std::cell::RefCell<Option<CoreGl>> = const { std::cell::RefCell::new(None) };
}

/// Makes the shared context current on the calling thread; returns the core's framebuffer.
pub fn begin() -> Option<u32> {
    end();
    let made = unsafe { make() };
    match made {
        Ok(c) => {
            let fbo = c.core.fbo;
            CORE.with(|cell| *cell.borrow_mut() = Some(c));
            LIVE.store(true, Ordering::Release);
            Some(fbo)
        }
        Err(e) => {
            eprintln!("slot: psp-gpu: {e}");
            None
        }
    }
}

unsafe fn make() -> Result<CoreGl, String> {
    let (display, share) = {
        let s = SHARE.lock().unwrap_or_else(|e| e.into_inner());
        let s = s.as_ref().ok_or("no shared context offered")?;
        (s.display as Ptr, s.context as Ptr)
    };
    let egl = Egl::load().map_err(|e| e.to_string())?;
    let gles = open("libGLESv2.so.2")
        .or_else(|_| open("libGLESv2.so"))
        .map_err(|e| e.to_string())?;
    let create_pbuffer: CreatePbuffer =
        sym(&egl.lib, "eglCreatePbufferSurface").map_err(|e| e.to_string())?;
    let destroy_surface: Destroy = sym(&egl.lib, "eglDestroySurface").map_err(|e| e.to_string())?;
    let destroy_context: Destroy = sym(&egl.lib, "eglDestroyContext").map_err(|e| e.to_string())?;
    let attrs = [
        crate::fbdev::EGL_SURFACE_TYPE,
        EGL_PBUFFER_BIT,
        crate::fbdev::EGL_RENDERABLE_TYPE,
        EGL_OPENGL_ES3_BIT,
        crate::fbdev::EGL_RED_SIZE,
        8,
        crate::fbdev::EGL_GREEN_SIZE,
        8,
        crate::fbdev::EGL_BLUE_SIZE,
        8,
        crate::fbdev::EGL_NONE,
    ];
    let mut config: Ptr = std::ptr::null_mut();
    let mut found = 0;
    if (egl.choose_config)(display, attrs.as_ptr(), &mut config, 1, &mut found) == 0 || found == 0
    {
        return Err(format!("{}", egl.fail("eglChooseConfig (es3 pbuffer)")));
    }
    let pb = [EGL_WIDTH, 1, EGL_HEIGHT, 1, crate::fbdev::EGL_NONE];
    let surface = create_pbuffer(display, config, pb.as_ptr());
    if surface.is_null() {
        return Err(format!("{}", egl.fail("eglCreatePbufferSurface")));
    }
    let ca = [crate::fbdev::EGL_CONTEXT_CLIENT_VERSION, 3, crate::fbdev::EGL_NONE];
    let context = (egl.create_context)(display, config, share, ca.as_ptr());
    if context.is_null() {
        destroy_surface(display, surface);
        return Err(format!("{}", egl.fail("eglCreateContext (shared es3)")));
    }
    if (egl.make_current)(display, surface, surface, context) == 0 {
        let e = format!("{}", egl.fail("eglMakeCurrent (core)"));
        destroy_context(display, context);
        destroy_surface(display, surface);
        return Err(e);
    }
    let Some(core) = Target::new(true) else {
        return Err("core framebuffer".into());
    };
    let mut ring = Vec::with_capacity(RING);
    for _ in 0..RING {
        match Target::new(false) {
            Some(t) => ring.push(t),
            None => {
                core.delete();
                ring.iter().for_each(|t| t.delete());
                return Err("ring framebuffer".into());
            }
        }
    }
    let version = gl::GetString(gl::VERSION);
    if !version.is_null() {
        eprintln!(
            "slot: psp-gpu: core context {}",
            CStr::from_ptr(version as *const c_char).to_string_lossy()
        );
    }
    Ok(CoreGl {
        egl,
        gles,
        destroy_surface,
        destroy_context,
        display,
        surface,
        context,
        core,
        ring,
        next: 0,
    })
}

pub fn proc_address(name: *const c_char) -> *const c_void {
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    CORE.with(|cell| match cell.borrow().as_ref() {
        Some(c) => crate::fbdev::gl_proc(&c.egl, &c.gles, &name),
        None => std::ptr::null(),
    })
}

/// The core drew `w` by `h` at the bottom left of its framebuffer: copied, flipped, into the
/// next texture, fenced, and offered to the compositor.
pub fn finish(w: u32, h: u32) {
    CORE.with(|cell| {
        let mut b = cell.borrow_mut();
        let Some(c) = b.as_mut() else {
            return;
        };
        let (w, h) = (w.min(SIZE as u32) as i32, h.min(SIZE as u32) as i32);
        let t = &c.ring[c.next];
        c.next = (c.next + 1) % RING;
        let fence = unsafe {
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, c.core.fbo);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, t.fbo);
            gl::BlitFramebuffer(0, 0, w, h, 0, h, w, 0, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            let f = gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
            gl::Flush();
            f as usize
        };
        let old = FRAME.lock().unwrap_or_else(|e| e.into_inner()).replace(GpuFrame {
            tex: t.tex,
            fence,
            w: w as u32,
            h: h as u32,
        });
        if let Some(old) = old {
            if old.fence != 0 {
                unsafe { gl::DeleteSync(old.fence as gl::types::GLsync) };
            }
        }
    });
}

/// Frees the framebuffers and the context of the calling thread.
pub fn end() {
    LIVE.store(false, Ordering::Release);
    if let Some(old) = FRAME.lock().unwrap_or_else(|e| e.into_inner()).take() {
        if old.fence != 0 {
            unsafe { gl::DeleteSync(old.fence as gl::types::GLsync) };
        }
    }
    CORE.with(|cell| {
        let Some(c) = cell.borrow_mut().take() else {
            return;
        };
        unsafe {
            gl::Finish();
            c.core.delete();
            c.ring.iter().for_each(|t| t.delete());
            (c.egl.make_current)(
                c.display,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            (c.destroy_context)(c.display, c.context);
            (c.destroy_surface)(c.display, c.surface);
        }
        eprintln!("slot: psp-gpu: core context released");
    });
}
