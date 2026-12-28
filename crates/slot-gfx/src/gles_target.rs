use std::ffi::{c_void, CStr};
use std::ptr::null_mut;

use libloading::Library;

use crate::fbdev::{
    gl_proc, open, sym, Egl, Ptr, EGL_ALPHA_SIZE, EGL_BLUE_SIZE, EGL_CONTEXT_CLIENT_VERSION,
    EGL_GREEN_SIZE, EGL_NONE, EGL_OPENGL_ES_API, EGL_RED_SIZE, EGL_RENDERABLE_TYPE,
    EGL_SURFACE_TYPE,
};
use crate::GfxError;

const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_WIDTH: i32 = 0x3057;

type CreatePbuffer = unsafe extern "C" fn(Ptr, Ptr, *const i32) -> Ptr;
type Destroy = unsafe extern "C" fn(Ptr, Ptr) -> u32;

/// A separate context for the hardware-core bench, on EGL's default display.
/// The bench owns this display. A compositor in the same process needs shared display ownership.
pub struct OffscreenGles {
    egl: Egl,
    gles: Library,
    display: Ptr,
    surface: Ptr,
    context: Ptr,
    destroy_context: Destroy,
    destroy_surface: Destroy,
    gl: Gl,
    buffers: Buffers,
    depth: bool,
    stencil: bool,
}

// EGL objects can migrate between threads while their context is detached. The caller must
// release the context before moving the target, as for any EGL context.
unsafe impl Send for OffscreenGles {}

// These function pointers belong to this EGL implementation. They are separate from the
// compositor's global GL dispatch table, which may have been loaded for a different API.
macro_rules! gles_functions {
    ($($field:ident: $signature:ty = $name:literal),+ $(,)?) => {
        struct Gl { $($field: $signature),+ }

        impl Gl {
            fn load(egl: &Egl, gles: &Library) -> Result<Self, GfxError> {
                Ok(Self { $($field: {
                    let address = gl_proc(egl, gles, $name);
                    if address.is_null() {
                        return Err(GfxError::Context(format!("GLES 3 is missing {}", $name)));
                    }
                    // This signature is the EGL driver's C ABI for the named function.
                    unsafe { std::mem::transmute::<*const c_void, $signature>(address) }
                }),+ })
            }
        }
    };
}

gles_functions! {
    get_integer: unsafe extern "C" fn(u32, *mut i32) = "glGetIntegerv",
    gen_framebuffers: unsafe extern "C" fn(i32, *mut u32) = "glGenFramebuffers",
    gen_renderbuffers: unsafe extern "C" fn(i32, *mut u32) = "glGenRenderbuffers",
    bind_framebuffer: unsafe extern "C" fn(u32, u32) = "glBindFramebuffer",
    bind_renderbuffer: unsafe extern "C" fn(u32, u32) = "glBindRenderbuffer",
    storage: unsafe extern "C" fn(u32, u32, i32, i32) = "glRenderbufferStorage",
    attach: unsafe extern "C" fn(u32, u32, u32, u32) = "glFramebufferRenderbuffer",
    status: unsafe extern "C" fn(u32) -> u32 = "glCheckFramebufferStatus",
    delete_framebuffers: unsafe extern "C" fn(i32, *const u32) = "glDeleteFramebuffers",
    delete_renderbuffers: unsafe extern "C" fn(i32, *const u32) = "glDeleteRenderbuffers",
    read: unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void) = "glReadPixels",
    pixel_store: unsafe extern "C" fn(u32, i32) = "glPixelStorei",
    bind_buffer: unsafe extern "C" fn(u32, u32) = "glBindBuffer",
    error: unsafe extern "C" fn() -> u32 = "glGetError",
}

#[derive(Default)]
struct Buffers {
    framebuffer: u32,
    color: u32,
    depth: u32,
    size: (u32, u32),
}

impl Buffers {
    fn delete(self, api: &Gl) {
        unsafe {
            (api.delete_framebuffers)(1, &self.framebuffer);
            (api.delete_renderbuffers)(2, [self.color, self.depth].as_ptr());
        }
    }
}

impl OffscreenGles {
    pub fn open(size: (u32, u32), depth: bool, stencil: bool) -> Result<Self, GfxError> {
        let egl = Egl::load()?;
        let gles = open("libGLESv2.so.2").or_else(|_| open("libGLESv2.so"))?;
        let display = unsafe { (egl.get_display)(null_mut()) };
        if display.is_null() || unsafe { (egl.initialize)(display, null_mut(), null_mut()) } == 0 {
            return Err(egl.fail("eglInitialize"));
        }
        let mut target = Self::open_display(egl, gles, display, depth, stencil)?;
        target.make_current()?;
        let result = target.resize(size);
        target.release_current();
        result?;
        Ok(target)
    }

