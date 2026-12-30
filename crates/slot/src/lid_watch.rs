//! What sleep and waking did, step by step: each one is looked at until it took effect, asked for
//! again a few times when it did not, then told in one line. In French, as the diagnostic report
//! that shows it. Never a game nor a network: the only words here are its own.

use std::time::Duration;

use slot_input::Millis;
use slot_store::{format_stamp, Zone};

use crate::link_net::WIFI_BOUND;

/// Lines that wait for the card to take them.
const LINES_MAX: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ScreenOff,
    SoundOff,
    ScreenOn,
    SoundOn,
    Wifi,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Step::ScreenOff => "écran éteint",
            Step::SoundOff => "son coupé",
            Step::ScreenOn => "écran rallumé",
            Step::SoundOn => "son prêt",
            Step::Wifi => "Wi-Fi revenu",
        }
    }

    /// How long it has to take effect, each time it is asked for.
    fn wait(self) -> Millis {
        match self {
            Step::ScreenOff | Step::ScreenOn => 250,
            Step::SoundOn => 1_000,
            Step::SoundOff => 5_000,
            // Long: asked for again, it starts over, and a slow network never gets there.
            Step::Wifi => WIFI_BOUND.as_millis() as Millis,
        }
    }

    /// How many times it is asked for again.
    fn retries(self) -> u8 {
        match self {
            Step::ScreenOff | Step::ScreenOn | Step::SoundOn => 3,
            Step::Wifi => 1,
            // The core is held still at every frame already.
            Step::SoundOff => 0,
        }
    }
}

/// What became of the game's save as the console went to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    NoGame,
    OnCard(Duration),
    /// The card refused it: it is in memory, and tried again.
    Waiting,
}

struct Pending {
    step: Step,
    tries: u8,
    until: Millis,
}

/// One way into sleep, or out of it.
struct Turn {
    head: String,
    began: Millis,
    done: Vec<String>,
    pending: Vec<Pending>,
}

#[derive(Default)]
pub struct LidWatch {
    /// The city the lines are dated in. The seconds given stay UTC: a sleep is measured with them.
    pub zone: Zone,
    turn: Option<Turn>,
    lines: Vec<String>,
    asleep_at: i64,
    by_power: bool,
    had_wifi: bool,
    held_back: bool,
}

impl LidWatch {
    /// The sleep about to start is asked for with POWER, not with the lid.
    pub fn by_power(&mut self) {
        self.by_power = true;
    }

    pub fn close(&mut self, now: Millis, secs: i64, saved: Saved, had_wifi: bool) {
        let why = match std::mem::take(&mut self.by_power) {
            true => "veille par POWER",
            false => "capot fermé",
        };
        self.asleep_at = secs;
        self.had_wifi = had_wifi;
        self.held_back = false;
        self.start(now, secs, why, &[Step::ScreenOff, Step::SoundOff]);
        let said = match saved {
            Saved::NoGame => return,
            Saved::OnCard(took) => {
                format!("sauvegarde rangée en {}", lasted(took.as_millis() as Millis))
            }
            Saved::Waiting => "sauvegarde en mémoire, la carte la refuse".to_string(),
        };
        self.turn.iter_mut().for_each(|t| t.done.push(said.clone()));
    }

    /// `wifi`: whether the screen it wakes on wants the network. It is only waited for when it was
    /// there before.
    pub fn open(&mut self, now: Millis, secs: i64, wifi: bool) {
        let slept = secs.saturating_sub(self.asleep_at).max(0) as Millis * 1000;
        let mut steps = vec![Step::ScreenOn, Step::SoundOn];
        if wifi && self.had_wifi {
            steps.push(Step::Wifi);
        }
        self.start(now, secs, &format!("réveil après {}", lasted(slept)), &steps);
    }

    /// The console goes off in its sleep.
    pub fn power_off(&mut self, secs: i64) {
        self.cut();
        let slept = secs.saturating_sub(self.asleep_at).max(0) as Millis * 1000;
        self.say(secs, &format!("extinction demandée après {}", lasted(slept)));
    }

    /// It should have gone off, and does not: something is nowhere but in memory. Said once.
    pub fn held_back(&mut self, secs: i64) {
        if !std::mem::replace(&mut self.held_back, true) {
            self.say(secs, "extinction retenue, une sauvegarde n'est qu'en mémoire");
        }
    }

