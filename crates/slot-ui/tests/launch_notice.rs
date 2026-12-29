//! The notice of a game that cannot start. Language and pixel mode are the process's: every
//! test here takes the lock and sets both.

use std::sync::{Mutex, MutexGuard};

use slot_gfx::{Canvas, Draw, TexId};
use slot_store::Blocker;
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    launch_notice_box, launch_notice_face, launch_notice_ink_width, launch_notice_lines,
    launch_notice_rect, CartFace, Hud, LaunchNotice, ALARM_BAND_H, NOTICE_HOLD_MS, NOTICE_W,
};

static MODE: Mutex<()> = Mutex::new(());

fn mode(lang: Lang, pixel: bool) -> MutexGuard<'static, ()> {
    let guard = MODE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("SLOT_LANG");
    set_lang(lang);
    set_pixel(pixel);
    guard
}

const WIDE: Canvas = Canvas { w: 720.0, h: 480.0 };

fn cue(file: &str) -> Blocker {
    Blocker::CueFile {
        cue: "Game.cue".into(),
        file: file.into(),
        track: Some(2),
        folder: "Games/PS1/".into(),
    }
}

fn bios(any_of: &'static [&'static str], folder: &str) -> Blocker {
    Blocker::Bios {
        any_of,
        folder: folder.into(),
    }
}

fn unreadable() -> Blocker {
    Blocker::Unreadable {
        file: "Lumines.chd".into(),
        folder: "Games/PSP/".into(),
    }
}

/// The worst the card can hand over: every kind, and names longer than the band.
fn samples() -> Vec<Vec<Blocker>> {
    let long = "Final Fantasy VII - International Edition (France) (Disc 1) (Rev 1) (Track 02).bin";
    vec![
        vec![bios(&["neogeo.zip", "aes.zip"], "BIOS/")],
        vec![bios(&["neogeo.zip"], "BIOS/fbneo/")],
        vec![bios(&["disksys.rom"], "BIOS/")],
        vec![cue("Rayman (Track 2).bin")],
        vec![cue(long)],
        (1..=57).map(|n| cue(&format!("Rayman (Track {n}).bin"))).collect(),
        vec![Blocker::M3uDisc {
            m3u: "Saga.m3u".into(),
            disc: "Saga Frontier 2 (Europe) (Disc 2).chd".into(),
            folder: "Games/PS1/a folder with a long name/and another inside it/".into(),
        }],
        vec![unreadable()],
        vec![Blocker::Unreadable {
            file: "a name without any extension that goes on and on and on and on and on".into(),
            folder: "Games/PS1/".into(),
        }],
    ]
}

fn ink_columns(face: &CartFace, rows: std::ops::Range<u32>) -> Option<(u32, u32)> {
    let lit = |x: u32| {
        rows.clone()
            .any(|y| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0x80)
    };
    let cols: Vec<u32> = (0..face.w).filter(|x| lit(*x)).collect();
    Some((*cols.first()?, *cols.last()?))
}

#[test]
fn each_kind_says_what_is_missing_and_where_it_goes() {
    let _mode = mode(Lang::En, false);
    assert_eq!(LaunchNotice::of(&[]), None);
    let said = |b: &[Blocker]| {
        let n = LaunchNotice::of(b).unwrap();
        (n.title, n.named, n.advice)
    };
    let own = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        said(&[bios(&["neogeo.zip", "aes.zip"], "BIOS/")]),
        own("A file is missing", "neogeo.zip or aes.zip", "Put it in BIOS/")
    );
    assert_eq!(
        said(&[bios(&["neogeo.zip"], "BIOS/fbneo/")]),
        own("A file is missing", "neogeo.zip", "Put it in BIOS/fbneo/")
    );
    assert_eq!(
        said(&[cue("Rayman (Track 2).bin")]),
        own("A file is missing", "Rayman (Track 2).bin", "Put it in Games/PS1/")
    );
    assert_eq!(
        said(&[cue("Rayman (Track 2).bin"), cue("Rayman (Track 3).bin"), unreadable()]),
        own("2 files are missing", "Rayman (Track 2).bin", "Put them in Games/PS1/")
    );
    assert_eq!(
        said(&[Blocker::M3uDisc {
            m3u: "Saga.m3u".into(),
            disc: "Saga (Disc 2).chd".into(),
            folder: "Games/PS1/".into(),
        }]),
        own("A file is missing", "Saga (Disc 2).chd", "Put it in Games/PS1/")
    );
    assert_eq!(
        said(&[unreadable(), cue("Rayman (Track 2).bin")]),
        own("This file can't be read", "Lumines.chd", "Copy it to the card again")
    );
}

