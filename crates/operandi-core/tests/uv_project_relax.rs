//! The UV tab's live tools (BEHAVIOR-UV-TOOLS §2–4, UVS-1 §1, §1.5, §3):
//! Project (UVT-10..18, acceptance UVT-A01..A03), Project from View
//! (UVT-19), UV Unwrap as a tool, UV Relax and Unwrap & Relax. They write
//! UVs only (UVT-06) and are one undo step per session (UVT-07).
use glam::{DMat4, DVec2, DVec3};
use operandi_core::uv_project::{ProjectionKind, ViewFrame};
use operandi_core::uv_relax::{RelaxBoundary, RelaxMode};
use operandi_core::uv_tools::{Axis3, UnwrapSolver};
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn editor_with(mesh: Mesh, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(mode)).unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn uvs(e: &Editor, map: &str) -> Vec<Vec<DVec2>> {
    mesh(e).uv_maps[map]
        .iter()
        .map(|r| r.iter().map(|p| p.unwrap()).collect())
        .collect()
}

fn near(a: DVec2, b: DVec2) -> bool {
    (a - b).length() < 1e-9
}

/// Start `tool`, change its parameters with `edit`, preview, drop.
fn run(e: &mut Editor, tool: Tool, edit: impl FnOnce(&mut Parameters)) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    edit(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

/// A flat grid in XZ, `nx` × `nz` quads of size `w` × `d`.
fn grid(nx: u32, nz: u32, w: f64, d: f64) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=nz {
        for i in 0..=nx {
            m.vertices.push(DVec3::new(
                w * i as f64 / nx as f64,
                0.,
                d * j as f64 / nz as f64,
            ));
        }
    }
    for j in 0..nz {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            m.faces.push(face(&[a, a + nx + 1, a + nx + 2, a + 1]));
        }
    }
    m
}

/// A 12-sided open tube about Y, 1 high.
fn tube() -> Mesh {
    let n = 12u32;
    let mut m = Mesh::default();
    for y in 0..2 {
        for i in 0..n {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            m.vertices.push(DVec3::new(a.cos(), y as f64, a.sin()));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.faces.push(face(&[i, j, j + n, i + n]));
    }
    m
}

#[test]
fn uvt_330_project_starts_with_the_specified_fields() {
    let mut e = editor_with(grid(1, 1, 2., 1.), Mode::Polygon);
    e.dispatch(Command::Activate(Tool::UvProject)).unwrap();
    let o = &e.session.live.as_ref().unwrap().params.uv_project;
    assert_eq!(o.kind, ProjectionKind::Planar);
    assert_eq!(o.axis, Axis3::Y);
    assert!(!o.manual);
    assert_eq!(o.seam_angle, 0.);
    assert_eq!(o.atlas.relative_gap, 0.2);
    assert!(o.atlas.orientation);
    assert_eq!(o.atlas.segments, 6);
    assert_eq!(o.atlas.iterations, 2);
    assert_eq!(
        ProjectionKind::ALL.map(ProjectionKind::label),
        [
            "Planar",
            "Cylindrical",
            "Spherical",
            "Atlas",
            "Barycentric",
            "Atlas 2",
            "Cubic"
        ]
    );
    assert_eq!(
        mesh(&e).attributes.current_uv_map.as_deref(),
        Some("Texture")
    );
}

#[test]
fn uvt_332_project_directions_match_the_ground_quad_and_unit_cube() {
    let mut plane = editor_with(grid(1, 1, 2., 1.), Mode::Polygon);
    run(&mut plane, Tool::UvProject, |_| {});
    let row = &uvs(&plane, "Texture")[0];
    // This checks the directions independently of the fit (UVT-331).
    assert!(near(row[0], DVec2::ZERO));
    assert!(row[1].y > row[0].y);
    assert!(row[2].x > row[1].x);
    assert!(near(row[2], DVec2::new(row[3].x, row[1].y)));
    assert!(near(row[1], DVec2::new(row[0].x, row[2].y)));
    assert!(near(row[3], DVec2::new(row[2].x, row[0].y)));

    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::ONE, [1; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Polygon);
    for kind in [ProjectionKind::Cylindrical, ProjectionKind::Spherical] {
        run(&mut e, Tool::UvProject, |p| p.uv_project.kind = kind);
        for (face, row) in uvs(&e, "Texture").iter().enumerate() {
            let normal = mesh(&e).normal(face);
            let lo = row.iter().fold(DVec2::MAX, |lo, &uv| lo.min(uv));
            let hi = row.iter().fold(DVec2::MIN, |hi, &uv| hi.max(uv));
            if normal.y.abs() > 0.5 {
                if kind == ProjectionKind::Cylindrical {
                    let cap = if normal.y > 0. { 1. } else { 0. };
                    assert!((lo.y - cap).abs() < 1e-9 && (hi.y - cap).abs() < 1e-9);
                }
                continue;
            }
            let (min_u, max_u) = if normal.z < -0.5 {
                (-0.125, 0.125)
            } else if normal.x < -0.5 {
                (0.125, 0.375)
            } else if normal.z > 0.5 {
                (0.375, 0.625)
            } else {
                (0.625, 0.875)
            };
            assert!((lo.x - min_u).abs() < 1e-9 && (hi.x - max_u).abs() < 1e-9);
            let (min_v, max_v) = if kind == ProjectionKind::Cylindrical {
                (0., 1.)
            } else {
                (0.304087, 0.695913)
            };
            assert!((lo.y - min_v).abs() < 1e-6 && (hi.y - max_v).abs() < 1e-6);
        }
    }
}

#[test]
fn uv_project_preview_cancel_commit_and_reopen_agree() {
    // UIC-77: Project starts live from the selection.
    let mut e = editor_with(grid(1, 1, 2., 1.), Mode::Polygon);
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::UvProject)).unwrap();
    let mut invalid = e.session.live.as_ref().unwrap().params.clone();
    invalid.uv_project.size = DVec3::ZERO;
    let preview = e.scene.clone();
    assert_ne!(preview, before);
    assert!(e.dispatch(Command::Preview(invalid)).is_err());
    assert_eq!(e.scene, preview);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);

    e.dispatch(Command::Activate(Tool::UvProject)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let saved_uvs = mesh(&e).uv_maps.clone();
    assert_eq!(saved_uvs, preview.active().unwrap().mesh.uv_maps);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(mesh(&e).uv_maps, saved_uvs);
    let reopened = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(reopened.active().unwrap().mesh.uv_maps, saved_uvs);
}

