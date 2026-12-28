//! The hardware core's picture on screen: taken from the video channel, drawn as it is, and given
//! back once the next one is there. Runs on the compositor's thread, with its context current.

use slot_gfx::Compositor;
use slot_retro::GpuFrame;

#[derive(Default)]
pub struct GpuPicture {
    held: Option<GpuFrame>,
}

impl GpuPicture {
    /// Shows the newest picture, if there is one the screen has not had. `seen` is the video
    /// channel's, shared with the pictures that come through the CPU.
    pub fn show(&mut self, seen: &mut u64, compositor: &mut Compositor) {
        sweep();
        let Some((w, h, frame)) = slot_retro::gpu_take(seen) else {
            return;
        };
        if slot_gfx::wait_shared(frame.fence) && compositor.share_video(w, h, frame.texture) {
            self.release();
            self.held = Some(GpuFrame { fence: 0, ..frame });
        } else {
            slot_retro::gpu_give_back(GpuFrame { fence: 0, ..frame });
        }
    }

    /// Gives the texture back. The video pass must already be drawing something else, or nothing.
    pub fn release(&mut self) {
        if let Some(frame) = self.held.take() {
            slot_retro::gpu_give_back(GpuFrame {
                fence: slot_gfx::fence_shared(),
                ..frame
            });
        }
        sweep();
    }
}

fn sweep() {
    for frame in slot_retro::gpu_trash() {
        slot_gfx::delete_shared(frame.texture, frame.fence);
    }
}
