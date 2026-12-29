//! LXO scenes with more in them than small files have: a polygon with
//! more than 1,023 corners, and more than 65,279 polygon tags (from there
//! on a tag index takes four bytes, like a point index).
//!
//! The files are written by this test from the format's layout, or by our
//! own export; no saved scenes are used.
use operandi_core::{Face, Mesh, Scene, lxo};

#[derive(Default)]
struct Out(Vec<u8>);
impl Out {
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn f32(&mut self, v: f64) {
        self.0.extend_from_slice(&(v as f32).to_be_bytes());
    }
    /// An index: two bytes, or four starting with 0xFF.
    fn index(&mut self, v: u32) {
        if v < 0xFF00 {
            self.u16(v as u16);
        } else {
            self.u32(0xFF00_0000 | v);
        }
    }
    fn text(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(0);
        if !(s.len() + 1).is_multiple_of(2) {
            self.0.push(0);
        }
    }
    fn chunk(&mut self, id: &[u8; 4], fill: impl FnOnce(&mut Out)) {
        let mut data = Out::default();
        fill(&mut data);
        self.0.extend_from_slice(id);
        self.u32(data.0.len() as u32);
        self.0.extend_from_slice(&data.0);
        if !data.0.len().is_multiple_of(2) {
            self.0.push(0);
        }
    }
}

/// A one-mesh scene: its points, polygons, tag names, and one material tag
/// index per polygon.
fn scene(points: &[[f64; 3]], polygons: &[Vec<u32>], tags: &[String], tagged: &[u32]) -> Vec<u8> {
    let mut b = Out::default();
    b.chunk(b"VRSN", |d| {
        d.u32(16);
        d.u32(0);
        d.text("Test writer");
    });
    b.chunk(b"ENCO", |d| d.u32(2));
    b.chunk(b"TAGS", |d| tags.iter().for_each(|t| d.text(t)));
    b.chunk(b"LAYR", |d| {
        d.u32(0);
        (0..3).for_each(|_| d.f32(0.));
        d.text("Sheet");
        d.u16(0xffff);
        d.f32(0.);
        d.f32(0.);
        d.0.extend_from_slice(&[0; 36]);
        d.u32(10);
    });
    b.chunk(b"PNTS", |d| points.iter().flatten().for_each(|&c| d.f32(c)));
    b.chunk(b"POLS", |d| {
        d.0.extend_from_slice(b"FACE");
        for polygon in polygons {
            d.u16(polygon.len() as u16);
            polygon.iter().for_each(|&v| d.index(v));
        }
    });
    b.chunk(b"PTAG", |d| {
        d.0.extend_from_slice(b"MATR");
        for (polygon, &tag) in tagged.iter().enumerate() {
            d.index(polygon as u32);
            d.index(tag);
        }
    });
    b.chunk(b"ITEM", |d| {
        d.text("mesh");
        d.text("Sheet");
        d.u32(10);
    });
    b.chunk(b"ACTN", |d| {
        d.text("setup");
        d.text("setup");
        d.u32(900);
    });
    let mut out = Out(b"FORM".to_vec());
    out.u32(b.0.len() as u32 + 4);
    out.0.extend_from_slice(b"LXOB");
    out.0.extend_from_slice(&b.0);
    out.0
}

fn import(bytes: &[u8]) -> lxo::Candidate {
    let mut go = |_: &str| true;
    lxo::parse(bytes, &mut lxo::Control::new(&mut go)).expect("imports")
}

/// `n` points around a circle.
fn ring(n: u32) -> Vec<[f64; 3]> {
    (0..n)
        .map(|i| {
            let (y, x) = (f64::from(i) / f64::from(n) * std::f64::consts::TAU).sin_cos();
            [x, y, 0.]
        })
        .collect()
}

