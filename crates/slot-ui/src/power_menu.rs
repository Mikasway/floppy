use crate::lettering;
use crate::plate::UndoFace;
use crate::quick_menu::row_ink;
use crate::text;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PowerChoice {
    Restart,
    PowerOff,
    Repair,
}

impl PowerChoice {
    pub const ALL: [PowerChoice; 3] = [
        PowerChoice::Restart,
        PowerChoice::PowerOff,
        PowerChoice::Repair,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub(crate) const MENU_PX: f32 = 30.0;
pub(crate) const MENU_MIN_PX: f32 = 18.0;
pub(crate) const MENU_H: u32 = 40;
pub const MENU_PAD: u32 = 18;
pub(crate) const MENU_INK: [u8; 3] = [0xf6, 0xf4, 0xef];

pub fn menu_face(label: &str) -> UndoFace {
    menu_face_ink(label, MENU_INK)
}

/// [`menu_face`] in another ink. A dark one draws without a shadow in pixel mode.
pub fn menu_face_ink(label: &str, colour: [u8; 3]) -> UndoFace {
    let label = &*crate::i18n::tr(label);
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let ink = match text::pixel() {
        true => lettering::advance_px(lettering::size_for(MENU_PX), &label.to_uppercase()),
        false => text::line_width(font, label, MENU_PX, 0.0).ceil() as u32,
    };
    let w = ink + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    let layout = lettering::fit(font, label, w as f32, 1, MENU_PX, MENU_MIN_PX);
    text::draw_centred(&mut rgba, w, MENU_H, &layout, colour);
    UndoFace { rgba, w, h: MENU_H }
}

pub fn heading_face(label: &str) -> UndoFace {
    heading_face_ink(label, MENU_INK)
}

/// [`heading_face`] on a list's chosen row, in the row's ink.
pub fn chosen_heading_face(label: &str) -> UndoFace {
    heading_face_ink(label, row_ink(true))
}

/// How wide the words of a [`heading_face`] are.
pub fn heading_width(label: &str) -> f32 {
    let shown = crate::i18n::tr(label).to_uppercase();
    match (text::pixel(), text::label_font()) {
        (true, _) => lettering::advance_px(lettering::size_for(MENU_PX), &shown) as f32,
        (false, Some(font)) => text::line_width(font, &shown, MENU_PX, text::tracking_for(MENU_PX)).ceil(),
        (false, None) => 0.0,
    }
}

fn heading_face_ink(label: &str, colour: [u8; 3]) -> UndoFace {
    let label = &*crate::i18n::tr(label);
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let w = heading_width(label) as u32 + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    let layout = lettering::fit(font, label, w as f32, 1, MENU_PX, MENU_PX);
    text::draw_centred(&mut rgba, w, MENU_H, &layout, colour);
    UndoFace { rgba, w, h: MENU_H }
}

pub(crate) const DETAIL_PX: f32 = 20.0;
const DETAIL_H: u32 = 28;

pub fn menu_detail_face(label: &str) -> UndoFace {
    menu_detail_face_ink(label, MENU_INK)
}

/// [`menu_detail_face`] on a list's chosen row, in the row's ink.
pub fn chosen_detail_face(label: &str) -> UndoFace {
    menu_detail_face_ink(label, row_ink(true))
}

fn menu_detail_face_ink(label: &str, colour: [u8; 3]) -> UndoFace {
    let label = &*crate::i18n::tr(label);
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let shown = label.to_uppercase();
    let ink = match text::pixel() {
        true => lettering::advance_px(lettering::size_for(DETAIL_PX), &shown),
        false => {
            text::line_width(font, &shown, DETAIL_PX, text::tracking_for(DETAIL_PX)).ceil() as u32
        }
    };
    let w = ink + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * DETAIL_H * 4) as usize];
    let layout = lettering::fit(font, label, w as f32, 1, DETAIL_PX, DETAIL_PX);
    text::draw_centred(&mut rgba, w, DETAIL_H, &layout, colour);
    UndoFace {
        rgba,
        w,
        h: DETAIL_H,
    }
}
