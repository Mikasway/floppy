//! Bluetooth Headset in Settings → System: from the row to headphones that are heard, and back to
//! the speaker. `SCRATCH_PNG_DIR` keeps the pictures of the page.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::{App, NetLegends, Phase};
use slot::audio::headset::Route;
use slot::headset::{Device, Headset, Radio};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{footer_ink, menu_detail_face, prompt_legends, quick_value_cuts, quick_value_face, NetLine, QuickRow, QuickValue};
use tempfile::TempDir;

const BUDS: &str = "AA:BB:CC:DD:EE:01";

#[derive(Default)]
struct Air {
    up: bool,
    /// The search lasts until the test ends it.
    searching: bool,
    devices: Vec<Device>,
}

struct Fake(Arc<Mutex<Air>>);

impl Fake {
    fn set(&self, mac: &str, paired: bool, on: bool) -> bool {
        for d in self.0.lock().unwrap().devices.iter_mut().filter(|d| d.mac == mac) {
            (d.paired, d.linked, d.sound) = (paired, on, on);
        }
        true
    }
}

impl Radio for Fake {
    fn start(&mut self) -> bool {
        self.0.lock().unwrap().up = true;
        true
    }
    fn stop(&mut self) {
        self.0.lock().unwrap().up = false;
    }
    fn devices(&mut self) -> Vec<Device> {
        self.0.lock().unwrap().devices.clone()
    }
    fn search(&mut self, _: u32) {
        while self.0.lock().unwrap().searching {
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut air = self.0.lock().unwrap();
        if air.devices.is_empty() {
            air.devices.push(device(BUDS, "WH-1000XM5"));
            air.devices.push(device("AA:BB:CC:DD:EE:02", "Living Room Portable Speaker Mk II"));
        }
    }
    fn pair(&mut self, mac: &str) -> bool {
        self.set(mac, true, true)
    }
    fn connect(&mut self, mac: &str) -> bool {
        self.set(mac, true, true)
    }
    fn disconnect(&mut self, mac: &str) {
        self.set(mac, true, false);
    }
    fn forget(&mut self, mac: &str) {
        self.0.lock().unwrap().devices.retain(|d| d.mac != mac);
    }
    fn links(&mut self) -> usize {
        self.0.lock().unwrap().devices.iter().filter(|d| d.linked).count()
    }
}

fn device(mac: &str, name: &str) -> Device {
    Device { mac: mac.into(), name: name.into(), paired: false, linked: false, sound: false }
}

fn booted(w: u32, state: SlotState) -> (TempDir, App, Arc<Mutex<Air>>) {
    let d = tmp_root_with_carts(&["Emerald"]);
    let state = SlotState { clock_set: true, language_picked: true, ..state };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((w, 480));
    let air = Arc::new(Mutex::new(Air::default()));
    let route = Box::leak(Box::new(Route::new()));
    a.set_headset(Headset::spawn(Box::new(Fake(air.clone())), route));
    (d, a, air)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
    a.update(1.0 / 60.0);
}

fn until(a: &mut App, what: &str, holds: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !holds(a) {
        assert!(Instant::now() < end, "never {what}: {:?}", said(a));
        a.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn said(a: &App) -> Vec<(String, Option<String>)> {
    let lines = a.network_screen().map(|s| s.lines).unwrap_or_default();
    lines.into_iter().map(|l| (l.label, l.value)).collect()
}

fn says(a: &App, label: &str, value: Option<&str>) -> bool {
    said(a).contains(&(label.to_string(), value.map(str::to_string)))
}

fn open(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::Headset] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(a, Btn::A);
    }
    assert!(matches!(a.phase(), Phase::Headset { .. }), "{:?}", a.phase());
}

fn to_line(a: &mut App, label: &str) {
    for _ in 0..12 {
        let s = a.network_screen().unwrap();
        if s.lines[s.selected].label == label {
            return;
        }
        press(a, Btn::Down);
    }
    panic!("no line {label}: {:?}", said(a));
}

#[test]
fn a_console_without_the_radio_has_no_row() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(a.hidden_rows().contains(&QuickRow::Headset));
    let (_d, a, _) = booted(720, SlotState::default());
    assert!(!a.hidden_rows().contains(&QuickRow::Headset));
}