#[test]
fn the_notice_is_drawn_in_french_too() {
    let _mode = mode(Lang::Fr, false);
    let lines = |b: &[Blocker]| launch_notice_lines(&LaunchNotice::of(b).unwrap());
    assert_eq!(
        lines(&[bios(&["neogeo.zip", "aes.zip"], "BIOS/")]),
        ["IL MANQUE UN FICHIER", "NEOGEO.ZIP OU AES.ZIP", "À METTRE DANS BIOS/"]
    );
    assert_eq!(
        lines(&[cue("Rayman (Track 2).bin"), cue("Rayman (Track 3).bin")]),
        ["IL MANQUE 2 FICHIERS", "RAYMAN (TRACK 2).BIN", "À METTRE DANS GAMES/PS1/"]
    );
    assert_eq!(
        lines(&[unreadable()]),
        ["FICHIER ILLISIBLE", "LUMINES.CHD", "COPIEZ-LE À NOUVEAU SUR LA CARTE"]
    );
}

#[test]
fn every_line_stays_inside_the_band_in_both_styles_and_both_languages() {
    for (lang, pixel) in [
        (Lang::Fr, false),
        (Lang::Fr, true),
        (Lang::En, false),
        (Lang::En, true),
    ] {
        let _mode = mode(lang, pixel);
        let found = samples().into_iter().map(|b| LaunchNotice::of(&b).unwrap());
        let patch = "Une traduction au nom bien trop long pour tenir sur la ligne v1.02b (Rev A).bps";
        for notice in found.chain([
            LaunchNotice::old_baseos("Blobby Volley 2"),
            LaunchNotice::patch_other_version(patch),
            LaunchNotice::patch_damaged(patch),
            LaunchNotice::patch_too_big(patch),
            LaunchNotice::patch_too_heavy(patch),
            LaunchNotice::patch_card_full(patch),
            LaunchNotice::patch_card_locked(patch),
            LaunchNotice::card_full(patch),
            LaunchNotice::card_locked(patch),
        ]) {
            let what = format!("{lang:?} pixel {pixel} {:?}", launch_notice_lines(&notice));
            let width = launch_notice_ink_width(&notice);
            assert!(width <= NOTICE_W as f32 - 16.0, "{width} px: {what}");
            let face = launch_notice_face(&notice);
            assert_eq!((face.w, face.h), launch_notice_box(), "{what}");
            // The three lines each have ink, and none touches the face's edge.
            for rows in [1..45, 45..75, 75..105] {
                let (first, last) = ink_columns(&face, rows.clone())
                    .unwrap_or_else(|| panic!("rows {rows:?} are blank: {what}"));
                assert!(first >= 4 && last < face.w - 4, "{first}..{last}: {what}");
                // Centred: as much room on the left as on the right, to a pixel or two.
                let (left, right) = (first, face.w - 1 - last);
                assert!(left.abs_diff(right) <= 3, "{left} against {right}: {what}");
            }
        }
    }
}

#[test]
fn a_game_the_card_cannot_save_says_what_to_do() {
    let _mode = mode(Lang::Fr, false);
    assert_eq!(
        launch_notice_lines(&LaunchNotice::card_full("Lumines")),
        ["SAUVEGARDE IMPOSSIBLE", "LUMINES", "LIBÉREZ DE LA PLACE OU RECOMMENCEZ"]
    );
    assert_eq!(
        launch_notice_lines(&LaunchNotice::card_locked("Lumines")),
        ["SAUVEGARDE IMPOSSIBLE", "LUMINES", "CARTE BLOQUÉE. RECOMMENCEZ POUR JOUER"]
    );
}

