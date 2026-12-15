//! Overwriting a password's bytes before its memory is given back. Best effort: the copies
//! this crate holds are wiped once a login is answered, but the HTTP stack's own buffers and a
//! password written by hand in the config (kept by the worker until it stops) are not reached.

pub(crate) fn wipe(secret: &mut String) {
    let mut bytes = std::mem::take(secret).into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// Every value of a request's fields: they are clones, the password's among them.
pub(crate) fn wipe_fields(fields: &mut [(&str, String)]) {
    for (_, value) in fields {
        wipe(value);
    }
}
