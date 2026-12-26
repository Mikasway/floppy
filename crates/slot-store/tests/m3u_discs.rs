mod common;

use common::tmp_root;
use slot_store::{check_card, scan, CardCheck, Platform, Visibility};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn put(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("file has a parent")).expect("create dir");
    std::fs::write(path, body).expect("write file");
}

fn ps1_stems(root: &Path) -> Vec<String> {
    scan(root)
        .unwrap()
        .into_iter()
        .filter(|cart| cart.platform == Platform::Ps1)
        .map(|cart| cart.stem)
        .collect()
}

#[test]
fn a_multi_disc_game_shows_only_its_m3u() {
    let d = tmp_root();
    put(
        d.path(),
        "Games/PS1/Jeu.m3u",
        b"Jeu (Disc 1).cue\r\nJeu (Disc 2).cue\r\n",
    );
    put(d.path(), "Games/PS1/Jeu (Disc 1).cue", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 2).cue", b"");
    put(d.path(), "Games/PS1/Seul.chd", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu", "Seul"]);
}

#[test]
fn comments_blank_lines_and_a_byte_order_mark_are_read_past() {
    let d = tmp_root();
    put(
        d.path(),
        "Games/PS1/Jeu.m3u",
        "\u{feff}#EXTM3U\n\n  Jeu (Disc 1).chd  \n# Jeu (Disc 2).chd\n".as_bytes(),
    );
    put(d.path(), "Games/PS1/Jeu (Disc 1).chd", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 2).chd", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu", "Jeu (Disc 2)"]);
}

#[test]
fn discs_in_a_subfolder_are_not_listed_and_hide_nothing_else() {
    let d = tmp_root();
    put(
        d.path(),
        "Games/PS1/Jeu.m3u",
        b"CD/Jeu (Disc 1).cue\nCD\\Jeu (Disc 2).cue\n",
    );
    put(d.path(), "Games/PS1/CD/Jeu (Disc 1).cue", b"");
    put(d.path(), "Games/PS1/CD/Jeu (Disc 2).cue", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 1).cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu", "Jeu (Disc 1)"]);
}

#[test]
fn a_path_that_climbs_out_or_is_absolute_hides_nothing() {
    let d = tmp_root();
    put(
        d.path(),
        "Games/PS1/Jeu.m3u",
        b"../PS1/Autre.cue\n/Games/PS1/Autre.cue\nC:\\Autre.cue\n./Autre.cue\n",
    );
    put(d.path(), "Games/PS1/Autre.cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Autre", "Jeu"]);
}

#[test]
fn an_m3u_never_hides_another_m3u_or_itself() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Jeu.m3u", b"Jeu.m3u\nAutre.m3u\n");
    put(d.path(), "Games/PS1/Autre.m3u", b"");
    assert_eq!(ps1_stems(d.path()), ["Autre", "Jeu"]);
}

#[test]
fn a_missing_disc_or_an_unreadable_m3u_hides_nothing_else() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Jeu.m3u", b"Absent (Disc 1).cue\n");
    put(d.path(), "Games/PS1/Binaire.m3u", &[0xff, 0xfe, 0x00, 0x80, b'\n']);
    put(d.path(), "Games/PS1/Vide.m3u", b"");
    put(d.path(), "Games/PS1/Autre.cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Autre", "Binaire", "Jeu", "Vide"]);
}

#[test]
fn only_the_head_of_a_huge_m3u_is_read() {
    let d = tmp_root();
    let mut body = vec![b'#'; 1 << 20];
    body.extend_from_slice(b"\nLoin.cue\n");
    put(d.path(), "Games/PS1/Gros.m3u", &body);
    put(d.path(), "Games/PS1/Loin.cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Gros", "Loin"]);
}

#[cfg(unix)]
#[test]
fn a_pipe_named_m3u_does_not_freeze_the_scan() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Autre.cue", b"");
    let fifo = std::ffi::CString::new(
        d.path().join("Games/PS1/Tuyau.m3u").to_str().expect("utf-8 path"),
    )
    .expect("no nul");
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0, "mkfifo");
    assert_eq!(ps1_stems(d.path()), ["Autre"]);
}

