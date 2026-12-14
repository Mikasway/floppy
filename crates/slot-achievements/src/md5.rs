//! MD5 through rcheevos' own `rhash/md5.c`, already built with the evaluator: the hash that
//! identifies a ROM, names an account's folder and signs an award. The `md5` crate is not
//! available offline here, and this is the implementation RetroAchievements itself uses.
use std::ffi::c_int;
use std::fmt;

#[repr(C)]
struct State {
    count: [u32; 2],
    abcd: [u32; 4],
    buf: [u8; 64],
}

unsafe extern "C" {
    fn md5_init(state: *mut State);
    fn md5_append(state: *mut State, data: *const u8, len: c_int);
    fn md5_finish(state: *mut State, digest: *mut u8);
}

/// A finished hash, printed with `{:x}` as 32 lowercase hex digits.
pub(crate) struct Digest([u8; 16]);

impl fmt::LowerHex for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

pub(crate) struct Context(State);

impl Context {
    pub fn new() -> Self {
        let mut state = State {
            count: [0; 2],
            abcd: [0; 4],
            buf: [0; 64],
        };
        // SAFETY: `state` is a valid md5_state_t.
        unsafe { md5_init(&mut state) };
        Self(state)
    }

    pub fn consume(&mut self, data: impl AsRef<[u8]>) {
        for chunk in data.as_ref().chunks(1 << 30) {
            // SAFETY: `chunk` is at most 1 GiB, which fits a C int.
            unsafe { md5_append(&mut self.0, chunk.as_ptr(), chunk.len() as c_int) };
        }
    }

    pub fn compute(mut self) -> Digest {
        let mut digest = [0u8; 16];
        // SAFETY: md5_finish writes exactly 16 bytes.
        unsafe { md5_finish(&mut self.0, digest.as_mut_ptr()) };
        Digest(digest)
    }
}

pub(crate) fn compute(data: impl AsRef<[u8]>) -> Digest {
    let mut context = Context::new();
    context.consume(data);
    context.compute()
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_the_rfc_1321_vectors() {
        assert_eq!(
            format!("{:x}", super::compute("")),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
        assert_eq!(
            format!("{:x}", super::compute("abc")),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        let mut split = super::Context::new();
        split.consume("message ");
        split.consume(b"digest");
        assert_eq!(
            format!("{:x}", split.compute()),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }
}