#[test]
/// UVT-331 (uv-tools-parity-2026-12-07) replaces the old keep-aspect fit
/// (UVT-Q09): Automatic stretches each UV axis on its own.
fn uvt_a01_planar_y_automatic_fills_the_tile_per_axis() {
    let mut e = editor_with(grid(2, 1, 2., 1.), Mode::Polygon);
    let points = mesh(&e).vertices.clone();
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Planar;
        p.uv_project.axis = Axis3::Y;
    });
    let all: Vec<DVec2> = uvs(&e, "Texture").into_iter().flatten().collect();
    let lo = all.iter().fold(DVec2::MAX, |a, &b| a.min(b));
    let hi = all.iter().fold(DVec2::MIN, |a, &b| a.max(b));
    assert!(near(lo, DVec2::ZERO), "{lo}");
    assert!(near(hi, DVec2::ONE), "each axis fills 0..1: {hi}");
    assert_eq!(mesh(&e).vertices, points, "UVT-06");
    assert_eq!(
        mesh(&e).attributes.current_uv_map.as_deref(),
        Some("Texture"),
        "UVT-01: the map is made and selected"
    );
}

#[test]
fn uvt_a02_barycentric_gives_every_cube_face_the_whole_tile() {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [1; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Barycentric
    });
    for row in uvs(&e, "Texture") {
        let mut corners: Vec<(i64, i64)> = row
            .iter()
            .map(|p| ((p.x * 10.).round() as i64, (p.y * 10.).round() as i64))
            .collect();
        corners.sort();
        assert_eq!(corners, vec![(0, 0), (0, 10), (10, 0), (10, 10)]);
    }
}

#[test]
fn uvt_333_barycentric_quad_takes_all_four_tile_corners() {
    let mut e = editor_with(grid(1, 1, 2., 1.), Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Barycentric
    });
    assert_eq!(
        uvs(&e, "Texture")[0],
        [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y]
    );
}

#[test]
fn uvt_a03_cylindrical_y_goes_once_round_with_one_seam() {
    let mut e = editor_with(tube(), Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Cylindrical;
        p.uv_project.axis = Axis3::Y;
    });
    let rows = uvs(&e, "Texture");
    let mut widest: f64 = 0.;
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for row in &rows {
        let (a, b) = row
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
        widest = widest.max(b - a);
        lo = lo.min(a);
        hi = hi.max(b);
    }
    assert!(
        widest <= 1. / 12. + 1e-9,
        "no polygon spans the seam: {widest}"
    );
    assert!(
        (lo + 1. / 12.).abs() < 1e-9 && (hi - 11. / 12.).abs() < 1e-9,
        "once round: {lo}..{hi}"
    );
    // V runs along the axis: 0 at the bottom ring, 1 at the top.
    for row in &rows {
        for (c, p) in row.iter().enumerate() {
            let want = if c < 2 { 0. } else { 1. };
            assert!((p.y - want).abs() < 1e-9, "{row:?}");
        }
    }
}

