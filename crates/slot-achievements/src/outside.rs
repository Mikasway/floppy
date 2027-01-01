//! A PSP game is played by PPSSPP, out of slot and with no Wi-Fi. PPSSPP is given the game's
//! achievements, never the account: no name, no token. It keeps what is earned in a journal beside
//! the account's unlocks, and slot takes it in when it starts again, then sends it as any other.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::json;

use crate::storage::{self, Game, Store, Unlock};
use crate::{badges, library};

/// Read by `cores/ppsspp/floppy/Core/FloppyAchievements.cpp`.
const MARK: &str = "floppy-achievements 1";
const JOURNAL: &str = "psp-unlocks.txt";

/// What PPSSPP reads for `rom`, a line each: the mark, the game's hash, the journal, the ids
/// already unlocked, then the set as the server's own `achievementsets` answer. None for a game
/// that is not prepared or has no achievement.
pub(crate) fn handoff(dir: &Path, rom: &Path) -> Option<String> {
    let dir = &std::path::absolute(dir).ok()?;
    let hash = library::cached_hash(dir, rom)?;
    let (game, mut unlocked): (Game, BTreeSet<u32>) =
        storage::read(&dir.join(format!("{hash}.json"))).ok()?;
    let image = |path: Option<std::path::PathBuf>| path.map_or(String::new(), |p| p.display().to_string());
    let achievements: Vec<_> = (game.achievements.iter())
        .filter(|a| a.flags == 3)
        .map(|a| {
            // A path on the card where the server gives an address: nothing is ever downloaded.
            let badge = image(badges::path(dir, &a.badge));
            json!({"ID": a.id, "Title": a.title, "Description": a.description, "Flags": 3,
                "Points": a.points, "MemAddr": a.definition, "Author": "", "BadgeName": a.badge,
                "Created": 0, "Modified": 0, "BadgeURL": badge, "BadgeLockedURL": badge})
        })
        .collect();
    if game.id == 0 || achievements.is_empty() {
        return None;
    }
    let local: BTreeMap<u32, Unlock> = storage::read(&dir.join("unlocks.json")).unwrap_or_default();
    unlocked.extend(local.keys());
    let unlocked: Vec<String> = unlocked.iter().map(u32::to_string).collect();
    let icon = image(badges::game_icon_path(dir, &game.image_icon));
    let set = json!({"Success": true, "GameId": game.id, "Title": game.title, "ConsoleId": game.console,
        "ImageIconUrl": icon, "Sets": [{"AchievementSetId": game.id, "GameId": game.id,
            "Title": game.title, "Type": "core", "ImageIconUrl": icon,
            "Achievements": achievements, "Leaderboards": []}]});
    let journal = dir.join(JOURNAL).display().to_string();
    (!journal.contains('\n'))
        .then(|| format!("{MARK}\n{hash}\n{journal}\n{}\n{set}\n", unlocked.join(",")))
}

/// Takes the journal's unlocks in, `id hash date ok` a line: one cut by a power loss has no `ok`.
/// The journal goes only once they are all saved.
pub(crate) fn import(store: &mut Store) -> Result<usize, String> {
    let path = store.dir.join(JOURNAL);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(_) => return Err("Cannot read the unlocks of a PSP game".into()),
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<Unlock> = text.lines().filter_map(|line| earned(&store.dir, line)).collect();
    let mut taken = 0;
    for unlock in all {
        taken += usize::from(store.record(unlock)?);
    }
    std::fs::remove_file(&path).map_err(|_| "Cannot clear the unlocks of a PSP game")?;
    Ok(taken)
}

fn earned(dir: &Path, line: &str) -> Option<Unlock> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let [id, hash, at, "ok"] = words[..] else {
        return None;
    };
    let (id, earned_at) = (id.parse().ok()?, at.parse().ok()?);
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // Lost only if the game says it has no such achievement: a cache gone since proves nothing.
    let game = storage::read::<(Game, BTreeSet<u32>)>(&dir.join(format!("{hash}.json")));
    let known = game.map_or(true, |(game, _)| game.achievements.iter().any(|a| a.id == id));
    known.then(|| Unlock { id, hash: hash.into(), earned_at, synced: false })
}
