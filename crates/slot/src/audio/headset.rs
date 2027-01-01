//! Where the sound goes while Bluetooth headphones are connected: bluealsa's device instead of the
//! console's own. `crate::headset` says which headphones; the output thread says when they are lost.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// The one the output thread follows.
pub static ROUTE: Route = Route::new();

/// Silence between the speaker and the headphones, longer than the app takes to see the move
/// (`HEADPHONES_POLL_MS`) and set the other volume: neither is heard at the other's level.
pub const SETTLE: Duration = Duration::from_millis(700);

/// Headphones that take nothing for this long are gone: bluetoothd takes up to twenty seconds to
/// say so when they go out of reach.
pub const STUCK: Duration = Duration::from_secs(1);

/// What bluealsa is given ahead, in microseconds. The headphones add their own on top.
pub const LATENCY_US: u32 = 50_000;

pub struct Route {
    to: Mutex<Option<String>>,
    lost: AtomicBool,
}

impl Route {
    pub const fn new() -> Route {
        Route {
            to: Mutex::new(None),
            lost: AtomicBool::new(false),
        }
    }

    /// The sound goes to the headphones at `mac`, or back to the console. Said again, headphones
    /// that were lost get another try.
    pub fn send_to(&self, mac: Option<&str>) {
        let mut to = self.to.lock().unwrap_or_else(|e| e.into_inner());
        if to.as_deref() != mac {
            *to = mac.map(str::to_string);
        }
        self.lost.store(false, Ordering::Relaxed);
    }

    /// The headphones the sound goes to now.
    pub fn now(&self) -> Option<String> {
        if self.lost() {
            return None;
        }
        self.to.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// They would not open, or take no more sound: back to the console at once.
    pub fn lose(&self) {
        self.lost.store(true, Ordering::Relaxed);
    }

    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

impl Default for Route {
    fn default() -> Route {
        Route::new()
    }
}

/// bluealsa's ALSA device for the headphones at `mac`.
pub fn pcm(mac: &str) -> String {
    format!("bluealsa:DEV={mac},PROFILE=a2dp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_headphones_give_the_sound_back_until_they_are_offered_again() {
        let route = Route::new();
        assert_eq!(route.now(), None);
        route.send_to(Some("AA"));
        assert_eq!(route.now().as_deref(), Some("AA"));
        route.lose();
        assert_eq!(route.now(), None);
        route.send_to(Some("AA"));
        assert_eq!(route.now().as_deref(), Some("AA"));
        route.send_to(None);
        assert_eq!((route.now(), route.lost()), (None, false));
    }

    #[test]
    fn the_silence_outlasts_the_volumes_change() {
        assert!(SETTLE.as_millis() > u128::from(crate::app::HEADPHONES_POLL_MS));
    }

    #[test]
    fn the_device_is_bluealsas() {
        assert_eq!(pcm("AA:BB:CC:DD:EE:01"), "bluealsa:DEV=AA:BB:CC:DD:EE:01,PROFILE=a2dp");
    }
}
