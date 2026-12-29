//! Volumes handed over by Python (`operandi.write_vdb`, docs/KITS.md):
//! the grids a kit computed, checked once and then written as a `.vdb`
//! file with [`crate::vdb_write`], so no kit has to ship a VDB writer of
//! its own. The VDB Volume item that points at the file shows it like any
//! other.
use crate::vdb_write::{DenseGrid, DenseVec3Grid, VdbGrid, write_vdb_grids};
use glam::DVec3;
use std::path::Path;

/// Most voxels one volume may have: the smoke solver's cap
/// (`physics_smoke::MAX_VOXELS`), 256³.
pub const MAX_VOXELS: u64 = crate::physics_smoke::MAX_VOXELS;

/// One grid's values, x fastest, then y, then z.
#[derive(Clone, Debug, PartialEq)]
pub enum GridValues {
    Float(Vec<f32>),
    Vec3(Vec<[f32; 3]>),
}

impl GridValues {
    fn len(&self) -> usize {
        match self {
            GridValues::Float(v) => v.len(),
            GridValues::Vec3(v) => v.len(),
        }
    }
}

/// A volume as a script hands it over.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeData {
    /// Voxels along x, y and z.
    pub dims: [u32; 3],
    /// Voxel (0, 0, 0)'s corner, in metres.
    pub origin: DVec3,
    pub voxel_size: f64,
    pub grids: Vec<(String, GridValues)>,
    /// Leaves with no voxel further than this from 0 are left out.
    pub cutoff: f32,
}

impl VolumeData {
    /// Voxels per grid.
    pub fn voxel_count(&self) -> u64 {
        self.dims.iter().map(|&d| u64::from(d)).product()
    }

    /// Refuses what [`write`](Self::write) can't write, before anything
    /// is written.
    pub fn check(&self) -> Result<(), String> {
        if self.dims.contains(&0) {
            return Err("dims must be at least 1 voxel along each axis".into());
        }
        let n = self.voxel_count();
        if n > MAX_VOXELS {
            return Err(format!(
                "{}x{}x{} is {n} voxels; a volume may have at most {MAX_VOXELS} (256³)",
                self.dims[0], self.dims[1], self.dims[2]
            ));
        }
        if !self.origin.is_finite() {
            return Err("origin must be three finite numbers".into());
        }
        if !(self.voxel_size.is_finite() && self.voxel_size > 0.0) {
            return Err(format!(
                "voxel_size must be a finite number above 0 (got {})",
                self.voxel_size
            ));
        }
        if !(self.cutoff.is_finite() && self.cutoff >= 0.0) {
            return Err(format!("cutoff must be 0 or more (got {})", self.cutoff));
        }
        if self.grids.is_empty() {
            return Err("grids is empty: give at least one grid".into());
        }
        let mut names = std::collections::HashSet::new();
        for (name, values) in &self.grids {
            if name.trim().is_empty() || name.len() > 256 {
                return Err("A grid needs a name of 1 to 256 characters".into());
            }
            if !names.insert(name.as_str()) {
                return Err(format!("Two grids are called {name}"));
            }
            if values.len() as u64 != n {
                let (kind, per) = match values {
                    GridValues::Float(_) => ("float", 1),
                    GridValues::Vec3(_) => ("vec3", 3),
                };
                return Err(format!(
                    "Grid {name} ({kind}) needs {} values for {}x{}x{} voxels, got {}",
                    n * per,
                    self.dims[0],
                    self.dims[1],
                    self.dims[2],
                    values.len() as u64 * per
                ));
            }
        }
        Ok(())
    }

    /// Writes the volume to `path` (made with its folders when missing):
    /// under a temporary name, then renamed, so a reader never sees half
    /// a file. Gives the bytes written.
    pub fn write(&self, path: &Path) -> Result<u64, String> {
        self.check()?;
        check_path(path)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Can't make the folder {}: {e}", parent.display()))?;
        }
        let grids: Vec<VdbGrid> = (self.grids.iter())
            .map(|(name, values)| match values {
                GridValues::Float(values) => VdbGrid::Float(DenseGrid {
                    name,
                    dims: self.dims,
                    values,
                    background: 0.0,
                }),
                GridValues::Vec3(values) => VdbGrid::Vec3(DenseVec3Grid {
                    name,
                    dims: self.dims,
                    values,
                    background: [0.0; 3],
                }),
            })
            .collect();
        write_vdb_grids(path, self.origin, self.voxel_size, &grids, self.cutoff)?;
        std::fs::metadata(path)
            .map(|m| m.len())
            .map_err(|e| format!("Can't read back {}: {e}", path.display()))
    }
}

