//! A game's booklet: a folder of the game's name in `Guides`, its pages as pictures, read in the
//! order of their names. The page left is kept in a file of its own, apart from the guides'.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use crate::config::CONFIG_DIR;
use crate::guides::GUIDES_DIR;
use crate::platform::Platform;
use crate::scan::listing;

pub const BOOKLET_SPOTS_FILE: &str = "booklets.txt";
/// The pages past it are left out: no booklet has as many, a folder of photos may.
pub const BOOKLET_PAGES_MAX: usize = 500;

const PICTURES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// The game's folder, none when it holds no page. A link is not followed: a booklet is what is in
/// the folder, not what it points to.
pub fn find_booklet(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(GUIDES_DIR).join(platform.dir_name());
    let dir = dir.join(listing(&dir).get(&stem.to_lowercase())?);
    let folder = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    (folder && pages(&dir).next().is_some()).then_some(dir)
}

/// The pages of `dir`, 2 before 10.
pub fn booklet_pages(dir: &Path) -> Vec<PathBuf> {
    let mut names: Vec<String> = pages(dir).collect();
    names.sort_by(|a, b| in_order(a, b));
    names.truncate(BOOKLET_PAGES_MAX);
    names.iter().map(|name| dir.join(name)).collect()
}

fn pages(dir: &Path) -> impl Iterator<Item = String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten();
    entries.filter_map(|entry| {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        let ext = Path::new(&name).extension()?.to_str()?.to_lowercase();
        // The type of the entry itself: a link is neither a file nor a folder.
        let page = PICTURES.contains(&&*ext)
            && !name.starts_with('.')
            && entry.file_type().is_ok_and(|t| t.is_file());
        page.then_some(name)
    })
}

/// Letters whatever their case, and a run of digits as the number it writes.
fn in_order(a: &str, b: &str) -> Ordering {
    let (low, other) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (&low[..], &other[..]);
    while !x.is_empty() && !y.is_empty() {
        let ((run, digits), (run2, digits2)) = (first_run(x), first_run(y));
        let order = match digits && digits2 {
            true => {
                let [n, n2] = [run, run2].map(|r| r.trim_start_matches('0'));
                n.len().cmp(&n2.len()).then_with(|| n.cmp(n2))
            }
            false => run.cmp(run2),
        };
        if order != Ordering::Equal {
            return order;
        }
        (x, y) = (&x[run.len()..], &y[run2.len()..]);
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

fn first_run(s: &str) -> (&str, bool) {
    let digits = s.starts_with(|c: char| c.is_ascii_digit());
    let end = s.find(|c: char| c.is_ascii_digit() != digits);
    (&s[..end.unwrap_or(s.len())], digits)
}

fn spot_key(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_str()?;
    let platform = dir.parent()?.file_name()?.to_str()?;
    Some(format!("{platform}/{name}"))
}

fn spots_file() -> String {
    format!("{CONFIG_DIR}/{BOOKLET_SPOTS_FILE}")
}

/// The page left in the booklet of `dir`, from 0. The file counts from 1, as the screen does.
pub fn read_booklet_spot(root: &Path, dir: &Path) -> usize {
    let kept = spot_key(dir).and_then(|key| crate::ini::value(root, &spots_file(), &key));
    kept.and_then(|n| n.parse::<usize>().ok()).map_or(0, |n| n.saturating_sub(1))
}

pub fn write_booklet_spot(root: &Path, dir: &Path, page: usize) -> std::io::Result<()> {
    let Some(key) = spot_key(dir) else {
        return Ok(());
    };
    crate::ini::write(root, &spots_file(), &key, &(page + 1).to_string())
}
