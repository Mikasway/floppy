//! What the page of files leaves alone, to read as to write: the settings and the hidden games
//! the console keeps, and the accounts and networks of the card.

use std::path::Path;

use super::files::same_inode;
use super::paths::Refused;

/// Accounts, networks, and what tells one card from another: never in a bag either.
pub(super) const SECRETS: [&str; 6] = [
    "wifi.conf",
    "sync.conf",
    "romm.conf",
    "retroachievements.toml",
    "card-id.txt",
    AUTH,
];
const AUTH: &str = "auth.json";
/// The rest of `Config` the page leaves alone. A bag may bring the first two.
const KEPT: [&str; 4] = ["slot.state", "visibility.txt", "sync", "ssh"];
const ACHIEVEMENTS: [&str; 2] = ["Saves", "RetroAchievements"];

fn in_config() -> impl Iterator<Item = &'static str> {
    SECRETS.into_iter().chain(KEPT)
}

/// Whether `rel`, from the root of the card, names one of them. A card takes `config` for `Config`.
pub(super) fn is_reserved(rel: &Path) -> bool {
    let names: Vec<_> = rel.iter().collect();
    match names[..] {
        [top, name, ..] if top.eq_ignore_ascii_case("Config") => {
            in_config().any(|n| name.eq_ignore_ascii_case(n))
        }
        [top, folder, ref rest @ ..] => {
            top.eq_ignore_ascii_case(ACHIEVEMENTS[0])
                && folder.eq_ignore_ascii_case(ACHIEVEMENTS[1])
                && rest.iter().any(|name| name.eq_ignore_ascii_case(AUTH))
        }
        _ => false,
    }
}

/// Refuses `path`, as `resolve` gives it, when it is one of them or in one of them, under
/// whatever name: a card also answers to a short one, `VISIBI~1.TXT`.
pub(super) fn refuse(root: &Path, path: &Path) -> Result<(), Refused> {
    let root = canonical(root)?;
    let rel = path.strip_prefix(&root).map_err(|_| forbidden())?;
    let config = root.join("Config");
    let same = |at: &Path| in_config().any(|name| same_inode(at, &config.join(name)));
    let auth = || {
        path.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(AUTH))
            || same_inode(path, &path.with_file_name(AUTH))
    };
    if is_reserved(rel) || within(&root, path).any(same) || auth() && in_achievements(&root, path) {
        return Err(forbidden());
    }
    Ok(())
}

/// Refuses to move a folder from `path`, or to it, when one of them could go along.
pub(super) fn refuse_folder(root: &Path, path: &Path) -> Result<(), Refused> {
    let root = canonical(root)?;
    let rel = path.strip_prefix(&root).map_err(|_| forbidden())?;
    let whole = ["Config", ACHIEVEMENTS[0]];
    if whole
        .iter()
        .any(|top| rel.as_os_str().eq_ignore_ascii_case(top))
        || in_achievements(&root, path)
    {
        return Err(forbidden());
    }
    Ok(())
}

/// Whether a list of files leaves `path` out. `root` as the system spells it. The names a folder
/// lists are the long ones: only the folder itself may have been asked by its short one.
pub(super) fn is_hidden(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(is_reserved)
        || path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(AUTH))
            && in_achievements(root, path)
}

/// Whether `path` is the folder of RetroAchievements, or in it.
fn in_achievements(root: &Path, path: &Path) -> bool {
    let folder = root.join(ACHIEVEMENTS[0]).join(ACHIEVEMENTS[1]);
    let named = |at: &Path| {
        at.strip_prefix(root).is_ok_and(|rel| {
            rel.iter().count() == ACHIEVEMENTS.len()
                && rel
                    .iter()
                    .zip(ACHIEVEMENTS)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
    };
    within(root, path).any(|at| named(at) || same_inode(at, &folder))
}

/// `path` and the folders it is in, up to the root, left out.
fn within<'a>(root: &'a Path, path: &'a Path) -> impl Iterator<Item = &'a Path> {
    path.ancestors().take_while(move |at| *at != root)
}

fn canonical(root: &Path) -> Result<std::path::PathBuf, Refused> {
    root.canonicalize()
        .map_err(|_| Refused::new(500, "card unavailable"))
}

fn forbidden() -> Refused {
    Refused::new(403, "forbidden")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_known_in_any_case_and_only_in_their_place() {
        for rel in [
            "Config/visibility.txt",
            "config/SLOT.STATE",
            "Config/wifi.conf",
            "Config/sync",
            "Config/Sync/bases.txt",
            "Config/ssh",
            "config/SSH/AUTHOR~1",
            "Saves/RetroAchievements/auth.json",
            "saves/retroachievements/a/b/AUTH.JSON",
        ] {
            assert!(is_reserved(Path::new(rel)), "{rel}");
        }
        for rel in [
            "",
            "Config",
            "Config/shortcuts.txt",
            "Config/sync.txt",
            "Config/old/wifi.conf",
            "wifi.conf",
            "Games/GBA/wifi.conf",
            "Games/RetroAchievements/auth.json",
            "Saves/GBA/auth.json",
            "Saves/RetroAchievements/abc/cache.json",
        ] {
            assert!(!is_reserved(Path::new(rel)), "{rel}");
        }
    }

    #[test]
    fn a_folder_that_may_hold_one_does_not_move() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        for rel in [
            "config",
            "Saves",
            "Saves/RetroAchievements",
            "saves/retroachievements/abc",
        ] {
            assert_eq!(
                refuse_folder(&root, &root.join(rel)),
                Err(forbidden()),
                "{rel}"
            );
        }
        for rel in ["Config/old", "Saves/GBA", "Games/RetroAchievements"] {
            assert_eq!(refuse_folder(&root, &root.join(rel)), Ok(()), "{rel}");
        }
        let out = root.parent().unwrap();
        assert_eq!(
            (refuse(&root, out), refuse_folder(&root, out)),
            (Err(forbidden()), Err(forbidden()))
        );
    }
}
