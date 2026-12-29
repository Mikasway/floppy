#[cfg(target_os = "linux")]
mod bench {
    use std::error::Error;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use slot::gpu_picture::GpuPicture;
    use slot::hardware_screen::ScreenTarget;
    use slot_gfx::{Compositor, Draw, FbdevSurface, Surface, VideoFilter};
    use slot_retro::{hires_active, hires_swap, ButtonMask, LibretroCore, RetroCore};

    pub fn run() -> Result<(), Box<dyn Error>> {
        let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        let [library, content, system, output, rest @ ..] = paths.as_slice() else {
            return Err("usage: libretro_gles3 CORE CONTENT SYSTEM_DIR OUTPUT.png [PASSES]\n\
                 SLOT_BENCH_SCREEN=1 draws on the panel, as slot does".into());
        };
        let passes = match rest {
            [] => 1,
            [n] => n.to_str().ok_or("invalid pass count")?.parse::<u32>()?,
            _ => return Err("expected a single pass count".into()),
        };
        if passes == 0 {
            return Err("pass count must be positive".into());
        }
        if std::env::var_os("SLOT_BENCH_SCREEN").is_some() {
            return on_screen(library, content, system, output, passes);
        }
        slot_retro::hires_set_used(true);
        for _ in 0..passes {
            // As slot does: Nodosumi crashes on a second game in the same instance.
            let mut core = open(library, system)?;
            core.load(content)?;
            capture(&mut core, output)?;
        }
        Ok(())
    }

    fn open(library: &Path, system: &Path) -> Result<LibretroCore, slot_retro::CoreError> {
        LibretroCore::open_with_hardware(
            library,
            system,
            system,
            &[],
            Box::new(ScreenTarget::default()),
        )
    }

    /// The core on its own thread and the compositor on this one, as in slot: `passes` games one
    /// after the other, each paused for a moment, then the screen closed with the last still
    /// running.
    fn on_screen(
        library: &Path,
        content: &Path,
        system: &Path,
        output: &Path,
        passes: u32,
    ) -> Result<(), Box<dyn Error>> {
        let mut surface = FbdevSurface::new()?;
        let mut compositor = Compositor::new(&surface)?;
        let window = surface.window_size();
        let (played, playing) = channel::<String>();
        let (close, closed) = channel::<()>();
        let (library, content, system) =
            (library.to_owned(), content.to_owned(), system.to_owned());
        let game = std::thread::spawn(move || -> Result<(), String> {
            let mut last = None;
            for pass in 1..=passes {
                drop(last.take());
                let mut core = open(&library, &system).map_err(|e| e.to_string())?;
                core.load(&content).map_err(|e| e.to_string())?;
                let (mut busy, start) = (Duration::ZERO, Instant::now());
                for frame in 0..300u32 {
                    if frame == 200 {
                        std::thread::sleep(Duration::from_millis(400));
                    }
                    let began = Instant::now();
                    core.run_frame(ButtonMask::default());
                    busy += began.elapsed();
                    std::thread::sleep(Duration::from_micros(16_600).saturating_sub(began.elapsed()));
                }
                let lit = core.video_xrgb8888().chunks(4).filter(|p| p[..3] != [0; 3]).count();
                let _ = played.send(format!(
                    "pass {pass}: 300 calls, {:.2} ms each, {:.2} s in all, {lit} lit thumbnail pixels",
                    busy.as_secs_f64() * 1e3 / 300.0,
                    start.elapsed().as_secs_f64()
                ));
                last = Some(core);
            }
            drop(played);
            let _ = closed.recv();
            let mut core = last.ok_or("no game was played")?;
            for _ in 0..30 {
                core.run_frame(ButtonMask::default());
            }
            println!("30 more calls with the screen closed");
            Ok(())
        });
        let (mut seen, mut picture, mut shown, mut drawn) = (0, GpuPicture::default(), 0, 0);
        compositor.set_video_look(VideoFilter::Sharp, false, 4.0 / 3.0);
        loop {
            match playing.try_recv() {
                Ok(line) => println!("{line}, {shown} pictures over {drawn} screen frames"),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            let before = seen;
            picture.show(&mut seen, &mut compositor);
            shown += u32::from(seen != before);
            compositor.set_video_live(hires_active());
            slot_retro::hires_set_used(compositor.video_is_live());
            compositor.fit(window);
            compositor.begin_frame();
            compositor.draw_list(&[Draw::Game]);
            compositor.end_frame(window);
            drawn += 1;
            surface.swap()?;
        }
        let (w, h) = compositor.frame_size();
        save(output, w, h, &compositor.read_frame())?;
        picture.release();
        drop(compositor);
        drop(surface);
        let _ = close.send(());
        game.join().map_err(|_| "the core's thread panicked")??;
        Ok(())
    }

    fn save(output: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), Box<dyn Error>> {
        let mut encoder = png::Encoder::new(std::fs::File::create(output)?, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(rgba)?;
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
        save(output, w, h, &bgra)?;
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
