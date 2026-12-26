use slot_store::{initial, sort_key};

#[test]
fn titles_file_digits_first_then_a_to_z_whatever_their_case() {
    let mut names = vec![
        "Zebra",
        "apple",
        "3D Pinball",
        "Metroid",
        "1943",
        "banana",
        "Apotris",
    ];
    names.sort_by_key(|n| sort_key(n));
    assert_eq!(
        names,
        vec![
            "1943",
            "3D Pinball",
            "Apotris",
            "apple",
            "banana",
            "Metroid",
            "Zebra"
        ]
    );
}

#[test]
fn a_title_led_by_punctuation_files_last() {
    let mut names = vec!["[BIOS] Test", "Apotris", "1943"];
    names.sort_by_key(|n| sort_key(n));
    assert_eq!(names, vec!["1943", "Apotris", "[BIOS] Test"]);
}

#[test]
fn digits_and_punctuation_share_one_stop() {
    assert_eq!(initial("1943"), '#');
    assert_eq!(initial("3D Pinball"), '#');
    assert_eq!(initial("[BIOS] Test"), '#');
    assert_eq!(initial("apple"), 'A');
    assert_eq!(initial("Apotris"), 'A');
    assert_eq!(initial("  Metroid"), 'M', "leading space hid the letter");
}

use slot_store::{Cart, Platform};
use slot_ui::Shelf;

fn shelf_of(names: &[&str]) -> Shelf {
    Shelf::new(
        names
            .iter()
            .map(|n| Cart {
                platform: Platform::Gba,
                stem: (*n).to_string(),
                rom: format!("Games/GBA/{n}.gba").into(),
                label: None,
                code: String::new(),
                shell: None,
                title: n.to_uppercase(),
                tags: Vec::new(),
            })
            .collect(),
    )
}

const ROW: [&str; 7] = [
    "1943",
    "Apotris",
    "Advance Wars",
    "Metroid",
    "Mario Kart",
    "Zelda",
    "Zzz",
];

#[test]
fn down_crosses_to_the_next_letter() {
    let mut s = shelf_of(&ROW);
    assert_eq!(s.index, 0);
    s.jump_next_letter();
    assert_eq!(s.carts[s.index].stem, "Apotris");
    s.jump_next_letter();
    assert_eq!(s.carts[s.index].stem, "Metroid");
    s.jump_next_letter();
    assert_eq!(s.carts[s.index].stem, "Zelda");
}

#[test]
fn up_lands_on_the_start_of_the_letter_before_leaving_it() {
    let mut s = shelf_of(&ROW);
    s.select(4);
    s.jump_prev_letter();
    assert_eq!(s.carts[s.index].stem, "Metroid", "it left the Ms too early");
    s.jump_prev_letter();
    assert_eq!(s.carts[s.index].stem, "Apotris");
}

#[test]
fn the_letters_wrap_at_both_ends() {
    let mut s = shelf_of(&ROW);
    s.select(5);
    s.jump_next_letter();
    assert_eq!(
        s.carts[s.index].stem, "1943",
        "the end did not loop forward"
    );

    s.select(0);
    s.jump_prev_letter();
    assert_eq!(
        s.carts[s.index].stem, "Zelda",
        "the start did not loop back"
    );
}

#[test]
fn a_wrap_travels_the_way_the_press_asked() {
    let mut s = shelf_of(&ROW);
    s.select(5);
    let before = s.scroll_target();
    s.jump_next_letter();
    assert!(
        s.scroll_target() > before,
        "Down at the end turned round instead of carrying on forwards"
    );

    s.select(0);
    let before = s.scroll_target();
    s.jump_prev_letter();
    assert!(
        s.scroll_target() < before,
        "Up at the start turned round instead of carrying on backwards"
    );
}

#[test]
fn a_row_of_one_letter_stays_put() {
    let mut s = shelf_of(&["Metroid", "Mario Kart"]);
    s.jump_next_letter();
    assert_eq!(
        s.carts[s.index].stem, "Metroid",
        "it moved within one letter"
    );
    s.jump_prev_letter();
    assert_eq!(s.carts[s.index].stem, "Metroid");
}

/// `ROW` after three games were played: they come first, whatever their letter.
fn played_first() -> Shelf {
    let mut s = shelf_of(&ROW);
    s.reorder(&[5, 3, 0, 1, 2, 4, 6]);
    s.group_played(3);
    s
}

#[test]
fn a_new_order_keeps_the_game_at_the_centre_and_its_marks() {
    let mut s = shelf_of(&ROW);
    s.select(4);
    s.mark_finished(|c| c.stem == "Zelda");
    s.set_face(5, slot_gfx::TexId::from_raw(7));
    s.reorder(&[5, 3, 0, 1, 2, 4, 6]);
    assert_eq!((s.index, s.scroll), (5, 5.0));
    assert_eq!(s.carts[s.index].stem, "Mario Kart");
    assert_eq!(s.carts[0].stem, "Zelda");
    assert_eq!(s.face(0), Some(slot_gfx::TexId::from_raw(7)));
    assert_eq!((s.face(5), s.finished_count()), (None, 1));
}

#[test]
fn down_leaves_the_played_games_in_one_go_then_goes_by_letter() {
    let mut s = played_first();
    s.select(0);
    let seen = [(); 4].map(|()| {
        s.jump_next_letter();
        s.carts[s.index].stem.clone()
    });
    assert_eq!(seen, ["Apotris", "Mario Kart", "Zzz", "Zelda"]);
}

#[test]
fn up_comes_back_to_the_first_played_game() {
    let mut s = played_first();
    s.select(4);
    let seen = [(); 3].map(|()| {
        s.jump_prev_letter();
        s.carts[s.index].stem.clone()
    });
    assert_eq!(seen, ["Apotris", "Zelda", "Zzz"]);
}
