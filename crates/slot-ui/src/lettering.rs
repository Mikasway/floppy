//! Pixel mode's own lettering: bitmap fonts drawn only at whole scales, so every one of
//! their pixels is a square of screen pixels and no edge ever lands between two.
//!
//! T2 (titles) is eight rows tall, shaded top to bottom, with a black drop shadow one font
//! pixel down and right. T3 (menu labels and titles) is ten rows tall with the same shading.
//! S2 (small words) is six rows tall and flat. All are capitals only. Text that doesn't fit
//! can step down to a smaller whole size or wrap.
//!
//! In the label mode (pixel mode off) every function here hands over to [`crate::text`]
//! untouched, so nothing it draws changes.

use std::collections::HashMap;
use std::sync::OnceLock;

use fontdue::Font;

use crate::icon::{check_gold, CHECK_INK};
use crate::plate::UndoFace;
use crate::quick_menu::{DIM_INK, FAINT_INK};
use crate::text::{self, Layout};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// T2: eight rows, shaded.
    Title,
    /// S2: six rows, flat.
    Small,
    /// T3: ten rows, shaded like T2.
    Tall,
}

/// A face at a whole scale: each of its pixels is `scale` screen pixels square.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Size {
    pub face: Face,
    pub scale: u32,
}

impl Size {
    pub const T2X3: Size = Size {
        face: Face::Title,
        scale: 3,
    };
    pub const T2X2: Size = Size {
        face: Face::Title,
        scale: 2,
    };
    pub const S2X3: Size = Size {
        face: Face::Small,
        scale: 3,
    };
    pub const T3X2: Size = Size {
        face: Face::Tall,
        scale: 2,
    };
    pub const S2X2: Size = Size {
        face: Face::Small,
        scale: 2,
    };

    /// The capitals' height on screen.
    pub fn cap_px(self) -> u32 {
        font(self.face).cap * self.scale
    }

    /// From one line's top to the next one's: a free font pixel under the shadow.
    pub fn line_pitch(self) -> u32 {
        (font(self.face).cap + 2) * self.scale
    }
}

/// Largest first: the sizes a text steps down through.
const LADDER: [Size; 3] = [Size::T3X2, Size::T2X2, Size::S2X2];

/// The size that stands in for a label-font size: menus (30 px) and titles (24 px) take
/// T3 x2 (20 px), values and messages (18 to 22 px) T2 x2, legends and small words S2 x2.
pub fn size_for(px: f32) -> Size {
    if px >= 24.0 {
        Size::T3X2
    } else if px >= 18.0 {
        Size::T2X2
    } else {
        Size::S2X2
    }
}

/// The sizes between `max_px` and `min_px`, largest first; at least one.
fn steps(max_px: f32, min_px: f32) -> Vec<Size> {
    let (top, bottom) = (size_for(max_px), size_for(min_px.min(max_px)));
    let at = |s: Size| LADDER.iter().position(|l| *l == s).unwrap_or(0);
    LADDER[at(top)..=at(bottom).max(at(top))].to_vec()
}

// ----- the fonts ---------------------------------------------------------------------------

struct Glyph {
    /// Advance in font pixels.
    w: u32,
    /// Lit font pixels, x right, y down from the capitals' top (an accent is above 0, a tail
    /// or cedilla below `cap`).
    px: Vec<(i32, i32)>,
}

struct BitFont {
    cap: u32,
    gap: u32,
    glyphs: HashMap<char, Glyph>,
}

impl BitFont {
    fn glyph(&self, ch: char) -> &Glyph {
        self.glyphs
            .get(&ch)
            .or_else(|| alias(ch).and_then(|a| self.glyphs.get(&a)))
            .unwrap_or(&self.glyphs[&'?'])
    }

    fn advance(&self, line: &str) -> u32 {
        let n = line.chars().count() as u32;
        line.chars().map(|c| self.glyph(c).w).sum::<u32>() + self.gap * n.saturating_sub(1)
    }
}

const ALIASES: &[(char, char)] = &[
    ('\u{2019}', '\''),
    ('\u{2018}', '\''),
    ('\u{ab}', '"'),
    ('\u{bb}', '"'),
    ('\u{201c}', '"'),
    ('\u{201d}', '"'),
    ('\u{2013}', '-'),
    ('\u{2014}', '-'),
];

fn alias(ch: char) -> Option<char> {
    ALIASES.iter().find_map(|&(key, target)| (key == ch).then_some(target))
}

/// Rows of `#` (lit) and `.` (clear), top first, separated by spaces.
fn rows(src: &str) -> Glyph {
    let rows: Vec<&str> = src.split(' ').collect();
    let mut px = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if c == '#' {
                px.push((x as i32, y as i32));
            }
        }
    }
    Glyph {
        w: rows[0].chars().count() as u32,
        px,
    }
}

