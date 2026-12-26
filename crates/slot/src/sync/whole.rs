//! What a sync decides in one go: a file, or a whole folder when one save is several files.
//!
//! A PSP save is a folder, and so are the saves of a port. Decided file by file, one changed on
//! both consoles could end up with files of two games.

use super::files::{Entry, Manifest};
use std::collections::BTreeMap;

/// The part of `path` that is decided in one go: the folder of a PSP save or of a port, or the
/// path itself.
pub fn whole(path: &str) -> &str {
    let parts: Vec<&str> = path.split('/').collect();
    let len = match parts.as_slice() {
        ["Saves", psp, folder, _, _, ..]
            if psp.eq_ignore_ascii_case("PSP") && folder.eq_ignore_ascii_case("SAVEDATA") =>
        {
            4
        }
        ["Saves", ports, _, _, ..] if ports.eq_ignore_ascii_case("PORTS") => 3,
        _ => return path,
    };
    let end = parts[..len].iter().map(|p| p.len()).sum::<usize>() + len - 1;
    &path[..end]
}

/// What was decided for one [`whole`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict<'a> {
    /// The other console gives its files; this one does otherwise.
    pub theirs: bool,
    /// Changed on both sides since the last sync.
    pub both: bool,
    /// The newest file of the side that wins. It passes last: if the link drops before it, the
    /// next sync decides the same and ends what this one began.
    pub last: &'a str,
}

/// One console's side of a [`whole`].
#[derive(Default)]
struct Side<'a> {
    changed: bool,
    newest: Option<(u64, &'a str)>,
}

impl<'a> Side<'a> {
    fn add(&mut self, path: &'a str, e: &Entry, agreed: Option<&String>) {
        // A file gone is no change: a sync never deletes a save.
        self.changed |= Some(&e.sha) != agreed;
        self.newest = self.newest.max(Some((e.mtime, path)));
    }
}

/// Which side gives the files of each [`whole`] of `paths`: the only one that changed, or the one
/// with the newest file when both did, this console if they are as new. `base` says what was
/// agreed for a path. Files that are the same on both sides say nothing: they may have come from
/// a sync that was cut.
pub fn decide<'a, 'b>(
    paths: impl Iterator<Item = &'a str>,
    mine: &Manifest,
    theirs: &Manifest,
    base: impl Fn(&str) -> Option<&'b String>,
) -> BTreeMap<&'a str, Verdict<'a>> {
    let mut sides: BTreeMap<&str, (Side, Side)> = BTreeMap::new();
    for path in paths {
        let (m, t) = (mine.get(path), theirs.get(path));
        if m.map(|e| &e.sha) == t.map(|e| &e.sha) {
            continue;
        }
        let (here, there) = sides.entry(whole(path)).or_default();
        if let Some(m) = m {
            here.add(path, m, base(path));
        }
        if let Some(t) = t {
            there.add(path, t, base(path));
        }
    }
    sides
        .into_iter()
        .map(|(at, (here, there))| {
            let time = |side: &Side| side.newest.map(|(mtime, _)| mtime);
            let theirs = match (here.changed, there.changed) {
                (true, false) => false,
                (false, true) => true,
                _ => time(&there) > time(&here),
            };
            let winner = if theirs { &there } else { &here };
            let verdict = Verdict {
                theirs,
                both: here.changed && there.changed,
                last: winner.newest.map_or(at, |(_, path)| path),
            };
            (at, verdict)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: &str = "Saves/PSP/SAVEDATA/ULES00001/A.BIN";
    const Y: &str = "Saves/PSP/SAVEDATA/ULES00001/B.BIN";
    const AT: &str = "Saves/PSP/SAVEDATA/ULES00001";

    fn side(files: &[(&str, &str, u64)]) -> Manifest {
        files
            .iter()
            .map(|(path, sha, mtime)| {
                let e = Entry {
                    sha: sha.to_string(),
                    mtime: *mtime,
                    size: 1,
                };
                (path.to_string(), e)
            })
            .collect()
    }

    fn verdict(mine: &Manifest, theirs: &Manifest, base: &[(&str, &str)]) -> (bool, bool, String) {
        let base: BTreeMap<String, String> = base
            .iter()
            .map(|(path, sha)| (path.to_string(), sha.to_string()))
            .collect();
        let paths = mine
            .keys()
            .chain(theirs.keys().filter(|p| !mine.contains_key(*p)));
        let all = decide(paths.map(String::as_str), mine, theirs, |p| base.get(p));
        assert_eq!(all.len(), 1);
        let v = all.values().next().unwrap();
        (v.theirs, v.both, v.last.to_string())
    }

    #[test]
    fn a_psp_save_and_a_port_are_decided_as_folders() {
        for (path, at) in [
            (X, AT),
            (
                "Saves/psp/SaveData/ULES00001/sub/A.BIN",
                "Saves/psp/SaveData/ULES00001",
            ),
            ("Saves/PORTS/blobby/config.xml", "Saves/PORTS/blobby"),
            ("Saves/ports/blobby/a/b", "Saves/ports/blobby"),
        ] {
            assert_eq!(whole(path), at);
        }
        for path in [
            "Saves/GBA/Emerald.sav",
            "Saves/PSP/SAVEDATA/loose.bin",
            "Saves/PORTS/loose.sav",
            "Saves/RetroAchievements/0123abcd/unlocks.json",
            "Config/favorites.txt",
        ] {
            assert_eq!(whole(path), path);
        }
    }

    #[test]
    fn a_single_file_goes_as_it_always_did() {
        let p = "Saves/GBA/Emerald.sav";
        let cases = [
            // Mine, theirs, agreed: from them, both changed.
            (("a", 9), ("b", 1), Some("b"), false, false),
            (("a", 9), ("b", 1), Some("a"), true, false),
            (("a", 1), ("b", 9), Some("c"), true, true),
            (("a", 9), ("b", 1), None, false, true),
            (("a", 5), ("b", 5), None, false, true),
        ];
        for (m, t, agreed, from_them, both) in cases {
            let base: Vec<_> = agreed.map(|sha| (p, sha)).into_iter().collect();
            let got = verdict(&side(&[(p, m.0, m.1)]), &side(&[(p, t.0, t.1)]), &base);
            assert_eq!(got, (from_them, both, p.to_string()));
        }
    }

    #[test]
    fn a_file_gone_does_not_beat_a_save_played() {
        let mine = side(&[(Y, "y", 90)]);
        let theirs = side(&[(X, "x", 1), (Y, "played", 20)]);
        let got = verdict(&mine, &theirs, &[(X, "x"), (Y, "y")]);
        assert_eq!(got, (true, false, Y.to_string()));
    }

    /// The link drops once one file has passed: the next sync, that still has the old base, ends
    /// with the same console, whichever of the two calls.
    #[test]
    fn a_folder_cut_in_the_middle_is_ended_the_same_way() {
        let base = [(X, "x"), (Y, "y")];
        let mine = side(&[(X, "mine", 30), (Y, "mine", 30)]);
        // Their newest sorts first, and must not pass first.
        let theirs = side(&[(X, "theirs", 40), (Y, "theirs", 20)]);
        assert_eq!(verdict(&mine, &theirs, &base), (true, true, X.to_string()));
        let cut = side(&[(X, "mine", 30), (Y, "theirs", 20)]);
        assert!(verdict(&cut, &theirs, &base).0);
        assert!(!verdict(&theirs, &cut, &base).0);
    }
}
