//! Selections on Mesh Operations in LXO scenes
//! (`lxo/mesh_op_selection_import.rs`, spec lxo-mesh-operations LMO-50 to
//! 79). The scenes and what each took were measured in the reference.
use super::lxo_mesh_operations::{id, open, steps};
use super::lxo_textures::Set::{self, N, T};
use super::lxo_textures::{File, left_out, text};
use operandi_core::lxo::{self, Candidate, Control};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_selection::{self, Blend, SelKind};
use operandi_core::meshop_types::SelElement;
use operandi_core::{Command, Editor, Mesh, persistence};
use serde_json::Value;

fn measured() -> Value {
    serde_json::from_str(include_str!("fixtures/lxo-mesh-operations/selections.json")).unwrap()
}

pub(super) fn editor(c: Candidate) -> Editor {
    let mut editor = Editor::default();
    let scene = Box::new(c.scene);
    editor.dispatch(Command::ImportScene { scene }).unwrap();
    editor.scene.validate().unwrap();
    editor
}

/// `mesh`'s edges in the reference's order (LMO-53).
fn edges(mesh: &Mesh) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for face in mesh.faces.iter() {
        let v = &face.vertices;
        for (i, &a) in v.iter().enumerate() {
            let b = v[(i + 1) % v.len()];
            let edge = (a.min(b), a.max(b));
            if !out.contains(&edge) {
                out.push(edge);
            }
        }
    }
    out
}

/// What the top step of `mesh` picks, in the reference's numbers; `None`
/// when it is off, so nothing wrong is picked.
fn taken(editor: &Editor, mesh: &str) -> Option<Vec<u32>> {
    let mut item = editor.scene.item(id(&editor.scene, mesh)).unwrap().clone();
    let op = item.mesh_stack.as_mut().unwrap().ops.pop().unwrap();
    if !op.enabled {
        return None;
    }
    let mut below = editor.scene.clone();
    *below.item_mut(item.id).unwrap() = item.clone();
    let below = Editor {
        scene: below,
        ..Default::default()
    };
    // The groups of the step below are only on what the runtime hands on.
    let input = below
        .mesh_stack
        .level_with_groups(&below.scene, &item, None)?;
    let rows: Vec<_> = (op.selection_rows(&editor.scene.selection_items).into_iter())
        .map(Option::unwrap)
        .collect();
    let element = op.kind.selection_element();
    let picked = meshop_selection::resolve(&rows, &input, element).unwrap();
    let picked = picked.expect("a selection");
    if element != SelElement::Edge {
        return Some(picked);
    }
    let (ours, theirs) = (input.edges(), edges(&input));
    let at = |n: u32| theirs.iter().position(|e| *e == ours[n as usize]).unwrap() as u32;
    let mut picked: Vec<u32> = picked.into_iter().map(at).collect();
    picked.sort_unstable();
    Some(picked)
}

