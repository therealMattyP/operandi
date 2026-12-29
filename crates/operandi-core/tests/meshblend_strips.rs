//! MeshBlend B2: rounded strips along every join (meshblend/strips.rs, the
//! strip builder picked in B0), through the plain evaluator.
//!
//! Acceptance criteria:
//! 1. Two overlapping smooth boxes get a strip of quads along their join
//!    and the result passes ST-10 (SB-30, SB-33).
//! 2. Width 0 makes no strips (sharp joins).
//! 3. Three boxes meeting get corner patches; still ST-10 (SB-34).
//! 4. A strip too wide to fit is narrowed with a note, never broken
//!    (ST-11, SB-72); the shape keeps most of its volume.
//! 5. Design Mode gives narrow flat strips (ST-16).
//! 6. Plain polygons (Tab off) get strips too, and most of the cut faces
//!    are quads again (pairing).
//! 7. Same inputs in another order give the same result bit for bit (ST-09).
//! 8. Every strip polygon of the result names its strip (an index into
//!    `Blend::strips`); surface and corner polygons name none. Each strip's
//!    polygons are one connected band, and the naming survives moving a
//!    source and every output mode (MeshBlend brief, Part A step 1).
//! 9. A tapered strip (#115) runs from Start Width at its Start end to End
//!    Width at the other, still passes ST-10 and repeats byte for byte; a
//!    ring ignores taper.
use operandi_core::Mesh;
use operandi_core::meshblend::check;
use operandi_core::meshblend::corpus;
use operandi_core::meshblend::{BlendSource, Input, Recipe, Role, evaluate};

fn smooth(mut m: Mesh) -> Mesh {
    m.attributes.representations =
        vec![operandi_core::PolygonRepresentation::CatmullClark; m.faces.len()];
    m
}
fn input(item: u64, mesh: Mesh) -> Input {
    Input {
        item,
        name: format!("Mesh {item}"),
        mesh,
    }
}
fn recipe(items: &[u64], width: f64) -> Recipe {
    Recipe {
        sources: items
            .iter()
            .map(|&i| BlendSource::new(i, Role::Primary))
            .collect(),
        strip_width: width,
        ..Default::default()
    }
}
fn two_boxes() -> Vec<Input> {
    vec![
        input(1, smooth(corpus::boxed([0.; 3], [1.; 3], [2; 3], false))),
        input(2, smooth(corpus::boxed([0.5; 3], [1.; 3], [2; 3], false))),
    ]
}
fn strips(b: &operandi_core::meshblend::Blend) -> usize {
    b.origin.iter().filter(|o| o.polygon == u32::MAX).count()
}

#[test]
fn a_join_gets_a_strip_of_quads() {
    let b = evaluate(&recipe(&[1, 2], 0.1), &two_boxes()).unwrap();
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    let r = check::st10(&b.mesh, 0.1, None);
    assert!(r.passes(), "{:?}", r.failures());
    assert_eq!(r.shells, 1);
    let n = strips(&b);
    assert!(n > 100, "{n} strip polygons");
    let strip_quads = b
        .mesh
        .faces
        .iter()
        .zip(&b.origin)
        .filter(|(f, o)| o.polygon == u32::MAX && f.vertices.len() == 4)
        .count();
    assert_eq!(strip_quads, n, "every strip polygon is a quad");
    // The round adds material in the concave crease.
    let sharp = evaluate(&recipe(&[1, 2], 0.), &two_boxes()).unwrap();
    assert!(check::volume(&b.mesh) > check::volume(&sharp.mesh));
}

#[test]
fn width_zero_keeps_sharp_joins() {
    let b = evaluate(&recipe(&[1, 2], 0.), &two_boxes()).unwrap();
    assert_eq!(strips(&b), 0);
    assert!(check::st10(&b.mesh, 0.1, None).passes());
}

