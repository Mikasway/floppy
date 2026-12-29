use std::ffi::{c_void, CStr};
use std::ptr::null_mut;
use std::sync::Arc;

use libloading::Library;

use crate::fbdev::{
    gl_proc, screen_display, sym, Egl, EglDisplay, Ptr, EGL_ALPHA_SIZE, EGL_BLUE_SIZE, EGL_CONTEXT_CLIENT_VERSION,
    EGL_GREEN_SIZE, EGL_NONE, EGL_OPENGL_ES_API, EGL_RED_SIZE, EGL_RENDERABLE_TYPE,
    EGL_SURFACE_TYPE,
};
use crate::GfxError;

const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_WIDTH: i32 = 0x3057;

type CreatePbuffer = unsafe extern "C" fn(Ptr, Ptr, *const i32) -> Ptr;

/// The most rounds of errors a core can have left behind: a driver keeps one flag per kind.
const LEFT_ERRORS: u32 = 16;

/// The context a hardware core draws in. With the fbdev screen open it is on the same display and
/// shares its textures; without one (the bench) it has a display of its own.
pub struct OffscreenGles {
    root: Arc<EglDisplay>,
    surface: Ptr,
    context: Ptr,
    /// Whether the screen can draw this context's textures.
    shares: bool,
    gl: Gl,
    /// Draws into the textures handed to the screen.
    copy: u32,
    small: Small,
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
    delete_buffers: unsafe extern "C" fn(i32, *const u32) = "glDeleteBuffers",
    gen_buffers: unsafe extern "C" fn(i32, *mut u32) = "glGenBuffers",
    buffer_data: unsafe extern "C" fn(u32, isize, *const c_void, u32) = "glBufferData",
    map: unsafe extern "C" fn(u32, isize, isize, u32) -> *mut c_void = "glMapBufferRange",
    unmap: unsafe extern "C" fn(u32) -> u8 = "glUnmapBuffer",
    gen_textures: unsafe extern "C" fn(i32, *mut u32) = "glGenTextures",
    delete_textures: unsafe extern "C" fn(i32, *const u32) = "glDeleteTextures",
    bind_texture: unsafe extern "C" fn(u32, u32) = "glBindTexture",
    texture_storage: unsafe extern "C" fn(u32, i32, u32, i32, i32) = "glTexStorage2D",
    texture_parameter: unsafe extern "C" fn(u32, u32, i32) = "glTexParameteri",
    attach_texture: unsafe extern "C" fn(u32, u32, u32, u32, i32) = "glFramebufferTexture2D",
    blit: unsafe extern "C" fn(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32) = "glBlitFramebuffer",
    is_enabled: unsafe extern "C" fn(u32) -> u8 = "glIsEnabled",
    enable: unsafe extern "C" fn(u32) = "glEnable",
    disable: unsafe extern "C" fn(u32) = "glDisable",
    fence: unsafe extern "C" fn(u32, u32) -> usize = "glFenceSync",
    wait: unsafe extern "C" fn(usize, u32, u64) = "glWaitSync",
    delete_fence: unsafe extern "C" fn(usize) = "glDeleteSync",
    flush: unsafe extern "C" fn() = "glFlush",
    error: unsafe extern "C" fn() -> u32 = "glGetError",
}

