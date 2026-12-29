//! `operandi.write_vdb`, `serve_volume` and `forget_volume` (docs/KITS.md,
//! "Volumes"): a kit or script hands over grids it computed (numpy
//! arrays, `array('f')`, `bytes`) and core writes them as a `.vdb` file
//! (operandi_core::volume_write) and/or serves them to the viewport from
//! memory (volume_memory.rs). The buffers are copied while Python holds
//! the GIL; checking, compressing and writing run with it released, so a
//! kit's other threads keep going.
use operandi_core::kit_write_folders::{self, Refused};
use operandi_core::volume_write::{GridValues, VolumeData};
use pyo3::buffer::PyBuffer;
use pyo3::exceptions::{PyOSError, PyPermissionError, PyValueError};
use pyo3::prelude::*;

/// A buffer's values as `f32`: float32 buffers as they are, float64 ones
/// converted, and raw bytes (`bytes`, `bytearray`) read as little-endian
/// float32.
fn floats(py: Python<'_>, name: &str, values: &Bound<'_, PyAny>) -> PyResult<Vec<f32>> {
    if let Ok(b) = PyBuffer::<f32>::get(values) {
        return b.to_vec(py);
    }
    if let Ok(b) = PyBuffer::<f64>::get(values) {
        return Ok(b.to_vec(py)?.into_iter().map(|v| v as f32).collect());
    }
    if let Ok(b) = PyBuffer::<u8>::get(values) {
        let raw = b.to_vec(py)?;
        let (chunks, rest) = raw.as_chunks::<4>();
        if !rest.is_empty() {
            return Err(PyValueError::new_err(format!(
                "grid {name}: {} bytes isn't a whole number of float32 values",
                raw.len()
            )));
        }
        return Ok(chunks.iter().map(|c| f32::from_le_bytes(*c)).collect());
    }
    Err(PyValueError::new_err(format!(
        "grid {name} must be a float32 buffer (a numpy array, array('f') or bytes)"
    )))
}

/// The grids as operandi.py passes them: `(name, "float" | "vec3", buffer)`.
fn grids_of(
    py: Python<'_>,
    grids: Vec<(String, String, Bound<'_, PyAny>)>,
) -> PyResult<Vec<(String, GridValues)>> {
    grids
        .into_iter()
        .map(|(name, kind, values)| {
            let flat = floats(py, &name, &values)?;
            let values = match kind.as_str() {
                "float" => GridValues::Float(flat),
                "vec3" => {
                    let (vecs, rest) = flat.as_chunks::<3>();
                    if !rest.is_empty() {
                        return Err(PyValueError::new_err(format!(
                            "vec3 grid {name} holds {} values, not three per voxel",
                            flat.len()
                        )));
                    }
                    GridValues::Vec3(vecs.to_vec())
                }
                other => {
                    return Err(PyValueError::new_err(format!(
                        "grid {name}: unknown kind {other} (float or vec3)"
                    )));
                }
            };
            Ok((name, values))
        })
        .collect()
}

/// The checked volume and the path it may go to.
#[allow(clippy::too_many_arguments)]
pub(crate) fn volume_of(
    py: Python<'_>,
    path: &str,
    dims: [u32; 3],
    origin: [f64; 3],
    voxel_size: f64,
    grids: Vec<(String, String, Bound<'_, PyAny>)>,
    cutoff: f32,
    kit: Option<&str>,
) -> PyResult<(std::path::PathBuf, VolumeData)> {
    let path = kit_write_folders::check(kit, path).map_err(|r| match r {
        Refused::BadPath(s) => PyValueError::new_err(s),
        Refused::Outside(s) => PyPermissionError::new_err(s),
    })?;
    operandi_core::volume_write::check_path(&path).map_err(PyValueError::new_err)?;
    let volume = VolumeData {
        dims,
        origin: origin.into(),
        voxel_size,
        grids: grids_of(py, grids)?,
        cutoff,
    };
    py.detach(|| volume.check())
        .map_err(PyValueError::new_err)?;
    Ok((path, volume))
}

/// `volume_write(path, dims, origin, voxel_size, grids, cutoff, kit,
/// write=True, serve=False)`: writes the file (giving the bytes written)
/// and/or serves the voxels from memory under the path (the owner is the
/// kit, or "" for a script). Bad input raises `ValueError`, a path
/// outside the kit's folders `PermissionError`, a failed write `OSError`;
/// none of them writes or serves anything.
#[pyfunction]
#[pyo3(signature = (path, dims, origin, voxel_size, grids, cutoff, kit=None, write=true, serve=false))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn volume_write(
    py: Python<'_>,
    path: &str,
    dims: [u32; 3],
    origin: [f64; 3],
    voxel_size: f64,
    grids: Vec<(String, String, Bound<'_, PyAny>)>,
    cutoff: f32,
    kit: Option<&str>,
    write: bool,
    serve: bool,
) -> PyResult<u64> {
    let (path, volume) = volume_of(py, path, dims, origin, voxel_size, grids, cutoff, kit)?;
    let owner = kit.unwrap_or("");
    py.detach(|| {
        let written = if write {
            volume.write(&path).map_err(PyOSError::new_err)?
        } else {
            0
        };
        if serve {
            volume.serve(owner, path).map_err(PyValueError::new_err)?;
        }
        Ok(written)
    })
}

/// `volume_forget(path, kit)`: the viewport reads `path` from its file
/// again. Only paths the same kit (or, for `None`, a script) served are
/// forgotten; false for any other.
#[pyfunction]
#[pyo3(signature = (path, kit=None))]
pub(crate) fn volume_forget(path: &str, kit: Option<&str>) -> bool {
    operandi_core::volume_memory::forget_owned(kit.unwrap_or(""), std::path::Path::new(path))
}

/// `kit_folders(kit)`: the kit's `[permissions] folders` as paths on this
/// computer (empty while the kit is off).
#[pyfunction]
pub(crate) fn kit_folders(kit: &str) -> Vec<String> {
    kit_write_folders::folders_of(kit)
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}