#[test]
fn three_strips_meet_in_corner_patches() {
    let mut inputs = vec![input(
        1,
        smooth(corpus::boxed([0.; 3], [1.; 3], [2; 3], false)),
    )];
    inputs.push(input(
        2,
        smooth(corpus::boxed([0.6, 0.3, 0.], [1., 0.6, 0.6], [2; 3], false)),
    ));
    inputs.push(input(
        3,
        smooth(corpus::boxed([0., 0.3, 0.6], [0.6, 0.6, 1.], [2; 3], false)),
    ));
    let b = evaluate(&recipe(&[1, 2, 3], 0.05), &inputs).unwrap();
    let r = check::st10(&b.mesh, 0.05, None);
    assert!(r.passes(), "{:?} {:?}", r.failures(), b.notes);
    assert!(strips(&b) > 100);
}

#[test]
fn a_strip_too_wide_is_narrowed_not_broken() {
    let sharp = check::volume(&evaluate(&recipe(&[1, 2], 0.), &two_boxes()).unwrap().mesh);
    for width in [0.6, 1.0, 2.0] {
        let b = evaluate(&recipe(&[1, 2], width), &two_boxes()).unwrap();
        let r = check::st10(&b.mesh, width, None);
        assert!(r.open_edges + r.bad_edges + r.ngons == 0, "{width}: {r:?}");
        let v = check::volume(&b.mesh);
        assert!(v > 0.8 * sharp, "{width}: volume {v} vs sharp {sharp}");
        if strips(&b) == 0 || b.notes.iter().any(|n| n.text.contains("limited")) {
            assert!(!b.notes.is_empty(), "{width}: changed without a note");
        }
    }
}

#[test]
fn design_mode_makes_narrow_flat_strips() {
    let mut r = recipe(&[1, 2], 0.2);
    r.design_mode = true;
    let b = evaluate(&r, &two_boxes()).unwrap();
    assert!(strips(&b) > 0);
    assert!(check::st10(&b.mesh, 0.02, None).passes());
}

#[test]
fn plain_meshes_get_strips_and_mostly_quads() {
    let inputs = vec![
        input(1, corpus::boxed([0.; 3], [1.; 3], [4; 3], false)),
        input(2, corpus::cylinder([0.3, 0.5, 0.3], 0.3, 0.8, 24, 2)),
    ];
    let b = evaluate(&recipe(&[1, 2], 0.05), &inputs).unwrap();
    let r = check::st10(&b.mesh, 0.05, None);
    assert!(r.passes(), "{:?} {:?}", r.failures(), b.notes);
    assert!(strips(&b) > 0, "{:?}", b.notes);
    assert!(
        r.quads > 2 * r.triangles,
        "{} quads, {} triangles",
        r.quads,
        r.triangles
    );
}

#[test]
fn results_repeat_in_any_source_order() {
    let mut flipped = two_boxes();
    flipped.reverse();
    let mut r = recipe(&[2, 1], 0.1);
    let a = evaluate(&recipe(&[1, 2], 0.1), &two_boxes()).unwrap();
    let b = evaluate(&r, &flipped).unwrap();
    assert_eq!(check::fingerprint(&a.mesh), check::fingerprint(&b.mesh));
    r.sources.reverse();
    let c = evaluate(&r, &two_boxes()).unwrap();
    assert_eq!(check::fingerprint(&a.mesh), check::fingerprint(&c.mesh));
}

/// Triangles with a corner under 10° on source `item`, for the tidy pass.
fn slivers(b: &operandi_core::meshblend::Blend, item: u64) -> usize {
    let m = &b.mesh;
    m.faces
        .iter()
        .zip(&b.origin)
        .filter(|(f, o)| f.vertices.len() == 3 && o.item == item && o.polygon != u32::MAX)
        .map(|(f, _)| f)
        .filter(|f| {
            let p: Vec<glam::DVec3> = f.vertices.iter().map(|&v| m.vertices[v as usize]).collect();
            let ang = |a: glam::DVec3, b: glam::DVec3, c: glam::DVec3| (b - a).angle_between(c - a);
            ang(p[0], p[1], p[2])
                .min(ang(p[1], p[2], p[0]))
                .min(ang(p[2], p[0], p[1]))
                < 10f64.to_radians()
        })
        .count()
}