fn build(
    cap: u32,
    gap: u32,
    space: u32,
    table: &[(char, &str)],
    marks: &[(Mark, &str)],
) -> BitFont {
    let mut glyphs: HashMap<char, Glyph> = table.iter().map(|(c, s)| (*c, rows(s))).collect();
    glyphs.insert(
        ' ',
        Glyph {
            w: space,
            px: Vec::new(),
        },
    );
    // An accented capital is its letter with the accent drawn over (or the cedilla under) it.
    for (ch, base, mark) in ACCENTED {
        let Some(src) = marks.iter().find(|(m, _)| m == mark).map(|(_, s)| rows(s)) else {
            continue;
        };
        let Some(b) = glyphs.get(base) else { continue };
        let mark_h = src.px.iter().map(|p| p.1 + 1).max().unwrap_or(0);
        let ox = (b.w as i32 - src.w as i32).div_euclid(2);
        let oy = match mark {
            Mark::Cedilla => cap as i32,
            // The À's stands on its letter: over the A's rounded top a free row reads as a gap.
            Mark::Grave if *base == 'A' => -mark_h,
            // One free row over the capital (T2's and S2's diaeresis are one row: two up).
            _ => -mark_h - 1,
        };
        // An accent wider than its letter (Î, Ï) widens the glyph: it never leans on the letter
        // before.
        let shift = (-ox).max(0);
        let mut px: Vec<_> = b.px.iter().map(|(x, y)| (x + shift, *y)).collect();
        px.extend(src.px.iter().map(|(x, y)| (x + ox + shift, y + oy)));
        let w = b.w.max(src.w);
        glyphs.insert(*ch, Glyph { w, px });
    }
    BitFont { cap, gap, glyphs }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Mark {
    Acute,
    Grave,
    Circumflex,
    Diaeresis,
    Cedilla,
    Tilde,
}

const ACCENTED: &[(char, char, Mark)] = &[
    ('\u{c9}', 'E', Mark::Acute),
    ('\u{c8}', 'E', Mark::Grave),
    ('\u{ca}', 'E', Mark::Circumflex),
    ('\u{cb}', 'E', Mark::Diaeresis),
    ('\u{c0}', 'A', Mark::Grave),
    ('\u{c1}', 'A', Mark::Acute),
    ('\u{c2}', 'A', Mark::Circumflex),
    ('\u{c4}', 'A', Mark::Diaeresis),
    ('\u{c3}', 'A', Mark::Tilde),
    ('\u{c7}', 'C', Mark::Cedilla),
    ('\u{d9}', 'U', Mark::Grave),
    ('\u{da}', 'U', Mark::Acute),
    ('\u{db}', 'U', Mark::Circumflex),
    ('\u{dc}', 'U', Mark::Diaeresis),
    ('\u{cc}', 'I', Mark::Grave),
    ('\u{cd}', 'I', Mark::Acute),
    ('\u{ce}', 'I', Mark::Circumflex),
    ('\u{cf}', 'I', Mark::Diaeresis),
    ('\u{d2}', 'O', Mark::Grave),
    ('\u{d3}', 'O', Mark::Acute),
    ('\u{d4}', 'O', Mark::Circumflex),
    ('\u{d6}', 'O', Mark::Diaeresis),
    ('\u{d5}', 'O', Mark::Tilde),
    ('\u{d1}', 'N', Mark::Tilde),
    ('\u{dd}', 'Y', Mark::Acute),
    ('\u{178}', 'Y', Mark::Diaeresis),
];

/// T2, as drawn in art-work/pixel-refonte (pixel-bc-v3.html); the glyphs after the arrows are
/// new, in the same hand: the keyboard's symbols, the minus sign, the times sign and the OE.
const T2: &[(char, &str)] = &[
    (
        'A',
        ".####. ###### ##..## ##..## ###### ##..## ##..## ##..##",
    ),
    (
        'B',
        "#####. ###### ##..## #####. ##..## ##..## ###### #####.",
    ),
    (
        'C',
        ".##### ###### ##.... ##.... ##.... ##.... ###### .#####",
    ),
    (
        'D',
        "####.. #####. ##.### ##..## ##..## ##.### #####. ####..",
    ),
    (
        'E',
        "###### ###### ##.... #####. ##.... ##.... ###### ######",
    ),
    (
        'F',
        "###### ###### ##.... #####. ##.... ##.... ##.... ##....",
    ),
    (
        'G',
        ".##### ###### ##.... ##.### ##.### ##..## ###### .#####",
    ),
    (
        'H',
        "##..## ##..## ##..## ###### ###### ##..## ##..## ##..##",
    ),
    ('I', "#### #### .##. .##. .##. .##. #### ####"),
    (
        'J',
        "..#### ..#### ....## ....## ....## ##..## ###### .####.",
    ),
    (
        'K',
        "##..## ##.##. ####.. ###... ####.. ##.##. ##..## ##..##",
    ),
    (
        'L',
        "##.... ##.... ##.... ##.... ##.... ##.... ###### ######",
    ),
    (
        'M',
        "##...## ###.### ####### ##.#.## ##.#.## ##...## ##...## ##...##",
    ),
    (
        'N',
        "##..## ###.## ###.## ###### ##.### ##.### ##..## ##..##",
    ),
    (
        'O',
        ".####. ###### ##..## ##..## ##..## ##..## ###### .####.",
    ),
    (
        'P',
        "#####. ###### ##..## ##..## ###### #####. ##.... ##....",
    ),
    (
        'Q',
        ".####. ###### ##..## ##..## ##..## ##.### ###### .##### ....##",
    ),
    (
        'R',
        "#####. ###### ##..## ##..## ###### #####. ##.##. ##..##",
    ),
    (
        'S',
        ".##### ###### ##.... #####. .##### ....## ###### #####.",
    ),
    (
        'T',
        "###### ###### ..##.. ..##.. ..##.. ..##.. ..##.. ..##..",
    ),
    (
        'U',
        "##..## ##..## ##..## ##..## ##..## ##..## ###### .####.",
    ),
    (
        'V',
        "##..## ##..## ##..## ##..## ##..## .####. .####. ..##..",
    ),
    (
        'W',
        "##...## ##...## ##...## ##.#.## ##.#.## ####### ###.### ##...##",
    ),
    (
        'X',
        "##..## ##..## .####. ..##.. ..##.. .####. ##..## ##..##",
    ),
    (
        'Y',
        "##..## ##..## ##..## ###### .####. ..##.. ..##.. ..##..",
    ),
    (
        'Z',
        "###### ###### ...### ..###. .###.. ###... ###### ######",
    ),
    (
        '0',
        ".####. ###### ##..## ##.### ###.## ##..## ###### .####.",
    ),
    ('1', ".##. ###. ###. .##. .##. .##. #### ####"),
    (
        '2',
        ".####. ###### ##..## ...### ..###. .###.. ###### ######",
    ),
    (
        '3',
        "#####. ###### ....## ..###. ..#### ....## ###### #####.",
    ),
    (
        '4',
        "...##. ..###. .####. ##.##. ###### ###### ...##. ...##.",
    ),
    (
        '5',
        "###### ###### ##.... #####. ###### ....## ###### #####.",
    ),
    (
        '6',
        ".####. #####. ##.... #####. ###### ##..## ###### .####.",
    ),
    (
        '7',
        "###### ###### ....## ...##. ..##.. ..##.. ..##.. ..##..",
    ),
    (
        '8',
        ".####. ###### ##..## .####. ###### ##..## ###### .####.",
    ),
    (
        '9',
        ".####. ###### ##..## ###### .##### ....## .##### .####.",
    ),
    ('.', ".. .. .. .. .. .. ## ##"),
    (',', ".. .. .. .. .. .. ## ## .# #."),
    (':', ".. .. ## ## .. .. ## ##"),
    (';', ".. .. ## ## .. .. ## ## .# #."),
    ('\u{b7}', ".. .. .. ## ##"),
    ('!', "## ## ## ## ## .. ## ##"),
    (
        '?',
        ".####. ###### ....## ...##. ..##.. ...... ..##.. ..##..",
    ),
    ('\'', "## ## #."),
    ('"', "##.## ##.## #..#."),
    ('-', ".... .... .... #### ####"),
    ('+', "...... ..##.. ..##.. ###### ###### ..##.. ..##.."),
    (
        '/',
        "....## ....## ...##. ..##.. ..##.. .##... ##.... ##....",
    ),
    ('(', "..## .##. ##.. ##.. ##.. ##.. .##. ..##"),
    (')', "##.. .##. ..## ..## ..## ..## .##. ##.."),
    (
        '&',
        ".###... ##.##.. ##.##.. .###... ####.## ##.###. ##..##. .###.##",
    ),
    (
        '%',
        "##...## ##..##. ....##. ...##.. ..##... .##.... .##..## ##...##",
    ),
    (
        '_',
        "...... ...... ...... ...... ...... ...... ...... ######",
    ),
    (
        '\u{2026}',
        "........ ........ ........ ........ ........ ........ ##.##.## ##.##.##",
    ),
    (
        '\u{25b6}',
        "##.... ###... ####.. #####. #####. ####.. ###... ##....",
    ),
    (
        '\u{25c0}',
        "....## ...### ..#### .##### .##### ..#### ...### ....##",
    ),
    (
        '\u{25b2}',
        "........ ........ ...##... ..####.. .######. ######## ######## ........",
    ),
    (
        '\u{25bc}',
        "........ ######## ######## .######. ..####.. ...##... ........ ........",
    ),
    // New in this port.
    (
        '\u{152}',
        ".####### ######## ##..##.. ##..#### ##..#### ##..##.. ######## .#######",
    ),
    ('\u{2212}', "...... ...... ...... ###### ######"),
    ('\u{d7}', "...... ...... ##..## .####. ..##.. .####. ##..##"),
    (
        '@',
        ".####. ##..## ##.### ##.### ##.### ##.... ###### .#####",
    ),
    (
        '#',
        ".##.##. .##.##. ####### .##.##. .##.##. ####### .##.##. .##.##.",
    ),
    ('$', "..##.. .##### ##.... .####. ....## #####. ..##.."),
    ('^', "..##.. .####. ##..##"),
    ('*', "...... ##..## .####. ###### .####. ##..##"),
    ('`', "##. .##"),
    ('~', "...... ...... ...... .###.# ###### #.###."),
    ('[', "#### #### ##.. ##.. ##.. ##.. #### ####"),
    (']', "#### #### ..## ..## ..## ..## #### ####"),
    (
        '\\',
        "##.... ##.... .##... ..##.. ..##.. ...##. ....## ....##",
    ),
    ('|', "## ## ## ## ## ## ## ##"),
    ('{', "..### .##.. .##.. ##... ##... .##.. .##.. ..###"),
    ('}', "###.. ..##. ..##. ...## ...## ..##. ..##. ###.."),
    (
        '<',
        "....## ...##. ..##.. .##... .##... ..##.. ...##. ....##",
    ),
    (
        '>',
        "##.... .##... ..##.. ...##. ...##. ..##.. .##... ##....",
    ),
    ('=', "...... ...... ###### ###### ...... ###### ######"),
    (
        '\u{20ac}',
        "..#### .##### ##.... #####. ##.... #####. .##### ..####",
    ),
    (
        '\u{a3}',
        "..###. .##.## .##... ####.. .##... .##... ###### ######",
    ),
    (
        '\u{a5}',
        "##..## ##..## .####. ###### ..##.. ###### ..##.. ..##..",
    ),
    ('\u{a2}', "..##.. .##### ##.##. ##.... ##.##. .##### ..##.."),
];

const T2_MARKS: &[(Mark, &str)] = &[
    (Mark::Acute, "...## ..##."),
    (Mark::Grave, "##... .##.."),
    (Mark::Circumflex, ".###. ##.##"),
    (Mark::Diaeresis, "##.##"),
    (Mark::Cedilla, "..##. ...## ..##."),
    // New in this port.
    (Mark::Tilde, ".##.# #.##."),
];

/// S2, as drawn in art-work/pixel-refonte (pixel-bc-v3.html); the minus sign, the OE and the
/// keyboard's symbols the special keys name are new, in the same hand.
const S2: &[(char, &str)] = &[
    ('A', ".##. #..# #..# #### #..# #..#"),
    ('B', "###. #..# ###. #..# #..# ###."),
    ('C', ".### #... #... #... #... .###"),
    ('D', "###. #..# #..# #..# #..# ###."),
    ('E', "#### #... ###. #... #... ####"),
    ('F', "#### #... ###. #... #... #..."),
    ('G', ".### #... #... #.## #..# .###"),
    ('H', "#..# #..# #### #..# #..# #..#"),
    ('I', "### .#. .#. .#. .#. ###"),
    ('J', "...# ...# ...# ...# #..# .##."),
    ('K', "#..# #.#. ##.. #.#. #..# #..#"),
    ('L', "#... #... #... #... #... ####"),
    ('M', "#...# ##.## #.#.# #...# #...# #...#"),
    ('N', "#..# ##.# #.## #..# #..# #..#"),
    ('O', ".##. #..# #..# #..# #..# .##."),
    ('P', "###. #..# #..# ###. #... #..."),
    ('Q', ".##. #..# #..# #..# #.#. .#.#"),
    ('R', "###. #..# #..# ###. #.#. #..#"),
    ('S', ".### #... .##. ...# ...# ###."),
    ('T', "##### ..#.. ..#.. ..#.. ..#.. ..#.."),
    ('U', "#..# #..# #..# #..# #..# .##."),
    ('V', "#...# #...# #...# .#.#. .#.#. ..#.."),
    ('W', "#...# #...# #...# #.#.# ##.## #...#"),
    ('X', "#..# #..# .##. .##. #..# #..#"),
    ('Y', "#...# #...# .#.#. ..#.. ..#.. ..#.."),
    ('Z', "#### ...# ..#. .#.. #... ####"),
    // Narrower than the O, and open: with a bar across its middle it read as an 8.
    ('0', ".#. #.# #.# #.# #.# .#."),
    ('1', ".#. ##. .#. .#. .#. ###"),
    ('2', ".##. #..# ..#. .#.. #... ####"),
    ('3', "###. ...# .##. ...# ...# ###."),
    ('4', "..#. .##. #.#. #### ..#. ..#."),
    ('5', "#### #... ###. ...# ...# ###."),
    ('6', ".##. #... ###. #..# #..# .##."),
    ('7', "#### ...# ..#. ..#. .#.. .#.."),
    ('8', ".##. #..# .##. #..# #..# .##."),
    ('9', ".##. #..# #..# .### ...# .##."),
    ('.', ". . . . . #"),
    (',', ".. .. .. .. .. .# #."),
    (':', ". . # . . #"),
    (';', ".. .. .# .. .. .# #."),
    ('\u{b7}', ". . . #"),
    ('!', "# # # # . #"),
    ('?', ".##. #..# ..#. .#.. .... .#.."),
    ('\'', "# #"),
    ('"', "#.# #.#"),
    ('-', "... ... ... ###"),
    ('+', "... ... .#. ### .#."),
    ('/', "...# ...# ..#. .#.. #... #..."),
    ('(', ".# #. #. #. #. .#"),
    (')', "#. .# .# .# .# #."),
    ('&', ".#.. #.#. .#.. #.## #..# .##."),
    ('%', "#..# ...# ..#. .#.. #... #..#"),
    ('_', ".... .... .... .... .... ####"),
    ('\u{2026}', "..... ..... ..... ..... ..... #.#.#"),
    ('\u{25b6}', "#.. ##. ### ### ##. #.."),
    ('\u{25c0}', "..# .## ### ### .## ..#"),
    ('\u{25b2}', "...... ...... ..##.. .####. ###### ......"),
    ('\u{25bc}', "...... ...... ###### .####. ..##.. ......"),
    ('\u{d7}', "... ... #.# .#. #.# ..."),
    // New in this port.
    ('\u{152}', ".#### #.#.. #.### #.#.. #.#.. .####"),
    ('\u{2212}', ".... .... .... ####"),
    ('#', ".#.#. ##### .#.#. .#.#. ##### .#.#."),
    ('=', "... ... ### ... ###"),
    ('*', "... #.# .#. #.#"),
    ('@', ".##. #..# #.## #.## #... .###"),
    ('<', "..# .#. #.. #.. .#. ..#"),
    ('>', "#.. .#. ..# ..# .#. #.."),
    ('[', "## #. #. #. #. ##"),
    (']', "## .# .# .# .# ##"),
    ('{', ".## .#. #.. .#. .#. .##"),
    ('}', "##. .#. ..# .#. .#. ##."),
    ('$', ".#. .## #.. .#. ..# ##. .#."),
    ('^', ".#. #.#"),
    ('~', ".... .... .#.# #.#."),
    ('|', "# # # # # #"),
    ('\\', "#... #... .#.. ..#. ...# ...#"),
    ('`', "#. .#"),
    ('\u{20ac}', ".### #... ###. #... ###. .###"),
    ('\u{a3}', ".##. #... ###. #... #... ####"),
    ('\u{a5}', "#...# .#.#. ##### ..#.. ##### ..#.."),
    ('\u{a2}', ".#. .## #.. #.. .## .#."),
];

const S2_MARKS: &[(Mark, &str)] = &[
    (Mark::Acute, "..# .#."),
    (Mark::Grave, "#.. .#."),
    (Mark::Circumflex, ".#. #.#"),
    (Mark::Diaeresis, "#.#"),
    (Mark::Cedilla, ".#. #.."),
    // New in this port.
    (Mark::Tilde, ".#.# #.#."),
];

/// T3, the T2 hand on ten rows for 20 px at scale 2: drawn glyph by glyph, not scaled from T2.
/// Most letters are 7 wide (M and W are 10) with 2-pixel stems, and the bars on top, in the middle and
/// at the bottom are 2 rows, so the counters above and under the middle are 2 rows each. The
/// tails and the comma go under the capitals, and most accents occupy three rows above them.
const T3: &[(char, &str)] = &[
    ('A', ".#####. ####### ##...## ##...## ####### ####### ##...## ##...## ##...## ##...##"),
    ('B', "######. ####### ##...## ##...## ######. ####### ##...## ##...## ####### ######."),
    ('C', ".###### ####### ##..... ##..... ##..... ##..... ##..... ##..... ####### .######"),
    ('D', "#####.. ######. ##..### ##...## ##...## ##...## ##...## ##..### ######. #####.."),
    ('E', "####### ####### ##..... ##..... ######. ######. ##..... ##..... ####### #######"),
    ('F', "####### ####### ##..... ##..... ######. ######. ##..... ##..... ##..... ##....."),
    ('G', ".###### ####### ##..... ##..... ##..### ##..### ##...## ##...## ####### .######"),
    ('H', "##...## ##...## ##...## ##...## ####### ####### ##...## ##...## ##...## ##...##"),
    ('I', "#### #### .##. .##. .##. .##. .##. .##. #### ####"),
    ('J', "..##### ..##### .....## .....## .....## .....## ##...## ##...## ####### .#####."),
    ('K', "##...## ##..### ##.###. #####.. ####... ####... #####.. ##.###. ##..### ##...##"),
    ('L', "##..... ##..... ##..... ##..... ##..... ##..... ##..... ##..... ####### #######"),
    (
        'M',
        "##......## ###....### ####..#### ##.####.## ##..##..## ##..##..## ##......## ##......## ##......## ##......##",
    ),
    ('N', "##...## ###..## ####.## ####.## ##.#### ##.#### ##..### ##..### ##...## ##...##"),
    ('O', ".#####. ####### ##...## ##...## ##...## ##...## ##...## ##...## ####### .#####."),
    ('P', "######. ####### ##...## ##...## ####### ######. ##..... ##..... ##..... ##....."),
    (
        'Q',
        ".#####. ####### ##...## ##...## ##...## ##...## ##...## ##.#### ####### .###### .....##",
    ),
    ('R', "######. ####### ##...## ##...## ####### ######. ##.##.. ##..##. ##...## ##...##"),
    ('S', ".###### ####### ##..... ##..... ######. .###### .....## .....## ####### ######."),
    ('T', "###### ###### ..##.. ..##.. ..##.. ..##.. ..##.. ..##.. ..##.. ..##.."),
    ('U', "##...## ##...## ##...## ##...## ##...## ##...## ##...## ##...## ####### .#####."),
    ('V', "##...## ##...## ##...## ##...## ##...## ##...## .##.##. .#####. ..###.. ..###.."),
    (
        'W',
        "##......## ##......## ##......## ##......## ##..##..## ##..##..## ##.####.## ####..#### ###....### ##......##",
    ),
    ('X', "##...## ##...## .##.##. .##.##. ..###.. ..###.. .##.##. .##.##. ##...## ##...##"),
    ('Y', "##..## ##..## ##..## ###### .####. ..##.. ..##.. ..##.. ..##.. ..##.."),
    ('Z', "####### ####### ....### ...###. ...##.. ..##... .###... ###.... ####### #######"),
    // Open, or it reads as an 8; a column narrower than the O.
    ('0', ".####. ###### ##..## ##..## ##..## ##..## ##..## ##..## ###### .####."),
    ('1', ".##. ###. ###. .##. .##. .##. .##. .##. #### ####"),
    ('2', ".#####. ####### ##...## .....## ....### ...###. ..###.. .###... ####### #######"),
    ('3', "######. ####### .....## .....## ..####. ..##### .....## .....## ####### ######."),
    ('4', "....##. ...###. ..####. .##.##. ##..##. ####### ####### ....##. ....##. ....##."),
    ('5', "####### ####### ##..... ##..... ######. ####### .....## .....## ####### ######."),
    ('6', ".#####. ######. ##..... ##..... ######. ####### ##...## ##...## ####### .#####."),
    ('7', "####### ####### .....## ....### ...###. ..###.. ..##... ..##... ..##... ..##..."),
    ('8', ".#####. ####### ##...## ##...## .#####. ####### ##...## ##...## ####### .#####."),
    ('9', ".#####. ####### ##...## ##...## ####### .###### .....## .....## .###### .#####."),
    ('.', ".. .. .. .. .. .. .. .. ## ##"),
    (',', ".. .. .. .. .. .. .. .. ## ## .# #."),
    (':', ".. .. .. ## ## .. .. .. ## ##"),
    (';', ".. .. .. ## ## .. .. .. ## ## .# #."),
    ('\u{b7}', ".. .. .. .. ## ##"),
    ('!', "## ## ## ## ## ## ## .. ## ##"),
    ('?', ".####. ###### ##..## ....## ...##. ..##.. ..##.. ...... ..##.. ..##.."),
    ('\'', "## ## ## #."),
    ('"', "##.## ##.## ##.## #..#."),
    ('-', ".... .... .... .... #### ####"),
    ('+', "...... ...... ..##.. ..##.. ###### ###### ..##.. ..##.."),
    ('/', "....## ....## ...##. ...##. ..##.. ..##.. .##... .##... ##.... ##...."),
    ('(', "..## .##. ##.. ##.. ##.. ##.. ##.. ##.. .##. ..##"),
    (')', "##.. .##. ..## ..## ..## ..## ..## ..## .##. ##.."),
    ('&', ".###... ##.##.. ##.##.. .###... .##.... ####.## ##.###. ##..##. ##.#### .###.##"),
    ('%', "###..## #.#..## ###.##. ...##.. ...##.. ..##... ..##... .##.### ##..#.# ##..###"),
    ('_', "...... ...... ...... ...... ...... ...... ...... ...... ...... ######"),
    (
        '\u{2026}',
        "........ ........ ........ ........ ........ ........ ........ ........ ##.##.## ##.##.##",
    ),
    ('\u{25b6}', "##.... ###... ####.. #####. ###### ###### #####. ####.. ###... ##...."),
    ('\u{25c0}', "....## ...### ..#### .##### ###### ###### .##### ..#### ...### ....##"),
    (
        '\u{25b2}',
        ".......... .......... ....##.... ...####... ..######.. .########. ########## ##########",
    ),
    (
        '\u{25bc}',
        ".......... .......... ########## ########## .########. ..######.. ...####... ....##....",
    ),
    (
        '\u{152}',
        ".######## ######### ##...##.. ##...##.. ##...#### ##...#### ##...##.. ##...##.. ######### .########",
    ),
    ('\u{2212}', "...... ...... ...... ...... ###### ######"),
    ('\u{d7}', "...... ...... ##..## .####. ..##.. ..##.. .####. ##..##"),
    ('@', ".#####. ####### ##...## ##.#### ##.#### ##.#### ##..... ##..... ####### .######"),
    ('#', ".##.##. .##.##. ####### ####### .##.##. .##.##. ####### ####### .##.##. .##.##."),
    ('$', "...##.. .###### ##..... ##..... .#####. .....## .....## ######. ...##.."),
    ('^', "..##.. .####. ##..##"),
    ('*', "...... ##..## .####. ###### ###### .####. ##..##"),
    ('`', "##. .##"),
    ('~', "...... ...... ...... ...... .##..# ###### #..##."),
    ('[', "#### #### ##.. ##.. ##.. ##.. ##.. ##.. #### ####"),
    (']', "#### #### ..## ..## ..## ..## ..## ..## #### ####"),
    ('\\', "##.... ##.... .##... .##... ..##.. ..##.. ...##. ...##. ....## ....##"),
    ('|', "## ## ## ## ## ## ## ## ## ##"),
    ('{', "..### .##.. .##.. .##.. ##... ##... .##.. .##.. .##.. ..###"),
    ('}', "###.. ..##. ..##. ..##. ...## ...## ..##. ..##. ..##. ###.."),
    ('<', "....## ...##. ..##.. .##... ##.... ##.... .##... ..##.. ...##. ....##"),
    ('>', "##.... .##... ..##.. ...##. ....## ....## ...##. ..##.. .##... ##...."),
    ('=', "...... ...... ###### ###### ...... ...... ###### ######"),
    ('\u{20ac}', "..##### .###### ##..... ######. ##..... ##..... ######. ##..... .###### ..#####"),
    ('\u{a3}', ".####.. ##..##. ##..... ##..... #####.. .##.... .##.... .##.... ####### #######"),
    ('\u{a5}', "##..## ##..## ##..## .####. ###### ..##.. ###### ..##.. ..##.. ..##.."),
    ('\u{a2}', "...##. .##### ##.... ##.... ##.... ##.... .##### ...##."),
];

/// T3's accents: three rows (the diaeresis and the tilde two), to read on ten-row capitals.
const T3_MARKS: &[(Mark, &str)] = &[
    (Mark::Acute, "...## ..##. .##.."),
    (Mark::Grave, "##... .##.. ..##."),
    (Mark::Circumflex, "..#.. .###. ##.##"),
    (Mark::Diaeresis, "##.## ##.##"),
    (Mark::Cedilla, "..##. ...## ..##."),
    (Mark::Tilde, ".##.# #.##."),
];

fn font(face: Face) -> &'static BitFont {
    static TITLE: OnceLock<BitFont> = OnceLock::new();
    static SMALL: OnceLock<BitFont> = OnceLock::new();
    static TALL: OnceLock<BitFont> = OnceLock::new();
    match face {
        Face::Title => TITLE.get_or_init(|| build(8, 1, 4, T2, T2_MARKS)),
        Face::Small => SMALL.get_or_init(|| build(6, 1, 3, S2, S2_MARKS)),
        Face::Tall => TALL.get_or_init(|| build(10, 1, 4, T3, T3_MARKS)),
    }
}

