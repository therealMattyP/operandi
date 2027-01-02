//! #2831: the user's Default Texture Map name, in the tools and in saved
//! Mesh Stack steps.
use glam::{DMat4, DVec2, DVec3};
use operandi_core::curve_edit::CurveFill;
use operandi_core::mesh_stack::{MeshOp, MeshStack, OpKind, evaluate_stack};
use operandi_core::meshop_types::op_defs;
use operandi_core::path_tools::{self, PathTool, SweepUvs};
use operandi_core::user_defaults::{self, UserDefaults};
use operandi_core::*;

const MINE: &str = "! Texture !";

/// Runs `f` with Default Texture Map set to `name`.
fn named<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let before = user_defaults::current();
    user_defaults::set_current(UserDefaults {
        texture_map: name.into(),
        ..before.clone()
    });
    let out = f();
    user_defaults::set_current(before);
    out
}

fn cube(maps: &[&str]) -> Mesh {
    let mut mesh = primitive::segmented_cube(DVec3::ZERO, DVec3::ONE, [1; 3]).unwrap();
    let rows = mesh.uv_maps.values().next().cloned().unwrap_or_else(|| {
        mesh.faces
            .iter()
            .map(|f| f.vertices.iter().map(|_| Some(DVec2::ZERO)).collect())
            .collect()
    });
    mesh.uv_maps.clear();
    for name in maps {
        mesh.uv_maps.insert((*name).into(), rows.clone());
    }
    mesh
}

