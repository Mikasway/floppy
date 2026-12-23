//! In the pixel style the Studio and the update's offers are drawn at their own size, on whole
//! pixels, on both screens and in both languages. Its own process: the style and the language are
//! switches for all of it.

mod common;

use std::sync::{Mutex, PoisonError};

use common::{app_booting_at, connect, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{UpdateCart, UpdateScene};
use slot::studio::{LabelKind, Screen, Studio, Target};
use slot::studio_view::{layout, view, Item, Style};
use slot::update::{Kind, Release, UpdateEvent, UpdateJob, UpdateJobs};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Cart, Platform, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{Draw, QuickRow, TexId, MENU_PAD};

static STYLE: Mutex<()> = Mutex::new(());

const PLATFORMS: [Platform; 12] = [
    Platform::Gba,
    Platform::Gb,
    Platform::Gbc,
    Platform::Nes,
    Platform::Snes,
    Platform::Md,
    Platform::Sms,
    Platform::Gg,
    Platform::NeoGeo,
    Platform::Ps1,
    Platform::Psp,
    Platform::Gbav,
];

fn whole(v: f32) -> bool {
    (v - v.round()).abs() < 0.001
}

fn studio(platform: Platform) -> Studio {
    let cart = Cart {
        platform,
        stem: "Probe".into(),
        rom: "Games/Probe.rom".into(),
        label: None,
        title: "PROBE".into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    Studio::new(cart, true)
}

#[test]
fn the_studio_draws_every_word_and_dot_whole() {
    let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(true);
    let mut bad = std::collections::BTreeSet::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for w in [640.0f32, 720.0] {
            for platform in PLATFORMS {
                let mut s = studio(platform);
                // Every row a cart can have, the label's colour with them: the longest name.
                s.wearing = LabelKind::Logo;
                let mut screens: Vec<Screen> =
                    (0..s.rows().len()).map(|row| Screen::List { row }).collect();
                let chips = slot_ui::palette::chip_grid(0.0, 0.0).len();
                screens.extend((0..chips).map(|at| Screen::Chips { target: Target::Shell, at }));
                for screen in screens {
                    s.screen = screen;
                    for item in view(&s, w).items {
                        let at = format!("{w} {platform:?}");
                        match item {
                            Item::Text { text, style, x, y, scale, .. } => {
                                if scale != 1.0 || !whole(y) {
                                    bad.insert(format!("{at}: {text} x{scale:.3} at y {y}"));
                                }
                                let listed = matches!(screen, Screen::List { .. });
                                if listed && matches!(style, Style::Heading | Style::ChosenHeading) {
                                    let ink = slot_ui::heading_face(&text).w - 2 * MENU_PAD;
                                    let (left, right) = (x - ink as f32 / 2.0, x + ink as f32 / 2.0);
                                    if left < layout(w, platform).edge || right > w {
                                        bad.insert(format!("{at}: {text} runs out of its room"));
                                    }
                                }
                            }
                            Item::Chip { x, y, .. } if !whole(x) || !whole(y) => {
                                bad.insert(format!("{at}: a chip at {x},{y}"));
                            }
                            Item::Dot { size, .. } => {
                                bad.insert(format!("{at}: a dot {size} px of a bigger disc"));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    set_lang(Lang::En);
    set_pixel(false);
    assert!(bad.is_empty(), "{} not whole:\n{}", bad.len(), bad.into_iter().collect::<Vec<_>>().join("\n"));
}

struct Offers(Vec<UpdateEvent>);

impl UpdateJobs for Offers {
    fn ask(&mut self, _: UpdateJob) {}

    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.pop()
    }

    fn cancel(&mut self) -> bool {
        true
    }
}

fn offer(kind: Kind) -> Release {
    Release {
        kind,
        running: "1.0.0".into(),
        version: "99.0.0".into(),
        url: "https://example.invalid/slot.zip".into(),
        sha256: [0; 32],
        size: 8_000,
    }
}

#[test]
fn both_updates_are_offered_at_their_own_size() {
    let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);
    for panel in [(640, 480), (720, 480)] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let state = SlotState { clock_set: true, pixel_ui: true, ..SlotState::default() };
        write_slot_state(d.path(), &state).unwrap();
        std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
        let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.set_panel(panel);
        assert!(slot_ui::text::pixel());
        connect(&mut a);
        let press = |a: &mut slot::app::App, btn: Btn| {
            a.apply(Action::GbaDown(btn));
            a.apply(Action::GbaUp(btn));
        };
        a.apply(Action::QuickMenu);
        while a.quick_menu() != Some(QuickRow::System) {
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::A);
        while a.quick_menu() != Some(QuickRow::CheckUpdates) {
            press(&mut a, Btn::Down);
        }
        let marks = [TexId::from_raw(9001), TexId::from_raw(9002)];
        let cart = |tex| UpdateCart { cart: tex, interior: tex, face: tex };
        a.set_update_scene(UpdateScene {
            carts: marks.map(cart),
            chip: TexId::from_raw(9003),
            board: TexId::from_raw(9004),
            logo: (TexId::from_raw(9005), 480, 320),
            logo_ground: [0.0, 0.0, 0.0, 1.0],
        });
        let found = UpdateEvent::Available(vec![offer(Kind::Slot), offer(Kind::BaseOs)]);
        a.set_update_jobs(Box::new(Offers(vec![found])));
        press(&mut a, Btn::A);
        for _ in 0..60 {
            a.tick_ms(a.now() + 25);
        }
        let mut draws = Vec::new();
        a.draw(&mut draws);
        let shown: Vec<_> = draws
            .iter()
            .filter_map(|d| match *d {
                Draw::Tex { x, y, w, h, tex, .. } if marks.contains(&tex) => Some((tex, [x, y, w, h])),
                Draw::Turned { x, y, w, h, tex, .. } if marks.contains(&tex) => Some((tex, [x, y, w, h])),
                _ => None,
            })
            .collect();
        assert_eq!(shown.len(), 2, "{panel:?}: {shown:?}");
        let ink = [slot_ui::update_cart_ink(), slot_ui::baseos_cart_ink()];
        for (_, [x, y, w, h]) in &shown {
            assert_eq!((*w, *h), (slot_ui::CART_W as f32, slot_ui::CART_H as f32), "{panel:?}");
            assert!(whole(*x) && whole(*y), "{panel:?}: at {x},{y}");
        }
        let seen: Vec<(f32, f32)> = shown
            .iter()
            .map(|(tex, [x, _, w, _])| {
                let [from, to] = ink[usize::from(*tex == marks[1])];
                (x + w * from, x + w * to)
            })
            .collect();
        assert!(seen[1].0 - seen[0].1 >= 24.0, "{panel:?}: the marks touch: {seen:?}");
        assert!(seen[0].0 >= 16.0 && seen[1].1 <= panel.0 as f32 - 16.0, "{panel:?}: {seen:?}");
    }
    set_pixel(false);
}