/// The small copy kept for thumbnails: read into a buffer at one call, taken at a later one.
#[derive(Default)]
struct Small {
    framebuffer: u32,
    color: u32,
    pixels: u32,
    size: (u32, u32),
    asked: bool,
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
        let root = match screen_display() {
            Some(screen) => screen,
            None => Arc::new(EglDisplay::open()?),
        };
        let mut target = Self::open_on(root, depth, stencil)?;
        target.make_current()?;
        let result = target.resize(size);
        target.release_current();
        result?;
        Ok(target)
    }

    fn open_on(root: Arc<EglDisplay>, depth: bool, stencil: bool) -> Result<Self, GfxError> {
        let mut surface = null_mut();
        let mut context = null_mut();
        let EglDisplay { egl, gles, display, screen } = &*root;
        let display = *display;
        unsafe {
            let result = (|| {
                let create = sym::<CreatePbuffer>(&egl.lib, "eglCreatePbufferSurface")?;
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
                context = (egl.create_context)(display, config, *screen, attrs.as_ptr());
                if context.is_null() {
                    return Err(egl.fail("eglCreateContext GLES 3"));
                }
                if (egl.make_current)(display, surface, surface, context) == 0 {
                    return Err(egl.fail("eglMakeCurrent GLES 3"));
                }
                let gl = Gl::load(egl, gles);
                (egl.make_current)(display, null_mut(), null_mut(), null_mut());
                gl
            })();
            match result {
                Ok(gl) => Ok(Self {
                    shares: !screen.is_null(),
                    surface,
                    context,
                    gl,
                    copy: 0,
                    small: Small::default(),
                    buffers: Buffers::default(),
                    depth,
                    stencil,
                    root,
                }),
                Err(error) => {
                    if !context.is_null() {
                        (egl.destroy_context)(display, context);
                    }
                    if !surface.is_null() {
                        (egl.destroy_surface)(display, surface);
                    }
                    Err(error)
                }
            }
        }
    }

    /// Leave the context bound on this thread until `release_current`.
    pub fn make_current(&mut self) -> Result<(), GfxError> {
        let EglDisplay { egl, display, .. } = &*self.root;
        if unsafe { (egl.make_current)(*display, self.surface, self.surface, self.context) } == 0 {
            return Err(egl.fail("eglMakeCurrent GLES 3"));
        }
        Ok(())
    }

    pub fn release_current(&mut self) {
        let EglDisplay { egl, display, .. } = &*self.root;
        unsafe {
            (egl.make_current)(*display, null_mut(), null_mut(), null_mut());
        }
    }

    pub fn framebuffer(&self) -> u32 {
        self.buffers.framebuffer
    }

    pub fn proc_address(&self, name: &CStr) -> Option<unsafe extern "C" fn()> {
        let address = gl_proc(&self.root.egl, &self.root.gles, name.to_str().ok()?);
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
            self.forget_errors();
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

impl OffscreenGles {
    /// Errors the core left are its own: they say nothing of the calls made after them.
    fn forget_errors(&self) {
        for _ in 0..LEFT_ERRORS {
            if unsafe { (self.gl.error)() } == gl::NO_ERROR {
                break;
            }
        }
    }

    /// Whether the screen can draw what `share_frame` gives.
    pub fn shares_screen(&self) -> bool {
        self.shares
    }

    /// Copies the picture, top row first, into a texture the screen can draw, and gives it with
    /// the fence the screen waits for. `spare` is a texture of this size the screen is done with,
    /// and its own fence. Requires a current context; the core's bindings are put back.
    pub fn share_frame(
        &mut self,
        size: (u32, u32),
        bottom_left: bool,
        spare: Option<(u32, usize)>,
    ) -> Option<(u32, usize)> {
        let api = &self.gl;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let texture = match spare {
            Some((texture, fence)) => {
                if fence != 0 {
                    unsafe {
                        (api.wait)(fence, 0, gl::TIMEOUT_IGNORED);
                        (api.delete_fence)(fence);
                    }
                }
                texture
            }
            None => self.new_texture(w, h),
        };
        unsafe {
            if self.copy == 0 {
                (api.gen_framebuffers)(1, &mut self.copy);
            }
            let ok = self.copy_picture(self.copy, size, bottom_left, (w, h), gl::NEAREST, || {
                (api.attach_texture)(
                    gl::DRAW_FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D,
                    texture,
                    0,
                );
            });
            let fence = match ok {
                true => (api.fence)(gl::SYNC_GPU_COMMANDS_COMPLETE, 0),
                false => 0,
            };
            // The screen's context can only wait for a fence that has left this one.
            (api.flush)();
            if fence == 0 {
                (api.delete_textures)(1, &texture);
                return None;
            }
            Some((texture, fence))
        }
    }

    fn new_texture(&self, w: i32, h: i32) -> u32 {
        let api = &self.gl;
        let (mut texture, mut bound) = (0, 0);
        unsafe {
            (api.get_integer)(gl::TEXTURE_BINDING_2D, &mut bound);
            (api.gen_textures)(1, &mut texture);
            (api.bind_texture)(gl::TEXTURE_2D, texture);
            (api.texture_storage)(gl::TEXTURE_2D, 1, gl::RGBA8, w, h);
            for (what, value) in [
                (gl::TEXTURE_MIN_FILTER, gl::LINEAR),
                (gl::TEXTURE_MAG_FILTER, gl::LINEAR),
                (gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE),
                (gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE),
            ] {
                (api.texture_parameter)(gl::TEXTURE_2D, what, value as i32);
            }
            (api.bind_texture)(gl::TEXTURE_2D, bound as u32);
        }
        texture
    }

    /// Copies the core's picture into `into`, scaled and turned top row first. `attach` runs with
    /// `into` bound to draw. False when that framebuffer cannot be drawn into.
    unsafe fn copy_picture(
        &self,
        into: u32,
        size: (u32, u32),
        bottom_left: bool,
        to: (i32, i32),
        filter: u32,
        attach: impl FnOnce(),
    ) -> bool {
        let api = &self.gl;
        let (draw, read) = self.bindings();
        // A copy between framebuffers is cut by the scissor.
        let scissor = (api.is_enabled)(gl::SCISSOR_TEST) != 0;
        if scissor {
            (api.disable)(gl::SCISSOR_TEST);
        }
        (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, self.buffers.framebuffer);
        (api.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, into);
        attach();
        let ok = (api.status)(gl::DRAW_FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE;
        if ok {
            let (y0, y1) = if bottom_left { (to.1, 0) } else { (0, to.1) };
            let (w, h) = (size.0 as i32, size.1 as i32);
            (api.blit)(0, 0, w, h, 0, y0, to.0, y1, gl::COLOR_BUFFER_BIT, filter);
        }
        (api.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, draw);
        (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, read);
        if scissor {
            (api.enable)(gl::SCISSOR_TEST);
        }
        ok
    }

    /// Gives the small copy asked for at the last call, as BGRA, and asks for one of the picture
    /// there is now. Requires a current context.
    pub fn read_small(
        &mut self,
        size: (u32, u32),
        bottom_left: bool,
        small: (u32, u32),
    ) -> Option<Vec<u8>> {
        let (w, h) = (small.0 as i32, small.1 as i32);
        let bytes = small.0 as usize * small.1 as usize * 4;
        if bytes == 0 {
            return None;
        }
        if self.small.size != small {
            self.new_small(small, bytes);
        }
        let api = &self.gl;
        let mut pbo = 0;
        let mut out = None;
        unsafe {
            (api.get_integer)(gl::PIXEL_PACK_BUFFER_BINDING, &mut pbo);
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, self.small.pixels);
            if self.small.asked {
                let at = (api.map)(gl::PIXEL_PACK_BUFFER, 0, bytes as isize, gl::MAP_READ_BIT);
                if !at.is_null() {
                    let mut copy = std::slice::from_raw_parts(at as *const u8, bytes).to_vec();
                    (api.unmap)(gl::PIXEL_PACK_BUFFER);
                    for pixel in copy.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                        pixel[3] = 255;
                    }
                    out = Some(copy);
                }
            }
            let (into, color) = (self.small.framebuffer, self.small.color);
            self.small.asked =
                self.copy_picture(into, size, bottom_left, (w, h), gl::LINEAR, || {
                    (api.attach)(
                        gl::DRAW_FRAMEBUFFER,
                        gl::COLOR_ATTACHMENT0,
                        gl::RENDERBUFFER,
                        color,
                    );
                });
            if self.small.asked {
                let (_, read) = self.bindings();
                (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, into);
                let pack = [
                    (gl::PACK_ALIGNMENT, 4),
                    (gl::PACK_ROW_LENGTH, 0),
                    (gl::PACK_SKIP_ROWS, 0),
                    (gl::PACK_SKIP_PIXELS, 0),
                ];
                let saved = pack.map(|(token, value)| {
                    let mut old = 0;
                    (api.get_integer)(token, &mut old);
                    (api.pixel_store)(token, value);
                    (token, old)
                });
                // Into the buffer, not memory: the call returns before the GPU is done.
                (api.read)(0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, null_mut());
                for (token, old) in saved {
                    (api.pixel_store)(token, old);
                }
                (api.bind_framebuffer)(gl::READ_FRAMEBUFFER, read);
            }
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, pbo as u32);
        }
        out
    }

    fn new_small(&mut self, size: (u32, u32), bytes: usize) {
        let api = &self.gl;
        let small = &mut self.small;
        let (mut renderbuffer, mut pbo) = (0, 0);
        unsafe {
            (api.get_integer)(gl::RENDERBUFFER_BINDING, &mut renderbuffer);
            (api.get_integer)(gl::PIXEL_PACK_BUFFER_BINDING, &mut pbo);
            if small.framebuffer == 0 {
                (api.gen_framebuffers)(1, &mut small.framebuffer);
                (api.gen_renderbuffers)(1, &mut small.color);
                (api.gen_buffers)(1, &mut small.pixels);
            }
            (api.bind_renderbuffer)(gl::RENDERBUFFER, small.color);
            (api.storage)(gl::RENDERBUFFER, gl::RGBA8, size.0 as i32, size.1 as i32);
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, small.pixels);
            (api.buffer_data)(
                gl::PIXEL_PACK_BUFFER,
                bytes as isize,
                std::ptr::null(),
                gl::STREAM_READ,
            );
            (api.bind_buffer)(gl::PIXEL_PACK_BUFFER, pbo as u32);
            (api.bind_renderbuffer)(gl::RENDERBUFFER, renderbuffer as u32);
        }
        small.size = size;
        small.asked = false;
    }
}

impl Drop for OffscreenGles {
    fn drop(&mut self) {
        // Framebuffers go with their context. Renderbuffers and the buffer belong to the shared
        // group, so with a screen they would stay: they are deleted by hand. The textures handed
        // to the screen are not: it may still be drawing one, and deletes them itself.
        if self.make_current().is_ok() {
            let small = std::mem::take(&mut self.small);
            std::mem::take(&mut self.buffers).delete(&self.gl);
            unsafe {
                (self.gl.delete_renderbuffers)(1, &small.color);
                (self.gl.delete_buffers)(1, &small.pixels);
            }
        }
        self.release_current();
        let EglDisplay { egl, display, .. } = &*self.root;
        unsafe {
            (egl.destroy_context)(*display, self.context);
            (egl.destroy_surface)(*display, self.surface);
        }
    }
}
