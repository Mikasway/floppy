use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const RUN_VAR: &str = "SLOT_RUN";
const MARK: &str = "slot-loading";
/// More than any file name.
const MARK_MAX: u64 = 1024;

/// Writes a note in /run, always in a new file: written through a link a game left there, it would
/// wipe what the link names, and a pipe would hold slot until a reader came.
pub fn write_new(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let _ = std::fs::remove_file(path);
    std::fs::File::create_new(path)?.write_all(bytes.as_ref())
}

#[derive(Clone, Debug)]
pub struct LoadingMark(PathBuf);

impl LoadingMark {
    pub fn in_dir(dir: &Path) -> Self {
        LoadingMark(dir.join(MARK))
    }

    pub fn from_env() -> Option<Self> {
        std::env::var_os(RUN_VAR).map(|dir| Self::in_dir(Path::new(&dir)))
    }

    pub fn set(&self, stem: &str) {
        if let Err(e) = write_new(&self.0, stem) {
            eprintln!("slot: loading mark: {}: {e}", self.0.display());
        }
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.0);
    }

    /// The game slot was loading when it went down. Only a plain file of a name's size is read: a
    /// pipe, a link, a folder or a huge file is no mark. It is left there, as reading never clears
    /// the mark: it holds nothing up at the next start, and `set` puts a new file in its place.
    pub fn left(&self) -> Option<String> {
        // `plain_file` follows links.
        if !std::fs::symlink_metadata(&self.0).ok()?.is_file() {
            return None;
        }
        String::from_utf8(slot_ui::plain_file::read(&self.0, MARK_MAX).ok()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark_in(dir: &tempfile::TempDir) -> (LoadingMark, PathBuf) {
        (LoadingMark::in_dir(dir.path()), dir.path().join(MARK))
    }

    #[test]
    fn the_mark_is_read_as_often_as_asked_until_cleared() {
        let run = tempfile::tempdir().unwrap();
        let (mark, _) = mark_in(&run);
        mark.set("Doom");
        mark.set("Pokémon Émeraude");
        for _ in 0..2 {
            assert_eq!(mark.left().as_deref(), Some("Pokémon Émeraude"));
        }
        mark.clear();
        assert_eq!(mark.left(), None);
    }

    #[test]
    fn a_mark_out_of_all_measure_is_not_read_and_the_next_one_takes_its_place() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        std::fs::write(&path, vec![b'a'; 1024]).unwrap();
        assert_eq!(mark.left().map(|stem| stem.len()), Some(1024));
        for bytes in [vec![b'a'; 1025], vec![0xff, 0xfe]] {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(mark.left(), None);
        }
        mark.set("Doom");
        assert_eq!(mark.left().as_deref(), Some("Doom"));
    }

    #[test]
    fn a_folder_in_place_of_the_mark_is_no_mark() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        std::fs::create_dir(&path).unwrap();
        mark.set("Doom");
        assert_eq!(mark.left(), None);
        assert!(path.is_dir());
    }

    // A hard link stands for any link, where Windows lets a user make no symbolic one.
    #[test]
    fn the_mark_is_always_a_new_file() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        let theirs = run.path().join("theirs");
        std::fs::write(&theirs, "kept").unwrap();
        std::fs::hard_link(&theirs, &path).unwrap();
        mark.set("Doom");
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
        assert_eq!(mark.left().as_deref(), Some("Doom"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_mark_is_neither_read_nor_written_through() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        let theirs = run.path().join("theirs");
        std::fs::write(&theirs, "kept").unwrap();
        std::os::unix::fs::symlink(&theirs, &path).unwrap();
        let left = mark.left();
        mark.set("Doom");
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
        assert_eq!(left, None);
        assert_eq!(mark.left().as_deref(), Some("Doom"));
    }

    #[cfg(unix)]
    fn pipe_at(path: &Path) {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    }

    #[cfg(unix)]
    fn within_5s<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(std::time::Duration::from_secs(5)).ok()
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_in_place_of_the_mark_does_not_hold_the_start_up() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        pipe_at(&path);
        assert_eq!(within_5s(move || mark.left()), Some(None));
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_in_place_of_the_mark_does_not_hold_the_launch_up() {
        let run = tempfile::tempdir().unwrap();
        let (mark, path) = mark_in(&run);
        pipe_at(&path);
        let setting = mark.clone();
        assert_eq!(within_5s(move || setting.set("Doom")), Some(()));
        assert_eq!(mark.left().as_deref(), Some("Doom"));
    }
}
