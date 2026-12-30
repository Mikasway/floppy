//! The repair of a .cue or an .m3u from the check of the games: its lines before and after, the
//! question, and how it ended. Nothing is written before the player goes to the second answer.

use std::path::Path;

use slot_store::{plan_repair, repair, Blocker, LineRepair, RepairEnd, SheetRepair};
use slot_ui::i18n::tr;
use slot_ui::LaunchNotice;

use crate::save_backup::{exclusive, from_root, keep_and_check};
use crate::search::{Row, Step};

/// Where the sheets go before they are mended.
pub const REPAIR: &str = "Backups/repair";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// What is wrong, over the list.
    Told,
    /// The row chosen among the lines.
    Preview(usize),
    /// Whether the answer chosen is to repair.
    Asked(bool),
    Ended(RepairEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Told,
    Rows,
    Ended,
}

pub struct Mending {
    plan: SheetRepair,
    stage: Stage,
}

/// How a name is written, said in words: the letters on screen are all capitals.
fn spelling(line: &LineRepair, after: bool) -> Vec<String> {
    let at = usize::from(after);
    let accents = line.accents().map(|joined| match joined[at] {
        true => tr("joined accents").into_owned(),
        false => tr("split accents").into_owned(),
    });
    let (capital, small): (Vec<char>, Vec<char>) =
        line.letters().iter().map(|both| both[at]).partition(|c| c.is_uppercase());
    let letters = [("capital", capital), ("small", small)].into_iter().filter_map(|(kind, letters)| {
        let shown: Vec<String> = letters.iter().map(|c| c.to_uppercase().collect()).collect();
        (!shown.is_empty()).then(|| tr(&format!("{kind} {}", shown.join(" "))).into_owned())
    });
    accents.into_iter().chain(letters).collect()
}

fn line_row(line: &LineRepair, after: bool) -> Row {
    let (name, when) = match after {
        false => (&line.before, "Before"),
        true => (&line.after, "After"),
    };
    let mut said = vec![tr(&format!("Line {}", line.number)).into_owned(), tr(when).into_owned()];
    said.extend(spelling(line, after));
    Row { title: name.clone(), place: said.join(" \u{b7} ") }
}

impl Mending {
    /// None when the sheet can't be mended for sure.
    pub fn of(root: &Path, blocker: &Blocker) -> Option<Mending> {
        plan_repair(root, blocker).map(|plan| Mending { plan, stage: Stage::Told })
    }

    pub fn view(&self) -> View {
        match self.stage {
            Stage::Told => View::Told,
            Stage::Preview(_) | Stage::Asked(_) => View::Rows,
            Stage::Ended(_) => View::Ended,
        }
    }

    fn sheet(&self) -> String {
        self.plan.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn notice(&self) -> LaunchNotice {
        LaunchNotice {
            title: "A file name is misspelled".into(),
            named: self.sheet(),
            advice: "The file is there. This can be repaired".into(),
        }
    }

    /// How many rows, and the one chosen.
    pub fn place(&self) -> Option<(usize, usize)> {
        match self.stage {
            Stage::Preview(at) => Some((2 * self.plan.lines.len(), at)),
            Stage::Asked(yes) => Some((2, usize::from(yes))),
            _ => None,
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        match self.stage {
            Stage::Preview(_) => {
                let both = |line| [false, true].map(|after| line_row(line, after));
                self.plan.lines.iter().flat_map(both).collect()
            }
            Stage::Asked(_) => {
                let row = |title: &str, place: String| Row { title: tr(title).into_owned(), place };
                vec![
                    row("Change nothing", self.sheet()),
                    row("Repair", tr(&format!("Original kept in {REPAIR}")).into_owned()),
                ]
            }
            _ => Vec::new(),
        }
    }

    pub fn words(&self) -> Vec<String> {
        let words: &[&str] = match self.stage {
            Stage::Told => &[],
            Stage::Preview(_) if self.plan.lines.len() == 1 => &["1 line to repair"],
            Stage::Preview(_) => return vec![format!("{} lines to repair", self.plan.lines.len())],
            Stage::Asked(_) => &["Repair this file?"],
            Stage::Ended(RepairEnd::Done) => &["File repaired", "Original kept in Backups/repair"],
            Stage::Ended(RepairEnd::Changed) => &["Nothing was changed", "The file is not the same any more"],
            Stage::Ended(RepairEnd::NoCopy) => &["Nothing was changed", "The original could not be copied"],
            Stage::Ended(RepairEnd::NotWritten) => {
                &["The card refused the repair", "Original kept in Backups/repair"]
            }
        };
        words.iter().map(|w| w.to_string()).collect()
    }

    /// What A does.
    pub fn legend(&self) -> &'static str {
        match self.stage {
            Stage::Told => "Repair",
            Stage::Preview(_) => "Next",
            Stage::Asked(_) => "Choose",
            Stage::Ended(_) => "",
        }
    }

    pub fn step(&mut self, step: Step) {
        let Some((count, at)) = self.place() else {
            return;
        };
        let to = step.from(at, count);
        match &mut self.stage {
            Stage::Preview(at) => *at = to,
            Stage::Asked(yes) => *yes = to == 1,
            _ => {}
        }
    }

    pub fn next(&mut self, root: &Path) {
        self.stage = match self.stage {
            Stage::Told => Stage::Preview(0),
            Stage::Preview(_) => Stage::Asked(false),
            Stage::Asked(false) => Stage::Told,
            // ponytail: a few kilobytes written on the thread that draws, as the settings are.
            Stage::Asked(true) => {
                let _one = exclusive();
                Stage::Ended(repair(root, &self.plan, |sheet| {
                    let rel = from_root(root, sheet)
                        .ok_or_else(|| std::io::Error::other("not on the card"))?;
                    keep_and_check(root, REPAIR, &rel)
                }))
            }
            ended => ended,
        };
    }

    /// B: one page back. False when there is none before.
    pub fn back(&mut self) -> bool {
        self.stage = match self.stage {
            Stage::Preview(_) => Stage::Told,
            Stage::Asked(_) => Stage::Preview(0),
            Stage::Told | Stage::Ended(_) => return false,
        };
        true
    }
}
