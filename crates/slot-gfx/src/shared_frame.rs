//! The screen's half of the textures a hardware core hands over. Every call needs the
//! compositor's context current.

/// Has the GPU finish the core's drawing before the screen's next one, then forgets the fence.
/// False when this context has no fences.
pub fn wait_shared(fence: usize) -> bool {
    if !gl::WaitSync::is_loaded() || !gl::DeleteSync::is_loaded() {
        return false;
    }
    let fence = fence as gl::types::GLsync;
    if !fence.is_null() {
        unsafe {
            gl::WaitSync(fence, 0, gl::TIMEOUT_IGNORED);
            gl::DeleteSync(fence);
        }
    }
    true
}

/// A fence after everything the screen has drawn so far, for the core to wait for.
pub fn fence_shared() -> usize {
    if !gl::FenceSync::is_loaded() {
        return 0;
    }
    unsafe {
        let fence = gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
        gl::Flush();
        fence as usize
    }
}

pub fn delete_shared(texture: u32, fence: usize) {
    let fence = fence as gl::types::GLsync;
    unsafe {
        if !fence.is_null() && gl::DeleteSync::is_loaded() {
            gl::DeleteSync(fence);
        }
        gl::DeleteTextures(1, &texture);
    }
}
