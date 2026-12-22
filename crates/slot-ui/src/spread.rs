//! Spread footer rows: legends laid out across the whole screen, evenly apart, unless two words
//! would then read as one legend.

use crate::plate::{UndoFace, HINT_EDGE};

/// Two words side by side, with no button to part them, keep more than twice a word space.
pub const MIN_WORD_GAP: i32 = 24;
/// No two neighbouring legends come closer than four letter gaps of ink.
pub const MIN_LEGEND_GAP: i32 = 8;

/// A button sits nearer its own word than the next legend by at least this much.
pub const BUTTON_LEAD: i32 = 8;

/// Where a legend face's ink starts and ends, which end its button sits at, and the ink gap
/// between its button and its word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegendInk {
    pub start: u32,
    pub end: u32,
    pub button_first: bool,
    pub inner: u32,
}

/// The button stands taller than the letters: the end whose first ink columns reach further up
/// and down holds it.
pub fn legend_ink(face: &UndoFace) -> Option<LegendInk> {
    let painted = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 16;
    let cols: Vec<u32> = (0..face.w)
        .filter(|&x| (0..face.h).any(|y| painted(x, y)))
        .collect();
    if cols.len() < 2 {
        return None;
    }
    let tall = |xs: &[u32]| {
        let rows: Vec<u32> = (0..face.h)
            .filter(|&y| xs.iter().any(|&x| painted(x, y)))
            .collect();
        rows[rows.len() - 1] - rows[0]
    };
    let n = 8.min(cols.len() / 2);
    let button_first = tall(&cols[..n]) > tall(&cols[cols.len() - n..]);
    // The button's outline is unbroken: the first empty columns past it part it from the word.
    let steps: Vec<u32> = cols.windows(2).map(|p| p[1] - p[0] - 1).collect();
    let inner = match button_first {
        true => steps.iter().find(|&&s| s > 0),
        false => steps.iter().rev().find(|&&s| s > 0),
    };
    Some(LegendInk {
        start: cols[0],
        end: cols[cols.len() - 1] + 1,
        button_first,
        inner: inner.copied().unwrap_or(0),
    })
}

/// The ink gaps of the even spread, and for each the least it may shrink to: [`MIN_WORD_GAP`]
/// between two words, else the inner gap of the button there plus [`BUTTON_LEAD`].
fn floors(inks: &[LegendInk]) -> Vec<(bool, i32)> {
    (0..inks.len().saturating_sub(1))
        .map(|i| {
            let (a, b) = (inks[i], inks[i + 1]);
            let word = a.button_first && !b.button_first;
            let own = |l: LegendInk, there: bool| if there { l.inner as i32 } else { 0 };
            let button = own(a, !a.button_first).max(own(b, b.button_first));
            match word {
                true => (true, MIN_WORD_GAP),
                false => (false, (button + BUTTON_LEAD).max(MIN_LEGEND_GAP)),
            }
        })
        .collect()
}

fn even_xs(widths: &[u32], room: f32) -> (Vec<f32>, f32) {
    let seen = |w: u32| w.saturating_sub(HINT_EDGE) as f32;
    let total: f32 = widths.iter().map(|&w| seen(w)).sum();
    let scale = (room / total).min(1.0);
    let gap = ((room - total * scale) / (widths.len() - 1) as f32).max(0.0);
    let mut x = 0.0f32;
    let mut xs = Vec::with_capacity(widths.len());
    for &w in widths {
        xs.push(x.round());
        x += seen(w) * scale + gap;
    }
    (xs, scale)
}

fn ink_gaps(xs: &[f32], inks: &[LegendInk]) -> Vec<i32> {
    (0..xs.len().saturating_sub(1))
        .map(|i| (xs[i + 1] as i32 + inks[i + 1].start as i32) - (xs[i] as i32 + inks[i].end as i32))
        .collect()
}

/// How many of the legends `widths` wide, from the first, stand on a bar `room` wide at their own
/// size and [`MIN_WORD_GAP`] apart. The others go to a second row.
pub fn legends_on_bar(widths: &[u32], room: f32) -> usize {
    let mut end = 0.0;
    widths
        .iter()
        .take_while(|&&w| {
            end += w.saturating_sub(HINT_EDGE) as f32;
            let fits = end <= room;
            end += MIN_WORD_GAP as f32;
            fits
        })
        .count()
}

/// The left edge of each legend `widths` wide across `room`, and the row's scale. The legends
/// stand evenly apart; only when that leaves two words closer than [`MIN_WORD_GAP`] with no button
/// between them do the pairs parted by a button give them room, never closer than the button's
/// own gap to its word plus [`BUTTON_LEAD`]. A row that fits keeps every pixel of the even spread.
pub fn spread_xs(widths: &[u32], inks: &[Option<LegendInk>], room: f32) -> (Vec<f32>, f32) {
    let (mut xs, scale) = even_xs(widths, room);
    let inks: Option<Vec<LegendInk>> = inks.iter().copied().collect();
    let (Some(inks), 1.0) = (inks, scale) else {
        return (xs, scale);
    };
    if inks.len() != xs.len() {
        return (xs, scale);
    }
    let even = ink_gaps(&xs, &inks);
    // A word ends a legend whose button comes first, and starts one whose button comes last.
    let floors = floors(&inks);
    let words: Vec<bool> = floors.iter().map(|f| f.0).collect();
    let mut gaps = even.clone();
    loop {
        let short = (0..gaps.len())
            .filter(|&i| words[i] && gaps[i] < MIN_WORD_GAP)
            .min_by_key(|&i| gaps[i]);
        let donor = (0..gaps.len())
            .filter(|&i| !words[i] && gaps[i] > floors[i].1)
            .max_by_key(|&i| (gaps[i], std::cmp::Reverse(i)));
        let (Some(short), Some(donor)) = (short, donor) else {
            break;
        };
        gaps[donor] -= 1;
        gaps[short] += 1;
    }
    let mut shift = 0;
    for i in 0..gaps.len() {
        shift += gaps[i] - even[i];
        xs[i + 1] += shift as f32;
    }
    (xs, scale)
}
