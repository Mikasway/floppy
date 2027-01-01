//! The order of the games on a shelf: by name, by what was played, or by when they came.

use std::collections::HashMap;

use crate::{sort_key, Arrivals, Cart, PlayLog, Platform, ShelfSort};

/// Where each of `carts` goes, by its place now. The games nothing is known of come last, by name;
/// how many come before them is given too, none by name.
pub fn order(carts: &[Cart], sort: ShelfSort, log: &PlayLog, added: &Arrivals) -> (Vec<usize>, usize) {
    let played = log.games().iter();
    // The smallest first, `u64::MAX` for nothing known: no time played is that too.
    let ranks: HashMap<(Platform, &str), u64> = match sort {
        ShelfSort::Name => HashMap::new(),
        ShelfSort::LastPlayed => played
            .enumerate()
            .map(|(i, p)| ((p.game.platform, p.game.stem.as_str()), i as u64))
            .collect(),
        ShelfSort::PlayTime => played
            .map(|p| ((p.game.platform, p.game.stem.as_str()), !p.secs))
            .collect(),
        // Those that were there before the list are not new.
        ShelfSort::Added => (added.games().iter().filter(|a| a.at.is_some()).enumerate())
            .map(|(i, a)| ((a.game.platform, a.game.stem.as_str()), i as u64))
            .collect(),
    };
    let rank = |c: &Cart| ranks.get(&(c.platform, c.stem.as_str())).copied().unwrap_or(u64::MAX);
    let mut order: Vec<usize> = (0..carts.len()).collect();
    order.sort_by_cached_key(|&i| (rank(&carts[i]), sort_key(carts[i].name()), carts[i].platform as u8));
    let known = carts.iter().filter(|c| rank(c) != u64::MAX).count();
    (order, known)
}
