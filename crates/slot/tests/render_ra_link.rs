//! Joining RetroArch as it is drawn over a game: the choice, the search, the address, a refusal,
//! in both languages, both themes and both widths. On its own: the language is the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::{App, GameMenu, LinkRow};
use slot::link_kind::LinkKind;
use slot::link_screen::{LinkSprites, Sprite};
use slot::link_start::{LinkFail, LinkStep};
use slot::ra_link::RaFail;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Core, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{
    footer_ink, keyboard_faces, link_art, link_button_legends, menu_detail_face, menu_face, CartFace, UndoFace,
};

fn wear(a: &mut App, r: &mut Raster) {
    let art = link_art();
    let mut put = |f: CartFace| Sprite { w: f.w, h: f.h, tex: r.tex(f.w, f.h, f.rgba) };
    a.set_link_sprites(LinkSprites {
        port: put(art.port),
        plug_host: put(art.plug_host),
        plug_join: put(art.plug_join),
        adapter: put(art.adapter),
        arcs_right: art.arcs_right.map(&mut put),
        arcs_left: art.arcs_left.map(&mut put),
        clicks: put(art.clicks),
        arrow_left: put(art.arrow_left),
        arrow_right: put(art.arrow_right),
    });
    let mut face = |f: UndoFace| up(r, f);
    a.set_link_menu_faces(LinkRow::ALL.map(|row| face(menu_face(row.text()))).into());
    a.set_friend_faces(slot::app::friend_lines().map(|l| face(menu_detail_face(l))).collect());
    a.set_link_step_faces(LinkStep::ALL.map(|s| face(menu_face(s.line()))).into());
    a.set_link_fail_faces(
        LinkFail::SHOWN.map(|f| face(menu_face(f.line(LinkKind::Cable)))).into(),
        LinkFail::SHOWN.map(|f| f.hint().map(|h| face(menu_detail_face(h)))).into(),
    );
    let legends = link_button_legends(footer_ink(false)).into_iter().map(face);
    a.set_link_legend_faces(legends.map(|(tex, w, _)| (tex, w)).collect());
}

fn check(lang: Lang, light: bool, panel: (u32, u32)) {
    let tongue = if lang == Lang::Fr { "fr" } else { "en" };
    let what = format!("{tongue}-{}-{}", if light { "light" } else { "dark" }, panel.0);
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    common::write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE");
    let state = SlotState {
        clock_set: true,
        language_picked: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.apply(Action::Insert);
    a.set_core(Core::Gpsp);
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.set_panel(panel);
    a.set_wifi(slot::wifi::Wifi::inline(Box::new(slot::wifi::Fake::joined())));
    let tries = Arc::new(AtomicUsize::new(0));
    a.set_ra_host(Arc::new(|_, _, cancel| {
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(LinkFail::Cancelled)
    }));
    a.set_ra_reach(Arc::new(move |_, _, _, _| {
        Err(match tries.fetch_add(1, Ordering::SeqCst) {
            0 => RaFail::Absent,
            _ => RaFail::Version,
        })
    }));
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    wear(&mut a, &mut r);
    let fixture_hint = up(&mut r, menu_detail_face("192.168.1.42:55435"));
    let mut shot = |a: &mut App, name: &str| {
        let keys = a.keyboard().map(|kb| {
            keyboard_faces(kb, a.canvas(), a.light()).upload(|f| r.tex(f.w, f.h, f.rgba.clone()))
        });
        a.set_keyboard_tex(keys);
        let mut out = Vec::new();
        a.draw(&mut out);
        let px = shoot(&mut r, &out, size);
        save_png(&px, size, &format!("ra-{name}-{what}"));
        px
    };
    let settle = |a: &mut App| {
        for _ in 0..2000 {
            a.update(0.1);
            if !matches!(a.game_menu(), Some(GameMenu::Working { .. })) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("the search never ended");
    };

    a.apply(Action::GameMenu);
    a.apply(Action::GbaDown(Btn::Right));
    let join = shot(&mut a, "0-join");
    a.apply(Action::GbaDown(Btn::Right));
    let pick = shot(&mut a, "1-pick");
    assert!(join != pick, "{what}: RetroArch looks like Join");
    a.apply(Action::GbaDown(Btn::A));
    let looking = shot(&mut a, "2-looking");
    assert!(looking != pick, "{what}: the search does not show");
    settle(&mut a);
    assert!(a.keyboard().is_some(), "{what}: no keyboard");
    let keys = shot(&mut a, "3-address");
    assert!(keys != pick, "{what}: the keyboard stays behind the link screen");
    a.apply(Action::GbaDown(Btn::Y));
    a.apply(Action::GbaDown(Btn::A));
    settle(&mut a);
    assert!(matches!(a.game_menu(), Some(GameMenu::Failed { .. })), "{what}: {:?}", a.game_menu());
    a.update(1.0);
    shot(&mut a, "4-refused");
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GameMenu);
    a.apply(Action::GbaDown(Btn::Right));
    assert_eq!(a.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArchHost)));
    shot(&mut a, "5-host-choice");
    a.apply(Action::GbaDown(Btn::A));
    let address = (0..1000).find_map(|_| {
        a.update(0.01);
        std::thread::sleep(Duration::from_millis(2));
        a.ra_host_address()
    }).expect("address while listening");
    assert_eq!(address.to_string(), "192.168.1.42:55435");
    a.set_ra_host_face(Some(fixture_hint));
    shot(&mut a, "6-host-wait");
    a.apply(Action::GbaDown(Btn::B));
    assert!(a.ra_host_address().is_none());
    a.set_ra_host(Arc::new(|_, _, _| Err(LinkFail::GuestGame)));
    a.apply(Action::GameMenu);
    assert_eq!(a.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArchHost)));
    a.apply(Action::GbaDown(Btn::A));
    settle(&mut a);
    assert!(matches!(a.game_menu(), Some(GameMenu::Failed {
        role: LinkRow::RetroArchHost, fail: LinkFail::GuestGame, ..
    })));
    a.update(1.0);
    shot(&mut a, "7-host-refused");
    a.apply(Action::GbaDown(Btn::A));

    let friend = d.path().join(slot::friend_address::FILE);
    std::fs::create_dir_all(friend.parent().unwrap()).unwrap();
    std::fs::write(&friend, "100.64.1.20").unwrap();
    a.apply(Action::GameMenu);
    a.apply(Action::GbaDown(Btn::Right));
    assert_eq!(a.game_menu(), Some(GameMenu::Pick(LinkRow::Friend)));
    shot(&mut a, "8-friend");
    a.apply(Action::GbaDown(Btn::B));
    std::fs::write(&friend, "8.8.8.8").unwrap();
    a.apply(Action::GameMenu);
    a.apply(Action::GbaDown(Btn::Left));
    a.apply(Action::GbaDown(Btn::Left));
    assert_eq!(a.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArch)));
    let why = shot(&mut a, "9-friend-refused");
    assert!(why != pick, "{what}: nothing says why there is no friend");
}

#[test]
fn joining_retroarch_shows_each_of_its_screens() {
    for lang in [Lang::En, Lang::Fr] {
        std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
        for light in [false, true] {
            for panel in [(640, 480), (720, 480)] {
                check(lang, light, panel);
            }
        }
    }
}
