use std::path::{Path, PathBuf};

use slot_retro::{LibretroCore, MockCore, RetroCore};
use slot_store::{Core, GbColors, Platform};

use crate::root;

const CORE_ENV: &str = "SLOT_CORE";

pub fn dylib_name(core: Core) -> String {
    #[cfg(feature = "nds")]
    if core == Core::Dsperate {
        return format!("slot_ds.{}", std::env::consts::DLL_EXTENSION);
    }
    format!(
        "{}_libretro.{}",
        core.as_str(),
        std::env::consts::DLL_EXTENSION
    )
}

fn candidates(root: &Path, core: Core) -> Vec<PathBuf> {
    if let Some(named) = std::env::var_os(CORE_ENV) {
        return vec![PathBuf::from(named)];
    }
    let name = dylib_name(core);
    let mut paths = vec![root.join("System").join(&name)];
    if core == Core::Fbneo {
        paths.insert(0, root.join("Cores").join(&name));
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(&name));
        paths.push(dir.join("vendor").join(&name));
    }
    paths.push(Path::new("vendor").join(&name));
    paths
}

/// The file `core` is opened from, if there is one.
pub fn file(root: &Path, core: Core) -> Option<PathBuf> {
    candidates(root, core).into_iter().find(|p| p.exists())
}

/// The core a game really opens on. A core whose .so the card lacks gives way to the other core
/// of its system when that one is there, rather than to the mock test tone: Nestopia and FCEUmm,
/// DSperate and melonDS, each to the other. The caller then reads and writes the states of the core
/// running.
pub fn installed(root: &Path, core: Core) -> Core {
    let other = match core {
        Core::Nestopia => Core::Fceumm,
        Core::Fceumm => Core::Nestopia,
        #[cfg(feature = "nds")]
        Core::Dsperate => Core::MelonDs,
        #[cfg(feature = "nds")]
        Core::MelonDs => Core::Dsperate,
        _ => return core,
    };
    let present = |c: Core| candidates(root, c).iter().any(|p| p.exists());
    if present(core) || !present(other) {
        return core;
    }
    eprintln!("slot: no {} core found, opening the game on {}", core.as_str(), other.as_str());
    other
}

