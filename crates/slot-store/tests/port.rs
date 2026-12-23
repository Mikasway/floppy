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
