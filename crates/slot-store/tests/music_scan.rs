//! The tapes of the `Music` folder: which folders make one, in which order, and what is left out.

use std::path::Path;

use slot_store::music::{has_music, scan_music, Album, Limits, Music, MUSIC_DIR};

fn put(root: &Path, rel: &str) {
    let path = root.join(MUSIC_DIR).join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn read(root: &Path) -> Music {
    scan_music(root, Limits::default(), &mut |_, _| true).unwrap()
}

fn titles(album: &Album) -> Vec<&str> {
    album.tracks.iter().map(|t| t.title.as_str()).collect()
}

fn names(music: &Music) -> Vec<(&str, &str)> {
    music.albums.iter().map(|a| (a.artist.as_str(), a.name.as_str())).collect()
}

#[test]
fn a_folder_of_tracks_is_a_tape_at_two_levels_at_most() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "loose.wav");
    put(d.path(), "Tides/01 - Lamp.wav");
    put(d.path(), "Nora/Radio/01 - Mast.mp3");
    put(d.path(), "Nora/Radio/CD1/01 - Too deep.mp3");
    put(d.path(), "Nora/Attic/a.flac");
    put(d.path(), "Papers/cover.jpg");
    std::fs::create_dir_all(d.path().join("Music/Nothing")).unwrap();
    let music = read(d.path());
    assert_eq!(names(&music), [("Nora", "Attic"), ("Nora", "Radio"), ("", "Tides"), ("", "")]);
    assert_eq!(titles(&music.albums[1]), ["Mast"]);
    assert_eq!(music.albums[3].dir, d.path().join("Music"), "the loose ones are the last tape");
    assert!(!music.cut);
}

#[test]
fn numbers_in_names_are_read_as_numbers() {
    let d = tempfile::tempdir().unwrap();
    for name in ["10 - Ten.wav", "2 - Two.wav", "1 - one.wav", "02b - Two and a half.wav"] {
        put(d.path(), &format!("Tape/{name}"));
    }
    put(d.path(), "Vol 10/a.wav");
    put(d.path(), "vol 9/a.wav");
    let music = read(d.path());
    assert_eq!(names(&music), [("", "Tape"), ("", "vol 9"), ("", "Vol 10")]);
    assert_eq!(titles(&music.albums[0])[0], "one");
    assert_eq!(titles(&music.albums[0])[3], "Ten");
}

#[test]
fn a_huge_number_in_a_name_is_no_trouble() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Tape/99999999999999999999999999999998.wav");
    put(d.path(), "Tape/99999999999999999999999999999999.wav");
    put(d.path(), "Tape/000000000000000000000000000000003.wav");
    let music = read(d.path());
    assert_eq!(music.albums[0].tracks[0].file, "000000000000000000000000000000003.wav");
    assert!(music.albums[0].tracks[1].file.ends_with("98.wav"));
}

#[test]
fn a_title_loses_its_number_and_nothing_else() {
    let d = tempfile::tempdir().unwrap();
    for name in ["01 Lamp.wav", "02. Mast.wav", "03_Rope.wav", "1-04 - Salt.wav", "05.wav"] {
        put(d.path(), &format!("Numbered/{name}"));
    }
    put(d.path(), "Mixed/99 Balloons.wav");
    put(d.path(), "Mixed/Quiet.wav");
    let music = read(d.path());
    let of = |name: &str| titles(music.albums.iter().find(|a| a.name == name).unwrap());
    assert_eq!(of("Mixed"), ["99 Balloons", "Quiet"], "a number that is part of the title went");
    let mut numbered = of("Numbered");
    numbered.sort();
    assert_eq!(numbered, ["05", "Lamp", "Mast", "Rope", "Salt"]);
}

#[test]
fn accents_come_composed() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Mare\u{301}es/01 - E\u{301}te\u{301}.wav");
    let music = read(d.path());
    assert_eq!(music.albums[0].name, "Mar\u{e9}es");
    assert_eq!(titles(&music.albums[0]), ["\u{c9}t\u{e9}"]);
    assert!(music.albums[0].tracks[0].path.is_file(), "the file keeps its own name");
}