#[test]
fn it_is_off_until_asked_for() {
    let (_d, mut a, air) = booted(720, SlotState::default());
    assert_eq!(a.quick_value(QuickRow::Headset), Some(QuickValue::Off));
    open(&mut a);
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(!air.lock().unwrap().up);
    assert_eq!(said(&a), [("Bluetooth".to_string(), Some("Off".to_string()))]);
    assert_eq!(a.network_screen().unwrap().message, Some(slot::headset::OFF));
}

#[test]
fn left_and_right_switch_it_as_the_bar_says_and_do_nothing_else() {
    let (_d, mut a, air) = booted(720, SlotState::default());
    open(&mut a);
    assert_eq!(a.network_action(), Some("Change"));
    press(&mut a, Btn::Right);
    assert!(a.headset_on());
    until(&mut a, "found", |a| says(a, "WH-1000XM5", None));
    to_line(&mut a, "WH-1000XM5");
    press(&mut a, Btn::Right);
    assert!(a.headset_on());
    assert!(!air.lock().unwrap().devices.iter().any(|d| d.paired));
    to_line(&mut a, "Bluetooth");
    press(&mut a, Btn::Left);
    assert!(!a.headset_on());
}

#[test]
fn a_headset_is_found_paired_heard_left_and_forgotten() {
    let (d, mut a, air) = booted(720, SlotState { volume: 80, volume_hp: 30, ..SlotState::default() });
    open(&mut a);
    press(&mut a, Btn::A);
    until(&mut a, "found", |a| says(a, "WH-1000XM5", None));
    a.flush_state();
    assert!(read_slot_state(d.path()).headset, "asked for again at the next start");
    assert_eq!(a.output_volume(), 80);

    to_line(&mut a, "WH-1000XM5");
    assert_eq!(a.network_action(), Some("Connect"));
    press(&mut a, Btn::A);
    until(&mut a, "connected", |a| says(a, "WH-1000XM5", Some("Connected")));
    until(&mut a, "at the headphones' volume", |a| a.headphones() && a.output_volume() == 30);

    // They are switched off: the speaker has its own volume again.
    Fake(air.clone()).set(BUDS, true, false);
    until(&mut a, "back on the speaker", |a| !a.headphones() && a.output_volume() == 80);
    Fake(air.clone()).set(BUDS, true, true);
    until(&mut a, "heard again", |a| a.headphones());

    to_line(&mut a, "WH-1000XM5");
    assert_eq!(a.network_action(), Some("Open"));
    press(&mut a, Btn::A);
    assert!(says(&a, "Status", Some("Connected")), "{:?}", said(&a));
    assert_eq!(a.network_action(), Some("Disconnect"));
    press(&mut a, Btn::A);
    until(&mut a, "disconnected", |a| says(a, "Status", Some("Not Connected")));
    assert_eq!(a.network_action(), Some("Connect"));
    to_line(&mut a, "Forget");
    press(&mut a, Btn::A);
    until(&mut a, "forgotten", |a| !said(a).iter().any(|(l, _)| l == "WH-1000XM5"));

    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Headset));
}

#[test]
fn the_radio_rests_with_the_lid_closed_and_comes_back() {
    let (_d, mut a, air) = booted(720, SlotState { headset: true, ..SlotState::default() });
    let mut paired = device(BUDS, "Buds");
    paired.paired = true;
    air.lock().unwrap().devices.push(paired);
    until(&mut a, "heard", |a| a.headphones());
    a.apply(Action::LidClose);
    assert!(matches!(a.phase(), Phase::Doze { .. }));
    let down = air.clone();
    until(&mut a, "down", move |_| !down.lock().unwrap().up);
    a.apply(Action::LidOpen);
    until(&mut a, "up again", move |_| air.lock().unwrap().up);
}

