use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use slot_store::Platform;

pub(crate) const FOLDER: &str = "gamebit-themes";
pub(crate) const MAX_FRAME: usize = 4 * 1024 * 1024;

pub(crate) fn supports(p: Platform) -> bool {
    p.hardware() == p && p != Platform::Port
}

pub(crate) fn platform(tag: &str) -> Option<Platform> {
    Platform::ALL
        .into_iter()
        .find(|&p| supports(p) && p.dir_name() == tag)
}

pub(crate) fn directory(root: &Path) -> PathBuf {
    root.join("Config").join(FOLDER)
}

pub(crate) fn frame_path(root: &Path, p: Platform) -> PathBuf {
    directory(root).join(format!("{}.png", p.dir_name()))
}

pub(crate) fn directory_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::other("expected a directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn bytes(path: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::Error::other("not a supported file"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other("file too large"));
    }
    Ok(Some(bytes))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FrameError {
    Format,
    Dimensions,
    Size,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<crate::overlay::Rgba, FrameError> {
    if bytes.len() > MAX_FRAME {
        return Err(FrameError::Size);
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return Err(FrameError::Format);
    }
    let mut fields = bytes.get(16..24).ok_or(FrameError::Format)?.chunks_exact(4);
    let mut next = || u32::from_be_bytes(fields.next().unwrap().try_into().unwrap());
    let (w, h) = (next(), next());
    if !(64..=1920).contains(&w) || !(64..=1080).contains(&h) {
        return Err(FrameError::Dimensions);
    }
    let (rgba, w, h) = slot_ui::decode_png_bytes(bytes).ok_or(FrameError::Format)?;
    Ok((w, h, rgba))
}

pub(crate) fn installed(root: &Path, p: Platform) -> Option<PathBuf> {
    if !supports(p)
        || !directory_exists(&root.join("Config")).ok()?
        || !directory_exists(&directory(root)).ok()?
    {
        return None;
    }
    let path = frame_path(root, p);
    fs::symlink_metadata(&path).ok()?.is_file().then_some(path)
}

pub(crate) fn read_frame(path: &Path) -> Option<crate::overlay::Rgba> {
    decode(&bytes(path, MAX_FRAME).ok()??).ok()
}
