//! LightWave object import and export (lwo.rs, lwo_write.rs).
mod geometry_limits;
mod lwo3;
use super::*;
use crate::PolygonRepresentation;
use crate::shader_eval::{Context, Input};
use glam::DVec4;
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("operandi-lwo-{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A tiny IFF builder for hand-made files.
#[derive(Default)]
struct B(Vec<u8>);
impl B {
    fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_be_bytes());
        self
    }
    fn i16(self, v: i16) -> Self {
        self.u16(v as u16)
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_be_bytes());
        self
    }
    fn f(mut self, v: f32) -> Self {
        self.0.extend(v.to_bits().to_be_bytes());
        self
    }
    fn v(self, x: f32, y: f32, z: f32) -> Self {
        self.f(x).f(y).f(z)
    }
    fn id(mut self, id: &[u8; 4]) -> Self {
        self.0.extend(id);
        self
    }
    fn s(mut self, s: &str) -> Self {
        self.0.extend(s.as_bytes());
        self.0.push(0);
        if self.0.len() % 2 == 1 {
            self.0.push(0);
        }
        self
    }
    fn bytes(mut self, b: &[u8]) -> Self {
        self.0.extend(b);
        self
    }
    fn chunk(mut self, id: &[u8; 4], body: B) -> Self {
        self.0.extend(id);
        self.0.extend((body.0.len() as u32).to_be_bytes());
        let odd = body.0.len() % 2 == 1;
        self.0.extend(body.0);
        if odd {
            self.0.push(0);
        }
        self
    }
    fn sub(mut self, id: &[u8; 4], body: B) -> Self {
        self.0.extend(id);
        self.0.extend((body.0.len() as u16).to_be_bytes());
        let odd = body.0.len() % 2 == 1;
        self.0.extend(body.0);
        if odd {
            self.0.push(0);
        }
        self
    }
    fn form(self, kind: &[u8; 4]) -> Vec<u8> {
        let body = B::default().id(kind).bytes(&self.0);
        B::default().chunk(b"FORM", body).0
    }
}

/// Two layers (the second a hidden child), a textured red quad with
/// every point map, a part, and a subpatch triangle.
fn sample() -> Vec<u8> {
    B::default()
        .chunk(b"TAGS", B::default().s("Red").s("Arm"))
        .chunk(b"LAYR", B::default().u16(0).u16(0).v(1., 0., 0.).s("Body"))
        .chunk(
            b"PNTS",
            B::default()
                .v(0., 0., 0.)
                .v(0., 1., 0.)
                .v(1., 1., 0.)
                .v(1., 0., 0.)
                .v(5., 5., 5.),
        )
        .chunk(
            b"VMAP",
            B::default()
                .id(b"TXUV")
                .u16(2)
                .s("UVMap")
                .u16(0)
                .f(0.)
                .f(0.)
                .u16(1)
                .f(0.)
                .f(1.)
                .u16(2)
                .f(1.)
                .f(1.)
                .u16(3)
                .f(1.)
                .f(0.),
        )
        .chunk(
            b"VMAP",
            B::default().id(b"WGHT").u16(1).s("Weight").u16(1).f(0.5),
        )
        .chunk(b"VMAP", B::default().id(b"PICK").u16(0).s("Sel").u16(2))
        .chunk(
            b"VMAP",
            B::default()
                .id(b"MORF")
                .u16(3)
                .s("Smile")
                .u16(0)
                .v(0., 0., 1.),
        )
        .chunk(
            b"VMAP",
            B::default()
                .id(b"RGB ")
                .u16(3)
                .s("Paint")
                .u16(0)
                .v(1., 0., 0.),
        )
        .chunk(
            b"POLS",
            B::default().id(b"FACE").u16(4).u16(0).u16(1).u16(2).u16(3),
        )
        .chunk(b"PTAG", B::default().id(b"SURF").u16(0).u16(0))
        .chunk(b"PTAG", B::default().id(b"PART").u16(0).u16(1))
        .chunk(
            b"VMAD",
            B::default()
                .id(b"TXUV")
                .u16(2)
                .s("UVMap")
                .u16(0)
                .u16(0)
                .f(0.5)
                .f(0.5),
        )
        .chunk(
            b"LAYR",
            B::default().u16(1).u16(1).v(1., 2., 0.).s("Hand").i16(0),
        )
        .chunk(
            b"PNTS",
            B::default().v(1., 2., 0.).v(1., 3., 0.).v(2., 2., 0.),
        )
        .chunk(
            b"POLS",
            B::default().id(b"PTCH").u16(3).u16(0).u16(1).u16(2),
        )
        .chunk(
            b"SURF",
            B::default()
                .s("Red")
                .s("")
                .sub(b"COLR", B::default().v(1., 0., 0.).u16(0))
                .sub(b"DIFF", B::default().f(1.).u16(0))
                .sub(b"SMAN", B::default().f(1.)),
        )
        .form(b"LWO2")
}

