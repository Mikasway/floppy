//! The states after the saves, on the RomM thread.

use std::path::Path;
use std::sync::{Arc, Mutex};

use slot::romm::api::{Api, ApiError, Cancel, Install, Outcome, Pending, Poll, RomInfo, Room};
use slot::romm::jobs::Runner;
use slot::romm::links::{note, server_key, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::state_api::{StateApi, There};
use slot::romm::{RommConf, RommEvent};
use slot_store::{Core, Platform, StateRing};
use tempfile::{tempdir, TempDir};

#[derive(Default)]
struct State {
    /// What was asked, in order.
    said: Vec<String>,
    save: Option<Vec<u8>>,
    state: Option<(String, There, Vec<u8>)>,
    no_save: Option<ApiError>,
    no_state: Option<ApiError>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl SaveApi for Fake {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }
    fn newest(&self, _: u64, _: Kind) -> Result<Listed, ApiError> {
        let s = self.0.lock().unwrap();
        let version = s.save.as_ref().map(|sav| Version {
            id: 90,
            size: sav.len() as u64,
            md5: slot_achievements::md5_hex(sav),
            at: 1_767_225_600,
        });
        s.no_save
            .clone()
            .map_or(Ok(Listed { version, now: None }), Err)
    }
    fn content(&self, _: &Version) -> Result<Vec<u8>, ApiError> {
        Ok(self.0.lock().unwrap().save.clone().unwrap())
    }
    fn send(&self, _: u64, _: Kind, _: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let mut s = self.0.lock().unwrap();
        s.said.push("save".into());
        s.save = Some(sav.to_vec());
        Ok(90)
    }
}

impl StateApi for Fake {
    fn list(&self, _: u64, label: &str) -> Result<Vec<There>, ApiError> {
        let s = self.0.lock().unwrap();
        let all = s.state.iter().filter(|(l, ..)| l == label);
        Ok(all.map(|(_, there, _)| there.clone()).collect())
    }
    fn content(&self, _: &There) -> Result<Vec<u8>, ApiError> {
        Ok(self.0.lock().unwrap().state.clone().unwrap().2)
    }
    fn send(&self, _: u64, label: &str, name: &str, state: &[u8]) -> Result<(), ApiError> {
        let mut s = self.0.lock().unwrap();
        s.said.push(format!("state {name}"));
        if let Some(e) = &s.no_state {
            return Err(e.clone());
        }
        let there = There {
            id: 5,
            name: name.into(),
            size: state.len() as u64,
            at: 1_767_225_700,
        };
        s.state = Some((label.into(), there, state.to_vec()));
        Ok(())
    }
}

/// None of this is asked here.
impl Api for Fake {
    fn version(&self) -> Result<String, ApiError> {
        Err(ApiError::Offline)
    }
    fn pair_start(&self, _: &RommConf) -> Result<Pending, ApiError> {
        Err(ApiError::Offline)
    }
    fn pair_poll(&self, _: &str) -> Result<Poll, ApiError> {
        Err(ApiError::Offline)
    }
    fn enable_install(&self, _: &str, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    fn claim(&self) -> Result<Vec<Install>, ApiError> {
        Err(ApiError::Offline)
    }
    fn device_exists(&self) -> Result<bool, ApiError> {
        Err(ApiError::Offline)
    }
    fn rom(&self, _: u64) -> Result<RomInfo, ApiError> {
        Err(ApiError::Offline)
    }
    fn download(
        &self,
        _: u64,
        _: &str,
        _: &[u64],
        _: &Path,
        _: &Room,
        _: &Cancel,
    ) -> Result<(), ApiError> {
        Err(ApiError::Offline)
    }
    fn report(&self, _: &str, _: &Outcome) -> Result<(), ApiError> {
        Err(ApiError::Offline)
    }
    fn delete_device(&self) -> Result<(), ApiError> {
        Err(ApiError::Offline)
    }
}

fn console(api: &Fake, client_id: &str) -> (TempDir, Runner) {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), b"rom").unwrap();
    let build = d
        .path()
        .join("System")
        .join(slot::core::dylib_name(Core::Mgba));
    std::fs::create_dir_all(build.parent().unwrap()).unwrap();
    std::fs::write(build, b"build").unwrap();
    let conf = RommConf {
        server: "romm.local".into(),
        client_id: client_id.into(),
        device_id: Some("d1".into()),
        token: Some("t1".into()),
        ..RommConf::default()
    };
    let link = Link {
        rom_id: 7,
        size: 3,
        server: server_key(&conf.origin()),
        platform: Platform::Gba,
        stem: "Emerald".into(),
    };
    note(d.path(), link).unwrap();
    let (a, b, c) = (api.clone(), api.clone(), api.clone());
    let make = Box::new(move |_: &RommConf| Box::new(a.clone()) as Box<dyn Api>);
    let mut runner = Runner::new(d.path().into(), make, |_, _| false)
        .with_saves(Box::new(move |_| Box::new(b.clone())))
        .with_states(Box::new(move |_| Box::new(c.clone())));
    runner.start(&conf);
    (d, runner)
}

