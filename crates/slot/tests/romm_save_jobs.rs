//! The saves among the other jobs of the RomM thread.

use std::path::Path;
use std::sync::{Arc, Mutex};

use slot::romm::api::{Api, ApiError, Cancel, Install, Outcome, Pending, Poll, RomInfo, Room};
use slot::romm::jobs::Runner;
use slot::romm::links;
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::{RommConf, RommEvent};
use slot_store::Platform;
use tempfile::{tempdir, TempDir};

#[derive(Default)]
struct State {
    may: Option<Result<bool, ApiError>>,
    send: Option<ApiError>,
    asked: usize,
    sent: Vec<(u64, Vec<u8>)>,
    there: Option<Vec<u8>>,
    installs: Vec<Install>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl SaveApi for Fake {
    fn allowed(&self) -> Result<bool, ApiError> {
        let mut s = self.0.lock().unwrap();
        s.asked += 1;
        s.may.clone().unwrap_or(Ok(true))
    }

    fn newest(&self, _: u64, _: Kind) -> Result<Listed, ApiError> {
        let s = self.0.lock().unwrap();
        let version = s.there.as_ref().map(|sav| Version {
            id: 90,
            size: sav.len() as u64,
            md5: slot_achievements::md5_hex(sav),
            at: 1_767_225_600,
        });
        Ok(Listed { version, now: None })
    }

    fn content(&self, _: &Version) -> Result<Vec<u8>, ApiError> {
        Ok(self.0.lock().unwrap().there.clone().unwrap())
    }

    fn send(&self, rom_id: u64, _: Kind, _: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let mut s = self.0.lock().unwrap();
        s.sent.push((rom_id, sav.to_vec()));
        s.send.clone().map_or(Ok(1), Err)
    }
}

impl Api for Fake {
    fn version(&self) -> Result<String, ApiError> {
        Ok("5.5.2".into())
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
        Ok(std::mem::take(&mut self.0.lock().unwrap().installs))
    }
    fn device_exists(&self) -> Result<bool, ApiError> {
        Ok(true)
    }
    fn rom(&self, id: u64) -> Result<RomInfo, ApiError> {
        Ok(RomInfo {
            platform_slug: "gb".into(),
            fs_name: format!("Game{id}.gb"),
            size: None,
            files: Vec::new(),
        })
    }
    fn download(
        &self,
        _: u64,
        _: &str,
        _: &[u64],
        to: &Path,
        _: &Room,
        _: &Cancel,
    ) -> Result<(), ApiError> {
        std::fs::write(to, b"rom").unwrap();
        Ok(())
    }
    fn report(&self, _: &str, _: &Outcome) -> Result<(), ApiError> {
        Ok(())
    }
    fn delete_device(&self) -> Result<(), ApiError> {
        Ok(())
    }
}

fn conf() -> RommConf {
    RommConf {
        server: "romm.local".into(),
        device_id: Some("d1".into()),
        token: Some("t1".into()),
        ..RommConf::default()
    }
}

fn runner(d: &TempDir, api: &Fake) -> Runner {
    let (a, b) = (api.clone(), api.clone());
    let runner = Runner::new(
        d.path().into(),
        Box::new(move |_| Box::new(a.clone())),
        |_, _| false,
    );
    let mut runner = runner.with_saves(Box::new(move |_| Box::new(b.clone())));
    runner.start(&conf());
    runner
}

fn install(runner: &mut Runner, api: &Fake, rom_id: u64) {
    api.0.lock().unwrap().installs = vec![Install {
        id: format!("r{rom_id}"),
        rom_id,
        file_ids: vec![1],
    }];
    let task = runner.claim(&mut |_| {}).expect("an install");
    let id = task.id().to_string();
    let result = task.run(&mut |_| {});
    runner.ran(&id, result, &mut |_| {});
}

fn send(runner: &mut Runner) -> Vec<RommEvent> {
    let mut events = Vec::new();
    runner.send_saves(&mut |e| events.push(e));
    events
}

fn play(d: &TempDir, stem: &str, sav: &[u8]) {
    std::fs::write(d.path().join(format!("Saves/GB/{stem}.sav")), sav).unwrap();
}

fn card() -> TempDir {
    let d = tempdir().unwrap();
    slot::root::ensure(d.path());
    d
}

#[test]
fn a_game_from_the_server_sends_its_save_there() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    install(&mut r, &api, 4);
    let links = links::load(d.path()).unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!((links[0].rom_id, links[0].size), (4, 3));
    assert_eq!(
        (links[0].platform, links[0].stem.as_str()),
        (Platform::Gb, "Game4")
    );
    play(&d, "Game4", b"played");
    play(&d, "Copied by hand", b"not from there");
    assert_eq!(send(&mut r), [RommEvent::Saves(true)]);
    assert_eq!(send(&mut r), []);
    let s = api.0.lock().unwrap();
    assert_eq!(s.sent, [(4, b"played".to_vec())]);
    assert_eq!(s.asked, 1);
}

/// A console paired before saves were sent: it says so once, and games still come.
#[test]
fn an_older_pairing_still_installs_games() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    install(&mut r, &api, 4);
    play(&d, "Game4", b"played");
    api.0.lock().unwrap().may = Some(Ok(false));
    assert_eq!(send(&mut r), [RommEvent::Saves(false)]);
    assert_eq!(send(&mut r), []);
    install(&mut r, &api, 5);
    assert!(d.path().join("Games/GB/Game5.gb").exists());
    assert_eq!(api.0.lock().unwrap().sent, []);
    // Paired again.
    api.0.lock().unwrap().may = None;
    r.start(&conf());
    assert_eq!(send(&mut r), [RommEvent::Saves(true)]);
    assert_eq!(api.0.lock().unwrap().sent.len(), 1);
}

#[test]
fn a_right_to_read_alone_is_not_the_right_to_send() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    install(&mut r, &api, 4);
    play(&d, "Game4", b"played");
    api.0.lock().unwrap().send = Some(ApiError::Client(403));
    let said = [RommEvent::Saves(true), RommEvent::Saves(false)];
    assert_eq!(send(&mut r), said);
    assert_eq!(send(&mut r), []);
    assert_eq!(api.0.lock().unwrap().sent.len(), 1);
}

#[test]
fn a_server_not_heard_is_asked_again() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    api.0.lock().unwrap().may = Some(Err(ApiError::Offline));
    assert_eq!(send(&mut r), []);
    api.0.lock().unwrap().may = None;
    assert_eq!(send(&mut r), [RommEvent::Saves(true)]);
}

#[test]
fn nothing_is_sent_once_disconnected() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    install(&mut r, &api, 4);
    play(&d, "Game4", b"played");
    r.disconnect(&conf(), &mut |_| {});
    assert_eq!(send(&mut r), []);
    assert_eq!(api.0.lock().unwrap().sent, []);
}

/// Said each time one came, and only then.
#[test]
fn a_save_that_came_is_said() {
    let (d, api) = (card(), Fake::default());
    let mut r = runner(&d, &api);
    install(&mut r, &api, 4);
    assert_eq!(send(&mut r), [RommEvent::Saves(true)]);
    api.0.lock().unwrap().there = Some(b"theirs".to_vec());
    assert_eq!(send(&mut r), [RommEvent::SavesCame]);
    let sav = std::fs::read(d.path().join("Saves/GB/Game4.sav")).unwrap();
    assert_eq!(sav, b"theirs");
    assert_eq!(send(&mut r), []);
    assert_eq!(api.0.lock().unwrap().sent, []);
}
