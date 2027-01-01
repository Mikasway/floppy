//! The studio previews each label on the mould the shelf will draw it with once applied: a real
//! scan on the mould its shape was cut for, the worn label on its own, a logo or the hand-written
//! title on the one the name picks. The bare shell under the peel follows the worn label.

mod common;

use std::path::{Path, PathBuf};

use slot::studio::LabelKind;
use slot::studio_faces::{build, Cache, PreviewJob, StudioFaces};
use slot_store::{Cart, Platform};
use slot_ui::{bare_face, cart_face, CartFace};

/// A European name: without a scan, the Super Famicom / PAL cart.
fn cart(label: Option<&Path>) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: "Game (Europe)".into(),
        rom: "Games/SNES/Game (Europe).sfc".into(),
        label: label.map(Path::to_path_buf),
        title: "GAME".into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A US Super Nintendo label's shape (600x257, 2.33).
fn us_scan(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    write_scan(&path, (600, 257), [200, 40, 40]);
    path
}

fn write_scan(path: &Path, (w, h): (u32, u32), rgb: [u8; 3]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    writer
        .write_image_data(&[rgb[0], rgb[1], rgb[2], 255].repeat((w * h) as usize))
        .unwrap();
}

/// Past the time a label's size is trusted without looking at the file again.
fn after_the_size_recheck() {
    std::thread::sleep(std::time::Duration::from_millis(5200));
}

fn job(real: Option<PathBuf>, existing: Option<PathBuf>) -> PreviewJob {
    PreviewJob {
        session: 1,
        gen: 1,
        // As the app sends it: the worn label travels in `existing`.
        cart: cart(None),
        ground: None,
        text: false,
        marker: false,
        real,
        logo: None,
        wheel: None,
        existing,
        front: None,
        look: None,
        writing: false,
    }
}

fn silhouette(face: &CartFace) -> Vec<u8> {
    face.rgba.chunks_exact(4).map(|px| px[3]).collect()
}

fn face(faces: &StudioFaces, kind: LabelKind) -> &CartFace {
    &faces.faces.iter().find(|(k, _)| *k == kind).unwrap().1
}

fn us_cart(dir: &Path) -> Vec<u8> {
    silhouette(&bare_face(&cart(Some(&us_scan(dir, "probe.png")))))
}

/// The shelf's face of the cart once it wears a US scan.
fn us_shelf(dir: &Path) -> Vec<u8> {
    silhouette(&cart_face(&cart(Some(&us_scan(dir, "probe.png")))))
}

fn name_cart() -> Vec<u8> {
    silhouette(&bare_face(&cart(None)))
}

#[test]
fn the_two_moulds_have_different_silhouettes() {
    let d = tempfile::tempdir().unwrap();
    assert!(
        us_cart(d.path()) != name_cart(),
        "the US and PAL carts look alike"
    );
}

#[test]
fn a_fetched_scan_previews_on_the_mould_it_was_cut_for() {
    let d = tempfile::tempdir().unwrap();
    let faces = build(
        job(Some(us_scan(d.path(), "real.png")), None),
        &mut Cache::default(),
    );
    assert!(
        silhouette(face(&faces, LabelKind::Real)) == us_shelf(d.path()),
        "wrong mould"
    );
}

/// The studio writes every game's fetched scan to the same Cache/art/studio/real.png: the next
/// game's scan, written within the time a size is trusted, previews on its own mould.
#[test]
fn the_next_games_scan_previews_on_its_own_mould() {
    let d = tempfile::tempdir().unwrap();
    let studio = d.path().join(slot::art::make::STUDIO_CACHE);
    std::fs::create_dir_all(&studio).unwrap();
    let real = studio.join("real.png");
    let png = |(w, h): (u32, u32)| {
        let probe = d.path().join("scan.png");
        write_scan(&probe, (w, h), [200, 40, 40]);
        std::fs::read(&probe).unwrap()
    };
    slot::art::make::write_replacing(&real, &png((600, 257))).unwrap();
    let us = build(job(Some(real.clone()), None), &mut Cache::default());
    assert!(silhouette(face(&us, LabelKind::Real)) == us_shelf(d.path()));
    slot::art::make::write_replacing(&real, &png((600, 209))).unwrap();
    let pal = build(job(Some(real.clone()), None), &mut Cache::default());
    let pal_scan = d.path().join("pal.png");
    write_scan(&pal_scan, (600, 209), [200, 40, 40]);
    let pal_shelf = silhouette(&cart_face(&cart(Some(&pal_scan))));
    assert!(
        pal_shelf != us_shelf(d.path()),
        "the two scans share a mould"
    );
    assert!(
        silhouette(face(&pal, LabelKind::Real)) == pal_shelf,
        "the PAL scan previews on the US scan's mould"
    );
}