/// Whether `face` draws `ch` itself (else it prints a question mark).
pub fn has_glyph(face: Face, ch: char) -> bool {
    let f = font(face);
    f.glyphs.contains_key(&ch) || alias(ch).is_some_and(|a| f.glyphs.contains_key(&a))
}

/// The glyph's lit pixels at scale 1, as (x, y) from the capitals' top left.
pub fn glyph_pixels(face: Face, ch: char) -> Vec<(i32, i32)> {
    font(face).glyph(ch).px.clone()
}

/// Encoded characters, including the punctuation aliases used by the renderer.
pub fn supported_chars(face: Face) -> Vec<char> {
    let f = font(face);
    let mut chars: Vec<_> = f.glyphs.keys().copied().collect();
    chars.extend(ALIASES.iter().map(|&(ch, _)| ch).filter(|&ch| has_glyph(face, ch)));
    chars.sort_unstable();
    chars
}

// ----- measuring and fitting ---------------------------------------------------------------

/// The line's width on screen at `size`, its shadow included.
pub fn advance_px(size: Size, line: &str) -> u32 {
    match pen_px(size, line) {
        0 => 0,
        w => w + size.scale,
    }
}

/// From the line's first pixel to its last, shadow left out.
pub fn pen_px(size: Size, line: &str) -> u32 {
    font(size.face).advance(line) * size.scale
}

