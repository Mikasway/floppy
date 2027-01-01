use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use slot_input::{Action, Btn, Entry, Gestures, Millis, RawEvent};
use slot_retro::{ButtonMask, Rumble};
use slot_store::{Core, Platform};
use slot_ui::FfState;

pub const RUMBLE_MIN_MS: Millis = 100;
pub const RUMBLE_MAX_MS: Millis = 150;

use crate::app::{App, Phase};
use crate::audio::{opened_sink, AudioSink, Ring, Sfx};
use crate::core::{open_core, Opened};
use crate::emu::{CoreState, EmuHandle, Speed};
use crate::core_file::CoreFile;
use crate::core_save::{CoreSave, Saved};
use crate::frames::FrameRef;
use crate::input::{buttons_of, Pad};
use crate::persist;
use crate::prefetch::Prefetch;
use crate::print_scene::Cue;
use crate::save_backup::daily::DayCopy;
use crate::save_shelter::Place;
use crate::second_pad::{presses, Pads, GUIDE};

pub struct Session {
    root: PathBuf,
    app: App,
    emu: Option<EmuHandle>,
    /// The game of that core when it saves by itself, and what it did.
    own_save: Option<(String, Arc<Saved>)>,
    launches: u64,
    opening: Option<Opening>,
    sink: Box<dyn AudioSink>,
    deck: crate::music::deck::Deck,
    gestures: Gestures,
    entries: Vec<Entry>,
    captured: Vec<Btn>,
    pad: Pad,
    /// A gamepad plugged into the console, and what it holds down.
    second: Option<ButtonMask>,
    /// What of it went in as the console's own buttons: see [`Self::steer`].
    steered: u16,
    /// The buttons of a phone, read once a frame.
    phone: Option<ButtonMask>,
    sent: u16,
    rewinding: bool,
    fast: bool,
    motor: u16,
    pulse: Option<(Millis, u16)>,
    prefetch: Prefetch,
    reloading: bool,
    driven: bool,
    fixed_present: bool,
    buzz_ends: Option<Instant>,
}

impl Session {
    pub fn boot(root: PathBuf) -> Self {
        Self::boot_with(root, opened_sink())
    }

    pub fn boot_with(root: PathBuf, sink: Box<dyn AudioSink>) -> Self {
        Self::boot_sheltered(root, sink, None)
    }

    /// `shelter` is where the saves the card refuses wait off the card.
    pub fn boot_sheltered(root: PathBuf, sink: Box<dyn AudioSink>, shelter: Option<Place>) -> Self {
        let app = App::boot(&root);
        if let Some(shelter) = &shelter {
            app.open_shelter(shelter);
        }
        let mut session = Session {
            app,
            root,
            emu: None,
            own_save: None,
            launches: 0,
            opening: None,
            sink,
            deck: Default::default(),
            gestures: Gestures::new(),
            entries: Vec::new(),
            captured: Vec::new(),
            pad: Pad::default(),
            second: None,
            steered: 0,
            phone: None,
            sent: 0,
            rewinding: false,
            fast: false,
            motor: 0,
            pulse: None,
            prefetch: Prefetch::default(),
            reloading: false,
            driven: false,
            fixed_present: false,
            buzz_ends: None,
        };
        // A game left running comes straight back. Its core loads on its own thread, so start it
        // now and let the card read overlap the rest of the boot. Waiting for the first update
        // left a cold boot (after a power off) idle on the slot for the whole load.
        if session.inserting() {
            session.sync_core();
        }
        session
    }

    pub fn play_sfx(&mut self, sfx: Sfx) {
        let ring = self.sink.ring();
        let rate = ring.sample_rate();
        if rate == 0 {
            return;
        }
        let samples = sfx.render(rate);
        self.mix_at(samples, self.app.cart_sounds());
    }

    /// A sound of slot's own over what plays, at its volume under the console's.
    fn mix_at(&self, mut samples: Vec<i16>, level: u8) {
        crate::audio::volume::apply(&mut samples, level.saturating_mul(100 / slot_store::SOUND_MAX));
        crate::audio::volume::apply(&mut samples, self.app.output_volume());
        self.sink.ring().mix(&samples);
    }

