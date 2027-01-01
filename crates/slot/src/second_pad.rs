//! Two players on this console: its own buttons and a gamepad plugged into it. Not the link
//! between two consoles (`two_players`), where the other player's buttons come over the air:
//! while one lasts, the gamepad plays no part.

use slot_input::{Btn, RawEvent};
use slot_retro::{mask_for, ButtonMask, RetroCore};
use slot_store::{Core, Platform};

/// Whether a game of `platform` on `core` has a second port to plug a pad into.
pub fn takes(core: Core, platform: Platform) -> bool {
    platform != Platform::Gg
        && matches!(
            core,
            Core::Fceumm
                | Core::Nestopia
                | Core::Snes9x
                | Core::Snes9x2005
                | Core::GenesisPlusGx
                | Core::Geolith
                | Core::Fbneo
                | Core::Pcsx
                | Core::Tic80
        )
}

/// Which of the two is player 1. The console, or on a TV the gamepad, until the menu swaps them
/// for this game.
#[derive(Default)]
pub struct SecondPad {
    pub here: bool,
    pub swapped: bool,
    /// A real gamepad, with the picture on a TV.
    pub on_tv: bool,
}

impl SecondPad {
    pub fn first(&self) -> bool {
        self.swapped != self.on_tv
    }
}

/// A gamepad's middle button, MENU on a TV. No core has it: libretro's place for it is the left
/// stick's own button, which no game here is given.
pub const GUIDE: u16 = 1 << 14;

const BUTTONS: [(u16, Btn); 15] = [
    (ButtonMask::UP, Btn::Up),
    (ButtonMask::DOWN, Btn::Down),
    (ButtonMask::LEFT, Btn::Left),
    (ButtonMask::RIGHT, Btn::Right),
    (ButtonMask::A, Btn::A),
    (ButtonMask::B, Btn::B),
    (ButtonMask::X, Btn::X),
    (ButtonMask::Y, Btn::Y),
    (ButtonMask::L, Btn::L1),
    (ButtonMask::R, Btn::R1),
    (ButtonMask::L2, Btn::L2),
    (ButtonMask::R2, Btn::R2),
    (ButtonMask::START, Btn::Start),
    (ButtonMask::SELECT, Btn::Select),
    (GUIDE, Btn::Menu),
];

/// What a gamepad going from `was` to `now` is on the console's own buttons.
pub fn presses(was: u16, now: u16) -> Vec<RawEvent> {
    let changed = BUTTONS.iter().filter(|(bit, _)| (was ^ now) & bit != 0);
    changed
        .map(|&(bit, btn)| match now & bit {
            0 => RawEvent::Up(btn),
            _ => RawEvent::Down(btn),
        })
        .collect()
}

/// The buttons of a frame, before turbo: player 1's, and player 2's when a pad is plugged in.
#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Pads {
    pub first: ButtonMask,
    pub second: Option<ButtonMask>,
}

impl Pads {
    pub fn of(console: ButtonMask, pad: Option<ButtonMask>, pad_first: bool) -> Pads {
        match pad {
            Some(pad) if pad_first => Pads { first: pad, second: Some(console) },
            second => Pads { first: console, second },
        }
    }

    /// Both players' buttons as one number, to tell a change.
    pub fn key(self) -> u32 {
        u32::from(self.first.0) | u32::from(self.second.unwrap_or_default().0) << 16
    }

    /// Runs one frame, at turbo phase `phase`. The second pad is let go after it: the frames
    /// slot runs for itself press nothing.
    pub fn run(self, core: &mut dyn RetroCore, phase: u32) {
        let xy = core.takes_xy();
        core.set_second_pad(self.second.map(|pad| mask_for(xy, pad, phase)));
        core.run_frame(mask_for(xy, self.first, phase));
        if self.second.is_some() {
            core.set_second_pad(Some(ButtonMask::default()));
        }
    }
}
