//! The small drawing before a shelf's name, and the ink of the name: the console, its pad or its
//! sign, drawn for this in the menus' pixels. Those of the PlayStation and of the Dreamcast follow
//! their makers' own signs.

use slot_store::Platform;

use crate::music::sheet::{ink, Ink, Sheet};

/// What a shelf's name has before it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Emblem {
    Console(Platform),
    Music,
    Collections,
    Recents,
    Favorites,
}

struct Art {
    rows: &'static [&'static str],
    inks: &'static [(u8, Ink)],
    name: Ink,
}

/// The five letters of "Color", at the end of its console's name.
pub(crate) const COLOR: [Ink; 5] = [ink(0xce2854), ink(0x6858b6), ink(0x5ca028), ink(0xd6a014), ink(0x149490)];
/// The name of a shelf with no drawing.
pub(crate) const PLAIN: Ink = ink(0x18161c);
const FAVORITES: Ink = ink(0xb2181e);

const NES: Art = Art {
    rows: &[
        "kkkkkkkkkkkkkkkkkkkkkkkk",
        "kwwwwwwwwwwwwwwwwwwwwwwk",
        "kwddddddddddddddddddddwk",
        "kwdddxddddwwwwwdddddddwk",
        "kwddxxxdddddddddrrdrrdwk",
        "kwdxxxxxdddxdxddrrdrrdwk",
        "kwddxxxdddddddddrrdrrdwk",
        "kwdddxddddwwwwwdddddddwk",
        "kwddddddddddddddddddddwk",
        "kwwwwwwwwwwwwwwwwwwwwwwk",
        "kkkkkkkkkkkkkkkkkkkkkkkk",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'w', ink(0xd6d4ce)), (b'd', ink(0x46464e)), (b'x', ink(0x18161c)), (b'r', ink(0xd61e24))],
    name: ink(0xb2181e),
};

const SNES: Art = Art {
    rows: &[
        "...kkkkkkkkkkkkkkkk...",
        "..kwwwwwwwwwwwwwwwwk..",
        ".kwwwwwwwwwwwwwbbwwwk.",
        "kwwwkkwwwwwwwwwbbwwwwk",
        "kwwwkkwwwwwwwwwwwwwwwk",
        "kwkkkkkkwwwwwgggwwrrwk",
        "kwkkkkkkwkwkwgggwwrrwk",
        "kwwwkkwwwwwwwwwwwwwwwk",
        "kwwwkkwwwwwwwwwyywwwwk",
        ".kwwwwwwkkkkwwwyywwwk.",
        "..kwwwwk....kwwwwwwk..",
        "...kkkk......kkkkkk...",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'w', ink(0xceccd6)), (b'b', ink(0x3060be)), (b'g', ink(0x289654)), (b'r', ink(0xd62830)), (b'y', ink(0xecbc20))],
    name: ink(0x5c489c),
};

const GB: Art = Art {
    rows: &[
        ".kkkkkkkkkk.",
        "kggggggggggk",
        "kgddddddddgk",
        "kgdlllllldgk",
        "kgdlllllldgk",
        "kgdlllllldgk",
        "kgdlllllldgk",
        "kgddddddddgk",
        "kggggggggggk",
        "kggkggggmmgk",
        "kgkkkgmmmmgk",
        "kggkggmmgggk",
        "kggggggggggk",
        "kgggkgkggggk",
        "kggggggggggk",
        ".kkkkkkkkkk.",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'g', ink(0xceccc4)), (b'd', ink(0x606274)), (b'l', ink(0x96b028)), (b'm', ink(0xa82458))],
    name: ink(0x2c3096),
};

const GBC: Art = Art {
    rows: GB.rows,
    inks: &[(b'k', ink(0x18161c)), (b'g', ink(0x7c54be)), (b'd', ink(0x463478)), (b'l', ink(0x96d6be)), (b'm', ink(0xf0e2fa))],
    name: ink(0x2c3096),
};

const GBA: Art = Art {
    rows: &[
        "...kkkkkkkkkkkkkkkk...",
        ".kkvvvvvvvvvvvvvvvvkk.",
        "kvvvkkkkkkkkkkkkkkvvvk",
        "kvvvkllllllllllllkvvvk",
        "kvkvkllllllllllllkvmmk",
        "kkkkkllllllllllllkmvmk",
        "kvkvkllllllllllllkmmvk",
        "kvvvkllllllllllllkvvvk",
        "kvvvkllllllllllllkvvvk",
        "kvvvkkkkkkkkkkkkkkvvvk",
        ".kvvvvvvvvvvvvvvvvvvk.",
        "..kkkkkkkkkkkkkkkkkk..",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'v', ink(0x6254b0)), (b'l', ink(0x78c4d2)), (b'm', ink(0xe6e2f0))],
    name: ink(0x423696),
};

