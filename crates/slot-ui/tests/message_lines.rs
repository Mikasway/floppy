//! A question's lines hold in the messages' frame on the narrowest screen, whatever they say.
//! On its own: the style is the process's.

use slot_ui::text::set_pixel;
use slot_ui::{message_detail_face, message_title_face, FRAME_MARGIN, FRAME_SIDE, MENU_PAD};

#[test]
fn a_line_too_wide_for_the_frame_is_set_on_two() {
    set_pixel(true);
    let room = 640.0 - 2.0 * (FRAME_MARGIN + FRAME_SIDE);
    for said in [
        "Chaque raccourci reprend sa valeur par défaut.",
        "Chaque touche d'étagère reprend sa valeur par défaut.",
        "Plug in before updating BaseOS. A installs anyway.",
        "Oublier WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW ?",
    ] {
        for (face, h) in [(message_title_face(said), 40), (message_detail_face(said), 28)] {
            let ink = face.w - 2 * MENU_PAD;
            assert!(ink as f32 <= room, "{said}: {ink} px of {room}");
            assert_eq!(face.h, 2 * h, "{said}: not on two lines");
        }
    }
    // Cut with an ellipsis rather than dropped: the name's start and the question mark stay.
    let name = "W".repeat(32);
    for (long, cut) in [
        (format!("Oublier {name} ?"), format!("Oublier {}... ?", "W".repeat(24))),
        (format!("Forget {name}?"), format!("Forget {}...?", "W".repeat(24))),
    ] {
        let kept = (15..32).rev().find(|n| {
            let said = cut.replace(&"W".repeat(24), &"W".repeat(*n));
            message_title_face(&long).rgba == message_title_face(&said).rgba
        });
        assert!(kept.is_some(), "{long}: cut some other way");
    }
    let endless = "refused because ".repeat(5_000);
    assert_eq!(message_detail_face(&endless).h, 56, "a reason with no end");
    assert_eq!(message_detail_face("Rien n'a changé.").h, 28, "a short line is left alone");
    set_pixel(false);
    let long = "Chaque touche d'étagère reprend sa valeur par défaut.";
    assert_eq!(message_detail_face(long).h, 28, "the normal style changed");
}