#[test]
fn the_cut_faces_beside_strips_have_few_slivers() {
    // Jason's QA case: a one-segment cube and a cylinder, Tab off.
    let inputs = vec![
        input(1, corpus::boxed([0.; 3], [1.; 3], [1; 3], false)),
        input(2, corpus::cylinder([0.3, 0.5, 0.3], 0.3, 0.8, 24, 1)),
    ];
    let b = evaluate(&recipe(&[1, 2], 0.05), &inputs).unwrap();
    assert!(strips(&b) > 0, "{:?}", b.notes);
    // The cube's faces (the cylinder's own tall side quads are thin by
    // design, so they don't count).
    let n = slivers(&b, 1);
    let tris = b
        .mesh
        .faces
        .iter()
        .zip(&b.origin)
        .filter(|(f, o)| f.vertices.len() == 3 && o.item == 1)
        .count();
    if std::env::var("OPERANDI_B0_PICTURE").is_ok() {
        use operandi_core::meshblend::corpus::picture;
        let kind: Vec<u8> = b
            .origin
            .iter()
            .map(|o| u8::from(o.polygon == u32::MAX))
            .collect();
        let source: Vec<u32> = b.origin.iter().map(|o| o.item as u32).collect();
        let view = picture::View::fit(&b.mesh, glam::DVec3::new(1.0, 0.85, 1.45));
        let rgb = picture::render(&b.mesh, &kind, &source, view, 900, 680);
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../development/meshblend-b0/cube-cylinder.png");
        picture::save_png(&out, 900, 680, &rgb).unwrap();
        eprintln!(
            "{n} slivers of {tris} triangles, {} polygons",
            b.mesh.faces.len()
        );
    }
    // Fans remain where many rim points face one long cube edge (an edge
    // shared with the next face can't take new points yet).
    assert!(n * 2 <= tris.max(1), "{n} slivers of {tris} triangles");
}

/// Surface polygons (not strip or corner) with a corner under 10°.
fn sharp_cornered(b: &operandi_core::meshblend::Blend) -> usize {
    let m = &b.mesh;
    m.faces
        .iter()
        .zip(&b.origin)
        .filter(|(_, o)| o.polygon != u32::MAX)
        .filter(|(f, _)| {
            let p: Vec<glam::DVec3> = f.vertices.iter().map(|&v| m.vertices[v as usize]).collect();
            let n = p.len();
            (0..n).any(|i| {
                let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
                (a - b).angle_between(c - b) < 10f64.to_radians()
            })
        })
        .count()
}

#[test]
fn smooth_boxes_get_few_slivers_beside_the_strip() {
    // #290 (Sylvain): two 2-segment Catmull-Clark boxes, default strip
    // settings. The cut faces beside the strip were fans of long thin
    // triangles (78 polygons with a corner under 10°): the tidy pass
    // skipped every curved polygon. Now gently curved ones are re-meshed
    // too, in patches of neighbouring polygons.
    let r = Recipe {
        sources: vec![
            BlendSource::new(1, Role::Primary),
            BlendSource::new(2, Role::Primary),
        ],
        ..Default::default()
    };
    let b = evaluate(&r, &two_boxes()).unwrap();
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    assert!(strips(&b) > 0);
    assert!(check::st10(&b.mesh, r.strip_width, None).passes());
    let n = sharp_cornered(&b);
    assert!(n <= 45, "{n} surface polygons with a corner under 10°");
}

