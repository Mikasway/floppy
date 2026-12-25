//! What has nowhere else to go: the card lost its identity while a game was on, and nothing can
//! be kept in the console. Refused until the power off, it would be lost. The card takes it if
//! its games still say it is the one, as they do at the next start
//! ([`crate::save_shelter`]). It stays held all the same: were that another card, the first one
//! still gets it once it is back.

use super::*;
use std::sync::Weak;

/// What a card without an identity has of what is held.
pub(super) struct Lent {
    platform: Platform,
    stem: String,
    /// `None` for a copy in `Backups`.
    file: Option<File>,
    bytes: Weak<Vec<u8>>,
    print: Print,
}

impl Lent {
    pub(super) fn is_of(&self, held: &Held) -> bool {
        std::ptr::eq(self.bytes.as_ptr(), Arc::as_ptr(&held.bytes))
    }
}

pub(super) fn has(lent: &[Lent], held: &Held) -> bool {
    lent.iter().any(|l| l.is_of(held))
}

impl Inner {
    pub(super) fn is_lent(&self, held: &Held) -> bool {
        has(&self.lent, held)
    }

    pub(super) fn lent(&self, platform: Platform, stem: &str, file: File) -> Option<Print> {
        let its = |l: &&Lent| l.platform == platform && l.stem == stem && l.file == Some(file);
        self.lent.iter().find(its).map(|l| l.print)
    }

    /// Its own card has it by now, or it is given up.
    pub(super) fn no_longer_lent(&mut self, platform: Platform, stem: &str, file: File) {
        let its = |l: &Lent| l.platform == platform && l.stem == stem && l.file == Some(file);
        self.lent.retain(|l| !its(l));
    }

    fn lend(&mut self, held: &Held, file: Option<File>) {
        if let Some(file) = file {
            self.no_longer_lent(held.platform, &held.stem, file);
        }
        self.lent.push(Lent {
            platform: held.platform,
            stem: held.stem.clone(),
            file,
            bytes: Arc::downgrade(&held.bytes),
            print: print(&held.bytes),
        });
        let all = self.held.iter_mut().chain(&mut self.to_copy);
        for h in all.filter(|h| Arc::ptr_eq(&h.bytes, &held.bytes)) {
            h.safe = true;
        }
    }
}

impl HeldSaves {
    /// Nothing is asked of the card while all that is held is safe.
    pub(super) fn lend(&self) {
        let mut games: Vec<(Platform, String)> = Vec::new();
        {
            let inner = self.lock();
            for h in inner.held.iter().chain(&inner.to_copy).filter(|h| !h.safe) {
                let game = (h.platform, h.stem.clone());
                if !games.contains(&game) {
                    games.push(game);
                }
            }
        }
        if games.is_empty() {
            return;
        }
        let Some(Err(away)) = self.here().map(|here| here.check()) else {
            return;
        };
        if away.tells_nothing() {
            {
                let _one = save_backup::exclusive();
                for (platform, stem) in games {
                    self.lend_game(platform, &stem);
                }
            }
            // A save that is kept in the console says which resume states are older than it.
            self.shelter();
        }
    }

    fn lend_game(&self, platform: Platform, stem: &str) {
        let (held, copies) = {
            let inner = self.lock();
            let of = |all: &[Held]| -> Vec<Held> {
                let its = |h: &&Held| h.platform == platform && h.stem == stem;
                let its = all.iter().filter(its).filter(|h| !inner.is_lent(h));
                its.map(|h| inner.with_lent(h.whichever())).collect()
            };
            (of(&inner.held), of(&inner.to_copy))
        };
        let Some(any) = held.first().or(copies.first()) else {
            return;
        };
        if !self.is_its_card(any) {
            eprintln!("slot: {stem}: kept in memory only, the card may be another one");
            return;
        }
        let any = any.clone();
        for copy in copies {
            let name = copy.file.name(platform, stem);
            match copy.store_aside() {
                Ok(()) => self.lock().lend(&copy, None),
                Err(e) => eprintln!("slot: {}/{name}: {e}", copy.under),
            }
        }
        for h in &held {
            let name = h.file.name(platform, stem);
            match self.lend_one(h) {
                Ok(()) => {
                    eprintln!("slot: {name}: written to a card with no identity, still held");
                    self.lock().lend(h, Some(h.file));
                }
                Err(e) => eprintln!("slot: {name}: {e}"),
            }
        }
        self.set_older_aside(&any);
    }

    fn lend_one(&self, h: &Held) -> std::io::Result<()> {
        match h.file {
            File::Sav if self.owes_a_copy(h) => Err(std::io::Error::other(
                "the save it replaces is not copied yet",
            )),
            File::Sav => persist::write_sav(&h.root, h.platform, &h.stem, &h.bytes).map(|_| ()),
            File::Resume(core) => {
                if h.there(core) != There::Known {
                    h.keep_card_state(core)?;
                }
                persist::write_resume(&h.root, h.platform, core, &h.stem, &h.bytes)
            }
        }
    }

    /// The next start would go on from a resume state older than the save the card now has.
    fn set_older_aside(&self, any: &Held) {
        let (platform, stem) = (any.platform, &any.stem);
        let older: Vec<_> = {
            let inner = self.lock();
            if inner.lent(platform, stem, File::Sav).is_none() {
                return;
            }
            let its = |(p, s, core): &&(Platform, String, Core)| {
                *p == platform
                    && s == stem
                    && inner.lent(platform, stem, File::Resume(*core)).is_none()
            };
            inner.ahead.iter().filter(its).map(|(_, _, c)| *c).collect()
        };
        for core in older {
            let state = Held {
                over: self.state_seen(platform, core, stem),
                ..self.blank(&any.root, platform, stem, core).whichever()
            };
            let kept = match state.there(core) {
                There::Known => Ok(()),
                _ => state.keep_card_state(core),
            };
            let ring = StateRing::new(&any.root, platform, core, stem);
            if let Err(e) = kept.and_then(|()| ring.set_resume_aside()) {
                eprintln!("slot: resume: {stem}: could not be set aside: {e}");
            }
        }
    }

    /// The card still has the save the game last had on its own, or the resume state. With no
    /// save on either, a resume state that is not the one its own had is another card's.
    fn is_its_card(&self, there: &Held) -> bool {
        let (platform, stem) = (there.platform, &there.stem);
        let Some(now) = there.on_card() else {
            return false;
        };
        if now.is_some() && now == self.lock().lent(platform, stem, File::Sav) {
            return true;
        }
        let states = Core::ALL.map(|core| (core, there.state_on_card(core).flatten()));
        let mut states = states.into_iter().filter(|(_, state)| state.is_some());
        // Its core may have written the save by itself since.
        let lent = |(core, state)| state == self.lock().lent(platform, stem, File::Resume(core));
        if states.clone().any(lent) {
            return true;
        }
        let other = |(core, state)| {
            let seen = self.state_seen(platform, core, stem);
            seen.is_some_and(|seen| seen != state)
        };
        self.seen(platform, stem) == Some(now) && (now.is_some() || !states.any(other))
    }
}
