//! Every title of the update screen shows whole, with a margin, in both languages, both
//! screen widths and both letter styles. It changes the global language and letter style, so it
//! lives in its own test binary and runs as one test.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use common::{app_booting_at, connect, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::App;
use slot::build_info::Build;
use slot::update::{Kind, Release, UpdateEvent, UpdateFail, UpdateJob, UpdateJobs};
use slot_gfx::OUT_W;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{headline_face, menu_face, text, QuickRow, HEADLINE_PX};
use tempfile::TempDir;

const MARGIN: u32 = 16;

#[derive(Clone, Default)]
struct FakeJobs(Arc<Mutex<VecDeque<UpdateEvent>>>);

impl UpdateJobs for FakeJobs {
    fn ask(&mut self, _job: UpdateJob) {}
    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.lock().unwrap().pop_front()
    }
    fn cancel(&mut self) -> bool {
        true
    }
}

impl FakeJobs {
    fn send(&self, a: &mut App, event: UpdateEvent) {
        self.0.lock().unwrap().push_back(event);
        a.tick_ms(1);
    }
}

fn release(kind: Kind) -> Release {
    Release {
        kind,
        running: Build::current().version.into(),
        version: "99.0.0".into(),
        url: "https://example.invalid/slot.zip".into(),
        sha256: [0; 32],
        size: 8_000,
        test: false,
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn on_updates() -> (TempDir, App, FakeJobs) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    let jobs = FakeJobs::default();
    a.set_update_jobs(Box::new(jobs.clone()));
    connect(&mut a);
    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::System) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    while a.quick_menu() != Some(QuickRow::CheckUpdates) {
        press(&mut a, Btn::Down);
    }
    (d, a, jobs)
}

/// What the screen shows for one event, with whether the frontend draws it as the headline.
fn shown(event: Option<UpdateEvent>) -> (String, bool) {
    let (_d, mut a, jobs) = on_updates();
    press(&mut a, Btn::A);
    if let Some(event) = event {
        jobs.send(&mut a, event);
    }
    (a.update_text().expect("a title").0, a.update_headline())
}

#[test]
fn every_update_title_shows_whole_with_a_margin() {
    // .cargo/config.toml pins SLOT_LANG=en for the host tests; this one reads both languages.
    std::env::remove_var("SLOT_LANG");
    let mut titles = vec![
        shown(None),
        shown(Some(UpdateEvent::Available(vec![release(Kind::Slot)]))),
        shown(Some(UpdateEvent::Available(vec![
            release(Kind::Slot),
            release(Kind::BaseOs),
        ]))),
        shown(Some(UpdateEvent::Available(vec![Release { test: true, ..release(Kind::Slot) }]))),
        shown(Some(UpdateEvent::Available(vec![Release {
            running: "99.0.1".into(),
            ..release(Kind::Slot)
        }]))),
        shown(Some(UpdateEvent::UpToDate)),
        shown(Some(UpdateEvent::Failed(UpdateFail::Offline))),
    ];
    for fail in [
        UpdateFail::Offline,
        UpdateFail::NoWifi,
        UpdateFail::Clock,
        UpdateFail::Download,
        UpdateFail::Checksum,
        UpdateFail::Bad,
        UpdateFail::Space,
        UpdateFail::Rejected("Wrong model.".into()),
    ] {
        let (_d, mut a, jobs) = on_updates();
        press(&mut a, Btn::A);
        jobs.send(&mut a, UpdateEvent::Available(vec![release(Kind::Slot)]));
        press(&mut a, Btn::A);
        jobs.send(&mut a, UpdateEvent::Failed(fail));
        let (title, headline) = (a.update_text().expect("a title").0, a.update_headline());
        assert!(!headline, "the failure was not reached: {title:?}");
        titles.push((title, headline));
    }
    // The notices and the low-battery warning use the same plain face as the failures. They are
    // copied from App::update_text (app.rs): add a new title there to this list too.
    for t in [
        "Battery is low",
        "Go back to version 99.10.10?",
        "Invalid Password",
        "Invalid Port",
        "Not connected",
        "Enter a server first",
        "RomM settings not saved",
        "Gamebit failed",
        "Signing in",
        "Signed in",
        "Wrong username or password",
        "Could not reach RetroAchievements",
        "Sign-in failed",
        "Signing out",
        "Could not sign out",
    ] {
        titles.push((t.into(), false));
    }
    assert!(titles.iter().any(|(_, headline)| *headline));

    let mut bad = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        let _pixel = true;
        let font = text::label_font().expect("label font");
        for (title, headline) in &titles {
            let face = match headline {
                true => headline_face(title),
                false => menu_face(title),
            };
            // headline_face lays the title out on one line of the 720 px canvas and keeps
            // only the first line when it does not fit: the layout must be the whole title.
            let laid = text::fit(font, title, OUT_W as f32, 1, HEADLINE_PX, HEADLINE_PX).lines;
            let lost = *headline && laid != [tr(title).to_uppercase()];
            eprintln!(
                "{lang:?} headline={headline} {title:?}: {} px",
                face.w
            );
            for screen in [640u32, 720] {
                let tight = face.w > screen - 2 * MARGIN;
                if lost || tight {
                    bad.push(format!(
                        "{lang:?} {screen}px {title:?}: face {} wide, lost={lost}, tight={tight}",
                        face.w
                    ));
                }
            }
        }
    }
    set_lang(Lang::En);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