/// Compares what the top step of each mesh takes with `there`. Returns the
/// meshes whose step is off.
fn compare(c: Candidate, there: &Value) -> Vec<String> {
    let editor = editor(c);
    let mut wrong = Vec::new();
    let mut off = Vec::new();
    for (mesh, there) in there.as_object().unwrap() {
        let there: Vec<u32> = serde_json::from_value(there["taken"].clone()).unwrap();
        match taken(&editor, mesh) {
            None => off.push(mesh.as_str().to_owned()),
            Some(here) if here != there => wrong.push(format!("{mesh}: {here:?} not {there:?}")),
            Some(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    off.sort();
    off
}

/// Every selection type on its own mesh takes what it took there. The ones
/// that aren't known well enough switch their step off and are listed.
#[test]
fn every_type_takes_what_was_measured() {
    let c = open("b5-all.lxo");
    let listed = left_out(&c, "mesh operation selections");
    let off = compare(c, &measured()["taken"]);
    #[rustfmt::skip]
    let open = [
        "falloff", "operator-edge", "operator-polygon", "operator-vertex", "stack",
        "type-filter",
    ];
    assert_eq!(off, open);
    assert_eq!(listed, open.len());
}

/// Border, Boundary Edges, Hard Edges and Coplanar, and Blend on the rows
/// that work on everything above them (LMO-102 to 109).
#[test]
fn rows_over_rows_take_what_was_measured() {
    let off = compare(open("v2-rows.lxo"), &measured()["rows"]);
    // What Convert makes below an outline isn't one rule (LMO-103).
    assert_eq!(off, ["boundary-convert-edge", "boundary-convert-vertex"]);
    let none: [&str; 0] = [];
    assert_eq!(
        compare(open("v2-coplanar-arc.lxo"), &measured()["arc"]),
        none
    );
    assert_eq!(
        compare(open("x-coplanar.lxo"), &measured()["coplanar"]),
        none
    );
}

pub(super) type Outline = Vec<[f64; 3]>;

/// Each polygon as its corners' places.
pub(super) fn outlines(points: &[[f64; 3]], polygons: &[Vec<usize>]) -> Vec<Outline> {
    let places = |corners: &Vec<usize>| corners.iter().map(|&p| points[p]).collect();
    polygons.iter().map(places).collect()
}

/// Whether two polygons are the same, whatever corner is first. The file's
/// program places a bevel on a warped polygon a little differently.
pub(super) fn alike(a: &Outline, b: &Outline) -> bool {
    let near = |p: &[f64; 3], q: &[f64; 3]| p.iter().zip(q).all(|(p, q)| (p - q).abs() < 0.05);
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| near(p, q)))
}

pub(super) fn finished(editor: &Editor, mesh: &str) -> (Vec<[f64; 3]>, Vec<Vec<usize>>) {
    let result = editor.stack_result(id(&editor.scene, mesh)).unwrap();
    let failed = |s: &OpStatus| matches!(s, OpStatus::Failed(_));
    assert!(!result.statuses.iter().any(failed), "{:?}", result.statuses);
    let points = result.mesh.vertices.iter().map(|v| v.to_array());
    let corners = |v: &[u32]| v.iter().map(|&v| v as usize).collect();
    let polygons = result.mesh.faces.iter().map(|f| corners(&f.vertices));
    (points.collect(), polygons.collect())
}

/// `mesh`'s measured points and polygons.
pub(super) fn there(meshes: &Value, mesh: &str) -> (Vec<[f64; 3]>, Vec<Vec<usize>>) {
    let read = |key: &str| meshes[mesh][key].clone();
    let points = serde_json::from_value(read("points")).unwrap();
    (points, serde_json::from_value(read("polygons")).unwrap())
}

/// The finished meshes have the measured polygons: picks on points, edges
/// and polygons, in several rows and from a group of the step below.
#[test]
fn picked_steps_make_the_measured_meshes() {
    for (name, meshes) in measured()["finished"].as_object().unwrap() {
        let editor = editor(open(&format!("{name}.lxo")));
        for mesh in meshes.as_object().unwrap().keys() {
            let (points, polygons) = finished(&editor, mesh);
            let here = outlines(&points, &polygons);
            let (points, polygons) = there(meshes, mesh);
            let mut left = outlines(&points, &polygons);
            assert_eq!(here.len(), left.len(), "{name}");
            for polygon in &here {
                let at = left.iter().position(|p| alike(p, polygon));
                left.swap_remove(at.unwrap_or_else(|| panic!("{name}: {polygon:?} in {left:?}")));
            }
        }
    }
}

/// Mirror and Merge Meshes number points, polygons and corners as the
/// file's program does, so picks by number above them stay right.
#[test]
fn steps_with_the_same_numbers() {
    for (name, meshes) in measured()["numbers"].as_object().unwrap() {
        let editor = editor(open(&format!("{name}.lxo")));
        for mesh in meshes.as_object().unwrap().keys() {
            let (here, polygons) = finished(&editor, mesh);
            let (points, same) = there(meshes, mesh);
            assert_eq!(polygons, same, "{name}");
            let far =
                |(a, b): (&[f64; 3], &[f64; 3])| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1e-4);
            assert!(!here.iter().zip(&points).any(far), "{name}");
        }
    }
}

/// A Vertex Bevel numbers its new polygons in another order here, so the
/// picks above it would name others: those steps come in switched off, and
/// a step above one that is off for that reason does too.
#[test]
fn picks_above_a_step_that_numbers_differently() {
    let c = open("b1-index.lxo");
    let on: Vec<bool> = steps(&c.scene, "Grid").iter().map(|o| o.enabled).collect();
    assert_eq!(on, [true, false, false]);
    assert_eq!(left_out(&c, "picks by number"), 2);
    // Delete works on points there and on polygons here.
    let c = open("b1d-below.lxo");
    assert!(steps(&c.scene, "Grid").iter().all(|o| !o.enabled));
}

const POLYGONS: u32 = 0x504f_4c59;
const POINTS: u32 = 0x5645_5258;

/// A file with mesh "Box" (10) and a Polygon Bevel (20) whose
/// `selectionType` is `picks`.
fn bevel(picks: u32) -> File {
    let mut f = File::with_paint();
    f.item("mesh", "Box", 10, &[], &[]);
    let mut kind = f.channel("selectionType").to_be_bytes().to_vec();
    kind.extend(1u16.to_be_bytes());
    kind.extend(picks.to_be_bytes());
    let links = [("deformers", 10, 0)];
    f.item_with(
        "poly.bevel.item",
        "Step",
        20,
        &links,
        &[],
        &[(*b"CHAN", kind)],
    );
    f
}

/// Adds selection `id` of type `kind` as row `row` of the bevel.
fn row(f: &mut File, kind: &str, id: u32, row: u32, settings: &[(&str, Set)]) {
    let mut all = vec![("blendmode", T("override"))];
    all.extend_from_slice(settings);
    f.item(kind, "Row", id, &[("selops", 20, row)], &all);
}

