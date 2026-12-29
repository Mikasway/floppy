use crate::quad::Quad;
use crate::shaders::{RECT_VERT, VIDEO_FRAG};
use crate::surface::{GfxError, OUT_H, OUT_W};

const TEX: u32 = 1024;

/// How a frame bigger than the 240x160 texture (a home console's) is scaled to the screen.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum VideoFilter {
    Crisp,
    #[default]
    Sharp,
    Smooth,
    Scanlines,
    Crt,
    Lcd,
    LcdPsp,
    OldTvLow,
    OldTvMedium,
    OldTvHigh,
    ClearPixelsLow,
    ClearPixelsMedium,
    ClearPixelsHigh,
}

impl VideoFilter {
    fn mode(self) -> f32 {
        self as u8 as f32
    }
}

/// Draws a game frame at its own size, scaled by the GPU, kept at its shape or filling the rect.
pub struct VideoPass {
    prog: gl::types::GLuint,
    tex: gl::types::GLuint,
    u_rect: gl::types::GLint,
    u_bright: gl::types::GLint,
    u_frame: gl::types::GLint,
    u_scale: gl::types::GLint,
    u_mode: gl::types::GLint,
    u_frac: gl::types::GLint,
    u_tex: gl::types::GLint,
    frame: (u32, u32),
    /// A hardware core's texture, exactly the size of its frame, drawn instead of `tex`.
    shared: Option<u32>,
}

/// What the video pass needs to know about where it draws.
pub struct VideoPlace {
    /// The picture's rect, in canvas units (OUT_W x OUT_H).
    pub rect: (f32, f32, f32, f32),
    /// Pixels of the framebuffer per canvas unit, across and down.
    pub fbo: [f32; 2],
    pub bright: f32,
    pub filter: VideoFilter,
    pub fill: bool,
    pub aspect: f32,
}

impl VideoPass {
    pub fn new() -> Result<Self, GfxError> {
        let prog = crate::shaders::program(RECT_VERT, VIDEO_FRAG)?;
        let tex = crate::gl::texture(TEX, TEX, gl::LINEAR, gl::CLAMP_TO_EDGE, gl::BGRA, None);
        let (u_rect, u_bright, u_frame, u_scale, u_mode, u_frac, u_tex);
        unsafe {
            gl::UseProgram(prog);
            gl::Uniform1i(crate::gl::uniform_location(prog, "u_game"), 0);
            gl::Uniform2f(
                crate::gl::uniform_location(prog, "u_target"),
                OUT_W as f32,
                OUT_H as f32,
            );
            u_tex = crate::gl::uniform_location(prog, "u_tex");
            u_rect = crate::gl::uniform_location(prog, "u_rect");
            u_bright = crate::gl::uniform_location(prog, "u_bright");
            u_frame = crate::gl::uniform_location(prog, "u_frame");
            u_scale = crate::gl::uniform_location(prog, "u_scale");
            u_mode = crate::gl::uniform_location(prog, "u_mode");
            u_frac = crate::gl::uniform_location(prog, "u_frac");
        }
        Ok(VideoPass {
            prog,
            tex,
            u_rect,
            u_bright,
            u_frame,
            u_scale,
            u_mode,
            u_frac,
            u_tex,
            frame: (0, 0),
            shared: None,
        })
    }

    pub fn has_frame(&self) -> bool {
        self.frame.0 > 0 && self.frame.1 > 0
    }

    pub fn upload(&mut self, w: u32, h: u32, bgra: &[u8]) {
        if w == 0 || h == 0 || w > TEX || h > TEX || bgra.len() < (w * h * 4) as usize {
            return;
        }
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, self.tex);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                w as i32,
                h as i32,
                gl::BGRA,
                gl::UNSIGNED_BYTE,
                bgra.as_ptr() as *const std::ffi::c_void,
            );
        }
        self.frame = (w, h);
        self.shared = None;
    }

    /// Draws this texture from now on, until the next `upload` or `share`.
    pub fn share(&mut self, w: u32, h: u32, texture: u32) {
        self.frame = (w, h);
        self.shared = Some(texture);
    }

    pub fn draw(&self, quad: &Quad, at: &VideoPlace) {
        if !self.has_frame() {
            return;
        }
        let (x, y, w, h) = at.rect;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // The rect's shape on the glass: a canvas unit need not be square on every panel.
        let (px_w, px_h) = (w * at.fbo[0], h * at.fbo[1]);
        let screen = px_w / px_h.max(1.0);
        let aspect = if at.aspect > 0.0 { at.aspect } else { 4.0 / 3.0 };
        let (frac_x, frac_y) = if at.fill {
            (1.0, 1.0)
        } else if aspect < screen {
            (aspect / screen, 1.0)
        } else {
            (1.0, screen / aspect)
        };
        let scale_x = frac_x * px_w / self.frame.0 as f32;
        let scale_y = frac_y * px_h / self.frame.1 as f32;
        let (texture, (tex_w, tex_h)) = match self.shared {
            Some(texture) => (texture, self.frame),
            None => (self.tex, (TEX, TEX)),
        };
        unsafe {
            gl::UseProgram(self.prog);
            gl::Uniform4f(self.u_rect, x, y, w, h);
            gl::Uniform1f(self.u_bright, at.bright);
            gl::Uniform2f(self.u_tex, tex_w as f32, tex_h as f32);
            gl::Uniform2f(self.u_frame, self.frame.0 as f32, self.frame.1 as f32);
            gl::Uniform2f(self.u_scale, scale_x, scale_y);
            gl::Uniform1f(self.u_mode, at.filter.mode());
            gl::Uniform2f(self.u_frac, frac_x, frac_y);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, texture);
        }
        quad.draw();
    }
}

impl Drop for VideoPass {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteTextures(1, &self.tex);
            gl::DeleteProgram(self.prog);
        }
    }
}
