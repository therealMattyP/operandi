//! Issue #220 follow-up (a tester, 2026-12-01): Edge Bevel, Round, along
//! the outline of a pleated (zig-zag) wall's base. Where the strip turns at
//! each fold, the round's rows bunched toward one side with a kink
//! instead of keeping the even spacing they have along the straight runs. Each
//! fold's rows now sit where the two runs' rows meet, so seen along either
//! run's edge they're the same evenly spaced round.
use glam::DVec3;
use operandi_core::*;

const W: f64 = 0.08;
const ROWS: u32 = 8;
/// Folds along the base: points 1 to 5 of the profile.
const FOLDS: std::ops::RangeInclusive<usize> = 1..=5;
const CENTRE: DVec3 = DVec3::new(3., -1., 0.);

fn polygon(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A zig-zag front (folds `amp` deep) closed by a flat back, extruded 3 up;
/// the top is scaled by `taper` about the centre and shifted by `lean`, so
/// the fold edges slant. Returns the mesh and the base outline's
/// edges.
fn pleat(taper: f64, lean: DVec3, amp: f64) -> (Mesh, Vec<(u32, u32)>) {
    let mut profile: Vec<DVec3> = (0..=6)
        .map(|i| DVec3::new(i as f64, if i % 2 == 1 { amp } else { 0. }, 0.))
        .collect();
    profile.extend([DVec3::new(6., -2., 0.), DVec3::new(0., -2., 0.)]);
    let n = profile.len() as u32;
    let mut m = Mesh::default();
    m.vertices.extend(profile.iter().copied());
    m.vertices.extend(
        profile
            .iter()
            .map(|&q| CENTRE + (q - CENTRE) * taper + DVec3::Z * 3. + lean),
    );
    let mut faces = vec![
        polygon((0..n).rev().collect()),
        polygon((n..2 * n).collect()),
    ];
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(polygon(vec![i, j, n + j, n + i]));
    }
    m.faces = faces.into();
    let edges = (0..n)
        .map(|i| (i.min((i + 1) % n), i.max((i + 1) % n)))
        .collect();
    (m, edges)
}

fn bevel(m: &Mesh, edges: &[(u32, u32)]) -> Mesh {
    bevel_with(m, edges, None)
}

fn bevel_with(m: &Mesh, edges: &[(u32, u32)], pick: Option<ProfileShape>) -> Mesh {
    let settings = EdgeBevelSettings {
        width: W,
        rows: ROWS,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            shape: EdgeBevelShape::Round,
            mode: EdgeBevelMode::Inset,
            support: 0.,
            profile: ProfilePick {
                shape: pick.map(Profile::from),
                ..Default::default()
            },
            ..Default::default()
        },
    };
    let out = edge_bevel_with(m, edges, &settings, None).unwrap();
    out.mesh.validate().unwrap();
    out.mesh
}

/// The fold's profile: the new points within reach of the old point `v`,
/// ordered from the wall (highest) down to the base.
fn rows_at(out: &Mesh, v: DVec3) -> Vec<DVec3> {
    let mut near: Vec<DVec3> = out
        .vertices
        .iter()
        .copied()
        .filter(|q| q.distance(v) < 3. * W && q.distance(v) > 1e-9)
        .collect();
    near.sort_by(|a, b| b.z.total_cmp(&a.z).then(a.y.total_cmp(&b.y)));
    near
}

/// Each row seen along `edge` (projected onto the plane across it): the
/// round as one run's strip sees it.
fn seen_along(rows: &[DVec3], v: DVec3, edge: DVec3) -> Vec<DVec3> {
    rows.iter().map(|&q| q - edge * (q - v).dot(edge)).collect()
}

/// How far (as a share of the width) the rows seen along one run stray
/// from that run's own round: the quarter circle stretched to the two side
/// points, rows at its equal angles (as a straight strip draws them).
fn off_round(seen: &[DVec3], v: DVec3) -> f64 {
    let (a, b) = (seen[0] - v, seen[seen.len() - 1] - v);
    let alpha = std::f64::consts::FRAC_PI_2 - a.angle_between(b) / 2.;
    let (sa, ca) = alpha.sin_cos();
    let n = (seen.len() - 1) as f64;
    seen.iter()
        .enumerate()
        .map(|(k, &q)| {
            let phi = alpha * (2. * k as f64 / n - 1.);
            let sum = (1. - phi.cos() * ca) / (sa * sa);
            let diff = phi.sin() / sa;
            let want = v + a * ((sum - diff) / 2.) + b * ((sum + diff) / 2.);
            q.distance(want) / W
        })
        .fold(0., f64::max)
}

/// Upright, tapered (folds slanting in), leaning, and all at once with
/// deeper folds.
const SHAPES: [(&str, f64, DVec3, f64); 4] = [
    ("upright", 1., DVec3::ZERO, 0.6),
    ("tapered", 0.6, DVec3::ZERO, 0.6),
    ("leaning", 1., DVec3::new(0.7, 0.3, 0.), 0.6),
    ("both", 0.5, DVec3::new(0.7, -0.5, 0.), 0.9),
];

/// Most a fold's rows may stray from either run's round. Where the folds
/// slant the two runs' rounds can't meet exactly (their rows' lines pass
/// each other), so the rows go half way between; this was 10-28% of the
/// width before.
const MOST_OFF: f64 = 0.03;

/// Every fold's rows lie on both runs' rounds (to
/// within [`MOST_OFF`] where the folds slant).
#[test]
fn rows_follow_both_runs_rounds_through_each_fold() {
    for (what, taper, lean, amp) in SHAPES {
        let (m, edges) = pleat(taper, lean, amp);
        let out = bevel(&m, &edges);
        for f in FOLDS {
            let v = m.vertices[f];
            let rows = rows_at(&out, v);
            assert_eq!(rows.len(), ROWS as usize + 1, "{what} fold {f}: {rows:?}");
            for o in [f - 1, f + 1] {
                let edge = (m.vertices[o] - v).normalize();
                let off = off_round(&seen_along(&rows, v, edge), v);
                assert!(
                    off < MOST_OFF,
                    "{what} fold {f}, run to {o}: {:.1}%",
                    off * 100.
                );
            }
        }
    }
}
