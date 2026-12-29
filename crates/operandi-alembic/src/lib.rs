//! Safe Rust over Operandi's C shim to the Alembic library (BSD-3-Clause).
//! Reads the transform hierarchy and every polygon and subdivision mesh at
//! its first sample, each mesh in its own space under its transform node;
//! writes polygon meshes. Ogawa archives only (HDF5 is not built in).
//!
//! A damaged file can crash the C++ library, which nothing inside the same
//! program can catch, so the app reads in a helper process (helper.rs).
mod helper;

pub use helper::{read_in, read_watched, serve_if_asked};

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;

#[repr(C)]
struct OaMesh {
    name: *const c_char,
    points: *const f64,
    point_count: usize,
    face_counts: *const i32,
    face_count: usize,
    indices: *const i32,
    index_count: usize,
    uvs: *const f32,
    normals: *const f32,
    node: i64,
}

#[repr(C)]
struct OaNode {
    name: *const c_char,
    parent: i64,
    matrix: [f64; 16],
    inherits: u8,
}

type OaMeshFn = unsafe extern "C" fn(*mut c_void, *const OaMesh);
type OaNodeFn = unsafe extern "C" fn(*mut c_void, *const OaNode);

unsafe extern "C" {
    fn oa_read(
        path: *const c_char,
        context: *mut c_void,
        on_node: OaNodeFn,
        on_mesh: OaMeshFn,
        error: *mut c_char,
        error_len: usize,
    ) -> i32;
    fn oa_write(
        path: *const c_char,
        nodes: *const OaNode,
        node_count: usize,
        meshes: *const OaMesh,
        count: usize,
        error: *mut c_char,
        error_len: usize,
    ) -> i32;
    fn oa_exit_on_crash(code: i32);
}

/// A polygon mesh in its own space: points, polygon sizes and corner
/// indices, wound counter-clockwise seen from the front; UVs one pair per
/// corner. Normals use the `N` parameter, one per corner when present.
/// `node` is the [`Node`] holding it (`None` at the top).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub points: Vec<[f64; 3]>,
    pub face_counts: Vec<i32>,
    pub indices: Vec<i32>,
    pub uvs: Option<Vec<[f32; 2]>>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub node: Option<usize>,
}

/// A transform node (Alembic Xform): what places its child nodes and its
/// meshes. `matrix` is relative to `parent` when `inherits` is true, and
/// absolute otherwise. It uses Alembic's row-vector layout (translation
/// in the last four), as `glam::DMat4::from_cols_array` reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub matrix: [f64; 16],
    pub inherits: bool,
}

/// What [`read`] finds: the transform nodes, each after its parent, and
/// the meshes, each naming its node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Archive {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
}

/// A parent index from the shim: -1 (or anything negative) is the top.
fn index(i: i64) -> Option<usize> {
    usize::try_from(i).ok()
}

fn c_path(path: &Path) -> Result<CString, String> {
    CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| "The file name has a NUL character".to_owned())
}

fn message(buffer: &[c_char]) -> String {
    // SAFETY: the shim always NUL-terminates inside the buffer, and the
    // buffer starts zeroed, so there is a terminator either way.
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

/// Takes what an archive holds as the C++ library reads it.
trait Sink {
    fn node(&mut self, node: Node);
    fn mesh(&mut self, mesh: Mesh);
}

impl Sink for Archive {
    fn node(&mut self, node: Node) {
        self.nodes.push(node);
    }
    fn mesh(&mut self, mesh: Mesh) {
        self.meshes.push(mesh);
    }
}

unsafe extern "C" fn collect_node<S: Sink>(context: *mut c_void, node: *const OaNode) {
    // SAFETY: `context` is the sink `read_into` passed in, alive for the
    // whole call; `node` and its name are valid for this callback.
    unsafe {
        let out = &mut *(context as *mut S);
        let n = &*node;
        out.node(Node {
            name: CStr::from_ptr(n.name).to_string_lossy().into_owned(),
            parent: index(n.parent),
            matrix: n.matrix,
            inherits: n.inherits != 0,
        });
    }
}

unsafe extern "C" fn collect<S: Sink>(context: *mut c_void, mesh: *const OaMesh) {
    // SAFETY: `context` is the sink `read_into` passed in, alive for the
    // whole call; `mesh` and every array in it are valid for this callback
    // with the lengths the shim gives.
    unsafe {
        let out = &mut *(context as *mut S);
        let m = &*mesh;
        let slice = |p: *const f64, n: usize| {
            if n == 0 {
                &[][..]
            } else {
                std::slice::from_raw_parts(p, n)
            }
        };
        let ints = |p: *const i32, n: usize| {
            if n == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(p, n).to_vec()
            }
        };
        let points = slice(m.points, m.point_count * 3)
            .as_chunks::<3>()
            .0
            .to_vec();
        let uvs = (!m.uvs.is_null()).then(|| {
            std::slice::from_raw_parts(m.uvs, m.index_count * 2)
                .as_chunks::<2>()
                .0
                .to_vec()
        });
        let normals = (!m.normals.is_null()).then(|| {
            std::slice::from_raw_parts(m.normals, m.index_count * 3)
                .as_chunks::<3>()
                .0
                .to_vec()
        });
        out.mesh(Mesh {
            name: CStr::from_ptr(m.name).to_string_lossy().into_owned(),
            points,
            face_counts: ints(m.face_counts, m.face_count),
            indices: ints(m.indices, m.index_count),
            uvs,
            normals,
            node: index(m.node),
        });
    }
}

