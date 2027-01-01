//! The slot each console has in the bar: its back and its front, as whole pictures from
//! `assets/slots`, in both themes.

use slot_store::Platform;

use crate::art::decode_png_bytes;
use crate::bitmaps::{SLOT_H, SLOT_W};
use crate::home::HomeMould;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConsoleSlot {
    #[default]
    Gba,
    Gb,
    Gbc,
    Nes,
    Famicom,
    Snes,
    MegaDrive,
    MasterSystem,
    GameGear,
    NeoGeo,
    Ps1,
    Dreamcast,
    Psp,
    Nds,
    Pc,
}

macro_rules! slot {
    ($name:literal) => {
        [
            [
                include_bytes!(concat!("../../../assets/slots/", $name, "_back_dark.png")),
                include_bytes!(concat!("../../../assets/slots/", $name, "_front_dark.png")),
            ],
            [
                include_bytes!(concat!("../../../assets/slots/", $name, "_back_light.png")),
                include_bytes!(concat!("../../../assets/slots/", $name, "_front_light.png")),
            ],
        ]
    };
}

impl ConsoleSlot {
    pub const ALL: [Self; 15] = [
        Self::Gba,
        Self::Gb,
        Self::Gbc,
        Self::Nes,
        Self::Famicom,
        Self::Snes,
        Self::MegaDrive,
        Self::MasterSystem,
        Self::GameGear,
        Self::NeoGeo,
        Self::Ps1,
        Self::Dreamcast,
        Self::Psp,
        Self::Nds,
        Self::Pc,
    ];

    /// The slot a game goes in. A Famicom cart is not a console of its own: its mould tells it.
    pub fn of(platform: Platform, mould: Option<HomeMould>) -> Self {
        use HomeMould::{Famicom, FamicomKonami, FamicomNamco};
        match platform {
            Platform::Gba | Platform::Gbav => Self::Gba,
            Platform::Gb => Self::Gb,
            Platform::Gbc => Self::Gbc,
            Platform::Nes => match mould {
                Some(Famicom | FamicomNamco | FamicomKonami) => Self::Famicom,
                _ => Self::Nes,
            },
            Platform::Snes => Self::Snes,
            Platform::Md => Self::MegaDrive,
            Platform::Sms => Self::MasterSystem,
            Platform::Gg => Self::GameGear,
            Platform::NeoGeo => Self::NeoGeo,
            Platform::Ps1 => Self::Ps1,
            Platform::Dc => Self::Dreamcast,
            Platform::Psp => Self::Psp,
            #[cfg(feature = "nds")]
            Platform::Nds => Self::Nds,
            Platform::Port | Platform::Tic80 => Self::Pc,
        }
    }

    /// Back then front, `SLOT_W` by `SLOT_H`. Decoded each time: keeping all of them would hold 9 MB.
    pub fn faces(self, light: bool) -> [Vec<u8>; 2] {
        self.pngs()[usize::from(light)].map(|png| {
            let (rgba, w, h) = decode_png_bytes(png).expect("a slot png decodes");
            assert_eq!((w, h), (SLOT_W, SLOT_H), "{self:?}");
            rgba
        })
    }

    fn pngs(self) -> [[&'static [u8]; 2]; 2] {
        match self {
            Self::Gba => slot!("gba"),
            Self::Gb => slot!("gb"),
            Self::Gbc => slot!("gbc"),
            Self::Nes => slot!("nes"),
            Self::Famicom => slot!("famicom"),
            Self::Snes => slot!("snes"),
            Self::MegaDrive => slot!("megadrive"),
            Self::MasterSystem => slot!("mastersystem"),
            Self::GameGear => slot!("gamegear"),
            Self::NeoGeo => slot!("neogeo"),
            Self::Ps1 => slot!("ps1"),
            Self::Dreamcast => slot!("dreamcast"),
            Self::Psp => slot!("psp"),
            Self::Nds => slot!("nds"),
            Self::Pc => slot!("pc"),
        }
    }
}