#[test]
fn output_modes() {
    let with = |output: u32| {
        let mut r = recipe(&[1, 2], 0.1);
        r.output = output;
        evaluate(&r, &two_boxes()).unwrap()
    };
    // Draft: no strips.
    assert_eq!(strips(&with(0)), 0);
    // Closed keeps the triangles Closed, clean pairs into quads.
    let (closed, clean) = (with(1), with(2));
    let tris = |b: &operandi_core::meshblend::Blend| {
        b.mesh
            .faces
            .iter()
            .filter(|f| f.vertices.len() == 3)
            .count()
    };
    assert!(strips(&closed) > 0);
    assert!(
        tris(&clean) < tris(&closed),
        "{} vs {}",
        tris(&clean),
        tris(&closed)
    );
    assert!(check::st10(&closed.mesh, 0.1, None).passes());
    // Parts per source: every polygon in exactly one part, named after
    // its source or Strips (BLD-C06).
    let per_source = with(4);
    let parts: std::collections::BTreeSet<_> = per_source
        .mesh
        .faces
        .iter()
        .map(|f| f.part.expect("every polygon has a part"))
        .collect();
    assert_eq!(
        parts.into_iter().collect::<Vec<_>>(),
        ["Mesh 1", "Mesh 2", "Strips"]
    );
    // Parts per patch: the two sides of the strip are two patches.
    let per_patch = with(3);
    let patches: std::collections::BTreeSet<_> =
        per_patch.mesh.faces.iter().filter_map(|f| f.part).collect();
    assert!(
        patches.contains("Strips") && patches.contains("Patch 1") && patches.contains("Patch 2")
    );
    // Strips only: just the band, open at both edges.
    let only = with(5);
    assert!(only.origin.iter().all(|o| o.polygon == u32::MAX));
    assert!(check::st10(&only.mesh, 0.1, None).open_edges > 0);
}

#[test]
fn relative_width_follows_the_polygon_size() {
    // Boxes of 2 segments: cage edges 0.5 long, so 20 % is a 0.1 strip,
    // the same as the absolute 0.1 width.
    let mut r = recipe(&[1, 2], 0.5);
    r.width_units = 1;
    r.strip_width_rel = 0.2;
    let rel = evaluate(&r, &two_boxes()).unwrap();
    let abs = evaluate(&recipe(&[1, 2], 0.1), &two_boxes()).unwrap();
    assert_eq!(rel.mesh.faces.len(), abs.mesh.faces.len());
    assert!((check::volume(&rel.mesh) - check::volume(&abs.mesh)).abs() < 1e-9);
}

#[test]
fn strips_have_stable_ids_and_their_own_settings() {
    // A post through a plate: two joins (under and over the plate),
    // numbered from the lowest (ST-07).
    let inputs = vec![
        input(
            4,
            corpus::boxed([0., 0., 0.], [2., 0.4, 2.], [8, 2, 8], false),
        ),
        input(9, corpus::cylinder([0., 0.4, 0.], 0.5, 1.0, 16, 4)),
    ];
    let base = evaluate(&recipe(&[4, 9], 0.05), &inputs).unwrap();
    let ids: Vec<&str> = base.strips.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids.len(), 2, "{:?}", base.notes);
    assert!(ids.contains(&"4-9-0") && ids.contains(&"4-9-1"), "{ids:?}");
    // Moving the post a little keeps the ids.
    let mut moved = inputs.clone();
    for p in &mut moved[1].mesh.vertices {
        p.x += 0.01;
    }
    let again = evaluate(&recipe(&[4, 9], 0.05), &moved).unwrap();
    let ids2: Vec<&str> = again.strips.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ids2);
    // A wider strip on the upper join only.
    let mut r = recipe(&[4, 9], 0.05);
    r.strips
        .push(operandi_core::meshblend::recipe::StripOverride {
            width: Some(0.15),
            ..operandi_core::meshblend::recipe::StripOverride::new("4-9-1")
        });
    let wide = evaluate(&r, &inputs).unwrap();
    assert!(
        check::st10(&wide.mesh, 0.05, None).passes(),
        "{:?}",
        wide.notes
    );
    let (vb, vw) = (check::volume(&base.mesh), check::volume(&wide.mesh));
    assert!(vw > vb + 1e-4, "{vw} vs {vb}");
    // Off again (Override Defaults unticked): back to the base result.
    r.strips[0].enabled = false;
    let off = evaluate(&r, &inputs).unwrap();
    assert_eq!(
        check::fingerprint(&off.mesh),
        check::fingerprint(&base.mesh)
    );
}