    /// The click of a button on the shelf and in the menus. In a game the buttons are the game's.
    fn click(&self, action: Action) {
        let (Action::GbaDown(btn), level) = (action, self.app.button_sounds()) else {
            return;
        };
        let rate = self.sink.ring().sample_rate();
        if level == 0 || rate == 0 || self.playing() {
            return;
        }
        if let Some(click) = crate::audio::Click::of(btn) {
            self.mix_at(click.render(rate), level);
        }
    }

    fn play_print_cue(&mut self, cue: Cue) {
        match cue {
            Cue::Buzz => {
                self.play_sfx(Sfx::PrintBuzz);
                let left = Duration::from_secs_f32(Sfx::PrintBuzz.tail());
                self.buzz_ends = Some(Instant::now() + left);
            }
            Cue::Tear => self.play_sfx(Sfx::Tear),
            Cue::BuzzOff => {
                if self
                    .buzz_ends
                    .take()
                    .is_some_and(|end| Instant::now() < end)
                {
                    self.sink.ring().hush();
                }
            }
        }
    }

    pub fn audio_queued(&self) -> usize {
        self.sink.ring().queued_frames()
    }

    pub fn audio_ring(&self) -> std::sync::Arc<Ring> {
        self.sink.ring()
    }

    pub fn close_audio(&mut self) {
        self.sink.close();
    }

    pub fn rumble(&mut self, strength: u16) {
        if strength == self.motor {
            return;
        }
        self.motor = strength;
        self.app.set_rumble(strength);
    }

    pub fn prefetching(&self) -> Option<&std::path::Path> {
        self.prefetch.reading()
    }

    pub fn core_rumble(&self) -> Option<&Rumble> {
        self.emu.as_ref().map(EmuHandle::rumble)
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn ring(&self) -> std::sync::Arc<crate::audio::Ring> {
        self.sink.ring()
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn emu(&self) -> Option<&EmuHandle> {
        self.emu.as_ref()
    }

    pub fn set_fixed_present(&mut self, fixed: bool) {
        self.fixed_present = fixed;
        if let Some(emu) = &self.emu {
            emu.set_fixed_present(fixed);
        }
    }

    pub fn set_driven(&mut self, driven: bool) {
        self.driven = driven;
        if let Some(emu) = &self.emu {
            emu.set_driven(driven);
        }
    }

    pub fn step_emulator(&self, present: Duration, timeout: Duration) -> bool {
        let ahead = crate::ds_view::playing(self);
        self.emu.as_ref().is_some_and(|emu| match ahead {
            true => emu.step_ahead(present, timeout),
            false => {
                emu.tick(present);
                !emu.wait_frame(timeout) && emu.locked()
            }
        })
    }

    pub fn frame(&self) -> Option<FrameRef> {
        self.emu.as_ref().and_then(|e| e.latest_frame())
    }

    pub fn core_settling(&self) -> bool {
        self.opening.is_some()
            || self
                .emu
                .as_ref()
                .is_some_and(|e| e.state() == CoreState::Loading)
    }

    pub fn has_core(&self) -> bool {
        self.emu.is_some() || self.opening.is_some()
    }

    pub fn frame_ready(&self) -> bool {
        self.emu.as_ref().is_some_and(EmuHandle::frame_ready)
    }

    pub fn launches(&self) -> u64 {
        self.launches
    }

    pub fn frames_published(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::published_count)
    }

    /// The keys last handed to the core.
    pub fn pad_sent(&self) -> u16 {
        self.sent
    }

    pub fn observed_speed(&self) -> Option<Speed> {
        self.emu.as_ref().map(EmuHandle::observed_speed)
    }

    pub fn frames_taken(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::frames_taken)
    }

    pub fn game_visible(&self) -> bool {
        self.app.game_visible()
    }