#[test]
fn uvt10_only_the_selected_polygons_get_new_uvs_and_undo_restores() {
    let mut m = grid(2, 1, 2., 1.);
    let old = vec![
        vec![Some(DVec2::new(0.1, 0.1)); 4],
        vec![Some(DVec2::new(0.9, 0.9)); 4],
    ];
    m.uv_maps.insert("Texture".into(), old.clone());
    let mut e = editor_with(m, Mode::Polygon);
    e.scene.selection.faces = vec![0].into();
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Barycentric
    });
    let after = &mesh(&e).uv_maps["Texture"];
    assert_ne!(after[0], old[0]);
    assert_eq!(after[1], old[1], "the unselected polygon keeps its UVs");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).uv_maps["Texture"], old, "one undo step");
}

#[test]
fn uvt14_cubic_lays_each_side_flat_without_mirroring() {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [1; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Cubic
    });
    let m = mesh(&e);
    for (f, row) in uvs(&e, "Texture").iter().enumerate() {
        // Every side is a full square and none is mirrored: counter-clockwise
        // seen from outside stays counter-clockwise in UV.
        let area: f64 = (0..row.len())
            .map(|i| row[i].perp_dot(row[(i + 1) % row.len()]))
            .sum::<f64>()
            / 2.;
        assert!(
            (area - 1.).abs() < 1e-9,
            "face {f} ({:?}): area {area}",
            m.normal(f)
        );
    }
}

#[test]
fn manual_planar_maps_size_onto_the_tile_about_center() {
    let mut e = editor_with(grid(1, 1, 1., 1.), Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.manual = true;
        p.uv_project.size = DVec3::splat(2.);
        p.uv_project.center = DVec3::ZERO;
    });
    // Point (1, 0, 1): U = x, V = z, a 2 m frame about 0.
    let rows = uvs(&e, "Texture");
    assert!(rows[0].iter().any(|p| near(*p, DVec2::ONE)), "{rows:?}");
    assert!(rows[0].iter().any(|p| near(*p, DVec2::new(0.5, 0.5))));
}

#[test]
fn uvt19_project_from_view_waits_for_a_click_then_writes_screen_positions() {
    let mut e = editor_with(grid(1, 1, 1., 1.), Mode::Polygon);
    e.dispatch(Command::Activate(Tool::UvViewProject)).unwrap();
    assert!(mesh(&e).uv_maps.is_empty(), "nothing before the click");
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    // Looking straight down -Y from above (orthographic): screen x = world
    // x, screen y = world -z.
    let rows = [
        glam::DVec4::new(1., 0., 0., 0.),
        glam::DVec4::new(0., 0., -1., 0.),
        glam::DVec4::new(0., -1., 0., 0.),
        glam::DVec4::new(0., 0., 0., 1.),
    ];
    p.uv_view_project.view = Some(ViewFrame {
        matrix: DMat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose(),
        eye: None,
        forward: -DVec3::Y,
    });
    p.uv_view_project.auto_scale = false;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    let rows = uvs(&e, "Texture");
    // World (1, 0, 1) is screen (1, -1): UV (1, 0).
    assert!(
        rows[0].iter().any(|q| near(*q, DVec2::new(1., 0.))),
        "{rows:?}"
    );
    // Hidden Face: the quad faces -Y (wound away from the eye): dropped.
    p.uv_view_project.hidden_face = true;
    let normal = mesh(&e).normal(0);
    let r = e.dispatch(Command::Preview(p));
    if normal.y > 0. {
        assert!(r.is_ok(), "it faces the eye above");
    } else {
        assert!(r.is_err(), "every polygon faces away");
    }
}

/// A 4 × 4 grid with UVs (x, z) / 4 and one middle UV pulled out of place.
fn crumpled() -> Mesh {
    let mut m = grid(4, 4, 4., 4.);
    let rows = m
        .faces
        .iter()
        .map(|f| {
            f.vertices
                .iter()
                .map(|&v| {
                    let p = m.vertices[v as usize];
                    let mut q = DVec2::new(p.x / 4., p.z / 4.);
                    if v == 12 {
                        q += DVec2::new(0.2, 0.15);
                    }
                    Some(q)
                })
                .collect()
        })
        .collect();
    m.uv_maps.insert("Texture".into(), rows);
    m
}