/// Adds a Select by Index whose picks are `text`.
fn picks(f: &mut File, id: u32, at: u32, picks: &str) {
    let mut link = Vec::new();
    text(&mut link, "selection");
    link.extend(id.to_be_bytes());
    let settings = [("blendmode", T("add"))];
    let links = [("selops", 20, at)];
    f.item_with(
        "index.selop.item",
        "",
        id,
        &links,
        &settings,
        &[(*b"BCHN", link)],
    );
    let mut data = id.to_be_bytes().to_vec();
    data.extend(0u32.to_be_bytes());
    text(&mut data, "+intrange");
    text(&mut data, picks);
    f.chunk(b"DATA", &data);
}

fn kinds(c: &Candidate) -> Vec<SelKind> {
    let [step] = steps(&c.scene, "Box") else {
        panic!("one step")
    };
    let rows = step.selection_rows(&c.scene.selection_items);
    rows.into_iter().map(|r| r.unwrap().kind).collect()
}

/// Rows run in the order of their numbers with their own switches
/// (LMO-56, LMO-57), and are the same after save and reopen.
#[test]
fn rows_keep_their_order_and_switches() {
    let mut f = bevel(POLYGONS);
    picks(&mut f, 31, 1, "4-6,1");
    row(
        &mut f,
        "selbyrange.selop.item",
        32,
        0,
        &[
            ("start", N(1.)),
            ("end", N(8.)),
            ("step", N(3.)),
            ("invert", N(1.)),
        ],
    );
    row(
        &mut f,
        "pmodel.typefilterSelOp",
        33,
        2,
        &[("enable", N(0.))],
    );
    let c = f.import();
    // LMO-72: the start itself isn't taken.
    let range = SelKind::Range {
        start: 3,
        end: 8,
        step: 3,
    };
    let index = SelKind::Index {
        index: "4-6,1".into(),
        made_on: None,
    };
    assert_eq!(kinds(&c), [range, index]);
    let [step] = steps(&c.scene, "Box") else {
        panic!()
    };
    let of = |i: usize| {
        (
            step.selection[i].enable,
            step.selection[i].invert,
            step.selection[i].blend,
        )
    };
    assert_eq!(
        [of(0), of(1)],
        [(true, true, Blend::Override), (true, false, Blend::Add)]
    );
    // The row that is off changes nothing, so its step stays on.
    assert!(step.enabled);

    let editor = editor(c);
    let again = persistence::decode(&persistence::encode(&editor.scene).unwrap()).unwrap();
    assert_eq!(steps(&again, "Box"), steps(&editor.scene, "Box"));
    assert_eq!(again.selection_items, editor.scene.selection_items);
}

/// What can't come in switches the step off and is named, never guessed.
#[test]
fn rows_that_cannot_come_in() {
    let off = |f: &File, why: &str| {
        let c = f.import();
        assert!(!steps(&c.scene, "Box")[0].enabled, "{why}");
        assert_eq!(left_out(&c, why), 1, "{:?}", c.report.omissions);
    };
    let mut f = bevel(POLYGONS);
    picks(&mut f, 31, 0, "4,x");
    off(&f, "index.selop.item");
    let mut f = bevel(POLYGONS);
    row(
        &mut f,
        "selbyrange.selop.item",
        31,
        0,
        &[("start", N(0.)), ("end", N(5.)), ("step", N(0.))],
    );
    off(&f, "selbyrange.selop.item");
    let mut f = bevel(POLYGONS);
    row(&mut f, "invert.selop.item", 31, 0, &[]);
    off(&f, "invert.selop.item");
    // A group of a step that isn't below.
    let mut f = bevel(POLYGONS);
    let links = [("selops", 20, 0), ("previous.selop.graph", 20, 0)];
    f.item(
        "previous.selop",
        "",
        31,
        &links,
        &[("blendmode", T("override")), ("name", T("sides"))],
    );
    off(&f, "previous.selop");
    // Points on a step that takes polygons here.
    let mut f = bevel(POINTS);
    picks(&mut f, 31, 0, "4");
    off(&f, "of another kind");
}

/// Many Inverts nest here: past the depth Operandi reads, the step is off.
#[test]
fn rows_nest_only_so_deep() {
    let mut f = bevel(POLYGONS);
    picks(&mut f, 100, 0, "1");
    for i in 1..200 {
        row(&mut f, "invert.selop.item", 100 + i, i, &[]);
    }
    let c = f.import();
    assert!(!steps(&c.scene, "Box")[0].enabled);
    editor(c);
}

/// A pattern longer than its block is an error, not a huge allocation.
#[test]
fn a_damaged_pattern() {
    let mut f = bevel(POLYGONS);
    let mut data = [0; 8].to_vec();
    text(&mut data, "+pattern");
    data.extend(u32::MAX.to_be_bytes());
    f.chunk(b"DATA", &data);
    let error = lxo::parse(&f.bytes(), &mut Control::new(&mut |_| true));
    assert_eq!(error.err().unwrap().category, "truncated_payload");
}
