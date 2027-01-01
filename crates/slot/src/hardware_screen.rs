//! What a hardware core draws into on the console: a GLES 3 context sharing the screen's
//! textures, whose pictures go down the video channel without passing through the CPU.

use std::ffi::CStr;

use slot_gfx::{GfxError, OffscreenGles};
use slot_retro::{CoreError, GpuFrame, HardwareTarget};

/// One on screen, one waiting, one being drawn.
const TEXTURES: u32 = 3;

#[derive(Default)]
pub struct ScreenTarget {
    gles: Option<OffscreenGles>,
    /// The size, the name and the count of the textures going round.
    size: (u32, u32),
    pool: u32,
    made: u32,
}

fn graphics(error: GfxError) -> CoreError {
    CoreError::Load(error.to_string())
}

impl ScreenTarget {
    fn gles(&mut self) -> Result<&mut OffscreenGles, CoreError> {
        self.gles
            .as_mut()
            .ok_or_else(|| CoreError::Load("no graphics context".into()))
    }
}

impl HardwareTarget for ScreenTarget {
    fn start(&mut self, size: (u32, u32), depth: bool, stencil: bool) -> Result<(), CoreError> {
        let gles = OffscreenGles::open(size, depth, stencil).map_err(graphics)?;
        eprintln!(
            "slot: hardware core: GLES 3 at {}x{}, {}",
            size.0,
            size.1,
            match gles.shares_screen() {
                true => "sharing the screen's textures",
                false => "read back through the CPU",
            }
        );
        self.gles = Some(gles);
        self.size = (0, 0);
        Ok(())
    }

    fn make_current(&mut self) -> Result<(), CoreError> {
        self.gles()?.make_current().map_err(graphics)
    }

    fn release_current(&mut self) {
        if let Some(gles) = &mut self.gles {
            gles.release_current();
        }
    }

    fn resize(&mut self, size: (u32, u32)) -> Result<(), CoreError> {
        self.gles()?.resize(size).map_err(graphics)
    }

    fn framebuffer(&self) -> u32 {
        self.gles.as_ref().map_or(0, OffscreenGles::framebuffer)
    }

    fn proc_address(&self, name: &CStr) -> Option<unsafe extern "C" fn()> {
        self.gles.as_ref()?.proc_address(name)
    }

    fn read_rgba(&mut self, width: u32, height: u32, out: &mut [u8]) -> bool {
        self.gles.as_mut().is_some_and(|g| g.read_rgba(width, height, out))
    }

    fn present(&mut self, width: u32, height: u32, bottom_left: bool) -> bool {
        let Some(gles) = self.gles.as_mut().filter(|g| g.shares_screen()) else {
            return false;
        };
        if self.size != (width, height) {
            self.size = (width, height);
            self.pool = slot_retro::gpu_pool();
            self.made = 0;
        }
        let spare = slot_retro::gpu_reclaim();
        if spare.is_none() {
            if self.made == TEXTURES {
                // The screen holds them all: this picture is missed, not the next.
                return true;
            }
            self.made += 1;
        }
        let spare = spare.map(|f| (f.texture, f.fence));
        match gles.share_frame(self.size, bottom_left, spare) {
            Some((texture, fence)) => {
                let pool = self.pool;
                slot_retro::gpu_publish(width, height, GpuFrame { texture, fence, pool });
                true
            }
            None => {
                self.made -= 1;
                false
            }
        }
    }

    fn read_small(
        &mut self,
        size: (u32, u32),
        bottom_left: bool,
        small: (u32, u32),
    ) -> Option<Vec<u8>> {
        self.gles.as_mut()?.read_small(size, bottom_left, small)
    }

    fn stop(&mut self) {
        self.gles = None;
    }
}
