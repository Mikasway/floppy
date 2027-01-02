//! floppy-art's front cards, one file a console (`fronts/<SYS>.json`): asked for as the set's index
//! is, with a copy kept on the card for when the set does not answer.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use slot_store::Platform;

use super::floppy_set::{self, Loaded, FLOPPY_ART};
use super::front_card::FrontCards;
use super::make;
use crate::update::UpdateFail;

const CACHE: &str = "Cache/art/floppy/fronts";

static LOADED: Mutex<Vec<(&'static str, Loaded<FrontCards>)>> = Mutex::new(Vec::new());

#[cfg(test)]
pub(super) fn forget() {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The console's cards, None when it has none or none was ever read.
pub fn cards(
    root: &Path,
    platform: Platform,
    ask: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Option<Arc<FrontCards>> {
    let system = floppy_set::system(platform)?;
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, l)) = loaded.iter().find(|(s, _)| *s == system) {
        if !l.due(Instant::now()) {
            return l.index.clone();
        }
    }
    let file = root.join(CACHE).join(format!("{system}.json"));
    let fresh = ask(&format!("{FLOPPY_ART}fronts/{system}.json")).ok().and_then(|body| {
        let cards = FrontCards::parse(&body)?;
        let _ = make::write_replacing(&file, &body);
        Some(cards)
    });
    let got = fresh.is_some();
    let cards = fresh.or_else(|| FrontCards::parse(&std::fs::read(&file).ok()?)).map(Arc::new);
    loaded.retain(|(s, _)| *s != system);
    loaded.push((system, Loaded::new(Instant::now(), got, cards.clone())));
    cards
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::front_card::tests::cards as body;
    use serde_json::json;

    #[test]
    fn the_copy_on_the_card_answers_without_wifi() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let online = |url: &str| {
            assert_eq!(url, format!("{FLOPPY_ART}fronts/DC.json"));
            Ok(body(json!({"Jeu": {"verdict": "absent"}})))
        };
        let offline = |_: &str| Err(UpdateFail::Offline);
        assert!(cards(d.path(), Platform::Dc, &online).is_some());
        forget();
        assert!(cards(d.path(), Platform::Dc, &offline).unwrap().get("Jeu").is_some());
        forget();
        let bare = tempfile::tempdir().unwrap();
        assert!(cards(bare.path(), Platform::Dc, &offline).is_none());
        assert!(!bare.path().join("Cache").exists());
    }
}
