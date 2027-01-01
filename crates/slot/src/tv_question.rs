//! "Stay on the TV?", asked on the TV itself each time one is plugged in. A TV can be there and
//! show nothing: off, on another input, or deaf to this signal. Nobody answers then, and the
//! picture goes back to the console by itself.

use std::time::{Duration, Instant};

use slot_gfx::{Compositor, TexId};
use slot_input::{Btn, RawEvent};
use slot_ui::{message_detail_face, message_title_face, prompt_legends, UndoFace};

use crate::prompt_faces::prompt_faces;
use crate::second_pad::presses;

/// The time to find the remote and the right input.
pub const WAIT: Duration = Duration::from_secs(20);

pub fn tv_question_faces(left: u64) -> Vec<UndoFace> {
    let lines = vec![
        message_title_face("Stay on the TV?"),
        message_detail_face(&format!("Back to the console in {left} s")),
    ];
    prompt_faces(lines, |ink| prompt_legends(ink, "Console", "Stay"))
}

pub struct TvQuestion {
    until: Instant,
    shown: Option<u64>,
    faces: Vec<(TexId, u32, u32)>,
    down: Vec<Btn>,
    pad: u16,
}

impl TvQuestion {
    /// `pad` is what a gamepad holds already.
    pub fn new(now: Instant, pad: u16) -> TvQuestion {
        TvQuestion {
            until: now + WAIT,
            shown: None,
            faces: Vec::new(),
            down: Vec::new(),
            pad,
        }
    }

    /// The answer, once there is one. A button answers as it is let go, so none of it is left for
    /// the game. What is not for the question stays in `events`.
    pub fn hear(&mut self, events: &mut Vec<RawEvent>, pad: u16, now: Instant) -> Option<bool> {
        let mut answer = (now >= self.until).then_some(false);
        let mut left = Vec::new();
        let pressed = presses(std::mem::replace(&mut self.pad, pad), pad);
        // A button of the gamepad is never the question's to give back.
        let all = events.drain(..).map(|e| (e, true)).chain(pressed.into_iter().map(|e| (e, false)));
        for (event, own) in all {
            match event {
                RawEvent::Down(Btn::Lid) => {
                    left.push(event);
                    answer = answer.or(Some(false));
                }
                RawEvent::Down(btn) => self.down.push(btn),
                RawEvent::Up(btn) => match self.down.iter().position(|b| *b == btn) {
                    Some(at) => {
                        self.down.remove(at);
                        answer = answer.or(match btn {
                            Btn::A => Some(true),
                            Btn::B | Btn::Power => Some(false),
                            _ => None,
                        });
                    }
                    None if own => left.push(event),
                    None => {}
                },
            }
        }
        *events = left;
        answer
    }

    fn seconds(&self, now: Instant) -> u64 {
        self.until.saturating_duration_since(now).as_secs_f32().ceil() as u64
    }

    /// Its faces, drawn again as the seconds go.
    pub fn faces(&mut self, c: &mut Compositor, now: Instant) -> &[(TexId, u32, u32)] {
        let left = self.seconds(now);
        if self.shown.replace(left) != Some(left) {
            for (i, f) in tv_question_faces(left).into_iter().enumerate() {
                match self.faces.get_mut(i) {
                    Some(face) => {
                        c.update_texture(face.0, f.w, f.h, &f.rgba);
                        (face.1, face.2) = (f.w, f.h);
                    }
                    None => self.faces.push((c.create_texture(f.w, f.h, &f.rgba), f.w, f.h)),
                }
            }
        }
        &self.faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_retro::ButtonMask;
    use RawEvent::{Down, Up};

    fn say(q: &mut TvQuestion, events: &[RawEvent], now: Instant) -> (Option<bool>, Vec<RawEvent>) {
        let mut events = events.to_vec();
        let answer = q.hear(&mut events, 0, now);
        (answer, events)
    }

    #[test]
    fn a_black_tv_gives_the_picture_back_by_itself() {
        let now = Instant::now();
        let mut q = TvQuestion::new(now, 0);
        assert_eq!(say(&mut q, &[], now + WAIT - Duration::from_millis(1)).0, None);
        assert_eq!(say(&mut q, &[], now + WAIT).0, Some(false));
    }

    #[test]
    fn a_stays_and_b_or_power_go_back_at_once() {
        let now = Instant::now();
        for (btn, answer) in [(Btn::A, true), (Btn::B, false), (Btn::Power, false)] {
            let mut q = TvQuestion::new(now, 0);
            assert_eq!(say(&mut q, &[Down(btn)], now), (None, vec![]));
            assert_eq!(say(&mut q, &[Up(btn)], now), (Some(answer), vec![]));
        }
        let mut q = TvQuestion::new(now, 0);
        assert_eq!(say(&mut q, &[Down(Btn::Start), Up(Btn::Start)], now).0, None);
    }

    #[test]
    fn what_was_held_in_the_game_is_let_go_there() {
        let now = Instant::now();
        let mut q = TvQuestion::new(now, 0);
        // A was down as the cable went in: letting it go is no answer.
        assert_eq!(say(&mut q, &[Up(Btn::A)], now), (None, vec![Up(Btn::A)]));
        assert_eq!(say(&mut q, &[Down(Btn::Lid)], now), (Some(false), vec![Down(Btn::Lid)]));
    }

    #[test]
    fn the_gamepad_answers_too() {
        let now = Instant::now();
        let mut q = TvQuestion::new(now, 0);
        let mut none = Vec::new();
        assert_eq!(q.hear(&mut none, ButtonMask::A, now), None);
        assert_eq!(q.hear(&mut none, 0, now), Some(true));
        assert!(none.is_empty());
    }
}