fn uv_of(e: &Editor, point: u32) -> DVec2 {
    let m = mesh(e);
    for (f, face) in m.faces.iter().enumerate() {
        if let Some(c) = face.vertices.iter().position(|&v| v == point) {
            return m.uv_maps["Texture"][f][c].unwrap();
        }
    }
    panic!("point {point} not used")
}

#[test]
fn relax_iterations_zero_changes_nothing() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let before = uvs(&e, "Texture");
    run(&mut e, Tool::UvRelax, |p| p.uv_relax.iterations = 0);
    assert_eq!(uvs(&e, "Texture"), before);
}

#[test]
fn every_relax_mode_pulls_a_crumpled_uv_back_towards_its_place() {
    for mode in RelaxMode::ALL {
        let mut e = editor_with(crumpled(), Mode::Polygon);
        let points = mesh(&e).vertices.clone();
        let target = DVec2::new(0.5, 0.5);
        let start = uv_of(&e, 12).distance(target);
        run(&mut e, Tool::UvRelax, |p| {
            p.uv_relax.mode = mode;
            p.uv_relax.iterations = 30;
            p.uv_relax.boundary = RelaxBoundary::Locked;
        });
        let end = uv_of(&e, 12).distance(target);
        assert!(end < start * 0.5, "{mode:?}: {start} -> {end}");
        // Locked: the border stays exactly where it was (Spring has no
        // Boundary choice: it relaxes borders too).
        if mode != RelaxMode::Spring {
            assert!(near(uv_of(&e, 0), DVec2::ZERO), "{mode:?}");
            assert!(near(uv_of(&e, 24), DVec2::ONE), "{mode:?}");
        }
        assert_eq!(mesh(&e).vertices, points, "UVT-06");
    }
}

#[test]
fn relax_with_edge_selection_not_ignored_holds_that_island() {
    let mut e = editor_with(crumpled(), Mode::Edge);
    e.scene.selection.edges = vec![(0, 1)].into();
    let before = uvs(&e, "Texture");
    run(&mut e, Tool::UvRelax, |p| {
        p.uv_relax.iterations = 30;
        p.uv_relax.ignore_edge_selection = false;
    });
    assert_eq!(
        uvs(&e, "Texture"),
        before,
        "the only island holds a selected edge"
    );
}

#[test]
fn relax_follows_the_falloff_weights() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    // A linear falloff that is 0 at the crumpled point.
    let start = uv_of(&e, 12);
    // Across X from 0 to 2: one end weighs nothing; put it at point 12
    // (x = 2).
    let falloff = |a: f64, b: f64| {
        Falloff::Linear(LinearFalloff {
            start: DVec3::new(a, 0., 2.),
            end: DVec3::new(b, 0., 2.),
            ..Default::default()
        })
    };
    e.dispatch(Command::SpatialFalloff(Some(falloff(0., 2.))))
        .unwrap();
    let id = e.scene.active().unwrap().id;
    let w = e.active_falloff().unwrap().weights(&e.scene, id).unwrap();
    if w[12] > 0.5 {
        e.dispatch(Command::SpatialFalloff(Some(falloff(2., 0.))))
            .unwrap();
    }
    let w = e.active_falloff().unwrap().weights(&e.scene, id).unwrap();
    assert!(w[12].abs() < 1e-9, "{w:?}");
    run(&mut e, Tool::UvRelax, |p| {
        p.uv_relax.mode = RelaxMode::Spring;
        p.uv_relax.iterations = 30;
    });
    assert!(near(uv_of(&e, 12), start), "weight 0 keeps it");
}

