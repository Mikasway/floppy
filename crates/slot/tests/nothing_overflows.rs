//! Every footer legend and message of these screens is measured by its ink, in the faces the
//! console draws: nothing off the screen, nothing over another text, nothing on the slot.
//! At 640 and 720 wide, in French and English, in both styles. The language and the style are
//! the process's, so these have a file of their own and take turns.

mod common;

use std::sync::{Mutex, MutexGuard, PoisonError};

use common::{app_booting_at, connect, tmp_root_with_carts, write_hack_header, CLOCK_IS_SET};
use slot::app::{App, LinkRow};
use slot::fetch_art::choice_xs;
use slot::fetch_faces::example_faces;
use slot::invite_card::{line_one_face, NO_NAME};
use slot::kid_prompt::kid_prompt_faces;
use slot::link_screen::{LinkSprites, Sprite};
use slot::studio::{Row, Screen};
use slot::studio_faces::LEGENDS;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Language, SlotState};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::{
    fetch_choice_legends, footer_ink, keyboard_faces, link_art, link_button_legends,
    menu_detail_face, menu_face, quick_legend_faces, studio_legend, text, CartFace, Draw,
    QuickMenuFaces, QuickRow, QuickValue, TexId, UndoFace, MOUTH_H, MOUTH_W,
};
use tempfile::TempDir;

/// Half the width of the link port's frame, wherever the strip shows it.
const PORT_HALF: f32 = 47.0;

fn turn() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug)]
struct Look {
    w: u32,
    lang: Lang,
    pixel: bool,
}

/// Runs `check` in every look, and fails with all it found wrong.
fn in_every_look(check: impl Fn(Look) -> Vec<String>) {
    let _turn = turn();
    std::env::remove_var("SLOT_LANG");
    let mut wrong = Vec::new();
    for w in [640, 720] {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [true, false] {
                let look = Look { w, lang, pixel };
                set_lang(lang);
                text::set_pixel(pixel);
                wrong.extend(check(look).into_iter().map(|e| format!("{look:?}: {e}")));
            }
        }
    }
    text::set_pixel(false);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn booted(look: Look) -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Zzz"]);
    write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE");
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            language: match look.lang {
                Lang::Fr => Language::French,
                Lang::En => Language::English,
            },
            language_picked: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((look.w, 480));
    text::set_pixel(look.pixel);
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
                let Draw::Tex {
                    x, y, w, h, tex, ..
                } = *d
                else {
                    return None;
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

fn menu_faces(a: &mut App, faces: &mut Faces) {
    let id = TexId::from_raw;
    let mut legend = |light: bool| {
        let set = faces.all("menu legend", quick_legend_faces(footer_ink(light)).into());
        std::array::from_fn(|i| (set[i].0, set[i].1))
    };
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: vec![[(id(1), 200, 40); 2]; QuickRow::ALL.len()],
        label_cuts: Vec::new(),
        pointer: (id(2), 32, 48),
        values: vec![[(id(3), 60, 40); 2]; QuickValue::ALL.len()],
        legend: legend(false),
        legend_light: legend(true),
        descriptions: [(id(4), 300, 44); 2],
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
            &[QuickRow::System, QuickRow::Nickname][..],
            &[QuickRow::Network, QuickRow::Romm, QuickRow::RommServer],
            &[QuickRow::Network, QuickRow::Ra, QuickRow::RaSignIn],
            &[QuickRow::Network, QuickRow::Sync, QuickRow::SyncJoin],
        ] {
            let row = path[path.len() - 1];
            for help in [false, true] {
                let (_d, mut a) = booted(look);
                connect(&mut a);
                // RomM is a feature of its own, and the nickname has no row on the RG DS+.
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
                let tex = keyboard_faces(kb, a.canvas()).upload(|f| {
                    n += 1;
                    let face = UndoFace {
                        rgba: f.rgba.clone(),
                        w: f.w,
                        h: f.h,
                    };
                    faces.up(format!("keyboard {n}"), face)
                });
                a.set_keyboard_tex(Some(tex));
                wait(&mut a, 800);
                let mut foot = faces.drawn(&a);
                for i in foot
                    .iter()
                    .filter(|i| i.left < 0.0 || i.right > look.w as f32)
                {
                    wrong.push(format!("{row:?}, help {help}: off the screen: {i:?}"));
                }
                foot.retain(|i| i.top >= 480.0 - MOUTH_H);
                let found = overflows(&foot, look, Some(MOUTH_W / 2.0));
                wrong.extend(
                    found
                        .into_iter()
                        .map(|e| format!("{row:?}, help {help}: {e}")),
                );
                if foot.iter().any(|i| i.name.starts_with("menu legend")) {
                    wrong.push(format!("{row:?}, help {help}: the menu's footer shows"));
                }
            }
        }
        let rows = 2 + usize::from(cfg!(feature = "romm")) + usize::from(!cfg!(feature = "nds"));
        assert_eq!(measured, 2 * rows, "a keyboard was not measured");
        wrong
    });
}

#[test]
fn the_colour_code_names_two_buttons_clear_of_the_slot() {
    in_every_look(|look| {
        let (_d, mut a) = booted(look);
        let mut faces = Faces::default();
        for (legend, glyph, word) in LEGENDS {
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
        if names != ["Back", "Reset"] {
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
