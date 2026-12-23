//! What the web page may not write: `Games/PORTS`, whose files `port.sh` runs as root. They come
//! by the card alone.

use std::path::Path;

use super::paths::Refused;

/// Refuses a change to `path`, as `resolve` gives it, in the ports' folder or to that folder.
pub(super) fn refuse_write(root: &Path, path: &Path) -> Result<(), Refused> {
    let root = root
        .canonicalize()
        .map_err(|_| Refused::new(500, "card unavailable"))?;
    let Ok(rel) = path.strip_prefix(&root) else {
        return Err(Refused::new(403, "forbidden"));
    };
    let mut names = rel.components().map(|c| c.as_os_str());
    let mut next_is = |want: &str| names.next().is_some_and(|n| n.eq_ignore_ascii_case(want));
    if next_is("Games") && next_is("PORTS") {
        return Err(Refused::new(403, "the ports can only be changed on the card itself"));
    }
    Ok(())
}