#[test]
fn polygons_with_thousands_of_corners_import() {
    // 1,023 is the last count that fits ten bits; 4,096 needs thirteen and
    // is the most a polygon can have here.
    for corners in [1_023, 1_024, 2_048, 4_096] {
        let round: Vec<u32> = (0..corners).collect();
        // The triangle after it shows that reading stayed in step. It spans
        // the ring: one made of neighbours would have next to no area.
        let (b, c) = (corners / 3, corners * 2 / 3);
        let bytes = scene(
            &ring(corners),
            &[round, vec![0, b, c]],
            &["Paint".into(), "Trim".into()],
            &[0, 1],
        );
        let read = import(&bytes);
        let mesh = &read.scene.items[0].mesh;
        let counts: Vec<usize> = mesh.faces.iter().map(|f| f.vertices.len()).collect();
        assert_eq!(counts, [corners as usize, 3], "{:?}", read.report);
        assert_eq!(mesh.faces[0].vertices.len(), corners as usize);
        assert_eq!(mesh.faces[1].vertices, vec![0, c, b]);
        assert_eq!(&*mesh.faces[0].material, "Paint");
        assert_eq!(&*mesh.faces[1].material, "Trim");
        assert!(mesh.validate().is_ok());
    }
}

#[test]
fn a_polygon_over_the_corner_limit_is_left_out_alone() {
    let points = ring(5_000);
    let polygons = [(0..5_000).collect(), vec![0, 1_500, 3_000]];
    let read = import(&scene(&points, &polygons, &["Paint".into()], &[0, 0]));
    let mesh = &read.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 1);
    assert_eq!(mesh.faces[0].vertices, vec![0, 3_000, 1_500]);
    let notes = &read.report.notes;
    assert!(
        notes.iter().any(|n| n.contains("were skipped")),
        "{notes:?}"
    );
}

#[test]
fn a_corner_count_past_the_end_of_the_chunk_is_refused() {
    let mut bytes = scene(&ring(4), &[vec![0, 1, 2, 3]], &["Paint".into()], &[0]);
    let at = bytes.windows(4).position(|w| w == b"FACE").unwrap() + 4;
    bytes[at..at + 2].copy_from_slice(&0xffff_u16.to_be_bytes());
    let mut go = |_: &str| true;
    assert!(lxo::parse(&bytes, &mut lxo::Control::new(&mut go)).is_err());
}

#[test]
fn tag_indices_of_four_bytes_import() {
    let tags: Vec<String> = (0..70_000).map(|i| format!("tag{i}")).collect();
    let used = [0, 0xFEFF, 0xFF00, 69_999];
    let polygons = vec![vec![0, 1, 2]; used.len()];
    let points: Vec<[f64; 3]> = ring(3);
    let c = import(&scene(&points, &polygons, &tags, &used));
    let mesh = &c.scene.items[0].mesh;
    let materials: Vec<String> = mesh.faces.iter().map(|f| f.material.to_string()).collect();
    assert_eq!(materials, ["tag0", "tag65279", "tag65280", "tag69999"]);
}

/// Export writes the same indices the import reads.
#[test]
fn an_export_with_many_tags_reads_back() {
    let count = 65_500_usize;
    let mut mesh = Mesh::default();
    let mut faces = Vec::new();
    for i in 0..count {
        let at = mesh.vertices.len() as u32;
        let x = i as f64;
        mesh.vertices.extend([
            glam::DVec3::new(x, 0., 0.),
            glam::DVec3::new(x + 0.5, 0., 0.),
            glam::DVec3::new(x, 0.5, 0.),
        ]);
        faces.push(Face {
            vertices: vec![at, at + 1, at + 2],
            uv: None,
            material: "Paint".into(),
            smooth: false,
            part: Some(format!("part{i}").as_str().into()),
            material_label: None,
        });
    }
    mesh.faces = faces.into();
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh = mesh.into();
    let bytes = lxo::export::write(&scene, &mut Vec::new()).unwrap();
    let c = import(&bytes);
    let back = &c.scene.items[0].mesh;
    assert_eq!(back.faces.len(), count);
    for i in [0, 0xFEFE, 0xFEFF, 0xFF00, count - 1] {
        assert_eq!(back.faces[i].part.as_deref(), Some(&*format!("part{i}")));
    }
}