/// The space between two letters on screen.
pub fn gap_px(size: Size) -> u32 {
    font(size.face).gap * size.scale
}

/// Where the capitals' top lands in a face `h` tall holding `lines` lines: the block centred,
/// moved down far enough for an accent when the face has the room.
pub fn cap_top(size: Size, h: u32, lines: usize) -> i32 {
    let k = size.scale as i32;
    let n = lines.max(1) as i32;
    let block = size.cap_px() as i32 + (n - 1) * size.line_pitch() as i32;
    let top = (h as i32 - block) / 2;
    // The rows an accent takes over the capitals with its free row: three in T2 and S2, four
    // in T3.
    let accent = match size.face {
        Face::Tall => 4,
        Face::Title | Face::Small => 3,
    };
    top.max((accent * k).min(h as i32 - block - k))
}

/// The capitals' middle row in a face `h` tall holding one line.
pub fn cap_centre(size: Size, h: u32) -> f32 {
    cap_top(size, h, 1) as f32 + size.cap_px() as f32 / 2.0
}

/// A line's width as laid out: the bitmap font's when `layout` came from it, the label
/// font's otherwise.
pub fn width(font: &Font, layout: &Layout, line: &str) -> f32 {
    match layout.lettering {
        Some(size) => advance_px(size, line) as f32,
        None => text::line_width(font, line, layout.px, layout.tracking),
    }
}

