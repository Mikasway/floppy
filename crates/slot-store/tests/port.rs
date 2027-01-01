use std::path::Path;

use slot_store::{launch_blockers, scan, Blocker, Core, Platform};

const FILES: [&str; 7] = [
    "System/external/port.sh",
    "System/PPSSPP/lib/libSDL2-2.0.so.0",
    "Games/PORTS/blobbyvolley2/blobby.aarch64",
    "Games/PORTS/blobbyvolley2/gptokeyb",
    "Games/PORTS/blobbyvolley2/blobby.gptk",
    "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
    "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
];

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn card(line: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for file in FILES {
        write(d.path(), file, "x");
    }
    write(d.path(), "Games/PORTS/Blobby Volley 2.port", line);
    d
}

fn blockers(root: &Path) -> Vec<Blocker> {
    let game = root.join("Games/PORTS/Blobby Volley 2.port");
    launch_blockers(root, &game, Platform::Port, Core::Mgba)
}

#[test]
fn a_port_is_one_cart_and_its_folder_is_none() {
    let d = card("blobbyvolley2\n");
    let carts = scan(d.path()).unwrap();
    let found: Vec<_> = carts.iter().map(|c| (c.platform, c.stem.as_str())).collect();
    assert_eq!(found, [(Platform::Port, "Blobby Volley 2")]);
}

#[test]
fn a_whole_port_starts_whatever_ends_its_line() {
    for line in ["blobbyvolley2", "blobbyvolley2\n", "blobbyvolley2\r\nmore\n"] {
        assert_eq!(blockers(card(line).path()), [], "{line:?}");
    }
}

#[test]
fn a_line_that_names_no_known_game_starts_nothing() {
    for line in ["", "\nblobbyvolley2", "../blobbyvolley2", "blobbyvolley2;reboot", "Blobbyvolley2", "other"] {
        let found = blockers(card(line).path());
        assert!(matches!(found[..], [Blocker::Unreadable { .. }]), "{line:?}: {found:?}");
    }
}

#[test]
fn each_missing_file_is_named_with_its_folder() {
    for file in FILES {
        let d = card("blobbyvolley2");
        std::fs::remove_file(d.path().join(file)).unwrap();
        let (folder, name) = file.rsplit_once('/').unwrap();
        let want = Blocker::PortFile {
            file: name.into(),
            folder: format!("{folder}/"),
        };
        assert_eq!(blockers(d.path()), [want]);
    }
}

#[test]
fn pocket_mortys_is_known_and_asks_for_its_own_files() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "Games/PORTS/Pocket Mortys.port", "PocketMortysTE\n");
    let game = d.path().join("Games/PORTS/Pocket Mortys.port");
    let found = launch_blockers(d.path(), &game, Platform::Port, Core::Mgba);
    assert!(
        found.contains(&Blocker::PortFile {
            file: "ua_host".into(),
            folder: "Games/PORTS/PocketMortysTE/".into(),
        }),
        "{found:?}"
    );
    for blocker in found {
        let Blocker::PortFile { file, folder } = blocker else { panic!("{blocker:?}") };
        write(d.path(), &format!("{folder}{file}"), "x");
    }
    assert_eq!(launch_blockers(d.path(), &game, Platform::Port, Core::Mgba), []);
}

/// The launcher has a list of its own: a game slot knows and it does not would end at once.
#[test]
fn the_launcher_knows_the_same_games() {
    let script = include_str!("../../../card/System/external/port.sh");
    for id in ["blobbyvolley2", "PocketMortysTE"] {
        assert!(script.lines().any(|l| l == format!("{id})")), "{id}");
    }
}

/// Its files on the card without the line that names it: no cart, and nothing said.
#[test]
fn a_game_without_its_port_file_is_not_on_the_shelf() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "Games/PORTS/PocketMortysTE/ua_host", "x");
    write(d.path(), "Games/PORTS/Pocket Mortys TE.sh", "x");
    assert!(scan(d.path()).unwrap().is_empty());
}
