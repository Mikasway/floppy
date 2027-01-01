//! Every footer legend and message of these screens is measured by its ink, in the faces the
//! console draws: nothing off the screen, nothing over another text, nothing on the slot.
//! At 640 and 720 wide, in French and English, in both styles. The language and the style are
//! the process's, so these have a file of their own and take turns.

mod common;

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};

use common::{app_booting_at, connect, tmp_root_with_carts, write_hack_header, CLOCK_IS_SET};
use slot::app::{App, LinkRow, NetLegends};
use slot::collection_shelves::TickListFaces;
use slot::check_games::Page;
use slot::check_games_faces::CheckSync;
use slot::fetch_art::choice_xs;
use slot::fetch_faces::example_faces;
use slot::invite_card::{line_one_face, NO_NAME};
use slot::kid_prompt::kid_prompt_faces;
use slot::booklet::BookletSync;
use slot::notes_faces::NotesSync;
use slot::link_screen::{LinkSprites, Sprite};
use slot::romm::{RommEvent, RommJob, RommJobs};
use slot::studio::{Row, Screen};
use slot::prompt_faces::prompt_faces;
use slot::studio_faces::legends;
use slot::update::{Kind, Release, UpdateEvent, UpdateJob, UpdateJobs};
use slot_input::{Action, Btn};
use slot_store::{
    write_slot_state, Appearance, Blocker, CardCheck, CardReport, Core, Fault, Language, Moment, Platform, Recent,
    Problem, SlotState, StateRing,
};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{
    fetch_choice_legends, footer_ink, keyboard_faces, link_art, link_button_legends,
    menu_detail_face, menu_face, prompt_legends, quick_legend_faces, studio_legend, text, CartFace,
    Draw, QuickMenuFaces, QuickRow, QuickValue, TexId, UndoFace, HINT_EDGE, MOUTH_H, MOUTH_W,
};
use tempfile::TempDir;

/// Half the width of the link port's frame, wherever the strip shows it.
const PORT_HALF: f32 = 47.0;

fn turn() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

thread_local! {
    /// The theme the next console boots in.
    static THEME: Cell<Appearance> = const { Cell::new(Appearance::Dark) };
}

#[derive(Clone, Copy, Debug)]
struct Look {
    w: u32,
    lang: Lang,
}

/// Runs `check` in every look, and fails with all it found wrong.
fn in_every_look(check: impl Fn(Look) -> Vec<String>) {
    let _turn = turn();
    std::env::remove_var("SLOT_LANG");
    let mut wrong = Vec::new();
    for w in [640, 720] {
        for lang in [Lang::Fr, Lang::En] {
            let look = Look { w, lang };
            set_lang(lang);
            wrong.extend(check(look).into_iter().map(|e| format!("{look:?}: {e}")));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn booted(look: Look) -> (TempDir, App) {
    booted_with(look, &["Zzz"])
}

fn booted_with(look: Look, stems: &[&str]) -> (TempDir, App) {
    let d = tmp_root_with_carts(stems);
    write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE");
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            // The rows of the date and of the time show.
            network_time: false,
            language: match look.lang {
                Lang::Fr => Language::French,
                Lang::En => Language::English,
            },
            language_picked: true,
            appearance: THEME.with(Cell::get),
            ..SlotState::default()
        },
    )
    .unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((look.w, 480));
    assert_eq!(slot_ui::i18n::lang(), look.lang);
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, path: &[QuickRow]) {
    a.apply(Action::QuickMenu);
    for (depth, step) in path.iter().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
            wait(a, 100);
        }
        for _ in 0..QuickRow::ALL.len() {
            if a.quick_menu() == Some(*step) {
                break;
            }
            press(a, Btn::Down);
        }
        assert_eq!(a.quick_menu(), Some(*step), "the bar never reached it");
    }
}

fn wait(a: &mut App, ms: u64) {
    let end = a.now() + ms;
    while a.now() < end {
        a.tick_ms(a.now() + 25);
    }
}

/// The real faces handed to the app, to measure what it draws with them.
#[derive(Default)]
struct Faces(Vec<(String, UndoFace)>);

const FIRST: usize = 50_000;

impl Faces {
    fn up(&mut self, name: impl Into<String>, face: UndoFace) -> TexId {
        self.0.push((name.into(), face));
        TexId::from_raw(FIRST + self.0.len() - 1)
    }

    fn all(&mut self, name: &str, faces: Vec<UndoFace>) -> Vec<(TexId, u32, u32)> {
        faces
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let (w, h) = (f.w, f.h);
                (self.up(format!("{name} {i}"), f), w, h)
            })
            .collect()
    }

    fn drawn(&self, a: &App) -> Vec<Ink> {
        let mut out = Vec::new();
        a.draw(&mut out);
        out.iter()
            .filter_map(|d| {
                // A part from the face's left edge counts whole: a cut word then goes too far.
                let (x, y, w, h, tex) = match *d {
                    Draw::Tex { x, y, w, h, tex, .. } => (x, y, w, h, tex),
                    Draw::Part { x, y, w, h, tex, uv: [0.0, 0.0, share, 1.0], .. } => {
                        (x, y, w / share, h, tex)
                    }
                    _ => return None,
                };
                let at = (0..self.0.len()).find(|i| TexId::from_raw(FIRST + i) == tex)?;
                let (name, face) = &self.0[at];
                let [l, t, r, b] = ink(face)?;
                let (kx, ky) = (w / face.w as f32, h / face.h as f32);
                Some(Ink {
                    name: name.clone(),
                    left: x + l as f32 * kx,
                    top: y + t as f32 * ky,
                    right: x + r as f32 * kx,
                    bottom: y + b as f32 * ky,
                    scale: kx.max(ky),
                })
            })
            .collect()
    }
}

/// Left, top, right and bottom of what a face shows, the last two past the end.
fn ink(f: &UndoFace) -> Option<[u32; 4]> {
    let lit = |x: u32, y: u32| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0;
    let cols: Vec<u32> = (0..f.w).filter(|x| (0..f.h).any(|y| lit(*x, y))).collect();
    let rows: Vec<u32> = (0..f.h).filter(|y| (0..f.w).any(|x| lit(x, *y))).collect();
    Some([
        *cols.first()?,
        *rows.first()?,
        cols.last()? + 1,
        rows.last()? + 1,
    ])
}

#[derive(Clone, Debug)]
struct Ink {
    name: String,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    scale: f32,
}

/// What is off the screen, over another text, or in the middle `bar` of the bottom strip.
fn overflows(inks: &[Ink], look: Look, bar: Option<f32>) -> Vec<String> {
    let (w, h) = (look.w as f32, 480.0);
    let mut wrong = Vec::new();
    if inks.is_empty() {
        wrong.push("nothing was drawn to measure".into());
    }
    for (i, a) in inks.iter().enumerate() {
        if a.left < 0.0 || a.top < 0.0 || a.right > w || a.bottom > h {
            wrong.push(format!("off the screen: {a:?}"));
        }
        for b in &inks[i + 1..] {
            let across = a.right.min(b.right) - a.left.max(b.left);
            let down = a.bottom.min(b.bottom) - a.top.max(b.top);
            if across > 0.0 && down > 0.0 {
                wrong.push(format!("{} over {} by {across} px", a.name, b.name));
            }
        }
        if let Some(half) = bar {
            let on = a.right.min(w / 2.0 + half) - a.left.max(w / 2.0 - half);
            if a.bottom > h - MOUTH_H && on > 0.0 {
                wrong.push(format!("{} on the slot by {on} px", a.name));
            }
        }
    }
    wrong
}

/// The pointer of the menus' rows, and the one of the lists in smaller letters.
const POINTER: usize = 2;
const NAME_POINTER: usize = 8;

fn menu_faces(a: &mut App, faces: &mut Faces) {
    let id = TexId::from_raw;
    let mut legend = |light: bool| {
        let set = faces.all("menu legend", quick_legend_faces(footer_ink(light)).into());
        std::array::from_fn(|i| (set[i].0, set[i].1))
    };
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: vec![[(id(1), 200, 40); 2]; QuickRow::ALL.len()],
        label_cuts: Vec::new(),
        pointer: (id(POINTER), 32, 48),
        values: vec![[(id(3), 60, 40); 2]; QuickValue::ALL.len()],
        legend: legend(false),
        legend_light: legend(true),
        descriptions: [(id(4), 300, 44); 2],
        language_heading: (id(7), 200, 40),
        name_pointer: (id(NAME_POINTER), 32, 48),
    });
}

#[test]
fn the_kid_mode_question_stays_on_the_screen() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        let mut faces = Faces::default();
        a.set_kid_faces(faces.all("kid", kid_prompt_faces()));
        open_at(&mut a, &[QuickRow::General, QuickRow::KidMode]);
        press(&mut a, Btn::Right);
        assert!(a.kid_prompt().is_some());
        let inks = faces.drawn(&a);
        assert_eq!(inks.len(), 6, "{look:?}");
        overflows(&inks, look, Some(MOUTH_W / 2.0))
    });
}

