//! The player's bars come from the sound itself: where it is from the lows to the highs, and how
//! loud.

#[path = "common/wav.rs"]
mod made;

use std::sync::Arc;
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::music::levels::{Bars, Levels, BANDS, FULL};
use slot::music::stream::Stream;

const HZ: u32 = 48_000;

/// A second of a sine, given a fiftieth at a time.
fn after(hz: u32, pitch: f32, height: f32) -> Bars {
    let mut levels = Levels::new(hz);
    let wave: Vec<i16> = (0..hz)
        .map(|i| (height * 32_767.0 * (2.0 * std::f32::consts::PI * pitch * i as f32 / hz as f32).sin()) as i16)
        .flat_map(|s| [s, s])
        .collect();
    wave.chunks(hz as usize / 50 * 2).fold(Bars::default(), |_, step| levels.hear(step))
}

fn tallest(bars: Bars) -> usize {
    (0..BANDS).max_by_key(|i| bars[*i]).unwrap()
}

#[test]
fn silence_has_no_bars() {
    assert_eq!(after(HZ, 440.0, 0.0), [0; BANDS]);
}

#[test]
fn each_pitch_stands_in_its_own_place() {
    let places = [70.0, 200.0, 440.0, 1_000.0, 3_000.0, 8_000.0].map(|hz| tallest(after(HZ, hz, 0.5)));
    assert!(places.windows(2).all(|p| p[0] < p[1]), "{places:?}");
    assert!(places[0] <= 1 && places[5] >= BANDS - 3, "{places:?}");
    // And only there: a pure note is no wall of bars.
    let bars = after(HZ, 1_000.0, 0.5);
    assert!(bars.iter().filter(|b| **b > 0).count() <= 4, "{bars:?}");
}

#[test]
fn louder_is_taller_up_to_a_full_bar() {
    let up = [0.03, 0.1, 0.3, 1.0].map(|height| after(HZ, 1_000.0, height)[tallest(after(HZ, 1_000.0, 1.0))]);
    assert!(up.windows(2).all(|p| p[0] < p[1]), "{up:?}");
    assert_eq!(up[3], FULL);
}

#[test]
fn a_bar_rises_at_once_and_comes_down_step_by_step() {
    let mut levels = Levels::new(HZ);
    let loud: Vec<i16> = (0..4_800).flat_map(|i| [if i / 24 % 2 == 0 { 30_000 } else { -30_000 }; 2]).collect();
    let up = levels.hear(&loud);
    let top = tallest(up);
    assert!(up[top] >= 7, "{up:?}");
    let quiet = vec![0; 960 * 2];
    // The window is still partly full of sound for two steps.
    let falls: Vec<u8> = (0..60).map(|_| levels.hear(&quiet)[top]).collect();
    assert!(falls.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] <= 1), "{falls:?}");
    assert_eq!(falls[59], 0);
}

/// An output of another rate, or one that says none: the highs it lacks stay down.
#[test]
fn any_rate_will_do() {
    for hz in [8_000, 22_050, 32_768, 96_000] {
        let bars = after(hz, 440.0, 0.5);
        assert!(bars[tallest(bars)] >= 6, "{hz}: {bars:?}");
    }
    assert_eq!(Levels::new(0).hear(&[0; 64]), [0; BANDS]);
    assert_eq!(after(8_000, 440.0, 0.5)[BANDS - 1], 0);
}

/// The ring holds more than a tenth of a second not heard yet: the bars wait for it to come out.
#[test]
fn the_bars_rise_when_the_sound_comes_out() {
    let (rate, step) = (8_000, 960);
    let mut file = made::wav(1, 16, 1, rate, rate as usize * 2);
    for (i, s) in file[made::DATA..].chunks_exact_mut(2).enumerate() {
        let v: i16 = if i < rate as usize { 0 } else if i / 8 % 2 == 0 { 20_000 } else { -20_000 };
        s.copy_from_slice(&v.to_le_bytes());
    }
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("One.wav");
    std::fs::write(&path, file).unwrap();
    let ring = Arc::new(Ring::new(0));
    ring.reopen(HZ);
    let track = Stream::start(&path, 0, 100, ring.clone()).unwrap();
    let (mut bars_at, mut sound_at) = (None, None);
    let end = Instant::now() + Duration::from_secs(20);
    for i in 0..70 {
        // As full as it gets: nothing more comes in before the next read.
        while ring.queued_frames() + step <= ring.capacity_frames() {
            assert!(Instant::now() < end, "never full");
            std::thread::sleep(Duration::from_millis(1));
        }
        if track.levels().iter().any(|b| *b >= 4) {
            bars_at = bars_at.or(Some(i));
        }
        let mut out = vec![0i16; step * 2];
        ring.fill(&mut out);
        if out.iter().any(|s| s.unsigned_abs() > 1_000) {
            sound_at = sound_at.or(Some(i));
        }
    }
    let (bars, sound): (i32, i32) = (bars_at.expect("no bars"), sound_at.expect("no sound"));
    assert!((bars - sound).abs() <= 1, "bars at {bars}, sound at {sound}");
}