/// Every transform node and mesh in the archive at `path`, read in this
/// process: a damaged file can crash it. Programs that open people's files
/// use [`read_watched`].
pub fn read(path: &Path) -> Result<Archive, String> {
    let mut archive = Archive::default();
    read_into(path, &mut archive)?;
    Ok(archive)
}

/// Hands `sink` each transform node and mesh in the archive at `path`.
fn read_into<S: Sink>(path: &Path, sink: &mut S) -> Result<(), String> {
    let path = c_path(path)?;
    let mut error = vec![0 as c_char; 1024];
    // SAFETY: every pointer is valid for the call; `collect_node` and
    // `collect` match the callback types and only touch `sink` through
    // `context`, as the type it is.
    let failed = unsafe {
        oa_read(
            path.as_ptr(),
            sink as *mut S as *mut c_void,
            collect_node::<S>,
            collect::<S>,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if failed != 0 {
        return Err(message(&error));
    }
    Ok(())
}

/// Write `nodes` (each after its parent) and `meshes` (each under its
/// node, or at the top) to a new archive at `path`. Names must be
/// non-empty and unique among one parent's children; every index must name
/// a point and every count be at least 3.
pub fn write(path: &Path, nodes: &[Node], meshes: &[Mesh]) -> Result<(), String> {
    let node_names = nodes
        .iter()
        .map(|node| object_name(&node.name))
        .collect::<Result<Vec<_>, _>>()?;
    let mesh_names = meshes
        .iter()
        .map(|mesh| object_name(&mesh.name))
        .collect::<Result<Vec<_>, _>>()?;
    let mut names = std::collections::BTreeSet::new();
    for (i, (n, name)) in nodes.iter().zip(&node_names).enumerate() {
        if n.parent.is_some_and(|p| p >= i) {
            return Err(format!(
                "{}: a transform node comes before its parent",
                n.name
            ));
        }
        if !names.insert((n.parent, name)) {
            return Err(format!("Alembic object names must be unique: {:?}", n.name));
        }
    }
    for (m, name) in meshes.iter().zip(&mesh_names) {
        if m.node.is_some_and(|n| n >= nodes.len()) {
            return Err(format!("{}: names a missing transform node", m.name));
        }
        if !names.insert((m.node, name)) {
            return Err(format!("Alembic object names must be unique: {:?}", m.name));
        }
        let corners: i64 = m.face_counts.iter().map(|&c| c as i64).sum();
        if m.face_counts.iter().any(|&c| c < 3)
            || corners != m.indices.len() as i64
            || m.indices
                .iter()
                .any(|&i| i < 0 || i as usize >= m.points.len())
            || m.uvs.as_ref().is_some_and(|u| u.len() != m.indices.len())
            || m.normals
                .as_ref()
                .is_some_and(|n| n.len() != m.indices.len())
        {
            return Err(format!("{}: inconsistent polygon data", m.name));
        }
    }
    let path = c_path(path)?;
    let raw_nodes: Vec<OaNode> = nodes
        .iter()
        .zip(&node_names)
        .map(|(n, name)| OaNode {
            name: name.as_ptr(),
            parent: n.parent.map_or(-1, |p| p as i64),
            matrix: n.matrix,
            inherits: u8::from(n.inherits),
        })
        .collect();
    let raw: Vec<OaMesh> = meshes
        .iter()
        .zip(&mesh_names)
        .map(|(m, name)| OaMesh {
            name: name.as_ptr(),
            points: m.points.as_ptr() as *const f64,
            point_count: m.points.len(),
            face_counts: m.face_counts.as_ptr(),
            face_count: m.face_counts.len(),
            indices: m.indices.as_ptr(),
            index_count: m.indices.len(),
            uvs: m
                .uvs
                .as_ref()
                .map_or(std::ptr::null(), |u| u.as_ptr() as *const f32),
            normals: m
                .normals
                .as_ref()
                .map_or(std::ptr::null(), |n| n.as_ptr() as *const f32),
            node: m.node.map_or(-1, |n| n as i64),
        })
        .collect();
    let mut error = vec![0 as c_char; 1024];
    // SAFETY: `raw` and `raw_nodes` point into `meshes`, `nodes` and their
    // names, all alive and unchanged for the call; point, UV and normal
    // arrays are laid out as the flat arrays the shim reads, and the checks
    // above keep every index inside its array and every parent before its
    // children.
    let failed = unsafe {
        oa_write(
            path.as_ptr(),
            raw_nodes.as_ptr(),
            raw_nodes.len(),
            raw.as_ptr(),
            raw.len(),
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if failed != 0 {
        return Err(message(&error));
    }
    Ok(())
}

fn object_name(name: &str) -> Result<CString, String> {
    // Keep the writer's existing NUL removal. Validate the name the
    // archive will actually store before opening the output file.
    let written = CString::new(name.replace('\0', "")).map_err(|error| error.to_string())?;
    if written.as_bytes().is_empty() {
        return Err("Alembic object names must be non-empty".into());
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read_keeps_a_quad_its_winding_and_uvs() {
        let dir = std::env::temp_dir().join(format!("operandi-alembic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("quad.abc");
        let quad = Mesh {
            name: "Quad".into(),
            points: vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
            face_counts: vec![4],
            indices: vec![0, 1, 2, 3],
            uvs: Some(vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
            normals: None,
            node: None,
        };
        write(&path, &[], std::slice::from_ref(&quad)).unwrap();
        assert_eq!(read(&path).unwrap().meshes, vec![quad]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The `N` parameter comes back one per corner, in the corner order
    /// of the read polygon (reversed and back, like UVs).
    #[test]
    fn write_then_read_keeps_each_corner_s_normal() {
        let dir = std::env::temp_dir().join(format!("operandi-alembic-n-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("normals.abc");
        let quad = Mesh {
            name: "Quad".into(),
            points: vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
            face_counts: vec![4],
            indices: vec![0, 1, 2, 3],
            uvs: None,
            normals: Some(vec![
                [0., 0., 1.],
                [0.6, 0., 0.8],
                [0., 0.6, 0.8],
                [0., 0., 2.],
            ]),
            node: None,
        };
        write(&path, &[], std::slice::from_ref(&quad)).unwrap();
        assert_eq!(read(&path).unwrap().meshes, vec![quad]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Transform nodes come back in order with their parents and local
    /// matrices, and each mesh in its own space names the node holding it.
    #[test]
    fn write_then_read_keeps_the_transform_tree() {
        let dir = std::env::temp_dir().join(format!("operandi-alembic-t-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tree.abc");
        let mut matrix = [0.; 16];
        for (i, v) in matrix.iter_mut().enumerate() {
            *v = if i % 5 == 0 { 1. } else { 0. };
        }
        let moved = |x: f64| {
            let mut m = matrix;
            m[12] = x;
            m
        };
        let nodes = vec![
            Node {
                name: "Group".into(),
                parent: None,
                matrix: moved(2.),
                inherits: true,
            },
            Node {
                name: "Part".into(),
                parent: Some(0),
                matrix: moved(-1.),
                inherits: true,
            },
            Node {
                name: "Empty".into(),
                parent: Some(0),
                matrix,
                inherits: false,
            },
        ];
        let tri = |name: &str, node| Mesh {
            name: name.into(),
            points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            face_counts: vec![3],
            indices: vec![0, 1, 2],
            node,
            ..Default::default()
        };
        let meshes = vec![tri("Part_Shape", Some(1)), tri("Top", None)];
        write(&path, &nodes, &meshes).unwrap();
        let read = read(&path).unwrap();
        assert_eq!(read.nodes, nodes);
        let mut got = read.meshes;
        got.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(got, vec![tri("Part_Shape", Some(1)), tri("Top", None)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_node_before_its_parent_or_a_missing_node_is_refused() {
        let dir = std::env::temp_dir().join(format!("operandi-alembic-o-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let node = |parent| Node {
            name: "N".into(),
            parent,
            matrix: [0.; 16],
            inherits: true,
        };
        assert!(write(&dir.join("a.abc"), &[node(Some(0))], &[]).is_err());
        let lost = Mesh {
            name: "Lost".into(),
            node: Some(3),
            ..Default::default()
        };
        assert!(write(&dir.join("b.abc"), &[], &[lost]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_that_collide_after_nul_removal_are_rejected_before_writing() {
        let path =
            std::env::temp_dir().join(format!("operandi-alembic-name-{}.abc", std::process::id()));
        let nodes = [Node {
            name: "Named".into(),
            parent: None,
            matrix: [0.; 16],
            inherits: true,
        }];
        let mesh = Mesh {
            name: "Na\0med".into(),
            ..Default::default()
        };
        let error = write(&path, &nodes, &[mesh]).unwrap_err();
        assert!(error.contains("names must be unique"), "{error}");
        assert!(!path.exists());
    }

    #[test]
    fn bad_files_and_bad_meshes_are_errors() {
        let dir = std::env::temp_dir().join(format!("operandi-alembic-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.abc");
        std::fs::write(&path, b"not an archive").unwrap();
        assert!(read(&path).is_err());
        let bad = Mesh {
            name: "Bad".into(),
            points: vec![[0.; 3]; 3],
            face_counts: vec![3],
            indices: vec![0, 1, 7],
            uvs: None,
            normals: None,
            node: None,
        };
        assert!(write(&dir.join("out.abc"), &[], &[bad]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