#[test]
fn a_keyboard_has_the_footer_to_itself() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        let mut measured = 0;
        for path in [
            &[QuickRow::Search][..],
            &[QuickRow::System, QuickRow::Nickname],
            &[QuickRow::Network, QuickRow::Romm, QuickRow::RommServer],
            &[QuickRow::Network, QuickRow::Ra, QuickRow::RaSignIn],
            &[QuickRow::Network, QuickRow::Sync, QuickRow::SyncJoin],
        ] {
            let row = path[path.len() - 1];
            for help in [false, true] {
                let (_d, mut a) = booted(look);
                connect(&mut a);
                // RomM is a feature of its own.
                if path.iter().any(|r| a.hidden_rows().contains(r)) {
                    continue;
                }
                let mut faces = Faces::default();
                menu_faces(&mut a, &mut faces);
                open_at(&mut a, path);
                press(&mut a, Btn::A);
                if help {
                    a.apply(Action::QuickMenu);
                }
                let kb = a
                    .keyboard()
                    .unwrap_or_else(|| panic!("{row:?}: no keyboard"));
                assert_eq!(kb.help(), help, "{row:?}");
                measured += 1;
                let mut n = 0;
                let tex = keyboard_faces(kb, a.canvas(), a.light()).upload(|f| {
                    n += 1;
                    let face = UndoFace {
                        rgba: f.rgba.clone(),
                        w: f.w,
                        h: f.h,
                    };
                    faces.up(format!("keyboard {n}"), face)
                });
                a.set_keyboard_tex(Some(tex));
                a.set_slot_faces(TexId::from_raw(SLOT_BACK), TexId::from_raw(SLOT_FRONT));
                wait(&mut a, 800);
                let mut foot = faces.drawn(&a);
                for i in foot
                    .iter()
                    .filter(|i| i.left < 0.0 || i.right > look.w as f32)
                {
                    wrong.push(format!("{row:?}, help {help}: off the screen: {i:?}"));
                }
                foot.retain(|i| i.top >= 480.0 - MOUTH_H);
                for i in &foot {
                    let edge = i.left.min(look.w as f32 - i.right);
                    let air = (look.w as f32 / 2.0 - i.right).max(i.left - look.w as f32 / 2.0) - MOUTH_W / 2.0;
                    if edge < EDGE || air < AIR {
                        wrong.push(format!("{row:?}: {edge} px from the edge, {air} px from the slot"));
                    }
                }
                if !slot_is_drawn(&a) {
                    wrong.push(format!("{row:?}, help {help}: no slot on the bar"));
                }
                let found = overflows(&foot, look, Some(MOUTH_W / 2.0));
                wrong.extend(
                    found
                        .into_iter()
                        .map(|e| format!("{row:?}, help {help}: {e}")),
                );
                // The help has the way out alone.
                let menu = foot.iter().filter(|i| i.name.starts_with("menu legend")).count();
                if (menu, foot.len()) != if help { (1, 1) } else { (0, 2) } {
                    wrong.push(format!("{row:?}, help {help}: {menu} of the menu's legends, {} in all", foot.len()));
                }
            }
        }
        let rows = 4 + usize::from(cfg!(feature = "romm"));
        assert_eq!(measured, 2 * rows, "a keyboard was not measured");
        wrong
    });
}

#[test]
fn the_colour_code_names_two_buttons_clear_of_the_slot() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        let mut faces = Faces::default();
        for (legend, glyph, word) in legends() {
            for (left, light) in [(true, false), (false, false), (true, true), (false, true)] {
                let face = studio_legend(glyph, word, footer_ink(light), left);
                let w = face.w;
                let tex = faces.up(word, face);
                a.set_studio_legend((legend, left, light), (tex, w));
            }
        }
        a.apply(Action::SelectTap);
        wait(&mut a, 1_000);
        while a.studio().and_then(|s| s.row()) != Some(Row::Color) {
            press(&mut a, Btn::Down);
        }
        for btn in [Btn::A, Btn::Right, Btn::Right, Btn::A, Btn::Y] {
            press(&mut a, btn);
        }
        assert!(matches!(
            a.studio().map(|s| s.screen),
            Some(Screen::Hex { .. })
        ));
        let inks = faces.drawn(&a);
        let mut wrong = overflows(&inks, look, Some(MOUTH_W / 2.0));
        let names: Vec<&str> = inks.iter().map(|i| i.name.as_str()).collect();
        if names != ["Back", slot_ui::reset_word()] {
            wrong.push(format!("the footer names {names:?}"));
        }
        wrong
    });
}

#[test]
fn the_choice_of_art_leaves_the_slot_alone() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        connect(&mut a);
        a.set_art_jobs(slot::art::jobs::no_art_jobs());
        a.open_fetch_art();
        let mut faces = Faces::default();
        let mut legends = |light: bool| {
            let set = faces.all("legend", fetch_choice_legends(footer_ink(light)).into());
            let [cancel, pick, start] = std::array::from_fn(|i| (set[i].0, set[i].1));
            let none = (TexId::from_raw(1), 1);
            [cancel, pick, none, none, none, start]
        };
        a.set_fetch_legends([legends(false), legends(true)]);
        let lines: Vec<UndoFace> = a
            .fetch_art_lines()
            .iter()
            .enumerate()
            .map(|(i, line)| match i {
                0 => menu_face(line),
                _ => menu_detail_face(line),
            })
            .collect();
        a.set_fetch_text(faces.all("text", lines));
        // The names and the pad are there before the two carts are.
        let waiting = faces.drawn(&a);
        assert_eq!(waiting.len(), 7, "{look:?}: {waiting:?}");
        let examples = example_faces().map(|f| (TexId::from_raw(2), f.w, f.h));
        a.set_fetch_example_tex(examples);
        let inks = faces.drawn(&a);
        let mut wrong = overflows(&inks, look, Some(MOUTH_W / 2.0));
        // The pad stands in the gap between the two carts, clear of both.
        let [_, right] = choice_xs(look.w as f32);
        let left_end = look.w as f32 - right;
        let pick = inks.iter().find(|i| i.name == "legend 1");
        let Some(pick) = pick else {
            wrong.push("nothing shows how to pick".into());
            return wrong;
        };
        let off = (pick.left + pick.right - look.w as f32) / 2.0;
        if off.abs() > 1.0 {
            wrong.push(format!("the pad is {off} px off the middle"));
        }
        if pick.bottom > 480.0 - MOUTH_H {
            wrong.push(format!("the pad is in the strip: {pick:?}, {left_end}"));
        }
        wrong
    });
}

fn seated(look: Look) -> (TempDir, App) {
    let (d, mut a) = booted(look);
    while a.browsed_rom().and_then(|r| r.file_stem()) != Some("Emerald".as_ref()) {
        a.apply(Action::ShelfRight);
        wait(&mut a, 600);
    }
    a.apply(Action::Insert);
    a.set_core(Core::Gpsp);
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    (d, a)
}

fn link_inks(look: Look, open: impl Fn(&mut App)) -> Vec<Ink> {
    let (_d, mut a) = seated(look);
    let mut faces = Faces::default();
    let set = faces.all("link", link_button_legends(footer_ink(false)));
    a.set_link_legend_faces(set.into_iter().map(|(tex, w, _)| (tex, w)).collect());
    open(&mut a);
    a.apply(Action::GameMenu);
    faces.drawn(&a)
}

#[test]
fn the_linked_screen_leaves_the_port_alone() {
    in_every_look(|look| {
        let inks = link_inks(look, |a| a.begin_link(1));
        assert_eq!(inks.len(), 2, "{look:?}: {inks:?}");
        overflows(&inks, look, Some(PORT_HALF))
    });
}

#[test]
fn every_link_legend_keeps_the_same_margin() {
    in_every_look(|look| {
        let margin = |inks: &[Ink]| {
            let end = inks.iter().map(|i| i.right).fold(0.0, f32::max);
            look.w as f32 - end
        };
        let pick = link_inks(look, |_| {});
        assert_eq!(pick.len(), 2, "{look:?}: {pick:?}");
        let mut wrong = overflows(&pick, look, Some(PORT_HALF));
        let (mode, end) = (margin(&pick), margin(&link_inks(look, |a| a.begin_link(1))));
        if mode != end {
            wrong.push(format!("Mode ends {mode} px from the edge, not {end}"));
        }
        wrong
    });
}

#[test]
fn the_swap_arrows_keep_off_both_roles() {
    in_every_look(|look| {
        let (_d, mut a) = seated(look);
        let mut faces = Faces::default();
        let roles = LinkRow::ALL.iter().map(|r| menu_face(r.text())).collect();
        a.set_link_menu_faces(faces.all("role", roles));
        let art = link_art();
        let mut arrow = |name: &str, f: CartFace| Sprite {
            w: f.w,
            h: f.h,
            tex: faces.up(
                name,
                UndoFace {
                    rgba: f.rgba,
                    w: f.w,
                    h: f.h,
                },
            ),
        };
        let (left, right) = (
            arrow("left arrow", art.arrow_left),
            arrow("right arrow", art.arrow_right),
        );
        let none = Sprite {
            tex: TexId::from_raw(1),
            w: 1,
            h: 1,
        };
        a.set_link_sprites(LinkSprites {
            port: none,
            plug_host: none,
            plug_join: none,
            adapter: none,
            arcs_right: [none; 3],
            arcs_left: [none; 3],
            clicks: none,
            arrow_left: left,
            arrow_right: right,
        });
        a.apply(Action::GameMenu);
        let mut wrong = Vec::new();
        let mut arrows = Vec::new();
        for role in LinkRow::ALL {
            let inks = faces.drawn(&a);
            assert_eq!(inks.len(), 3, "{look:?}, {role:?}: {inks:?}");
            wrong.extend(overflows(&inks, look, None));
            arrows.push(inks[0].left);
            press(&mut a, Btn::Right);
        }
        if arrows[0] != arrows[1] {
            wrong.push(format!("the arrows move with the role: {arrows:?}"));
        }
        wrong
    });
}

