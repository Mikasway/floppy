//! Bluetooth Headset, in Settings → System: the list of the headphones, and the page of each.

use slot_input::{Action, Btn};
use slot_ui::QuickRow;

use super::{App, Phase};
use crate::headset::{line, message, page_line, page_rows, rows, Headset, PageRow, Row, View};
use crate::networks::NetScreen;

impl App {
    /// The console has a Bluetooth radio, and this is what drives it.
    pub fn set_headset(&mut self, headset: Headset) {
        self.headset = Some(headset);
    }

    pub fn headset_on(&self) -> bool {
        self.state.headset
    }

    fn headset_view(&self) -> View {
        self.headset.as_ref().map(Headset::view).unwrap_or_default()
    }

    /// Headphones are on, by wire or by air: they have a volume of their own.
    pub(super) fn wears_headphones(&self) -> bool {
        self.headset.as_ref().is_some_and(Headset::heard)
            || self.power.as_ref().is_some_and(|p| p.headphones())
    }

    /// The radio is up while it is asked for, and not with the lid closed.
    pub(super) fn headset_tick(&mut self) {
        let on = self.state.headset && !self.shutting_down() && !matches!(self.phase, Phase::Doze { .. });
        let shown = matches!(self.phase, Phase::Headset { .. });
        if let Some(headset) = &mut self.headset {
            headset.set_on(on);
            headset.watch(shown);
        }
    }

    pub(super) fn open_headset(&mut self) {
        self.phase = Phase::Headset { pick: Row::Power, page: None };
    }

    pub(super) fn headset_input(&mut self, action: Action) {
        let view = self.headset_view();
        let Phase::Headset { pick, page } = &self.phase else {
            return;
        };
        let (pick, page) = (pick.clone(), *page);
        let step = |at: usize, n: usize| match action {
            Action::GbaDown(Btn::Up) => Some((at + n - 1) % n),
            Action::GbaDown(Btn::Down) => Some((at + 1) % n),
            _ => None,
        };
        let back = matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu);
        let press = action == Action::GbaDown(Btn::A);
        let turn = matches!(action, Action::GbaDown(Btn::Left | Btn::Right));
        if let (Some(at), Row::Device(mac)) = (page, &pick) {
            let rows = page_rows(&view, mac);
            let to = match step(at, rows.len()) {
                Some(to) => Some(to),
                None if back => None,
                None if press && rows[at] != PageRow::Status => {
                    self.press_headset(rows[at], mac);
                    (rows[at] != PageRow::Forget).then_some(at)
                }
                None => return,
            };
            let pick = match press && rows[at] == PageRow::Forget {
                true => Row::Power,
                false => pick,
            };
            self.phase = Phase::Headset { pick, page: to };
            return;
        }
        if back {
            self.phase = Phase::QuickMenu { row: QuickRow::Headset };
            return;
        }
        let rows = rows(self.state.headset, &view);
        let at = rows.iter().position(|r| *r == pick).unwrap_or(0);
        if let Some(to) = step(at, rows.len()) {
            self.phase = Phase::Headset { pick: rows[to].clone(), page: None };
        } else if press || (turn && rows[at] == Row::Power) {
            self.pick_headset(rows[at].clone(), &view);
        }
    }

    fn pick_headset(&mut self, row: Row, view: &View) {
        match &row {
            Row::Power => {
                self.state.headset = !self.state.headset;
                self.persist();
            }
            Row::Device(mac) if view.devices.iter().any(|d| d.mac == *mac && d.paired) => {
                self.phase = Phase::Headset { pick: row, page: Some(1) };
            }
            Row::Device(mac) => self.press_headset(PageRow::Join, mac),
            Row::Search => {
                if let Some(headset) = &self.headset {
                    headset.search();
                }
            }
        }
    }

    fn press_headset(&self, row: PageRow, mac: &str) {
        let Some(headset) = &self.headset else {
            return;
        };
        match row {
            PageRow::Status => {}
            PageRow::Join => headset.join(mac),
            PageRow::Leave => headset.leave(mac),
            PageRow::Forget => headset.forget(mac),
        }
    }

    pub(super) fn headset_screen(&self) -> Option<NetScreen> {
        let Phase::Headset { pick, page } = &self.phase else {
            return None;
        };
        let (on, view) = (self.state.headset, self.headset_view());
        if let (Some(at), Row::Device(mac)) = (page, pick) {
            return Some(NetScreen {
                lines: page_rows(&view, mac).iter().map(|r| page_line(*r, &view, mac)).collect(),
                selected: *at,
                message: message(on, &view),
            });
        }
        let rows = rows(on, &view);
        Some(NetScreen {
            lines: rows.iter().map(|r| line(r, on, &view)).collect(),
            selected: rows.iter().position(|r| r == pick).unwrap_or(0),
            message: message(on, &view),
        })
    }

    /// What A does there.
    pub(super) fn headset_action(&self) -> Option<&'static str> {
        let Phase::Headset { pick, page } = &self.phase else {
            return None;
        };
        let view = self.headset_view();
        if let (Row::Device(mac), Some(at)) = (pick, page) {
            return match page_rows(&view, mac)[*at] {
                PageRow::Status => None,
                PageRow::Join => Some("Connect"),
                PageRow::Leave => Some("Disconnect"),
                PageRow::Forget => Some("Forget"),
            };
        }
        // One found a while ago may be gone: the first line is lit then.
        let listed = rows(self.state.headset, &view).contains(pick);
        match pick {
            Row::Search if listed => Some("Scan"),
            Row::Device(mac) if listed => match view.devices.iter().any(|d| d.mac == *mac && d.paired) {
                true => Some("Open"),
                false => Some("Connect"),
            },
            _ => Some("Change"),
        }
    }
}