#[cfg(feature = "nds")]
const NDS: Art = Art {
    rows: &[
        ".kkkkkkkkkkkkkk.",
        "kssssssssssssssk",
        "ksskllllllllkssk",
        "kskkllllllllkksk",
        "ksskllllllllkssk",
        "ksskllllllllkssk",
        "kssssssssssssssk",
        "kkkkkkkkkkkkkkkk",
        "kssssssssssssssk",
        "kskskllllllkskrk",
        "kkkkkllllllkskkk",
        "kskskllllllksksk",
        "ksssskkkkkkssssk",
        "kssssssssssssssk",
        ".kkkkkkkkkkkkkk.",
    ],
    inks: &[(b'k', ink(0x18161c)), (b's', ink(0xc8ccd4)), (b'l', ink(0x78b0d8)), (b'r', ink(0x505460))],
    name: ink(0x545a68),
};

const MD: Art = Art {
    rows: &[
        "....kkkkkkkkkkkkkk....",
        ".kkkddddddddddddddkkk.",
        "kddddddddddddddddddddk",
        "kddwddddddddddddrddddk",
        "kdwwwddddddddddddrdddk",
        "kddwdddddwwwdddddrdrdk",
        "kddddddddddddddddddddk",
        "kdddddddkkkkkkdddddddk",
        ".kdddddk......kdddddk.",
        "..kkkkk........kkkkk..",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'd', ink(0x3a3a44)), (b'w', ink(0xc8c8d0)), (b'r', ink(0xde282c))],
    name: ink(0x18161c),
};

const SMS: Art = Art {
    rows: &[
        "kkkkkkkkkkkkkkkkkkkkkk",
        "kddddddddddddddddddddk",
        "kdwwwwwdddddddddddddrk",
        "kdwwkwwdddddddwwdwwddk",
        "kdwkkkwddrrrdwwwwwwwdk",
        "kdwwkwwdddddddwwdwwddk",
        "kdwwwwwddddddddddddddk",
        "kddddddddddddddddddddk",
        "kkkkkkkkkkkkkkkkkkkkkk",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'd', ink(0x383840)), (b'w', ink(0xd6d6dc)), (b'r', ink(0xde2228))],
    name: ink(0xc41820),
};

const GG: Art = Art {
    rows: &[
        "..kkkkkkkkkkkkkkkkkkkk..",
        ".kddddddddddddddddddddk.",
        "kddddkkkkkkkkkkkkkkddddk",
        "kdwddkllllllllllllkddddk",
        "kwwwdkllllllllllllkdddgk",
        "kdwddkllllllllllllkdrddk",
        "kddddkllllllllllllkddddk",
        "kddddkllllllllllllkddddk",
        "kddddkkkkkkkkkkkkkkddddk",
        ".kddddddrdgdbdddddddddk.",
        "..kkkkkkkkkkkkkkkkkkkk..",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'd', ink(0x3a3e4c)), (b'l', ink(0x82c896)), (b'w', ink(0xc8ccd4)), (b'r', ink(0xe6282c)), (b'g', ink(0x1eaa64)), (b'b', ink(0x2864d2))],
    name: ink(0x18161c),
};

const DC: Art = Art {
    rows: &[
        ".......oooooooo.....",
        ".....oooooooooooo...",
        "....ooo........oooo.",
        "...oo............ooo",
        "..oo...ooooooo....oo",
        ".oo...ooo...oooo...o",
        ".oo..oo.......ooo..o",
        "oo..oo...ooo...oo...",
        "oo..oo..oooooo..oo..",
        "oo..o..oo...oo..oo..",
        "oo..o..oo....oo.oo..",
        "oo..oo.oooo..oo.oo..",
        "oo..oo..ooo..oo..o..",
        "oo..oo.......oo..o..",
        ".oo..ooo...ooo..oo..",
        ".oo...ooooooo...oo..",
        "..oo...........oo...",
        "...ooo.......ooo....",
        "....ooooooooooo.....",
        "......ooooooo.......",
    ],
    inks: &[(b'o', ink(0xec601c))],
    name: ink(0xce4e12),
};

