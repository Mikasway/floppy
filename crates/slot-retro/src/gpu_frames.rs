/// A picture a hardware core left in a texture the screen can draw as it is. `fence` is the GL
/// sync object the next context to touch the texture waits for: the core's drawing on the way to
/// the screen, the screen's own on the way back.
#[derive(Debug, PartialEq, Eq)]
pub struct GpuFrame {
    pub texture: u32,
    pub fence: usize,
    /// The set of same-sized textures it belongs to. One from an older set is never drawn into
    /// again.
    pub pool: u32,
}

/// Three textures go round between the core and the screen: one on screen, one waiting, one being
/// drawn. No GL call is made here, and a texture is only deleted once both sides have let go.
#[derive(Default)]
pub(crate) struct GpuFrames {
    pool: u32,
    waiting: Option<GpuFrame>,
    free: Vec<GpuFrame>,
    trash: Vec<GpuFrame>,
}

impl GpuFrames {
    pub(crate) const fn new() -> Self {
        Self {
            pool: 0,
            waiting: None,
            free: Vec::new(),
            trash: Vec::new(),
        }
    }

    /// Starts a new set: the game stopped, or its picture changed size.
    pub(crate) fn renew(&mut self) -> u32 {
        self.pool = self.pool.wrapping_add(1);
        self.trash.extend(self.waiting.take());
        self.trash.append(&mut self.free);
        self.pool
    }

    /// The screen's next picture. One it never took goes straight back to the core.
    pub(crate) fn publish(&mut self, frame: GpuFrame) {
        self.drop_waiting();
        match frame.pool == self.pool {
            true => self.waiting = Some(frame),
            false => self.trash.push(frame),
        }
    }

    pub(crate) fn drop_waiting(&mut self) {
        if let Some(missed) = self.waiting.take() {
            self.give_back(missed);
        }
    }

    pub(crate) fn take(&mut self) -> Option<GpuFrame> {
        self.waiting.take()
    }

    pub(crate) fn give_back(&mut self, frame: GpuFrame) {
        match frame.pool == self.pool {
            true => self.free.push(frame),
            false => self.trash.push(frame),
        }
    }

    pub(crate) fn reclaim(&mut self) -> Option<GpuFrame> {
        self.free.pop()
    }

    pub(crate) fn take_trash(&mut self) -> Vec<GpuFrame> {
        std::mem::take(&mut self.trash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(texture: u32, pool: u32) -> GpuFrame {
        GpuFrame {
            texture,
            fence: texture as usize * 10,
            pool,
        }
    }

    #[test]
    fn three_textures_always_leave_the_core_one_to_draw_into() {
        let mut frames = GpuFrames::new();
        let pool = frames.renew();
        let mut made = 0;
        let mut on_screen: Option<GpuFrame> = None;
        for step in 0..200 {
            let drawn = frames.reclaim().unwrap_or_else(|| {
                made += 1;
                frame(made, pool)
            });
            assert!(on_screen.as_ref().is_none_or(|f| f.texture != drawn.texture));
            frames.publish(drawn);
            // The screen misses some pictures and is faster than the core at others.
            if step % 3 != 0 {
                if let Some(new) = frames.take() {
                    if let Some(old) = on_screen.replace(new) {
                        frames.give_back(old);
                    }
                }
            }
        }
        assert_eq!(made, 3);
        assert!(frames.take_trash().is_empty());
    }

    #[test]
    fn a_texture_still_on_screen_is_only_thrown_away_once_the_screen_lets_go() {
        let mut frames = GpuFrames::new();
        let pool = frames.renew();
        frames.publish(frame(1, pool));
        let on_screen = frames.take().unwrap();
        frames.publish(frame(2, pool));
        let next = frames.renew();
        assert_eq!(frames.take_trash(), [frame(2, pool)]);
        assert!(frames.take().is_none(), "a stopped game's picture was offered");
        frames.give_back(on_screen);
        assert!(frames.reclaim().is_none(), "an old size went back to the core");
        assert_eq!(frames.take_trash(), [frame(1, pool)]);
        frames.publish(frame(3, pool));
        assert!(frames.take().is_none(), "a late picture of the old set was offered");
        frames.publish(frame(4, next));
        assert_eq!(frames.take(), Some(frame(4, next)));
    }
}
