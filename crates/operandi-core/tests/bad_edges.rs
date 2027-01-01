//! Copying a mesh that has bad edges: ones three polygons share, or two
//! polygons facing opposite ways (GitHub #3109). Acceptance criteria:
//!
//! 1. Mirror, Clone, Array and Radial Array copy the whole mesh, and the
//!    source keeps its points and polygons.
//! 2. The copy has the same bad edges as its source, and no others.
//! 3. Mirror's Merge still welds the seam.
//! 4. A merge joins every copied point that lands on another, even when
//!    that puts more polygons on an edge; the results match the measured
//!    meshes (BED-01..04).
//! 5. Copy and Paste take the bad edges along; taking one polygon off a
//!    bad edge leaves an ordinary one.
//! 6. One undo step; undo, redo and save and reopen agree.
use glam::DVec3;
use operandi_core::*;

const SIDE: u32 = 4;

/// A flat grid of quads on x = 1..5, z = 0..4.
fn grid() -> Mesh {
    let mut m = Mesh::default();
    for z in 0..=SIDE {
        for x in 0..=SIDE {
            m.vertices
                .push(DVec3::new(f64::from(x) + 1., 0., f64::from(z)));
        }
    }
    let at = |x: u32, z: u32| z * (SIDE + 1) + x;
    for z in 0..SIDE {
        for x in 0..SIDE {
            m.faces.push(quad([
                at(x, z),
                at(x, z + 1),
                at(x + 1, z + 1),
                at(x + 1, z),
            ]));
        }
    }
    m
}