fn pixel_layout(lines: Vec<String>, size: Size) -> Layout {
    Layout {
        lines,
        px: size.cap_px() as f32,
        tracking: 0.0,
        lettering: Some(size),
    }
}

/// [`text::fit`] in pixel mode: one line at the largest whole size that fits, else wrapped
/// over up to `max_lines` at the smallest, else cut where it must. In the label mode it is
/// [`text::fit`].
pub fn fit(font: &Font, s: &str, max_w: f32, max_lines: usize, max_px: f32, min_px: f32) -> Layout {
    if !text::pixel() {
        return text::fit(font, s, max_w, max_lines, max_px, min_px);
    }
    fit_upper(
        &crate::i18n::tr(s).to_uppercase(),
        max_w,
        max_lines,
        &steps(max_px, min_px),
    )
}

/// [`fit`] for words that are never translated: a name the player typed, a game's title.
pub fn fit_verbatim(
    font: &Font,
    s: &str,
    max_w: f32,
    max_lines: usize,
    max_px: f32,
    min_px: f32,
) -> Layout {
    if !text::pixel() {
        return text::fit_verbatim(font, s, max_w, max_lines, max_px, min_px);
    }
    fit_upper(&s.to_uppercase(), max_w, max_lines, &steps(max_px, min_px))
}