#[test]
fn unwrap_tool_unwraps_live_and_is_one_undo_step() {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [1; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Edge);
    e.dispatch(Command::Activate(Tool::UvUnwrap)).unwrap();
    // Departure from UVS-1 §1 (Greg 2026-12-17, Jason OK): nothing is
    // solved until Apply, so a click on a heavy mesh never hangs.
    assert!(!mesh(&e).uv_maps.contains_key("Texture"));
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.uv_unwrap.offset_angle = 90.;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert!(!mesh(&e).uv_maps.contains_key("Texture"));
    p.uv_unwrap_applied = Some(p.uv_unwrap.clone());
    e.dispatch(Command::Preview(p)).unwrap();
    assert!(mesh(&e).uv_maps.contains_key("Texture"));
    e.dispatch(Command::Drop).unwrap();
    let all: Vec<DVec2> = uvs(&e, "Texture").into_iter().flatten().collect();
    assert!(
        all.iter()
            .all(|p| p.x >= -1e-9 && p.x <= 1. + 1e-9 && p.y >= -1e-9 && p.y <= 1. + 1e-9)
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(mesh(&e).uv_maps.is_empty());
}

#[test]
fn unwrap_tool_minimum_stretch_slim_unwraps_inside_the_tile() {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [2; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Edge);
    run(&mut e, Tool::UvUnwrap, |p| {
        p.uv_unwrap.method = UnwrapSolver::MinimumStretch;
        p.uv_unwrap.iterations = 5;
        p.uv_unwrap_applied = Some(p.uv_unwrap.clone());
    });
    let all: Vec<DVec2> = uvs(&e, "Texture").into_iter().flatten().collect();
    assert!(!all.is_empty());
    assert!(all.iter().all(|p| p.is_finite()
        && p.x >= -1e-9
        && p.x <= 1. + 1e-9
        && p.y >= -1e-9
        && p.y <= 1. + 1e-9));
}

#[test]
fn unwrap_and_relax_runs_both_halves() {
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [2; 3]).unwrap();
    cube.uv_maps.clear();
    let mut e = editor_with(cube, Mode::Edge);
    run(&mut e, Tool::UvPelt, |p| {
        p.uv_pelt.unwrap.iterations = 10;
        p.uv_pelt.relax.iterations = 5;
    });
    let after = uvs(&e, "Texture");
    // Relax off gives the plain unwrap; on, something else.
    let mut cube = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [2; 3]).unwrap();
    cube.uv_maps.clear();
    let mut plain = editor_with(cube, Mode::Edge);
    run(&mut plain, Tool::UvPelt, |p| {
        p.uv_pelt.unwrap.iterations = 10;
        p.uv_pelt.relax_on = false;
    });
    assert_ne!(after, uvs(&plain, "Texture"));
    assert!(after.iter().flatten().all(|p| p.is_finite()));
}

#[test]
fn relax_pins_hold_their_points_and_pull_the_map() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let pins = vec![
        operandi_core::uv_relax::UvPin {
            point: 0,
            at: DVec2::ZERO,
            to: DVec2::new(-0.2, 0.),
        },
        operandi_core::uv_relax::UvPin {
            point: 24,
            at: DVec2::ONE,
            to: DVec2::ONE,
        },
    ];
    run(&mut e, Tool::UvRelax, |p| {
        p.uv_relax.iterations = 10;
        p.uv_relax.interactive = true;
        p.uv_relax.pins = pins;
    });
    assert!(near(uv_of(&e, 0), DVec2::new(-0.2, 0.)), "the dragged pin");
    assert!(near(uv_of(&e, 24), DVec2::ONE), "the other pin stays");
    // The point next to the dragged pin followed it left.
    assert!(uv_of(&e, 1).x < 0.25 - 1e-3, "{}", uv_of(&e, 1));
}

#[test]
fn uvt_330_project_map_creation_and_world_space_take_effect_in_preview() {
    let mut input = grid(1, 1, 2., 1.);
    let existing = vec![vec![Some(DVec2::ZERO); 4]];
    input.uv_maps.insert("Existing".into(), existing.clone());
    input.attributes.current_uv_map = Some("Existing".into());
    let mut e = editor_with(input, Mode::Polygon);
    let item = e.scene.active_mut().unwrap();
    item.transform.rotation.y = std::f64::consts::FRAC_PI_2;

    e.dispatch(Command::Activate(Tool::UvProject)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    assert_eq!(params.uv_project.uv_map.as_deref(), Some("Texture"));
    assert!(params.uv_project.create_new_map);
    assert!(params.uv_project.world_space);
    assert_eq!(
        mesh(&e).attributes.current_uv_map.as_deref(),
        Some("Texture")
    );
    assert_eq!(mesh(&e).uv_maps["Existing"], existing);
    let world_row = &uvs(&e, "Texture")[0];
    assert!(near(world_row[0], DVec2::Y));
    assert!(near(world_row[1], DVec2::ONE));
    assert!(near(world_row[2], DVec2::X));
    assert!(near(world_row[3], DVec2::ZERO));

    params.uv_project.create_new_map = false;
    params.uv_project.world_space = false;
    e.dispatch(Command::Preview(params)).unwrap();
    assert!(!mesh(&e).uv_maps.contains_key("Texture"));
    assert_eq!(
        mesh(&e).attributes.current_uv_map.as_deref(),
        Some("Existing")
    );
    assert_eq!(
        uvs(&e, "Existing")[0],
        [DVec2::ZERO, DVec2::Y, DVec2::ONE, DVec2::X]
    );
}

#[test]
fn uvt_331_uv_project_automatic_planar_fills_both_axes() {
    // UVT-A31: a 2 by 1 quad in the XZ plane, in fixture corner order.
    let m = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X * 2., DVec3::new(2., 0., 1.), DVec3::Z],
        faces: vec![face(&[0, 1, 2, 3])].into(),
        ..Default::default()
    };
    let mut e = editor_with(m, Mode::Polygon);
    run(&mut e, Tool::UvProject, |_| {});
    assert_eq!(
        uvs(&e, "Texture")[0],
        [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y]
    );
}

