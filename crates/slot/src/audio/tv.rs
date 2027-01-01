//! The sound goes to the TV with the picture, and comes back with it.

use std::sync::atomic::{AtomicBool, Ordering};

/// The H700's HDMI sound card.
const DEVICE: &str = "plughw:CARD=ahubhdmi,DEV=0";

static ON: AtomicBool = AtomicBool::new(false);

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// `devices` with the TV's tried before them. A USB sound card keeps the sound: somebody put it
/// there to hear.
pub fn first(usb: Option<u32>, devices: Vec<String>) -> Vec<String> {
    let tv = (on() && usb.is_none()).then(|| DEVICE.to_string());
    tv.into_iter().chain(devices).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_follows_the_picture_and_falls_back_on_the_speaker() {
        let own = || vec!["plug:default".to_string()];
        assert_eq!(first(None, own()), own());
        set(true);
        assert_eq!(first(None, own()), [DEVICE, "plug:default"]);
        assert_eq!(first(Some(3), own()), own(), "a USB card keeps the sound");
        set(false);
        assert_eq!(first(None, own()), own());
    }
}