/// The width a line is set at, whole, at `px`.
fn set_width_at(line: &str, px: f32) -> u32 {
    let font = text::label_font().expect("label font");
    let layout = text::fit(font, "0", f32::INFINITY, 1, px, px);
    text::line_width(font, line, layout.px, layout.tracking).ceil() as u32
}

/// [`set_width_at`] the size the card gives a short line.
fn set_width(line: &str) -> u32 {
    set_width_at(line, 22.0)
}

#[test]
fn an_invitation_speaks_the_language_of_the_console() {
    in_every_look(|look| {
        let (rest, unnamed) = match look.lang {
            Lang::Fr => ("VEUT JOUER", "JOUEUR 1"),
            Lang::En => ("WANTS TO PLAY", "PLAYER 1"),
        };
        let mut wrong = Vec::new();
        for (nickname, name) in [("Zoe", "ZOE"), (NO_NAME, unnamed), ("{} x", "{} X")] {
            let said = format!("{name} {rest}");
            let (w, want) = (line_one_face(nickname).w, set_width(&said));
            if w != want {
                wrong.push(format!("{w} px wide, {said:?} is {want}"));
            }
        }
        wrong
    });
}

/// The white ink of an invitation, what follows the name: its first and last column.
fn asked(f: &UndoFace) -> (u32, u32) {
    let white = |x: u32| {
        (0..f.h).any(|y| {
            let at = ((y * f.w + x) * 4) as usize;
            f.rgba[at..at + 4] == [0xff; 4]
        })
    };
    let cols: Vec<u32> = (0..f.w).filter(|x| white(*x)).collect();
    (cols[0], cols[cols.len() - 1])
}

#[test]
fn a_long_nickname_never_cuts_what_it_asks() {
    in_every_look(|look| {
        let rest = match look.lang {
            Lang::Fr => "VEUT JOUER",
            Lang::En => "WANTS TO PLAY",
        };
        // At the smallest size the card sets, less the clear and smoothed edges of its two ends.
        let whole = set_width_at(rest, 14.0) - 5;
        let wide = "W".repeat(29);
        let gap = format!("a{}b", " ".repeat(27));
        let mut wrong = Vec::new();
        for nickname in [&wide, "Console de Marie-Christine 29", &gap] {
            let face = line_one_face(nickname);
            let (from, to) = asked(&face);
            if to - from + 1 < whole || face.w > 380 {
                let shown = to - from + 1;
                wrong.push(format!("{nickname:?}: {shown} px of {rest:?}, not {whole}"));
            }
        }
        wrong
    });
}

#[test]
fn a_console_with_no_server_reads_as_one_to_set_up() {
    in_every_look(|look| {
        let (_d, a) = booted(look);
        let [row, ..] = a.romm_texts();
        let said = tr(&row);
        let want = match look.lang {
            Lang::Fr => "À RÉGLER",
            Lang::En => "SETUP",
        };
        if said == want {
            return Vec::new();
        }
        vec![format!("{said:?}, not {want:?}")]
    });
}

/// A RomM worker that has heard from the server once.
struct Heard(Option<RommEvent>);

impl RommJobs for Heard {
    fn ask(&mut self, _: RommJob) {}

    fn take(&mut self) -> Option<RommEvent> {
        self.0.take()
    }
}

#[test]
fn a_paired_console_says_in_its_language_if_the_server_answers() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        connect(&mut a);
        a.romm.server = "romm.local".into();
        a.romm.device_id = Some("d1".into());
        a.romm.token = Some("t1".into());
        let offline = tr(&a.romm_texts()[0]).to_string();
        a.set_romm_jobs(Box::new(Heard(Some(RommEvent::Online(true)))));
        wait(&mut a, 100);
        let online = tr(&a.romm_texts()[0]).to_string();
        let want = match look.lang {
            Lang::Fr => ["HORS LIGNE", "EN LIGNE"],
            Lang::En => ["OFFLINE", "ONLINE"],
        };
        if [offline.as_str(), online.as_str()] == want {
            return Vec::new();
        }
        vec![format!("{offline:?} then {online:?}, not {want:?}")]
    });
}

// ----- the footer ---------------------------------------------------------------------------

/// The bar's two layers, wherever they are drawn.
const SLOT_BACK: usize = 40_000;
const SLOT_FRONT: usize = 40_001;
/// The least a legend keeps from the screen's edge, and from the slot.
const EDGE: f32 = 14.0;
const AIR: f32 = 3.0;

const DARK: &str = "dark";
const LIGHT: &str = "light";

/// Every footer legend of the console, handed to the app as it hands them itself: the ones for
/// the dark bar named [`DARK`], the ones for the light bar [`LIGHT`].
fn dress(a: &mut App) -> Faces {
    let mut faces = Faces::default();
    let id = TexId::from_raw;
    a.set_slot_faces(id(SLOT_BACK), id(SLOT_FRONT));
    let mut both = |what: &dyn Fn([u8; 3]) -> Vec<UndoFace>| {
        [(DARK, false), (LIGHT, true)].map(|(name, light)| {
            let set = faces.all(name, what(footer_ink(light)));
            set.into_iter().map(|(tex, w, _)| (tex, w)).collect::<Vec<_>>()
        })
    };
    fn pick<const N: usize>(set: &[Vec<(TexId, u32)>; 2]) -> [[(TexId, u32); N]; 2] {
        [0, 1].map(|i| std::array::from_fn(|k| set[i][k]))
    }
    let menu = pick(&both(&|ink| quick_legend_faces(ink).into()));
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: vec![[(id(1), 200, 40); 2]; QuickRow::ALL.len()],
        label_cuts: Vec::new(),
        pointer: (id(POINTER), 32, 48),
        values: vec![[(id(3), 60, 40); 2]; QuickValue::ALL.len()],
        legend: menu[0],
        legend_light: menu[1],
        descriptions: [(id(4), 300, 44); 2],
        language_heading: (id(7), 200, 40),
        name_pointer: (id(NAME_POINTER), 32, 48),
    });
    a.set_clock_legend_faces(pick(&both(&|ink| slot_ui::clock_legend_faces(ink).into())));
    a.set_picking_faces(pick(&both(&|ink| slot_ui::picking_legend_faces(ink).into())));
    a.set_moving_faces(pick(&both(&|ink| prompt_legends(ink, "Cancel", "Put Down").into())));
    let options = pick::<1>(&both(&|_| vec![slot_ui::album_legend_face("START", slot::collection_list::OPTIONS, true)]));
    a.set_collection_options(options[0][0]);
    let [dark, light] = both(&slot_ui::core_button_legends);
    a.set_core_legend_faces(dark, light);
    let fetch: [[(TexId, u32); 6]; 2] = pick(&both(&|ink| {
        let [cancel, _, start] = fetch_choice_legends(ink);
        let [done, _] = prompt_legends(ink, "Done", "");
        let none = || UndoFace { rgba: vec![0; 4], w: 1, h: 1 };
        vec![
            cancel,
            none(),
            slot_ui::fetch_legends(ink),
            done,
            slot_ui::fetch_skip_legend(ink),
            start,
        ]
    }));
    a.set_fetch_legends(fetch);
    let mut right = |word: &'static str| {
        let [one] = [0].map(|_| pick::<1>(&both(&|ink| {
            let [_, yes] = prompt_legends(ink, "Back", word);
            vec![yes]
        })));
        one.map(|o| o[0])
    };
    let net = ["Join", "Scan", "Connect", "Retry", "Disconnect", "Forget", "Turn Off"].map(&mut right);
    let cancel = pick::<1>(&both(&|ink| {
        let [no, _] = prompt_legends(ink, "Cancel", "Join");
        vec![no]
    }))
    .map(|o| o[0]);
    let [join, scan, connect, retry, disconnect, forget, turn_off] = net;
    a.set_network_legends(NetLegends {
        join,
        scan,
        cancel,
        connect,
        retry,
        disconnect,
        forget,
        turn_off,
    });
    let tick = pick(&both(&|ink| prompt_legends(ink, "Back", "Tick").into()));
    let create = pick::<2>(&both(&|ink| prompt_legends(ink, "Back", "Create").into()));
    a.set_tick_list_faces(TickListFaces {
        legends: Some(tick),
        create: Some(create.map(|[_, create]| create)),
        ..TickListFaces::default()
    });
    let show = pick(&both(&|ink| prompt_legends(ink, "Back", "Show").into()));
    a.set_search_faces(slot::search::Faces {
        legends: Some(show),
        ..Default::default()
    });
    let details = pick(&both(&|ink| prompt_legends(ink, "Back", "Details").into()));
    a.set_check_faces(slot::check_games::Faces {
        legends: Some(details),
        ..Default::default()
    });
    for (legend, glyph, word) in legends() {
        for left in [true, false] {
            let set = pick::<1>(&both(&|ink| vec![studio_legend(glyph, word, ink, left)]));
            for (light, [face]) in [false, true].into_iter().zip(set) {
                a.set_studio_legend((legend, left, light), face);
            }
        }
    }
    if a.booklet().is_some() {
        let legends = pick(&both(&|ink| slot_ui::booklet_legends(ink == footer_ink(true)).into()));
        let none = (id(5), 60, 40);
        a.set_booklet_faces(slot_ui::BookletFaces {
            legends,
            help: none,
            help_title: none.0,
        });
    }
    dress_prompts(a, &mut faces);
    faces
}

