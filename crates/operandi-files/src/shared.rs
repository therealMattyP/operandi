//! A file another program keeps writing in place while Operandi reads it:
//! a renderer's frame shared through memory (`shared` on a kit view,
//! docs/KITS.md). The file is mapped; nothing is ever read through a
//! reference into the mapping, only copied out of it a few bytes at a
//! time, since the other program changes it under us.
use std::fs::File;
use std::path::Path;

/// The mapped file. Its length is fixed for as long as it is open: the
/// writer never shortens it in place (it renames a new, longer file over
/// it), so every offset below `len` stays readable.
pub struct SharedFile {
    map: memmap2::Mmap,
}

impl SharedFile {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // SAFETY: the mapping is read-only, and its bytes are only ever
        // copied out (`copy`, `read4`), never seen through a reference
        // that outlives the copy, so the writer changing them meanwhile
        // is a torn read at worst. A writer cutting the file short would end
        // this program on the next read; the shared-frame format forbids
        // that (the writer replaces the file by renaming a new one over
        // it, which leaves this mapping's file as it was).
        let map =
            unsafe { memmap2::Mmap::map(&file) }.map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { map })
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The bytes at `offset` into `out`, as they are at this moment; false
    /// (and nothing copied) when they reach past the end.
    pub fn copy(&self, offset: usize, out: &mut [u8]) -> bool {
        let Some(end) = offset.checked_add(out.len()) else {
            return false;
        };
        if end > self.map.len() {
            return false;
        }
        // SAFETY: `offset..end` lies inside the mapping (checked above)
        // and `out` is our own buffer, so the two never overlap. The
        // writer may change those bytes during the copy; the copy then
        // holds some old and some new bytes, which the shared-frame
        // format detects (`still_whole`) and which is harmless for bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                self.map.as_ptr().add(offset),
                out.as_mut_ptr(),
                out.len(),
            );
        }
        true
    }

    /// Four bytes at `offset` (one RGBA pixel), or `None` past the end.
    pub fn read4(&self, offset: usize) -> Option<[u8; 4]> {
        if offset.checked_add(4)? > self.map.len() {
            return None;
        }
        // SAFETY: inside the mapping (checked above); read unaligned, as
        // one volatile load, since the writer may change it any time.
        let v = unsafe { std::ptr::read_volatile(self.map.as_ptr().add(offset).cast::<[u8; 4]>()) };
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_another_writer_puts_in_place() {
        let dir = std::env::temp_dir().join(format!("operandi-shared-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("frame.shm");
        std::fs::write(&path, [0u8; 16]).unwrap();
        let shared = SharedFile::open(&path).unwrap();
        assert_eq!(shared.len(), 16);
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            f.seek(SeekFrom::Start(4)).unwrap();
            f.write_all(&[1, 2, 3, 4]).unwrap();
            f.sync_all().unwrap();
        }
        assert_eq!(shared.read4(4), Some([1, 2, 3, 4]));
        let mut out = [9u8; 3];
        assert!(shared.copy(5, &mut out));
        assert_eq!(out, [2, 3, 4]);
        assert!(!shared.copy(14, &mut out), "past the end");
        assert_eq!(shared.read4(13), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