pub struct Opened {
    pub core: Box<dyn RetroCore>,
    pub named: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn open_core(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    link: Option<u8>,
) -> Opened {
    let paths = candidates(root, core);
    #[cfg(feature = "nds")]
    if core == Core::Dsperate {
        return open_ds(root, &paths);
    }
    match open_named(root, core, platform, serial, colour, palette, link, &paths) {
        Some(core) => Opened { core, named: true },
        None => {
            report_missing(core, &paths);
            #[cfg(feature = "nds")]
            if core == Core::MelonDs {
                return Opened {
                    core: Box::new(MockCore::with_size(slot_retro::DS_W, slot_retro::DS_H)),
                    named: false,
                };
            }
            Opened {
                core: Box::new(MockCore::new()),
                named: false,
            }
        }
    }
}

#[cfg(feature = "nds")]
fn open_ds(root: &Path, paths: &[PathBuf]) -> Opened {
    let bios = root::bios_dir(root);
    for path in paths.iter().filter(|p| p.exists()) {
        match slot_retro::DsperateCore::open(path, &bios) {
            Ok(mut core) => {
                eprintln!("slot: core {}", path.display());
                core.set_language(slot_store::game_language().ds());
                return Opened {
                    core: Box::new(core),
                    named: true,
                };
            }
            Err(e) => eprintln!("slot: {}: {e}", path.display()),
        }
    }
    report_missing(Core::Dsperate, paths);
    Opened {
        core: Box::new(MockCore::with_size(slot_retro::DS_W, slot_retro::DS_H)),
        named: false,
    }
}

pub fn open_core_for(
    root: &Path,
    core: Core,
    serial: &str,
    colour: bool,
    paths: &[PathBuf],
) -> Box<dyn RetroCore> {
    open_core_for_palette(root, core, Platform::Gba, serial, colour, None, paths)
}

pub fn open_core_for_palette(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    paths: &[PathBuf],
) -> Box<dyn RetroCore> {
    open_named(root, core, platform, serial, colour, palette, None, paths).unwrap_or_else(|| {
        report_missing(core, paths);
        Box::new(MockCore::new())
    })
}

#[allow(clippy::too_many_arguments)]
fn open_named(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    link: Option<u8>,
    paths: &[PathBuf],
) -> Option<Box<dyn RetroCore>> {
    let bios = root::bios_dir(root);
    let saves = if core == Core::Geolith {
        root::saves_dir(root).join(Platform::NeoGeo.dir_name())
    } else {
        root::saves_dir(root)
    };
    // melonDS writes its own `<save dir>/<game>.sav` (its retro_init copies the save directory
    // into a buffer its retro_load_game builds the `.sav` path from): Saves/NDS, where Floppy
    // keeps every NDS .sav.
    #[cfg(feature = "nds")]
    let saves = match core {
        Core::MelonDs => root::saves_dir(root).join(Platform::Nds.dir_name()),
        _ => saves,
    };
    // A guest's core writes its own files away from both the card and the host's staged save.
    let saves = match (crate::two_players::guest(core, link), core) {
        (true, _) => crate::two_players::guest_saves(),
        (false, Core::Fbneo) => crate::romset_save::dir(),
        (false, _) => saves,
    };
    let neo_options = neo_geo_options(core, &bios);
    let options = match neo_options.is_empty() {
        false => &neo_options[..],
        true => init_options(core),
    };
    for path in paths {
        if !path.exists() {
            continue;
        }
        let made = match core {
            Core::Nodosumi => open_dreamcast(path, &bios, &saves, options),
            _ => LibretroCore::open_preset(path, &bios, &saves, options),
        };
        match made {
            Ok(mut opened) => {
                apply_core_options(
                    &mut opened,
                    core,
                    platform,
                    serial,
                    root::has_real_bios(root),
                    colour,
                    palette,
                );
                apply_blending_off(&mut opened, core);
                opened.set_takes_xy(matches!(
                    core,
                    Core::Pcsx | Core::Nodosumi | Core::Snes9x | Core::Snes9x2005 | Core::Ppsspp | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo | Core::Tic80
                ));
                // melonDS: the DS's own X and Y, and both screens kept whole (256x384) for the
                // DS view, as DSperate hands them over.
                #[cfg(feature = "nds")]
                if core == Core::MelonDs {
                    opened.set_takes_xy(true);
                    opened.set_native_video(slot_retro::DS_W, slot_retro::DS_H);
                }
                if core == Core::Pcsx {
                    opened.set_port_device(slot_retro::DEVICE_DUALSHOCK);
                }
                opened.set_keeps_states(core.keeps_states());
                opened.set_whole_frames(matches!(core, Core::GenesisPlusGx | Core::Tic80));
                opened.set_answers_av(matches!(
                    core,
                    Core::Pcsx | Core::Nodosumi | Core::Snes9x | Core::Snes9x2005 | Core::Fceumm | Core::Nestopia | Core::Ppsspp | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo
                ));
                if let Some(player) = link {
                    apply_link_options(&mut opened, core, player);
                }
                eprintln!("slot: core {}", path.display());
                return Some(Box::new(opened));
            }
            Err(e) => eprintln!("slot: {}: {e}", path.display()),
        }
    }
    None
}

/// The Dreamcast's core draws with the console's graphics chip, from a folder of its own.
#[cfg(target_os = "linux")]
fn open_dreamcast(
    path: &Path,
    bios: &Path,
    saves: &Path,
    options: &[(&str, &str)],
) -> Result<LibretroCore, slot_retro::CoreError> {
    let system = crate::dreamcast::prepare(bios, Path::new(crate::dreamcast::SYSTEM))?;
    let target = Box::new(crate::hardware_screen::ScreenTarget::default());
    let mut opened = LibretroCore::open_with_hardware(path, &system, saves, options, target)?;
    opened.set_card_folder(system.join("dc/vmu"));
    Ok(opened)
}

#[cfg(not(target_os = "linux"))]
fn open_dreamcast(
    _: &Path,
    _: &Path,
    _: &Path,
    _: &[(&str, &str)],
) -> Result<LibretroCore, slot_retro::CoreError> {
    Err(slot_retro::CoreError::Unsupported("the Dreamcast needs the console's screen".into()))
}

/// The Neo Geo's BIOS and region (Settings > Game) as the core's options, given before it
/// starts: Geolith reads them as it opens. A BIOS the card lacks falls back to Auto.
pub fn neo_geo_options(core: Core, bios: &Path) -> Vec<(&'static str, &'static str)> {
    let (choice, region) = slot_store::neo_geo_choice();
    match core {
        Core::Geolith => {
            let have = slot_store::neo_geo_bioses(&[bios], region);
            vec![
                ("geolith_system_type", slot_store::geolith_system(choice, have)),
                ("geolith_region", slot_store::geolith_region(region)),
            ]
        }
        Core::Fbneo => {
            let have = slot_store::neo_geo_bioses(&[&bios.join("fbneo"), bios], region);
            vec![("fbneo-neogeo-mode", slot_store::fbneo_neogeo_mode(choice, region, have))]
        }
        _ => Vec::new(),
    }
}

pub fn palette_for(
    chosen: GbColors,
    platform: Platform,
    rom: &Path,
    link: Option<u8>,
) -> Option<GbColors> {
    (link.is_none()
        && platform.hardware() != Platform::Gba
        && !platform.is_console()
        && dmg_only(rom))
    .then_some(chosen)
}

pub fn dmg_only(rom: &Path) -> bool {
    let mut header = [0u8; 0x150];
    slot_store::archive::read_rom_at(rom, 0, &mut header).is_ok_and(|_| header[0x143] & 0x80 == 0)
}

fn report_missing(core: Core, paths: &[PathBuf]) {
    if core == Core::Fbneo {
        eprintln!("slot: FinalBurn Neo unavailable; install a compatible core in Cores/{}", dylib_name(core));
        return;
    }
    eprintln!(
        "slot: no {} core found, running the mock test pattern instead. Looked in: {}",
        core.as_str(),
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
}

pub fn colour_option(
    which: Core,
    platform: Platform,
    on: bool,
) -> Option<(&'static str, &'static str)> {
    match which {
        #[cfg(feature = "nds")]
        Core::Dsperate | Core::MelonDs => None,
        Core::Pcsx | Core::Nodosumi | Core::Snes9x | Core::Snes9x2005 | Core::Fceumm | Core::Ppsspp | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo | Core::Nestopia | Core::Tic80 => None,
        Core::Mgba => Some((
            "mgba_color_correction",
            if on && platform == Platform::Gb {
                "GBC"
            } else if on {
                "Auto"
            } else {
                "OFF"
            },
        )),
        Core::Gpsp => Some((
            "gpsp_color_correction",
            if on { "enabled" } else { "disabled" },
        )),
        Core::Gambatte => Some((
            "gambatte_gbc_color_correction",
            if !on {
                "disabled"
            } else if platform == Platform::Gb {
                "always"
            } else {
                "GBC only"
            },
        )),
    }
}

pub fn game_boy_player(platform: Platform, rom: &Path) -> bool {
    platform == Platform::Gba
        && !slot_store::header_code(rom).is_some_and(|code| code.starts_with('M'))
}

pub fn apply_game_boy_player(
    core: &mut dyn RetroCore,
    which: Core,
    platform: Platform,
    rom: &Path,
) {
    if which == Core::Mgba {
        let on = game_boy_player(platform, rom);
        core.set_option("mgba_force_gbp", if on { "ON" } else { "OFF" });
    }
}

pub fn blending_off(which: Core) -> (&'static str, &'static str) {
    match which {
        Core::Mgba => ("mgba_interframe_blending", "OFF"),
        Core::Gpsp => ("gpsp_frame_mixing", "disabled"),
        Core::Gambatte => ("gambatte_mix_frames", "disabled"),
        // Never set: `apply_blending_off` leaves the home console cores as they are.
        Core::Pcsx | Core::Nodosumi | Core::Snes9x | Core::Snes9x2005 | Core::Fceumm | Core::Ppsspp | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo | Core::Nestopia | Core::Tic80 => ("", ""),
        #[cfg(feature = "nds")]
        Core::Dsperate => ("dsperate_blending", "off"),
        // Never set either: melonDS has no frame blending.
        #[cfg(feature = "nds")]
        Core::MelonDs => ("", ""),
    }
}

pub fn apply_blending_off(core: &mut LibretroCore, which: Core) {
    if matches!(which, Core::Pcsx | Core::Nodosumi | Core::Snes9x | Core::Snes9x2005 | Core::Fceumm | Core::Ppsspp | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo | Core::Nestopia | Core::Tic80) {
        return;
    }
    #[cfg(feature = "nds")]
    if which == Core::MelonDs {
        return;
    }
    let (key, value) = blending_off(which);
    core.set_option(key, value);
}

pub fn apply_link_options(core: &mut LibretroCore, which: Core, player: u8) {
    if crate::two_players::shares(which) {
        core.plug_second_pad();
        eprintln!("slot: core: a second pad plugged in, player {player} here");
    }
    if which != Core::Mgba {
        return;
    }
    core.set_option("mgba_link", "on");
    core.set_option("mgba_link_player", &player.to_string());
    eprintln!("slot: core: link mode on, player {player}");
}

pub fn palette_options(which: Core, colors: GbColors) -> Vec<(&'static str, &'static str)> {
    match (which, colors) {
        (Core::Gambatte, GbColors::Palette(p)) => vec![
            ("gambatte_gb_colorization", "internal"),
            ("gambatte_gb_internal_palette", p.gambatte_name()),
        ],
        (Core::Gambatte, GbColors::Auto) => vec![("gambatte_gb_colorization", "GBC")],
        _ => vec![("mgba_gb_colors", colors.core_name())],
    }
}

fn init_options(core: Core) -> &'static [(&'static str, &'static str)] {
    match core {
        // As Slot. for the TrimUI Brick sets them on the same Cortex-A53: a 256x224 picture and
        // no HD Mode 7, which would cost dearly and send frames twice as wide for nothing.
        Core::Snes9x => &[
            ("snes9x_overscan", "enabled"),
            ("snes9x_mode7_hires", "disabled"),
        ],
        // The player's BIOS from BIOS/ when there is one, the core's own otherwise; memory card 1
        // is the game's save RAM, kept in Saves/PS1 like a cart's battery save.
        Core::Pcsx => &[
            ("pcsx_rearmed_bios", "auto"),
            ("pcsx_rearmed_show_bios_bootlogo", "disabled"),
            ("pcsx_rearmed_frameskip_type", "auto"),
            // The GPU's drawing on a second of the H700's four cores, where the core would only
            // guess at it.
            ("pcsx_rearmed_gpu_thread_rendering", "enabled"),
            ("pcsx_rearmed_vibration", "enabled"),
        ],
        // No GL context is handed to cores, so PPSSPP draws in software: these keep that path
        // as light as it can be, at the PSP's own 480x272.
        Core::Ppsspp => &[
            ("ppsspp_software_rendering", "enabled"),
            ("ppsspp_cpu_core", "JIT"),
            ("ppsspp_fast_memory", "enabled"),
            ("ppsspp_internal_resolution", "480x272"),
            ("ppsspp_auto_frameskip", "enabled"),
            ("ppsspp_frameskip", "1"),
            ("ppsspp_frameskiptype", "Number of frames"),
            ("ppsspp_button_preference", "Cross"),
        ],
        // The 240x136 a game draws in, without the plain border around it.
        Core::Tic80 => &[("tic80_crop_border", "enabled")],
        // Snes9x 2005 names its options snes9x_2005_*: skipping the frames fast forward runs
        // past, at the 256x224 it draws anyway.
        Core::Snes9x2005 => &[("snes9x_2005_frameskip", "auto")],
        // The 8 lines a TV hid top and bottom, cropped as Slot. for the TrimUI Brick does.
        Core::Fceumm => &[
            ("fceumm_overscan_v_top", "8"),
            ("fceumm_overscan_v_bottom", "8"),
            ("fceumm_overscan_h_left", "0"),
            ("fceumm_overscan_h_right", "0"),
        ],
        // Mega Drive, Master System and Game Gear. The Master System's blank left column hidden,
        // as the TV did; the interlaced mode 2 picture deinterlaced (one field), so it does not
        // flicker at half height.
        Core::GenesisPlusGx => &[
            ("genesis_plus_gx_left_border", "left border"),
            ("genesis_plus_gx_render", "single field"),
            ("genesis_plus_gx_gg_extra", "disabled"),
        ],
        Core::Gambatte => &[
            ("gambatte_gb_bootloader", "enabled"),
            ("gambatte_rumble_level", "10"),
        ],
        // Both screens stacked with no gap, the 256x384 DSperate draws too; the touch screen read
        // from the libretro pointer, which slot fills from the touch panel. melonDS 0.9.3 never
        // loads its own defaults: an option left unanswered keeps a zeroed global, and a zero
        // DirectBoot starts the FreeBIOS on the DS menu, which hangs with both screens white.
        #[cfg(feature = "nds")]
        Core::MelonDs => &[
            ("melonds_boot_directly", "enabled"),
            ("melonds_console_mode", "DS"),
            ("melonds_screen_layout", "Top/Bottom"),
            ("melonds_screen_gap", "0"),
            ("melonds_touch_mode", "Touch"),
        ],
        _ => &[],
    }
}

pub fn apply_core_options(
    core: &mut LibretroCore,
    which: Core,
    platform: Platform,
    serial: &str,
    bios: bool,
    colour: bool,
    palette: Option<GbColors>,
) {
    let no_frameskip = matches!(
        which,
        Core::Gambatte | Core::Pcsx | Core::Nodosumi | Core::Ppsspp | Core::Snes9x2005 | Core::Nestopia | Core::Tic80
    );
    #[cfg(feature = "nds")]
    let no_frameskip = no_frameskip || which == Core::MelonDs;
    if !no_frameskip {
        core.set_option(&format!("{}_frameskip", which.as_str()), "auto");
    }
    if which == Core::Ppsspp {
        core.set_option("ppsspp_language", slot_store::game_language().name());
    }
    // A real firmware of the player's keeps the language it was set to, as with DSperate.
    #[cfg(feature = "nds")]
    if which == Core::MelonDs {
        core.set_option("melonds_language", slot_store::game_language().name());
        core.set_option("melonds_use_fw_settings", "enabled");
    }
    if which == Core::Mgba {
        core.set_option("mgba_sgb_borders", "OFF");
        match palette {
            Some(p) => {
                core.set_option("mgba_gb_model", "Game Boy");
                core.set_option("mgba_gb_colors_preset", "0");
                core.set_option("mgba_gb_colors", p.core_name());
            }
            None => {
                core.set_option("mgba_gb_model", "Autodetect");
                core.set_option("mgba_gb_colors_preset", "1");
                core.set_option("mgba_gb_colors", "GBC Dark Green →A");
            }
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
    if which == Core::Gambatte {
        core.set_option("gambatte_gb_hwmode", "Auto");
        for (key, value) in palette_options(which, palette.unwrap_or(GbColors::Auto)) {
            core.set_option(key, value);
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
    if which == Core::Gpsp {
        core.set_option("gpsp_serial", serial);
        core.set_option("gpsp_rtc_time_source", "system");
        if bios {
            core.set_option("gpsp_boot_mode", "bios");
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    // melonDS 0.9.3 never loads its own defaults (no Config::Load): an option the frontend
    // leaves unanswered keeps its zeroed global, and DirectBoot 0 boots the FreeBIOS through
    // the DS menu, which hangs with both screens off (white).
    #[cfg(feature = "nds")]
    #[test]
    fn melonds_is_told_to_boot_the_game_directly_as_a_ds() {
        let options = init_options(Core::MelonDs);
        assert!(options.contains(&("melonds_boot_directly", "enabled")), "{options:?}");
        assert!(options.contains(&("melonds_console_mode", "DS")), "{options:?}");
    }

    #[test]
    fn palette_options_are_spelled_per_core() {
        let p = slot_store::GbPalette::parse("SGB 1-A").unwrap();
        assert_eq!(
            palette_options(Core::Mgba, GbColors::Palette(p)),
            vec![("mgba_gb_colors", "SGB 1-A")]
        );
        assert_eq!(
            palette_options(Core::Mgba, GbColors::Auto),
            vec![("mgba_gb_colors", "Auto")]
        );
        assert_eq!(
            palette_options(Core::Gambatte, GbColors::Palette(p)),
            vec![
                ("gambatte_gb_colorization", "internal"),
                ("gambatte_gb_internal_palette", "SGB - 1A")
            ]
        );
        assert_eq!(
            palette_options(Core::Gambatte, GbColors::Auto),
            vec![("gambatte_gb_colorization", "GBC")]
        );
    }

    #[test]
    fn gambatte_spells_blending_off_and_color_correction() {
        assert_eq!(
            blending_off(Core::Gambatte),
            ("gambatte_mix_frames", "disabled")
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gbc, true),
            Some(("gambatte_gbc_color_correction", "GBC only"))
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gb, true),
            Some(("gambatte_gbc_color_correction", "always"))
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gb, false),
            Some(("gambatte_gbc_color_correction", "disabled"))
        );
    }

    #[test]
    fn each_core_spells_frame_blending_off_its_own_way() {
        assert_eq!(
            blending_off(Core::Mgba),
            ("mgba_interframe_blending", "OFF")
        );
        assert_eq!(blending_off(Core::Gpsp), ("gpsp_frame_mixing", "disabled"));
    }

    #[test]
    fn each_core_spells_colour_correction_its_own_way() {
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gba, true),
            Some(("mgba_color_correction", "Auto"))
        );
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gba, false),
            Some(("mgba_color_correction", "OFF"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, Platform::Gba, true),
            Some(("gpsp_color_correction", "enabled"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, Platform::Gba, false),
            Some(("gpsp_color_correction", "disabled"))
        );
    }

    #[test]
    fn mgba_uses_gbc_correction_for_game_boy_games() {
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gb, true),
            Some(("mgba_color_correction", "GBC"))
        );
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn candidates_search_the_named_cores_own_filename_only() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);

        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        assert_ne!(mgba, gpsp, "the two cores searched the same paths");
        assert!(!mgba.is_empty());
        assert!(!gpsp.is_empty());
        for path in &mgba {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("mgba_libretro"), "{name} is not mGBA's");
        }
        for path in &gpsp {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("gpsp_libretro"), "{name} is not gpSP's");
        }
    }

    #[test]
    fn candidates_search_the_roots_own_system_directory() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);
        let root = Path::new("/some/content/root");
        assert_eq!(
            candidates(root, Core::Gpsp)[0],
            root.join("System").join(dylib_name(Core::Gpsp)),
        );
    }

    fn install(root: &Path, core: Core) {
        std::fs::create_dir_all(root.join("System")).unwrap();
        std::fs::write(root.join("System").join(dylib_name(core)), b"").unwrap();
    }

    #[test]
    fn an_nes_game_falls_back_to_fceumm_when_nestopia_is_missing() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        assert_eq!(installed(r, Core::Nestopia), Core::Nestopia, "nothing better to open");
        install(r, Core::Fceumm);
        assert_eq!(installed(r, Core::Nestopia), Core::Fceumm);
        assert_eq!(installed(r, Core::Fceumm), Core::Fceumm);
        assert_eq!(installed(r, Core::Snes9x), Core::Snes9x, "a lone core never falls back");
        install(r, Core::Nestopia);
        assert_eq!(installed(r, Core::Nestopia), Core::Nestopia);
        let other = tempfile::tempdir().unwrap();
        let o = other.path();
        install(o, Core::Nestopia);
        assert_eq!(installed(o, Core::Fceumm), Core::Nestopia, "no FCEUmm: Nestopia");
    }

    #[cfg(feature = "nds")]
    #[test]
    fn the_two_ds_cores_stand_in_for_each_other() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        assert_eq!(installed(r, Core::Dsperate), Core::Dsperate, "nothing better to open");
        install(r, Core::MelonDs);
        assert_eq!(installed(r, Core::Dsperate), Core::MelonDs, "no slot_ds: melonDS");
        assert_eq!(installed(r, Core::MelonDs), Core::MelonDs);
        let other = tempfile::tempdir().unwrap();
        let o = other.path();
        install(o, Core::Dsperate);
        assert_eq!(installed(o, Core::MelonDs), Core::Dsperate, "no melonDS: DSperate");
        assert_eq!(installed(o, Core::Dsperate), Core::Dsperate);
    }

    #[test]
    fn the_env_override_ignores_which_core_was_asked_for() {
        let _g = lock();
        std::env::set_var(CORE_ENV, "/dev/null/named-core");
        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        std::env::remove_var(CORE_ENV);
        assert_eq!(mgba, vec![PathBuf::from("/dev/null/named-core")]);
        assert_eq!(
            mgba, gpsp,
            "the override stopped winning for one of the cores"
        );
    }
}