/// One line at exactly `size` in pixel mode, cut where it must: a value beside its label.
pub fn fit_at(s: &str, max_w: f32, size: Size) -> Layout {
    fit_upper(&crate::i18n::tr(s).to_uppercase(), max_w, 1, &[size])
}

/// [`fit_at`] for words that are never translated.
pub fn fit_verbatim_at(s: &str, max_w: f32, size: Size) -> Layout {
    fit_upper(&s.to_uppercase(), max_w, 1, &[size])
}

/// One line from a list's name column, shortened at a letter boundary when needed.
pub(crate) fn fit_ellipsized(s: &str, max_w: f32, size: Size) -> Layout {
    let mut line = s.to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
    if advance_px(size, &line) as f32 <= max_w {
        return pixel_layout(vec![line], size);
    }
    let Some((end, _)) = whole_letters(size, &line, max_w) else {
        return pixel_layout(Vec::new(), size);
    };
    line.truncate(end);
    line.push_str(DOTS);
    pixel_layout(vec![line], size)
}

const DOTS: &str = "...";

/// Each place `line` may be cut after a whole letter (never after a space): the byte where the
/// rest starts and the pen's width up to there, as [`pen_px`] measures it.
pub(crate) fn letter_ends(size: Size, line: &str) -> impl Iterator<Item = (usize, u32)> + '_ {
    let f = font(size.face);
    let mut pen = 0;
    line.char_indices().filter_map(move |(at, ch)| {
        if at > 0 {
            pen += f.gap * size.scale;
        }
        pen += f.glyph(ch).w * size.scale;
        (!ch.is_whitespace()).then_some((at + ch.len_utf8(), pen))
    })
}

/// Whether whole letters `pen` wide, one gap and the three dots fit `room`.
pub(crate) fn fits_with_dots(size: Size, pen: u32, room: f32) -> bool {
    let tail = advance_px(size, DOTS);
    match pen {
        0 => tail as f32 <= room,
        pen => (pen + gap_px(size) + tail) as f32 <= room,
    }
}

/// The longest run of `line`'s whole letters that leaves room for the three dots: its end and
/// its pen width (0 and 0 when only the dots fit). `None` when not even the dots fit.
fn whole_letters(size: Size, line: &str, room: f32) -> Option<(usize, u32)> {
    if !fits_with_dots(size, 0, room) {
        return None;
    }
    let kept = letter_ends(size, line)
        .take_while(|&(_, pen)| fits_with_dots(size, pen, room))
        .last();
    Some(kept.unwrap_or((0, 0)))
}

/// A title: T3 x2 when it fits on one line, else T2 x2, else two lines of T2 x2 cut in the
/// middle. In the label mode it is [`text::fit`] on one line.
pub fn fit_title(font: &Font, s: &str, max_w: f32, max_px: f32, min_px: f32) -> Layout {
    fit_title_two(font, s, max_w, max_px, min_px, Size::T2X2)
}

/// [`fit_title`] with its two lines at `two`.
pub(crate) fn fit_title_two(font: &Font, s: &str, max_w: f32, max_px: f32, min_px: f32, two: Size) -> Layout {
    if !text::pixel() {
        return text::fit(font, s, max_w, 1, max_px, min_px);
    }
    fit_halves(
        &crate::i18n::tr(s).to_uppercase(),
        max_w,
        &[Size::T3X2, Size::T2X2],
        &[two],
    )
}