/// Per strip of `b`, the result polygons that name it. Also checks that
/// only strip polygons name a strip, every index is in range and every
/// strip has polygons.
fn polygons_per_strip(b: &operandi_core::meshblend::Blend) -> Vec<Vec<usize>> {
    let mut per = vec![Vec::new(); b.strips.len()];
    for (f, o) in b.origin.iter().enumerate() {
        if let Some(s) = o.strip {
            assert_eq!(o.polygon, u32::MAX, "surface polygon {f} names strip {s}");
            assert!((s as usize) < b.strips.len(), "strip {s} out of range");
            per[s as usize].push(f);
        }
    }
    for (s, list) in per.iter().enumerate() {
        assert!(!list.is_empty(), "strip {} has no polygons", b.strips[s].id);
    }
    per
}

/// Whether `faces` of `mesh` are joined into one piece through shared edges.
fn connected(mesh: &Mesh, faces: &[usize]) -> bool {
    use std::collections::{HashMap, HashSet};
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            let (a, c) = (v[k], v[(k + 1) % v.len()]);
            by_edge.entry((a.min(c), a.max(c))).or_default().push(f);
        }
    }
    let mut seen = HashSet::from([faces[0]]);
    let mut stack = vec![faces[0]];
    while let Some(f) = stack.pop() {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            let (a, c) = (v[k], v[(k + 1) % v.len()]);
            for &g in &by_edge[&(a.min(c), a.max(c))] {
                if seen.insert(g) {
                    stack.push(g);
                }
            }
        }
    }
    seen.len() == faces.len()
}

#[test]
fn every_strip_polygon_names_its_strip() {
    let b = evaluate(&recipe(&[1, 2], 0.1), &two_boxes()).unwrap();
    assert_eq!(b.strips.len(), 1, "{:?}", b.strips);
    let per = polygons_per_strip(&b);
    // No corners with two sources: every strip polygon is the one strip's.
    assert_eq!(per[0].len(), strips(&b));
    assert!(connected(&b.mesh, &per[0]));
}

#[test]
fn corner_patches_name_no_strip() {
    let inputs = vec![
        input(1, smooth(corpus::boxed([0.; 3], [1.; 3], [2; 3], false))),
        input(
            2,
            smooth(corpus::boxed([0.6, 0.3, 0.], [1., 0.6, 0.6], [2; 3], false)),
        ),
        input(
            3,
            smooth(corpus::boxed([0., 0.3, 0.6], [0.6, 0.6, 1.], [2; 3], false)),
        ),
    ];
    let b = evaluate(&recipe(&[1, 2, 3], 0.05), &inputs).unwrap();
    assert_eq!(b.strips.len(), 3, "{:?}", b.strips);
    let per = polygons_per_strip(&b);
    for (s, list) in per.iter().enumerate() {
        assert!(
            connected(&b.mesh, list),
            "strip {} is in pieces",
            b.strips[s].id
        );
    }
    let corners = b
        .origin
        .iter()
        .filter(|o| o.polygon == u32::MAX && o.strip.is_none())
        .count();
    assert!(corners > 0, "no corner patches");
}

