//! Wavefront OBJ writing (reading is in `obj_read.rs`).
use super::{WorldMesh, num, surface_normals};
use glam::DVec3;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

/// The OBJ text, and the material library when `mtl` names one (Save
/// Material File): a `newmtl` per material used, with its colour when
/// `colors`.
pub(super) fn write(
    meshes: &[WorldMesh],
    as_groups: bool,
    mtl: Option<&str>,
    colors: bool,
    notes: &mut Vec<String>,
) -> (Vec<u8>, Option<Vec<u8>>) {
    let mut out = String::from("# Exported by Operandi\n");
    let used: BTreeSet<&str> = meshes
        .iter()
        .flat_map(|m| m.mesh.faces.iter().map(|f| f.material.as_str()))
        .filter(|m| !m.is_empty())
        .collect();
    let library = mtl.filter(|_| !used.is_empty()).map(|name| {
        let _ = writeln!(out, "mtllib {}", one_line(name));
        let stored = meshes.first().map(|m| &m.materials);
        let mut lib = String::from("# Exported by Operandi\n");
        for material in &used {
            let _ = writeln!(lib, "newmtl {}", one_line(material));
            if !colors {
                continue;
            }
            let m = stored
                .and_then(|s| s.get(*material))
                .cloned()
                .unwrap_or_default();
            let [r, g, b] = m.diffuse_color();
            let _ = writeln!(lib, "Kd {} {} {}", num(r), num(g), num(b));
        }
        lib.into_bytes()
    });
    let (mut point_base, mut uv_base) = (1usize, 1usize);
    let mut normals = Normals::default();
    let mut lines = 0;
    for m in meshes.iter().filter(|m| !m.mesh.faces.is_empty()) {
        let _ = writeln!(
            out,
            "{} {}",
            if as_groups { "g" } else { "o" },
            one_line(&m.name)
        );
        for p in &m.mesh.vertices {
            let _ = writeln!(out, "v {} {} {}", num(p.x), num(p.y), num(p.z));
        }
        // One vt per polygon corner that has a UV.
        let mut corner_uv: Vec<Vec<Option<usize>>> = Vec::new();
        let mut written = 0;
        for (f, face) in m.mesh.faces.iter().enumerate() {
            let uv = m.uvs.as_ref().and_then(|u| u.get(f));
            let complete = !m.polyline[f] && uv.is_some_and(|u| u.iter().all(Option::is_some));
            corner_uv.push(
                (0..face.vertices.len())
                    .map(|c| {
                        complete.then(|| {
                            let t = uv.unwrap()[c].unwrap();
                            let _ = writeln!(out, "vt {} {}", num(t.x), num(t.y));
                            written += 1;
                            uv_base + written - 1
                        })
                    })
                    .collect(),
            );
        }
        let corner_normal = normals.write(m, &mut out);
        let mut material = None;
        let mut smooth = None;
        for (f, face) in m.mesh.faces.iter().enumerate() {
            if m.polyline[f] {
                let ids: Vec<String> = face
                    .vertices
                    .iter()
                    .map(|v| (point_base + *v as usize).to_string())
                    .collect();
                let _ = writeln!(out, "l {}", ids.join(" "));
                lines += 1;
                continue;
            }
            if material != Some(&face.material) && !face.material.is_empty() {
                let _ = writeln!(out, "usemtl {}", one_line(&face.material));
            }
            material = Some(&face.material);
            if smooth != Some(face.smooth) {
                out.push_str(if face.smooth { "s 1\n" } else { "s off\n" });
                smooth = Some(face.smooth);
            }
            out.push('f');
            for (c, v) in face.vertices.iter().enumerate() {
                let point = point_base + *v as usize;
                let normal = corner_normal.get(f).and_then(|row| row.get(c));
                let _ = match (corner_uv[f][c], normal) {
                    (Some(t), Some(n)) => write!(out, " {point}/{t}/{n}"),
                    (Some(t), None) => write!(out, " {point}/{t}"),
                    (None, Some(n)) => write!(out, " {point}//{n}"),
                    (None, None) => write!(out, " {point}"),
                };
            }
            out.push('\n');
        }
        point_base += m.mesh.vertices.len();
        uv_base += written;
    }
    let more_uvs: Vec<&str> = (meshes.iter())
        .filter(|m| m.mesh.uv_maps.len() > 1)
        .map(|m| m.name.as_str())
        .collect();
    if !more_uvs.is_empty() {
        notes.push(format!(
            "OBJ holds one UV map per mesh; only the first is written for: {}",
            more_uvs.join(", ")
        ));
    }
    if lines > 0 {
        notes.push(format!("{lines} polyline(s) written as OBJ lines"));
    }
    (out.into_bytes(), library)
}

/// Normals are written to a millionth, so rounding noise makes no extra lines.
const NORMAL_STEPS: f64 = 1e6;

/// The `vn` lines written so far. Each different normal is one line, however
/// many corners use it.
#[derive(Default)]
struct Normals {
    lines: HashMap<[u32; 3], usize>,
}
impl Normals {
    /// Writes the normals of `m` that no line has yet. Gives each polygon's
    /// line per corner: an empty row where a polygon has none.
    fn write(&mut self, m: &WorldMesh, out: &mut String) -> Vec<Vec<usize>> {
        let rows = surface_normals::written(m).unwrap_or_default();
        let mut line = |n: &DVec3| {
            let next = self.lines.len() + 1;
            // `+ 0.` makes a -0 the same as a 0.
            let n = ((*n * NORMAL_STEPS).round() / NORMAL_STEPS + 0.).as_vec3();
            let key = n.to_array().map(f32::to_bits);
            *self.lines.entry(key).or_insert_with(|| {
                let _ = writeln!(out, "vn {} {} {}", n.x, n.y, n.z);
                next
            })
        };
        rows.iter()
            .map(|row| {
                let complete = row.iter().all(|n| *n != DVec3::ZERO);
                let row = if complete { row.as_slice() } else { &[] };
                row.iter().map(&mut line).collect()
            })
            .collect()
    }
}

/// Names go on one line; newlines would start a new statement.
fn one_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}
