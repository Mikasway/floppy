//! What the page of files leaves alone, to read as to write: the settings and the hidden games
//! the console keeps, the accounts and networks of the card, and the copies of those in `Backups`.

use std::ffi::OsStr;
use std::path::Path;

use super::files::same_inode;
use super::paths::Refused;

/// Accounts, networks, and what tells one card from another: never in a bag either.
pub(super) const SECRETS: [&str; 7] = [
    "wifi.conf",
    "sync.conf",
    "romm.conf",
    crate::nas::SETTINGS,
    "retroachievements.toml",
    "card-id.txt",
    AUTH,
];
const AUTH: &str = "auth.json";
/// The rest of `Config` the page leaves alone. A bag may bring the first two.
const KEPT: [&str; 9] = [
    crate::custom_theme::FOLDER,
    "slot.state",
    "visibility.txt",
    "sync",
    "ssh",
    // Which game of the server each one is: changed, it would be given the save of another.
    "romm_games.txt",
    "romm_saves.txt",
    "romm_states.txt",
    "nas-copy.json",
];
const ACHIEVEMENTS: [&str; 2] = ["Saves", "RetroAchievements"];
const BACKUPS: &str = "Backups";

fn in_config() -> impl Iterator<Item = &'static str> {
    SECRETS.into_iter().chain(KEPT)
}

/// Whether `rel`, from the root of the card, names one of them. A card takes `config` for `Config`.
pub(super) fn is_reserved(rel: &Path) -> bool {
    let names: Vec<_> = rel.iter().collect();
    match *original(&names) {
        [top, ref rest @ ..] if top.eq_ignore_ascii_case("Config") => {
            rest.iter().any(|name| unlisted(name))
                || rest
                    .first()
                    .is_some_and(|name| in_config().any(|n| is_or_copies(name, n)))
        }
        [top, folder, ref rest @ ..] if is_achievements(top, folder) => {
            rest.iter().any(|name| unlisted(name) || is_auth(name))
        }
        _ => false,
    }
}

/// The path a copy was made of, `Backups/<origin>/<day>/` left out; any other as it is.
fn original<'a, 'b>(names: &'a [&'b OsStr]) -> &'a [&'b OsStr] {
    match names {
        [top, _, _, rest @ ..] if top.eq_ignore_ascii_case(BACKUPS) => rest,
        _ => names,
    }
}

/// A name no list of the card shows: of a file being written, `.wifi.conf.<pid>.<n>.tmp`, or a
/// short one, `VISIBI~1.TXT`.
fn unlisted(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || name.contains('~')
}

/// Whether `name` is `file`, or a second copy of it the same day, `<file>.<secs>`.
fn is_or_copies(name: &OsStr, file: &str) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.strip_prefix(file).is_some_and(|end| {
        end.is_empty()
            || end
                .strip_prefix('.')
                .is_some_and(|secs| secs.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Whatever follows, as the sweep of a sign-out takes them.
fn is_auth(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.starts_with(AUTH)
}

/// No console's folder has a `~`: one in `Saves` is a short name, `RETROA~1`.
fn is_achievements(top: &OsStr, folder: &OsStr) -> bool {
    top.eq_ignore_ascii_case(ACHIEVEMENTS[0])
        && (folder.eq_ignore_ascii_case(ACHIEVEMENTS[1]) || folder.to_string_lossy().contains('~'))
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
    let names: Vec<_> = rel.iter().collect();
    let holds = match *original(&names) {
        // Of the copies, `Backups` to one day of them.
        [] => true,
        [top] => ["Config", ACHIEVEMENTS[0], BACKUPS]
            .iter()
            .any(|whole| top.eq_ignore_ascii_case(whole)),
        [top, folder, ..] => is_achievements(top, folder) || top.eq_ignore_ascii_case(BACKUPS),
    };
    if holds || in_achievements(&root, path) {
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
            "Config/romm_games.txt",
            "config/ROMM_SAVES.TXT",
            "Config/romm_states.txt",
            "Backups/web/2026-01-02/Config/romm_games.txt.1767312000",
            "config/SSH/AUTHOR~1",
            "Saves/RetroAchievements/auth.json",
            "saves/retroachievements/a/b/AUTH.JSON",
            "Config/.wifi.conf.12.0.tmp",
            "Config/VISIBI~1.TXT",
            "Saves/RetroAchievements/abc/.auth.json.12.0.tmp",
            "Saves/RETROA~1/abc/auth.json",
            "Saves/RetroAchievements/abc/AUTH~1.JSO",
            "Backups/web/2026-01-02/Config/visibility.txt",
            "backups/web/2026-0~1/config/slot.state.1767312000",
            "Backups/web/2026-01-02/Config/VISIBI~1.TXT",
            "Backups/sync/2026-01-02/Saves/RetroAchievements/abc/auth.json.1767312000",
            "Backups/sync/2026-01-02/Saves/RETROA~1/abc/AUTH~1.176",
        ] {
            assert!(is_reserved(Path::new(rel)), "{rel}");
        }
        for rel in [
            "",
            "Config",
            "Config/shortcuts.txt",
            "Config/sync.txt",
            "Config/booklets.txt",
            "Config/old/wifi.conf",
            "wifi.conf",
            "Games/GBA/wifi.conf",
            "Games/RetroAchievements/auth.json",
            "Saves/GBA/auth.json",
            "Saves/RetroAchievements/abc/cache.json",
            "Config/visibility.txt.bak",
            "Saves/GBA/PSX~1/.hidden",
            "Backups",
            "Backups/web/2026-01-02",
            "Backups/web/2026-01-02/Config",
            "Backups/web/2026-01-02/Config/favorites.txt.1767312000",
            "Backups/web/2026-01-02/Saves/GBA/Alpha~1.sav.1767312000",
            "Backups/visibility.txt",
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
            "Saves/RETROA~1",
            "Backups",
            "Backups/web",
            "backups/web/2026-01-02",
            "Backups/web/2026-01-02/Config",
            "Backups/web/2026-01-02/Saves/RetroAchievements/abc",
        ] {
            assert_eq!(
                refuse_folder(&root, &root.join(rel)),
                Err(forbidden()),
                "{rel}"
            );
        }
        for rel in [
            "Config/old",
            "Saves/GBA",
            "Games/RetroAchievements",
            "Backups/web/2026-01-02/Saves/GBA",
        ] {
            assert_eq!(refuse_folder(&root, &root.join(rel)), Ok(()), "{rel}");
        }
        let out = root.parent().unwrap();
        assert_eq!(
            (refuse(&root, out), refuse_folder(&root, out)),
            (Err(forbidden()), Err(forbidden()))
        );
    }
}