/// PRIM-OP-Q03: a saved stack gives the same mesh whatever name the person
/// opening it has in Preferences.
#[test]
fn a_saved_step_makes_the_same_maps_on_every_computer() {
    let mut differ = Vec::new();
    for maps in [&[][..], &["Texture"], &["A", MINE], &["A", MINE, "Texture"]] {
        let base = Shared::from(cube(maps));
        for def in op_defs() {
            let stack = MeshStack {
                ops: vec![MeshOp {
                    name: None,
                    id: 1,
                    enabled: true,
                    kind: OpKind::from_raw(def.id(), def.version(), def.starting_values()),
                    selection: Vec::new(),
                    falloffs: Vec::new(),
                    stash: None,
                    unplugged: false,
                    past_end: false,
                }],
                next_id: 2,
                ..Default::default()
            };
            let run = |name| named(name, || evaluate_stack(&base, &stack).mesh.uv_maps.clone());
            if run("Texture") != run(MINE) {
                differ.push(format!("{} on {maps:?}", def.id()));
            }
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

/// A flat 2 x 1 m sheet of two quads, with the given UV maps.
fn sheet(maps: &[&str]) -> Mesh {
    let mut mesh = Mesh {
        vertices: [(0., 0.), (1., 0.), (2., 0.), (0., 1.), (1., 1.), (2., 1.)]
            .map(|(x, z)| DVec3::new(x, 0., z))
            .to_vec(),
        ..Default::default()
    };
    for vertices in [vec![0, 3, 4, 1], vec![1, 4, 5, 2]] {
        mesh.faces.push(Face {
            vertices,
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    for name in maps {
        mesh.uv_maps
            .insert((*name).into(), vec![vec![Some(DVec2::ZERO); 4]; 2]);
    }
    mesh
}
fn editor(mesh: Mesh, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = mode;
    e
}
fn maps(mesh: &Mesh) -> Vec<&str> {
    mesh.uv_maps.keys().map(String::as_str).collect()
}
fn active_maps(e: &Editor) -> Vec<&str> {
    maps(&e.scene.active().unwrap().mesh)
}

#[test]
fn the_tools_write_the_default_texture_map() {
    named(MINE, || {
        // Edge Extend.
        let shape = ExtendShape {
            make_uvs: ExtendUvs::U,
            ..ExtendShape::offset(DVec3::Y, 1)
        };
        for had in [&[][..], &[MINE], &["A", MINE]] {
            let (out, _) =
                edge_extend_shaped(&sheet(had), &[(0, 1)], DMat4::IDENTITY, &shape).unwrap();
            let want = if had.is_empty() { &[MINE][..] } else { had };
            let mut want = want.to_vec();
            want.sort_unstable();
            assert_eq!(maps(&out), want);
            assert!(out.uv_maps[MINE][2].iter().all(Option::is_some));
        }

        // Curve Extrude.
        let mut path = PathTool::default();
        path.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::Y * 2.];
        path.sweep.uvs = SweepUvs::U;
        let swept = path_tools::sweep_geometry(&sheet(&[]), &[0], &path).unwrap();
        assert_eq!(maps(&swept.mesh), [MINE]);

        // A filled curve.
        let mut e = Editor::default();
        e.dispatch(Command::SetCurve(Box::new(CurveEdit {
            item: None,
            face: None,
            points: vec![DVec3::ZERO, DVec3::X, DVec3::ONE],
            closed: true,
            kind: CurveKind::Curve {
                start_control: false,
                end_control: false,
            },
            fill: CurveFill {
                filled: true,
                make_uvs: true,
                fill_face: None,
            },
            label: "Curve".into(),
        })))
        .unwrap();
        assert_eq!(active_maps(&e), [MINE]);

        // Radial Sweep.
        let mut e = editor(sheet(&[]), Mode::Edge);
        e.scene.selection.edges = vec![(2, 5)].into();
        e.dispatch(Command::Activate(Tool::Lathe)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.duplicate.lathe.circle.count = 8;
        p.duplicate.placed = true;
        e.session.tweak_held = true;
        e.dispatch(Command::Preview(p)).unwrap();
        assert_eq!(active_maps(&e), [MINE]);
    });
}

/// Extrude and Project start at the name set now, not the one from their
/// last use.
#[test]
fn a_changed_name_reaches_tools_used_before() {
    let start = |e: &mut Editor, tool| {
        e.dispatch(Command::Activate(tool)).unwrap();
        let p = e.session.live.as_ref().unwrap().params.clone();
        e.dispatch(Command::Drop).unwrap();
        (p.extrude_uv_map.unwrap(), p.uv_project.uv_map.unwrap())
    };
    let mut e = editor(sheet(&["Texture"]), Mode::Polygon);
    e.scene.selection.faces = vec![0].into();
    assert_eq!(start(&mut e, Tool::Extrude).0, "Texture");
    assert_eq!(start(&mut e, Tool::UvProject).1, "Texture");
    named(MINE, || {
        assert_eq!(start(&mut e, Tool::UvProject).1, MINE);
        e.scene.active_mut().unwrap().mesh = sheet(&[MINE]).into();
        e.synchronize_identities().unwrap();
        assert_eq!(start(&mut e, Tool::Extrude).0, MINE);
    });
}

/// A new step takes the name from the mesh it goes on and saves it.
#[test]
fn a_new_step_uses_the_default_map_the_mesh_has() {
    for (had, want) in [
        (&[MINE][..], MINE),
        (&["Texture"], "Texture"),
        (&["Texture", MINE], "Texture"),
        (&[], "Texture"),
    ] {
        named(MINE, || {
            let mut e = editor(sheet(had), Mode::Item);
            let id = e.scene.active().unwrap().id;
            crate::mesh_stack_tools::add(&mut e, id, "uv.create.item", serde_json::json!({}));
            let stack = e.scene.active().unwrap().mesh_stack.clone().unwrap();
            let values = stack.ops[0].kind.values();
            assert_eq!(values["name"], want, "{had:?}");
        });
    }
}

/// #3189: UV Rectangle with no map name straightens the default map, not
/// a "Texture" map the mesh doesn't have.
#[test]
fn uv_rectangle_uses_the_default_texture_map() {
    named(MINE, || {
        let mut mesh = sheet(&[MINE]);
        let rows = mesh
            .faces
            .iter()
            .map(|f| {
                let uv = |v: u32| mesh.vertices[v as usize];
                f.vertices
                    .iter()
                    .map(|&v| Some(DVec2::new(uv(v).x * 0.3, uv(v).z * 0.2 + 0.01 * v as f64)))
                    .collect()
            })
            .collect();
        mesh.uv_maps.insert(MINE.into(), rows);
        let mut e = editor(mesh, Mode::Polygon);
        let before = e.scene.active().unwrap().mesh.uv_maps[MINE].clone();
        command_exec::run(&mut e, "operandi.uv.rectangle", &Default::default()).unwrap();
        let m = &e.scene.active().unwrap().mesh;
        assert_eq!(maps(m), [MINE]);
        assert_ne!(m.uv_maps[MINE], before);
    });
}