/// The questions that fill the screen, and the update's legends.
fn dress_prompts(a: &mut App, faces: &mut Faces) {
    let mut ask = |lines: usize, legends: &dyn Fn([u8; 3]) -> [UndoFace; 2]| {
        let mut set = prompt_faces(Vec::new(), legends);
        let light = set.split_off(2);
        let mut all = vec![(TexId::from_raw(5), 300, 30); lines];
        all.extend(faces.all(DARK, set));
        all.extend(faces.all(LIGHT, light));
        all
    };
    a.set_kid_faces(ask(4, &|ink| prompt_legends(ink, "Cancel", "Turn On")));
    a.set_repair_faces(ask(2, &slot_ui::repair_legends));
    a.set_forget_faces(ask(1, &|ink| prompt_legends(ink, "Cancel", "Forget")));
    a.set_reset_faces(ask(6, &|ink| prompt_legends(ink, "Cancel", "Reset")));
    a.set_delete_faces(ask(2, &slot_ui::delete_legends));
    a.set_delete_collection_faces(ask(2, &slot_ui::delete_legends));
    a.set_update_legends([(DARK, false), (LIGHT, true)].map(|(name, light)| {
        let set = faces.all(name, slot_ui::update_legends(footer_ink(light)).into());
        std::array::from_fn(|i| (set[i].0, set[i].1))
    }));
}

fn slot_is_drawn(a: &App) -> bool {
    let mut out = Vec::new();
    a.draw(&mut out);
    [SLOT_BACK, SLOT_FRONT].into_iter().all(|layer| {
        out.iter().any(|d| match *d {
            Draw::Tex { y, h, tex, alpha, .. } | Draw::Part { y, h, tex, alpha, .. } => {
                tex == TexId::from_raw(layer) && y == 480.0 - MOUTH_H && h == MOUTH_H && alpha == 1.0
            }
            _ => false,
        })
    })
}

/// What is wrong with the footer on show: its margins, the slot and the air round it, the scale
/// and the ink of its legends. `count` legends are expected in the strip.
fn footer_faults(a: &App, faces: &Faces, look: Look, count: usize) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut foot = faces.drawn(a);
    foot.retain(|i| i.bottom > 480.0 - MOUTH_H);
    foot.sort_by(|a, b| a.left.total_cmp(&b.left));
    if foot.len() != count {
        wrong.push(format!("{} legends, not {count}", foot.len()));
    }
    let want = [DARK, LIGHT][usize::from(a.light())];
    let (from, to) = (
        look.w as f32 / 2.0 - MOUTH_W / 2.0,
        look.w as f32 / 2.0 + MOUTH_W / 2.0,
    );
    for i in &foot {
        let name = i.name.split(' ').next().unwrap_or_default();
        if name != want {
            wrong.push(format!("the {name} ink on the {want} bar"));
        }
        let edge = i.left.min(look.w as f32 - i.right);
        if edge < EDGE {
            wrong.push(format!("{edge} px from the edge"));
        }
        let air = (from - i.right).max(i.left - to);
        if air < AIR {
            wrong.push(format!("{air} px from the slot"));
        }
        if i.scale != 1.0 {
            wrong.push(format!("drawn at {} times its size", i.scale));
        }
    }
    for pair in foot.windows(2) {
        let gap = pair[1].left - pair[0].right;
        if gap < 10.0 {
            wrong.push(format!("two legends {gap} px apart"));
        }
    }
    if !slot_is_drawn(a) {
        wrong.push("no slot in the bar".into());
    }
    wrong
}

type Opened = (TempDir, App);

fn on_shelf(look: Look, more: impl FnOnce(&mut App)) -> Opened {
    let (d, mut a) = booted(look);
    more(&mut a);
    (d, a)
}

/// On the shelf of a collection of two games.
fn on_collection(look: Look, more: impl FnOnce(&mut App)) -> Opened {
    let (d, a) = booted(look);
    a.flush_state();
    drop(a);
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Mix.txt"), "gba/Emerald\ngba/Zzz\n").unwrap();
    let front = Recent { platform: Platform::Gba, stem: "Emerald".into() };
    let state = SlotState {
        shelf: Some("collection/Mix".into()),
        shelf_cart: Some(front),
        ..slot_store::read_slot_state(d.path())
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((look.w, 480));
    assert_eq!(a.shelf_key(), "collection/Mix");
    more(&mut a);
    (d, a)
}

fn changed_key(a: &mut App, page: &[QuickRow]) {
    open_at(a, page);
    press(a, Btn::X);
}

fn in_visibility(a: &mut App) {
    common::hold(a, Btn::Select, 800);
    common::through(a, Btn::Select);
}

/// The first line of a network page whose label starts with `label`.
fn to_line(a: &mut App, label: &str) {
    for _ in 0..20 {
        let page = a.network_screen().expect("no network page");
        if page.lines[page.selected].label.starts_with(label) {
            return;
        }
        press(a, Btn::Down);
    }
    panic!("no line {label}");
}

fn in_networks(a: &mut App, line: Option<&str>) {
    connect(a);
    open_at(a, &[QuickRow::System, QuickRow::Wifi, QuickRow::Networks]);
    press(a, Btn::A);
    wait(a, 1_500);
    if let Some(label) = line {
        to_line(a, label);
        press(a, Btn::A);
        wait(a, 1_500);
    }
}

/// The networks, the collections and the found games are named in smaller letters than the
/// menus: the pointer beside them is theirs.
#[test]
fn the_lists_in_small_letters_wear_their_own_pointer() {
    in_every_look(|look| {
        let pair = [(TexId::from_raw(9), 100, 40); 2];
        let mut wrong = Vec::new();
        let mut points = |a: &App, what: &str, want: usize| {
            let mut out = Vec::new();
            a.draw(&mut out);
            for id in [POINTER, NAME_POINTER] {
                let drawn = out
                    .iter()
                    .filter(|d| matches!(**d, Draw::Tex { tex, .. } if tex == TexId::from_raw(id)))
                    .count();
                if drawn != usize::from(id == want) {
                    wrong.push(format!("{what}: the pointer {id} is drawn {drawn} times"));
                }
            }
        };
        let (_d, mut a) = booted(look);
        let _faces = dress(&mut a);
        in_networks(&mut a, None);
        let line = slot_ui::NetLine {
            label: pair,
            cuts: Default::default(),
            value: None,
            lock: false,
            bars: None,
        };
        a.set_network_faces(vec![line; 6], None);
        points(&a, "networks", NAME_POINTER);

        let (_d, mut a) = booted(look);
        let _faces = dress(&mut a);
        open_at(&mut a, &[QuickRow::General, QuickRow::SortBy]);
        points(&a, "a page", POINTER);

        let (_d, mut a) = booted(look);
        let _faces = dress(&mut a);
        a.apply(Action::FavoriteHold);
        assert!(a.tick_list_view().is_some());
        let line = slot_ui::CheckLine {
            label: pair,
            cuts: Default::default(),
            count: Some(pair),
            on: Some(false),
        };
        a.set_tick_list_faces(TickListFaces {
            lines: vec![line; 6],
            boxes: Some([pair; 2]),
            legends: None,
            create: None,
        });
        points(&a, "collections", NAME_POINTER);

        let (_d, mut a) = booted_with(look, &FOUND);
        let _faces = dress(&mut a);
        look_for_q(&mut a);
        let line = slot_ui::NetLine {
            label: pair,
            cuts: Default::default(),
            value: None,
            lock: false,
            bars: None,
        };
        a.set_search_faces(slot::search::Faces {
            lines: vec![line; FOUND.len()],
            count: FOUND.len(),
            ..Default::default()
        });
        points(&a, "found games", NAME_POINTER);
        wrong
    });
}

/// The update's answer, once it has been asked for.
struct Answer(Option<UpdateEvent>);

impl UpdateJobs for Answer {
    fn ask(&mut self, _job: UpdateJob) {}
    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.take()
    }
}

fn offer() -> UpdateEvent {
    UpdateEvent::Available(vec![Release {
        kind: Kind::Slot,
        running: "1.0.0".into(),
        version: "99.0.0".into(),
        url: "https://example.invalid/slot.zip".into(),
        sha256: [0; 32],
        size: 1,
        test: false,
    }])
}