#[test]
fn strip_names_survive_moving_a_source() {
    // The post through a plate: two strips, 4-9-0 below and 4-9-1 above.
    let inputs = vec![
        input(
            4,
            corpus::boxed([0., 0., 0.], [2., 0.4, 2.], [8, 2, 8], false),
        ),
        input(9, corpus::cylinder([0., 0.4, 0.], 0.5, 1.0, 16, 4)),
    ];
    let mut moved = inputs.clone();
    for p in &mut moved[1].mesh.vertices {
        p.x += 0.01;
    }
    // The lowest point of each strip's polygons, by the strip's id.
    let low_by_id = |b: &operandi_core::meshblend::Blend| {
        let per = polygons_per_strip(b);
        let mut out: Vec<(String, f64)> = per
            .iter()
            .enumerate()
            .map(|(s, list)| {
                let low = list
                    .iter()
                    .flat_map(|&f| b.mesh.faces[f].vertices.iter())
                    .map(|&v| b.mesh.vertices[v as usize].y)
                    .fold(f64::INFINITY, f64::min);
                (b.strips[s].id.clone(), low)
            })
            .collect();
        out.sort_by(|x, y| x.0.cmp(&y.0));
        out
    };
    let before = low_by_id(&evaluate(&recipe(&[4, 9], 0.05), &inputs).unwrap());
    let after = low_by_id(&evaluate(&recipe(&[4, 9], 0.05), &moved).unwrap());
    assert_eq!(before.len(), 2);
    for ((id0, y0), (id1, y1)) in before.iter().zip(&after) {
        assert_eq!(id0, id1);
        assert!((y0 - y1).abs() < 1e-6, "{id0} moved from y {y0} to {y1}");
    }
    // 4-9-0 is the lower join (ST-07 numbers from the lowest point).
    assert!(before[0].1 < before[1].1, "{before:?}");
}

#[test]
fn strip_names_hold_in_every_output_mode() {
    for output in 1..=5 {
        let mut r = recipe(&[1, 2], 0.1);
        r.output = output;
        let b = evaluate(&r, &two_boxes()).unwrap();
        let per = polygons_per_strip(&b);
        assert_eq!(per.len(), 1, "output {output}");
        assert_eq!(per[0].len(), strips(&b), "output {output}");
    }
    let mut draft = recipe(&[1, 2], 0.1);
    draft.output = 0;
    let b = evaluate(&draft, &two_boxes()).unwrap();
    assert!(b.origin.iter().all(|o| o.strip.is_none()));
    let sharp = evaluate(&recipe(&[1, 2], 0.), &two_boxes()).unwrap();
    assert!(sharp.origin.iter().all(|o| o.strip.is_none()));
}

fn three_boxes() -> Vec<Input> {
    vec![
        input(1, smooth(corpus::boxed([0.; 3], [1.; 3], [2; 3], false))),
        input(
            2,
            smooth(corpus::boxed([0.6, 0.3, 0.], [1., 0.6, 0.6], [2; 3], false)),
        ),
        input(
            3,
            smooth(corpus::boxed([0., 0.3, 0.6], [0.6, 0.6, 1.], [2; 3], false)),
        ),
    ]
}

fn tapered(id: &str, start: f64, end: f64) -> operandi_core::meshblend::recipe::StripOverride {
    operandi_core::meshblend::recipe::StripOverride {
        taper: true,
        start_width: Some(start),
        end_width: Some(end),
        ..operandi_core::meshblend::recipe::StripOverride::new(id)
    }
}

fn closest_on_segment(p: glam::DVec3, a: glam::DVec3, b: glam::DVec3) -> glam::DVec3 {
    let ab = b - a;
    let t = if ab.length_squared() > 0. {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.)
    } else {
        0.
    };
    a + ab * t
}