#[test]
fn uvt_333_uv_project_barycentric_keeps_triangle_and_ngon_shape() {
    let triangle = [DVec3::ZERO, DVec3::X * 3., DVec3::Y];
    let tilt = DMat4::from_rotation_x(std::f64::consts::FRAC_PI_4);
    let pentagon = (0..5).map(|i| {
        let a = std::f64::consts::TAU * f64::from(i) / 5.;
        tilt.transform_point3(DVec3::new(-a.sin(), a.cos(), 0.)) + DVec3::splat(4.)
    });
    let m = Mesh {
        vertices: triangle.into_iter().chain(pentagon).collect(),
        faces: vec![face(&[0, 1, 2]), face(&[3, 4, 5, 6, 7])].into(),
        ..Default::default()
    };
    let mut e = editor_with(m, Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Barycentric;
    });
    let rows = uvs(&e, "Texture");
    // UVT-Q33: the known requirements are shape and containment in the tile.
    let [a, b, c] = rows[0][..] else {
        panic!("Expected three triangle corners");
    };
    let long = b - a;
    let short = c - a;
    assert!((long.dot(short)).abs() < 1e-9);
    assert!((long.length() / short.length() - 3.).abs() < 1e-9);
    assert!(
        rows[0]
            .iter()
            .all(|p| (0. ..=1.).contains(&p.x) && (0. ..=1.).contains(&p.y))
    );

    // UVT-A35: a regular pentagon starts at the top of the inscribed circle.
    assert!(near(rows[1][0], DVec2::new(0.5, 1.)));
    for p in &rows[1] {
        assert!(((p - DVec2::splat(0.5)).length() - 0.5).abs() < 1e-9);
    }
}

#[test]
fn uvt_334_uv_project_cubic_uses_one_box_for_every_direction() {
    // UVT-A36: two +Y quads and one +X quad.
    let m = Mesh {
        vertices: vec![
            DVec3::ZERO,
            DVec3::Z,
            DVec3::new(1., 0., 1.),
            DVec3::X,
            DVec3::new(3., 0., 0.),
            DVec3::new(3., 0., 0.5),
            DVec3::new(5., 0., 0.5),
            DVec3::new(5., 0., 0.),
            DVec3::new(6., 0., 1.),
            DVec3::new(6., 0., 0.),
            DVec3::new(6., 1., 0.),
            DVec3::new(6., 1., 1.),
        ],
        faces: vec![
            face(&[0, 1, 2, 3]),
            face(&[4, 5, 6, 7]),
            face(&[8, 9, 10, 11]),
        ]
        .into(),
        ..Default::default()
    };
    let mut e = editor_with(m, Mode::Polygon);
    run(&mut e, Tool::UvProject, |p| {
        p.uv_project.kind = ProjectionKind::Cubic;
    });
    let rows = uvs(&e, "Texture");
    let expected = [
        [
            DVec2::X,
            DVec2::ONE,
            DVec2::new(5. / 6., 1.),
            DVec2::new(5. / 6., 0.),
        ],
        [
            DVec2::new(0.5, 0.),
            DVec2::splat(0.5),
            DVec2::new(1. / 6., 0.5),
            DVec2::new(1. / 6., 0.),
        ],
        [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y],
    ];
    for (actual, expected) in rows.into_iter().zip(expected) {
        for (a, b) in actual.into_iter().zip(expected) {
            assert!(near(a, b), "{a} should be {b}");
        }
    }
}

#[test]
fn uv_project_rejects_an_empty_mesh_or_invalid_polygon_selection() {
    for (input, selected) in [(Mesh::default(), vec![]), (grid(1, 1, 1., 1.), vec![99])] {
        let mut e = editor_with(input, Mode::Polygon);
        e.scene.selection.faces = selected.into();
        let before = e.scene.clone();
        assert!(e.dispatch(Command::Activate(Tool::UvProject)).is_err());
        assert_eq!(e.scene, before);
    }
}

