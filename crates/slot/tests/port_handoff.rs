mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot::audio::Sfx;
use slot_input::{Action, Btn};
use slot_ui::QuickRow;
use slot_store::{read_slot_state, write_slot_state, Platform, SlotState};

const FILES: [&str; 7] = [
    "System/external/port.sh",
    "System/PPSSPP/lib/libSDL2-2.0.so.0",
    "Games/PORTS/blobbyvolley2/blobby.aarch64",
    "Games/PORTS/blobbyvolley2/gptokeyb",
    "Games/PORTS/blobbyvolley2/blobby.gptk",
    "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
    "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
];

/// A card whose port was in the slot: started, slot puts it in again.
fn port_card() -> tempfile::TempDir {
    let d = tmp_root_with_carts(&["Zzz"]);
    for file in FILES {
        let path = d.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }
    std::fs::write(d.path().join("Games/PORTS/Blobby Volley 2.port"), "blobbyvolley2\n").unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Blobby Volley 2".into()),
            cart_platform: Some(Platform::Port),
            clock_set: true,
            volume: 60,
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

fn run(a: &mut App, frames: u32) {
    for _ in 0..frames {
        a.update(1.0 / 60.0);
    }
}

// One test: `SLOT_RUN` belongs to the whole process.
#[test]
fn a_port_goes_to_its_launcher_and_no_core_ever_plays_it() {
    let run_dir = tempfile::tempdir().unwrap();
    std::env::set_var("SLOT_RUN", run_dir.path());
    let note = run_dir.path().join("slot-external");
    // /run/udev as BaseOS 1.6.1 has it on the console: its udevd's lock and entries, no `control`.
    let udevd = run_dir.path().join("udev/baseos-udevd.lock");
    let pad = run_dir.path().join("udev/data/c13:65");
    std::fs::create_dir_all(pad.parent().unwrap()).unwrap();
    std::fs::write(&udevd, b"").unwrap();
    std::fs::write(&pad, "I:1\nE:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\n").unwrap();

    let d = port_card();
    let mut a = App::boot(d.path());
    assert!(a.hands_over(), "a core would load");
    assert!(!note.exists(), "handed over before the cart went in");
    run(&mut a, 120);
    let text = std::fs::read_to_string(&note).expect("no note left");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines.len(), lines[0], lines[2]), (3, "port", "55"), "{text}");
    assert!(Path::new(lines[1]).ends_with("Games/PORTS/Blobby Volley 2.port"), "{text}");
    assert!(a.relaunching() && a.hands_over());
    assert_eq!(read_slot_state(d.path()).cart, None, "it would be started again at every return");
    std::fs::remove_file(&note).unwrap();
    let since = run_dir.path().join("slot-outside-since");
    assert!(std::fs::read_to_string(&since).unwrap().ends_with("\nPORTS\nBlobby Volley 2\n"));

    // Back: the CD leaves the slot for its case, then the shelf, and nothing starts again.
    let mut a = App::boot(d.path());
    assert!(matches!(a.phase(), Phase::Ejecting { .. }), "{:?}", a.phase());
    assert_eq!(a.seat(), 1.0);
    assert!(!since.exists(), "its time would be counted again");
    let played = std::fs::read_to_string(d.path().join("Config/played.txt")).unwrap();
    assert!(played.ends_with(" ports/Blobby Volley 2\n"), "{played}");
    let mut heard = Vec::new();
    let frames = (1..200).find(|_| {
        a.update(1.0 / 60.0);
        heard.extend(a.take_sfx());
        matches!(a.phase(), Phase::Shelf)
    });
    assert_eq!(heard, [Sfx::Eject], "the return's sound");
    assert!(frames.is_some_and(|n| (102..=103).contains(&n)), "the return is not 1.7 s long: {frames:?}");
    run(&mut a, 120);
    assert!(matches!(a.phase(), Phase::Shelf) && !note.exists(), "back, it started again");
    // Once: the console turned on again opens on the shelf.
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));

    // A game deleted while it was played, or a marker naming none: the shelf, and no marker left.
    let back = run_dir.path().join("slot-back");
    std::fs::write(&back, "PORTS\nGone").unwrap();
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));
    assert!(!back.exists());

    // Put in by hand, it is handed over once the case is shut again, not before.
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    let (mut clicked, mut handed, mut seated) = (None, None, None);
    for frame in 1..200 {
        // A slow frame does not make the case jump.
        let (before, dt) = (a.seat(), if frame == 5 { 0.4 } else { 1.0 / 60.0 });
        a.update(dt);
        assert!(a.seat() - before < 0.03, "a jump of {}", a.seat() - before);
        if a.take_sfx().is_some() {
            clicked = Some(a.seat());
        }
        seated = seated.or((a.seat() >= 1.0).then_some(frame));
        if a.relaunching() {
            handed = Some(frame);
            break;
        }
        assert!(!note.exists(), "handed over on the way in");
    }
    let (clicked, seated, handed) = (clicked.expect("no click"), seated.unwrap(), handed.expect("never handed over"));
    assert!((0.7..=slot_ui::CASE_CD_HOME).contains(&clicked), "clicked at {clicked}");
    assert!((100..=106).contains(&seated), "the way in took {seated} frames");
    assert!(handed > seated && note.exists());
    std::fs::remove_file(&note).unwrap();

    // Called back on its way in: it turns round where it is and nothing is handed over.
    let mut a = App::boot(d.path());
    run(&mut a, 120);
    a.apply(Action::Insert);
    run(&mut a, 60);
    let caught = a.seat();
    assert!(caught > 0.3 && caught < 0.9, "{caught}");
    a.apply(Action::Eject);
    assert!((a.seat() - caught).abs() < 1e-4, "it jumped from {caught} to {}", a.seat());
    run(&mut a, 120);
    assert!(matches!(a.phase(), Phase::Shelf) && !a.relaunching() && !note.exists());

    // Nothing in slot plays or draws it: no core, no Studio, no filter of its own.
    assert_eq!(a.selected_cart().map(|c| c.platform), Some(Platform::Port));
    for ask in [Action::GbaDown(Btn::Start), Action::SelectTap] {
        a.apply(ask);
        assert!(a.core_picker().is_none() && a.studio().is_none(), "{ask:?}");
        assert!(a.refusal_active(a.now()), "{ask:?} was not refused");
        run(&mut a, 120);
        assert!(!a.refusal_active(a.now()));
    }
    assert!(a.hidden_rows().contains(&QuickRow::ScreenThisGame));

    // A BaseOS without udevd: the game would answer no button, so it does not start.
    // The entry stays: psp.sh writes the same on 1.5.5, and leaves it when it is killed.
    std::fs::remove_file(&udevd).unwrap();
    let d = port_card();
    let mut a = App::boot(d.path());
    assert_eq!(a.launch_notice().map(|n| n.title.as_str()), Some("BaseOS is too old"));
    run(&mut a, 120);
    assert!(matches!(a.phase(), Phase::Shelf) && !note.exists());
    std::fs::write(&udevd, b"").unwrap();

    // A file short: it says so and stays out.
    let d = port_card();
    std::fs::remove_file(d.path().join("Games/PORTS/blobbyvolley2/gptokeyb")).unwrap();
    let mut a = App::boot(d.path());
    assert_eq!(a.launch_notice().map(|n| n.named.as_str()), Some("gptokeyb"));
    run(&mut a, 120);
    assert!(matches!(a.phase(), Phase::Shelf) && !note.exists());

    // The note cannot be written: the cart comes back out, no core is asked for.
    let d = port_card();
    std::fs::create_dir(&note).unwrap();
    let mut a = App::boot(d.path());
    for _ in 0..600 {
        a.update(1.0 / 60.0);
        assert!(a.hands_over() || !matches!(a.phase(), Phase::Inserting { .. }), "a core would load");
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(!a.relaunching());
    std::env::remove_var("SLOT_RUN");
}