    pub fn waits_for(&self, step: Step) -> bool {
        self.turn
            .as_ref()
            .is_some_and(|t| t.pending.iter().any(|p| p.step == step))
    }

    /// What is seen of a step: `None` when the console cannot tell. True when it must be asked for
    /// again.
    pub fn look(&mut self, now: Millis, step: Step, seen: Option<bool>) -> bool {
        let Some(turn) = &mut self.turn else {
            return false;
        };
        let Some(at) = turn.pending.iter().position(|p| p.step == step) else {
            return false;
        };
        let p = &mut turn.pending[at];
        let name = step.name();
        let said = match seen {
            Some(true) => {
                let took = lasted(now.saturating_sub(turn.began));
                match p.tries {
                    0 => format!("{name} en {took}"),
                    n => format!("{name} en {took} à l'essai {}", n + 1),
                }
            }
            None => format!("{name}, sans pouvoir le vérifier"),
            Some(false) if now < p.until => return false,
            Some(false) if p.tries < step.retries() => {
                p.tries += 1;
                p.until = now + step.wait();
                return true;
            }
            Some(false) => format!("{name} : ÉCHEC, essais {}", p.tries + 1),
        };
        turn.pending.remove(at);
        turn.done.push(said);
        self.settle();
        false
    }

    /// Nothing wants this step any more.
    pub fn drop_step(&mut self, step: Step) {
        if let Some(turn) = &mut self.turn {
            turn.pending.retain(|p| p.step != step);
        }
        self.settle();
    }

    /// The lines ready for the card.
    pub fn take_lines(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lines)
    }

    fn start(&mut self, now: Millis, secs: i64, head: &str, steps: &[Step]) {
        self.cut();
        self.turn = Some(Turn {
            head: format!("{} {head}", self.dated(secs)),
            began: now,
            done: Vec::new(),
            pending: steps
                .iter()
                .map(|&step| Pending {
                    step,
                    tries: 0,
                    until: now + step.wait(),
                })
                .collect(),
        });
    }

    /// The turn is over before its steps: they are told as they are.
    fn cut(&mut self) {
        if let Some(turn) = &mut self.turn {
            for p in turn.pending.drain(..) {
                turn.done.push(format!("{} : interrompu", p.step.name()));
            }
        }
        self.settle();
    }

    fn settle(&mut self) {
        if let Some(turn) = self.turn.take_if(|t| t.pending.is_empty()) {
            self.push(format!("{} : {}", turn.head, turn.done.join(", ")));
        }
    }

    fn dated(&self, secs: i64) -> String {
        format_stamp(self.zone.local(secs))
    }

    fn say(&mut self, secs: i64, text: &str) {
        self.push(format!("{} {text}", self.dated(secs)));
    }

    fn push(&mut self, line: String) {
        self.lines.push(line);
        let over = self.lines.len().saturating_sub(LINES_MAX);
        self.lines.drain(..over);
    }
}

