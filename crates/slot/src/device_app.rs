use std::path::PathBuf;
use std::time::{Duration, Instant};

use slot::app::BottomSource;
use slot::frontend::Frontend;
use slot::input::DeviceInput;
use slot::pacer::Pacer;
use slot::panel_turn::{panel_turn, PanelTurn};
use slot::screen::Screen;
use slot::tv_mode::TvMode;
use slot::tv_question::TvQuestion;
use slot::update_trial::Trial;
use slot_gfx::{Compositor, DsPass, DsScreen, FbdevSurface, KmsSurface, Surface};
use slot_input::InputSource;
use slot_power::{trace_first_frame, DevicePlatform};

const CARD: &str = "/mnt/sdcard";

const MIN_FRAME: Duration = Duration::from_millis(12);

const STEP_TIMEOUT: Duration = Duration::from_millis(12);

const LOG_SYNC: Duration = Duration::from_secs(1);

pub fn run() {
    slot::boot_time::mark("start");
    let _ = std::thread::Builder::new()
        .name("slot-fonts".into())
        .spawn(slot_ui::warm_fonts);
    // A TV already there: the sound opens on it.
    let mut tv = TvMode::open();
    let audio = std::thread::Builder::new()
        .name("slot-audio-open".into())
        .spawn(slot::audio::opened_sink);
    let root = std::env::var_os("SLOT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(CARD));
    let opened: Result<Box<dyn Surface>, _> = match slot::baseos::var("BASEOS_PLATFORM").as_deref()
    {
        Some("rk3568") => KmsSurface::new().map(|s| Box::new(s) as Box<dyn Surface>),
        _ => FbdevSurface::new().map(|s| Box::new(s) as Box<dyn Surface>),
    };
    let mut surface = match opened {
        Ok(s) => s,
        Err(e) => {
            eprintln!("slot: {e}");
            return;
        }
    };
    slot::boot_time::mark("surface");
    let mut compositor = match Compositor::new(&*surface) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("slot: {e}");
            return;
        }
    };
    slot::boot_time::mark("compositor");
    let panel = surface.window_size();
    let env = |key| std::env::var(key).ok();
    let turn = panel_turn(
        panel,
        slot::baseos::var("BASEOS_PANEL_ROTATION_CCW").as_deref(),
        env("SLOT_ROTATE").as_deref(),
    );
    let turned = turn != PanelTurn::None;
    let window = if turned { (panel.1, panel.0) } else { panel };
    eprintln!(
        "slot: baseos target {}, model {}, rotation ccw {}",
        slot::baseos::var("BASEOS_TARGET").unwrap_or_default(),
        slot::baseos::var("BASEOS_MODEL").unwrap_or_default(),
        slot::baseos::var("BASEOS_PANEL_ROTATION_CCW").unwrap_or_default()
    );
    eprintln!(
        "slot: panel {}x{}, canvas {}x{}, turn {turn:?}",
        panel.0, panel.1, window.0, window.1
    );
    if turned {
        if let Err(e) = compositor.set_panel_turn(panel, turn == PanelTurn::Ccw) {
            eprintln!("slot: {e}");
            return;
        }
    }
    let platform = DevicePlatform::new(root.clone());
    eprintln!("slot: {}", platform.report());
    platform.trace_boot();
    slot::boot_time::mark("platform");
    let sink = match audio.map(|h| h.join()) {
        Ok(Ok(sink)) => sink,
        _ => slot::audio::opened_sink(),
    };
    slot::boot_time::mark("audio");
    let mut frontend = Frontend::boot_with(Box::new(platform), sink);
    frontend.set_device(slot::baseos::var("BASEOS_TARGET"));
    if tv.as_ref().is_some_and(TvMode::on) {
        frontend.set_tv(true);
    }
    slot::boot_time::mark("frontend");
    let target = slot::baseos::var("BASEOS_TARGET").unwrap_or_default();
    let keymap = slot::input::evdev::Keymap::of_system();
    frontend.set_left_stick(keymap.has_stick(&target));
    if slot::headset::present(slot::baseos::var("BASEOS_BLUETOOTH").as_deref()) {
        frontend.app_mut().set_headset(slot::headset::Headset::for_card(&root));
    }
    frontend.app_mut().set_right_stick(keymap.has_right_stick(&target));
    frontend.upload_boot_faces(&mut compositor);
    slot::boot_time::mark("faces");
    frontend.upload_bezel(&mut compositor, window);
    slot::boot_time::mark("bezel");
    let mut input = DeviceInput::open(keymap, &root);
    slot::boot_time::mark("input");
    if slot::kid::unlock_chord(input.held_at_open()) {
        frontend.app_mut().unlock_kid_mode();
    }
    let card = root.clone();
    let _ = std::thread::Builder::new()
        .name("slot-bootlogo".into())
        .spawn(move || {
            slot::bootlogo::refresh(&card);
            slot::root::sweep_temps(&card);
        });
    let _ = std::thread::Builder::new()
        .name("slot-logsync".into())
        .spawn(sync_log_writes);
    let mut drawn = false;
    let mut trial = Trial::open(&root);
    let mut ds = match surface.panel_count() > 1 {
        true => DsPass::new()
            .map_err(|e| eprintln!("slot: ds pass: {e}"))
            .ok(),
        false => None,
    };
    frontend.set_two_panels(ds.is_some());
    let show_fps = root.join(SHOW_FPS).is_file();
    let mut ds_overlay = DsOverlayTextures::default();
    let mut fps = Fps::default();
    frontend.drive_emulator();
    let mut pacer = match surface.refresh_period() {
        Some(period) => {
            eprintln!(
                "slot: pace: fixed at the panel's {:.3} ms",
                period.as_secs_f64() * 1e3
            );
            frontend.fix_present();
            Pacer::fixed(period)
        }
        None => Pacer::new(),
    };
    let (mut frames, mut missed, mut early, mut stale) = (0u32, 0u32, 0u32, 0u32);
    let (mut repeats, mut shown_at) = (0u32, None::<Instant>);
    let mut stages = Stages::default();
    let mut bottom_blank = false;
    let mut question = None;
    let mut guide_drawn = None;
    #[cfg(target_os = "linux")]
    slot::watchdog::start();
    let mut cpu = slot::cpu_boost::CpuBoost::new();
    loop {
        pacer.wait();
        cpu.set(frontend.app().wants_cpu_boost());
        #[cfg(target_os = "linux")]
        slot::watchdog::beat(
            frontend.frames_published(),
            matches!(frontend.app().phase(), slot::app::Phase::Playing { .. }),
        );
        if let Some(tv) = tv.as_mut() {
            if tv.poll(Instant::now(), frontend.app().may_go_to_tv()) {
                frontend.set_tv(tv.on());
                pacer = Pacer::new();
            }
            if tv.asking() && drawn && !slot::crash::stopping() {
                let pad = input.pad().unwrap_or_default().0;
                let asked = question.get_or_insert_with(|| TvQuestion::new(Instant::now(), pad));
                let mut events = input.poll(frontend.now());
                let answer = asked.hear(&mut events, pad, Instant::now());
                input.give_back(events);
                let faces = asked.faces(&mut compositor, Instant::now());
                frontend.render_tv_question(&mut compositor, window, faces);
                let answer = match surface.swap() {
                    Ok(()) => answer,
                    Err(e) => {
                        eprintln!("slot: tv: {e}");
                        Some(false)
                    }
                };
                if let Some(stays) = answer {
                    tv.answer(stays);
                    frontend.set_tv(tv.on());
                    pacer = Pacer::new();
                }
                std::thread::sleep(MIN_FRAME);
                continue;
            }
            question = None;
        }
        let began = Instant::now();
        input.steer_with_stick(frontend.app().left_stick_dpad());
        frontend.set_second_pad(input.pad());
        frontend.advance(&mut input);
        frontend.set_ds_touch(input.touch());
        frontend.set_sticks(input.sticks());
        // Leaving in good order after a picture is no failed start, however soon it comes.
        let leaving = frontend.restarting()
            || frontend.relaunching()
            || frontend.repairing()
            || frontend.powering_off()
            || slot::crash::stopping();
        if leaving && drawn {
            if let Some(trial) = trial.take() {
                trial.confirm();
            }
        }
        if frontend.restarting() {
            frontend.restart();
        }
        if frontend.relaunching() {
            frontend.relaunch();
            leave_tv(&mut tv);
            return;
        }
        if frontend.repairing() {
            frontend.repair();
        }
        if frontend.powering_off() {
            frontend.poweroff();
            return;
        }
        if slot::crash::stopping() {
            eprintln!("slot: told to stop, saving first");
            frontend.stop();
            leave_tv(&mut tv);
            return;
        }
        let late = frontend.step_emulator(pacer.period(), STEP_TIMEOUT);
        let stepped = Instant::now();
        frontend.render(&mut compositor, window);
        let rendered = Instant::now();
        let ds_frame = frontend.ds_frame();
        if let (Some(pass), Some(frame)) = (ds.as_mut(), ds_frame) {
            pass.set_grade(compositor.grade());
            ds_overlay.sync(pass, frontend.ds_overlay());
            pass.upload(frame);
            if frontend.ds_direct() && show_fps {
                let shown = fps.sample(frontend.frames_published(), Instant::now());
                pass.draw_fps(shown, surface.window_size());
            }
        }
        let swap = Instant::now();
        let work = swap - began;
        if let Err(e) = surface.swap() {
            eprintln!("slot: {e}");
            frontend.stop();
            // No second try on a TV that cannot be drawn on.
            if let Some(tv) = tv.as_mut().filter(|tv| tv.on()) {
                tv.answer(false);
            }
            return;
        }
        let swap_took = swap.elapsed();
        let bottom_began = Instant::now();
        if let Some(pass) = ds.as_ref() {
            let power = frontend.ds_frame().map(|_| frontend.screen_power());
            let source = frontend.bottom_source();
            // A page being read costs the game nothing: it stays on the panel until it changes.
            let guide = frontend.below_stamp();
            let drawn = match source {
                BottomSource::Compositor if guide.is_some() && guide == guide_drawn => Ok(()),
                BottomSource::Compositor => {
                    draw_menu_below(&mut *surface, &mut frontend, &mut compositor, window)
                }
                BottomSource::DsScreen => draw_bottom(&mut *surface, pass, power),
                BottomSource::Black if bottom_blank => Ok(()),
                BottomSource::Black => draw_bottom(&mut *surface, pass, None),
            };
            bottom_blank = source == BottomSource::Black && drawn.is_ok();
            guide_drawn = guide.filter(|_| drawn.is_ok());
            if let Err(e) = drawn {
                eprintln!("slot: bottom panel: {e}");
                ds = None;
                frontend.set_two_panels(false);
            }
        }
        let bottom_took = bottom_began.elapsed();
        slot::latency::swapped(swap_took.as_secs_f64() * 1000.0);
        let dropped = pacer.swapped(work, swap_took > Duration::from_millis(1));
        if let Some(vblank) = surface.last_vblank() {
            if let Some(prev) = shown_at.replace(vblank) {
                repeats +=
                    u32::from(vblank.saturating_duration_since(prev) > pacer.period().mul_f64(1.5));
            }
            pacer.lock_to(vblank);
        }
        if slot::latency::tracing() {
            frames += 1;
            missed += u32::from(dropped);
            early += u32::from(swap_took > pacer.period() / 2);
            stale += u32::from(late);
            stages.add([
                stepped - began,
                rendered - stepped,
                swap - rendered,
                swap_took,
                bottom_took,
            ]);
            if frames == 600 {
                eprintln!(
                    "slot: pace: 600 frames, {repeats} repeated on the top panel, {missed} missed a latch, {early} drawn early, {stale} stale, work {:.1} ms, period {:.2} ms, {}, panel phase {}",
                    pacer.work().as_secs_f64() * 1e3,
                    pacer.period().as_secs_f64() * 1e3,
                    stages.report(),
                    surface
                        .flip_times_us()
                        .map(|[top, bottom]| format!("{:.2} ms", (top as f64 - bottom as f64) / 1000.0))
                        .unwrap_or_else(|| "n/a".into())
                );
                (frames, missed, early, stale, repeats) = (0, 0, 0, 0, 0);
                stages = Stages::default();
            }
        }
        if !drawn {
            drawn = true;
            slot::boot_time::mark("first frame");
            trace_first_frame();
        }
        if trial.as_mut().is_some_and(|t| t.frame(Instant::now())) {
            if let Some(trial) = trial.take() {
                std::thread::spawn(move || trial.confirm());
            }
        }
        if let Some(left) = MIN_FRAME.checked_sub(began.elapsed()) {
            std::thread::sleep(left);
        }
    }
}

