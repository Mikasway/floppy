use slot_store::BoxSave;

use crate::i18n::tr;
use crate::plate::{blit, UndoFace};
use crate::{menu_detail_face, title_face};

const W: u32 = 552;
const H: u32 = 300;
const LEFT: u32 = 28;
const COL: u32 = 250;

pub(crate) fn face(stats: &BoxSave) -> UndoFace {
    let edge = [75, 96, 106, 255];
    let body = [23, 35, 44, 255];
    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let frame = !(3..W - 3).contains(&x) || !(3..H - 3).contains(&y) || y == 133;
            rgba.extend_from_slice(if frame { &edge } else { &body });
        }
    }

    let mut put = |face: UndoFace, x: u32, y: u32| {
        let max_width = if y >= 77 { COL - 14 } else { W - 2 * LEFT };
        if face.w > max_width {
            let (letters, w, h) = crate::thumbnail(&face.rgba, face.w, face.h, max_width, face.h);
            blit(&mut rgba, W, &letters, w, h, x, y);
        } else {
            blit(&mut rgba, W, &face.rgba, face.w, face.h, x, y);
        }
    };
    put(title_face("Save Progress"), LEFT, 12);
    put(
        menu_detail_face(&format!(
            "{}  {}/{}",
            tr("Badges"),
            stats.badges,
            stats.badges_total
        )),
        LEFT,
        77,
    );
    let seconds = stats.played_seconds;
    put(
        menu_detail_face(&format!(
            "{}  {:02}:{:02}:{:02}",
            tr("Play Time"),
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
        )),
        LEFT + COL,
        77,
    );
    put(menu_detail_face("Team"), LEFT, 147);
    for (index, member) in stats.members.iter().enumerate() {
        let line = match member.level {
            Some(level) => {
                let name = member
                    .name
                    .clone()
                    .unwrap_or_else(|| tr("Pok\u{e9}mon").into_owned());
                format!("{}  {} {}", name, tr("Level"), level)
            }
            None => tr("Egg").into_owned(),
        };
        put(
            menu_detail_face(&line),
            LEFT + (index as u32 / 3) * COL,
            184 + (index as u32 % 3) * 31,
        );
    }

    UndoFace { rgba, w: W, h: H }
}
