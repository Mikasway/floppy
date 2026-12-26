//! What becomes of a save when the server has one too, line by line.

use slot::romm::save_api::Version;
use slot::romm::save_book::Agreed;
use slot::romm::save_choice::{choose, look, Choice, Here, Look};
use slot::save_shelter::print;

/// 2026-01-01.
const JAN: u64 = 1_767_225_600;
const DAY: u64 = 86_400;
const NOW: u64 = JAN + 30 * DAY;

fn full(v: u8) -> Vec<u8> {
    (0..2048u32).map(|i| (i % 251) as u8 ^ v).collect()
}

fn here(sav: &[u8], at: u64) -> Here<'_> {
    let md5 = slot_achievements::md5_hex(sav);
    Here {
        sav,
        print: print(sav),
        md5,
        at,
    }
}

fn there(id: u64, sav: &[u8], at: u64) -> Version {
    let (size, md5) = (sav.len() as u64, slot_achievements::md5_hex(sav));
    Version { id, size, md5, at }
}

fn agreed(sav: &[u8], save_id: u64) -> Agreed {
    Agreed {
        print: print(sav),
        save_id,
    }
}

#[test]
fn nothing_changed_on_either_side() {
    let (old, a) = (full(1), agreed(&full(1), 5));
    let (h, t) = (here(&old, JAN), there(5, &old, JAN));
    assert_eq!(look(Some(&a), Some(&h), Some(&t)), Look::Nothing);
    // Its version was taken off the server: it is not put back there.
    assert_eq!(look(Some(&a), Some(&h), None), Look::Nothing);
    assert_eq!(look(None, None, None), Look::Nothing);
}

#[test]
fn changed_here_only_is_sent() {
    let (old, new) = (full(1), full(2));
    let (a, h, t) = (agreed(&old, 5), here(&new, JAN), there(5, &old, NOW));
    assert_eq!(look(Some(&a), Some(&h), Some(&t)), Look::Send);
    assert_eq!(look(Some(&a), Some(&h), None), Look::Send);
    assert_eq!(look(None, Some(&h), None), Look::Send);
}

#[test]
fn a_save_taken_off_this_card_does_not_come_back_by_itself() {
    let old = full(1);
    let (a, t) = (agreed(&old, 5), there(5, &old, JAN));
    assert_eq!(look(Some(&a), None, Some(&t)), Look::Nothing);
}

#[test]
fn new_on_the_server_only_is_received() {
    let (old, new) = (full(1), full(2));
    let a = agreed(&old, 5);
    let t = there(6, &new, JAN);
    // Dated later here than there: only its content says whether it changed.
    let h = here(&old, NOW);
    assert_eq!(look(Some(&a), Some(&h), Some(&t)), Look::Fetch);
    assert_eq!(choose(Some(&a), Some(&h), &t, &new, NOW), Choice::Take);
    for a in [None, Some(&a)] {
        assert_eq!(look(a, None, Some(&t)), Look::Fetch);
        assert_eq!(choose(a, None, &t, &new, NOW), Choice::Take);
    }
    // The same version, with something else in it.
    let t = there(5, &new, JAN);
    assert_eq!(look(Some(&a), Some(&h), Some(&t)), Look::Fetch);
}

#[test]
fn the_same_on_both_sides_is_agreed_on() {
    let new = full(2);
    let (h, t) = (here(&new, JAN), there(6, &new, NOW));
    assert_eq!(look(None, Some(&h), Some(&t)), Look::Agreed);
    assert_eq!(
        look(Some(&agreed(&full(1), 5)), Some(&h), Some(&t)),
        Look::Agreed
    );
    assert_eq!(
        look(Some(&agreed(&new, 5)), Some(&h), Some(&t)),
        Look::Agreed
    );
}

#[test]
fn changed_on_both_sides_the_later_is_played() {
    let (old, mine, new) = (full(1), full(2), full(3));
    for a in [None, Some(&agreed(&old, 5))] {
        for (at, then, want) in [
            (JAN, JAN + 1, Choice::Take),
            (JAN + 1, JAN, Choice::Keep),
            (JAN, JAN, Choice::Keep),
        ] {
            let (h, t) = (here(&mine, at), there(6, &new, then));
            assert_eq!(look(a, Some(&h), Some(&t)), Look::Fetch);
            assert_eq!(choose(a, Some(&h), &t, &new, NOW), want, "{at} {then}");
        }
    }
}

#[test]
fn a_blank_or_cut_save_never_replaces_a_full_one() {
    let old = full(1);
    let h = here(&old, JAN);
    let cut = &old[..1024];
    for a in [None, Some(&agreed(&old, 5))] {
        for bad in [&[0; 2048][..], &[0xff; 2048], &[], cut] {
            let t = there(6, bad, NOW);
            assert_eq!(choose(a, Some(&h), &t, bad, NOW), Choice::Send);
        }
    }
    let t = there(6, &[0; 2048], NOW);
    assert_eq!(choose(None, None, &t, &[0; 2048], NOW), Choice::Nothing);
}

#[test]
fn a_false_date_never_wins() {
    let (mine, new) = (full(2), full(3));
    let choice = |at, then| {
        let (h, t) = (here(&mine, at), there(6, &new, then));
        choose(None, Some(&h), &t, &new, NOW)
    };
    // 2024-01-01, less a second.
    let early = 1_704_067_199;
    let late = NOW + 2 * DAY;
    for lie in [0, early, late, u64::MAX] {
        assert_eq!(choice(lie, JAN), Choice::Take, "here {lie}");
        assert_eq!(choice(JAN, lie), Choice::Keep, "there {lie}");
        // Neither is known: what is here stays.
        assert_eq!(choice(lie, lie), Choice::Keep, "both {lie}");
    }
    // Two false dates are not compared.
    assert_eq!(choice(0, early), Choice::Keep);
    assert_eq!(choice(JAN, early + 1), Choice::Keep);
    assert_eq!(choice(early + 1, JAN), Choice::Take);
}