fn pass(runner: &mut Runner) -> Vec<RommEvent> {
    let mut events = Vec::new();
    runner.send_saves(&mut |e| events.push(e));
    events
}

fn ring(d: &TempDir) -> StateRing {
    StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald")
}

fn play(d: &TempDir) {
    std::fs::write(d.path().join("Saves/GBA/Emerald.sav"), b"save").unwrap();
    ring(d).write_resume(b"left").unwrap();
}

fn said(api: &Fake) -> Vec<String> {
    std::mem::take(&mut api.0.lock().unwrap().said)
}

/// In one pass on each side: the save first, or the state would find none to go with.
#[test]
fn the_save_goes_then_its_state_and_both_come() {
    let api = Fake::default();
    let ((a, mut ra), (b, mut rb)) = (console(&api, "a"), console(&api, "b"));
    assert_eq!(pass(&mut ra), [RommEvent::Saves(true)]);
    play(&a);
    assert_eq!(pass(&mut ra), []);
    let name = slot::romm::state_pass::name_of("a");
    assert_eq!(said(&api), ["save".to_string(), format!("state {name}")]);
    // Said once for both.
    assert_eq!(
        pass(&mut rb),
        [RommEvent::Saves(true), RommEvent::SavesCame]
    );
    assert_eq!(
        std::fs::read(b.path().join("Saves/GBA/Emerald.sav")).unwrap(),
        b"save"
    );
    let all = ring(&b).list().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(std::fs::read(&all[0].state).unwrap(), b"left");
    assert_eq!(ring(&b).read_resume().unwrap(), None);
    assert_eq!(pass(&mut rb), []);
}

#[test]
fn a_state_that_comes_alone_is_said() {
    let api = Fake::default();
    let ((a, mut ra), (b, mut rb)) = (console(&api, "a"), console(&api, "b"));
    pass(&mut ra);
    std::fs::write(b.path().join("Saves/GBA/Emerald.sav"), b"save").unwrap();
    pass(&mut rb);
    play(&a);
    pass(&mut ra);
    assert_eq!(pass(&mut rb), [RommEvent::SavesCame]);
}

#[test]
fn no_state_goes_while_the_saves_are_not_settled() {
    let api = Fake::default();
    let (d, mut r) = console(&api, "a");
    pass(&mut r);
    play(&d);
    api.0.lock().unwrap().no_save = Some(ApiError::Offline);
    pass(&mut r);
    assert_eq!(said(&api), [] as [&str; 0]);
    api.0.lock().unwrap().no_save = None;
    pass(&mut r);
    assert_eq!(said(&api).len(), 2);
    // Nor when the save here was settled before: the server may have a newer one.
    ring(&d).write_resume(b"left again").unwrap();
    api.0.lock().unwrap().no_save = Some(ApiError::Offline);
    pass(&mut r);
    assert_eq!(said(&api), [] as [&str; 0]);
}

/// Two consoles with no id would each take the other's for its own.
#[test]
fn a_console_with_no_id_shares_no_state() {
    let api = Fake::default();
    let (d, mut r) = console(&api, "");
    pass(&mut r);
    play(&d);
    pass(&mut r);
    assert_eq!(said(&api), ["save"]);
}

#[test]
fn a_right_taken_back_stops_all() {
    let api = Fake::default();
    let (d, mut r) = console(&api, "a");
    pass(&mut r);
    play(&d);
    api.0.lock().unwrap().no_state = Some(ApiError::Client(403));
    assert_eq!(pass(&mut r), [RommEvent::Saves(false)]);
    said(&api);
    assert_eq!(pass(&mut r), []);
    assert_eq!(said(&api), [] as [&str; 0]);
}
