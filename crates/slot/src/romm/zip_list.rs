//! Opens a zip once the list of its files is known to be short. The library takes the memory the
//! list announces before anything can be checked, and when a list does not read it looks for an
//! older one further up the file.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

use zip::ZipArchive;

const MAX_ENTRIES: u16 = 4096;
/// No list of that many files is longer: 512 bytes hold a name and what goes with it.
const MAX_LIST: u64 = MAX_ENTRIES as u64 * 512;

const END: &[u8] = b"PK\x05\x06";
const END_LEN: usize = 22;
const MAX_COMMENT: usize = u16::MAX as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unreadable,
    TooMany,
}

impl From<io::Error> for Refused {
    fn from(_: io::Error) -> Refused {
        Refused::Unreadable
    }
}

pub fn open(zip: &Path) -> Result<ZipArchive<Source<File>>, Refused> {
    open_in(File::open(zip)?)
}

/// [`open`], of a zip that may not be in a file.
pub fn open_in<R: Read + Seek>(mut file: R) -> Result<ZipArchive<Source<R>>, Refused> {
    let list = list_start(&mut file)?;
    let hidden = Rc::new(Cell::new(true));
    let archive = ZipArchive::new(Source {
        file: BufReader::new(file),
        at: 0,
        list,
        hidden: hidden.clone(),
    })
    .map_err(|_| Refused::Unreadable)?;
    hidden.set(false);
    Ok(archive)
}

/// Where the list of files starts, as told by the end record, when it is one the library may read.
fn list_start(file: &mut (impl Read + Seek)) -> Result<u64, Refused> {
    let len = file.seek(SeekFrom::End(0))?;
    let tail_at = len.saturating_sub((END_LEN + MAX_COMMENT) as u64);
    let tail = read_from(file, tail_at)?;
    // The last one is the one the library takes.
    let end = tail
        .windows(END.len())
        .rposition(|w| w == END)
        .ok_or(Refused::Unreadable)?;
    let end_at = tail_at + end as u64;
    let end = tail
        .get(end..)
        .filter(|end| end.len() >= END_LEN)
        .ok_or(Refused::Unreadable)?;
    let short = |at: usize| u16::from_le_bytes([end[at], end[at + 1]]);
    let entries = short(10);
    let list = u64::from(u32::from_le_bytes([end[16], end[17], end[18], end[19]]));
    // The count is there twice: the library reads the first.
    if short(8) != entries || END_LEN + usize::from(short(20)) > end.len() {
        return Err(Refused::Unreadable);
    }
    if entries > MAX_ENTRIES {
        return Err(Refused::TooMany);
    }
    let size = end_at.checked_sub(list).ok_or(Refused::Unreadable)?;
    if size > MAX_LIST {
        return Err(Refused::TooMany);
    }
    let listed = &read_from(file, list)?[..size as usize];
    if listed.windows(END.len()).any(|w| w == END) {
        return Err(Refused::Unreadable);
    }
    Ok(list)
}

fn read_from(file: &mut (impl Read + Seek), at: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(at))?;
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The file, with zeros before its list as long as `hidden`: no older end record is found there.
pub struct Source<R> {
    file: BufReader<R>,
    at: u64,
    list: u64,
    hidden: Rc<Cell<bool>>,
}

impl<R: Read + Seek> Read for Source<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let before = self.list.saturating_sub(self.at);
        let read = if self.hidden.get() && before > 0 {
            let n = buf.len().min(before.try_into().unwrap_or(usize::MAX));
            buf[..n].fill(0);
            self.file.seek_relative(n as i64)?;
            n
        } else {
            self.file.read(buf)?
        };
        self.at += read as u64;
        Ok(read)
    }
}

impl<R: Read + Seek> Seek for Source<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(names: &[&str]) -> Vec<u8> {
        let mut out = io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"rom").unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    fn opened(bytes: &[u8]) -> Result<Vec<String>, Refused> {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        let mut zip = open(file.path())?;
        // The list the library reads is the one that was checked.
        let checked = list_start(file.as_file_mut()).unwrap();
        assert_eq!(zip.central_directory_start(), checked);
        Ok((0..zip.len())
            .map(|n| {
                let mut entry = zip.by_index(n).unwrap();
                let mut rom = Vec::new();
                entry.read_to_end(&mut rom).unwrap();
                assert_eq!(rom, b"rom");
                entry.name().to_string()
            })
            .collect())
    }

    /// `zip` with `value` written over its end record, `at` bytes in.
    fn ending(mut zip: Vec<u8>, at: usize, value: &[u8]) -> Vec<u8> {
        let end = zip.len() - END_LEN + at;
        zip[end..end + value.len()].copy_from_slice(value);
        zip
    }

    #[test]
    fn a_plain_zip_opens() {
        assert_eq!(
            opened(&zip_of(&["a.gba", "b.txt"])).unwrap(),
            ["a.gba", "b.txt"]
        );
    }

    #[test]
    fn a_count_past_the_limit_is_refused_unread() {
        let said = [0xff; 4];
        let zip = ending(zip_of(&["a.gba"]), 8, &said);
        assert_eq!(opened(&zip), Err(Refused::TooMany));
    }

    #[test]
    fn two_counts_that_differ_are_refused() {
        let zip = ending(zip_of(&["a.gba"]), 8, &[2, 0]);
        assert_eq!(opened(&zip), Err(Refused::Unreadable));
    }

    #[test]
    fn a_list_longer_than_its_count_allows_is_refused() {
        let mut zip = zip_of(&["a.gba"]);
        let end = zip.split_off(zip.len() - END_LEN);
        zip.resize(zip.len() + MAX_LIST as usize, 0);
        zip.extend(end);
        assert_eq!(opened(&zip), Err(Refused::TooMany));
    }

    #[test]
    fn an_older_list_is_not_used_when_the_last_one_does_not_read() {
        let mut zip = zip_of(&["old.gba"]);
        let at = zip.len() as u32;
        let mut end = zip_of(&[]);
        end[8..12].copy_from_slice(&[1, 0, 1, 0]);
        end[16..20].copy_from_slice(&at.to_le_bytes());
        zip.extend([0; 46]);
        zip.extend(end);
        assert_eq!(opened(&zip), Err(Refused::Unreadable));
    }

    #[test]
    fn bytes_after_the_end_change_nothing() {
        let zip = zip_of(&["a.gba"]);
        for more in [&b"\n"[..], &[0; 512], b"PK\x05", &[0; MAX_COMMENT]] {
            assert_eq!(opened(&[&zip, more].concat()).unwrap(), ["a.gba"]);
        }
    }

    #[test]
    fn an_older_list_is_not_used_when_the_last_end_does_not_fit() {
        let zip = zip_of(&["old.gba"]);
        // Cut short, then with a comment longer than what is left.
        for more in [END.to_vec(), ending(zip_of(&[]), 20, &[1, 0])] {
            assert_eq!(
                opened(&[&zip[..], &more].concat()),
                Err(Refused::Unreadable)
            );
        }
    }

    #[test]
    fn what_is_not_a_zip_is_unreadable() {
        for bytes in [&b""[..], b"rom", END, &[0; 100]] {
            assert_eq!(opened(bytes), Err(Refused::Unreadable));
        }
    }
}