/// `84 ms`, `6,2 s`, `4 min 12 s`.
fn lasted(ms: Millis) -> String {
    match ms {
        0..1_000 => format!("{ms} ms"),
        1_000..60_000 => format!("{},{} s", ms / 1_000, ms % 1_000 / 100),
        _ => format!("{} min {} s", ms / 60_000, ms / 1_000 % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_786_568_000;

    fn closed(l: &mut LidWatch) {
        l.close(0, AT, Saved::NoGame, true);
        l.look(0, Step::ScreenOff, Some(true));
        l.look(0, Step::SoundOff, Some(true));
        l.take_lines();
    }

    #[test]
    fn a_whole_sleep_is_two_lines() {
        let mut l = LidWatch::default();
        l.close(100, AT, Saved::OnCard(Duration::from_millis(84)), true);
        assert!(!l.look(116, Step::ScreenOff, Some(true)));
        assert!(l.take_lines().is_empty(), "told before the sound was seen off");
        assert!(!l.look(3_300, Step::SoundOff, Some(true)));
        l.open(9_000, AT + 252, true);
        l.look(9_016, Step::ScreenOn, Some(true));
        l.look(9_016, Step::SoundOn, None);
        l.look(15_200, Step::Wifi, Some(true));
        let lines = l.take_lines();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].ends_with(
            " capot fermé : sauvegarde rangée en 84 ms, écran éteint en 16 ms, son coupé en 3,2 s"
        ));
        assert!(lines[1].ends_with(
            " réveil après 4 min 12 s : écran rallumé en 16 ms, son prêt, sans pouvoir le vérifier, Wi-Fi revenu en 6,2 s"
        ));
    }

    #[test]
    fn a_night_when_the_clocks_change_is_as_long_as_it_was() {
        // Paris goes back an hour on 25 October 2026, at 01:00 UTC.
        let change = slot_store::parse_stamp("2026-10-25_01-00-00").unwrap();
        let mut l = LidWatch { zone: Zone::parse("Europe/Paris").unwrap(), ..LidWatch::default() };
        l.close(0, change - 60, Saved::NoGame, false);
        l.open(0, change + 60, false);
        l.power_off(change + 120);
        let lines = l.take_lines();
        assert!(lines[0].starts_with("2026-10-25_02-59-00 "), "{lines:?}");
        assert!(lines[1].starts_with("2026-10-25_02-01-00 réveil après 2 min 0 s"), "{lines:?}");
    }

    #[test]
    fn a_step_without_effect_is_asked_for_again_a_few_times_then_told() {
        for (step, retries) in [(Step::ScreenOn, 3), (Step::SoundOn, 3), (Step::Wifi, 1)] {
            let mut l = LidWatch::default();
            closed(&mut l);
            l.open(0, AT, true);
            for other in [Step::ScreenOn, Step::SoundOn, Step::Wifi] {
                if other != step {
                    l.look(0, other, Some(true));
                }
            }
            let asked = (0..600_000)
                .step_by(16)
                .filter(|now| l.look(*now, step, Some(false)))
                .count();
            assert_eq!(asked, retries, "{step:?}");
            let lines = l.take_lines();
            assert_eq!(lines.len(), 1);
            assert!(lines[0].contains("ÉCHEC"), "{lines:?}");
        }
    }

    /// Measured on an RG34XX SP: 70 s, when the first of two access points never lets it in. Asked
    /// for again meanwhile, the network starts over and takes twice as long.
    #[test]
    fn a_network_still_on_its_way_is_not_started_over() {
        let mut l = LidWatch::default();
        closed(&mut l);
        l.open(0, AT, true);
        l.look(0, Step::ScreenOn, Some(true));
        l.look(0, Step::SoundOn, Some(true));
        for now in (0..75_000).step_by(16) {
            assert!(!l.look(now, Step::Wifi, Some(false)), "started over at {now} ms");
        }
        l.look(75_000, Step::Wifi, Some(true));
        assert!(l.take_lines()[0].ends_with("Wi-Fi revenu en 1 min 15 s"));
    }

    #[test]
    fn a_step_that_answers_the_second_time_says_so() {
        let mut l = LidWatch::default();
        closed(&mut l);
        l.open(0, AT, false);
        assert!(!l.look(249, Step::ScreenOn, Some(false)));
        assert!(l.look(250, Step::ScreenOn, Some(false)));
        l.look(266, Step::ScreenOn, Some(true));
        l.look(266, Step::SoundOn, Some(true));
        assert!(l.take_lines()[0].contains("écran rallumé en 266 ms à l'essai 2"));
    }

    #[test]
    fn the_network_is_waited_for_only_when_it_was_there_and_is_wanted() {
        for (had, wanted) in [(false, true), (true, false)] {
            let mut l = LidWatch::default();
            l.close(0, AT, Saved::NoGame, had);
            l.open(0, AT, wanted);
            assert!(!l.waits_for(Step::Wifi), "had {had}, wanted {wanted}");
        }
    }

    #[test]
    fn a_turn_cut_short_and_a_power_off_are_told() {
        let mut l = LidWatch::default();
        l.by_power();
        l.close(0, AT, Saved::Waiting, false);
        l.held_back(AT + 60);
        l.held_back(AT + 61);
        l.power_off(AT + 180);
        let lines = l.take_lines();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].contains("extinction retenue"));
        assert!(lines[1].contains("veille par POWER : sauvegarde en mémoire"));
        assert!(lines[1].contains("écran éteint : interrompu"));
        assert!(lines[2].ends_with("extinction demandée après 3 min 0 s"));
    }

    #[test]
    fn lines_the_card_never_takes_stay_few() {
        let mut l = LidWatch::default();
        (0..100).for_each(|i| l.power_off(AT + i));
        assert_eq!(l.take_lines().len(), LINES_MAX);
    }
}