fn import_bytes(bytes: &[u8], name: &str) -> Imported {
    let dir = scratch(name);
    let path = dir.join(format!("{name}.lwo"));
    fs::write(&path, bytes).unwrap();
    import(&path).unwrap()
}

fn item<'s>(scene: &'s Scene, name: &str) -> &'s Item {
    scene.items.iter().find(|i| i.name == name).unwrap()
}

/// The renderer's base colour for a material tag on an item.
fn base_colour(scene: &Scene, id: u64, tag: &str) -> [f64; 3] {
    let ancestors = scene.item_ancestors(id);
    let locators = scene.locator_frames(id);
    let ctx = Context {
        item: id,
        ancestors: &ancestors,
        material: tag,
        part: None,
        sets: &[],
        locators: &locators,
    };
    let p = scene.shading_tree().evaluate(&ctx).principled();
    let e = p
        .inputs
        .iter()
        .find(|(i, _)| *i == Input::BaseColor)
        .map(|(_, e)| e)
        .unwrap();
    let v = e.eval(&|_, _| [0.; 4]);
    [v[0], v[1], v[2]]
}

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).abs().max_element() < 1e-5
}

#[test]
fn lwo2_layers_pivots_and_parents() {
    let imported = import_bytes(&sample(), "layers");
    let scene = &imported.scene;
    assert_eq!(scene.items.len(), 2);
    let body = item(scene, "Body");
    let hand = item(scene, "Hand");
    assert!(body.visible);
    assert!(!hand.visible, "layer flag 1 is hidden");
    assert!(close(body.transform.translation, DVec3::new(1., 0., 0.)));
    // The child's position is its pivot less its parent's.
    assert_eq!(hand.parent, Some(body.id));
    assert!(close(hand.transform.translation, DVec3::new(0., 2., 0.)));
    // World places are kept: the first point sits at the origin.
    let world = scene.world_matrix(body.id).unwrap();
    assert!(close(
        world.transform_point3(body.mesh.vertices[0]),
        DVec3::ZERO
    ));
    let hw = scene.world_matrix(hand.id).unwrap();
    assert!(close(
        hw.transform_point3(hand.mesh.vertices[1]),
        DVec3::new(1., 3., 0.)
    ));
    // The point no polygon uses is left out, with a note.
    assert_eq!(body.mesh.vertices.len(), 4);
    assert!(imported.notes.iter().any(|n| n.contains("no polygon uses")));
    assert_eq!(scene.selection.item, Some(body.id));
}

#[test]
fn lwo2_winding_faces_the_viewer() {
    let imported = import_bytes(&sample(), "winding");
    let body = item(&imported.scene, "Body");
    // Clockwise from LightWave's camera (looking down +Z) is a polygon
    // facing -Z there, which is +Z here.
    let n = body.mesh.normal(0).normalize();
    assert!(close(n, DVec3::Z), "normal {n}");
    assert_eq!(body.mesh.faces[0].vertices, vec![0, 3, 2, 1]);
    // Z is negated: LightWave's z = 1 morph moves toward -Z.
    let morph = &body.mesh.attributes.relative_morphs["Smile"];
    assert!(close(morph[&0], DVec3::new(0., 0., -1.)));
}

