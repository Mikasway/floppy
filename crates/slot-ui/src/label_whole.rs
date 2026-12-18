//! Where a real label sits on a home console's cart: whole.
//!
//! A scan rarely has its mould's well's exact shape. Cut to the well, a taller scan lost its title
//! off the top and its foot off the bottom; instead the label keeps the well's width and its own
//! height, hanging from the well's top and running down over the shell, as far as the mould's
//! floor (the first thing drawn below the recess, the SNES's slot or lower panel, less a margin).
//! A picture too tall even for that (a box cover) is shrunk whole to the floor, centred, the
//! recess showing either side. A flatter one sits whole at the well's top, the recess showing
//! below. A scan within `FILL_SLACK` of the well's shape fills the well as before.
//!
//! Only a mould given a floor (`HomeMould::floor`) places its label this way; every other one
//! fills its well. A label Floppy made itself (`house_mark`) is drawn for the well and fills it.

use std::path::Path;

/// How far (a share of the well's height) a scan's height at the well's width may be from the
/// well's and still fill it, cropped a row or two.
const FILL_SLACK: f64 = 0.03;

/// How a label is drawn in the rectangle `place` gives.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Cut to the well, as every label was.
    Fill,
    /// The whole picture, its own shape.
    Whole,
}

/// The label's rectangle on the face (x, y, w, h) and how it fits, for a well (x, y, w, h), the
/// row the label may not reach (`floor`, None to always fill the well) and the picture's size.
pub fn place(
    well: (u32, u32, u32, u32),
    floor: Option<u32>,
    scan: Option<(u32, u32)>,
) -> ((u32, u32, u32, u32), Fit) {
    let (x, y, w, h) = well;
    let (Some(floor), Some((sw, sh))) = (floor, scan) else {
        return (well, Fit::Fill);
    };
    if sw == 0 || sh == 0 || w == 0 || h == 0 {
        return (well, Fit::Fill);
    }
    let tall = (f64::from(w) * f64::from(sh) / f64::from(sw)).round();
    if (tall - f64::from(h)).abs() / f64::from(h) <= FILL_SLACK {
        return (well, Fit::Fill);
    }
    let tall = (tall as u32).max(1);
    let room = floor.saturating_sub(y).max(h);
    if tall <= room {
        return ((x, y, w, tall), Fit::Whole);
    }
    let narrow = ((f64::from(room) * f64::from(sw) / f64::from(sh)).round() as u32).clamp(1, w);
    ((x + (w - narrow) / 2, y, narrow, room), Fit::Whole)
}

/// The size `place` reads a label picture at: None for a label Floppy made for the well, or a
/// picture it cannot read, which then fills the well.
pub fn scan_dims(path: &Path) -> Option<(u32, u32)> {
    if crate::house_mark::is_house_label(path) {
        return None;
    }
    crate::label_shape::label_dims(path)
}

#[cfg(test)]
mod tests {
    use super::{place, Fit};

    /// The Super Famicom / PAL well and its floor.
    const WELL: (u32, u32, u32, u32) = (22, 11, 269, 92);
    const FLOOR: Option<u32> = Some(124);

    #[test]
    fn a_taller_scan_hangs_whole_from_the_well_top() {
        assert_eq!(place(WELL, FLOOR, Some((600, 230))), ((22, 11, 269, 103), Fit::Whole));
    }

    #[test]
    fn a_scan_within_three_percent_fills_the_well() {
        // 94 rows (2.2% over) and 90 (2.2% under) fill; 95 (3.3% over) does not.
        assert_eq!(place(WELL, FLOOR, Some((600, 209))), (WELL, Fit::Fill));
        assert_eq!(place(WELL, FLOOR, Some((600, 201))), (WELL, Fit::Fill));
        assert_eq!(place(WELL, FLOOR, Some((600, 212))).1, Fit::Whole);
    }

    #[test]
    fn a_picture_past_the_floor_is_shrunk_and_centred() {
        // 113 rows to the floor; 113 * 600 / 840 = 81 wide, 94 px of recess either side.
        assert_eq!(place(WELL, FLOOR, Some((600, 840))), ((116, 11, 81, 113), Fit::Whole));
    }

    #[test]
    fn a_label_reaching_the_floor_exactly_keeps_the_well_width() {
        // 269 * 252 / 600 = 113: the floor's very row.
        assert_eq!(place(WELL, FLOOR, Some((600, 252))), ((22, 11, 269, 113), Fit::Whole));
    }

    #[test]
    fn a_flatter_scan_sits_whole_at_the_top() {
        assert_eq!(place(WELL, FLOOR, Some((600, 60))), ((22, 11, 269, 27), Fit::Whole));
    }

    #[test]
    fn without_a_floor_or_a_size_the_well_is_filled() {
        assert_eq!(place(WELL, None, Some((600, 840))), (WELL, Fit::Fill));
        assert_eq!(place(WELL, FLOOR, None), (WELL, Fit::Fill));
        assert_eq!(place(WELL, FLOOR, Some((0, 10))), (WELL, Fit::Fill));
    }

    #[test]
    fn a_floor_above_the_well_foot_still_leaves_the_well_height() {
        // 92 rows, 92 * 600 / 230 = 240 wide.
        assert_eq!(place(WELL, Some(50), Some((600, 230))), ((36, 11, 240, 92), Fit::Whole));
    }
}