#[test]
fn a_long_name_is_cut_before_its_extension_and_the_words_stay_whole() {
    for pixel in [false, true] {
        let _mode = mode(Lang::Fr, pixel);
        let long = "Final Fantasy VII - International Edition (France) (Disc 1) (Rev 1) (Track 02).bin";
        let [title, named, advice] = launch_notice_lines(&LaunchNotice::of(&[cue(long)]).unwrap());
        assert_eq!(title, "IL MANQUE UN FICHIER");
        assert!(named.starts_with("FINAL FANTASY VII"), "{named}");
        // The end of the name says which disc and which track: it is what stays.
        assert!(named.ends_with("...(TRACK 02).BIN"), "{named}");
        assert_eq!(advice, "À METTRE DANS GAMES/PS1/");
        let short = launch_notice_lines(&LaunchNotice::of(&[cue("Rayman (Track 2).bin")]).unwrap());
        assert_eq!(short[1], "RAYMAN (TRACK 2).BIN");
    }
}

#[test]
fn the_hud_shows_it_in_the_middle_of_both_screens_then_lets_go() {
    let _mode = mode(Lang::Fr, false);
    let tex = TexId::from_raw(7);
    for canvas in [Canvas::FRAMED, WIDE] {
        let mut hud = Hud::new();
        let mut out = Vec::new();
        hud.notify(1_000);
        hud.draw(canvas, 1_100, &mut out);
        assert!(out.is_empty(), "drawn without its face");
        hud.set_notice_face(tex);
        assert!(hud.notice_visible(1_100));
        hud.draw(canvas, 1_100, &mut out);
        let (x, y, w, h) = launch_notice_rect(canvas);
        let band_top = (canvas.h - ALARM_BAND_H) / 2.0;
        assert_eq!(
            out,
            vec![
                Draw::Rect {
                    x: 0.0,
                    y: band_top,
                    w: canvas.w,
                    h: ALARM_BAND_H,
                    colour: [0.0, 0.0, 0.0, 0.86],
                },
                Draw::Tex { x, y, w, h, tex, alpha: 1.0 },
            ]
        );
        assert_eq!(x + w / 2.0, canvas.w / 2.0, "off centre");
        // The ink, not the face, is what sits in the middle of the band: as far from its top
        // as from its bottom, in both styles.
        for pixel in [false, true] {
            set_pixel(pixel);
            let face = launch_notice_face(&LaunchNotice::of(&[cue("Rayman (Track 2).bin")]).unwrap());
            let lit = |row: u32| (0..face.w).any(|x| face.rgba[((row * face.w + x) * 4 + 3) as usize] > 0x80);
            let rows: Vec<u32> = (0..face.h).filter(|row| lit(*row)).collect();
            let above = y + rows[0] as f32 - band_top;
            let below = band_top + ALARM_BAND_H - (y + *rows.last().unwrap() as f32 + 1.0);
            assert!((above - below).abs() <= 1.0, "pixel {pixel}: {above} above, {below} below");
        }
        set_pixel(false);
        assert!(x >= 0.0 && x + w <= canvas.w);
        assert!(y >= band_top && y + h <= band_top + ALARM_BAND_H, "out of its band");

        out.clear();
        assert!(!hud.notice_visible(1_000 + NOTICE_HOLD_MS));
        hud.draw(canvas, 1_000 + NOTICE_HOLD_MS, &mut out);
        assert!(out.is_empty(), "still there after its time");

        hud.notify(20_000);
        hud.hush_notice();
        hud.draw(canvas, 20_100, &mut out);
        assert!(out.is_empty(), "still there once hushed");
    }
}

#[test]
fn a_name_of_any_length_is_drawn_at_once() {
    for pixel in [false, true] {
        let _mode = mode(Lang::Fr, pixel);
        let began = std::time::Instant::now();
        for huge in ["a ".repeat(100_000) + ".bin", "x.".to_string() + &"y".repeat(200_000), "\u{2003}".repeat(50_000)] {
            let notice = LaunchNotice::of(&[cue(&huge)]).unwrap();
            let width = launch_notice_ink_width(&notice);
            assert!(width <= NOTICE_W as f32 - 16.0, "{width} px");
            assert_eq!((launch_notice_face(&notice).w, launch_notice_face(&notice).h), launch_notice_box());
        }
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
    }
}