const PS1: Art = Art {
    rows: &[
        "..........rr..............",
        "..........rrrrrr..........",
        "..........rrrrrrrr........",
        "..........rrrrrrrrr.......",
        "..........rrrr..rrrr......",
        "..........rrrr..rrrr......",
        "..........rrrr..rrrrr.....",
        "..........rrrr..rrrrr.....",
        "..........rrrr..rrrrr.....",
        "..........rrrr..rrrr......",
        "..........rrrr..rrrr......",
        "........bbrrrr..rrr.......",
        ".....gggggrrrr...bbbbbb...",
        "..ggggggggrrrrgbbbbbbbbbbb",
        "yyyyggg...rrrrggggb...bbbb",
        "yyyy....ggrrrrgg....gbbbbb",
        ".yyyyyyyyyrrrr...ggggggg..",
        "....yyyyyyrrrrygggggg.....",
        "..........rrrryyyg........",
        "............rryy..........",
    ],
    inks: &[(b'r', ink(0xe2182c)), (b'y', ink(0xf4be10)), (b'b', ink(0x306cb8)), (b'g', ink(0x14a092))],
    name: ink(0x3c3e48),
};

const PSP: Art = Art {
    rows: &[
        "...kkkkkkkkkkkkkkkkkk...",
        ".kkddddddddddddddddddkk.",
        "kdddkkkkkkkkkkkkkkkkdddk",
        "kdwdkllllllllllllllkdgdk",
        "kwwwkllllllllllllllkrdbk",
        "kdwdkllllllllllllllkdvdk",
        "kdddkllllllllllllllkdddk",
        "kdwdkllllllllllllllkdddk",
        "kdddkkkkkkkkkkkkkkkkdddk",
        ".kkddddddddddddddddddkk.",
        "...kkkkkkkkkkkkkkkkkk...",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'd', ink(0x343642)), (b'w', ink(0xc8ccd4)), (b'l', ink(0x60a0dc)), (b'g', ink(0x3cbe82)), (b'r', ink(0xe66496)), (b'b', ink(0xe6463c)), (b'v', ink(0x6e96e6))],
    name: ink(0x18161c),
};

const NEOGEO: Art = Art {
    rows: &[
        "........kkkk............",
        ".......krrrrk...........",
        ".......krrrrk...........",
        "........kkkk............",
        ".........kk.............",
        ".........kk.............",
        "kkkkkkkkkkkkkkkkkkkkkkkk",
        "kddddddddddddddddddddddk",
        "kdddddkkkkddddryddgbdddk",
        "kdddddddddddddryddgbdddk",
        "kddddddddddddddddddddddk",
        "kaaaaaaaaaaaaaaaaaaaaaak",
        "kkkkkkkkkkkkkkkkkkkkkkkk",
    ],
    inks: &[(b'k', ink(0x18161c)), (b'r', ink(0xd61e24)), (b'd', ink(0x40404a)), (b'a', ink(0xb08634)), (b'y', ink(0xf0c420)), (b'g', ink(0x28a054)), (b'b', ink(0x3c6ed2))],
    name: ink(0x966c20),
};

const PORT: Art = Art {
    rows: &[
        "......kkk......",
        ".....knnnk.....",
        ".....knwnk.....",
        ".....knnnk.....",
        "..kkkkknkkkkk..",
        "..knnnnnnnnnk..",
        "..kkkkknkkkkk..",
        "......knk......",
        "......knk......",
        "kk....knk....kk",
        "knk...knk...knk",
        "knnk..knk..knnk",
        "knnk..knk..knnk",
        ".knnkkknkkknnk.",
        "..knnnnnnnnnk..",
        "...kknnnnnkk...",
        ".....kkkkk.....",
    ],
    inks: &[(b'k', ink(0x1c1a22)), (b'n', ink(0x2856aa)), (b'w', ink(0xfafafa))],
    name: ink(0x1c3c82),
};

const MUSIC: Art = Art {
    rows: &[
        ".kkkkkkkkkkkkkkkkkkkkkk.",
        "krrrrrrrrrrrrrrrrrrrrrrk",
        "krwwwwwwwwwwwwwwwwwwwwrk",
        "krwttttttttttttttttttwrk",
        "krwwwwwwwwwwwwwwwwwwwwrk",
        "krykkkkkkkkkkkkkkkkkkyrk",
        "krykkwwwkkkkkkkkwwwkkyrk",
        "krykwwkwwkkkkkkwwkwwkyrk",
        "krykwkkkwkddddkwkkkwkyrk",
        "krykwwkwwkkkkkkwwkwwkyrk",
        "krykkwwwkkkkkkkkwwwkkyrk",
        "krykkkkkkkkkkkkkkkkkkyrk",
        "kryyyyyyyyyyyyyyyyyyyyrk",
        "krrrrrrrrrrrrrrrrrrrrrrk",
        "krrrrddddddddddddddrrrrk",
        "krrrdrrkrrrkkrrrkrrdrrrk",
        ".kkkkkkkkkkkkkkkkkkkkkk.",
    ],
    inks: &[(b'k', ink(0x1c1a22)), (b'r', ink(0xb23432)), (b'w', ink(0xfaeed2)), (b't', ink(0x285a64)), (b'y', ink(0xde9e14)), (b'd', ink(0x6e2224))],
    name: ink(0x962628),
};

