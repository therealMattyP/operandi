//! The pictures' files and `Scene::images` entries.
use super::{BakeOptions, Unbaked};
use crate::Scene;
use crate::backdrop::{ImageColorspace, SceneImage};
use crate::bake::{Baked, MAX_SIZE, MIN_SIZE, write_png16};
use std::path::{Path, PathBuf};

/// Part of every name: raise it when a bake's result changes, so pictures
/// an older build left on disk aren't taken for this one's.
const BAKE_VERSION: u64 = 1;
/// Ids from here up to twice it are baked pictures'. Scenes count their ids
/// up from 1 and never get near, and below 2^53 an id is exact in JSON.
const FIRST_ID: u64 = 1 << 52;

/// A 128-bit hash of what is in a picture, the same on every machine and in
/// every build (Rust's own hashers don't promise that). Two halves with
/// their own multipliers, stirred after each word (the finalising steps of
/// MurmurHash3, public domain).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Digest(u64, u64);

impl Digest {
    /// A hash of pictures of one `kind`.
    pub fn new(kind: &str) -> Self {
        let mut d = Self(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
        d.word(BAKE_VERSION);
        d.text(kind);
        d
    }
    pub fn word(&mut self, w: u64) {
        let stir = |h: u64, k: u64| {
            let h = (h ^ w).wrapping_mul(k);
            h ^ (h >> 33)
        };
        self.0 = stir(self.0, 0xFF51_AFD7_ED55_8CCD);
        self.1 = stir(self.1.rotate_left(29), 0xC4CE_B9FE_1A85_EC53);
    }
    pub fn text(&mut self, s: &str) {
        self.word(s.len() as u64);
        s.bytes().for_each(|b| self.word(u64::from(b)));
    }
    pub fn number(&mut self, v: f64) {
        self.word(v.to_bits());
    }
    pub fn numbers(&mut self, v: &[f32]) {
        for pair in v.chunks(2) {
            let bits = |k: usize| pair.get(k).map_or(0, |v| u64::from(v.to_bits()));
            self.word(bits(0) | bits(1) << 32);
        }
    }
    pub fn digest(&mut self, d: Digest) {
        self.word(d.0);
        self.word(d.1);
    }
    fn name(self) -> String {
        format!("{:016x}{:016x}", self.0, self.1)
    }
}

/// The pictures of one surface.
pub(super) struct Store<'a> {
    scene: &'a Scene,
    folder: PathBuf,
    pub size: u32,
    pub rays: u32,
    cached_only: bool,
    pub images: Vec<SceneImage>,
    pub waiting: usize,
}

impl<'a> Store<'a> {
    pub fn new(scene: &'a Scene, options: &BakeOptions) -> Self {
        // Whole paths: what reads the document may run somewhere else.
        let folder = std::path::absolute(&options.folder).unwrap_or(options.folder.clone());
        Self {
            scene,
            folder,
            size: options.size.clamp(MIN_SIZE, MAX_SIZE),
            rays: options.rays.clamp(1, super::MAX_RAYS),
            cached_only: options.cached_only,
            images: Vec::new(),
            waiting: 0,
        }
    }

    fn path(&self, kind: &str, d: Digest) -> PathBuf {
        self.folder.join(format!("{kind}-{}.png", d.name()))
    }

    /// The picture `d` hashes, when it is on disk already.
    pub fn found(&mut self, kind: &str, d: Digest, size: u32) -> Option<u64> {
        let path = self.path(kind, d);
        // Written whole or not at all, so a file that is there is good.
        path.is_file().then(|| self.image(kind, d, &path, size))
    }

    /// Bakes the picture `d` hashes with `make` (values 0..1, top row
    /// first) and writes it; `None` when only pictures on disk may be used.
    pub fn made(
        &mut self,
        kind: &str,
        d: Digest,
        size: u32,
        make: impl FnOnce() -> Vec<f32>,
    ) -> Result<Option<u64>, Unbaked> {
        if self.cached_only {
            self.waiting += 1;
            return Ok(None);
        }
        let path = self.path(kind, d);
        let picture = Baked {
            width: size,
            height: size,
            pixels: make(),
            covered: 0,
        };
        std::fs::create_dir_all(&self.folder)
            .map_err(|e| e.to_string())
            .and_then(|()| write_png16(&path, &picture))
            .map_err(|e| format!("a baked picture couldn't be saved: {e}"))?;
        Ok(Some(self.image(kind, d, &path, size)))
    }

    /// The `Scene::images` entry of the picture at `path`: its id.
    fn image(&mut self, kind: &str, d: Digest, path: &Path, size: u32) -> u64 {
        let path = path.to_string_lossy().into_owned();
        let known = |i: &&SceneImage| i.path == path;
        let there = self.images.iter().find(known);
        if let Some(i) = there {
            return i.id;
        }
        // From the hash, so other surfaces' pictures don't take the same
        // one; on from there in the unlikely case that something has.
        let mut id = FIRST_ID | (d.0 & (FIRST_ID - 1));
        let taken = |id: u64| {
            let all = self.scene.images.iter().chain(&self.images);
            all.into_iter().any(|i| i.id == id && i.path != path)
        };
        while taken(id) {
            id = FIRST_ID | ((id + 1) & (FIRST_ID - 1));
        }
        self.images.push(SceneImage {
            id,
            name: kind.into(),
            path,
            width: size,
            height: size,
            colorspace: ImageColorspace::Raw,
            sequence: None,
        });
        id
    }
}

/// Removes the oldest baked pictures of `folder` until the rest take at most
/// `most_bytes`. Files that don't have a baked picture's name are left.
pub fn tidy(folder: &Path, most_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut pictures: Vec<_> = entries
        .flatten()
        .filter(|e| is_ours(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    pictures.sort_by_key(|p| std::cmp::Reverse(p.0));
    let mut kept = 0;
    for (_, bytes, path) in pictures {
        kept += bytes;
        if kept > most_bytes {
            // One that can't go now goes another time.
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Whether `name` is one [`Store::path`] gives: `<kind>-<32 hex digits>.png`.
fn is_ours(name: &str) -> bool {
    name.strip_suffix(".png")
        .and_then(|n| n.rsplit_once('-'))
        .is_some_and(|(_, hash)| hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}