#[test]
fn the_worn_label_previews_on_its_own_mould() {
    let d = tempfile::tempdir().unwrap();
    let faces = build(
        job(None, Some(us_scan(d.path(), "worn.png"))),
        &mut Cache::default(),
    );
    assert!(
        silhouette(face(&faces, LabelKind::Existing)) == us_shelf(d.path()),
        "wrong mould"
    );
}

#[test]
fn the_bare_shell_follows_the_worn_label() {
    let d = tempfile::tempdir().unwrap();
    let faces = build(
        job(None, Some(us_scan(d.path(), "worn.png"))),
        &mut Cache::default(),
    );
    assert!(silhouette(&faces.bare) == us_cart(d.path()), "wrong mould");
}

#[test]
fn without_a_worn_label_the_name_picks_the_bare_shell() {
    let d = tempfile::tempdir().unwrap();
    let faces = build(
        job(Some(us_scan(d.path(), "real.png")), None),
        &mut Cache::default(),
    );
    assert!(silhouette(&faces.bare) == name_cart(), "wrong mould");
}

#[test]
fn the_hand_written_title_stays_on_the_names_mould() {
    let d = tempfile::tempdir().unwrap();
    let real = us_scan(d.path(), "real.png");
    let worn = us_scan(d.path(), "worn.png");
    let faces = build(job(Some(real), Some(worn)), &mut Cache::default());
    assert!(
        silhouette(face(&faces, LabelKind::Hand)) == name_cart(),
        "wrong mould"
    );
}

/// Applying another label rewrites the worn label's file (`apply_label`); the sheet still offers
/// the label the cart came in with, as the kept copy restores it, on its own mould.
#[test]
fn the_worn_face_outlives_an_apply_over_its_file() {
    let d = tempfile::tempdir().unwrap();
    let worn = us_scan(d.path(), "worn.png");
    let mut cache = Cache::default();
    let before = build(job(None, Some(worn.clone())), &mut cache);
    let before = face(&before, LabelKind::Existing).rgba.clone();
    // A Super Famicom / PAL label applied over it.
    write_scan(&worn, (600, 209), [40, 200, 40]);
    after_the_size_recheck();
    let after = build(
        PreviewJob {
            gen: 2,
            ..job(None, Some(worn))
        },
        &mut cache,
    );
    assert!(
        face(&after, LabelKind::Existing).rgba == before,
        "the worn face changed with the file"
    );
}

/// Writing by hand removes the worn label's file; the sheet still offers it back.
#[test]
fn the_worn_face_outlives_its_file_being_removed() {
    let d = tempfile::tempdir().unwrap();
    let worn = us_scan(d.path(), "worn.png");
    let mut cache = Cache::default();
    let before = build(job(None, Some(worn.clone())), &mut cache);
    let before = face(&before, LabelKind::Existing).rgba.clone();
    std::fs::remove_file(&worn).unwrap();
    after_the_size_recheck();
    let after = build(
        PreviewJob {
            gen: 2,
            ..job(None, Some(worn))
        },
        &mut cache,
    );
    let kept = after
        .faces
        .iter()
        .find(|(k, _)| *k == LabelKind::Existing)
        .map(|(_, f)| &f.rgba);
    assert!(kept == Some(&before), "the worn face was lost");
}

/// The studio cuts each sticker out of its face with that face's own well: a logo, on the name's
/// mould, is not cut with the worn US scan's well.
mod cut_by_face {
    use super::*;
    use common::{app_booting_at, CLOCK_IS_SET};
    use slot::app::{App, StudioTex};
    use slot::art::jobs::{ArtEvent, ArtJob, ArtJobs, StudioArt};
    use slot::studio::Screen;
    use slot_gfx::{Draw, TexId};
    use slot_input::{Action, Btn};
    use slot_store::{write_slot_state, SlotState};

    struct Art(Option<StudioArt>);

    impl ArtJobs for Art {
        fn ask(&mut self, _job: ArtJob) {}

        fn take(&mut self) -> Option<ArtEvent> {
            self.0.take().map(ArtEvent::StudioArt)
        }
    }

    const WORN: TexId = TexId::from_raw(70);
    const LOGO: TexId = TexId::from_raw(71);
    const HAND: TexId = TexId::from_raw(72);

    fn press(a: &mut App, btn: Btn) {
        a.apply(Action::GbaDown(btn));
        a.apply(Action::GbaUp(btn));
    }