/// [`text::fit_even`] in pixel mode: one line at the largest whole size that fits, else two
/// lines of about the same width, at the largest size where they fit.
pub fn fit_even(font: &Font, s: &str, max_w: f32, max_px: f32, min_px: f32) -> Layout {
    if !text::pixel() {
        return text::fit_even(font, s, max_w, max_px, min_px);
    }
    let sizes = steps(max_px, min_px);
    fit_halves(&crate::i18n::tr(s).to_uppercase(), max_w, &sizes, &sizes)
}

/// One line at the largest size of `one` that fits, else two lines as close in width as the
/// words allow, never the last word alone, at the largest size of `two` where they fit.
fn fit_halves(upper: &str, max_w: f32, one: &[Size], two: &[Size]) -> Layout {
    let words: Vec<&str> = upper.split_whitespace().collect();
    let fits = |size: Size, ws: &[&str]| advance_px(size, &ws.join(" ")) as f32 <= max_w;
    for &size in one {
        if fits(size, &words) {
            return pixel_layout(vec![words.join(" ")], size);
        }
    }
    for &size in two {
        let longer = |i: usize| {
            advance_px(size, &words[..i].join(" ")).max(advance_px(size, &words[i..].join(" ")))
        };
        let alone = |i: usize| words.len() > 2 && i == words.len() - 1;
        if let Some(i) = (1..words.len())
            .filter(|&i| fits(size, &words[..i]) && fits(size, &words[i..]))
            .min_by_key(|&i| (alone(i), longer(i)))
        {
            return pixel_layout(vec![words[..i].join(" "), words[i..].join(" ")], size);
        }
    }
    fit_upper(upper, max_w, 2, two)
}

/// One line at the largest of `sizes` that fits; else wrapped over up to `max_lines` at the
/// smallest; else words broken and lines dropped past `max_lines`.
fn fit_upper(upper: &str, max_w: f32, max_lines: usize, sizes: &[Size]) -> Layout {
    let fits = |size: Size, l: &String| advance_px(size, l) as f32 <= max_w;
    for &size in sizes {
        let lines = wrap(upper, size, max_w, false);
        if lines.len() <= 1 && lines.iter().all(|l| fits(size, l)) {
            return pixel_layout(lines, size);
        }
    }
    let last = *sizes.last().unwrap_or(&Size::S2X2);
    let lines = wrap(upper, last, max_w, false);
    if lines.len() <= max_lines && lines.iter().all(|l| fits(last, l)) {
        return pixel_layout(lines, last);
    }
    let lines = wrap(upper, last, max_w, true)
        .into_iter()
        .take(max_lines.max(1))
        .collect();
    pixel_layout(lines, last)
}