    pub fn feed(&mut self, events: impl IntoIterator<Item = RawEvent>, now: Millis) {
        let steered = self.steer();
        let events = events.into_iter().chain(steered);
        let mut actions = Vec::new();
        let latched = self.gestures.ff_latched();
        self.gestures.set_context(self.app.input_context());
        let entries = self.app.button_entries();
        if self.entries != entries {
            self.gestures.set_entries(entries.clone());
            self.entries = entries;
        }
        for ev in events {
            if self.app.capturing() {
                match ev {
                    RawEvent::Down(b) => self.captured.push(b),
                    RawEvent::Up(b) => self.captured.retain(|x| *x != b),
                }
                self.gestures.observe(ev);
                self.app.capture_input(ev);
                continue;
            }
            if let RawEvent::Up(b) = ev {
                if let Some(at) = self.captured.iter().position(|x| *x == b) {
                    self.captured.remove(at);
                    self.gestures.observe(ev);
                    continue;
                }
            }
            actions.extend(self.gestures.feed(ev, now));
        }
        actions.extend(self.gestures.tick(now));
        if !latched && self.app.in_game_menu().is_some() {
            actions.extend(self.gestures.drop_ff_latch());
        }
        for action in actions {
            self.act(action);
        }
        self.sync_pad();
    }

    fn sync_pad(&mut self) {
        for btn in self.app.taken_buttons() {
            self.pad.apply(Action::GbaUp(btn));
        }
        let [_, touch] = self.app.ds_buttons();
        self.app.set_ds_touching(touch.is_some_and(|b| self.pad.holds(b)));
        if let Some(emu) = &self.emu {
            let mut mask = self.pad.mask(&self.app.playing_controls());
            if self.app.console_triggers() {
                mask.0 |= self.pad.triggers();
            }
            let pads = Pads::of(mask, self.second_player(), self.app.pad_is_first());
            let mask = pads.first;
            if trace() && mask.0 != self.sent {
                eprintln!("slot: pad {:#06x}", mask.0);
            }
            self.sent = mask.0;
            emu.set_input(mask);
            emu.set_second_pad(pads.second);
        }
    }

    /// On a TV the gamepad is the console's own buttons, menus and shelf included: the console may
    /// be out of reach. Not while it plays the first port by itself, or the console's buttons
    /// would play it too; its middle button still opens the menu.
    fn steer(&mut self) -> Vec<RawEvent> {
        let pad = self.second.filter(|_| self.app.on_tv()).unwrap_or_default().0;
        let now = match self.app.second_pad_plays() && self.playing() {
            true => pad & GUIDE,
            false => pad,
        };
        presses(std::mem::replace(&mut self.steered, now), now)
    }