/// #115: for strip `s` of `b`, each band edge point (a point its polygons
/// share with the surface) as (distance from the strip's Start end along
/// the join, distance to the join). The join is read off `sharp` (the
/// same sources with no strips): its edges between the strip's two items.
fn band_edge_widths(
    b: &operandi_core::meshblend::Blend,
    sharp: &operandi_core::meshblend::Blend,
    s: usize,
) -> Vec<(f64, f64)> {
    use std::collections::{HashMap, HashSet};
    let info = &b.strips[s];
    let mut owner: HashMap<(u32, u32), u64> = HashMap::new();
    for (f, o) in sharp.mesh.faces.iter().zip(&sharp.origin) {
        let v = &f.vertices;
        for k in 0..v.len() {
            owner.insert((v[k], v[(k + 1) % v.len()]), o.item);
        }
    }
    let pair = info.items;
    let join: Vec<(glam::DVec3, glam::DVec3)> = owner
        .iter()
        .filter(|((x, y), it)| {
            owner
                .get(&(*y, *x))
                .is_some_and(|o| (**it, *o) == pair || (*o, **it) == pair)
                && x < y
        })
        .map(|((x, y), _)| {
            (
                sharp.mesh.vertices[*x as usize],
                sharp.mesh.vertices[*y as usize],
            )
        })
        .collect();
    assert!(!join.is_empty(), "no join for {}", info.id);
    let start = info.start.expect("an open strip has a Start end");
    let mut strip_pts = HashSet::new();
    let mut surface_pts = HashSet::new();
    for (f, o) in b.mesh.faces.iter().zip(&b.origin) {
        if o.strip == Some(s as u32) {
            strip_pts.extend(f.vertices.iter().copied());
        } else if o.polygon != u32::MAX {
            surface_pts.extend(f.vertices.iter().copied());
        }
    }
    strip_pts
        .intersection(&surface_pts)
        .map(|&v| {
            let p = b.mesh.vertices[v as usize];
            let foot = join
                .iter()
                .map(|&(a, z)| closest_on_segment(p, a, z))
                .min_by(|x, y| x.distance(p).total_cmp(&y.distance(p)))
                .unwrap();
            (foot.distance(start), foot.distance(p))
        })
        .collect()
}

/// Median of the band widths in `pts` (along, width) whose `along` lies in
/// `lo..hi` of the longest `along`.
fn median_width(pts: &[(f64, f64)], lo: f64, hi: f64) -> f64 {
    let far = pts.iter().map(|p| p.0).fold(0., f64::max);
    let mut w: Vec<f64> = pts
        .iter()
        .filter(|p| p.0 >= lo * far && p.0 <= hi * far)
        .map(|p| p.1)
        .collect();
    assert!(w.len() >= 3, "too few band points between {lo} and {hi}");
    w.sort_by(f64::total_cmp);
    w[w.len() / 2]
}

#[test]
fn a_tapered_strip_runs_from_start_width_to_end_width() {
    let inputs = three_boxes();
    let sharp = evaluate(&recipe(&[1, 2, 3], 0.), &inputs).unwrap();
    let base = evaluate(&recipe(&[1, 2, 3], 0.05), &inputs).unwrap();
    // The longest strip: most room to measure along.
    let s = (0..base.strips.len())
        .max_by(|&x, &y| base.strips[x].length.total_cmp(&base.strips[y].length))
        .unwrap();
    let id = base.strips[s].id.clone();
    let mut r = recipe(&[1, 2, 3], 0.05);
    r.strips.push(tapered(&id, 0.02, 0.08));
    let b = evaluate(&r, &inputs).unwrap();
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    let report = check::st10(&b.mesh, 0.02, None);
    assert!(report.passes(), "{:?}", report.failures());
    assert_eq!(b.strips[s].id, id);
    let pts = band_edge_widths(&b, &sharp, s);
    // Away from the corner patches at the very ends, the width follows
    // the line from 0.02 to 0.08.
    let near = median_width(&pts, 0.1, 0.3);
    let far = median_width(&pts, 0.7, 0.9);
    assert!((0.02..0.045).contains(&near), "start end {near}");
    assert!((0.055..0.08).contains(&far), "far end {far}");
    // Swapping the widths tapers the other way.
    r.strips[0] = tapered(&id, 0.08, 0.02);
    let swapped = band_edge_widths(&evaluate(&r, &inputs).unwrap(), &sharp, s);
    assert!(median_width(&swapped, 0.1, 0.3) > median_width(&swapped, 0.7, 0.9));
}