#[test]
fn lwo2_maps_keep_their_names() {
    let imported = import_bytes(&sample(), "maps");
    let body = item(&imported.scene, "Body");
    let mesh = &body.mesh;
    let uv = &mesh.uv_maps["UVMap"][0];
    // Corner 0 is point 0 (its VMAD override); the rest are points 3, 2, 1.
    assert_eq!(uv[0], Some(DVec2::new(0.5, 0.5)));
    assert_eq!(uv[1], Some(DVec2::new(1., 0.)));
    assert_eq!(uv[2], Some(DVec2::new(1., 1.)));
    assert_eq!(uv[3], Some(DVec2::new(0., 1.)));
    assert_eq!(mesh.attributes.current_uv_map.as_deref(), Some("UVMap"));
    assert_eq!(mesh.attributes.point_weights["Weight"][&1], 0.5);
    assert!(mesh.attributes.vertex_sets["Sel"].contains(&2));
    let paint = &mesh.attributes.corner_colors["Paint"][0];
    assert_eq!(paint[0], Some(DVec4::new(1., 0., 0., 1.)));
    assert_eq!(paint[1], None);
}

#[test]
fn lwo2_surfaces_parts_and_subpatches() {
    let imported = import_bytes(&sample(), "surfaces");
    let scene = &imported.scene;
    let body = item(scene, "Body");
    let face = &body.mesh.faces[0];
    assert_eq!(face.material, "Red");
    assert_eq!(face.part.as_deref(), Some("Arm"));
    assert!(face.smooth, "SMAN above zero smooths");
    let c = base_colour(scene, body.id, "Red");
    assert!(
        (c[0] - 1.).abs() < 1e-6 && c[1].abs() < 1e-6 && c[2].abs() < 1e-6,
        "{c:?}"
    );
    let hand = item(scene, "Hand");
    assert_eq!(
        hand.mesh.attributes.representations,
        vec![PolygonRepresentation::Subdivs]
    );
}

#[test]
fn lwob_reads_points_polygons_and_surface_colours() {
    let bytes = B::default()
        .chunk(
            b"PNTS",
            B::default().v(0., 0., 0.).v(0., 1., 0.).v(1., 0., 0.),
        )
        .chunk(b"SRFS", B::default().s("Blue"))
        .chunk(b"POLS", B::default().u16(3).u16(0).u16(1).u16(2).i16(1))
        .chunk(
            b"SURF",
            B::default()
                .s("Blue")
                .sub(b"COLR", B::default().bytes(&[0, 0, 255, 0]))
                .sub(b"FLAG", B::default().u16(4)),
        )
        .form(b"LWOB");
    let imported = import_bytes(&bytes, "old");
    let scene = &imported.scene;
    assert_eq!(scene.items.len(), 1);
    let it = &scene.items[0];
    assert_eq!(
        it.name, "old",
        "a single unnamed layer takes the file's name"
    );
    assert_eq!(it.mesh.faces[0].material, "Blue");
    assert!(it.mesh.faces[0].smooth);
    let c = base_colour(scene, it.id, "Blue");
    assert!(c[2] > 0.99 && c[0] < 1e-6, "{c:?}");
}

#[test]
fn bad_files_are_refused_and_publish_nothing() {
    let dir = scratch("bad");
    let not_lwo = B::default()
        .chunk(b"BODY", B::default().u32(1))
        .form(b"ILBM");
    let missing_point = B::default()
        .chunk(b"PNTS", B::default().v(0., 0., 0.))
        .chunk(
            b"POLS",
            B::default().id(b"FACE").u16(3).u16(0).u16(1).u16(2),
        )
        .form(b"LWO2");
    let mut cut = sample();
    cut.truncate(60);
    let no_polygons = B::default()
        .chunk(b"PNTS", B::default().v(0., 0., 0.))
        .form(b"LWO2");
    for (n, bytes) in [not_lwo, missing_point, cut, no_polygons, b"junk".to_vec()]
        .into_iter()
        .enumerate()
    {
        let path = dir.join(format!("bad{n}.lwo"));
        fs::write(&path, bytes).unwrap();
        assert!(import(&path).is_err(), "file {n} should be refused");
    }
}

#[test]
fn lwo_is_listed_for_import_and_export() {
    assert!(is_importable(Path::new("model.LWO")));
    assert_eq!(
        export_format_of_path("a/model.lwo"),
        Some(ExportFormat::Lwo)
    );
    assert_eq!(script_export_format("lwo"), Some(ExportFormat::Lwo));
    assert_eq!(ExportFormat::Lwo.extension(), "lwo");
}

#[test]
fn export_then_import_gives_the_same_scene() {
    check_object_roundtrip(ExportFormat::Lwo);
}