    fn open_display(
        egl: Egl,
        gles: Library,
        display: Ptr,
        depth: bool,
        stencil: bool,
    ) -> Result<Self, GfxError> {
        let mut surface = null_mut();
        let mut context = null_mut();
        // Resolve teardown first so each later failure can release the EGL objects it owns.
        unsafe {
            let destroy_context = sym::<Destroy>(&egl.lib, "eglDestroyContext");
            let destroy_surface = sym::<Destroy>(&egl.lib, "eglDestroySurface");
            let result = (|| {
                let create = sym::<CreatePbuffer>(&egl.lib, "eglCreatePbufferSurface")?;
                destroy_context
                    .as_ref()
                    .map_err(|e| GfxError::Context(e.to_string()))?;
                destroy_surface
                    .as_ref()
                    .map_err(|e| GfxError::Context(e.to_string()))?;
                if (egl.bind_api)(EGL_OPENGL_ES_API) == 0 {
                    return Err(egl.fail("eglBindAPI"));
                }
                let attrs = [
                    EGL_SURFACE_TYPE,
                    EGL_PBUFFER_BIT,
                    EGL_RENDERABLE_TYPE,
                    EGL_OPENGL_ES3_BIT,
                    EGL_RED_SIZE,
                    8,
                    EGL_GREEN_SIZE,
                    8,
                    EGL_BLUE_SIZE,
                    8,
                    EGL_ALPHA_SIZE,
                    8,
                    EGL_NONE,
                ];
                let (mut config, mut count) = (null_mut(), 0);
                if (egl.choose_config)(display, attrs.as_ptr(), &mut config, 1, &mut count) == 0
                    || count == 0
                {
                    return Err(egl.fail("eglChooseConfig GLES 3"));
                }
                let attrs = [EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE];
                surface = create(display, config, attrs.as_ptr());
                if surface.is_null() {
                    return Err(egl.fail("eglCreatePbufferSurface"));
                }
                let attrs = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
                context = (egl.create_context)(display, config, null_mut(), attrs.as_ptr());
                if context.is_null() {
                    return Err(egl.fail("eglCreateContext GLES 3"));
                }
                if (egl.make_current)(display, surface, surface, context) == 0 {
                    return Err(egl.fail("eglMakeCurrent GLES 3"));
                }
                let gl = Gl::load(&egl, &gles);
                (egl.make_current)(display, null_mut(), null_mut(), null_mut());
                gl
            })();
            match (result, destroy_context, destroy_surface) {
                (Ok(gl), Ok(destroy_context), Ok(destroy_surface)) => Ok(Self {
                    egl,
                    gles,
                    display,
                    surface,
                    context,
                    destroy_context,
                    destroy_surface,
                    gl,
                    buffers: Buffers::default(),
                    depth,
                    stencil,
                }),
                (Err(error), destroy_context, destroy_surface) => {
                    if let Ok(destroy) = destroy_context {
                        if !context.is_null() {
                            destroy(display, context);
                        }
                    }
                    if let Ok(destroy) = destroy_surface {
                        if !surface.is_null() {
                            destroy(display, surface);
                        }
                    }
                    (egl.terminate)(display);
                    Err(error)
                }
                _ => unreachable!("teardown functions are required before allocation"),
            }
        }
    }

    /// Leave the context bound on this thread until `release_current`.
    pub fn make_current(&mut self) -> Result<(), GfxError> {
        if unsafe {
            (self.egl.make_current)(self.display, self.surface, self.surface, self.context)
        } == 0
        {
            return Err(self.egl.fail("eglMakeCurrent GLES 3"));
        }
        Ok(())
    }

    pub fn release_current(&mut self) {
        unsafe {
            (self.egl.make_current)(self.display, null_mut(), null_mut(), null_mut());
        }
    }

    pub fn framebuffer(&self) -> u32 {
        self.buffers.framebuffer
    }

    pub fn proc_address(&self, name: &CStr) -> Option<unsafe extern "C" fn()> {
        let address = gl_proc(&self.egl, &self.gles, name.to_str().ok()?);
        (!address.is_null()).then(|| unsafe {
            std::mem::transmute::<*const c_void, unsafe extern "C" fn()>(address)
        })
    }

