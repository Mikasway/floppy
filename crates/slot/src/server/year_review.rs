use std::path::Path;

use serde_json::{json, Value};
use slot_store::{play_date, read_slot_state, AnnualReview, Platform, PlayLog, Recent};

use super::{Reply, Request};

pub(super) fn serve(root: &Path, req: &Request) -> Reply {
    if req.path.len() != 2 || !req.query.is_empty() {
        return Reply::error(404, "not found");
    }
    if req.method != "GET" {
        return Reply::error(405, "method not allowed");
    }
    let report = match AnnualReview::read(root) {
        Ok(annual) if !annual.enabled => json!({ "enabled": false }),
        Ok(annual) => review(
            root,
            &PlayLog::read(root, &[]),
            &annual,
            &read_slot_state(root).finished,
        ),
        Err(_) => json!({ "enabled": true, "unread": true }),
    };
    Reply::json(report).with_header("Cache-Control", "no-store")
}

fn review(root: &Path, log: &PlayLog, annual: &AnnualReview, finished: &[Recent]) -> Value {
    let name = |game: &Recent| slot_store::name_on_card(root, game.platform, &game.stem).to_string();
    let games: Vec<_> = log
        .games()
        .iter()
        .filter_map(|entry| {
            let date = i64::try_from(entry.at).ok()?;
            let at = play_date(date);
            (at != 0).then(|| {
                json!({
                    "platform": entry.game.platform.name(), "title": name(&entry.game), "at": at,
                })
            })
        })
        .collect();
    let times: Vec<_> = annual
        .times
        .iter()
        .map(|entry| {
            json!({
                "year": entry.year, "platform": entry.platform.name(), "seconds": entry.secs,
            })
        })
        .collect();
    let completions: Vec<_> = annual.finished.iter().filter(|entry| finished.contains(&entry.game))
        .map(|entry| json!({
            "year": entry.year, "platform": entry.game.platform.name(), "title": name(&entry.game),
        })).collect();
    let unknown_time: Vec<_> = Platform::ALL
        .into_iter()
        .filter_map(|platform| {
            let total = log
                .games()
                .iter()
                .filter(|p| p.game.platform == platform)
                .map(|p| p.secs)
                .fold(0, u64::saturating_add);
            let dated = annual
                .times
                .iter()
                .filter(|p| p.platform == platform)
                .map(|p| p.secs)
                .fold(0, u64::saturating_add);
            let seconds = total.saturating_sub(dated);
            (seconds > 0).then(|| json!({ "platform": platform.name(), "seconds": seconds }))
        })
        .collect();
    let unknown_finished: Vec<_> = finished
        .iter()
        .filter(|game| !annual.finished.iter().any(|entry| &entry.game == *game))
        .map(|game| json!({ "platform": game.platform.name(), "title": name(game) }))
        .collect();
    json!({
        "enabled": true,
        "unread": log.unread(),
        "omitted": log.games().len() - games.len(),
        "games": games,
        "annualTime": times,
        "completions": completions,
        "unknownTime": unknown_time,
        "unknownFinished": unknown_finished,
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
        let report = review(
            card.path(),
            &PlayLog::read(card.path(), &[]),
            &AnnualReview::default(),
            &[],
        );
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
        let report = review(
            card.path(),
            &PlayLog::read(card.path(), &[]),
            &AnnualReview::default(),
            &[],
        );
        assert_eq!(report["games"], json!([]));
        assert_eq!(report["unread"], true);
    }

    #[test]
    fn only_dated_time_and_completions_are_attributed_to_a_year() {
        let card = tempfile::tempdir().unwrap();
        let config = card.path().join("Config");
        fs::create_dir(&config).unwrap();
        let file = config.join("played.txt");
        let text = "690 1735689600 GBA/First\n";
        fs::write(&file, text).unwrap();
        let old = Recent {
            platform: Platform::Gba,
            stem: "Old".into(),
        };
        let new = Recent {
            platform: Platform::Gba,
            stem: "First".into(),
        };
        AnnualReview::write_time(
            card.path(),
            &[slot_store::AnnualTime {
                year: 2025,
                platform: Platform::Gba,
                secs: 90,
            }],
        )
        .unwrap();
        AnnualReview::write_finish(card.path(), new.clone(), Some(2025)).unwrap();
        let annual = AnnualReview::read(card.path()).unwrap();
        let report = review(card.path(), &PlayLog::read(card.path(), &[]), &annual, &[old, new]);
        assert_eq!(
            report["annualTime"],
            json!([
                { "year": 2025, "platform": "Game Boy Advance", "seconds": 90 }
            ])
        );
        assert_eq!(
            report["completions"],
            json!([
                { "year": 2025, "platform": "Game Boy Advance", "title": "First" }
            ])
        );
        assert_eq!(
            report["unknownTime"],
            json!([
                { "platform": "Game Boy Advance", "seconds": 600 }
            ])
        );
        assert_eq!(
            report["unknownFinished"],
            json!([
                { "platform": "Game Boy Advance", "title": "Old" }
            ])
        );
        assert_eq!(fs::read_to_string(file).unwrap(), text);
    }

    #[test]
    fn a_disabled_review_neither_collects_nor_returns_activity() {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir(card.path().join("Config")).unwrap();
        AnnualReview::set_enabled(card.path(), false).unwrap();
        AnnualReview::write_time(
            card.path(),
            &[slot_store::AnnualTime {
                year: 2025,
                platform: Platform::Gba,
                secs: 50,
            }],
        )
        .unwrap();
        AnnualReview::write_finish(
            card.path(),
            Recent {
                platform: Platform::Gba,
                stem: "Game".into(),
            },
            Some(2025),
        )
        .unwrap();
        let annual = AnnualReview::read(card.path()).unwrap();
        assert!(annual.times.is_empty());
        assert!(annual.finished.is_empty());

        let reply = serve(
            card.path(),
            &Request {
                method: "GET".into(),
                path: vec!["api".into(), "year-review".into()],
                query: Default::default(),
                headers: Default::default(),
                body: super::super::Body::from_bytes(Vec::new()),
                stop: Default::default(),
            },
        );
        let Reply::Headed(_, reply) = reply else {
            panic!("no cache header")
        };
        let Reply::Json(200, value) = *reply else {
            panic!("expected a JSON response")
        };
        assert_eq!(
            serde_json::from_str::<Value>(&value).unwrap(),
            json!({ "enabled": false })
        );
    }
}