#[test]
fn a_tapered_build_repeats_byte_for_byte() {
    let inputs = three_boxes();
    let base = evaluate(&recipe(&[1, 2, 3], 0.05), &inputs).unwrap();
    let mut r = recipe(&[1, 2, 3], 0.05);
    for s in &base.strips {
        r.strips.push(tapered(&s.id, 0.03, 0.07));
    }
    let a = evaluate(&r, &inputs).unwrap();
    let again = evaluate(&r, &inputs).unwrap();
    assert_eq!(check::fingerprint(&a.mesh), check::fingerprint(&again.mesh));
    assert_eq!(a.mesh.vertices, again.mesh.vertices);
    // The same sources listed in another order (ST-09).
    let mut flipped = inputs.clone();
    flipped.reverse();
    let other = evaluate(&r, &flipped).unwrap();
    assert_eq!(check::fingerprint(&a.mesh), check::fingerprint(&other.mesh));
    assert!(check::st10(&a.mesh, 0.03, None).passes());
    // Every tapered strip still meets its corner patches (B-7): one shell,
    // no open edges.
    assert_eq!(check::st10(&a.mesh, 0.03, None).shells, 1);
}

#[test]
fn a_ring_has_no_start_and_ignores_taper() {
    // Two overlapping boxes meet along one closed join.
    let base = evaluate(&recipe(&[1, 2], 0.1), &two_boxes()).unwrap();
    assert_eq!(base.strips.len(), 1);
    assert_eq!(base.strips[0].start, None);
    let mut r = recipe(&[1, 2], 0.1);
    r.strips.push(tapered(&base.strips[0].id, 0.02, 0.2));
    let t = evaluate(&r, &two_boxes()).unwrap();
    assert_eq!(check::fingerprint(&t.mesh), check::fingerprint(&base.mesh));
}

#[test]
fn a_too_wide_taper_is_narrowed_with_a_note() {
    // B-8: an End Width that can't fit narrows the strips with the usual
    // note; the shape stays closed.
    let inputs = three_boxes();
    let base = evaluate(&recipe(&[1, 2, 3], 0.05), &inputs).unwrap();
    let mut r = recipe(&[1, 2, 3], 0.05);
    r.strips.push(tapered(&base.strips[0].id, 0.05, 0.5));
    let b = evaluate(&r, &inputs).unwrap();
    let report = check::st10(&b.mesh, 0.05, None);
    assert!(report.open_edges + report.bad_edges == 0, "{report:?}");
    assert!(
        b.notes
            .iter()
            .any(|n| n.text.contains("limited") || n.problem),
        "{:?}",
        b.notes
    );
}

/// A leaning bar that lies in a slab's top at a shallow angle:
/// its strips fold back over the shape, which passes ST-10. The result says
/// so instead of nothing (AI skills testing, second findings list).
#[test]
fn strips_that_fold_over_the_shape_say_so() {
    let corners = |points: [[f64; 3]; 8]| {
        let mut m = corpus::boxed([0.; 3], [1.; 3], [1; 3], false);
        // Cube corners in the order x, y, z, whatever order the cube has.
        for v in &mut m.vertices {
            let i = usize::from(v.x > 0.) * 4 + usize::from(v.y > 0.) * 2 + usize::from(v.z > 0.);
            *v = points[i].into();
        }
        m
    };
    let (x, y, z) = (0.594, 0.718, 0.849);
    let slab = corners([
        [-x, -y, -z],
        [-x, -y, z],
        [-x, y, -z],
        [-x, y, z],
        [x, -y, -z],
        [x, -y, z],
        [x, y, -z],
        [x, y, z],
    ]);
    let bar = corners([
        [-0.302, 0.697, -0.773],
        [-0.08, 0.313, -0.646],
        [-0.302, 1.327, 1.125],
        [-0.08, 0.943, 1.253],
        [0.006, 0.857, -0.826],
        [0.228, 0.473, -0.699],
        [0.006, 1.487, 1.072],
        [0.228, 1.103, 1.2],
    ]);
    let b = evaluate(&recipe(&[1, 2], 0.05), &[input(1, slab), input(2, bar)]).unwrap();
    assert!(strips(&b) > 0);
    let note = b.notes.iter().find(|n| n.text.contains("fold over"));
    assert!(note.is_some_and(|n| n.problem), "{:?}", b.notes);
}