fn updating(a: &mut App, answer: UpdateEvent) {
    connect(a);
    a.set_update_jobs(Box::new(Answer(None)));
    open_at(a, &[QuickRow::System, QuickRow::CheckUpdates]);
    press(a, Btn::A);
    a.set_update_jobs(Box::new(Answer(Some(answer))));
    wait(a, 1_500);
    assert!(a.update_shown());
}

fn hexed(a: &mut App, keys: &[Btn]) {
    a.apply(Action::SelectTap);
    wait(a, 1_000);
    while a.studio().and_then(|s| s.row()) != Some(Row::Color) {
        press(a, Btn::Down);
    }
    for btn in keys {
        press(a, *btn);
    }
}

fn clock_at(a: &mut App, downs: usize, keys: &[Btn]) {
    open_at(a, &[QuickRow::System, QuickRow::DateTime]);
    press(a, Btn::A);
    for _ in 0..downs {
        press(a, Btn::Down);
    }
    for btn in keys {
        press(a, *btn);
    }
}

/// Every screen with a footer that is reached by one path, and how many legends it shows.
fn footed_screens(look: Look) -> Vec<(&'static str, usize, Opened)> {
    use QuickRow as Q;
    let shortcuts = [Q::Controls, Q::Shortcuts, Q::ScSave];
    let shelf_keys = [Q::Controls, Q::ControlsShelf, Q::ShelfFinish];
    let buttons = [Q::Controls, Q::ControlsInGame, Q::GameUp];
    let collections = [Q::Controls, Q::ControlsCollections, Q::CollPrev];
    let hex = [Btn::A, Btn::Right, Btn::Right, Btn::A];
    vec![
        ("the menu", 2, on_shelf(look, |a| open_at(a, &[Q::General]))),
        ("a page", 2, on_shelf(look, |a| open_at(a, &[Q::General, Q::Theme]))),
        ("a row with no key", 1, on_shelf(look, |a| open_at(a, &shelf_keys))),
        ("shortcuts", 3, on_shelf(look, |a| open_at(a, &shortcuts))),
        ("changed shortcuts", 4, on_shelf(look, |a| changed_key(a, &shortcuts))),
        ("buttons", 3, on_shelf(look, |a| open_at(a, &buttons))),
        ("changed buttons", 4, on_shelf(look, |a| changed_key(a, &buttons))),
        ("collection keys", 3, on_shelf(look, |a| open_at(a, &collections))),
        ("the reset question", 2, on_shelf(look, |a| {
            changed_key(a, &shortcuts);
            press(a, Btn::Y);
            assert!(a.reset_prompt());
        })),
        ("the Kid Mode question", 2, on_shelf(look, |a| {
            open_at(a, &[Q::General, Q::KidMode]);
            press(a, Btn::Right);
            assert!(a.kid_prompt().is_some());
        })),
        ("a message", 1, on_shelf(look, |a| {
            open_at(a, &[Q::Network, Q::Server]);
            press(a, Btn::A);
            assert!(a.update_shown());
        })),
        ("the networks", 2, on_shelf(look, |a| in_networks(a, None))),
        ("the scan", 2, on_shelf(look, |a| in_networks(a, Some("Scan")))),
        ("a network", 2, on_shelf(look, |a| {
            in_networks(a, Some("Home"));
            to_line(a, "Disconnect");
        })),
        ("the forget question", 2, on_shelf(look, |a| {
            in_networks(a, Some("Home"));
            to_line(a, "Forget");
            press(a, Btn::A);
            assert!(a.forget_prompt().is_some());
        })),
        ("the shelves' order", 2, on_shelf(look, |a| {
            open_at(a, &[Q::General, Q::SortBy]);
        })),
        ("the shelf's view", 2, on_shelf(look, |a| {
            open_at(a, &[Q::General, Q::ShelfView]);
        })),
        ("the collections' list", 2, on_shelf(look, |a| {
            a.apply(Action::FavoriteHold);
            assert!(a.tick_list_view().is_some());
        })),
        ("the found games", 2, {
            let (d, mut a) = booted_with(look, &FOUND);
            look_for_q(&mut a);
            (d, a)
        }),
        ("the check's end", 1, {
            let (d, mut a) = on_check(look);
            check_ended(&mut a, CardCheck::Unreadable);
            (d, a)
        }),
        ("the check's list", 2, {
            let (d, mut a) = on_check(look);
            check_ended(&mut a, check_ends().swap_remove(0).1);
            (d, a)
        }),
        ("the update's offer", 2, on_shelf(look, |a| updating(a, offer()))),
        ("about", 2, on_shelf(look, |a| {
            open_at(a, &[Q::System, Q::About]);
            press(a, Btn::A);
        })),
        ("the clock", 2, on_shelf(look, |a| clock_at(a, 0, &[]))),
        ("the date", 2, on_shelf(look, |a| clock_at(a, 1, &[]))),
        ("the date being set", 3, on_shelf(look, |a| clock_at(a, 1, &[Btn::A]))),
        ("the time being set", 3, on_shelf(look, |a| clock_at(a, 2, &[Btn::A]))),
        ("the cities", 3, on_shelf(look, |a| clock_at(a, 3, &[Btn::A]))),
        ("picking", 3, on_shelf(look, |a| common::hold(a, Btn::Select, 800))),
        ("one picked", 3, on_shelf(look, |a| {
            common::hold(a, Btn::Select, 800);
            common::through(a, Btn::A);
        })),
        ("a game of a collection in hand", 2, on_collection(look, |a| {
            common::hold(a, Btn::Select, 800);
            assert!(matches!(a.edit(), Some(slot::editing::Edit::Moving { .. })));
        })),
        ("the player's collections", 2, on_collection(look, |a| a.apply(Action::FavoriteHold))),
        ("the player's collections, more than fit", 2, {
            let (d, a) = on_collection(look, |_| {});
            a.flush_state();
            drop(a);
            for i in 0..12 {
                std::fs::write(d.path().join(format!("Collections/More {i:02}.txt")), "gba/Emerald\n").unwrap();
            }
            let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
            a.set_panel((look.w, 480));
            a.apply(Action::FavoriteHold);
            (0..6).for_each(|_| press(&mut a, Btn::Down));
            (d, a)
        }),
        ("a new collection", 2, on_collection(look, |a| {
            a.apply(Action::FavoriteHold);
            press(a, Btn::Up);
        })),
        ("a collection's page", 2, on_collection(look, |a| {
            a.apply(Action::FavoriteHold);
            press(a, Btn::Start);
        })),
        ("a deleted collection", 2, on_collection(look, |a| {
            a.apply(Action::FavoriteHold);
            for btn in [Btn::Start, Btn::Down, Btn::A] {
                press(a, btn);
            }
            assert!(a.asks_to_delete_collection());
        })),
        ("visibility", 3, on_shelf(look, in_visibility)),
        ("visibility, one checked", 3, on_shelf(look, |a| {
            in_visibility(a);
            common::through(a, Btn::A);
        })),
        ("visibility, one hidden", 3, on_shelf(look, |a| {
            in_visibility(a);
            for btn in [Btn::A, Btn::X, Btn::A] {
                common::through(a, btn);
            }
        })),
        ("the choice of core", 3, on_shelf(look, |a| {
            let id = TexId::from_raw;
            a.set_core_part_faces(vec![id(6); 9], vec![id(6); 9], id(6), id(6));
            press(a, Btn::Start);
            a.set_core_board_faces(id(6), id(6));
            for _ in 0..90 {
                a.update(1.0 / 60.0);
            }
            assert!(a.core_picker().is_some());
        })),
        ("the shell", 2, on_shelf(look, |a| {
            a.apply(Action::SelectTap);
            wait(a, 1_000);
        })),
        ("its own colour", 4, on_shelf(look, |a| hexed(a, &hex))),
        ("its code", 2, on_shelf(look, |a| hexed(a, &[&hex[..], &[Btn::Y]].concat()))),
        ("the choice of art", 2, on_shelf(look, |a| {
            connect(a);
            a.set_art_jobs(slot::art::jobs::no_art_jobs());
            a.open_fetch_art();
        })),
        ("the menu over a game", 2, {
            let (d, mut a) = seated(look);
            a.apply(Action::QuickMenu);
            for _ in 0..60 {
                a.update(1.0 / 60.0);
            }
            assert!(a.in_game_menu().is_some());
            (d, a)
        }),
        ("no note yet", 2, with_notes(look, "", 0)),
        ("a note", 2, with_notes(look, "Coffre : 4512\n", 1)),
        ("a note too long to change", 1, with_notes(look, &"W".repeat(81), 1)),
        ("the notes from the shelf", 2, on_shelf(look, |a| {
            open_at(a, &[Q::System, Q::GameNotes]);
            press(a, Btn::A);
            assert!(a.note_view().is_some());
        })),
        ("the statuses from the shelf", 2, on_shelf(look, |a| {
            a.apply(Action::ForgetRecentHold);
            assert!(a.status_view().is_some());
        })),
        ("the statuses over a game", 2, {
            let (d, mut a) = seated(look);
            a.apply(Action::QuickMenu);
            for row in [Q::More, Q::Finished] {
                common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
                press(&mut a, Btn::A);
            }
            for _ in 0..60 {
                a.update(1.0 / 60.0);
            }
            assert!(a.status_view().is_some());
            (d, a)
        }),
        ("the booklet over a game", 2, with_booklet(look, true)),
        ("the booklet from the shelf", 2, with_booklet(look, false)),
        ("a deleted state", 2, {
            let (d, mut a) = seated(look);
            let states = StateRing::new(d.path(), Platform::Gba, Core::Gpsp, "Emerald");
            states.push(&[0; 64], b"png", "2026-08-09_00-00-00").unwrap();
            a.apply(Action::Polaroids);
            press(&mut a, Btn::Y);
            assert!(a.delete_prompt());
            (d, a)
        }),
    ]
}

