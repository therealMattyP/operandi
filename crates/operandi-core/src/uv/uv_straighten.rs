//! Straighten UV edges (spec STR-01..08, written 2026-12-17
//! from Maxon's and Blender's public docs; Greg's ask, Jason
//! 2026-12-17). Each open chain of selected edges, in UV space, is laid
//! onto the straight line between its ends.
use crate::{Mesh, Result, Selection};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// UVs closer than this are one UV point (as `uv_edit`'s positions).
const SAME_UV: f64 = 1e-9;
/// A chain shorter than this has no direction to straighten along.
const TINY: f64 = 1e-12;

/// STR-04..06: the three switches, with their Operandi defaults.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StraightenOptions {
    /// STR-04 Auto Align: the line runs along U or V.
    pub align: bool,
    /// STR-05 Keep Length: the chain keeps its UV length.
    pub keep_length: bool,
    /// STR-06 Equidistant Distribution: equal spacing.
    pub equal: bool,
}

impl Default for StraightenOptions {
    fn default() -> Self {
        Self {
            align: true,
            keep_length: false,
            equal: false,
        }
    }
}

/// How many chains were straightened and how many were left (STR-02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StraightenCount {
    pub straightened: usize,
    pub skipped: usize,
}

/// One UV point: a mesh point with one UV, and the corners that share it.
struct UvPoints {
    at: Vec<DVec2>,
    corners: Vec<Vec<(usize, usize)>>,
    of_corner: HashMap<(usize, usize), usize>,
}

fn uv_points(mesh: &Mesh, rows: &[Vec<Option<DVec2>>], usable: &[bool]) -> UvPoints {
    let key = |p: DVec2| {
        (
            (p.x / SAME_UV).round() as i64,
            (p.y / SAME_UV).round() as i64,
        )
    };
    let mut ids: HashMap<(u32, (i64, i64)), usize> = HashMap::new();
    let mut points = UvPoints {
        at: Vec::new(),
        corners: Vec::new(),
        of_corner: HashMap::new(),
    };
    for (f, face) in mesh.faces.iter().enumerate() {
        if !usable[f] {
            continue;
        }
        for (c, &v) in face.vertices.iter().enumerate() {
            let Some(uv) = rows[f][c] else { continue };
            let id = *ids.entry((v, key(uv))).or_insert_with(|| {
                points.at.push(uv);
                points.corners.push(Vec::new());
                points.at.len() - 1
            });
            points.corners[id].push((f, c));
            points.of_corner.insert((f, c), id);
        }
    }
    points
}

/// STR-01: the UV-space links of the selected edges, as UV point pairs.
fn chain_links(
    mesh: &Mesh,
    points: &UvPoints,
    usable: &[bool],
    edges: &BTreeSet<(u32, u32)>,
) -> BTreeMap<usize, BTreeSet<usize>> {
    let mut links: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if !usable[f] {
            continue;
        }
        let n = face.vertices.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = (face.vertices[i], face.vertices[j]);
            if !edges.contains(&(a.min(b), a.max(b))) {
                continue;
            }
            let (Some(&p), Some(&q)) =
                (points.of_corner.get(&(f, i)), points.of_corner.get(&(f, j)))
            else {
                continue;
            };
            if p != q {
                links.entry(p).or_default().insert(q);
                links.entry(q).or_default().insert(p);
            }
        }
    }
    links
}

/// STR-02: the connected chains, each as its points in order from one end,
/// or `None` for a loop or a branch.
fn chains(links: &BTreeMap<usize, BTreeSet<usize>>) -> Vec<Option<Vec<usize>>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &start in links.keys() {
        if seen.contains(&start) {
            continue;
        }
        let mut group = vec![start];
        seen.insert(start);
        let mut i = 0;
        while i < group.len() {
            for &n in &links[&group[i]] {
                if seen.insert(n) {
                    group.push(n);
                }
            }
            i += 1;
        }
        let ends: Vec<usize> = group
            .iter()
            .copied()
            .filter(|p| links[p].len() == 1)
            .collect();
        if ends.len() != 2 || group.iter().any(|p| links[p].len() > 2) {
            out.push(None);
            continue;
        }
        let mut order = vec![ends[0].min(ends[1])];
        while order.len() < group.len() {
            let last = order[order.len() - 1];
            let next = links[&last]
                .iter()
                .copied()
                .find(|n| order.len() < 2 || *n != order[order.len() - 2]);
            order.push(next.expect("an open chain continues to its other end"));
        }
        out.push(Some(order));
    }
    out
}

/// STR-03..06: where each point of a chain (`pts`, in order) goes.
pub fn straighten_chain(pts: &[DVec2], o: &StraightenOptions) -> Option<Vec<DVec2>> {
    let (first, last) = (*pts.first()?, *pts.last()?);
    let along = last - first;
    if along.length() < TINY {
        return None;
    }
    let centre = (first + last) * 0.5;
    let dir = if o.align {
        if along.x.abs() >= along.y.abs() {
            DVec2::new(along.x.signum(), 0.)
        } else {
            DVec2::new(0., along.y.signum())
        }
    } else {
        along.normalize()
    };
    if !o.keep_length && !o.equal {
        // STR-05 off: each point to its closest point on the line.
        return Some(
            pts.iter()
                .map(|&p| centre + dir * (p - centre).dot(dir))
                .collect(),
        );
    }
    let steps: Vec<f64> = pts.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f64 = steps.iter().sum();
    if total < TINY {
        return None;
    }
    let length = if o.keep_length { total } else { along.dot(dir) };
    let start = centre - dir * (length * 0.5);
    let n = steps.len() as f64;
    let mut walked = 0.;
    let mut out = vec![start];
    for (i, s) in steps.iter().enumerate() {
        walked += s;
        let t = if o.equal {
            (i + 1) as f64 / n
        } else {
            walked / total
        };
        out.push(start + dir * (length * t));
    }
    Some(out)
}