fn quad(vertices: [u32; 4]) -> Face {
    Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// The grid with its bad edges recorded, as an import records them.
fn recorded(mut m: Mesh) -> Mesh {
    m.attributes.extrude_edge_uses = operandi_core::interchange::edge_exceptions(&m);
    m.validate().unwrap();
    assert!(!m.attributes.extrude_edge_uses.is_empty());
    m
}

/// An extra polygon stands on an inside edge: three polygons share it.
fn with_fin() -> Mesh {
    let mut m = grid();
    let (a, b) = (12, 13);
    let first = m.vertices.len() as u32;
    for v in [b, a] {
        let up = m.vertices[v as usize] + DVec3::Y;
        m.vertices.push(up);
    }
    m.faces.push(quad([a, b, first, first + 1]));
    recorded(m)
}

/// One polygon faces the other way, so its four edges are bad.
fn with_flipped() -> Mesh {
    let mut m = grid();
    m.faces[5].vertices.reverse();
    recorded(m)
}

fn editor(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn copies(
    e: &mut Editor,
    tool: Tool,
    set: impl FnOnce(&mut DuplicateParameters),
) -> operandi_core::Result<()> {
    e.dispatch(Command::Activate(tool))?;
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    set(&mut p.duplicate);
    p.duplicate.placed = true;
    e.dispatch(Command::Preview(p))?;
    e.dispatch(Command::Drop)
}

fn bad_edges(m: &Mesh) -> usize {
    m.attributes.extrude_edge_uses.len()
}

#[test]
fn the_copy_tools_copy_a_mesh_with_bad_edges() {
    for source in [with_fin(), with_flipped()] {
        for (tool, count) in [
            (Tool::Mirror, 2),
            (Tool::Clone, 2),
            (Tool::Array, 4),
            (Tool::RadialArray, 8),
        ] {
            let mut e = editor(source.clone());
            let before = e.scene.clone();
            copies(&mut e, tool, |_| {}).unwrap_or_else(|why| panic!("{tool:?}: {why}"));
            let m = mesh(&e);
            m.validate().unwrap();
            assert_eq!(m.faces.len(), count * source.faces.len(), "{tool:?}");
            assert_eq!(bad_edges(m), count * bad_edges(&source), "{tool:?}");
            assert_eq!(m.faces[..source.faces.len()], source.faces[..], "{tool:?}");
            let after = e.scene.clone();
            e.dispatch(Command::Undo).unwrap();
            assert_eq!(e.scene.items, before.items, "{tool:?} undone in one step");
            e.dispatch(Command::Redo).unwrap();
            assert_eq!(e.scene.items, after.items, "{tool:?} redone");
            let saved = persistence::encode(&e.scene).unwrap();
            assert_eq!(persistence::decode(&saved).unwrap().items, after.items);
        }
    }
}

#[test]
fn mirror_welds_the_seam_of_a_mesh_with_bad_edges() {
    for mut source in [with_fin(), with_flipped()] {
        for v in &mut source.vertices {
            v.x -= 1.;
        }
        let mut e = editor(source.clone());
        copies(&mut e, Tool::Mirror, |_| {}).unwrap();
        let m = mesh(&e);
        assert_eq!(m.faces.len(), 2 * source.faces.len());
        let seam = SIDE as usize + 1;
        assert_eq!(m.vertices.len(), 2 * source.vertices.len() - seam);
        assert_eq!(bad_edges(m), 2 * bad_edges(&source));
    }
}

/// The measured start shapes: the grid on x = 1..5, z = 2..6 and one more
/// quad standing inside (T), leaning in from the border (L), or none and
/// one flipped (F).
fn measured_shape(name: &str) -> Mesh {
    let mut m = grid();
    for v in &mut m.vertices {
        v.z += 2.;
    }
    let mut stand = |a: u32, b: u32, lean: DVec3| {
        let first = m.vertices.len() as u32;
        for v in [b, a] {
            let up = m.vertices[v as usize] + lean;
            m.vertices.push(up);
        }
        m.faces.push(quad([a, b, first, first + 1]));
    };
    match name {
        "T" => stand(13, 18, DVec3::Y),
        "L" => stand(9, 14, DVec3::new(-0.5, 1., 0.)),
        "F" => m.faces[10].vertices.reverse(),
        _ => {}
    }
    m.attributes.extrude_edge_uses = operandi_core::interchange::edge_exceptions(&m);
    m.validate().unwrap();
    m
}

/// How many edges three or more polygons share.
fn crowded_edges(m: &Mesh) -> usize {
    let uses = m.attributes.extrude_edge_uses.values();
    uses.filter(|u| u.len() >= 3).count()
}

/// BED-01..04: points, polygons and crowded edges of the finished meshes.
/// Only cases with no polygons on top of each other, which Operandi's own
/// clean-up (MR-43) removes.
#[test]
fn merging_copies_makes_the_measured_meshes() {
    let mirror = |x: f64| move |p: &mut DuplicateParameters| p.mirror.center.x = x;
    let clone = |p: &mut DuplicateParameters| {
        p.clone.offset = DVec3::X * 4.;
        p.clone.copies.merge = true;
    };
    let array = |p: &mut DuplicateParameters| {
        p.array.offset = DVec3::splat(4.);
        p.array.copies.merge = true;
    };
    type Set<'a> = &'a dyn Fn(&mut DuplicateParameters);
    let cases: [(&str, Tool, Set, [usize; 3]); 6] = [
        ("T", Tool::Mirror, &mirror(5.), [49, 34, 2]),
        ("T", Tool::Mirror, &mirror(5.5), [54, 34, 2]),
        ("F", Tool::Mirror, &mirror(5.), [45, 32, 0]),
        // Four polygons meet on the seam: the merge itself made that edge.
        ("L", Tool::Mirror, &mirror(5.), [49, 34, 1]),
        ("T", Tool::Clone, &clone, [49, 34, 2]),
        ("T", Tool::Array, &array, [89, 68, 4]),
    ];
    for (shape, tool, set, want) in cases {
        let source = measured_shape(shape);
        let mut e = editor(source.clone());
        copies(&mut e, tool, |p| set(p)).unwrap_or_else(|why| panic!("{shape} {tool:?}: {why}"));
        let m = mesh(&e);
        m.validate().unwrap();
        let got = [m.vertices.len(), m.faces.len(), crowded_edges(m)];
        assert_eq!(got, want, "{shape} {tool:?}");
        // BED-02: the start mesh stays as it is, first in the lists.
        assert_eq!(m.vertices[..source.vertices.len()], source.vertices[..]);
        assert_eq!(m.faces[..source.faces.len()], source.faces[..]);
    }
}

#[test]
fn copy_and_paste_take_bad_edges_along() {
    let source = with_fin();
    let mut e = editor(source.clone());
    e.scene.selection.faces = (0..source.faces.len() as u32).collect::<Vec<_>>().into();
    copy_and_paste(&mut e);
    assert_eq!(mesh(&e).faces.len(), 2 * source.faces.len());
    assert_eq!(bad_edges(mesh(&e)), 2);
    // Without the polygon that stands on it the edge is an ordinary one.
    let mut e = editor(source.clone());
    e.scene.selection.faces = (0..source.faces.len() as u32 - 1)
        .collect::<Vec<_>>()
        .into();
    copy_and_paste(&mut e);
    assert_eq!(bad_edges(mesh(&e)), 1);
    mesh(&e).validate().unwrap();
}

fn copy_and_paste(e: &mut Editor) {
    e.copy_selection().unwrap();
    e.dispatch(Command::PasteSelection).unwrap();
}
