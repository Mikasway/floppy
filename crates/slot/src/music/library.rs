//! The tapes as the shelf knows them, read on threads of their own: the folder first, then how
//! long the tracks of the opened tape are.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

use slot_store::music::{scan_music, Album, Limits, Music};

use super::stream::length_ms;

/// The folder being read and the tracks found so far.
pub type Progress = (String, usize);

/// How long a track is. `Some(None)`: its file does not say.
pub type Length = Option<Option<u64>>;

/// What the thread brings back, and how far it is.
type Scan = (Receiver<Option<Music>>, Arc<Mutex<Progress>>);

#[derive(Default)]
pub struct Library {
    root: Option<PathBuf>,
    pub albums: Vec<Arc<Album>>,
    read: bool,
    scan: Option<Scan>,
    lengths: Option<Lengths>,
}

struct Lengths {
    dir: PathBuf,
    of: Vec<Length>,
    from: Option<Receiver<(usize, Option<u64>)>>,
}

impl Library {
    pub fn new(root: Option<&Path>) -> Library {
        Library { root: root.map(Path::to_path_buf), ..Library::default() }
    }

    /// The folder may have changed: it is read again the next time it is wanted.
    pub fn stale(&mut self) {
        self.read = false;
        self.lengths = None;
    }

    /// Reads the folder, unless that is done.
    pub fn want(&mut self) {
        if self.read || self.scan.is_some() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        self.read = true;
        let (tx, done) = channel();
        let progress = Arc::new(Mutex::new(Progress::default()));
        let told = Arc::downgrade(&progress);
        let spawned = std::thread::Builder::new().name("slot-music-scan".into()).spawn(move || {
            let music = scan_music(&root, Limits::default(), &mut |folder, found| {
                let Some(told) = told.upgrade() else {
                    return false;
                };
                let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
                if !folder.is_empty() {
                    told.0 = folder.to_string();
                }
                told.1 = found;
                true
            });
            let _ = tx.send(music.map_err(|e| eprintln!("slot: music: {e}")).ok());
        });
        match spawned {
            Ok(_) => self.scan = Some((done, progress)),
            Err(e) => eprintln!("slot: music: {e}"),
        }
    }

    pub fn scanning(&self) -> Option<Progress> {
        let (_, progress) = self.scan.as_ref()?;
        Some(progress.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    /// Takes in what the threads have read. The folder just read whole: whether some was left out.
    pub fn poll(&mut self) -> Option<bool> {
        if let Some(lengths) = &mut self.lengths {
            lengths.poll();
        }
        let music = match self.scan.as_ref()?.0.try_recv() {
            Ok(music) => music.unwrap_or_default(),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Music::default(),
        };
        self.scan = None;
        self.albums = music.albums.into_iter().map(Arc::new).collect();
        Some(music.cut)
    }

    /// Reads how long the tracks of `album` are, unless they are known.
    pub fn want_lengths(&mut self, album: &Album) {
        if self.lengths.as_ref().is_some_and(|l| l.dir == album.dir) {
            return;
        }
        let paths: Vec<PathBuf> = album.tracks.iter().map(|t| t.path.clone()).collect();
        let (tx, rx) = channel();
        let of = vec![None; paths.len()];
        let spawned = std::thread::Builder::new().name("slot-music-length".into()).spawn(move || {
            for (i, path) in paths.iter().enumerate() {
                if tx.send((i, length_ms(path))).is_err() {
                    return;
                }
            }
        });
        self.lengths = Some(Lengths { dir: album.dir.clone(), of, from: spawned.ok().map(|_| rx) });
    }

    pub fn length(&self, album: &Album, track: usize) -> Length {
        let lengths = self.lengths.as_ref().filter(|l| l.dir == album.dir)?;
        lengths.of.get(track).copied().flatten()
    }

    /// The whole tape's, once every track's is known.
    pub fn total(&self, album: &Album) -> Option<u64> {
        (0..album.tracks.len()).map(|i| self.length(album, i).flatten()).sum()
    }
}

impl Lengths {
    fn poll(&mut self) {
        while let Some(got) = self.from.as_ref().map(Receiver::try_recv) {
            match got {
                Ok((i, ms)) => self.of[i] = Some(ms),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.from = None,
            }
        }
    }
}
