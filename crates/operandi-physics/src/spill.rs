//! The spill file: where cached frames keep their points, cloth and
//! voxels, and checkpoints their snapshot, once the cache's memory
//! budget is full (cache.rs).
//!
//! One file per simulation, made the first time a frame has to leave
//! memory. It has no name in its folder (tempfile): the operating system
//! gives its room back when the simulation lets go of it, and also when
//! the app ends without getting there (a crash, or a quit that leaves the
//! scenes to the system). A frame simulated again gives its place back,
//! so a setup tried many times over doesn't grow the file each time.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) struct SpillFile {
    inner: Mutex<Inner>,
    /// A read failed: what was in the file is lost.
    failed: AtomicBool,
}

struct Inner {
    file: File,
    /// Where the next piece goes when no free one fits.
    end: u64,
    /// Pieces given back, by where they start: (start, length).
    free: BTreeMap<u64, u64>,
}

/// A piece of the spill file. Dropping it gives the place back.
pub(crate) struct Extent {
    file: Arc<SpillFile>,
    at: u64,
    len: u64,
}

/// The folders a spill file is tried in, best first. Linux often keeps
/// `/tmp` in memory, where a spilled frame would take the very room it
/// was moved out of: `/var/tmp` is on a disk.
fn folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "linux") {
        out.push(PathBuf::from("/var/tmp"));
    }
    out.push(std::env::temp_dir());
    out
}

impl SpillFile {
    /// A new, empty file.
    pub fn create() -> io::Result<Arc<SpillFile>> {
        let mut last = None;
        for folder in folders() {
            match tempfile::tempfile_in(&folder) {
                Ok(file) => return Ok(Self::over(file)),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| io::Error::other("no folder for a spill file")))
    }

    fn over(file: File) -> Arc<SpillFile> {
        Arc::new(SpillFile {
            inner: Mutex::new(Inner {
                file,
                end: 0,
                free: BTreeMap::new(),
            }),
            failed: AtomicBool::new(false),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes `bytes` into the first free piece that holds them, or at
    /// the end.
    pub fn write(self: &Arc<Self>, bytes: &[u8]) -> io::Result<Extent> {
        let len = bytes.len() as u64;
        let mut inner = self.inner();
        let fits = inner.free.iter().find(|&(_, &free)| free >= len);
        let at = match fits.map(|(&at, &free)| (at, free)) {
            Some((at, free)) => {
                inner.free.remove(&at);
                if free > len {
                    inner.free.insert(at + len, free - len);
                }
                at
            }
            None => inner.end,
        };
        let written = inner
            .file
            .seek(SeekFrom::Start(at))
            .and_then(|_| inner.file.write_all(bytes));
        if let Err(e) = written {
            // The place is free again; a full disk stays full.
            inner.give_back(at, len);
            return Err(e);
        }
        inner.end = inner.end.max(at + len);
        Ok(Extent {
            file: self.clone(),
            at,
            len,
        })
    }

    /// Whether a read failed since the file was made.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// How many bytes of the file are in use.
    pub fn used(&self) -> u64 {
        let inner = self.inner();
        inner.end - inner.free.values().sum::<u64>()
    }
}

impl Inner {
    /// Marks a piece free, joined with free neighbours; a free piece at
    /// the end shortens the file.
    fn give_back(&mut self, mut at: u64, mut len: u64) {
        if at >= self.end {
            return; // never written: a failed write at the end
        }
        if let Some(&after) = self.free.get(&(at + len)) {
            self.free.remove(&(at + len));
            len += after;
        }
        let before = self.free.range(..at).next_back().map(|(&a, &l)| (a, l));
        if let Some((start, length)) = before
            && start + length == at
        {
            self.free.remove(&start);
            at = start;
            len += length;
        }
        if at + len >= self.end {
            self.end = at;
            let _ = self.file.set_len(at);
        } else {
            self.free.insert(at, len);
        }
    }
}

impl Extent {
    /// How many bytes it holds.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// What was written there. A failure marks the whole file failed.
    pub fn read(&self) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; self.len as usize];
        let mut inner = self.file.inner();
        let read = inner
            .file
            .seek(SeekFrom::Start(self.at))
            .and_then(|_| inner.file.read_exact(&mut bytes));
        if let Err(e) = read {
            self.file.failed.store(true, Ordering::Relaxed);
            return Err(e);
        }
        Ok(bytes)
    }
}

impl Drop for Extent {
    fn drop(&mut self) {
        self.file.inner().give_back(self.at, self.len);
    }
}

impl std::fmt::Debug for SpillFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SpillFile({} bytes)", self.used())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_reads_back_and_gives_its_place_back() {
        let file = SpillFile::create().unwrap();
        let a = file.write(&[1; 100]).unwrap();
        let b = file.write(&[2; 50]).unwrap();
        let c = file.write(&[3; 100]).unwrap();
        assert_eq!(b.read().unwrap(), vec![2; 50]);
        assert_eq!(file.used(), 250);
        drop(a);
        assert_eq!(file.used(), 150);
        // A smaller piece takes the start of the free one; the rest
        // stays free and joins the next piece given back.
        let d = file.write(&[4; 60]).unwrap();
        assert_eq!((d.at, d.len), (0, 60));
        drop(b);
        assert_eq!(file.inner().free.get(&60), Some(&90));
        assert_eq!(c.read().unwrap(), vec![3; 100]);
        assert_eq!(d.read().unwrap(), vec![4; 60]);
        // The last piece given back shortens the file to what is used.
        drop(c);
        assert_eq!(file.inner().end, 60);
        assert_eq!(file.inner().file.metadata().unwrap().len(), 60);
    }

    #[test]
    fn a_piece_keeps_the_file_its_simulation_let_go_of() {
        let file = SpillFile::create().unwrap();
        let piece = file.write(&[7; 10]).unwrap();
        drop(file);
        assert_eq!(piece.read().unwrap(), vec![7; 10]);
    }

    #[test]
    fn the_file_is_made_in_the_first_folder_that_takes_it() {
        let all = folders();
        assert_eq!(all.last(), Some(&std::env::temp_dir()));
        assert_eq!(all.len(), if cfg!(target_os = "linux") { 2 } else { 1 });
    }
}
