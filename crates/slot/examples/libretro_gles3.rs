#[cfg(target_os = "linux")]
mod bench {
    use std::error::Error;
    use std::ffi::CStr;
    use std::path::PathBuf;
    use std::time::Instant;

    use slot_gfx::{GfxError, OffscreenGles};
    use slot_retro::{hires_swap, ButtonMask, CoreError, HardwareTarget, LibretroCore, RetroCore};

    #[derive(Default)]
    struct Target(Option<OffscreenGles>);

    fn graphics_error(error: GfxError) -> CoreError {
        CoreError::Load(error.to_string())
    }

    impl HardwareTarget for Target {
        fn start(&mut self, size: (u32, u32), depth: bool, stencil: bool) -> Result<(), CoreError> {
            self.0 = Some(OffscreenGles::open(size, depth, stencil).map_err(graphics_error)?);
            Ok(())
        }

        fn make_current(&mut self) -> Result<(), CoreError> {
            self.0
                .as_mut()
                .expect("target started")
                .make_current()
                .map_err(graphics_error)
        }

        fn release_current(&mut self) {
            self.0.as_mut().expect("target started").release_current();
        }

        fn resize(&mut self, size: (u32, u32)) -> Result<(), CoreError> {
            self.0
                .as_mut()
                .expect("target started")
                .resize(size)
                .map_err(graphics_error)
        }

        fn framebuffer(&self) -> u32 {
            self.0.as_ref().expect("target started").framebuffer()
        }

        fn proc_address(&self, name: &CStr) -> Option<unsafe extern "C" fn()> {
            self.0.as_ref()?.proc_address(name)
        }

        fn read_rgba(&mut self, width: u32, height: u32, out: &mut [u8]) -> bool {
            self.0
                .as_mut()
                .expect("target started")
                .read_rgba(width, height, out)
        }

        fn stop(&mut self) {
            self.0 = None;
        }
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        let [library, content, system, output, rest @ ..] = paths.as_slice() else {
            return Err("usage: libretro_gles3 CORE CONTENT SYSTEM_DIR OUTPUT.png [PASSES]".into());
        };
        let passes = match rest {
            [] => 1,
            [n] => n.to_str().ok_or("invalid pass count")?.parse::<u32>()?,
            _ => return Err("expected a single pass count".into()),
        };
        if passes == 0 {
            return Err("pass count must be positive".into());
        }
        let mut core =
            LibretroCore::open_with_hardware(library, system, system, Box::new(Target::default()))?;
        slot_retro::hires_set_used(true);
        for _ in 0..passes {
            core.load(content)?;
            capture(&mut core, output)?;
        }
        Ok(())
    }

    fn capture(core: &mut LibretroCore, output: &std::path::Path) -> Result<(), Box<dyn Error>> {
        let mut seq = 0;
        let mut bgra = Vec::new();
        let mut latest = None;
        let mut new_frames = 0;
        let start = Instant::now();
        for _ in 0..120 {
            core.run_frame(ButtonMask::default());
            if let Some(size) = hires_swap(&mut seq, &mut bgra) {
                latest = Some(size);
                new_frames += 1;
            }
        }
        let (w, h) = latest.ok_or("core produced no hardware frames")?;
        let elapsed = start.elapsed();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let mut encoder = png::Encoder::new(std::fs::File::create(output)?, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&bgra)?;
        println!(
            "{new_frames} frames from 120 calls in {:.3}s, final image {w}x{h}",
            elapsed.as_secs_f64()
        );
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    bench::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("The EGL bench requires Linux");
    std::process::exit(1);
}