impl VolumeData {
    /// Hands the voxels to whoever reads `path` (the viewport) from
    /// memory, until `owner` forgets the path or is turned off
    /// (volume_memory.rs). Only float grids are served: the viewport's
    /// reader skips vec3 grids in files too.
    pub fn serve(self, owner: &str, path: std::path::PathBuf) -> Result<(), String> {
        self.check()?;
        check_path(&path)?;
        let grids = (self.grids.into_iter())
            .filter_map(|(name, values)| match values {
                GridValues::Float(v) => Some((name, v)),
                GridValues::Vec3(_) => None,
            })
            .collect();
        let dense = crate::volume_memory::DenseVolume {
            dims: self.dims,
            origin: self.origin,
            voxel_size: self.voxel_size,
            grids,
            cutoff: self.cutoff,
        };
        crate::volume_memory::serve_dense(owner, path, dense);
        Ok(())
    }
}

/// A volume file's name ends in `.vdb`.
pub fn check_path(path: &Path) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("vdb")) {
        Ok(())
    } else {
        Err(format!("{} must end in .vdb", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn ball(n: u32) -> VolumeData {
        let c = (n as f32 - 1.0) / 2.0;
        let density = (0..n * n * n)
            .map(|i| {
                let (x, y, z) = (i % n, (i / n) % n, i / (n * n));
                let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2) + (z as f32 - c).powi(2))
                    .sqrt();
                (1.0 - d / c).max(0.0)
            })
            .collect();
        VolumeData {
            dims: [n; 3],
            origin: DVec3::new(-1.0, 0.0, 2.0),
            voxel_size: 0.1,
            grids: vec![("density".into(), GridValues::Float(density))],
            cutoff: 1e-3,
        }
    }

    #[test]
    fn what_cannot_be_written_is_refused_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.vdb");
        let mut bad = vec![];
        let mut v = ball(8);
        v.dims = [8, 8, 9];
        bad.push(v);
        let mut v = ball(8);
        v.origin.x = f64::NAN;
        bad.push(v);
        let mut v = ball(8);
        v.voxel_size = 0.0;
        bad.push(v);
        let mut v = ball(8);
        v.dims = [257, 256, 256];
        bad.push(v);
        let mut v = ball(8);
        v.grids
            .push(("density".into(), GridValues::Float(vec![0.0; 512])));
        bad.push(v);
        let mut v = ball(8);
        v.grids.clear();
        bad.push(v);
        let mut v = ball(8);
        v.grids
            .push(("vel".into(), GridValues::Vec3(vec![[0.0; 3]; 511])));
        bad.push(v);
        for v in bad {
            assert!(v.write(&path).is_err(), "{:?}", v.dims);
            assert!(!path.exists());
        }
        assert!(ball(8).write(&dir.path().join("v.txt")).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_written_volume_reads_back_with_its_box_and_grids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/folder/v.vdb");
        let mut v = ball(16);
        v.grids.push((
            "vel".into(),
            GridValues::Vec3(vec![[1.0, 0.0, 0.0]; 16 * 16 * 16]),
        ));
        let bytes = v.write(&path).unwrap();
        assert_eq!(bytes, std::fs::metadata(&path).unwrap().len());
        let names = crate::volume_bricks::grid_names(&path).unwrap();
        assert!(
            names.contains_key("density") && names.contains_key("vel"),
            "{names:?}"
        );
        let [lo, hi] = crate::volume_bricks::file_bounds(&path, "density").unwrap();
        // The active voxels lie inside the 1.6 m box at the origin.
        assert!(lo.cmpge(DVec3::new(-1.0, 0.0, 2.0) - 1e-9).all(), "{lo}");
        assert!(hi.cmple(DVec3::new(0.6, 1.6, 3.6) + 1e-9).all(), "{hi}");
    }
}
