use slot_ui::UndoFace;

/// Where a legend face's ink starts and ends, and which end its button sits at.
#[derive(Clone, Copy, Debug)]
pub struct LegendInk {
    pub start: u32,
    pub end: u32,
    pub button_first: bool,
}

/// The button stands taller than the letters: the end whose first ink columns reach further up
/// and down holds it.
pub fn legend_ink(face: &UndoFace) -> LegendInk {
    let painted = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 16;
    let cols: Vec<u32> = (0..face.w).filter(|&x| (0..face.h).any(|y| painted(x, y))).collect();
    let tall = |xs: &[u32]| {
        let rows: Vec<u32> = (0..face.h).filter(|&y| xs.iter().any(|&x| painted(x, y))).collect();
        rows[rows.len() - 1] - rows[0]
    };
    let n = 8.min(cols.len() / 2);
    LegendInk {
        start: cols[0],
        end: cols[cols.len() - 1] + 1,
        button_first: tall(&cols[..n]) > tall(&cols[cols.len() - n..]),
    }
}