    /// The European cart wearing a US scan, its sheet open on a logo.
    fn on_the_logo() -> (tempfile::TempDir, App, [u32; 4], [u32; 4], (u32, u32)) {
        let d = common::tmp_root_with_carts(&["Zzz"]);
        let root = d.path();
        std::fs::create_dir_all(root.join("Games/SNES")).unwrap();
        std::fs::write(root.join("Games/SNES/Game (Europe).sfc"), vec![0u8; 0x8000]).unwrap();
        std::fs::create_dir_all(root.join("Labels/SNES")).unwrap();
        let worn = root.join("Labels/SNES/Game (Europe).png");
        write_scan(&worn, (600, 257), [200, 40, 40]);
        // Where the fetch keeps its pictures, and the worn label's copy once another is applied.
        std::fs::create_dir_all(root.join(slot::art::make::STUDIO_CACHE)).unwrap();
        // A Super Famicom / PAL label: applied, it puts the cart back on the name's mould.
        let logo = root.join("logo.png");
        write_scan(&logo, (600, 209), [40, 60, 200]);
        write_slot_state(
            root,
            &SlotState {
                clock_set: true,
                ..SlotState::default()
            },
        )
        .unwrap();
        std::fs::write(root.join("Config/wifi.conf"), b"network={}\n").unwrap();
        let (mut a, _clock) = app_booting_at(root, CLOCK_IS_SET);
        common::connect(&mut a);
        // From the Game Boy Advance shelf to the Super Nintendo one.
        let at = a.now() + 1_000;
        common::through_at(&mut a, Btn::R1, at);
        a.set_art_jobs(Box::new(Art(Some(StudioArt {
            stem: "Game (Europe)".into(),
            logo: Some(logo),
            ..StudioArt::default()
        }))));
        a.apply(Action::SelectTap);
        let cart = a.studio().expect("the studio opened").cart.clone();
        assert_eq!(cart.platform, Platform::Snes);
        let worn_well = slot::studio_view::well_of(&cart);
        let name_well = slot::studio_view::well_of(&Cart {
            label: None,
            ..cart.clone()
        });
        assert_ne!(worn_well, name_well, "the two moulds share a well");
        let (size, _) = slot_ui::label_geometry(&cart);
        a.set_studio_tex(StudioTex {
            faces: vec![
                (LabelKind::Existing, WORN),
                (LabelKind::Logo, LOGO),
                (LabelKind::Hand, HAND),
            ],
            wells: vec![
                (LabelKind::Existing, worn_well),
                (LabelKind::Logo, name_well),
                (LabelKind::Hand, name_well),
            ],
            bare: TexId::from_raw(73),
            under: None,
            w: size.0,
            h: size.1,
            hand: None,
        });
        a.set_studio_paper(TexId::from_raw(74), TexId::from_raw(75));
        a.tick_ms(a.now() + 50);
        press(&mut a, Btn::A);
        for _ in 0..4 {
            let studio = a.studio().unwrap();
            match studio.screen {
                Screen::Sheet { at } if studio.sheet.get(at) == Some(&LabelKind::Logo) => break,
                _ => press(&mut a, Btn::Down),
            }
        }
        // Every slip printed and at rest.
        for _ in 0..30 {
            a.tick_ms(a.now() + 100);
        }
        (d, a, worn_well, name_well, size)
    }

    /// The well a draw's texture coordinates cut out, in face pixels (top and height: a curled
    /// sticker's strips split it across).
    fn rows(uv: [f32; 4], (_, h): (u32, u32)) -> (u32, u32) {
        let px = |v: f32| (v * h as f32).round() as u32;
        (px(uv[1]), px(uv[3]))
    }