fn relax_params(e: &Editor) -> Parameters {
    e.session.live.as_ref().unwrap().params.clone()
}

fn preview_relax(e: &mut Editor, edit: impl FnOnce(&mut Parameters)) {
    let mut p = relax_params(e);
    edit(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
}

#[test]
fn uv_relax_fields_start_at_spec_defaults() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    let p = relax_params(&e);
    assert_eq!(p.uv_relax.mode, RelaxMode::Conformal);
    assert_eq!(p.uv_relax.iterations, 0);
    assert_eq!(p.uv_relax.boundary, RelaxBoundary::Smooth);
    assert_eq!(p.uv_relax.area_weight, 0.1);
    assert!(p.uv_relax.ignore_edge_selection);
    assert_eq!(p.relax_session, Default::default());
    assert_eq!(p.uv_box.offset, DVec2::ZERO);
    assert_eq!(p.uv_box.scale, DVec2::ONE);
    assert_eq!(p.uv_box.pivot, Some(DVec2::splat(0.5)));
    assert_eq!(p.uv_box.angle, 0.);
}

#[test]
fn uv_relax_pause_holds_the_preview_until_resumed() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let original = uvs(&e, "Texture");
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    preview_relax(&mut e, |p| {
        p.uv_relax.interactive = true;
        p.uv_relax.iterations = 10;
    });
    let solved = uvs(&e, "Texture");
    assert_ne!(solved, original);
    let pin = uv_relax::UvPin {
        point: 0,
        at: DVec2::ZERO,
        to: DVec2::new(-0.2, 0.),
    };
    preview_relax(&mut e, |p| p.relax_session.pause = true);
    preview_relax(&mut e, |p| p.uv_relax.pins.push(pin));
    assert_eq!(uvs(&e, "Texture"), solved);
    preview_relax(&mut e, |p| p.relax_session.pause = false);
    assert!(near(uv_of(&e, 0), pin.to));
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(uvs(&e, "Texture"), original);
}

#[test]
fn uv_relax_save_constraints_rebases_pins_after_drop_and_cancel_keeps_them() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let pin = uv_relax::UvPin {
        point: 0,
        at: DVec2::ZERO,
        to: DVec2::new(-0.2, 0.),
    };
    run(&mut e, Tool::UvRelax, |p| {
        p.uv_relax.interactive = true;
        p.uv_relax.iterations = 10;
        p.uv_relax.pins.push(pin);
        p.relax_session.save_constraints = true;
    });
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    let expected = [uv_relax::UvPin { at: pin.to, ..pin }];
    assert_eq!(relax_params(&e).uv_relax.pins, expected);
    preview_relax(&mut e, |p| p.uv_relax.pins.clear());
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    assert_eq!(relax_params(&e).uv_relax.pins, expected);
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    assert!(relax_params(&e).uv_relax.pins.is_empty());
}

#[test]
fn uv_relax_symmetry_uses_the_shared_layer_and_updates_the_preview() {
    use uv_edit::UvAxis;
    use uv_symmetry::UvSymmetry;
    let mut e = editor_with(crumpled(), Mode::Polygon);
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    preview_relax(&mut e, |p| {
        p.uv_relax.interactive = true;
        p.uv_relax.iterations = 10;
        p.uv_relax.pins.push(uv_relax::UvPin {
            point: 0,
            at: DVec2::ZERO,
            to: DVec2::new(-0.7, -0.8),
        });
    });
    let off = uvs(&e, "Texture");
    for (axis, partner) in [(UvAxis::U, 4), (UvAxis::V, 20)] {
        let setting = UvSymmetry {
            axis: Some(axis),
            ..Default::default()
        };
        e.dispatch(Command::UvSymmetry(setting)).unwrap();
        assert_eq!(relax_params(&e).relax_session.symmetry, setting);
        assert_eq!(e.uv_symmetry, setting);
        assert!(near(uv_of(&e, partner), setting.mirror(uv_of(&e, 0))));
    }
    e.dispatch(Command::UvSymmetry(UvSymmetry::default()))
        .unwrap();
    assert_eq!(uvs(&e, "Texture"), off);
}

#[test]
fn uv_relax_show_transform_handles_exposes_the_relaxed_bounds() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let before = uvs(&e, "Texture");
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    assert!(e.relax_transform_bounds().is_none());
    preview_relax(&mut e, |p| p.relax_session.show_handles = true);
    assert_eq!(e.relax_transform_bounds(), Some((DVec2::ZERO, DVec2::ONE)));
    assert_eq!(uvs(&e, "Texture"), before);
    preview_relax(&mut e, |p| p.relax_session.show_handles = false);
    assert!(e.relax_transform_bounds().is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.relax_transform_bounds(), Some((DVec2::ZERO, DVec2::ONE)));
    e.dispatch(Command::Redo).unwrap();
    assert!(e.relax_transform_bounds().is_none());
}

