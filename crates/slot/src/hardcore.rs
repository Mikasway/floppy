#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Hardcore {
    active: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Aid {
    LoadState,
    Rewind,
    Cheats,
    PreemptiveFrames,
    FastForward,
}

impl Hardcore {
    pub(crate) fn launch(&mut self, requested: bool) {
        self.active = requested;
    }

    pub(crate) fn disable(&mut self) {
        self.active = false;
    }

    pub(crate) fn permits(self, aid: Aid) -> bool {
        !self.active || matches!(aid, Aid::FastForward)
    }

    pub(crate) fn clean_launch(self, already_clean: bool) -> bool {
        already_clean || !self.permits(Aid::LoadState)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Aid::*;

    #[test]
    fn only_a_fresh_launch_activates_and_disabling_is_immediate() {
        let mut mode = Hardcore::default();
        for aid in [LoadState, Rewind, Cheats, PreemptiveFrames] {
            assert!(mode.permits(aid));
        }
        mode.launch(true);
        assert!(mode.clean_launch(false));
        for aid in [LoadState, Rewind, Cheats, PreemptiveFrames] {
            assert!(!mode.permits(aid));
        }
        assert!(mode.permits(FastForward));
        mode.disable();
        assert!(mode.permits(LoadState));
        assert!(!mode.clean_launch(false));
    }
}