#[test]
fn lwo3_layers_and_maps_roundtrip() {
    check_object_roundtrip(ExportFormat::Lwo3);
}

fn check_object_roundtrip(format: ExportFormat) {
    let first = import_bytes(&sample(), "round").scene;
    let dir = scratch("round-out");
    let path = dir.join("again.lwo");
    let report = export(&path, &first, format).unwrap();
    assert_eq!(report.items, 2);
    assert_eq!(report.polygons, 2);
    let second = import(&path).unwrap().scene;
    assert_eq!(second.items.len(), first.items.len());
    for a in &first.items {
        let b = item(&second, &a.name);
        assert_eq!(a.visible, b.visible, "{}", a.name);
        assert!(close(a.transform.translation, b.transform.translation));
        assert_eq!(
            a.parent.map(|p| first.item(p).unwrap().name.clone()),
            b.parent.map(|p| second.item(p).unwrap().name.clone())
        );
        assert_eq!(a.mesh.vertices.len(), b.mesh.vertices.len());
        for (p, q) in a.mesh.vertices.iter().zip(&b.mesh.vertices) {
            assert!(close(*p, *q), "{} {p} {q}", a.name);
        }
        let fa: Vec<_> = a.mesh.faces.iter().collect();
        let fb: Vec<_> = b.mesh.faces.iter().collect();
        assert_eq!(fa, fb, "{}", a.name);
        assert_eq!(a.mesh.uv_maps, b.mesh.uv_maps);
        let (x, y) = (&a.mesh.attributes, &b.mesh.attributes);
        assert_eq!(x.point_weights, y.point_weights);
        assert_eq!(x.vertex_sets, y.vertex_sets);
        assert_eq!(x.corner_colors, y.corner_colors);
        assert_eq!(x.representations, y.representations);
        assert_eq!(
            x.relative_morphs.keys().collect::<Vec<_>>(),
            y.relative_morphs.keys().collect::<Vec<_>>()
        );
        for (name, d) in &x.relative_morphs {
            for (p, v) in d {
                assert!(close(*v, y.relative_morphs[name][p]));
            }
        }
    }
    let a = item(&first, "Body");
    let b = item(&second, "Body");
    let (ca, cb) = (
        base_colour(&first, a.id, "Red"),
        base_colour(&second, b.id, "Red"),
    );
    for k in 0..3 {
        assert!((ca[k] - cb[k]).abs() < 1e-3, "{ca:?} {cb:?}");
    }
}

#[test]
fn export_bakes_turns_and_keeps_world_places() {
    let mut scene = Scene::default();
    scene.new_mesh_named(Some("Box".into())).unwrap();
    let it = scene.items.last_mut().unwrap();
    it.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    it.transform.translation = DVec3::new(3., 0., 0.);
    it.transform.rotation = DVec3::new(0., 90., 0.);
    let id = it.id;
    let world = scene.world_matrix(id).unwrap();
    let expected: Vec<DVec3> = scene.items[0]
        .mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect();
    let dir = scratch("baked");
    let path = dir.join("box.lwo");
    let report = export(&path, &scene, ExportFormat::Lwo).unwrap();
    assert!(report.notes.iter().any(|n| n.contains("baked")));
    let back = import(&path).unwrap().scene;
    let b = &back.items[0];
    assert!(close(b.transform.translation, DVec3::new(3., 0., 0.)));
    let w = back.world_matrix(b.id).unwrap();
    for (p, q) in b.mesh.vertices.iter().zip(&expected) {
        assert!(close(w.transform_point3(*p), *q));
    }
    // Still closed and facing out: every polygon's normal points away
    // from the box's centre.
    for f in 0..b.mesh.faces.len() {
        let centre: DVec3 = b.mesh.faces[f]
            .vertices
            .iter()
            .map(|&v| b.mesh.vertices[v as usize])
            .sum::<DVec3>()
            / b.mesh.faces[f].vertices.len() as f64;
        assert!(b.mesh.normal(f).dot(centre) > 0., "polygon {f} faces in");
    }
}

