use std::path::Path;

use serde_json::{json, Value};
use slot_store::{play_date, PlayLog};

use super::{Reply, Request};

pub(super) fn serve(root: &Path, req: &Request) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    if req.method != "GET" {
        return Reply::error(405, "method not allowed");
    }
    let log = PlayLog::read(root, &[]);
    Reply::json(review(&log)).with_header("Cache-Control", "no-store")
}

fn review(log: &PlayLog) -> Value {
    let games: Vec<_> = log
        .games()
        .iter()
        .filter_map(|entry| {
            let date = i64::try_from(entry.at).ok()?;
            let at = play_date(date);
            (at != 0).then(|| {
                json!({
                    "platform": entry.game.platform.name(),
                    "title": entry.game.stem,
                    "at": at,
                })
            })
        })
        .collect();
    json!({
        "unread": log.unread(),
        "omitted": log.games().len() - games.len(),
        "games": games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn read_only_review_omits_durations_and_unreliable_dates() {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir(card.path().join("Config")).unwrap();
        let path = card.path().join("Config/played.txt");
        let text = "600 1735689600 GBA/First\n15 1 GBA/Epoch\n1 18446744073709551615 NES/Overflow\nNES/Legacy\nbroken line\n";
        fs::write(&path, text).unwrap();
        let report = review(&PlayLog::read(card.path(), &[]));
        assert_eq!(
            report["games"],
            json!([
                { "platform": "Game Boy Advance", "title": "First", "at": 1735689600 }
            ])
        );
        assert_eq!(report["omitted"], 3);
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn unreadable_log_has_an_empty_report() {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir_all(card.path().join("Config/played.txt")).unwrap();
        let report = review(&PlayLog::read(card.path(), &[]));
        assert_eq!(report["games"], json!([]));
        assert_eq!(report["unread"], true);
    }
}
