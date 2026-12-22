//! For the tests that time slot against the machine's own clock.

/// Some of slot paces itself on real time, as it does alone on the console: the emulator's worker
/// runs a frame when it is due, and a push to a full audio ring gives up after 50 ms. On a PC
/// busy building something else a thread is not given the processor when its time comes, and
/// what a test then measures is the machine, not slot. Windows lets a process ask to go ahead of
/// ordinary work, so the test process does, once; nothing a test waits for or checks is changed.
/// Linux needs a privilege for the same thing, so there the tests run as they always did.
pub fn ahead_of_other_work() {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn SetPriorityClass(process: *mut std::ffi::c_void, class: u32) -> i32;
        }
        const HIGH_PRIORITY_CLASS: u32 = 0x80;
        static ASKED: std::sync::Once = std::sync::Once::new();
        // SAFETY: neither call takes a pointer of ours: the handle is the pseudo handle the
        // system gives for the calling process. A refusal leaves the priority as it was.
        ASKED.call_once(|| unsafe {
            SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        });
    }
}