/// Eighty letters, then more rows than a screen shows.
const FOUND: [&str; 9] = [
    "Q Un titre de quatre-vingts lettres bien trop long pour tenir en une ligne encore (Europe)",
    "Q Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww (USA)",
    "Q 3",
    "Q 4",
    "Q 5",
    "Q 6",
    "Q 7",
    "Q 8",
    "Q 9",
];

/// The key the keyboard opens on.
fn look_for_q(a: &mut App) {
    open_at(a, &[QuickRow::Search]);
    press(a, Btn::A);
    press(a, Btn::A);
    press(a, Btn::Start);
    common::wait_for_search(a);
    assert_eq!(a.search().place(), Some((FOUND.len(), 0)));
}

#[test]
fn the_found_games_keep_to_their_rows() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        let (_d, mut a) = booted_with(look, &FOUND);
        look_for_q(&mut a);
        let mut faces = Faces::default();
        menu_faces(&mut a, &mut faces);
        let room = slot_ui::result_room(a.canvas());
        let lines = a.search().rows(0, FOUND.len());
        let lines = lines.iter().map(|row| slot_ui::NetLine {
            label: [false, true].map(|lit| {
                let face = slot_ui::result_row_face(&row.title, &row.place, room, lit);
                let (w, h) = (face.w, face.h);
                (faces.up(&row.title, face), w, h)
            }),
            cuts: Default::default(),
            value: None,
            lock: false,
            bars: None,
        });
        let faces_now = slot::search::Faces {
            lines: lines.collect(),
            count: FOUND.len(),
            ..Default::default()
        };
        a.set_search_faces(faces_now);
        for at in 0..FOUND.len() {
            assert_eq!(a.search().place(), Some((FOUND.len(), at)));
            let inks = faces.drawn(&a);
            assert_eq!(inks.len(), slot_ui::visible_rows(a.canvas()), "{look:?}");
            let mut found = overflows(&inks, look, None);
            for i in &inks {
                if i.scale != 1.0 {
                    found.push(format!("drawn at {} times its size: {i:?}", i.scale));
                }
                if i.right > look.w as f32 - slot_ui::QUICK_EDGE || i.bottom > 480.0 - MOUTH_H {
                    found.push(format!("past the list's edge: {i:?}"));
                }
            }
            wrong.extend(found.into_iter().map(|e| format!("row {at}: {e}")));
            press(&mut a, Btn::Down);
        }
        wrong
    });
}

impl slot::search_faces::Pictures for Faces {
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId {
        let face = UndoFace { rgba: face.rgba.clone(), w: face.w, h: face.h };
        let Some(at) = (0..self.0.len()).find(|i| Some(TexId::from_raw(FIRST + i)) == old) else {
            return self.up("check", face);
        };
        self.0[at].1 = face;
        TexId::from_raw(FIRST + at)
    }
}

/// Every way the check of the games can end, with the longest words it can say.
fn check_ends() -> Vec<(&'static str, CardCheck)> {
    let long = "W".repeat(200);
    let file = |name: String| Blocker::CueFile {
        cue: "x.cue".into(),
        file: name,
        track: Some(2),
        folder: "Games/PS1/".into(),
    };
    let problem = |blocker, count, starts| Problem {
        fault: Fault::Missing,
        blocker,
        platform: Platform::Ps1,
        games: vec![long.clone()],
        count,
        starts,
    };
    let bios = Blocker::Bios { any_of: &["neogeo.zip", "aes.zip"], folder: "BIOS/".into() };
    let mut problems = vec![
        problem(bios, 50_000, false),
        problem(file(format!("{long}.bin")), 1, false),
        problem(file("Final Fantasy VII (France) (Disc 1) (Track 02).bin".into()), 1, true),
        problem(Blocker::Unreadable { file: format!("{long}.chd"), folder: "Games/PS1/".into() }, 1, false),
    ];
    problems.extend((0..9_996).map(|n| problem(file(format!("Track {n}.bin")), 50_000, true)));
    let done = |games, problems, capped| CardCheck::Done(CardReport { games, problems, capped });
    vec![
        ("the list", done(50_000, problems, false)),
        ("all is well", done(50_000, Vec::new(), false)),
        ("one game", done(1, Vec::new(), false)),
        ("no game", done(0, Vec::new(), false)),
        ("too many", done(50_000, Vec::new(), true)),
        ("a lost card", CardCheck::Unreadable),
    ]
}

fn on_check(look: Look) -> Opened {
    on_shelf(look, |a| {
        open_at(a, &[QuickRow::System, QuickRow::CheckGames]);
        press(a, Btn::A);
    })
}

fn check_ended(a: &mut App, end: CardCheck) {
    a.check_games_mut().start(|_, _| end);
    common::wait_for_check(a);
}

/// Each page of the check with the faces the console draws: whole, centred, apart from one
/// another and off the slot.
#[test]
fn the_check_of_the_games_keeps_to_the_screen() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        let (d, mut a) = on_check(look);
        let mut faces = Faces::default();
        let hud = |faces: &mut Faces, word: &str| {
            let face = slot_ui::hud_word(word, [255; 3]);
            let w = face.w;
            (faces.up(word, face), w)
        };
        menu_faces(&mut a, &mut faces);
        let (clock, w) = hud(&mut faces, "88:88 PM");
        a.set_shelf_clock_face(clock, w);
        let (percent, w) = hud(&mut faces, "100%");
        a.set_battery_percent_face(percent, w);
        let mut sync = CheckSync::default();
        let mut look_at = |a: &mut App, faces: &mut Faces, what: &str, want: usize, middle: usize| {
            sync.sync(a, faces);
            let inks = faces.drawn(a);
            let mut found = overflows(&inks, look, Some(MOUTH_W / 2.0));
            if inks.len() != want {
                found.push(format!("{} faces, not {want}: {inks:?}", inks.len()));
            }
            found.extend(inks.iter().filter(|i| i.scale != 1.0).map(|i| format!("scaled: {i:?}")));
            // The words in the middle, and as many as there should be.
            let centred = |i: &&Ink| ((i.left + i.right - look.w as f32) / 2.0).abs() <= 2.0;
            let set = inks.iter().filter(|i| i.bottom <= 480.0 - MOUTH_H).filter(centred).count();
            if set != middle {
                found.push(format!("{set} lines centred, not {middle}: {inks:?}"));
            }
            wrong.extend(found.into_iter().map(|e| format!("{what}: {e}")));
        };
        // Its first legend is the only one: B.
        a.check_games_mut().start(|stop, progress| {
            progress(49_999, 50_000);
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            CardCheck::Stopped
        });
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while a.check_games().words().len() < 2 {
            assert!(std::time::Instant::now() < end, "nothing is counted");
            a.update(0.025);
        }
        look_at(&mut a, &mut faces, "running", 3, 2);
        for (what, end) in check_ends() {
            check_ended(&mut a, end);
            let lines = a.check_games().words().len();
            if a.check_games().page() != Some(Page::List) {
                look_at(&mut a, &mut faces, what, lines + 1, lines);
                continue;
            }
            let shown = slot_ui::visible_rows(a.canvas());
            for at in 0..6 {
                // Two corners, two legends and the count over the rows.
                look_at(&mut a, &mut faces, &format!("row {at}"), shown + 5, 1);
                press(&mut a, Btn::A);
                look_at(&mut a, &mut faces, &format!("detail {at}"), 2, 1);
                press(&mut a, Btn::B);
                press(&mut a, Btn::Down);
            }
        }
        // A sheet to mend, its name and its file's as long as a card holds.
        let folder = d.path().join("Games/PS1");
        let long = |mark: &str| format!("{}{mark}.bin", "W".repeat(120));
        let cue = format!("{}.cue", "W".repeat(120));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(long("\u{e9}")), b"data").unwrap();
        std::fs::write(folder.join(&cue), format!("FILE \"{}\" BINARY\n", long("e\u{301}"))).unwrap();
        let blocker = Blocker::CueFile {
            cue,
            file: long("e\u{301}"),
            track: Some(1),
            folder: "Games/PS1/".into(),
        };
        let problem = Problem {
            fault: Fault::Missing,
            blocker,
            platform: Platform::Ps1,
            games: vec!["W".into()],
            count: 1,
            starts: false,
        };
        check_ended(&mut a, CardCheck::Done(CardReport { games: 1, problems: vec![problem], capped: false }));
        press(&mut a, Btn::A);
        look_at(&mut a, &mut faces, "a repair told", 3, 1);
        press(&mut a, Btn::A);
        // Two rows, two corners, two legends and the count over the rows.
        look_at(&mut a, &mut faces, "a repair's lines", 7, 1);
        press(&mut a, Btn::A);
        look_at(&mut a, &mut faces, "a repair's question", 7, 1);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::A);
        assert_eq!(a.check_games().words()[0], "File repaired");
        look_at(&mut a, &mut faces, "a repair done", 3, 2);
        wrong
    });
}

