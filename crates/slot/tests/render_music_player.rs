//! The player itself as it is drawn, playing and paused, in both languages and at each width. On
//! its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/music_bench.rs"]
mod bench;
#[path = "common/wav.rs"]
mod made;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::time::{Duration, Instant};

use bench::{put, Bench};
use slot::music::deck::Heard;
use slot::music::levels::Bars;
use slot_input::Btn;
use slot_ui::i18n::Lang;

const TRACKS: [(&str, usize); 4] = [
    ("01 Vase et lumière", 222),
    ("02 La dernière lampe allumée au bout du quai avant le jour gris", 392),
    ("03 Verre dépoli", 207),
    ("04 Ночной поезд", 4_210),
];
const LEVELS: Bars = [3, 8, 4, 3, 2, 2, 4, 5, 3, 7, 3, 4, 2, 2, 1, 2, 3, 3];

impl Bench {
    /// `ms` into the track that plays, its length known.
    fn hear(&mut self, ms: u64) {
        let turn = self.a.music_order().expect("it plays").turn;
        self.a.music_heard(Heard { turn, ms, end: None, levels: LEVELS });
        let end = Instant::now() + Duration::from_secs(20);
        while self.a.music().track_length().is_none() {
            self.a.update(0.0);
            assert!(Instant::now() < end, "{}: no length", self.what);
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn check(lang: Lang, panel: (u32, u32)) {
    let (d, mut b) = Bench::open(lang, true, panel);
    for (name, seconds) in TRACKS {
        put(d.path(), &format!("Atelier Goémon/Marées basses/{name}.wav"), seconds);
    }
    put(d.path(), "Seule.wav", 65);
    b.open_music();
    let at = b.a.music().albums().iter().position(|x| x.name == "Marées basses").expect("the album");
    (0..at).for_each(|_| b.press(Btn::Right));
    b.press(Btn::A);
    common::through(&mut b.a, Btn::A);
    for i in 1..=3 {
        b.shot(&format!("3-insertion-{i}"));
        b.turn(12);
    }
    b.turn(60);
    b.hear(88_000);
    b.shot("1-lecture");
    b.press(Btn::A);
    b.shot("2-pause");
    b.press(Btn::A);
    b.press(Btn::X);
    b.press(Btn::Y);
    b.press(Btn::R1);
    b.press(Btn::X);
    // Wherever the drawn order led.
    while b.a.music().track().unwrap().0.title != "La dernière lampe allumée au bout du quai avant le jour gris" {
        b.press(Btn::R1);
    }
    b.press(Btn::X);
    b.turn(200);
    b.hear(391_000);
    b.shot("4-titre-long");
    b.press(Btn::X);
    b.press(Btn::R1);
    b.press(Btn::R1);
    b.press(Btn::Y);
    (0..30).for_each(|_| b.press(Btn::Down));
    b.hear(3_723_000);
    b.shot("5-heure-muet");
    b.press(Btn::B);
    b.shot("6-liste-et-lecteur");
    b.a.apply(slot_input::Action::QuickMenu);
    b.press(Btn::Up);
    assert_eq!(b.a.quick_menu(), Some(slot_ui::QuickRow::TurnOffMusic));
    let mut menu = Vec::new();
    b.a.draw_screen(slot::screen::Screen::Top, &mut menu);
    let px = picture::shoot(&mut b.r, &menu, b.size);
    picture::save_png(&px, b.size, &format!("9-menu-{}", b.what));
    b.press(Btn::B);
    b.press(Btn::Start);
    common::through(&mut b.a, Btn::Start);
    for i in 1..=3 {
        b.shot(&format!("7-ejection-{i}"));
        b.turn(12);
    }
    b.turn(60);
    b.shot("8-liste-eteinte");
}

#[test]
fn the_player_is_drawn() {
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
