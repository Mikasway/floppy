//! Holding B on the shelf: which game comes up.

use crate::rng::Rng;

/// One of `candidates`, each as likely as the next, never the one at `current`. One that is not
/// `there` any more is put aside and another is drawn.
pub(crate) fn draw(
    mut candidates: Vec<usize>,
    current: usize,
    seed: u64,
    there: impl Fn(usize) -> bool,
) -> Option<usize> {
    candidates.retain(|i| *i != current);
    let mut rng = Rng(seed);
    while !candidates.is_empty() {
        let drawn = candidates.swap_remove(rng.below(candidates.len()));
        if there(drawn) {
            return Some(drawn);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: u64 = 500;

    #[test]
    fn it_is_never_the_current_game_and_every_other_comes_up() {
        let mut seen = [0; 8];
        for seed in 0..SEEDS {
            seen[draw((0..8).collect(), 3, seed, |_| true).expect("a game")] += 1;
        }
        assert_eq!(seen[3], 0, "the current game came up: {seen:?}");
        let even = SEEDS as i32 / 7;
        let fair = |n: &i32| (even / 2..=even * 2).contains(n);
        assert_eq!(seen.iter().filter(|n| fair(n)).count(), 7, "{seen:?}");
    }

    #[test]
    fn the_same_seed_draws_the_same_game() {
        let once = |seed| draw((0..50).collect(), 0, seed, |_| true);
        assert!(once(7).is_some());
        assert_eq!(once(7), once(7));
    }

    #[test]
    fn a_missing_game_never_comes_up() {
        for seed in 0..SEEDS {
            let drawn = draw((0..5).collect(), 0, seed, |i| i == 4);
            assert_eq!(drawn, Some(4), "seed {seed}");
        }
    }

    #[test]
    fn nothing_else_to_draw_is_no_game() {
        assert_eq!(draw(vec![], 0, 1, |_| true), None);
        assert_eq!(draw(vec![0], 0, 1, |_| true), None);
        assert_eq!(draw(vec![0, 1, 2], 0, 1, |_| false), None);
        assert_eq!(draw(vec![0, 1], 0, 1, |_| true), Some(1));
    }
}