/// The list of notes open over the game, the cursor moved `down`.
fn with_notes(look: Look, text: &str, down: usize) -> Opened {
    let (d, mut a) = seated(look);
    let file = d.path().join("Notes/GBA/Emerald.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Notes] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert!(a.note_view().is_some());
    for _ in 0..down {
        press(&mut a, Btn::Down);
    }
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    (d, a)
}

/// A booklet of three pages: a tall one, a damaged one and one that claims too much.
fn put_booklet(root: &std::path::Path) {
    let dir = root.join("Guides/GBA/Emerald");
    std::fs::create_dir_all(&dir).unwrap();
    let mut tall = Vec::new();
    let mut e = png::Encoder::new(&mut tall, 600, 900);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&[200; 600 * 900 * 4]).unwrap();
    let mut huge = tall.clone();
    huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    for (name, bytes) in [("1.png", &tall[..]), ("2.png", b"x"), ("3.png", &huge)] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

/// The booklet open over the game, or from the shelf.
fn with_booklet(look: Look, over_game: bool) -> Opened {
    let (d, mut a) = if over_game { seated(look) } else { booted(look) };
    put_booklet(d.path());
    if over_game {
        a.apply(Action::QuickMenu);
        for row in [QuickRow::More, QuickRow::Booklet] {
            common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
            press(&mut a, Btn::A);
        }
        for _ in 0..60 {
            a.update(1.0 / 60.0);
        }
    } else {
        open_at(&mut a, &[QuickRow::System, QuickRow::GameBooklet]);
        press(&mut a, Btn::A);
    }
    assert!(a.booklet().is_some());
    (d, a)
}

#[test]
fn the_booklet_keeps_to_the_screen() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        for over_game in [true, false] {
            let (_d, mut a) = with_booklet(look, over_game);
            let mut faces = dress(&mut a);
            for (name, w) in [("clock", "88:88 PM"), ("battery", "100%")].map(|(n, word)| {
                let face = slot_ui::hud_word(word, [255; 3]);
                (n, (face.w, faces.up(n, face)))
            }) {
                match name {
                    "clock" => a.set_shelf_clock_face(w.1, w.0),
                    _ => a.set_battery_percent_face(w.1, w.0),
                }
            }
            let mut sync = BookletSync::default();
            for page in 0..3 {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
                loop {
                    sync.sync(&mut a, &mut faces);
                    if a.booklet().unwrap().0.face() != slot_ui::PageFace::Coming {
                        break;
                    }
                    assert!(std::time::Instant::now() < end, "page {page} never came");
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                // The widest count there is, over whatever the page shows.
                let count = slot_ui::menu_detail_face("500/500");
                let (w, h) = (count.w, count.h);
                let count = faces.up("count", count);
                a.set_booklet_count((count, w, h));
                let inks = faces.drawn(&a);
                let mut found = overflows(&inks, look, Some(MOUTH_W / 2.0));
                // Two corners, the count, the page or its words, two legends.
                if inks.len() != 6 {
                    found.push(format!("{} faces, not 6: {inks:?}", inks.len()));
                }
                let [left, top, w, h] = slot_ui::booklet_room(a.canvas());
                let middle = |i: &&Ink| ((i.left + i.right - look.w as f32) / 2.0).abs() <= 2.0;
                if inks.iter().filter(middle).count() != 2 {
                    found.push(format!("the count or the page is off centre: {inks:?}"));
                }
                for i in inks.iter().filter(middle).filter(|i| i.name != "count") {
                    if i.left < left || i.right > left + w || i.top < top || i.bottom > top + h {
                        found.push(format!("past its room: {i:?}"));
                    }
                }
                found.extend(inks.iter().filter(|i| i.scale != 1.0).map(|i| format!("scaled: {i:?}")));
                if !slot_is_drawn(&a) {
                    found.push("no slot in the bar".into());
                }
                wrong.extend(found.into_iter().map(|e| format!("game {over_game}, page {page}: {e}")));
                press(&mut a, Btn::R1);
            }
            a.apply(Action::QuickMenu);
            let inks = faces.drawn(&a);
            // The title, the rows and the way back, and nothing of what is under.
            if inks.len() != 3 {
                wrong.push(format!("help: {} faces: {inks:?}", inks.len()));
            }
            wrong.extend(overflows(&inks, look, None).into_iter().map(|e| format!("help: {e}")));
        }
        wrong
    });
}

/// The band of the alarm, whatever it names, and what is said of a sync and of a state that wait:
/// whole, at their own size, on the screen and clear of the slot.
#[test]
fn what_the_card_refused_keeps_to_the_screen() {
    let long = "Pokemon Mystery Dungeon - Red Rescue Team (USA, Europe) (Rev 1).state";
    let causes = ["card full", "card removed", "wrong card", "card error", "read only", "don't turn off"];
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        let mut wrong = Vec::new();
        let mut hud = slot_ui::Hud::new();
        let mut measure = |name: String, toast: slot_ui::Toast, face: CartFace, named: Option<bool>| {
            let mut faces = Faces::default();
            let (w, h) = (face.w as f32, face.h as f32);
            let tex = faces.up(name.clone(), UndoFace { rgba: face.rgba, w: face.w, h: face.h });
            hud.set_toasts(vec![tex; slot_ui::Toast::all().len()]);
            hud.set_alarm(named.is_some(), 0);
            hud.set_alarm_toast(toast);
            hud.set_alarm_file(named == Some(true));
            if named.is_none() {
                hud.toast(toast, 0);
            }
            let mut out = Vec::new();
            hud.draw(a.canvas(), 300, &mut out);
            let at = out.iter().find_map(|d| match *d {
                Draw::Tex { x, y, w, h, tex: t, .. } if t == tex => Some((x, y, w, h)),
                _ => None,
            });
            let (x, y, dw, dh) = at.unwrap_or_else(|| panic!("{name}: not drawn"));
            if (dw, dh) != (w, h) {
                wrong.push(format!("{name}: {w}x{h} drawn {dw}x{dh}"));
            }
            let [l, t, r, b] = ink(&faces.0[0].1).unwrap();
            // Centred, a line too long for its face is cut on both sides.
            if l == 0 && r as f32 == w {
                wrong.push(format!("{name}: cut, {l} to {r} of {w}"));
            }
            let (l, t, r, b) = (x + l as f32, y + t as f32, x + r as f32, y + b as f32);
            if l < 8.0 || r > look.w as f32 - 8.0 || t < 0.0 || b > 480.0 - MOUTH_H {
                wrong.push(format!("{name}: {l} {t} {r} {b}"));
            }
        };
        for toast in slot_ui::Toast::all().into_iter().filter(|t| t.alarm()) {
            for file in ["Emerald.sav", long, ""] {
                for cause in causes {
                    let face = slot_ui::alarm_face(toast, Some((file, cause)));
                    measure(format!("{toast:?}, {file}: {cause}"), toast, face, Some(true));
                }
            }
        }
        use slot_ui::Toast::{
            OldestStateLost, OnlyCopy, StateLoading, StateLoadedNoWayBack, StateSaving, StateWaits, SyncWaits,
        };
        let said = [
            SyncWaits, StateWaits, OldestStateLost, StateLoadedNoWayBack, OnlyCopy, StateSaving, StateLoading,
        ];
        for said in said {
            measure(format!("{said:?}"), said, slot_ui::toast_face(said), None);
        }
        for said in said {
            if look.lang == Lang::Fr && tr(&said.text()) == said.text() {
                wrong.push(format!("{said:?}: still in English"));
            }
        }
        a.finish_writes();
        wrong
    });
}

