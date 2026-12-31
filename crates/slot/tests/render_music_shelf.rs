//! The player's screens as they are drawn, in both languages and at each width. On its own:
//! the language is the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/wav.rs"]
mod made;
#[path = "common/music_bench.rs"]
mod bench;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use bench::{put, Bench};
use picture::{save_png, shoot};
use slot::music::deck::Heard;
use slot::music::faces;
use slot::music::stream::End;
use slot::screen::Screen;
use slot_input::Btn;
use slot_ui::i18n::Lang;
use slot_ui::music::{Notice, Page, Reels};

const LONG: &str = "03 The Very Long Title of a Song That Never Quite Fits on One Line (Live in Kyoto, 1997).wav";

/// The card read again, until its `tapes` are there.
fn reread(b: &mut Bench, root: &std::path::Path, tapes: usize) {
    b.a.queue_rescan(slot_store::scan(root).unwrap());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while b.a.music().albums().len() != tapes {
        assert!(std::time::Instant::now() < end, "{} tapes", b.a.music().albums().len());
        b.turn(1);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The tape `at` in front, wherever it was.
fn to(b: &mut Bench, at: usize) {
    let want = b.a.music().albums()[at].name.clone();
    for _ in 0..40 {
        match faces::of(&b.a).expect("the music's screen").page {
            Page::Shelf(shelf) if shelf.name == want => return,
            _ => b.press(Btn::Right),
        }
    }
    panic!("no way to {want}");
}

fn check(lang: Lang, panel: (u32, u32)) {
    let (d, mut b) = Bench::open(lang, true, panel);
    assert_ne!(b.a.shelf_key(), "music", "slot never opens on it");
    let mut out = Vec::new();
    b.a.draw_screen(if panel.0 == 1024 { Screen::Bottom } else { Screen::Top }, &mut out);
    let games = shoot(&mut b.r, &out, b.size);
    save_png(&games, b.size, &format!("0-jeux-{}", b.what));
    b.open_music();
    b.shot("4-vide");
    let mut reading = faces::of(&b.a).unwrap();
    let folder = "Studio Ensemble/Night Drive".to_string();
    reading.page = Page::Notice(Notice::Reading { folder, found: 128, reels: Reels::default() });
    (reading.ok, reading.back) = (None, false);
    b.shot_of("5-recherche", &reading);

    let root = d.path();
    put(root, "Seule/01 One.wav", 5);
    b.press(Btn::A);
    b.read(false);
    b.shot("7-une-cassette");
    put(root, "Zephyr/01 Breeze.wav", 5);
    reread(&mut b, root, 2);
    b.shot("7-deux-cassettes");
    for i in 1..=9 {
        let name = ["Opening", "Neon Avenue", "", "Rainy Window", "Été à Reykjavík", "Ночной поезд", "Slow Lane", "Harbor Lights", "Last Exit"][i - 1];
        let file = if i == 3 { LONG.to_string() } else { format!("{i:02} {name}.wav") };
        put(root, &format!("Studio Ensemble/Night Drive/{file}"), 40 + 23 * i);
    }
    put(root, "Broken Tapes/01 Tape Hiss from the Attic, Side A (Unmastered).mp3", 0);
    put(root, "The Extremely Long Name of a Compilation Album Nobody Could Ever Remember/01 One.wav", 5);
    put(root, "loose.wav", 5);
    reread(&mut b, root, 6);
    let at = b.a.music().albums().iter().position(|x| x.name == "Night Drive").expect("the album");
    to(&mut b, at);
    b.shot("1-etagere");
    b.press(Btn::A);
    b.read(true);
    b.press(Btn::A);
    let turn = b.a.music_order().expect("it plays").turn;
    b.press(Btn::B);
    b.a.music_heard(Heard { turn, ms: 31_000, end: None, levels: [6; 18] });
    b.shot("2-liste");
    b.press(Btn::Down);
    b.press(Btn::Down);
    b.shot("6-titre-long");
    b.turn(150);
    b.shot("6-titre-long-defile");
    (0..2).for_each(|_| b.press(Btn::Down));
    b.shot("2-liste-au-milieu");
    (0..4).for_each(|_| b.press(Btn::Down));
    b.shot("2-liste-a-la-fin");
    b.press(Btn::B);
    b.shot("1-etagere-lecture");
    // On its way from one tape to the next.
    common::through(&mut b.a, Btn::Right);
    b.turn(3);
    b.shot("1-etagere-glisse");
    b.turn(60);
    let long = b.a.music().albums().iter().position(|x| x.name.starts_with("The Extremely")).expect("the album");
    to(&mut b, long);
    b.shot("1-etagere-nom-long");
    let bad = b.a.music().albums().iter().position(|x| x.name == "Broken Tapes").expect("the album");
    to(&mut b, bad);
    b.press(Btn::A);
    b.press(Btn::A);
    let turn = b.a.music_order().expect("it tries").turn;
    b.a.music_heard(Heard { turn, ms: 0, end: Some(End::Bad), ..Heard::default() });
    b.shot("3-illisible");
    b.press(Btn::B);
    b.press(Btn::Start);
    b.press(Btn::Start);
    b.press(Btn::B);
    for i in 1..=15 {
        put(root, &format!("Atelier/Volume {i:02}/01 One.wav"), 5);
    }
    reread(&mut b, root, 21);
    b.shot("8-vingt-cassettes");
    // Past the first one: the last ones come round.
    let at = b.a.music().albums().iter().position(|x| x.name == "Volume 01").expect("the album");
    let here = b.a.music().albums().iter().position(|x| x.name == "Broken Tapes").expect("the album");
    (at..here).for_each(|_| b.press(Btn::Left));
    b.shot("8-vingt-cassettes-au-bout");
    common::through(&mut b.a, Btn::Left);
    b.turn(3);
    b.shot("8-vingt-cassettes-glisse");
}

#[test]
fn the_players_screens_are_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            check(lang, panel);
        }
    }
}
