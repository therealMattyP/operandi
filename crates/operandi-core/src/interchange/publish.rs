//! Write new sibling files next to a source without ever replacing one.
//! Every input read for the copy is pinned by its digest and checked again
//! just before publishing, and each output appears through a no-clobber
//! hard link once it is fully written. An interruption can leave an unused
//! new copy, never a damaged original. Used by the LightWave scene copy
//! and material exports.
use crate::Result;
pub(in crate::interchange) use operandi_files::digest::sha256_hex as digest;
use std::collections::BTreeMap;
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(in crate::interchange) struct Batch {
    inputs: BTreeMap<PathBuf, String>,
    outputs: Vec<(PathBuf, Vec<u8>)>,
}

/// 32 random hex digits for temporary and sibling names.
pub(in crate::interchange) fn unique() -> String {
    let random = RandomState::new();
    format!(
        "{:016x}{:016x}",
        random.hash_one(0_u8),
        random.hash_one(1_u8)
    )
}

fn parent(p: &Path) -> Result<&Path> {
    p.parent().ok_or_else(|| "Expected a file path".into())
}

/// `p` if it is an absolute, non-link path ending in `.ext`.
pub(in crate::interchange) fn path(p: &Path, ext: &str) -> Result<PathBuf> {
    if !p.is_absolute()
        || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
        || p.to_str().is_none_or(|s| s.chars().any(char::is_control))
        || p.is_symlink()
    {
        return Err(format!(
            "Choose an absolute .{ext} file path without symbolic links"
        ));
    }
    Ok(p.to_owned())
}

fn read(p: &Path) -> Result<Vec<u8>> {
    if !p.is_file() || p.is_symlink() {
        return Err(format!("Missing file {}", p.display()));
    }
    operandi_files::read_whole(p, crate::MAX_IMPORT_BYTES)
}

impl Batch {
    pub(in crate::interchange) fn read(&mut self, p: &Path) -> Result<Vec<u8>> {
        let data = read(p)?;
        self.watch(p, digest(&data))?;
        Ok(data)
    }

    /// A caller that already read a dependency can pin its contents for
    /// the last check immediately before publishing.
    pub(in crate::interchange) fn watch(&mut self, p: &Path, now: String) -> Result<()> {
        if self
            .inputs
            .insert(p.into(), now.clone())
            .is_some_and(|prev| prev != now)
        {
            return Err("Source changed while writing the copy".into());
        }
        Ok(())
    }

    pub(in crate::interchange) fn add(&mut self, p: PathBuf, data: Vec<u8>) -> Result<()> {
        if p.try_exists().map_err(|e| e.to_string())? || p.is_symlink() {
            return Err(format!("Choose a new file. {} exists", p.display()));
        }
        self.outputs.push((p, data));
        Ok(())
    }

    pub(in crate::interchange) fn publish(self) -> Result<()> {
        let mut temps = Temps::default();
        for (p, data) in &self.outputs {
            let tmp = parent(p)?.join(format!(".publish-{}", unique()));
            operandi_files::write_atomic(&tmp, data)?;
            temps.0.push(tmp);
        }
        for (p, expected) in self.inputs {
            if digest(&read(&p)?) != expected {
                return Err(format!("{} changed while writing the copy", p.display()));
            }
        }
        for ((p, _), tmp) in self.outputs.iter().zip(&temps.0) {
            fs::hard_link(tmp, p).map_err(|e| {
                format!(
                    "Cannot publish {}. {e}. Earlier copies may remain",
                    p.display()
                )
            })?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Temps(Vec<PathBuf>);
impl Drop for Temps {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}