const COLLECTIONS: Art = Art {
    rows: &[
        "......kkkkkkkkk.......",
        "......kggggggwk.......",
        "......kgkkkkgwk.......",
        "......kgggggggk.......",
        ".kkkkkkkkkkkkkkkkkkkk.",
        "kddddddddddddddddddddk",
        "kkkkkkkkkkkkkkkkkkkkkk",
        "kyybbbbbbbbbbbbbbbbyyk",
        "kyybbbbbbbbbbbbbbbbyyk",
        "kbbwwwwwwwwwwwwwwwwbbk",
        "kbbwwrwrwwkkkkkkkwwbbk",
        "kddwwrrrwwwwwwwwwwwddk",
        "kbbwwwrwwwkkkkkwwwwbbk",
        "kbbwwwwwwwwwwwwwwwwbbk",
        "kyybbbbbbbbbbbbbbbbyyk",
        "kyybbbbbbbbbbbbbbbbyyk",
        "kkkkkkkkkkkkkkkkkkkkkk",
    ],
    inks: &[(b'k', ink(0x1c1a22)), (b'b', ink(0xb06830)), (b'd', ink(0x6e3c20)), (b'y', ink(0xe2ac3c)), (b'w', ink(0xfaeed2)), (b'r', ink(0xd63036)), (b'g', ink(0x9698a0))],
    name: ink(0x78421e),
};

const RECENTS: Art = Art {
    rows: &[
        ".....kkkkkkk.....",
        "...kktttttttkk...",
        "..kttwwwwwwwttk..",
        ".kttwwwwkwwwwttk.",
        ".ktwwwwwkwwwwwtk.",
        "ktwwwwwwkwwwwwwtk",
        "ktwwwwwwkwwwwwwtk",
        "ktwwwwwwkwwwwwwtk",
        "ktwkwwwwkkkkkwktk",
        "ktwwwwwwwwwwwwwtk",
        "ktwwwwwwwwwwwwwtk",
        "ktwwwwwwwwwwwwwtk",
        ".ktwwwwwwwwwwwtk.",
        ".kttwwwwkwwwwttk.",
        "..kttwwwwwwwttk..",
        "...kktttttttkk...",
        ".....kkkkkkk.....",
    ],
    inks: &[(b'k', ink(0x1c1a22)), (b't', ink(0x188084)), (b'w', ink(0xfaf6e8))],
    name: ink(0x10646a),
};

impl Emblem {
    /// None for the favorites: theirs is the heart every other screen has.
    fn art(self) -> Option<&'static Art> {
        Some(match self {
            Emblem::Favorites => return None,
            Emblem::Music => &MUSIC,
            Emblem::Collections => &COLLECTIONS,
            Emblem::Recents => &RECENTS,
            Emblem::Console(platform) => match platform {
                Platform::Gba | Platform::Gbav => &GBA,
                Platform::Nes => &NES,
                Platform::Snes => &SNES,
                Platform::Gb => &GB,
                Platform::Gbc => &GBC,
                Platform::Md => &MD,
                Platform::Sms => &SMS,
                Platform::Gg => &GG,
                Platform::Dc => &DC,
                Platform::Ps1 => &PS1,
                Platform::Psp => &PSP,
                Platform::NeoGeo => &NEOGEO,
                Platform::Port | Platform::Tic80 => &PORT,
                #[cfg(feature = "nds")]
                Platform::Nds => &NDS,
            },
        })
    }

    pub(crate) fn ink(self) -> Ink {
        self.art().map_or(FAVORITES, |art| art.name)
    }

    pub(crate) fn sheet(self) -> Option<Sheet> {
        let art = self.art()?;
        let mut sheet = Sheet::new(art.rows[0].len() as i32, art.rows.len() as i32);
        for (y, row) in art.rows.iter().enumerate() {
            for (x, cell) in row.bytes().enumerate() {
                if let Some((_, c)) = art.inks.iter().find(|(key, _)| *key == cell) {
                    sheet.rect(x as i32, y as i32, 1, 1, *c);
                }
            }
        }
        Some(sheet)
    }
}
