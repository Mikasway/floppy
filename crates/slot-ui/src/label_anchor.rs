//! Where a real label is cut to its mould's well: centred, unless a centred cut would take the
//! title off its top.
//!
//! A US Super Nintendo scan (600x257, 2.33) in the Super Famicom / PAL well (about 2.92) loses
//! a fifth of its height to the crop; centred, a tenth goes off the top, where the title is
//! printed. Such a scan is cut from its top edge instead.

use std::path::Path;

use crate::art;

/// The share of a label's height a centred cut may take off its top and stay centred: 5%, about
/// a printed label's border. A scan in a well of its own shape loses under 1% (a PAL scan, 2.87,
/// in the PAL well, 2.92); 5% off the top is a well about 11% wider than the scan.
const TOP_CUT_MAX: f32 = 0.05;

/// `art::cover` for a label: centred, or from the top edge (see `TOP_CUT_MAX`).
pub(crate) fn label_cover(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = art::decode(path)?;
    art::cover_rgba_at(&src, sw, sh, w, h, top(sw, sh, w, h))
}

/// Where the kept rows sit, for `art::cover_rgba_at`: 0.5 centred, 0.0 from the top edge.
fn top(sw: u32, sh: u32, w: u32, h: u32) -> f32 {
    if sw == 0 || sh == 0 || w == 0 || h == 0 {
        return 0.5;
    }
    // The share of the scan's height a crop to the well removes (none for a narrower well).
    let cut = 1.0 - (sw as f32 / sh as f32) / (w as f32 / h as f32);
    if cut / 2.0 > TOP_CUT_MAX {
        0.0
    } else {
        0.5
    }
}

#[cfg(test)]
mod tests {
    use super::top;

    #[test]
    fn a_us_scan_in_the_pal_well_is_cut_from_the_top() {
        assert_eq!(top(600, 257, 269, 92), 0.0);
    }

    #[test]
    fn a_scan_near_its_well_stays_centred() {
        assert_eq!(top(600, 209, 269, 92), 0.5);
        assert_eq!(top(600, 257, 193, 86), 0.5);
    }

    #[test]
    fn a_well_narrower_than_the_scan_stays_centred() {
        assert_eq!(top(780, 200, 269, 92), 0.5);
    }

    #[test]
    fn the_line_is_a_tenth_of_the_height() {
        // 100 rows, 9 cut (4.5% off the top): centred; 11 cut (5.5%): from the top.
        assert_eq!(top(300, 100, 300, 91), 0.5);
        assert_eq!(top(300, 100, 300, 89), 0.0);
    }
}