#[test]
fn hidden_files_and_the_mac_s_leftovers_are_left_out() {
    let d = tempfile::tempdir().unwrap();
    for rel in ["Tape/._01 - Lamp.wav", "Tape/.hidden.wav", ".Trash/a.wav", "Tape/notes.txt"] {
        put(d.path(), rel);
    }
    std::fs::create_dir_all(d.path().join("Music/Tape/folder.wav")).unwrap();
    assert!(read(d.path()).albums.is_empty());
    put(d.path(), "Tape/A.WAV");
    assert_eq!(read(d.path()).albums[0].tracks.len(), 1, "an extension in capitals is one too");
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("a.wav"), b"x").unwrap();
    put(d.path(), "Tape/b.wav");
    std::os::unix::fs::symlink(out.path(), d.path().join("Music/Linked")).unwrap();
    std::os::unix::fs::symlink(out.path().join("a.wav"), d.path().join("Music/Tape/a.wav")).unwrap();
    let music = read(d.path());
    assert_eq!(names(&music), [("", "Tape")]);
    assert_eq!(titles(&music.albums[0]), ["b"]);
}

#[test]
fn the_bounds_stop_it_and_say_so() {
    let d = tempfile::tempdir().unwrap();
    for album in 0..4 {
        for track in 0..4 {
            put(d.path(), &format!("Tape {album}/{track}.wav"));
        }
    }
    let cut = |limits| scan_music(d.path(), limits, &mut |_, _| true).unwrap();
    let all = Limits { albums: 4, tracks: 4, total: 16, entries: 100 };
    assert!(!cut(all).cut, "exactly the bound is whole");
    let few = cut(Limits { albums: 3, ..all });
    assert_eq!((few.albums.len(), few.cut), (3, true));
    let short = cut(Limits { tracks: 3, ..all });
    assert!(short.cut && short.albums.iter().all(|a| a.tracks.len() == 3));
    let total = cut(Limits { total: 10, ..all });
    assert_eq!(total.albums.iter().map(|a| a.tracks.len()).sum::<usize>(), 10);
    assert!(total.cut);
    assert!(cut(Limits { entries: 5, ..all }).cut, "a folder of anything is bounded too");
}

#[test]
fn it_says_where_it_is_and_stops_when_told() {
    let d = tempfile::tempdir().unwrap();
    for name in ["A", "B", "C"] {
        put(d.path(), &format!("{name}/1.wav"));
    }
    let mut seen = Vec::new();
    scan_music(d.path(), Limits::default(), &mut |folder, found| {
        seen.push((folder.to_string(), found));
        true
    })
    .unwrap();
    assert_eq!(seen.last().unwrap().1, 3);
    assert!(seen.iter().any(|(folder, _)| folder == "B"), "{seen:?}");
    let mut asked = 0;
    let stopped = scan_music(d.path(), Limits::default(), &mut |_, _| {
        asked += 1;
        false
    });
    assert!(stopped.is_err());
    assert_eq!(asked, 1, "it went on after being told to stop");
}

#[test]
fn no_folder_is_no_shelf_and_a_file_of_that_name_neither() {
    let d = tempfile::tempdir().unwrap();
    assert!(!has_music(d.path()));
    assert!(scan_music(d.path(), Limits::default(), &mut |_, _| true).is_err());
    assert!(!d.path().join(MUSIC_DIR).exists(), "slot never makes the folder");
    std::fs::write(d.path().join(MUSIC_DIR), b"x").unwrap();
    assert!(!has_music(d.path()));
    std::fs::remove_file(d.path().join(MUSIC_DIR)).unwrap();
    std::fs::create_dir(d.path().join(MUSIC_DIR)).unwrap();
    assert!(has_music(d.path()));
    assert!(read(d.path()).albums.is_empty());
}