/// Everything drawn of `faces` as it is cut on screen: left and right.
fn spans(a: &App, faces: &Faces) -> Vec<(f32, f32)> {
    let ours = |tex| (0..faces.0.len()).any(|i| TexId::from_raw(FIRST + i) == tex);
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { x, w, tex, .. } | Draw::Part { x, w, tex, .. } if ours(tex) => {
                Some((x, x + w))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_notes_keep_to_the_screen() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        let wide = "W".repeat(80);
        let text = format!("{wide}\ncourt\n{wide}\n{}\n5\n6\n7\n8\n9\n", "i".repeat(5_000));
        let (_d, mut a) = with_notes(look, &text, 0);
        let mut faces = dress(&mut a);
        let mut sync = NotesSync::default();
        for at in 0..10 {
            // At rest, on the way, and at the end of the words that scroll.
            for ms in [0, 2_000, 30_000] {
                a.tick_ms(a.now() + ms);
                sync.sync(&mut a, &mut faces);
                // The words are 18 px in from their face's edges.
                let edge = look.w as f32 - slot_ui::QUICK_EDGE + 18.0;
                for (l, r) in spans(&a, &faces) {
                    if l < 0.0 || r > look.w as f32 {
                        wrong.push(format!("note {at}, {ms} ms: from {l} to {r}"));
                    }
                }
                let inks = faces.drawn(&a);
                let rows: Vec<&Ink> = inks.iter().filter(|i| i.name == "check").collect();
                for i in rows.iter().filter(|i| i.scale != 1.0) {
                    wrong.push(format!("note {at}: scaled {i:?}"));
                }
                // The ones not picked end inside their room, dots included.
                for i in rows.iter().filter(|i| i.right > edge) {
                    wrong.push(format!("note {at}: past its room {i:?}"));
                }
                if rows.len() + 1 < slot_ui::visible_rows(a.canvas()) {
                    wrong.push(format!("note {at}: {} rows", rows.len()));
                }
                wrong.extend(footer_faults(&a, &faces, look, if at == 4 { 1 } else { 2 }));
            }
            press(&mut a, Btn::Down);
        }
        // The keyboard over the game, on the widest note, and its refusal.
        press(&mut a, Btn::Down);
        press(&mut a, Btn::A);
        for help in [false, true] {
            if help {
                a.apply(Action::QuickMenu);
            }
            let kb = a.keyboard().expect("no keyboard");
            assert_eq!(kb.text(), wide);
            let set = keyboard_faces(kb, a.canvas(), a.light());
            let refused = {
                let mut kb = kb.clone();
                kb.refuse_for_now(slot::notes::NOT_SAVED);
                keyboard_faces(&kb, a.canvas(), a.light()).subtitle.unwrap()
            };
            assert!(refused.w < look.w, "the refusal is {} px wide", refused.w);
            let tex = set.upload(|f| {
                faces.up("keyboard", UndoFace { rgba: f.rgba.clone(), w: f.w, h: f.h })
            });
            a.set_keyboard_tex(Some(tex));
            for (l, r) in spans(&a, &faces) {
                if l < 0.0 || r > look.w as f32 {
                    wrong.push(format!("keyboard, help {help}: from {l} to {r}"));
                }
            }
            if !help && !slot_is_drawn(&a) {
                wrong.push("keyboard: no slot in the bar".into());
            }
            let foot: Vec<Ink> =
                faces.drawn(&a).into_iter().filter(|i| i.top >= 480.0 - MOUTH_H).collect();
            if foot.len() != if help { 1 } else { 2 } {
                wrong.push(format!("keyboard, help {help}: {} legends: {foot:?}", foot.len()));
            }
            wrong.extend(overflows(&foot, look, Some(MOUTH_W / 2.0)));
        }
        wrong
    });
}

/// The whole first page, under the battery and the clock and over the footer.
#[test]
fn the_menu_shows_its_seven_rows_at_once() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        let mut faces = Faces::default();
        menu_faces(&mut a, &mut faces);
        let mut labels = vec![[(TexId::from_raw(1), 200, 40); 2]; QuickRow::ALL.len()];
        for row in QuickRow::MAIN {
            labels[row.index()] = [false, true].map(|lit| {
                let face = slot_ui::quick_label_face(row, lit);
                let (w, h) = (face.w, face.h);
                (faces.up(format!("{row:?}"), face), w, h)
            });
        }
        let id = TexId::from_raw;
        a.set_quick_menu_faces(QuickMenuFaces {
            labels,
            label_cuts: Vec::new(),
            pointer: (id(POINTER), 32, 48),
            values: vec![[(id(3), 60, 40); 2]; QuickValue::ALL.len()],
            legend: [(id(3), 60); 8],
            legend_light: [(id(3), 60); 8],
            descriptions: [(id(4), 300, 44); 2],
            language_heading: (id(7), 200, 40),
            name_pointer: (id(NAME_POINTER), 32, 48),
        });
        let rows = QuickRow::MAIN[0].shown(&a.hidden_rows());
        assert_eq!(rows.len(), 7);
        let mut clock = 0;
        let word = slot_ui::hud_word("88:88 PM", [255; 3]);
        let w = word.w;
        let word = faces.up("clock", word);
        a.set_shelf_clock_face(word, w);
        open_at(&mut a, &[QuickRow::Search]);
        let mut wrong = Vec::new();
        for _ in &rows {
            let inks = faces.drawn(&a);
            clock += inks.iter().filter(|i| i.name == "clock").count();
            assert_eq!(inks.len(), rows.len() + 1, "{look:?}: {inks:?}");
            wrong.extend(overflows(&inks, look, None));
            wrong.extend(inks.iter().filter(|i| i.bottom > 480.0 - MOUTH_H).map(|i| format!("over the bar: {i:?}")));
            press(&mut a, Btn::Down);
        }
        assert_eq!(clock, rows.len());
        wrong
    });
}

/// The states' album: « Before Load » and « Session Start » with their date, under the battery's
/// charge and the longest clock. The two lines stand in the middle of the plate, as far from its
/// top as from its foot.
#[test]
fn the_album_titles_keep_to_their_plate() {
    in_every_look(|look| {
        let (d, mut a) = seated(look);
        let states = StateRing::new(d.path(), Platform::Gba, Core::Gpsp, "Emerald");
        states.keep_moment(Moment::BeforeLoad, b"s", b"png", "2026-12-26_16-02-00").unwrap();
        states.keep_moment(Moment::SessionStart, b"s", b"png", "2026-12-26_15-40-00").unwrap();
        a.apply(Action::Polaroids);
        let mut faces = Faces::default();
        for (name, word) in [("clock", "88:88 PM"), ("percent", "100%")] {
            let face = slot_ui::hud_word(word, [255; 3]);
            let w = face.w;
            let tex = faces.up(name, face);
            match name {
                "clock" => a.set_shelf_clock_face(tex, w),
                _ => a.set_battery_percent_face(tex, w),
            }
        }
        let mut wrong = Vec::new();
        for _ in Moment::ALL {
            let title = a.polaroid_title("2026-12-26_16-20-00");
            let date = a.polaroid_date().expect("a date");
            let tex = faces.up("title", slot_ui::album_title_face(&title, Some(&date)));
            a.set_polaroid_title_face(tex);
            let inks = faces.drawn(&a);
            let mut found = overflows(&inks, look, None);
            match inks.iter().find(|i| i.name == "title") {
                Some(i) => {
                    let (over, under) = (i.top, slot_ui::PLATE_H - i.bottom);
                    if over < 3.0 || under < 3.0 || (over - under).abs() > 1.0 {
                        found.push(format!("{over} rows over the lines, {under} under"));
                    }
                    if i.scale != 1.0 {
                        found.push(format!("scaled: {i:?}"));
                    }
                }
                None => found.push("no title".into()),
            }
            if !inks.iter().any(|i| i.name == "clock") {
                found.push("no clock".into());
            }
            wrong.extend(found.into_iter().map(|e| format!("{title}: {e}")));
            press(&mut a, Btn::Right);
        }
        wrong
    });
}

#[test]
fn every_footer_leaves_the_same_mark() {
    // A whole App for each screen, all in one frame: more than the 2 MB a test has.
    let run = std::thread::Builder::new().stack_size(8 << 20).spawn(footers_are_the_same);
    run.unwrap().join().expect("the footers differ");
}

fn footers_are_the_same() {
    in_every_look(|look| {
        let mut wrong = Vec::new();
        // The theme changes the ink, not the places: one width tells.
        let themes = match look.w {
            640 => &[Appearance::Dark, Appearance::Light][..],
            _ => &[Appearance::Dark],
        };
        for &theme in themes {
            THEME.with(|t| t.set(theme));
            for (name, count, (_d, mut a)) in footed_screens(look) {
                assert_eq!(a.light(), theme.light());
                let faces = dress(&mut a);
                let found = footer_faults(&a, &faces, look, count);
                wrong.extend(found.into_iter().map(|e| format!("{theme:?}, {name}: {e}")));
            }
        }
        THEME.with(|t| t.set(Appearance::Dark));
        wrong
    });
}

/// The rows a face's word paints: what is left of it past its button.
fn word_rows(face: &UndoFace, button: u32, button_first: bool) -> u32 {
    let xs = match button_first {
        true => button..face.w,
        false => 0..face.w - button - HINT_EDGE,
    };
    let lit = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0;
    let rows: Vec<u32> = (0..face.h).filter(|y| xs.clone().any(|x| lit(x, *y))).collect();
    rows[rows.len() - 1] + 1 - rows[0]
}

#[test]
fn a_pixel_legend_is_twelve_pixels_tall_and_centred_on_its_button() {
    let _turn = turn();
    std::env::remove_var("SLOT_LANG");
    set_lang(Lang::En);
    for light in [false, true] {
        let ink = footer_ink(light);
        let button = studio_legend(slot_ui::StudioGlyph::A, "", ink, true).w;
        // White letters drop a shadow one font pixel down.
        let want = if light { 12 } else { 14 };
        for (word, first) in [("BACK", true), ("OPEN", false), ("DELETE", false)] {
            let face = studio_legend(slot_ui::StudioGlyph::A, word, ink, first);
            assert_eq!(word_rows(&face, button - HINT_EDGE, first), want, "{word}");
        }
    }
}