/// Import, export and import again every .lwo in a folder, printing each
/// file's items, polygons and notes:
/// `OPERANDI_LWO_DIR=<folder> cargo test --locked --workspace -- lwo_local_corpus --ignored --nocapture`
#[test]
#[ignore = "needs OPERANDI_LWO_DIR"]
fn lwo_local_corpus() {
    let Ok(dir) = std::env::var("OPERANDI_LWO_DIR") else {
        return;
    };
    let out = scratch("corpus");
    let mut failed = 0;
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lwo")))
        .collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match import(&path) {
            Ok(i) => {
                let polygons: usize = i.scene.items.iter().map(|it| it.mesh.faces.len()).sum();
                // Polygons facing away from their item's centre: near 100 %
                // for closed shapes when the winding is right.
                let (mut out_n, mut all) = (0usize, 0usize);
                for it in &i.scene.items {
                    let m = &it.mesh;
                    if m.vertices.is_empty() {
                        continue;
                    }
                    let c = m.vertices.iter().sum::<DVec3>() / m.vertices.len() as f64;
                    for f in 0..m.faces.len() {
                        let fc = m.faces[f]
                            .vertices
                            .iter()
                            .map(|&v| m.vertices[v as usize])
                            .sum::<DVec3>()
                            / m.faces[f].vertices.len() as f64;
                        all += 1;
                        out_n += usize::from(m.normal(f).dot(fc - c) > 0.);
                    }
                }
                println!(
                    "OK   {name}: {} item(s), {polygons} polygon(s), {}% facing out",
                    i.scene.items.len(),
                    out_n * 100 / all.max(1)
                );
                for n in &i.notes {
                    println!("       {n}");
                }
                let again = out.join(&name);
                match export(&again, &i.scene, ExportFormat::Lwo).and_then(|_| import(&again)) {
                    Ok(back) => {
                        let p2: usize = back.scene.items.iter().map(|it| it.mesh.faces.len()).sum();
                        if p2 != polygons || back.scene.items.len() != i.scene.items.len() {
                            failed += 1;
                            println!("FAIL {name}: round trip has {p2} polygon(s)");
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        println!("FAIL {name}: round trip: {e}");
                    }
                }
            }
            Err(e) => {
                failed += 1;
                println!("FAIL {name}: {e}");
            }
        }
    }
    assert_eq!(failed, 0);
}

#[test]
fn mesh_data_without_an_lwo_home_is_named_in_the_notes() {
    let mut scene = Scene::default();
    scene.new_mesh_named(Some("Box".into())).unwrap();
    let it = scene.items.last_mut().unwrap();
    it.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let a = &mut it.mesh.attributes;
    a.creases.push(crate::MeshCrease {
        a: 0,
        b: 1,
        weight: 1.,
    });
    a.polygon_sets.insert("Lid".into(), [0].into());
    let path = scratch("left_out").join("box.lwo");
    // LWO3 carries the edge weight (`edge_weights_round_trip_in_lwo3`).
    for (format, note) in [
        (
            ExportFormat::Lwo,
            "Box: 1 edge weight(s), polygon selection set 'Lid' not exported",
        ),
        (
            ExportFormat::Lwo3,
            "Box: polygon selection set 'Lid' not exported",
        ),
    ] {
        let report = export(&path, &scene, format).unwrap();
        assert!(report.notes.iter().any(|n| n == note), "{:?}", report.notes);
    }
    scene.items[0].mesh.attributes = Default::default();
    let report = export(&path, &scene, ExportFormat::Lwo3).unwrap();
    assert!(!report.notes.iter().any(|n| n.contains("not exported")));
}