fn check_relax_transform(edit: impl FnOnce(&mut uv_box::BoxTransform), expected: DVec2) {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    let original = uvs(&e, "Texture");
    let vertices = mesh(&e).vertices.clone();
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    preview_relax(&mut e, |p| {
        p.relax_session.show_handles = true;
        edit(&mut p.uv_box);
    });
    assert!(near(uv_of(&e, 0), expected));
    assert_eq!(mesh(&e).vertices, vertices);
    let preview = uvs(&e, "Texture");
    // Releasing a borrowed handle does not split the Relax undo step.
    let mark = e.history_mark();
    e.dispatch(Command::CommitTransformStep).unwrap();
    assert_eq!(e.history_mark(), mark);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(uvs(&e, "Texture"), preview);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(uvs(&e, "Texture"), original);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(uvs(&e, "Texture"), preview);
    let reopened = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(reopened.active().unwrap().mesh.uv_maps, mesh(&e).uv_maps,);
}

#[test]
fn uv_relax_offset_u() {
    check_relax_transform(|b| b.offset.x = 0.25, DVec2::new(0.25, 0.));
}

#[test]
fn uv_relax_offset_v() {
    check_relax_transform(|b| b.offset.y = 0.25, DVec2::new(0., 0.25));
}

#[test]
fn uv_relax_scale_u() {
    check_relax_transform(|b| b.scale.x = 2., DVec2::new(-0.5, 0.));
}

#[test]
fn uv_relax_scale_v() {
    check_relax_transform(|b| b.scale.y = 2., DVec2::new(0., -0.5));
}

#[test]
fn uv_relax_pivot_u() {
    check_relax_transform(
        |b| {
            b.pivot.as_mut().unwrap().x = 0.25;
            b.scale.x = 2.;
        },
        DVec2::new(-0.25, 0.),
    );
}

#[test]
fn uv_relax_pivot_v() {
    check_relax_transform(
        |b| {
            b.pivot.as_mut().unwrap().y = 0.25;
            b.scale.y = 2.;
        },
        DVec2::new(0., -0.25),
    );
}

#[test]
fn uv_relax_angle() {
    check_relax_transform(|b| b.angle = 90., DVec2::new(1., 0.));
}

#[test]
fn uv_relax_handles_keep_hidden_corners_and_split_their_shared_owner() {
    let mut authored = crumpled();
    authored.attributes.uv_records.insert(
        "Texture".into(),
        authored
            .faces
            .iter()
            .map(|f| f.vertices.iter().copied().map(Some).collect())
            .collect(),
    );
    let mut e = editor_with(authored, Mode::Polygon);
    e.scene
        .active_mut()
        .unwrap()
        .elements
        .hidden
        .faces
        .insert(0);
    let hidden = uvs(&e, "Texture")[0].clone();
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    preview_relax(&mut e, |p| {
        p.relax_session.show_handles = true;
        p.uv_box.offset.x = 0.25;
    });
    assert_eq!(uvs(&e, "Texture")[0], hidden);
    assert_ne!(
        mesh(&e).attributes.uv_records["Texture"][0][3],
        mesh(&e).attributes.uv_records["Texture"][1][0],
    );
    mesh(&e).validate().unwrap();
}

#[test]
fn uv_relax_pin_drag_tracks_the_pointer_with_scaled_and_rotated_handles() {
    let mut e = editor_with(crumpled(), Mode::Polygon);
    e.dispatch(Command::Activate(Tool::UvRelax)).unwrap();
    preview_relax(&mut e, |p| {
        p.uv_relax.interactive = true;
        p.uv_relax.iterations = 10;
        p.uv_relax.pins.push(uv_relax::UvPin {
            point: 0,
            at: DVec2::ZERO,
            to: DVec2::ZERO,
        });
        p.uv_box.scale.x = 2.;
        p.uv_box.angle = 90.;
    });
    let before = uv_of(&e, 0);
    let display_delta = DVec2::new(0.25, 0.5);
    preview_relax(&mut e, |p| {
        p.relax_session.pin_drag = Some((0, DVec2::ZERO, p.uv_box));
        p.uv_relax.pins[0].to = display_delta;
    });
    assert!(near(uv_of(&e, 0), before + display_delta));
    assert!(relax_params(&e).relax_session.pin_drag.is_none());
}
