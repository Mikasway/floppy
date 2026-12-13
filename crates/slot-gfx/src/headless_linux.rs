//! Offscreen OpenGL for host tests and the recorder, without an X or Wayland window.
use crate::surface::{GfxError, Surface, OUT_H, OUT_W};
use glutin::api::egl::{
    context::PossiblyCurrentContext, device::Device, display::Display,
    surface::Surface as EglSurface,
};
use glutin::config::{Api, ConfigSurfaceTypes, ConfigTemplateBuilder};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentGlContext,
    Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{PbufferSurface, SurfaceAttributesBuilder};
use std::ffi::{c_void, CString};
use std::num::NonZeroU32;

pub struct HeadlessSurface {
    context: PossiblyCurrentContext,
    surface: EglSurface<PbufferSurface>,
}

fn err(e: glutin::error::Error) -> GfxError {
    GfxError::Context(e.to_string())
}

impl HeadlessSurface {
    pub fn new() -> Result<Self, GfxError> {
        let mut last = GfxError::Context("no EGL device".into());
        for device in Device::query_devices().map_err(err)? {
            match Self::open(&device) {
                Ok(surface) => return Ok(surface),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn open(device: &Device) -> Result<Self, GfxError> {
        let template = ConfigTemplateBuilder::new()
            .with_api(Api::OPENGL)
            .with_surface_type(ConfigSurfaceTypes::PBUFFER)
            .build();
        let attrs = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .with_profile(GlProfile::Core)
            .build(None);
        let size = SurfaceAttributesBuilder::<PbufferSurface>::new().build(
            NonZeroU32::new(OUT_W).unwrap(),
            NonZeroU32::new(OUT_H).unwrap(),
        );
        // No native window handles. The config, surface and context share one EGL display.
        let (context, surface) = unsafe {
            let display = Display::with_device(device, None).map_err(err)?;
            let config = display
                .find_configs(template)
                .map_err(err)?
                .next()
                .ok_or_else(|| GfxError::Context("no OpenGL pbuffer config".into()))?;
            let context = display.create_context(&config, &attrs).map_err(err)?;
            let surface = display
                .create_pbuffer_surface(&config, &size)
                .map_err(err)?;
            (context, surface)
        };
        let context = context.make_current(&surface).map_err(err)?;
        Ok(Self { context, surface })
    }
}

impl Surface for HeadlessSurface {
    fn make_current(&mut self) -> Result<(), GfxError> {
        self.context.make_current(&self.surface).map_err(err)
    }

    fn window_size(&self) -> (u32, u32) {
        (OUT_W, OUT_H)
    }

    fn swap(&mut self) -> Result<(), GfxError> {
        unsafe { gl::Flush() };
        Ok(())
    }

    fn proc_address(&self, name: &str) -> *const c_void {
        match CString::new(name) {
            Ok(name) => self.context.display().get_proc_address(&name),
            Err(_) => std::ptr::null(),
        }
    }
}

impl Drop for HeadlessSurface {
    fn drop(&mut self) {
        if self.context.is_current() {
            let _ = self.context.make_not_current_in_place();
        }
    }
}