#[test]
fn the_page_as_it_is_drawn() {
    if std::env::var_os("SCRATCH_PNG_DIR").is_none() {
        return;
    }
    std::env::remove_var("SLOT_LANG");
    for w in [640, 720] {
        for (lang, language) in [(Lang::Fr, Language::French), (Lang::En, Language::English)] {
            let (_d, mut a, air) = booted(w, SlotState { language, ..SlotState::default() });
            set_lang(lang);
            let mut r = Raster::new();
            dress(&mut a, &mut r, (w, 480), true);
            let mut word = |right: &str| {
                [false, true].map(|light| {
                    let [_, face] = prompt_legends(footer_ink(light), "Back", right);
                    let (tex, w, _) = up(&mut r, face);
                    (tex, w)
                })
            };
            a.set_network_legends(NetLegends {
                join: word("Join"),
                scan: word("Scan"),
                cancel: word("Cancel"),
                connect: word("Connect"),
                retry: word("Retry"),
                disconnect: word("Disconnect"),
                forget: word("Forget"),
                turn_off: word("Turn Off"),
            });
            let mut keep = |a: &mut App, name: &str| {
                let out = match a.network_screen() {
                    Some(screen) => {
                        let mut pair = |t: &str| [false, true].map(|lit| up(&mut r, quick_value_face(t, lit)));
                        let lines = screen.lines.iter().map(|l| NetLine {
                            label: pair(&l.label),
                            cuts: quick_value_cuts(&l.label),
                            value: l.value.as_deref().map(&mut pair),
                            lock: false,
                            bars: None,
                        });
                        let lines = lines.collect();
                        let message = screen.message.map(|m| up(&mut r, menu_detail_face(m)));
                        a.set_network_faces(lines, message);
                        let mut out = Vec::new();
                        a.draw(&mut out);
                        out
                    }
                    None => {
                        let mut out = Vec::new();
                        a.draw(&mut out);
                        out
                    }
                };
                let px = shoot(&mut r, &out, (w, 480));
                save_png(&px, (w, 480), &format!("casque-{name}-{lang:?}-{w}").to_lowercase());
            };
            a.apply(Action::QuickMenu);
            common::reach(&mut a, QuickRow::System, |a| a.quick_menu(), |a| press(a, Btn::Down));
            press(&mut a, Btn::A);
            common::reach(&mut a, QuickRow::Headset, |a| a.quick_menu(), |a| press(a, Btn::Down));
            keep(&mut a, "1-reglage");
            press(&mut a, Btn::A);
            keep(&mut a, "2-eteint");
            air.lock().unwrap().searching = true;
            press(&mut a, Btn::A);
            until(&mut a, "searching", |a| says(a, "Search for a Headset", Some("Searching")));
            keep(&mut a, "3-recherche");
            air.lock().unwrap().searching = false;
            until(&mut a, "found", |a| says(a, "WH-1000XM5", None));
            to_line(&mut a, "WH-1000XM5");
            keep(&mut a, "4-trouve");
            press(&mut a, Btn::A);
            until(&mut a, "connected", |a| says(a, "WH-1000XM5", Some("Connected")));
            keep(&mut a, "5-connecte");
            press(&mut a, Btn::A);
            keep(&mut a, "6-page");
            press(&mut a, Btn::B);
            air.lock().unwrap().devices.truncate(1);
            to_line(&mut a, "Search for a Headset");
            press(&mut a, Btn::A);
            until(&mut a, "none found", |a| {
                a.network_screen().is_some_and(|s| s.message == Some(slot::headset::NONE_FOUND))
            });
            keep(&mut a, "7-aucun");
        }
    }
}