    /// The buttons of a second player's pad on this console, `None` when it is unplugged. It only
    /// plays: slot's shortcuts and menus stay on the console's own buttons, but on a TV.
    pub fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
        self.second = pad;
        self.app.set_tv_pad(pad.is_some() && self.app.on_tv());
        self.app.set_second_pad(pad.or(self.phone).is_some());
    }

    fn second_player(&self) -> Option<ButtonMask> {
        let pad = self.second.or(self.phone).filter(|_| self.app.second_pad_plays())?;
        Some(match self.playing() {
            true => ButtonMask(pad.0 & buttons_of(self.app.playing_platform())),
            false => ButtonMask::default(),
        })
    }

    fn bridge_link(&mut self, f: impl FnOnce(&mut App)) {
        let had_link = self.app.link_active();
        f(&mut self.app);
        if had_link && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.end_link();
            }
        }
    }

    fn act(&mut self, action: Action) {
        if trace() {
            eprintln!("slot: {action:?} in {:?}", self.app.phase());
        }
        let menu_open = self.app.in_game_menu().is_some();
        match action {
            Action::RewindStart if !menu_open && self.app.permits(crate::hardcore::Aid::Rewind) => {
                self.rewinding = true;
            }
            Action::RewindStop => self.rewinding = false,
            Action::FfStart if !menu_open => self.fast = true,
            Action::FfStop => self.fast = false,
            _ => {}
        }
        let menu = self.overlaid();
        self.click(action);
        self.bridge_link(|app| app.apply(action));
        if matches!(
            action,
            Action::VolumeUp | Action::VolumeDown | Action::MuteToggle
        ) {
            if let Some(emu) = &self.emu {
                emu.set_volume(self.app.output_volume());
            }
        }
        if menu || self.overlaid() {
            self.pad.clear();
        } else if self.app.takes_from_the_game(action) {
            if let Action::GbaDown(btn) | Action::GbaUp(btn) = action {
                self.pad.apply(Action::GbaUp(btn));
            }
        } else {
            let [switch, _] = self.app.ds_buttons();
            let was = switch.is_some_and(|b| self.pad.holds(b));
            self.pad.apply(action);
            if !was && switch.is_some_and(|b| self.pad.holds(b)) {
                self.app.switch_ds_screens();
            }
        }
        self.sync_rumble();
    }

    pub fn update(&mut self, dt: f32) {
        self.bridge_link(|app| app.update(dt));
        self.phone = self.app.phone_presses(self.second.is_some());
        self.set_second_pad(self.second);
        self.sink.hold_open(self.app.headphones());
        if let Some(emu) = &self.emu {
            emu.set_volume(self.app.output_volume());
        }
        if let Some((client_id, transport)) = self.app.take_link_transport() {
            match &self.emu {
                Some(_) if self.app.link_player().is_some() && !self.app.allow_aid(crate::hardcore::Aid::LoadState) => {
                    self.app.end_link();
                }
                Some(emu) => match self.app.link_player() {
                    Some(player) if crate::two_players::shares(self.app.core()) => {
                        emu.begin_shared(player, transport)
                    }
                    Some(player) => emu.begin_cable(player, transport),
                    None => emu.begin_link(client_id, transport),
                },
                None => eprintln!("slot: link: a transport arrived with no core to run it"),
            }
        }
        if let Some((_, saved)) = self.own_save.as_ref().filter(|(_, saved)| saved.is_fresh()) {
            if self.app.save_soon() {
                saved.seen();
            }
        }
        let mut recoloured = false;
        if let Some(p) = self.app.take_gb_colors() {
            if let Some(emu) = &self.emu {
                for (key, value) in crate::core::palette_options(self.app.core(), p) {
                    emu.set_option(key, value);
                }
                recoloured = true;
            }
        }
        if let Some(on) = self.app.take_colour_correction() {
            if let Some((key, value)) =
                crate::core::colour_option(self.app.core(), self.app.playing_platform(), on)
            {
                if let Some(emu) = &self.emu {
                    emu.set_option(key, value);
                    recoloured = true;
                }
            }
        }
        if recoloured && self.held() && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.refresh();
            }
        }
        if let Some(emu) = &self.emu {
            emu.set_preemptive(self.app.preemptive_frames());
            self.app.set_eased(emu.eased());
            if emu.closed_itself() {
                self.app.game_closed_itself();
            }
            self.app.set_stick_code(emu.stick_code());
            self.app.set_drawing_code(emu.drawing_code());
            emu.set_drawing_code(self.app.skip_drawing());
            if let Some(offered) = emu.take_option_cheats() {
                self.app.adopt_option_cheats(&offered);
            }
            if let Some(codes) = self.app.take_cheats_wanted() {
                emu.set_cheats(codes);
            }
            if let Some(at) = self.app.take_disc_wanted() {
                emu.set_disc(at);
            } else {
                self.app.set_discs(emu.discs());
            }
        } else {
            self.app.set_stick_code(0);
            self.app.set_drawing_code(false);
            self.app.set_discs(None);
        }
        if let Some((stem, serial)) = self.app.take_link_reload() {
            self.reload_for_link(&stem, serial);
        }
        if self.app.link_active() {
            if self.emu.as_ref().is_some_and(EmuHandle::bios_mismatch) {
                self.bridge_link(|app| app.bios_mismatch());
            } else if self.emu.as_ref().is_some_and(EmuHandle::split) {
                self.bridge_link(|app| app.link_split());
            } else if self.emu.as_ref().is_some_and(EmuHandle::link_gave_up) {
                self.bridge_link(|app| app.link_garbled());
            } else if self.emu.as_ref().is_some_and(EmuHandle::peer_ended) {
                self.bridge_link(|app| app.peer_ended());
            } else if self.emu.as_ref().is_some_and(EmuHandle::link_lost) {
                self.app.peer_lost();
            }
        }
        // Before the core: a game that starts finds the ring free of the music.
        let (order, volume) = (self.app.music_order(), self.app.music_volume());
        if let Some(heard) = self.deck.sync(order, &self.sink.ring(), volume) {
            self.app.music_heard(heard);
        }
        self.sink.ring().set_awake(self.app.expects_sound() || self.deck.sounding());
        let still = self.observed_speed().is_none_or(|s| s == Speed::Paused);
        if self.app.lid_sound(still && !self.deck.sounding(), self.sink.alive()) {
            self.sink.revive();
        }
        if let Some(sfx) = self.app.take_sfx() {
            self.play_sfx(sfx);
        }
        for cue in self.app.take_print_cues() {
            self.play_print_cue(cue);
        }
        self.sync_core();
        self.sync_reload();
        if !self.has_core() {
            for action in self.gestures.drop_ff_latch() {
                self.act(action);
            }
        }
        let ready = self.emu.as_ref().is_some_and(EmuHandle::has_published);
        if ready && !self.app.game_ready() {
            launch("first frame shown");
        }
        self.app.set_game_ready(ready);
        self.sync_speed();
        self.sync_rewind_hud();
        self.sync_ff_hud();
        self.sync_rumble();
        self.sync_pad();
        let now = self.app.now();
        self.prefetch.browse(self.app.browsed_rom(), now);
    }

    fn sync_rumble(&mut self) {
        let asked = match &self.emu {
            Some(emu) if self.playing() && self.app.rumble_enabled() => emu.rumble().strength(),
            _ => {
                self.pulse = None;
                return self.rumble(0);
            }
        };
        let now = self.app.now();
        let want = match (asked, self.pulse) {
            (0, Some((at, strength))) if now.saturating_sub(at) < RUMBLE_MIN_MS => strength,
            (0, _) => {
                self.pulse = None;
                0
            }
            (asked, Some((at, _))) => {
                self.pulse = Some((at, asked));
                if now.saturating_sub(at) < RUMBLE_MAX_MS {
                    asked
                } else {
                    0
                }
            }
            (asked, None) => {
                self.pulse = Some((now, asked));
                asked
            }
        };
        self.rumble(want);
    }

    fn sync_ff_hud(&mut self) {
        let ff = match (self.actually_fast_forwarding(), self.gestures.ff_latched()) {
            (false, _) => FfState::Off,
            (true, false) => FfState::Held,
            (true, true) => FfState::Latched,
        };
        self.app.set_ff(ff);
    }

    fn sync_rewind_hud(&mut self) {
        let fill = self
            .actually_rewinding()
            .then(|| self.emu.as_ref().map(EmuHandle::rewind_fill))
            .flatten();
        match fill {
            Some(fill) => self.app.show_rewind(fill),
            None => self.app.hide_rewind(),
        }
    }

    fn actually_rewinding(&self) -> bool {
        self.rewinding && self.playing() && self.app.may_rewind()
    }

    fn actually_fast_forwarding(&self) -> bool {
        self.fast && self.playing() && self.app.may_fast_forward()
    }

    fn inserting(&self) -> bool {
        matches!(self.app.phase(), Phase::Inserting { .. })
    }

    fn showing_polaroids(&self) -> bool {
        matches!(self.app.phase(), Phase::Polaroids { .. })
    }

    fn overlaid(&self) -> bool {
        self.showing_polaroids() || self.held()
    }

    fn playing(&self) -> bool {
        matches!(self.app.phase(), Phase::Playing { .. }) && !self.held()
    }

    fn held(&self) -> bool {
        self.app.held()
    }

    fn dozing(&self) -> bool {
        matches!(self.app.phase(), Phase::Doze { .. })
    }

    fn ejecting(&self) -> bool {
        matches!(self.app.phase(), Phase::Ejecting { .. })
    }

    fn sync_speed(&self) {
        if let Some(emu) = &self.emu {
            emu.set_fast_quarters(u32::from(self.app.ff_speed()));
            emu.set_ff_sound(self.app.ff_sound());
            emu.set_speed(
                if self.inserting()
                    || self.ejecting()
                    || self.showing_polaroids()
                    || self.dozing()
                    || (self.held() && !self.app.link_active())
                {
                    Speed::Paused
                } else if self.actually_fast_forwarding() {
                    Speed::Fast
                } else {
                    Speed::Normal
                },
            );
            emu.set_rewinding(self.actually_rewinding());
            emu.set_rewind_recording(self.app.records_rewind());
        }
    }

    fn no_core() -> bool {
        std::env::var_os("SLOT_NO_CORE").is_some_and(|v| v != "0")
    }

    /// Closes the core. What it saved as it did goes to the card like any other save.
    fn drop_core(&mut self) {
        self.emu = None;
        if let Some((stem, saved)) = self.own_save.take() {
            for (file, sav) in saved.left() {
                self.app.core_save_left(file, stem.clone(), sav);
            }
        }
    }

    /// Before slot stops or the console goes off, for a core that saves as it closes. One that
    /// hangs must not keep the console on: it is left where it is.
    pub fn close_core_save(&mut self) {
        if self.own_save.is_none() {
            return;
        }
        match self.emu.as_mut().is_none_or(EmuHandle::close) {
            true => self.drop_core(),
            false => eprintln!("slot: the core does not close: what it saves then is lost"),
        }
    }

    fn sync_core(&mut self) {
        if Self::no_core() {
            return;
        }
        let stem = match self.app.phase() {
            Phase::Shelf => {
                self.opening = None;
                self.drop_core();
                self.app.core_closed();
                return;
            }
            Phase::Inserting { cart, .. } => cart.clone(),
            _ => return,
        };
        // A game going to PPSSPP or to port.sh loads no core here.
        if self.app.hands_over() {
            return;
        }
        if self.emu.is_none() && self.opening.is_none() {
            let (_, serial) = self.app.link_mode(&stem);
            self.spawn_core(&stem, serial);
        }
        if !self.finish_opening() {
            return;
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                if let (true, Some(emu)) = (self.app.palette_live(), &self.emu) {
                    for (key, value) in
                        crate::core::palette_options(self.app.core(), self.app.gb_colors())
                    {
                        emu.set_option(key, value);
                    }
                }
                self.app.on_core_ready()
            }
            Some(CoreState::Failed) | None => {
                self.drop_core();
                self.app.on_core_failed();
            }
        }
    }

    fn spawn_core(&mut self, stem: &str, serial: &'static str) {
        let Some(cart) = self
            .app
            .seated_cart()
            .filter(|c| c.stem == stem)
        else {
            return;
        };
        let platform = cart.platform;
        let rom = cart.rom.clone();
        let cart = cart.clone();
        // The core that really opens: app.core, the resume read and every StateRing follow it.
        let own = crate::core::installed(&self.root, cart.core(&self.root, self.app.gb_core()));
        let core = self
            .app
            .link_core()
            .filter(|c| c.runs(platform))
            .unwrap_or(own);
        let switched = core != own;
        launch(&format!("opening {stem} on {}", core.as_str()));
        self.app.set_core(core);
        self.app.set_platform(platform);
        self.app
            .set_video_mode(crate::video_mode::video_mode_for(&self.root, stem));
        self.app.set_link_loaded(serial);
        let root = self.root.clone();
        let stem = stem.to_owned();
        let clean = self.app.starting_clean() || switched;
        let player = self.app.link_player();
        let guest = crate::two_players::guest(core, player);
        // A save the card refused earlier is still newer than the one on it. Not read while a
        // retry is writing it.
        self.app.finish_writes();
        // FinalBurn Neo has no other save than its file.
        let plain = core != Core::Fbneo;
        let held_sav = match plain {
            true => self.app.held_sav(platform, &stem),
            false => None,
        };
        let from_card = plain && held_sav.is_none();
        // The joiner of a game for two plays from none of its own.
        let own = if guest { &[] } else { CoreFile::of(core) };
        let own = own.iter().map(|file| (*file, self.app.held_core_file(*file, &stem)));
        let held_own: Vec<_> = own.collect();
        let held_resume = self.app.held_resume(platform, core, &stem);
        let outdated = self.app.resume_outdated(platform, core, &stem);
        let chosen = self.app.gb_colors();
        let colour = self.app.colour_correction_for(platform);
        let here = self.app.held_saves().card_in();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let join = std::thread::Builder::new()
            .name("slot-open".into())
            .spawn(move || {
                // One the server gave may be on its way to the card: it is read once it is whole,
                // and no other starts.
                drop(crate::save_backup::exclusive());
                let day_copy = DayCopy::start(&root, &cart, here);
                let resume = match clean {
                    true => Ok(None),
                    false => match held_resume {
                        Some(state) => Ok(Some(state)),
                        None if outdated => Ok(None),
                        None => persist::read_resume(&root, platform, core, &stem),
                    },
                };
                launch("resume state read");
                // Copied here, off the screen's thread: a big one takes a while.
                let start = resume.as_ref().ok().cloned().flatten();
                // A .zip is unpacked to the temporary folder, so every core gets the ROM itself.
                // A patched game is made there too, or does not start.
                let dir = std::env::temp_dir().join("slot-rom");
                let rom = match (crate::patch::shelf::is_patched(&cart), platform.takes_zip()) {
                    (true, _) => crate::patch::launch::playable(&root, &cart, &dir, &stopped)?,
                    (false, true) => {
                        slot_store::archive::playable_rom(&rom, &stem, &dir).unwrap_or_else(|e| {
                            eprintln!("slot: could not unpack {}: {e}", rom.display());
                            rom
                        })
                    }
                    (false, false) => rom,
                };
                #[cfg(target_os = "linux")]
                let rom = match core {
                    slot_store::Core::Nodosumi => {
                        let system = std::path::Path::new(crate::dreamcast::SYSTEM);
                        crate::dreamcast::playable(&rom, system).unwrap_or_else(|e| {
                            eprintln!("slot: could not prepare {}: {e}", rom.display());
                            rom
                        })
                    }
                    _ => rom,
                };
                launch("rom ready");
                let palette = crate::core::palette_for(chosen, platform, &rom, player);
                let console = (core == slot_store::Core::Nodosumi)
                    .then(|| crate::dreamcast::region_options(&stem, slot_store::game_language()));
                #[cfg(target_os = "linux")]
                if let Some(options) = &console {
                    let system = std::path::Path::new(crate::dreamcast::SYSTEM);
                    if let Err(e) = crate::dreamcast::configure(system, options) {
                        eprintln!("slot: could not set the Dreamcast's language: {e}");
                    }
                }
                let mut opened = open_core(&root, core, platform, serial, colour, palette, player);
                crate::core::apply_game_boy_player(&mut *opened.core, core, platform, &rom);
                for (key, value) in console.into_iter().flatten() {
                    opened.core.set_option(key, value);
                }
                launch("core opened");
                let sav = match held_sav {
                    Some(sav) => Ok(Some(sav)),
                    None if plain => persist::read_sav(&root, platform, &stem),
                    None => Ok(None),
                };
                let own = held_own.into_iter().map(|(file, held)| OwnSave {
                    file,
                    from_card: held.is_none(),
                    read: match held {
                        Some(sav) => Ok(Some(sav)),
                        None => persist::read_core_file(&root, file, &stem),
                    },
                });
                let own = own.collect();
                launch("save read");
                // Some cores write their saves by themselves, from the moment they have the game.
                if let Some(copy) = day_copy {
                    copy.wait();
                }
                launch("save of the day kept");
                Ok(Loaded {
                    opened,
                    rom,
                    cart,
                    platform,
                    player,
                    palette_live: palette.is_some(),
                    own,
                    sav,
                    from_card,
                    resume,
                    start,
                    switched,
                })
            })
            .ok();
        self.opening = join.map(|join| Opening { join: Some(join), stop });
    }

    fn finish_opening(&mut self) -> bool {
        let Some(opening) = &mut self.opening else {
            return true;
        };
        if !opening.join.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let loaded = opening.join.take().and_then(|j| j.join().ok());
        self.opening = None;
        let loaded = match loaded {
            Some(Ok(loaded)) => loaded,
            Some(Err(notice)) => {
                self.app.say_launch_notice(notice);
                return true;
            }
            None => return true,
        };
        // Dropped before the core has the game: some write their saves by themselves.
        if let Err(e) = self.app.held_saves().card_in() {
            self.app.sav_read(loaded.own.first().map(|own| own.file), Err(e));
            return true;
        }
        if self.app.core() == Core::Fbneo && !loaded.opened.named {
            self.app.on_core_failed();
            return false;
        }
        self.app.set_palette_live(loaded.palette_live);
        self.app.set_named_core(loaded.opened.named);
        let ring = self.sink.ring();
        if let (true, Ok(sav)) = (loaded.from_card, &loaded.sav) {
            self.app.saw_save(None, sav.as_deref());
        }
        let sav = self.app.sav_read(None, loaded.sav);
        let own = loaded.own.into_iter().filter_map(|own| {
            if let (true, Ok(sav)) = (own.from_card, &own.read) {
                self.app.saw_save(Some(own.file), sav.as_deref());
            }
            // Started without a save that is there but does not read: none is written over it.
            Some((own.file, self.app.sav_read(Some(own.file), own.read)?))
        });
        let own: Vec<_> = own.collect();
        let resume = self.app.resume_read(loaded.resume);
        let (sav_unread, resume_unread) = (sav.is_none(), resume.is_none());
        let (core, rom, sav, resume) = (
            loaded.opened.core,
            loaded.rom,
            sav.flatten(),
            resume.flatten(),
        );
        let named = loaded.opened.named;
        let guest = crate::two_players::guest(self.app.core(), loaded.player);
        let which = self.app.core();
        let core: Box<dyn slot_retro::RetroCore> = match CoreFile::of(which) {
            [_, ..] if !guest => {
                let saved = Arc::new(Saved::default());
                self.own_save = Some((loaded.cart.stem.clone(), saved.clone()));
                Box::new(CoreSave::new(core, which, crate::core_save::dir(), own, saved))
            }
            _ => core,
        };
        let ach = self.app.achievements();
        let core = ach.wrap(core, &loaded.cart, named, loaded.player);
        let emu = match loaded.player.filter(|_| loaded.platform == Platform::Gba) {
            Some(p) => EmuHandle::spawn_linked(core, rom, ring, sav, resume, p),
            None => EmuHandle::spawn(core, rom, ring, sav, resume),
        };
        if sav_unread {
            emu.refuse_save_ram();
        }
        // What is played until the joiner's own core is back is not kept either.
        let borrowed = loaded.switched || guest;
        if resume_unread || borrowed {
            emu.refuse_resume();
        }
        self.app.set_resume_unread(resume_unread || borrowed);
        emu.set_volume(self.app.output_volume());
        emu.set_driven(self.driven);
        if self.reloading {
            emu.set_eased(self.app.eased());
        }
        emu.set_fixed_present(self.fixed_present);
        self.app.set_snapshot(Box::new(emu.snapshot()));
        // The same game loaded again for a link is still the same session.
        self.app.begin_session(loaded.start.filter(|_| !self.reloading));
        self.emu = Some(emu);
        self.launches += 1;
        true
    }

    fn reload_for_link(&mut self, stem: &str, serial: &'static str) {
        eprintln!("slot: link: loading {stem} again with gpsp_serial={serial}");
        if self.emu.is_some() {
            self.app.flush_resume();
        }
        self.opening = None;
        self.drop_core();
        self.spawn_core(stem, serial);
        self.reloading = true;
    }

    fn sync_reload(&mut self) {
        if !self.reloading || !self.finish_opening() {
            return;
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                self.reloading = false;
                self.app.link_reload_done();
            }
            Some(CoreState::Failed) | None => {
                self.reloading = false;
                self.drop_core();
                self.app.link_reload_failed();
                if let Some((stem, serial)) = self.app.take_link_reload() {
                    self.reload_for_link(&stem, serial);
                }
            }
        }
    }
}

struct Loaded {
    opened: Opened,
    rom: PathBuf,
    cart: slot_store::Cart,
    platform: Platform,
    player: Option<u8>,
    palette_live: bool,
    /// Those its core keeps by itself.
    own: Vec<OwnSave>,
    sav: std::io::Result<Option<Vec<u8>>>,
    /// Not one the card has yet to take.
    from_card: bool,
    resume: std::io::Result<Option<Vec<u8>>>,
    /// The same state again, for the album ([`crate::session_start`]).
    start: Option<Vec<u8>>,
    switched: bool,
}

struct OwnSave {
    file: CoreFile,
    /// As for [`Loaded::from_card`].
    from_card: bool,
    read: std::io::Result<Option<Vec<u8>>>,
}

struct Opening {
    /// The words of a patched game that could not be made, in place of it.
    join: Option<JoinHandle<Result<Loaded, slot_ui::LaunchNotice>>>,
    /// Set when it is given up: a patched game made on the card takes a while.
    stop: Arc<AtomicBool>,
}

impl Drop for Opening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(crate) fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SLOT_TRACE").is_some())
}

fn launch(step: &str) {
    eprintln!("slot: launch: {step} at {:.1} ms", crate::boot_time::ms());
}