#[test]
fn a_hidden_m3u_hides_no_disc() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/.Jeu.m3u", b"Jeu (Disc 1).cue\nJeu (Disc 2).cue\n");
    put(d.path(), "Games/PS1/Jeu (Disc 1).cue", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 2).cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu (Disc 1)", "Jeu (Disc 2)"]);
}

#[test]
fn a_playlist_whose_first_disc_is_missing_hides_nothing() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Jeu.m3u", b"Jeu (Disc 1).cue\nJeu (Disc 2).cue\n");
    put(d.path(), "Games/PS1/Jeu (Disc 2).cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu", "Jeu (Disc 2)"]);
}

#[test]
fn a_disc_is_matched_whatever_its_case_and_its_label() {
    let d = tmp_root();
    put(
        d.path(),
        "Games/PS1/Jeu.m3u",
        b"Jeu (Disc 1).chd|Disque 1\njeu (disc 2).chd\nJeu (Disc 3).sbi\n",
    );
    put(d.path(), "Games/PS1/Jeu (Disc 1).chd", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 2).chd", b"");
    assert_eq!(ps1_stems(d.path()), ["Jeu"]);
}

#[test]
fn a_playlist_that_starts_with_another_playlist_hides_nothing() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Jeu.m3u", b"Autre.m3u\nJeu (Disc 2).cue\n");
    put(d.path(), "Games/PS1/Autre.m3u", b"");
    put(d.path(), "Games/PS1/Jeu (Disc 2).cue", b"");
    assert_eq!(ps1_stems(d.path()), ["Autre", "Jeu", "Jeu (Disc 2)"]);
}

/// The PS1 shelf, once the check of the card is seen to count the same games.
fn shelf_and_check(root: &Path) -> Vec<String> {
    let stems = ps1_stems(root);
    match check_card(root, &Visibility::default(), &AtomicBool::new(false), &mut |_, _| {}) {
        CardCheck::Done(report) => assert_eq!(report.games, stems.len(), "{stems:?}"),
        other => panic!("{other:?}"),
    }
    stems
}

#[test]
fn an_accented_disc_is_matched_whatever_its_case() {
    for (listed, there) in [
        ("ÉPÉE (DISC 2).CHD", "Épée (Disc 2).chd"),
        ("Épée (Disc 2).chd", "ÉPÉE (DISC 2).CHD"),
    ] {
        let d = tmp_root();
        put(d.path(), "Games/PS1/Jeu.m3u", format!("1.chd\n{listed}\n").as_bytes());
        put(d.path(), "Games/PS1/1.chd", b"x");
        put(d.path(), &format!("Games/PS1/{there}"), b"x");
        assert_eq!(shelf_and_check(d.path()), ["Jeu"], "{listed}");
    }
}

#[test]
fn a_later_disc_listed_by_a_path_stays_on_the_shelf() {
    for listed in ["sub/2.chd", "sub\\2.chd", "./2.chd", "../PS1/2.chd"] {
        let d = tmp_root();
        put(d.path(), "Games/PS1/Jeu.m3u", format!("1.chd\n{listed}\n").as_bytes());
        put(d.path(), "Games/PS1/1.chd", b"x");
        put(d.path(), "Games/PS1/2.chd", b"x");
        put(d.path(), "Games/PS1/sub/2.chd", b"x");
        assert_eq!(shelf_and_check(d.path()), ["2", "Jeu"], "{listed}");
    }
}

#[test]
fn a_disc_missing_mid_list_leaves_the_others_hidden() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/Jeu.m3u", b"1.chd\n2.chd\n3.chd\n");
    put(d.path(), "Games/PS1/1.chd", b"x");
    put(d.path(), "Games/PS1/3.chd", b"x");
    put(d.path(), "Games/PS1/Seul.chd", b"x");
    assert_eq!(shelf_and_check(d.path()), ["Jeu", "Seul"]);
}

#[test]
fn a_disc_two_playlists_share_takes_no_other_game_away() {
    let d = tmp_root();
    put(d.path(), "Games/PS1/A.m3u", b"1.chd\n2.chd\n");
    put(d.path(), "Games/PS1/B.m3u", b"2.chd\n3.chd\n");
    for disc in ["1", "2", "3", "Seul"] {
        put(d.path(), &format!("Games/PS1/{disc}.chd"), b"x");
    }
    assert_eq!(shelf_and_check(d.path()), ["A", "B", "Seul"]);
}