fn leave_tv(tv: &mut Option<TvMode>) {
    if let Some(tv) = tv {
        tv.leave();
    }
}

const SHOW_FPS: &str = "System/show-fps.on";
const FPS_EVERY: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Fps {
    since: Option<(Instant, u64)>,
    shown: f32,
}

impl Fps {
    fn sample(&mut self, published: u64, now: Instant) -> f32 {
        match self.since {
            Some((at, from)) if now - at >= FPS_EVERY => {
                self.shown = published.saturating_sub(from) as f32 / (now - at).as_secs_f32();
                self.since = Some((now, published));
            }
            Some(_) => {}
            None => self.since = Some((now, published)),
        }
        self.shown
    }
}

#[derive(Default)]
struct Stages {
    sum: [Duration; 5],
    max: [Duration; 5],
    n: u32,
}

impl Stages {
    fn add(&mut self, took: [Duration; 5]) {
        for (i, t) in took.into_iter().enumerate() {
            self.sum[i] += t;
            self.max[i] = self.max[i].max(t);
        }
        self.n += 1;
    }

    fn report(&self) -> String {
        let names = ["emu wait", "render", "ds draw", "top swap", "bottom"];
        let n = self.n.max(1);
        names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                format!(
                    "{name} {:.1}/{:.1}",
                    (self.sum[i] / n).as_secs_f64() * 1e3,
                    self.max[i].as_secs_f64() * 1e3
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Default)]
struct DsOverlayTextures {
    serial: u64,
    textures: Vec<u32>,
}

impl DsOverlayTextures {
    fn sync(&mut self, pass: &mut DsPass, decoded: Option<&slot::overlay::DecodedOverlay>) {
        let Some(decoded) = decoded.filter(|d| d.serial != self.serial) else {
            return;
        };
        self.serial = decoded.serial;
        for tex in self.textures.drain(..) {
            pass.delete_overlay_texture(tex);
        }
        let mut upload = |image: &Option<slot::overlay::Rgba>| {
            image.as_ref().map(|(w, h, rgba)| {
                let tex = pass.create_overlay_texture(*w, *h, rgba);
                self.textures.push(tex);
                (tex, *w, *h)
            })
        };
        let tile = upload(&decoded.tile);
        let both = upload(&decoded.both).map(|(tex, _, _)| tex);
        let top = upload(&decoded.top).map(|(tex, _, _)| tex).or(both);
        let bottom = upload(&decoded.bottom).map(|(tex, _, _)| tex).or(both);
        let shown = tile.is_some() || top.is_some() || bottom.is_some();
        pass.set_overlay(shown.then_some(slot_gfx::DsOverlay { tile, top, bottom }));
    }
}

fn draw_menu_below(
    surface: &mut dyn Surface,
    frontend: &mut Frontend,
    compositor: &mut Compositor,
    window: (u32, u32),
) -> Result<(), slot_gfx::GfxError> {
    surface.select_panel(1)?;
    frontend.render_screen(compositor, window, Screen::Bottom);
    let swapped = surface.swap();
    surface.select_panel(0)?;
    swapped
}

fn draw_bottom(
    surface: &mut dyn Surface,
    pass: &DsPass,
    power: Option<f32>,
) -> Result<(), slot_gfx::GfxError> {
    surface.select_panel(1)?;
    let panel = surface.window_size();
    match power {
        Some(t) => pass.draw_screen_powered(DsScreen::Bottom, panel, t),
        None => pass.clear(panel),
    }
    let swapped = surface.swap();
    surface.select_panel(0)?;
    swapped
}

fn sync_log_writes() {
    let mut synced = 0;
    loop {
        std::thread::sleep(LOG_SYNC);
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(2, &mut st) } != 0 {
            return;
        }
        if st.st_size != synced {
            #[cfg(target_os = "linux")]
            unsafe {
                libc::syncfs(2);
            }
            synced = st.st_size;
        }
    }
}
