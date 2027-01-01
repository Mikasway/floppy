//! The test channel: what is offered with Test Versions on, the way back to the stable version
//! with it off, and what is said before either. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use common::{app_booting_at, connect, reach, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use sha2::Digest;
use slot::app::{App, UpdateCart, UpdateScene, AUTO_UPDATE_FIRST_MS};
use slot::update::{
    check_with, install_with, Kind, Release, Running, UpdateEvent, UpdateFail, UpdateJob,
    UpdateJobs, FLOPPY_LATEST, STAGING,
};
use slot::update_channel::{newest_test, RELEASES_LIST};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, KidMode, Language, SlotState, RETURNS};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

/// One language for the whole process.
static LANG: Mutex<()> = Mutex::new(());

fn one_language() -> MutexGuard<'static, ()> {
    LANG.lock().unwrap_or_else(PoisonError::into_inner)
}

const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn versions_json(v: &str) -> String {
    format!(
        r#"{{"version": "{v}", "tag": "v{v}", "zip": "floppy-v{v}-h700.zip", "size": 88349796, "sha256": "{SHA}"}}"#
    )
}

fn listed(releases: &[(&str, bool, bool)]) -> String {
    let all: Vec<String> = releases
        .iter()
        .map(|(tag, test, draft)| {
            format!(r#"{{"tag_name": "{tag}", "prerelease": {test}, "draft": {draft}}}"#)
        })
        .collect();
    format!("[{}]", all.join(","))
}

/// A look from `running`, with what GitHub has: the stable version and the list.
fn look(
    running: &str,
    stable: &str,
    list: Result<String, UpdateFail>,
    tests: bool,
    rejected: Option<&str>,
) -> (UpdateEvent, Vec<String>) {
    let mut asked = Vec::new();
    let mut fetch = |url: &str| {
        asked.push(url.to_string());
        if url == FLOPPY_LATEST {
            return Ok(versions_json(stable).into_bytes());
        }
        if url == RELEASES_LIST {
            return list.clone().map(String::into_bytes);
        }
        let one = url.strip_prefix("https://github.com/Mikasway/floppy/releases/download/v");
        match one.and_then(|rest| rest.strip_suffix("/versions.json")) {
            Some(v) => Ok(versions_json(v).into_bytes()),
            None => Err(UpdateFail::Offline),
        }
    };
    let running = Running { slot: running, baseos: None, rejected, tests };
    let event = check_with(u64::MAX / 2, &mut fetch, running);
    (event, asked)
}

fn only(event: UpdateEvent) -> Release {
    match event {
        UpdateEvent::Available(mut offers) if offers.len() == 1 => offers.remove(0),
        other => panic!("not one offer: {other:?}"),
    }
}

#[test]
fn the_newest_test_version_is_read_by_number_and_a_draft_or_a_stable_one_never_is() {
    let list = listed(&[
        ("v3.9.0", true, false),
        ("v3.10.0", true, false),
        ("v3.11.0", true, true),
        ("v3.12.0", false, false),
        ("v3.13.0-beta", true, false),
        ("nightly", true, false),
    ]);
    assert_eq!(newest_test(&list), Ok(Some("3.10.0".into())));
    assert_eq!(newest_test("[]"), Ok(None));
    assert_eq!(newest_test(r#"{"message": "rate limit"}"#), Err(UpdateFail::Bad));
}

#[test]
fn a_test_version_is_offered_only_with_the_setting_on() {
    let list = || Ok(listed(&[("v3.1.0", true, false), ("v3.0.4", false, false)]));
    let (event, asked) = look("3.0.4", "3.0.4", list(), false, None);
    assert_eq!(event, UpdateEvent::UpToDate);
    assert!(!asked.iter().any(|u| u == RELEASES_LIST), "the list was read: {asked:?}");

    let offer = only(look("3.0.4", "3.0.4", list(), true, None).0);
    assert!(offer.test && !offer.returns());
    assert_eq!((&*offer.version, &*offer.running, offer.size), ("3.1.0", "3.0.4", 88_349_796));
    assert_eq!(
        offer.url,
        "https://github.com/Mikasway/floppy/releases/download/v3.1.0/floppy-v3.1.0-h700.zip"
    );
}

#[test]
fn with_tests_on_the_higher_number_wins_and_one_that_did_not_start_is_not_offered() {
    let list = || Ok(listed(&[("v3.1.1", true, false), ("v3.1.0", true, false)]));
    let stable = only(look("3.0.4", "3.2.0", list(), true, None).0);
    assert_eq!((&*stable.version, stable.test), ("3.2.0", false));
    // Nor is the test version before it: that one may have been put aside earlier.
    let (event, _) = look("3.0.4", "3.0.4", list(), true, Some("3.1.1"));
    assert_eq!(event, UpdateEvent::UpToDate);
    // On the test version already, with the setting still on: no way back is pushed.
    let (event, _) = look("3.1.1", "3.0.4", list(), true, None);
    assert_eq!(event, UpdateEvent::UpToDate);
}

#[test]
fn a_list_that_cannot_be_read_never_says_up_to_date_nor_hides_a_stable_version() {
    let lost = || Err(UpdateFail::Offline);
    let (event, _) = look("3.0.4", "3.0.4", lost(), true, None);
    assert_eq!(event, UpdateEvent::Failed(UpdateFail::Offline));
    assert_eq!(only(look("3.0.4", "3.0.5", lost(), true, None).0).version, "3.0.5");
}

#[test]
fn a_test_version_whose_own_list_names_another_is_refused() {
    let mut fetch = |url: &str| match url {
        FLOPPY_LATEST => Ok(versions_json("3.0.4").into_bytes()),
        RELEASES_LIST => Ok(listed(&[("v3.1.0", true, false)]).into_bytes()),
        u if u.ends_with("/v3.1.0/versions.json") => Ok(versions_json("3.5.0").into_bytes()),
        _ => Err(UpdateFail::Offline),
    };
    let running = Running { slot: "3.0.4", baseos: None, rejected: None, tests: true };
    let event = check_with(u64::MAX / 2, &mut fetch, running);
    assert_eq!(event, UpdateEvent::Failed(UpdateFail::Bad));
}

#[test]
fn with_tests_off_a_test_version_is_offered_the_last_stable_one_though_smaller() {
    let list = || Ok(listed(&[("v3.1.0", true, false)]));
    let back = only(look("3.1.0", "3.0.4", list(), false, None).0);
    assert!(back.returns() && !back.test);
    assert_eq!(back.summary(), "Stable version 3.0.4, 89 MB");
    // The stable version that did not start here is not offered either.
    assert_eq!(look("3.1.0", "3.0.4", list(), false, Some("3.0.4")).0, UpdateEvent::UpToDate);
    assert_eq!(look("3.1.0", "3.1.0", list(), false, None).0, UpdateEvent::UpToDate);
}

fn zip() -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for name in [
        "slot",
        "launch_frontend.sh",
        "mgba_libretro.so",
        "gpsp_libretro.so",
        "gambatte_libretro.so",
    ] {
        w.start_file(format!("floppy/System/{name}"), zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(name.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn stable(running: &str, version: &str, bytes: &[u8]) -> Release {
    Release {
        kind: Kind::Slot,
        running: running.into(),
        version: version.into(),
        url: "https://example.invalid/floppy.zip".into(),
        sha256: sha2::Sha256::digest(bytes).into(),
        size: bytes.len() as u64,
        test: false,
    }
}

#[test]
fn going_back_checks_the_digest_then_copies_the_settings_and_the_protected_states() {
    let d = tempfile::tempdir().unwrap();
    let put = |rel: &str, bytes: &[u8]| {
        let path = d.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    put("Config/favorites.txt", b"dc/Crazy Taxi\n");
    let state = "States/GBA/mgba/Emerald/2026-12-01_10-00-00";
    put(&format!("{state}.state"), b"state");
    put(&format!("{state}.keep"), b"");
    let copies = || match std::fs::read_dir(d.path().join(RETURNS)) {
        Ok(dirs) => dirs.map(|e| e.unwrap().path()).collect::<Vec<_>>(),
        Err(_) => Vec::new(),
    };
    let bytes = zip();
    let back = stable("3.1.0", "3.0.4", &bytes);

    let mut damaged = bytes.clone();
    damaged[10] ^= 1;
    let event = install_with(d.path(), &mut |_| Ok(damaged.clone()), &back);
    assert_eq!(event, UpdateEvent::Failed(UpdateFail::Checksum));
    assert!(copies().is_empty() && !d.path().join(STAGING).exists());

    // Forward: nothing to copy.
    let on = stable("3.0.4", "3.1.0", &bytes);
    assert_eq!(install_with(d.path(), &mut |_| Ok(bytes.clone()), &on), UpdateEvent::Staged);
    assert!(copies().is_empty());

    assert_eq!(install_with(d.path(), &mut |_| Ok(bytes.clone()), &back), UpdateEvent::Staged);
    let [copy] = &copies()[..] else { panic!("no copy, or two") };
    assert_eq!(std::fs::read(copy.join("Config/favorites.txt")).unwrap(), b"dc/Crazy Taxi\n");
    assert_eq!(std::fs::read(copy.join(format!("{state}.state"))).unwrap(), b"state");
    assert!(d.path().join(format!("{state}.state")).is_file(), "the state itself left");

    // A version that knows the mark keeps those states: no second copy of them.
    let later = stable("3.3.0", "3.2.0", &bytes);
    assert_eq!(install_with(d.path(), &mut |_| Ok(bytes.clone()), &later), UpdateEvent::Staged);
    let without = copies().into_iter().find(|c| c != copy).expect("a second copy");
    assert!(without.join("Config/favorites.txt").is_file() && !without.join("States").exists());
}

#[test]
fn without_its_copy_nothing_is_put_in() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("Backups"), b"").unwrap();
    let bytes = zip();
    let back = stable("3.1.0", "3.0.4", &bytes);
    let event = install_with(d.path(), &mut |_| Ok(bytes.clone()), &back);
    assert_eq!(event, UpdateEvent::Failed(UpdateFail::Bad));
    assert!(!d.path().join(STAGING).exists());
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<(Vec<UpdateJob>, VecDeque<UpdateEvent>)>>);

impl UpdateJobs for Fake {
    fn ask(&mut self, job: UpdateJob) {
        self.0.lock().unwrap().0.push(job);
    }
    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.lock().unwrap().1.pop_front()
    }
}

impl Fake {
    fn asked(&self) -> Vec<UpdateJob> {
        self.0.lock().unwrap().0.clone()
    }
    fn say(&self, a: &mut App, offers: Vec<Release>) {
        self.0.lock().unwrap().1.push_back(UpdateEvent::Available(offers));
        a.tick_ms(a.now() + 1);
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn started(state: SlotState) -> (TempDir, App, Fake) {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(d.path(), &SlotState { clock_set: true, ..state }).unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    let jobs = Fake::default();
    a.set_update_jobs(Box::new(jobs.clone()));
    connect(&mut a);
    (d, a, jobs)
}

fn on_row(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    for (row, enters) in [(QuickRow::System, true), (row, false)] {
        reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if enters {
            press(a, Btn::A);
        }
    }
}

/// Built at a number that stays above the real one and under it.
fn test_version() -> Release {
    Release { running: "3.0.4".into(), test: true, size: 88_349_796, ..stable("", "3.1.0", b"") }
}

fn way_back() -> Release {
    Release { size: 88_349_796, ..stable("3.1.0", "3.0.4", b"") }
}

#[test]
fn the_setting_is_off_as_it_comes_kept_on_the_card_and_not_a_childs() {
    let (d, mut a, jobs) = started(SlotState::default());
    on_row(&mut a, QuickRow::TestVersions);
    assert_eq!(a.quick_value(QuickRow::TestVersions), Some(QuickValue::Off));
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::TestVersions), Some(QuickValue::On));
    a.flush_state();
    assert!(read_slot_state(d.path()).test_versions);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(jobs.asked(), [UpdateJob::CheckTests]);

    let kid = SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() };
    assert!(started(kid).1.hidden_rows().contains(&QuickRow::TestVersions));
}

#[test]
fn a_test_version_says_so_with_its_size_and_nothing_is_downloaded_before_a() {
    let _one = one_language();
    let (_d, mut a, jobs) = started(SlotState { test_versions: true, ..SlotState::default() });
    on_row(&mut a, QuickRow::CheckUpdates);
    press(&mut a, Btn::A);
    jobs.say(&mut a, vec![test_version()]);
    let said = ("A test version is available".into(), "Test version 3.1.0, 89 MB".into());
    assert_eq!(a.update_text(), Some(said));
    assert_eq!(jobs.asked(), [UpdateJob::CheckTests]);
    press(&mut a, Btn::A);
    assert_eq!(jobs.asked()[1..], [UpdateJob::Install(test_version())]);
}

#[test]
fn going_back_warns_first_and_b_leaves_it() {
    let (_d, mut a, jobs) = started(SlotState::default());
    on_row(&mut a, QuickRow::CheckUpdates);
    for goes in [false, true] {
        press(&mut a, Btn::A);
        jobs.say(&mut a, vec![way_back()]);
        assert_eq!(a.update_text().unwrap().0, "Back to the stable version");
        let asked = jobs.asked();
        press(&mut a, Btn::A);
        assert_eq!(a.update_text().unwrap().0, "Go back to version 3.0.4?");
        assert_eq!(jobs.asked(), asked, "downloaded before the warning was read");
        press(&mut a, if goes { Btn::A } else { Btn::B });
        assert_eq!(a.update_shown(), goes);
        let installs = jobs.asked().contains(&UpdateJob::Install(way_back()));
        assert_eq!(installs, goes);
    }
}

#[test]
fn slots_own_look_never_offers_to_go_back() {
    let (_d, mut a, jobs) = started(SlotState::default());
    while a.now() < AUTO_UPDATE_FIRST_MS + 1_000 {
        a.tick_ms(a.now() + 500);
    }
    assert_eq!(jobs.asked(), [UpdateJob::Check]);
    jobs.say(&mut a, vec![way_back()]);
    assert!(!a.update_shown());
}

fn picture(lang: Lang, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    set_lang(lang);
    let (_d, mut a, jobs) = started(SlotState {
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        test_versions: true,
        ..SlotState::default()
    });
    a.set_two_panels(false);
    a.set_panel(panel);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    picture::dress(&mut a, &mut r, size, true);
    let [cart, baseos] = [slot_ui::update_cart_face(), slot_ui::baseos_cart_face()]
        .map(|f| r.tex(f.w, f.h, f.rgba))
        .map(|tex| UpdateCart { cart: tex, interior: tex, face: tex });
    a.set_update_scene(UpdateScene {
        carts: [cart, baseos],
        chip: cart.face,
        board: cart.face,
        logo: (cart.face, 480, 320),
        logo_ground: [0.0, 0.0, 0.0, 1.0],
    });
    let legends = [false, true].map(|light| {
        slot_ui::update_legends(slot_ui::footer_ink(light)).map(|f| {
            let (tex, w, _) = picture::up(&mut r, f);
            (tex, w)
        })
    });
    a.set_update_legends(legends);
    let mut shot = |a: &mut App, name: &str| {
        if let Some((title, detail)) = a.update_text() {
            let title = match a.update_headline() {
                true => slot_ui::headline_face(&title),
                false => slot_ui::message_title_face(&title),
            };
            let said = tr(&detail).into_owned();
            assert_eq!(fr, said != detail, "{name}: not in the player's language: {said}");
            let detail = slot_ui::message_detail_face(&detail);
            // A line cut short does not show its last letter.
            let other = format!("{}X", said.strip_suffix(char::is_alphanumeric).unwrap_or(&said));
            assert!(detail.rgba != slot_ui::message_detail_face(&other).rgba, "{name}: cut: {said}");
            for face in [&title, &detail] {
                assert!(face.w <= size.0 - 16, "{name} {size:?}: {} wide", face.w);
            }
            let faces = [title, detail].map(|f| picture::up(&mut r, f));
            a.set_update_faces(faces.to_vec());
        }
        let now = a.now();
        for step in 1..=40 {
            a.tick_ms(now + step * 25);
        }
        let mut out = Vec::new();
        a.draw(&mut out);
        let px = picture::shoot(&mut r, &out, size);
        let lang = if fr { "fr" } else { "en" };
        picture::save_png(&px, size, &format!("{name}-{lang}-{}", panel.0));
    };
    on_row(&mut a, QuickRow::TestVersions);
    shot(&mut a, "1-setting");
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    jobs.say(&mut a, vec![test_version()]);
    shot(&mut a, "2-test-version");
    press(&mut a, Btn::B);
    press(&mut a, Btn::A);
    let baseos = Release { kind: Kind::BaseOs, ..stable("1.3.0", "1.4.0", b"") };
    jobs.say(&mut a, vec![test_version(), Release { size: 41_000_000, ..baseos }]);
    shot(&mut a, "3-with-baseos");
    press(&mut a, Btn::B);
    press(&mut a, Btn::A);
    jobs.say(&mut a, vec![way_back()]);
    shot(&mut a, "4-way-back");
    press(&mut a, Btn::A);
    shot(&mut a, "5-warning");
}

#[test]
fn every_screen_of_the_channel_holds_its_words() {
    let _one = one_language();
    std::env::remove_var("SLOT_LANG");
    for panel in [(640, 480), (720, 480)] {
        for lang in [Lang::Fr, Lang::En] {
            picture(lang, panel);
        }
    }
    set_lang(Lang::En);
}
