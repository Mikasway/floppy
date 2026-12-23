//! What slot leaves for `System/external/port.sh` when a PC game takes the screen.

use std::path::Path;

/// The top of the sound chip's "digital volume": as recorded, where slot keeps it.
const MIXER_TOP: f32 = 63.0;
/// One step of it, in dB, as the driver says (`amixer contents`: a step of -1.16 dB).
const MIXER_STEP_DB: f32 = 1.16;

/// The mixer's step as loud as slot's own `volume`. slot turns its games down in software, which
/// a game run outside it never goes through: it would play at full volume whatever Floppy says.
pub fn mixer_step(volume: u8) -> u8 {
    let gain = crate::audio::volume::gain(volume);
    if gain <= 0.0 {
        return 0;
    }
    (MIXER_TOP + 20.0 * gain.log10() / MIXER_STEP_DB).round().clamp(1.0, MIXER_TOP) as u8
}

/// The note `launch_frontend.sh` reads: the script, the game, and what it is given as its third
/// line, here the mixer's step.
pub fn note(game: &Path, volume: u8) -> String {
    format!("port\n{}\n{}\n", game.display(), mixer_step(volume))
}

/// Where slot tells the slot started after the game which one it was. In /run: a console turned off
/// during the game comes back on the shelf.
const BACK: &str = "slot-port-back";

/// Leaves the game's name for `take_back`. Without it the return is only not shown.
pub fn leave_back(run: &Path, stem: &str) {
    if let Err(e) = std::fs::write(run.join(BACK), stem) {
        eprintln!("slot: port: could not leave the game's name for the return: {e}");
    }
}

/// The game slot comes back from, once.
pub fn take_back(run: &Path) -> Option<String> {
    let path = run.join(BACK);
    let stem = std::fs::read_to_string(&path).ok()?;
    std::fs::remove_file(&path).ok()?;
    Some(stem)
}

/// Whether BaseOS runs its udevd (1.6.0 does, 1.5.5 does not). Without it gptokeyb's SDL takes
/// the console's buttons for a keyboard: the game would start and answer no button, not even
/// the ones that quit it. The sign is the lock it takes at every start, on a /run emptied at every
/// boot: it opens no `udev/control`, and psp.sh writes entries in `udev/data` too.
pub fn pad_is_told(run: &Path) -> bool {
    run.join("udev/baseos-udevd.lock").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mixer_follows_floppys_volume() {
        assert_eq!(mixer_step(0), 0, "muted");
        assert_eq!(mixer_step(100), 63);
        // 60 is -8.9 dB in slot, 50 is -12 dB.
        assert_eq!(mixer_step(60), 55);
        assert_eq!(mixer_step(50), 53);
        assert!((1..=100).all(|v| mixer_step(v) >= mixer_step(v - 1)));
        assert!((1..=100).all(|v| mixer_step(v) >= 1), "a volume above zero is heard");
    }
}