fn wrap(text: &str, size: Size, max_w: f32, break_words: bool) -> Vec<String> {
    let fits = |s: &str| advance_px(size, s) as f32 <= max_w;
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut parts = vec![word.to_string()];
        if break_words && !fits(word) {
            parts.clear();
            let mut part = String::new();
            for ch in word.chars() {
                part.push(ch);
                if !fits(&part) && part.chars().count() > 1 {
                    part.pop();
                    parts.push(std::mem::take(&mut part));
                    part.push(ch);
                }
            }
            parts.push(part);
        }
        for part in parts {
            let joined = match line.is_empty() {
                true => part.clone(),
                false => format!("{line} {part}"),
            };
            if line.is_empty() || fits(&joined) {
                line = joined;
            } else {
                lines.push(std::mem::take(&mut line));
                line = part;
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ----- drawing ------------------------------------------------------------------------------

const WHITE_RAMP: [[u8; 3]; 8] = [
    [0xff, 0xff, 0xff],
    [0xfb, 0xfa, 0xf7],
    [0xf6, 0xf4, 0xef],
    [0xe9, 0xe7, 0xe4],
    [0xdc, 0xda, 0xde],
    [0xcf, 0xcd, 0xd3],
    [0xc2, 0xc0, 0xc8],
    [0xb5, 0xb3, 0xbd],
];
const SHADOW: [u8; 3] = [0, 0, 0];

fn light(ink: [u8; 3]) -> bool {
    ink[0] as u32 * 3 + ink[1] as u32 * 6 + ink[2] as u32 > 128 * 10
}

/// An unchosen row's grey: from the menus' dim ink down to their faint one, so the row sits
/// as far under the chosen row's white ramp as the label mode's flat grey under its white.
fn dim_ramp() -> [[u8; 3]; 8] {
    let (top, bottom) = (DIM_INK, FAINT_INK);
    std::array::from_fn(|row| {
        std::array::from_fn(|k| {
            let (a, b) = (f32::from(top[k]), f32::from(bottom[k]));
            (a + (b - a) * row as f32 / 7.0).round() as u8
        })
    })
}

/// T2's shading for `ink`, one colour per font row: the mock-up's ramp for the menus' white,
/// the dim ramp for their grey, the finished check's gold as the check wears it, else the white
/// ramp's light and shade applied to the ink.
fn ramp(ink: [u8; 3]) -> [[u8; 3]; 8] {
    if WHITE_RAMP.contains(&ink) {
        return WHITE_RAMP;
    }
    if ink == DIM_INK {
        return dim_ramp();
    }
    // The finished check's gold as the check wears it: light along the top, shade along the
    // bottom.
    if ink == CHECK_INK {
        return std::array::from_fn(|row| check_gold(row > 0, row < 7));
    }
    if ink == [0xff, 0xff, 0xff] {
        return WHITE_RAMP;
    }
    let mut out = [ink; 8];
    for (row, c) in out.iter_mut().enumerate() {
        for k in 0..3 {
            let v = ink[k] as f32;
            c[k] = match row {
                0 => 255.0,
                1 => (v + 255.0) / 2.0,
                r => v * (1.0 - 0.053 * (r as f32 - 2.0)),
            }
            .round() as u8;
        }
    }
    out
}

/// The lines' pixels: (x, y, row in the font) for the face, top left of the face's box at
/// the origin. `left` sets every line's start; else each line is centred in `w`, with its
/// shadow when `shadow`.
fn placed(
    layout: &Layout,
    size: Size,
    w: u32,
    h: u32,
    left: Option<f32>,
    shadow: bool,
) -> Vec<(i32, i32, i32)> {
    let f = font(size.face);
    let k = size.scale as i32;
    let pitch = size.line_pitch() as i32;
    let top = cap_top(size, h, layout.lines.len());
    let mut out = Vec::new();
    for (i, line) in layout.lines.iter().enumerate() {
        let adv = (f.advance(line) * size.scale) as i32;
        let mut pen = match left {
            Some(x) => x.round() as i32,
            // The letters and their shadow centred (a face sized by `advance_px` starts its
            // letters on its padding exactly); without a shadow, the letters alone.
            None => (w as i32 - adv - k * shadow as i32) / 2,
        };
        let y0 = top + i as i32 * pitch;
        for ch in line.chars() {
            let g = f.glyph(ch);
            for &(gx, gy) in &g.px {
                out.push((pen + gx * k, y0 + gy * k, gy));
            }
            pen += ((g.w + f.gap) * size.scale) as i32;
        }
    }
    out
}

fn fill(dst: &mut [u8], w: u32, h: u32, x: i32, y: i32, k: i32, c: [u8; 3]) {
    for dy in 0..k {
        for dx in 0..k {
            let (px, py) = (x + dx, y + dy);
            if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                continue;
            }
            let at = ((py as u32 * w + px as u32) * 4) as usize;
            dst[at..at + 3].copy_from_slice(&c);
            dst[at + 3] = 255;
        }
    }
}

/// Draw the ellipsis beside a shortened cached label: three of the font's full stops, a gap
/// apart, shaded and shadowed like the row's letters.
pub(crate) fn draw_dots(
    out: &mut Vec<crate::Draw>,
    size: Size,
    x: f32,
    y: f32,
    h: u32,
    ink: [u8; 3],
) {
    let k = size.scale as f32;
    let rows = font(size.face).cap as i32;
    let top = y + cap_top(size, h, 1) as f32;
    let rgba = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
        [r, g, b, 1.0]
    };
    let lit = light(ink);
    let shades = ramp(ink);
    let dot = font(size.face).glyph('.');
    let step = (dot.w + font(size.face).gap) as f32 * k;
    for i in 0..3 {
        let x = x + i as f32 * step;
        if lit {
            for &(px, py) in &dot.px {
                out.push(crate::Draw::Rect {
                    x: x + (px as f32 + 1.0) * k,
                    y: top + (py as f32 + 1.0) * k,
                    w: k,
                    h: k,
                    colour: rgba(SHADOW),
                });
            }
        }
        for &(px, py) in &dot.px {
            let shade = (py.clamp(0, rows - 1) * 7 + (rows - 1) / 2) / (rows - 1);
            let c = match (size.face, lit) {
                (Face::Title | Face::Tall, true) => shades[shade as usize],
                _ => ink,
            };
            out.push(crate::Draw::Rect {
                x: x + px as f32 * k,
                y: top + py as f32 * k,
                w: k,
                h: k,
                colour: rgba(c),
            });
        }
    }
}

/// Draws a bitmap-font layout on RGBA: the shadow (light inks only), then the face, T2 shaded
/// row by row, S2 flat. Every pixel is opaque: the edges are hard.
pub fn draw(
    dst: &mut [u8],
    w: u32,
    h: u32,
    layout: &Layout,
    size: Size,
    ink: [u8; 3],
    left: Option<f32>,
) {
    let pixels = placed(layout, size, w, h, left, light(ink));
    stamp(dst, w, h, &pixels, size, ink);
}

/// One line with its capitals' top left at `at`, wherever that is in `dst`, and nothing of it out
/// of the columns `clip`. The letters are `line`'s own: no translation, no fitting.
pub(crate) fn draw_at(
    dst: &mut [u8],
    (w, h): (u32, u32),
    line: &str,
    size: Size,
    ink: [u8; 3],
    at: (i32, i32),
    clip: std::ops::Range<i32>,
) {
    let up = cap_top(size, h, 1);
    let layout = pixel_layout(vec![line.to_string()], size);
    let mut pixels = placed(&layout, size, w, h, Some(at.0 as f32), light(ink));
    pixels.retain(|(x, ..)| clip.contains(x));
    for pixel in &mut pixels {
        pixel.1 += at.1 - up;
    }
    stamp(dst, w, h, &pixels, size, ink);
}

/// The letters' pixels in `ink`, over their shadow when it is a light one.
fn stamp(dst: &mut [u8], w: u32, h: u32, pixels: &[(i32, i32, i32)], size: Size, ink: [u8; 3]) {
    let k = size.scale as i32;
    let lit = light(ink);
    if lit {
        for &(x, y, _) in pixels {
            fill(dst, w, h, x + k, y + k, k, SHADOW);
        }
    }
    let shades = match (size.face, lit) {
        (Face::Title | Face::Tall, true) => Some(ramp(ink)),
        _ => None,
    };
    // T3's ten rows take T2's eight shades, spread from the top row to the bottom one.
    let rows = font(size.face).cap as i32;
    for &(x, y, row) in pixels {
        let shade = (row.clamp(0, rows - 1) * 7 + (rows - 1) / 2) / (rows - 1);
        let c = shades.map_or(ink, |r| r[shade as usize]);
        fill(dst, w, h, x, y, k, c);
    }
}

/// The arrow beside a chosen row: as tall as `size`'s capitals and on their rows, drawn in the
/// same squares, in the row's gold with the letters' shadow. The letters' face is `h` tall and
/// this one goes `bleed` past it above and below.
pub(crate) fn pointer(size: Size, h: u32, bleed: u32) -> UndoFace {
    let k = size.scale as i32;
    let rows = font(size.face).cap as i32;
    let top = cap_top(size, h, 1) + bleed as i32;
    let (w, h) = (((rows + 1) / 2 * k) as u32, h + 2 * bleed);
    let shades = ramp(crate::tone::pointer_ink());
    let mut rgba = vec![0u8; ((w + size.scale) * h * 4) as usize];
    let cells = || (0..rows).flat_map(|y| (0..=y.min(rows - 1 - y)).map(move |x| (x, y)));
    for (x, y) in cells() {
        fill(&mut rgba, w + size.scale, h, (x + 1) * k, top + (y + 1) * k, k, SHADOW);
    }
    for (x, y) in cells() {
        let shade = (y * 7 + (rows - 1) / 2) / (rows - 1);
        fill(&mut rgba, w + size.scale, h, x * k, top + y * k, k, shades[shade as usize]);
    }
    UndoFace { rgba, w: w + size.scale, h }
}

/// The face's coverage alone (no shadow), 0 or 255: for callers that ink it themselves.
pub fn mask(w: u32, h: u32, layout: &Layout, size: Size, left: Option<f32>) -> Vec<u8> {
    let k = size.scale as i32;
    let mut out = vec![0u8; (w * h) as usize];
    for (x, y, _) in placed(layout, size, w, h, left, true) {
        for dy in 0..k {
            for dx in 0..k {
                let (px, py) = (x + dx, y + dy);
                if px >= 0 && py >= 0 && px < w as i32 && py < h as i32 {
                    out[(py as u32 * w + px as u32) as usize] = 255;
                }
            }
        }
    }
    out
}