    fn cut(out: &[Draw], tex: TexId, size: (u32, u32)) -> Vec<(u32, u32)> {
        out.iter()
            .filter_map(|d| match *d {
                Draw::Part { tex: t, uv, .. } | Draw::Quad { tex: t, uv, .. } if t == tex => {
                    (uv != [0.0, 0.0, 1.0, 1.0]).then(|| rows(uv, size))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_slip_cuts_the_logo_with_its_own_well() {
        let (_d, a, _, name_well, size) = on_the_logo();
        let mut out = Vec::new();
        a.draw(&mut out);
        let logo = cut(&out, LOGO, size);
        assert!(!logo.is_empty(), "no logo slip");
        assert!(
            logo.iter().all(|r| *r == (name_well[1], name_well[3])),
            "the logo was cut with another mould's well: {logo:?}"
        );
    }

    #[test]
    fn the_apply_peels_and_sticks_each_label_with_its_own_well() {
        let (_d, mut a, worn_well, name_well, size) = on_the_logo();
        press(&mut a, Btn::A);
        let started = a.now();
        a.tick_ms(started + 100);
        let mut out = Vec::new();
        a.draw(&mut out);
        let worn = cut(&out, WORN, size);
        assert!(!worn.is_empty(), "no peel");
        assert!(
            worn.iter().all(|r| *r == (worn_well[1], worn_well[3])),
            "the worn label was peeled with another mould's well: {worn:?}"
        );
        a.tick_ms(started + 240 + 200 + 60);
        let mut out = Vec::new();
        a.draw(&mut out);
        let logo = cut(&out, LOGO, size);
        assert!(!logo.is_empty(), "no lift");
        assert!(
            logo.iter().all(|r| *r == (name_well[1], name_well[3])),
            "the logo was stuck with another mould's well: {logo:?}"
        );
    }

    /// Once the applied label is on disk the preview is asked again, so the bare shell under the
    /// next peel follows the new label's mould.
    #[test]
    fn the_preview_is_asked_again_once_the_label_is_written() {
        let (_d, mut a, _, _, _) = on_the_logo();
        press(&mut a, Btn::A);
        let wearing = |a: &App| a.studio().unwrap().wearing;
        assert_eq!(wearing(&a), LabelKind::Logo, "nothing applied");
        let asked = a.studio_preview().unwrap();
        // The write runs on its own thread: wait until the preview is asked again.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let next = loop {
            a.tick_ms(a.now() + 100);
            let next = a.studio_preview().unwrap();
            if next != asked || std::time::Instant::now() > deadline {
                break next;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(wearing(&a), LabelKind::Logo, "the write failed");
        assert!(
            next != asked,
            "the preview asked while the label was written is never asked again"
        );
        let faces = super::build(next, &mut super::Cache::default());
        assert!(
            super::silhouette(&faces.bare) == super::name_cart(),
            "the bare shell still has the US mould after applying a PAL logo"
        );
    }
}

/// A Game Boy cart's well moves with its outline: the worn face follows a reshaped shell.
#[test]
fn the_worn_well_follows_the_shell_outline() {
    use slot_store::{Outline, ShellChoice, ShellFinish};
    let d = tempfile::tempdir().unwrap();
    let worn = d.path().join("worn.png");
    write_scan(&worn, (223, 199), [200, 40, 40]);
    let shaped = |outline| Cart {
        platform: Platform::Gb,
        stem: "Game".into(),
        rom: "Games/GB/Game.gb".into(),
        shell: Some(ShellChoice {
            outline,
            colour: [120, 120, 120],
            finish: ShellFinish::Solid,
        }),
        ..cart(None)
    };
    let job_for = |gen, outline| PreviewJob {
        gen,
        cart: shaped(outline),
        ..job(None, Some(worn.clone()))
    };
    let rounded = slot::studio_view::well_of(&shaped(Outline::Rounded));
    assert_ne!(
        rounded,
        slot::studio_view::well_of(&shaped(Outline::Notched))
    );
    let mut cache = Cache::default();
    build(job_for(1, Outline::Notched), &mut cache);
    let faces = build(job_for(2, Outline::Rounded), &mut cache);
    let well = faces.wells.iter().find(|(k, _)| *k == LabelKind::Existing);
    let well = well.map(|(_, w)| *w);
    assert_eq!(
        well,
        Some(rounded),
        "the worn well kept the notched outline"
    );
}

/// After an apply that puts the cart on another mould, the worn face is still repainted for the
/// shell chosen next, on the mould the label came in with (its kept copy's).
#[test]
fn the_worn_face_follows_the_shell_after_an_apply_changed_the_mould() {
    use slot_store::{ShellChoice, ShellFinish};
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let label = root.join("Labels/SNES/Game (Europe).png");
    std::fs::create_dir_all(label.parent().unwrap()).unwrap();
    write_scan(&label, (600, 257), [200, 40, 40]);
    let mut cache = Cache::default();
    let before = build(job(None, Some(label.clone())), &mut cache);
    let before = face(&before, LabelKind::Existing).rgba.clone();
    // `studio_apply`: the worn label kept, then a PAL label written over it.
    let kept = root
        .join(slot::art::make::STUDIO_CACHE)
        .join("existing.png");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::copy(&label, &kept).unwrap();
    write_scan(&label, (600, 209), [40, 200, 40]);
    after_the_size_recheck();
    let mut green = cart(None);
    green.shell = Some(ShellChoice {
        outline: slot_store::Outline::Auto,
        colour: [30, 160, 60],
        finish: ShellFinish::Solid,
    });
    let after = build(
        PreviewJob {
            gen: 2,
            cart: green,
            ..job(None, Some(label))
        },
        &mut cache,
    );
    let after = face(&after, LabelKind::Existing);
    assert!(after.rgba != before, "the worn face kept the old shell");
    assert!(
        silhouette(after) == us_shelf(root),
        "the worn face left its mould"
    );
}
