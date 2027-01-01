//! The order of the tracks: the tape's or a drawn one, and what comes after the last.

use std::sync::Arc;

use slot::music::playlist::{Playlist, Repeat};
use slot_store::music::{Album, Track};

fn tape(n: usize) -> Arc<Album> {
    let track = |i: usize| Track { path: format!("{i}.wav").into(), file: format!("{i}.wav"), title: i.to_string() };
    let (name, artist) = ("Album".to_string(), String::new());
    Arc::new(Album { dir: "Album".into(), name, artist, tracks: (0..n).map(track).collect() })
}

/// The tracks from the one it is on, once round.
fn round(list: &mut Playlist) -> Vec<usize> {
    (0..list.album.tracks.len())
        .map(|_| {
            let at = list.at();
            list.step(1);
            at
        })
        .collect()
}

#[test]
fn drawn_each_track_comes_once_after_the_one_that_plays() {
    let mut seen = std::collections::HashSet::new();
    for seed in 0..50 {
        let mut list = Playlist::new(tape(12), 5);
        list.shuffle(Some(seed));
        assert_eq!(list.at(), 5, "the one that plays goes on");
        let order = round(&mut list);
        let mut all = order.clone();
        all.sort();
        assert_eq!(all, (0..12).collect::<Vec<_>>());
        assert_eq!(list.at(), 5, "round");
        seen.insert(order);
        // Back is the way it came.
        list.step(1);
        let next = list.at();
        list.step(1);
        list.step(-1);
        assert_eq!(list.at(), next);
        list.shuffle(None);
        assert_eq!((list.at(), round(&mut list)[1]), (next, (next + 1) % 12), "the tape's again");
    }
    assert!(seen.len() > 45, "{} orders", seen.len());
    // Any track can be the next one.
    let nexts: std::collections::HashSet<_> = seen.iter().map(|o| o[1]).collect();
    assert_eq!(nexts.len(), 11);
}

#[test]
fn a_short_tape_can_be_drawn_too() {
    for n in 1..=3 {
        for at in 0..n {
            let mut list = Playlist::new(tape(n), at);
            list.shuffle(Some(9));
            assert_eq!(list.at(), at);
            let mut all = round(&mut list);
            all.sort();
            assert_eq!(all, (0..n).collect::<Vec<_>>());
        }
    }
}

#[test]
fn after_the_last_it_stops_or_goes_round_or_stays() {
    let after = |at, repeat, passed| {
        let mut list = Playlist::new(tape(3), at);
        let on = list.go_on(repeat, passed);
        (list.at(), on)
    };
    assert_eq!(after(0, Repeat::Off, false), (1, true));
    assert_eq!(after(2, Repeat::Off, false), (0, false));
    assert_eq!(after(2, Repeat::All, false), (0, true));
    assert_eq!(after(1, Repeat::One, false), (1, true));
    // A file that can't be read is not tried for ever.
    assert_eq!(after(1, Repeat::One, true), (2, true));
    // Drawn, it stops once each has been played.
    let mut list = Playlist::new(tape(4), 2);
    list.shuffle(Some(3));
    let played = 1 + (0..10).take_while(|_| list.go_on(Repeat::Off, false)).count();
    assert_eq!((played, list.at()), (4, 2));
}

#[test]
fn it_gives_up_after_three_or_after_the_whole_tape() {
    for (n, want) in [(1, vec![false]), (2, vec![true, false]), (5, vec![true, true, false])] {
        let mut list = Playlist::new(tape(n), 0);
        assert_eq!(want.iter().map(|_| list.unreadable()).collect::<Vec<_>>(), want, "{n}");
        list.read();
        assert_eq!(list.unreadable(), n > 1, "one that plays starts the count again");
    }
}