/// STR-01..07: straighten the selected edge chains of `rows` (the mesh's
/// map) into `out`. `hidden` polygons are left alone.
pub(crate) fn straighten(
    mesh: &Mesh,
    rows: &[Vec<Option<DVec2>>],
    out: &mut [Vec<Option<DVec2>>],
    selection: &Selection,
    hidden: &[bool],
    o: &StraightenOptions,
) -> Result<StraightenCount> {
    if selection.mode != crate::Mode::Edge || selection.edges.is_empty() {
        return Err("Straighten UVs: select a chain of edges".into());
    }
    let usable: Vec<bool> = (0..mesh.faces.len())
        .map(|f| !hidden.get(f).copied().unwrap_or(false) && rows[f].iter().all(Option::is_some))
        .collect();
    let points = uv_points(mesh, rows, &usable);
    let edges: BTreeSet<(u32, u32)> = selection
        .edges
        .iter()
        .map(|&(a, b)| (a.min(b), a.max(b)))
        .collect();
    let links = chain_links(mesh, &points, &usable, &edges);
    let mut count = StraightenCount::default();
    for chain in chains(&links) {
        let placed = chain.as_ref().and_then(|ids| {
            let pts: Vec<DVec2> = ids.iter().map(|&i| points.at[i]).collect();
            Some((ids, straighten_chain(&pts, o)?))
        });
        let Some((ids, to)) = placed else {
            count.skipped += 1;
            continue;
        };
        for (&id, &p) in ids.iter().zip(&to) {
            for &(f, c) in &points.corners[id] {
                out[f][c] = Some(p);
            }
        }
        count.straightened += 1;
    }
    if count.straightened == 0 {
        return Err(format!(
            "Straighten UVs: no open chain of edges to straighten ({} loop(s) or branch(es) left)",
            count.skipped
        ));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }
    fn close(a: &[DVec2], b: &[DVec2]) {
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(b) {
            assert!(p.distance(*q) < 1e-9, "{a:?} vs {b:?}");
        }
    }
    const WOBBLY: [DVec2; 3] = [
        DVec2::new(0., 0.),
        DVec2::new(0.3, 0.2),
        DVec2::new(1., 0.1),
    ];

    #[test]
    fn str04_auto_align_projects_onto_the_nearer_axis_through_the_ends_midpoint() {
        let o = StraightenOptions::default();
        let got = straighten_chain(&WOBBLY, &o).unwrap();
        close(&got, &[d(0., 0.05), d(0.3, 0.05), d(1., 0.05)]);
    }

    #[test]
    fn str05_without_auto_align_points_go_to_the_closest_point_and_ends_stay() {
        let o = StraightenOptions {
            align: false,
            ..Default::default()
        };
        let got = straighten_chain(&WOBBLY, &o).unwrap();
        assert!(got[0].distance(WOBBLY[0]) < 1e-12 && got[2].distance(WOBBLY[2]) < 1e-12);
        let dir = (WOBBLY[2] - WOBBLY[0]).normalize();
        assert!((got[1] - WOBBLY[0]).perp_dot(dir).abs() < 1e-12);
    }

    #[test]
    fn str05_str06_keep_length_and_equal_spacing() {
        let total = WOBBLY[0].distance(WOBBLY[1]) + WOBBLY[1].distance(WOBBLY[2]);
        let o = StraightenOptions {
            keep_length: true,
            equal: true,
            ..Default::default()
        };
        let got = straighten_chain(&WOBBLY, &o).unwrap();
        assert!((got[0].distance(got[2]) - total).abs() < 1e-9);
        assert!((got[0].distance(got[1]) - got[1].distance(got[2])).abs() < 1e-9);
        // Centred on the ends' midpoint.
        assert!(((got[0] + got[2]) * 0.5).distance(d(0.5, 0.05)) < 1e-9);
        let o = StraightenOptions {
            equal: true,
            ..Default::default()
        };
        let got = straighten_chain(&WOBBLY, &o).unwrap();
        close(&got, &[d(0., 0.05), d(0.5, 0.05), d(1., 0.05)]);
    }

    #[test]
    fn str02_loops_and_branches_are_skipped() {
        let link = |pairs: &[(usize, usize)]| {
            let mut l: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
            for &(a, b) in pairs {
                l.entry(a).or_default().insert(b);
                l.entry(b).or_default().insert(a);
            }
            l
        };
        assert_eq!(chains(&link(&[(0, 1), (1, 2), (2, 0)])), vec![None]);
        assert_eq!(chains(&link(&[(0, 1), (1, 2), (1, 3)])), vec![None]);
        assert_eq!(chains(&link(&[(2, 1), (1, 0)])), vec![Some(vec![0, 1, 2])]);
    }
}