    /// Requires a current context. A failed allocation keeps the previous FBO intact.
    pub fn resize(&mut self, size: (u32, u32)) -> Result<(), GfxError> {
        if !(1..=1024).contains(&size.0) || !(1..=1024).contains(&size.1) {
            return Err(GfxError::Context(format!(
                "GLES framebuffer {}x{}",
                size.0, size.1
            )));
        }
        if size == self.buffers.size {
            return Ok(());
        }
        let (w, h) = (size.0 as i32, size.1 as i32);
        let api = &self.gl;
        let mut next = Buffers {
            size,
            ..Buffers::default()
        };
        let old_bindings = self.bindings();
        let mut renderbuffer = 0;
        unsafe {
            (api.get_integer)(gl::RENDERBUFFER_BINDING, &mut renderbuffer);
            (api.gen_framebuffers)(1, &mut next.framebuffer);
            (api.gen_renderbuffers)(1, &mut next.color);
            (api.bind_framebuffer)(gl::FRAMEBUFFER, next.framebuffer);
            (api.bind_renderbuffer)(gl::RENDERBUFFER, next.color);
            (api.storage)(gl::RENDERBUFFER, gl::RGBA8, w, h);
            (api.attach)(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::RENDERBUFFER,
                next.color,
            );
            if self.depth {
                let (format, attachment) = if self.stencil {
                    (gl::DEPTH24_STENCIL8, gl::DEPTH_STENCIL_ATTACHMENT)
                } else {
                    (gl::DEPTH_COMPONENT24, gl::DEPTH_ATTACHMENT)
                };
                (api.gen_renderbuffers)(1, &mut next.depth);
                (api.bind_renderbuffer)(gl::RENDERBUFFER, next.depth);
                (api.storage)(gl::RENDERBUFFER, format, w, h);
                (api.attach)(gl::FRAMEBUFFER, attachment, gl::RENDERBUFFER, next.depth);
            }
            let status = (api.status)(gl::FRAMEBUFFER);
            let success = status == gl::FRAMEBUFFER_COMPLETE && next.framebuffer != 0;
            let replacement = |binding| {
                if success && self.buffers.framebuffer != 0 && binding == self.buffers.framebuffer {
                    next.framebuffer
                } else {
                    binding
                }
            };
            (api.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, replacement(old_bindings.0));
            (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, replacement(old_bindings.1));
            (api.bind_renderbuffer)(gl::RENDERBUFFER, renderbuffer as u32);
            if !success {
                next.delete(api);
                return Err(GfxError::Context(format!(
                    "GLES 3 framebuffer incomplete: 0x{status:x}"
                )));
            }
        }
        std::mem::replace(&mut self.buffers, next).delete(api);
        Ok(())
    }

    fn bindings(&self) -> (u32, u32) {
        let (mut draw, mut read) = (0, 0);
        unsafe {
            (self.gl.get_integer)(gl::DRAW_FRAMEBUFFER_BINDING, &mut draw);
            (self.gl.get_integer)(gl::READ_FRAMEBUFFER_BINDING, &mut read);
        }
        (draw as u32, read as u32)
    }

    /// Requires a current context. Restores the core's pixel-pack state after reading.
    pub fn read_rgba(&mut self, width: u32, height: u32, out: &mut [u8]) -> bool {
        if width == 0
            || height == 0
            || width > self.buffers.size.0
            || height > self.buffers.size.1
            || out.len() != width as usize * height as usize * 4
        {
            return false;
        }
        let api = &self.gl;
        let mut pbo = 0;
        let pack = [
            gl::PACK_ALIGNMENT,
            gl::PACK_ROW_LENGTH,
            gl::PACK_SKIP_ROWS,
            gl::PACK_SKIP_PIXELS,
        ];
        let mut saved = [0; 4];
        let (_, prior_read) = self.bindings();
        unsafe {
            (api.get_integer)(gl::PIXEL_PACK_BUFFER_BINDING, &mut pbo);
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, 0);
            (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, self.buffers.framebuffer);
            for ((token, old), value) in pack.into_iter().zip(&mut saved).zip([4, 0, 0, 0]) {
                (api.get_integer)(token, old);
                (api.pixel_store)(token, value);
            }
            (api.read)(
                0,
                0,
                width as i32,
                height as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                out.as_mut_ptr().cast(),
            );
            let ok = (api.error)() == gl::NO_ERROR;
            for (token, old) in pack.into_iter().zip(saved) {
                (api.pixel_store)(token, old);
            }
            (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, prior_read);
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, pbo as u32);
            ok
        }
    }
}

impl Drop for OffscreenGles {
    fn drop(&mut self) {
        // Neither the FBO nor renderbuffers outlive their private EGL context.
        self.release_current();
        unsafe {
            (self.destroy_context)(self.display, self.context);
            (self.destroy_surface)(self.display, self.surface);
            (self.egl.terminate)(self.display);
        }
    }
}