#[test]
fn per_polygon_weights_round_trip_through_vmad() {
    let mut scene = Scene::default();
    scene.new_mesh_named(Some("Box".into())).unwrap();
    let it = scene.items.last_mut().unwrap();
    it.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let faces = it.mesh.faces.len();
    let empty = |m: &Mesh| -> Vec<Vec<Option<f64>>> {
        m.faces
            .iter()
            .map(|f| vec![None; f.vertices.len()])
            .collect()
    };
    let a = &mut it.mesh.attributes;
    let points: BTreeMap<u32, f64> = (0..8).map(|p| (p, 0.5)).collect();
    a.point_weights.insert("Mixed".into(), points);
    let (mut mixed, mut alone) = (empty(&it.mesh), empty(&it.mesh));
    mixed[0][0] = Some(1.);
    alone[faces - 1][2] = Some(-0.25);
    let a = &mut it.mesh.attributes;
    a.corner_weights.insert("Mixed".into(), mixed);
    a.corner_weights.insert("Corners".into(), alone);
    let before = it.mesh.attributes.clone();
    let path = scratch("corner_weights").join("box.lwo");
    for format in [ExportFormat::Lwo, ExportFormat::Lwo3] {
        let report = export(&path, &scene, format).unwrap();
        assert!(
            !report.notes.iter().any(|n| n.contains("weight")),
            "{:?}",
            report.notes
        );
        let back = import(&path).unwrap();
        assert!(
            !back.notes.iter().any(|n| n.contains("weight")),
            "{:?}",
            back.notes
        );
        let a = &item(&back.scene, "Box").mesh.attributes;
        assert_eq!(a.point_weights, before.point_weights, "{format:?}");
        assert_eq!(a.corner_weights, before.corner_weights, "{format:?}");
    }
}

fn creased_box(weights: &[f64]) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh_named(Some("Box".into())).unwrap();
    let it = scene.items.last_mut().unwrap();
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let edges = mesh.edges();
    for (&(a, b), &weight) in edges.iter().zip(weights) {
        mesh.attributes
            .creases
            .push(crate::MeshCrease { a, b, weight });
    }
    it.mesh = mesh.into();
    scene
}

#[test]
fn edge_weights_round_trip_in_lwo3() {
    let scene = creased_box(&[0.1, 1.0, 0.0213, 0.5, -0.25]);
    let path = scratch("edge_weights").join("box.lwo");
    let report = export(&path, &scene, ExportFormat::Lwo3).unwrap();
    assert!(
        report
            .notes
            .iter()
            .any(|n| n == "Box: 1 negative edge weight(s) not exported"),
        "{:?}",
        report.notes
    );
    let back = import(&path).unwrap();
    let mut got = item(&back.scene, "Box").mesh.attributes.creases.clone();
    let mut want: Vec<_> = (scene.items[0].mesh.attributes.creases.iter())
        .filter(|c| c.weight > 0.0)
        .cloned()
        .collect();
    for list in [&mut got, &mut want] {
        list.sort_by_key(|c| (c.a, c.b));
    }
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(&want) {
        assert_eq!((g.a, g.b), (w.a, w.b));
        assert!((g.weight - w.weight).abs() < 1e-6, "{g:?} {w:?}");
    }
    assert!(
        !item(&back.scene, "Box")
            .mesh
            .attributes
            .corner_weights
            .contains_key("Edge Weight")
    );
}

/// Modeler's layout: VMPA {0, 6}, then a VMAD WGHT "Edge Weight" with one
/// entry per polygon on the edge (34 bytes for one edge of a box, as in a
/// cube saved by Modeler), on the corner where the edge starts.
#[test]
fn edge_weights_are_stored_like_lightwave() {
    let scene = creased_box(&[1.0]);
    let (a, b) = {
        let c = &scene.items[0].mesh.attributes.creases[0];
        (c.a, c.b)
    };
    let path = scratch("edge_weight_layout").join("box.lwo");
    export(&path, &scene, ExportFormat::Lwo3).unwrap();
    let bytes = fs::read(&path).unwrap();
    let head = [
        &b"VMPA\0\0\0\x08\0\0\0\0\0\0\0\x06VMAD\0\0\0\x22WGHT\0\x01"[..],
        &b"Edge Weight\0"[..],
    ]
    .concat();
    let at = bytes
        .windows(head.len())
        .position(|w| w == head)
        .expect("Edge Weight map");
    let mut rows = &bytes[at + head.len()..at + 16 + 8 + 34];
    let mut starts = Vec::new();
    while !rows.is_empty() {
        let point = u32::from(u16::from_be_bytes([rows[0], rows[1]]));
        let value = f32::from_be_bytes([rows[4], rows[5], rows[6], rows[7]]);
        assert_eq!(value, 1.0);
        starts.push(point);
        rows = &rows[8..];
    }
    starts.sort();
    // Each polygon walks the edge its own way, so both ends start it once.
    assert_eq!(starts, vec![a, b]);
    // LWO2 has no measured place for them.
    export(&path, &scene, ExportFormat::Lwo).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.windows(11).any(|w| w == b"Edge Weight"));
}
